//! What each sound is made of.

use crate::catalogue::{NODE_PINGS, Sound};
use crate::synth::{Canvas, Noise, Shape};

// The key: D major, so that anything overlapping anything else still agrees.
const D2: f32 = 73.416;
const A2: f32 = 110.0;
const D3: f32 = 146.832;
const A3: f32 = 220.0;
const D4: f32 = 293.665;
const E4: f32 = 329.628;
const FS4: f32 = 369.994;
const A4: f32 = 440.0;
const D5: f32 = 587.330;
const E5: f32 = 659.255;
const FS5: f32 = 739.989;
const A5: f32 = 880.0;
const D6: f32 = 1_174.659;
const A6: f32 = 1_760.0;

/// Semitones above D5 for each node ping: two octaves of the five-note scale.
const SCALE: [f32; NODE_PINGS as usize] = [0.0, 2.0, 4.0, 7.0, 9.0, 12.0, 14.0, 16.0, 19.0, 21.0];

/// Slowest and fastest sample rates worth rendering at.
const RATES: std::ops::RangeInclusive<u32> = 8_000..=384_000;

/// Which of many slightly different takes of a sound to render.
///
/// Neighbouring numbers are always clearly apart in pitch and level, so counting
/// upwards never repeats a take twice in a row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Variation(pub u32);

impl Variation {
    /// Two numbers from -1 to 1, spread evenly by the plastic-number sequence.
    fn spread(self) -> (f32, f32) {
        let along = |step: f64| ((0.5 + f64::from(self.0) * step).fract() * 2.0 - 1.0) as f32;
        (along(0.754_877_666_246_693), along(0.569_840_290_998_053))
    }
}

/// Renders one sound as mono samples between -0.5 and 0.5.
///
/// The same arguments always give the same samples. Rates outside 8 kHz to 384 kHz give nothing.
pub fn render(sound: Sound, variation: Variation, sample_rate: u32) -> Vec<f32> {
    if !RATES.contains(&sample_rate) {
        return Vec::new();
    }
    let spec = sound.spec();
    let (pitch, level) = variation.spread();
    let detune = |cents: f32| 2_f32.powf(pitch * cents / 1200.0);
    let mut c = Canvas::new(spec.length_ms, sample_rate, variation.0);
    draw(&mut c, sound, detune(spec.body_cents), detune(spec.tone_cents));
    // The first-launch pieces are mixed against each other, so they keep their level.
    let swing = if sound.is_intro() { 0.0 } else { level * 1.2 };
    c.finish(spec.loudness, swing)
}

