//! Playing sounds without getting in the way.

use crate::catalogue::Sound;
use crate::device::{self, Opened};
use crate::mixer::{IN_FLIGHT, Order, Shared};
use crate::voices::{Variation, render};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::{Duration, Instant};

/// Requests waiting for the engine; past this they are dropped.
const QUEUE: usize = 64;

/// Plays sounds on its own thread. Dropping it stops them.
///
/// No method waits, fails or panics. With no working device, nothing is heard.
pub struct Player {
    requests: Option<SyncSender<Request>>,
    shared: Arc<Shared>,
}

impl Player {
    /// Starts the sound thread. The audio device is left alone until something plays.
    pub fn new() -> Self {
        Self::with(Timing::default(), device::open)
    }

    fn with(timing: Timing, open: impl FnMut(&Arc<Shared>) -> Option<Opened> + Send + 'static) -> Self {
        let shared = Arc::new(Shared::new());
        let (requests, inbox) = sync_channel(QUEUE);
        let engine_shared = shared.clone();
        let started = std::thread::Builder::new()
            .name("nexmap-sound".into())
            .spawn(move || Engine::new(engine_shared, timing, open).run(&inbox));
        Self { requests: started.is_ok().then_some(requests), shared }
    }

    /// Plays a sound now, or drops it if it repeats too soon.
    pub fn play(&self, sound: Sound) {
        // Nothing to hear, so do not wake the device either.
        if self.shared.gain() > 0.0 {
            self.send(Ask::Play(sound));
        }
    }

    /// Opens the device ahead of time, so the first-launch sequence starts in step.
    pub fn prepare(&self) {
        if self.shared.gain() > 0.0 {
            self.send(Ask::Prepare);
        }
    }

    /// Fades out everything playing, for example when the first launch is skipped.
    pub fn fade_out(&self) {
        self.send(Ask::FadeOut);
    }

    /// Sets the volume from 0 to 1. Anything outside is brought into range.
    pub fn set_volume(&self, volume: f32) {
        self.shared.set_volume(volume);
    }

    /// The volume, from 0 to 1.
    pub fn volume(&self) -> f32 {
        self.shared.volume()
    }

    /// Silences or restores all sound, including anything playing.
    pub fn set_muted(&self, muted: bool) {
        self.shared.set_muted(muted);
    }

    /// Whether sound is off.
    pub fn is_muted(&self) -> bool {
        self.shared.muted()
    }

    fn send(&self, ask: Ask) {
        if let Some(requests) = &self.requests {
            // A full queue means the engine is busy; a late click is worse than none.
            drop(requests.try_send(Request { ask, at: Instant::now() }));
        }
    }
}

impl Default for Player {
    fn default() -> Self {
        Self::new()
    }
}

struct Request {
    ask: Ask,
    at: Instant,
}

enum Ask {
    Play(Sound),
    Prepare,
    FadeOut,
}

#[derive(Clone, Copy)]
struct Timing {
    /// Let go of the device after this long with nothing playing.
    idle: Duration,
    /// After a failure, leave the device alone for this long.
    retry: Duration,
    /// A device that asks for nothing for this long is taken to be gone.
    stall: Duration,
    /// How often to look, while the device is open.
    tick: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            idle: Duration::from_secs(8),
            retry: Duration::from_secs(3),
            stall: Duration::from_secs(2),
            tick: Duration::from_millis(500),
        }
    }
}

struct Engine<Open> {
    shared: Arc<Shared>,
    timing: Timing,
    open: Open,
    device: Option<Opened>,
    /// Sounds handed to the mixer and not yet returned.
    playing: usize,
    last_busy: Instant,
    last_beat: (usize, Instant),
    failed_at: Option<Instant>,
    limiter: Limiter,
    take: u32,
}

impl<Open: FnMut(&Arc<Shared>) -> Option<Opened>> Engine<Open> {
    fn new(shared: Arc<Shared>, timing: Timing, open: Open) -> Self {
        let now = Instant::now();
        Self {
            shared,
            timing,
            open,
            device: None,
            playing: 0,
            last_busy: now,
            last_beat: (0, now),
            failed_at: None,
            limiter: Limiter::default(),
            take: 0,
        }
    }

