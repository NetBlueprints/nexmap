//! Adds up the sounds in flight. Runs in the audio callback, so it never locks, waits or allocates.

use cpal::{FromSample, Sample};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};

/// The most sounds heard at full level at once.
pub(crate) const POLYPHONY: usize = 12;
/// Extra places for sounds that are fading out to make room.
const SLOTS: usize = POLYPHONY + 4;
/// The most sounds handed over and not yet returned.
pub(crate) const IN_FLIGHT: usize = 32;
/// The level above which the output starts to be squeezed.
pub(crate) const KNEE: f32 = 0.7;
/// The level the output approaches but never reaches.
const LIMIT: f32 = 0.98;

/// Settings and counters shared between the caller, the engine and the callback.
pub(crate) struct Shared {
    volume: AtomicU32,
    muted: AtomicBool,
    /// Set when the device reports that it has gone.
    pub failed: AtomicBool,
    /// Goes up with every callback, so a stuck device can be told from a quiet one.
    pub beats: AtomicUsize,
}

impl Shared {
    pub fn new() -> Self {
        Self {
            volume: AtomicU32::new(1.0_f32.to_bits()),
            muted: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            beats: AtomicUsize::new(0),
        }
    }

    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume.load(Relaxed))
    }

    pub fn set_volume(&self, volume: f32) {
        let volume = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { 0.0 };
        self.volume.store(volume.to_bits(), Relaxed);
    }

    pub fn muted(&self) -> bool {
        self.muted.load(Relaxed)
    }

    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Relaxed);
    }

    /// The multiplier to apply. Squared, so that half way along a slider sounds about half as loud.
    pub fn gain(&self) -> f32 {
        if self.muted() { 0.0 } else { self.volume().powi(2) }
    }
}

/// Something for the mixer to do.
pub(crate) enum Order {
    /// Start a sound at this level.
    Start(Vec<f32>, f32),
    /// Fade everything out over this many milliseconds.
    FadeAll(f32),
}

/// The engine's end of the connection to a [`Mixer`].
pub(crate) struct Link {
    pub orders: SyncSender<Order>,
    /// Finished sounds come back here, so their memory is freed off the audio thread.
    pub finished: Receiver<Vec<f32>>,
}

struct Voice {
    samples: Vec<f32>,
    next: usize,
    level: f32,
    /// How much `level` falls each sample; zero until the voice is told to leave.
    fall: f32,
}

pub(crate) struct Mixer {
    slots: [Option<Voice>; SLOTS],
    orders: Receiver<Order>,
    finished: SyncSender<Vec<f32>>,
    shared: Arc<Shared>,
    rate: f32,
    gain: f32,
}

impl Mixer {
    pub fn new(shared: Arc<Shared>, rate: u32) -> (Self, Link) {
        let (orders, orders_in) = sync_channel(IN_FLIGHT * 2);
        // One place for every sound in flight, so returning one can never fail or wait.
        let (finished, finished_out) = sync_channel(IN_FLIGHT);
        let gain = shared.gain();
        let mixer = Self {
            slots: [const { None }; SLOTS],
            orders: orders_in,
            finished,
            shared,
            rate: rate as f32,
            gain,
        };
        (mixer, Link { orders, finished: finished_out })
    }

    /// Fills one block of interleaved output. Only the front pair of a surround device is used.
    pub fn fill<T: Sample + FromSample<f32>>(&mut self, block: &mut [T], channels: usize) {
        self.shared.beats.fetch_add(1, Relaxed);
        self.take_orders();
        let target = self.shared.gain();
        // About 8 ms to follow the volume, so moving or muting it never clicks.
        let follow = 1.0 - (-1.0 / (0.008 * self.rate)).exp();
        for frame in block.chunks_mut(channels.max(1)) {
            self.gain += (target - self.gain) * follow;
            let out = soften(self.next() * self.gain);
            for (channel, sample) in frame.iter_mut().enumerate() {
                *sample = T::from_sample(if channel < 2 { out } else { 0.0 });
            }
        }
    }

    fn take_orders(&mut self) {
        loop {
            match self.orders.try_recv() {
                Ok(Order::Start(samples, level)) => self.start(samples, level),
                Ok(Order::FadeAll(ms)) => {
                    for voice in self.slots.iter_mut().flatten() {
                        voice.leave(ms, self.rate);
                    }
                }
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => return,
            }
        }
    }