/// `b` detunes knocks and scrapes, `t` detunes notes.
fn draw(c: &mut Canvas, sound: Sound, b: f32, t: f32) {
    match sound {
        Sound::Hover => {
            c.tick(1.0, 0.5, 3_400.0 * b, 1.2);
            c.knock(1.0, 0.5, b, &[(2_350.0, 1.0, 2.6), (3_900.0, 0.4, 1.5)]);
        }
        Sound::Press => {
            // A key bottoming out: more body than click.
            c.tick(1.0, 0.55, 2_400.0 * b, 1.6);
            c.knock(1.5, 1.0, b, &[(205.0, 1.0, 11.0), (430.0, 0.7, 7.0), (1_120.0, 0.25, 3.5)]);
        }
        Sound::Select => {
            // A reed relay: a tiny metal contact, and just enough ring to say which one.
            c.tick(1.0, 0.5, 4_200.0 * b, 0.9);
            c.knock(1.0, 1.0, b, &[(690.0, 0.8, 5.0), (1_830.0, 0.5, 4.0), (3_270.0, 0.22, 2.5)]);
            c.ring(2.0, D6 * t, 0.16, 1.0, 16.0);
        }
        Sound::Place => {
            // Something with weight set on a shelf: it lands, then its other edge settles.
            let shelf = [(D3, 1.0, 24.0), (318.0, 0.75, 15.0), (705.0, 0.4, 8.0), (1_540.0, 0.14, 4.0)];
            c.tick(1.0, 0.6, 1_300.0 * b, 4.0);
            c.knock(1.0, 1.0, b, &shelf);
            c.tick(27.0, 0.16, 2_100.0 * b, 2.0);
            c.knock(27.0, 0.24, b * 1.09, &shelf);
        }
        Sound::Connect => {
            // The plug slides in, the latch springs over, the shell seats, the link lights.
            c.noise(Noise {
                at: 1.0,
                len: 36.0,
                amp: 0.60,
                from: 1_500.0 * b,
                to: 3_800.0 * b,
                q: 1.4,
                shape: Shape::Hump(0.8),
            });
            c.tick(34.0, 0.9, 4_600.0 * b, 0.9);
            c.knock(34.0, 0.7, b, &[(1_920.0, 0.7, 4.5), (3_310.0, 0.5, 3.0), (5_240.0, 0.25, 2.0)]);
            c.tick(46.0, 0.6, 1_700.0 * b, 2.2);
            c.knock(46.0, 1.0, b, &[(A3, 1.0, 17.0), (D4 * 1.5, 0.6, 10.0), (1_260.0, 0.3, 5.0)]);
            c.glass(62.0, D6 * t, 0.17, 105.0);
            c.ring(62.0, A5 * t, 0.05, 3.0, 80.0);
        }
        Sound::Disconnect => {
            // Connect run backwards and drier: the latch lifts, the plug drags out, no light.
            c.tick(1.0, 0.7, 3_900.0 * b, 0.9);
            c.knock(1.0, 0.6, b, &[(1_710.0, 0.7, 4.0), (2_950.0, 0.4, 2.5)]);
            c.noise(Noise {
                at: 10.0,
                len: 62.0,
                amp: 0.75,
                from: 3_300.0 * b,
                to: 1_100.0 * b,
                q: 1.2,
                shape: Shape::Hump(0.25),
            });
            c.knock(64.0, 0.75, b, &[(A3 * 1.34, 1.0, 13.0), (612.0, 0.5, 8.0), (1_480.0, 0.2, 3.5)]);
        }
        Sound::Delete => {
            // A contactor dropping out: a clack, then the armature landing lower.
            c.tick(1.0, 0.8, 2_300.0 * b, 1.8);
            c.knock(1.0, 0.7, b, &[(520.0, 0.9, 9.0), (1_290.0, 0.5, 5.0)]);
            c.tick(38.0, 0.5, 850.0 * b, 6.0);
            c.knock(38.0, 1.0, b, &[(D3 * 0.89, 1.0, 34.0), (262.0, 0.9, 22.0), (590.0, 0.32, 9.0)]);
        }
        Sound::Undo => step(c, b, [A5 * t, D5 * t]),
        Sound::Redo => step(c, b, [D5 * t, A5 * t]),
        Sound::Snap => {
            // A magnet finding steel.
            c.tick(1.0, 0.7, 5_200.0 * b, 0.7);
            c.knock(1.0, 1.0, b, &[(1_050.0, 0.8, 3.2), (2_640.0, 0.6, 2.4), (4_700.0, 0.25, 1.4)]);
        }
        Sound::Toggle => {
            c.tick(1.0, 0.5, 3_000.0 * b, 1.1);
            c.knock(1.0, 0.55, b, &[(880.0, 0.8, 5.0), (2_150.0, 0.4, 3.0)]);
            c.tick(17.0, 0.6, 2_200.0 * b, 1.4);
            c.knock(17.0, 1.0, b, &[(395.0, 1.0, 8.0), (1_010.0, 0.5, 5.0), (2_480.0, 0.2, 2.5)]);
        }
        Sound::Open => {
            c.tick(1.0, 0.30, 3_100.0 * b, 1.1);
            c.knock(1.0, 0.28, b, &[(610.0, 0.8, 6.0), (1_540.0, 0.4, 3.5)]);
            slide(c, 8.0, 180.0, 0.34, (650.0 * b, 2_600.0 * b), 0.35);
        }
        Sound::Close => {
            slide(c, 1.0, 120.0, 0.65, (2_300.0 * b, 600.0 * b), 0.6);
            c.tick(112.0, 0.35, 1_900.0 * b, 1.6);
            c.knock(112.0, 0.5, b, &[(238.0, 1.0, 13.0), (505.0, 0.6, 8.0), (1_230.0, 0.25, 4.0)]);
        }
        Sound::Save => {
            // A stamp coming down, and a low lamp behind it.
            c.tick(1.0, 0.6, 1_600.0 * b, 2.5);
            c.knock(1.0, 1.0, b, &[(D3, 0.9, 20.0), (A3 * 1.5, 0.7, 12.0), (910.0, 0.3, 5.0)]);
            c.tick(58.0, 0.35, 3_600.0 * b, 1.0);
            c.knock(58.0, 0.3, b, &[(1_480.0, 0.7, 4.0), (2_700.0, 0.4, 2.5)]);
            c.glass(60.0, D5 * t, 0.20, 75.0);
            c.ring(60.0, A4 * t, 0.10, 3.0, 70.0);
        }
        Sound::Success => {
            c.tick(1.0, 0.25, 4_200.0 * b, 0.9);
            c.glass(1.5, A5 * t, 0.5, 95.0);
            c.tick(92.0, 0.18, 4_800.0 * b, 0.9);
            c.glass(92.0, D6 * t, 0.6, 150.0);
            c.ring(92.0, D5 * t, 0.16, 4.0, 130.0);
        }
        Sound::Warning => {
            // The same lamp blinking twice on the second degree: it leaves the question open.
            for (at, amp) in [(1.5, 0.6), (136.0, 0.5)] {
                c.tick(at, 0.30, 2_600.0 * b, 1.4);
                c.glass(at, E5 * t, amp, 62.0);
                c.ring(at, E4 * t, amp * 0.45, 2.0, 48.0);
            }
        }
        Sound::Error => {
            // A breaker that will not close: two dull knocks on a rubbing pair of low notes.
            for (at, amp) in [(1.5, 0.9), (112.0, 1.0)] {
                c.tick(at, amp * 0.5, 1_100.0 * b, 3.0);
                c.knock(at, amp * 0.5, b, &[(D3, 1.0, 22.0), (410.0, 0.5, 9.0)]);
                for (hz, level) in [(D4, 0.5), (E4, 0.42), (D4 * 2.0, 0.16), (E4 * 2.0, 0.13)] {
                    c.ring(at, hz * t, amp * level, 1.5, 42.0);
                }
            }
        }
        Sound::Fail => {
            // The relay lets go and the supply runs down.
            c.tick(1.0, 0.8, 2_700.0 * b, 1.5);
            c.knock(1.0, 0.8, b, &[(470.0, 0.9, 10.0), (1_360.0, 0.5, 5.0), (2_900.0, 0.2, 2.5)]);
            c.glide(4.0, 600.0, &[0.40, 0.24, 0.12, 0.05], |x| {
                let drop = 1.0 - (-3.2 * x).exp();
                (D4 * t * 2_f32.powf(-drop * 1.04), rise(x, 0.02) * (-3.6 * x).exp())
            });
        }
        Sound::Recover => {
            // The relay pulls in, the supply comes up, the lamp lights.
            c.tick(1.0, 0.6, 3_100.0 * b, 1.3);
            c.knock(1.0, 0.6, b, &[(560.0, 0.9, 8.0), (1_620.0, 0.5, 4.0)]);
            c.glide(4.0, 300.0, &[0.30, 0.15, 0.06], |x| {
                let climb = 1.0 - (-4.0 * x).exp();
                (D3 * t * 2_f32.powf(climb * 1.02), rise(x, 0.15) * (1.0 - x).powi(2) * 1.4)
            });
            c.tick(150.0, 0.12, 4_800.0 * b, 0.9);
            c.glass(150.0, A5 * t, 0.34, 120.0);
        }
        Sound::Purr => {
            // Breath over folds that flutter two dozen times a second, out and in again.
            for n in 0..15 {
                let at = 6.0 + n as f32 * 43.0;
                let along = n as f32 / 14.0;
                let swell = (along * std::f32::consts::PI).sin().max(0.0).powf(0.7);
                c.noise(Noise {
                    at,
                    len: 34.0,
                    amp: 0.5 * swell,
                    from: 420.0 * b,
                    to: 210.0 * b,
                    q: 1.3,
                    shape: Shape::Hump(0.22),
                });
                c.ring(at, D3 * t * (1.0 + 0.06 * swell), 0.32 * swell, 4.0, 13.0);
            }
        }
        Sound::Dig => {
            // Steel into earth, a shovel of gravel, and one thin thing that snaps.
            c.tick(1.0, 0.5, 900.0 * b, 5.0);
            c.knock(1.0, 1.0, b, &[(D2 * 1.5, 1.0, 46.0), (186.0, 0.7, 26.0), (420.0, 0.3, 10.0)]);
            c.noise(Noise {
                at: 24.0,
                len: 330.0,
                amp: 0.55,
                from: 1_500.0 * b,
                to: 380.0 * b,
                q: 0.8,
                shape: Shape::Hump(0.18),
            });
            for (at, hz) in [(70.0, 1_900.0), (128.0, 1_350.0), (171.0, 2_300.0), (236.0, 1_600.0)] {
                c.tick(at, 0.18, hz * b, 1.6);
            }
            c.tick(300.0, 0.8, 4_300.0 * b, 0.9);
            c.knock(300.0, 0.5, b, &[(1_480.0, 0.8, 5.0), (2_870.0, 0.5, 3.0)]);
            c.glide(304.0, 260.0, &[0.12, 0.05], |x| {
                (A5 * 2_f32.powf(-1.6 * x), rise(x, 0.03) * (-5.0 * x).exp())
            });
        }
        Sound::LowBattery => {
            c.tick(1.0, 0.12, 3_400.0 * b, 1.0);
            c.glass(1.5, FS5 * t, 0.4, 46.0);
        }
        Sound::IntroBed => bed(c),
        Sound::NodePing(index) => {
            c.tick(1.0, 0.12, 5_200.0 * b, 0.8);
            let note = ping_pitch(index) * t;
            c.glass(1.5, note, 0.5, 260.0);
            // The octave below gives the ping a body on small speakers without moving its pitch.
            c.ring(1.5, note * 0.5, 0.07, 6.0, 200.0);
        }
        Sound::TraceSweep => {
            c.noise(Noise {
                at: 0.0,
                len: 1_250.0,
                amp: 0.5,
                from: 420.0 * b,
                to: 4_400.0 * b,
                q: 2.6,
                shape: Shape::Hump(0.68),
            });
            // The current inside the line, an octave of the key from end to end.
            c.glide(0.0, 1_250.0, &[0.05, 0.012], |x| {
                let eased = x * x * (3.0 - 2.0 * x);
                (D5 * 2_f32.powf(eased), (std::f32::consts::PI * x.powf(1.4)).sin().max(0.0).powi(2))
            });
        }
        Sound::LogoChord => {
            // The first lead seating again, now with the whole network behind it.
            c.tick(1.0, 0.35, 4_200.0 * b, 1.0);
            c.knock(1.0, 0.4, b, &[(A3, 1.0, 18.0), (1_260.0, 0.3, 5.0), (3_310.0, 0.2, 3.0)]);
            let chord = [
                (D3, 0.34, 1_000.0),
                (A3, 0.30, 950.0),
                (D4, 0.30, 900.0),
                (FS4, 0.22, 850.0),
                (A4, 0.20, 800.0),
                (E5, 0.10, 700.0),
            ];
            for (n, (hz, amp, decay)) in chord.into_iter().enumerate() {
                let at = 6.0 + n as f32 * 16.0;
                c.ring(at, hz, amp, 9.0, decay);
                c.ring(at, hz * 1.0013, amp * 0.5, 14.0, decay * 0.9);
                c.ring(at, hz * 2.0, amp * 0.20, 5.0, decay * 0.4);
                c.ring(at, hz * 3.0, amp * 0.07, 3.0, decay * 0.2);
            }
            c.glass(120.0, D6, 0.13, 620.0);
            c.glass(135.0, A6, 0.04, 420.0);
        }
    }
}