    fn run(&mut self, inbox: &Receiver<Request>) {
        loop {
            // With no device open there is nothing to watch, so sleep until asked.
            let request = if self.device.is_some() {
                inbox.recv_timeout(self.timing.tick)
            } else {
                inbox.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            self.look_after_device();
            match request {
                Ok(request) => self.handle(&request),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn handle(&mut self, request: &Request) {
        match request.ask {
            Ask::Play(sound) => self.play(sound, request.at),
            Ask::Prepare => drop(self.ready()),
            Ask::FadeOut => {
                if let Some(device) = &self.device {
                    drop(device.link.orders.try_send(Order::FadeAll(300.0)));
                }
            }
        }
    }

    fn play(&mut self, sound: Sound, at: Instant) {
        let Some(level) = self.limiter.allow(sound, at) else { return };
        let Some(rate) = self.ready() else { return };
        // Waking a device can take a while. A click that late would belong to nothing.
        let patience = Duration::from_millis(if sound.is_intro() { 1_500 } else { 350 });
        if at.elapsed() > patience || self.playing >= IN_FLIGHT {
            return;
        }
        self.take = self.take.wrapping_add(1);
        let samples = render(sound, Variation(self.take), rate);
        let Some(device) = &self.device else { return };
        if !samples.is_empty() && device.link.orders.try_send(Order::Start(samples, level)).is_ok() {
            self.playing += 1;
            self.last_busy = Instant::now();
        }
    }

    /// Opens the device if needed and gives its sample rate.
    fn ready(&mut self) -> Option<u32> {
        if self.device.is_none() {
            if self.failed_at.is_some_and(|at| at.elapsed() < self.timing.retry) {
                return None;
            }
            self.shared.failed.store(false, Relaxed);
            self.device = (self.open)(&self.shared);
            let now = Instant::now();
            self.failed_at = self.device.is_none().then_some(now);
            self.playing = 0;
            self.last_busy = now;
            self.last_beat = (self.shared.beats.load(Relaxed), now);
        }
        self.device.as_ref().map(|device| device.rate)
    }

    /// Collects finished sounds, and lets go of a device that is idle or gone.
    fn look_after_device(&mut self) {
        let Some(device) = &self.device else { return };
        let now = Instant::now();
        self.playing = self.playing.saturating_sub(device.link.finished.try_iter().count());
        if self.playing > 0 {
            self.last_busy = now;
        }
        let beats = self.shared.beats.load(Relaxed);
        if beats != self.last_beat.0 {
            self.last_beat = (beats, now);
        }
        let gone = self.shared.failed.load(Relaxed)
            || now.duration_since(self.last_beat.1) > self.timing.stall + self.timing.tick;
        if gone {
            self.failed_at = Some(now);
        }
        if gone || now.duration_since(self.last_busy) > self.timing.idle {
            self.device = None;
            self.playing = 0;
        }
    }
}

/// Drops repeats that come too fast and softens those that come fast.
#[derive(Default)]
struct Limiter {
    last: [Option<Instant>; Sound::ALL.len()],
    last_any: Option<Instant>,
}

impl Limiter {
    /// The level to play at, or nothing if it should be skipped.
    fn allow(&mut self, sound: Sound, at: Instant) -> Option<f32> {
        let since = |then: Option<Instant>| then.map(|then| at.saturating_duration_since(then));
        // A hover tick beside a real sound is only clutter.
        if sound == Sound::Hover && since(self.last_any).is_some_and(|gap| gap < Duration::from_millis(80)) {
            return None;
        }
        let last = self.last.get_mut(sound.kind())?;
        let gap = Duration::from_millis(sound.spec().gap_ms);
        let level = match since(*last) {
            Some(passed) if passed < gap => return None,
            Some(passed) if passed < gap * 3 && !sound.is_intro() => 0.7,
            _ => 1.0,
        };
        *last = Some(at);
        self.last_any = Some(at);
        Some(level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mixer::Mixer;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    // These tests never open a real device, so nothing is played while they run.

    const FAST: Timing = Timing {
        idle: Duration::from_millis(60),
        retry: Duration::from_millis(40),
        stall: Duration::from_millis(100),
        tick: Duration::from_millis(5),
    };

    fn eventually(what: &str, mut check: impl FnMut() -> bool) {
        let start = Instant::now();
        while !check() {
            assert!(start.elapsed() < Duration::from_secs(10), "waited too long for {what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Counts how many pretend devices are open, and closes one when dropped.
    struct Held(Arc<AtomicUsize>);
    impl Drop for Held {
        fn drop(&mut self) {
            self.0.fetch_sub(1, SeqCst);
        }
    }

    #[derive(Clone, Default)]
    struct FakeDevice {
        mixer: Arc<Mutex<Option<Mixer>>>,
        held: Arc<AtomicUsize>,
        opened: Arc<AtomicUsize>,
    }

    impl FakeDevice {
        fn player(&self) -> Player {
            let fake = self.clone();
            Player::with(FAST, move |shared| {
                let (mixer, link) = Mixer::new(shared.clone(), 48_000);
                *fake.mixer.lock().unwrap() = Some(mixer);
                fake.held.fetch_add(1, SeqCst);
                fake.opened.fetch_add(1, SeqCst);
                Some(Opened { rate: 48_000, link, _stream: Box::new(Held(fake.held.clone())) })
            })
        }

        /// Pulls 10 ms, as a sound card would, and gives the peak.
        fn pull(&self) -> f32 {
            let mut block = [0.0_f32; 480];
            if let Some(mixer) = self.mixer.lock().unwrap().as_mut() {
                mixer.fill(&mut block, 1);
            }
            crate::level::peak(&block)
        }
    }

    #[test]
    fn no_device_means_silence_and_quick_returns() {
        let tries = Arc::new(AtomicUsize::new(0));
        let counted = tries.clone();
        let player = Player::with(FAST, move |_| {
            counted.fetch_add(1, SeqCst);
            None
        });
        for sound in Sound::ALL {
            player.play(sound);
        }
        player.fade_out();
        player.prepare();
        eventually("an attempt", || tries.load(SeqCst) > 0);
        std::thread::sleep(FAST.retry * 2);
        player.play(Sound::NodePing(3));
        eventually("another attempt", || tries.load(SeqCst) > 1);
        assert!(tries.load(SeqCst) <= 3, "a missing device should not be hammered");
    }

    #[test]
    fn a_device_that_hangs_while_opening_never_blocks_the_caller() {
        let player = Player::with(FAST, |_| {
            std::thread::sleep(Duration::from_secs(1));
            None
        });
        let start = Instant::now();
        for n in 0..10_000 {
            player.play(Sound::ALL[n % Sound::ALL.len()]);
        }
        player.set_volume(0.5);
        drop(player);
        assert!(start.elapsed() < Duration::from_millis(500), "took {:?}", start.elapsed());
    }

    #[test]
    fn a_crashed_sound_thread_is_only_silence() {
        let player = Player::with(FAST, |_| std::panic::resume_unwind(Box::new("driver bug")));
        player.play(Sound::Press);
        std::thread::sleep(Duration::from_millis(30));
        player.play(Sound::Press);
        player.fade_out();
    }

    #[test]
    fn it_plays_then_lets_go_of_the_device_then_opens_it_again() {
        let fake = FakeDevice::default();
        let player = fake.player();
        assert_eq!(fake.opened.load(SeqCst), 0, "nothing opens before the first sound");
        for round in 1..=2 {
            player.play(Sound::Press);
            eventually("sound", || fake.pull() > 0.0);
            assert_eq!(fake.opened.load(SeqCst), round);
            eventually("release", || {
                fake.pull();
                fake.held.load(SeqCst) == 0
            });
        }
    }

    #[test]
    fn an_unplugged_or_stuck_device_is_dropped() {
        let fake = FakeDevice::default();
        let player = fake.player();
        player.play(Sound::IntroBed);
        eventually("sound", || fake.pull() > 0.0);
        player.shared.failed.store(true, Relaxed);
        eventually("release after an error", || fake.held.load(SeqCst) == 0);

        std::thread::sleep(FAST.retry * 2);
        player.play(Sound::LogoChord);
        eventually("reopening", || fake.opened.load(SeqCst) == 2);
        // Nobody pulls from here on.
        eventually("release after a stall", || fake.held.load(SeqCst) == 0);
    }

    #[test]
    fn muted_sounds_do_not_wake_the_device() {
        let fake = FakeDevice::default();
        let player = fake.player();
        player.set_muted(true);
        player.play(Sound::Press);
        player.prepare();
        player.set_muted(false);
        player.set_volume(0.0);
        player.play(Sound::Press);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(fake.opened.load(SeqCst), 0);
    }

    #[test]
    fn rapid_repeats_are_dropped_then_softened() {
        let mut limiter = Limiter::default();
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        assert_eq!(limiter.allow(Sound::Place, start), Some(1.0));
        assert_eq!(limiter.allow(Sound::Place, after(10)), None);
        assert_eq!(limiter.allow(Sound::Connect, after(10)), Some(1.0), "other sounds are not held up");
        assert_eq!(limiter.allow(Sound::Hover, after(60)), None);
        assert_eq!(limiter.allow(Sound::Place, after(60)), Some(0.7));
        assert_eq!(limiter.allow(Sound::Place, after(900)), Some(1.0));
        assert_eq!(limiter.allow(Sound::NodePing(1), after(900)), Some(1.0));
        assert_eq!(limiter.allow(Sound::NodePing(2), after(910)), None, "pings share one limit");
    }
}