    fn start(&mut self, samples: Vec<f32>, level: f32) {
        let staying = self.slots.iter().flatten().filter(|v| v.fall == 0.0).count();
        if staying >= POLYPHONY {
            // The one nearest its end is the least missed.
            let least = self.slots.iter_mut().flatten().filter(|v| v.fall == 0.0);
            if let Some(voice) = least.min_by_key(|v| v.samples.len() - v.next) {
                voice.leave(5.0, self.rate);
            }
        }
        match self.slots.iter_mut().find(|slot| slot.is_none()) {
            Some(slot) => *slot = Some(Voice { samples, next: 0, level, fall: 0.0 }),
            None => drop(self.finished.try_send(samples)),
        }
    }

    fn next(&mut self) -> f32 {
        let mut sum = 0.0;
        for slot in &mut self.slots {
            let Some(voice) = slot else { continue };
            match voice.samples.get(voice.next).filter(|_| voice.level > 0.0) {
                Some(sample) => {
                    sum += sample * voice.level;
                    voice.next += 1;
                    voice.level -= voice.fall;
                }
                None => {
                    if let Some(voice) = slot.take() {
                        drop(self.finished.try_send(voice.samples));
                    }
                }
            }
        }
        sum
    }
}

impl Voice {
    fn leave(&mut self, ms: f32, rate: f32) {
        self.fall = self.fall.max(self.level / (ms * 0.001 * rate).max(1.0));
    }
}

/// Leaves ordinary levels untouched and bends anything above the knee towards the limit.
fn soften(x: f32) -> f32 {
    let size = x.abs();
    if size <= KNEE {
        return x;
    }
    let room = LIMIT - KNEE;
    (KNEE + room * ((size - KNEE) / room).tanh()).copysign(x)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::peak;

    fn setup() -> (Mixer, Link, Arc<Shared>) {
        let shared = Arc::new(Shared::new());
        let (mixer, link) = Mixer::new(shared.clone(), 48_000);
        (mixer, link, shared)
    }

    fn pull(mixer: &mut Mixer, frames: usize) -> Vec<f32> {
        let mut block = vec![0.0_f32; frames];
        mixer.fill(&mut block, 1);
        block
    }

    #[test]
    fn a_pile_up_is_squeezed_and_never_clips() {
        let (mut mixer, link, _) = setup();
        for _ in 0..IN_FLIGHT {
            assert!(link.orders.try_send(Order::Start(vec![0.5; 4_800], 1.0)).is_ok());
        }
        let out = pull(&mut mixer, 4_800);
        assert!(peak(&out) > KNEE && peak(&out) < 1.0);
        assert!(mixer.slots.iter().flatten().filter(|v| v.fall == 0.0).count() <= POLYPHONY);
        pull(&mut mixer, 10);
        assert_eq!(link.finished.try_iter().count(), IN_FLIGHT, "every buffer comes back");
    }

    #[test]
    fn quiet_material_passes_through_unchanged() {
        let (mut mixer, link, _) = setup();
        assert!(link.orders.try_send(Order::Start(vec![0.25, -0.5, 0.1], 1.0)).is_ok());
        assert_eq!(pull(&mut mixer, 4), [0.25, -0.5, 0.1, 0.0]);
    }

    #[test]
    fn muting_part_way_ramps_down_instead_of_clicking() {
        let (mut mixer, link, shared) = setup();
        assert!(link.orders.try_send(Order::Start(vec![0.5; 48_000], 1.0)).is_ok());
        pull(&mut mixer, 480);
        shared.set_muted(true);
        let out = pull(&mut mixer, 9_600);
        assert!(out.windows(2).all(|w| (w[0] - w[1]).abs() < 0.01));
        assert!(out[9_599].abs() < 1e-4);
    }

    #[test]
    fn fading_everything_empties_the_mixer() {
        let (mut mixer, link, _) = setup();
        assert!(link.orders.try_send(Order::Start(vec![0.5; 48_000], 1.0)).is_ok());
        pull(&mut mixer, 100);
        assert!(link.orders.try_send(Order::FadeAll(20.0)).is_ok());
        let out = pull(&mut mixer, 2_000);
        assert!(out.windows(2).all(|w| (w[0] - w[1]).abs() < 0.01));
        assert_eq!(out[1_999], 0.0);
        assert_eq!(link.finished.try_iter().count(), 1);
    }

    #[test]
    fn surround_devices_only_use_the_front_pair() {
        let (mut mixer, link, _) = setup();
        assert!(link.orders.try_send(Order::Start(vec![0.5], 1.0)).is_ok());
        let mut frame = [1.0_f32; 6];
        mixer.fill(&mut frame, 6);
        assert_eq!(frame, [0.5, 0.5, 0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn a_nonsense_volume_becomes_silence_or_the_nearest_limit() {
        let shared = Shared::new();
        for (given, kept) in [(f32::NAN, 0.0), (-1.0, 0.0), (7.0, 1.0), (0.5, 0.5)] {
            shared.set_volume(given);
            assert_eq!(shared.volume(), kept);
        }
    }
}