/// Undo and redo: two dry wooden notes, one step apart.
fn step(c: &mut Canvas, b: f32, notes: [f32; 2]) {
    for (n, hz) in notes.into_iter().enumerate() {
        let at = 1.0 + n as f32 * 56.0;
        c.tick(at, 0.28, 2_900.0 * b, 1.2);
        // A bar of wood: overtones near four and nine times the note.
        c.knock(at, 0.8, 1.0, &[(hz, 1.0, 13.0), (hz * 3.93, 0.18, 4.0), (hz * 0.5, 0.35, 12.0)]);
    }
}

/// A drawer on runners.
fn slide(c: &mut Canvas, at: f32, len: f32, amp: f32, (from, to): (f32, f32), top: f32) {
    c.noise(Noise { at, len, amp, from, to, q: 1.1, shape: Shape::Hump(top) });
}

fn rise(x: f32, over: f32) -> f32 {
    let x = (x / over).min(1.0);
    x * x * (3.0 - 2.0 * x)
}

/// The bed: an open fifth that swells for six seconds, then falls away under the chord.
fn bed(c: &mut Canvas) {
    // Higher partials arrive later, so it brightens as it grows. Each is a slightly
    // detuned pair, which drifts slowly instead of standing still.
    let layers = [
        (D2, 0.30, 0.00),
        (A2, 0.26, 0.04),
        (D3, 0.30, 0.08),
        (A3, 0.20, 0.18),
        (D4, 0.17, 0.26),
        (FS4, 0.08, 0.40),
        (A4, 0.08, 0.44),
        (E5, 0.018, 0.52),
        (FS5, 0.012, 0.56),
    ];
    for (n, (hz, amp, enters)) in layers.into_iter().enumerate() {
        let apart = 0.16 + 0.05 * n as f32;
        for side in [-0.5, 0.5] {
            c.glide(0.0, 9_000.0, &[1.0, 0.10], |x| {
                let swell = rise((x - enters).max(0.0), 0.68 - enters).powf(1.3);
                let fall = 1.0 - rise((x - 0.70).max(0.0), 0.30);
                (hz + side * apart, amp * swell * fall)
            });
        }
    }
    // Air in the room.
    c.noise(Noise {
        at: 0.0,
        len: 8_800.0,
        amp: 0.05,
        from: 240.0,
        to: 1_100.0,
        q: 0.7,
        shape: Shape::Hump(0.7),
    });
}

fn ping_pitch(index: u8) -> f32 {
    let top = NODE_PINGS - 1;
    let along = index % (top * 2);
    let degree = if along <= top { along } else { top * 2 - along };
    D5 * 2_f32.powf(SCALE[usize::from(degree)] / 12.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::{loudness, peak};

    const RATE: u32 = 48_000;

    fn every_sound() -> impl Iterator<Item = Sound> {
        Sound::ALL.into_iter().chain((1..NODE_PINGS).map(Sound::NodePing))
    }

    #[test]
    fn every_take_is_finite_and_leaves_headroom() {
        for sound in every_sound() {
            for take in [0, 1, 2, 7, 1_000, u32::MAX] {
                let samples = render(sound, Variation(take), RATE);
                assert!(samples.iter().all(|s| s.is_finite()), "{sound:?} take {take}");
                assert!(peak(&samples) <= crate::synth::CEILING + 1e-4, "{sound:?} take {take}");
                assert!(peak(&samples) > 0.0, "{sound:?} take {take} is silent");
            }
        }
    }

    #[test]
    fn sounds_start_and_end_in_silence_with_no_offset() {
        for sound in every_sound() {
            let samples = render(sound, Variation(3), RATE);
            let top = peak(&samples);
            let edge = RATE as usize / 5_000;
            assert_eq!(samples.first(), Some(&0.0), "{sound:?}");
            assert_eq!(samples.last(), Some(&0.0), "{sound:?}");
            assert!(peak(&samples[..edge]) < top * 0.02, "{sound:?} starts with a click");
            assert!(peak(&samples[samples.len() - edge..]) < top * 0.002, "{sound:?} ends with a click");
            let offset = samples.iter().sum::<f32>() / samples.len() as f32;
            assert!(offset.abs() < top * 0.005, "{sound:?} offset {offset}");
        }
    }

    #[test]
    fn interface_sounds_stay_short() {
        for sound in every_sound() {
            let ms = render(sound, Variation(0), RATE).len() / (RATE as usize / 1000);
            assert!(ms <= if sound.is_intro() { 9_000 } else { 700 }, "{sound:?} lasts {ms} ms");
        }
    }

    #[test]
    fn levels_match_the_plan_at_any_rate() {
        for sound in every_sound() {
            for rate in [44_100, RATE, 96_000] {
                let samples = render(sound, Variation(0), rate);
                let level = loudness(&samples, rate);
                assert!((level - sound.spec().loudness).abs() < 1.0, "{sound:?} at {rate}: {level}");
            }
        }
    }

    #[test]
    fn hover_is_the_quietest_sound() {
        let hover = Sound::Hover.spec().loudness;
        assert!(Sound::ALL.into_iter().all(|s| s == Sound::Hover || s.spec().loudness > hover + 6.0));
    }

    #[test]
    fn neighbouring_takes_differ_and_the_same_take_repeats_exactly() {
        for sound in Sound::ALL {
            let take = |n| render(sound, Variation(n), RATE);
            assert_eq!(take(4), take(4));
            assert_ne!(take(4), take(5), "{sound:?}");
        }
        for n in 0..500 {
            let ((a, _), (b, _)) = (Variation(n).spread(), Variation(n + 1).spread());
            assert!((a - b).abs() > 0.4, "takes {n} and {} are too alike", n + 1);
        }
    }

    #[test]
    fn node_pings_climb_the_scale_then_turn_back() {
        for n in 1..NODE_PINGS {
            assert!(ping_pitch(n) > ping_pitch(n - 1));
        }
        assert_eq!(ping_pitch(NODE_PINGS), ping_pitch(NODE_PINGS - 2));
        assert!((0..=u8::MAX).all(|n| (D5..=D5 * 4.0).contains(&ping_pitch(n))));
    }

    #[test]
    fn odd_sample_rates_do_not_break_it() {
        for rate in [0, 1, 7_999, 384_001, u32::MAX] {
            assert!(render(Sound::Connect, Variation(0), rate).is_empty());
        }
        for rate in [8_000, 11_025, 22_050, 192_000, 384_000] {
            for sound in Sound::ALL.into_iter().filter(|s| *s != Sound::IntroBed) {
                assert!(render(sound, Variation(1), rate).iter().all(|s| s.is_finite()), "{sound:?} {rate}");
            }
        }
    }
}
