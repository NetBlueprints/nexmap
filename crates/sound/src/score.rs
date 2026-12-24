//! When the first-launch pieces fall.

use crate::catalogue::Sound;
use crate::voices::{Variation, render};

/// How long the first-launch sequence lasts, tail included.
pub const INTRO_LENGTH_MS: u32 = 9_200;

/// A ready-made timeline for the first launch: milliseconds from the start, and what to play.
///
/// The interface may follow it, or trigger the pieces from its own animation.
pub const INTRO_SCORE: [(u32, Sound); 14] = [
    (0, Sound::IntroBed),
    (900, Sound::NodePing(0)),
    (1_500, Sound::NodePing(3)),
    (2_000, Sound::NodePing(2)),
    (2_450, Sound::NodePing(5)),
    (2_850, Sound::NodePing(4)),
    (3_200, Sound::NodePing(7)),
    (3_500, Sound::NodePing(6)),
    (3_760, Sound::NodePing(8)),
    (4_000, Sound::NodePing(9)),
    (4_300, Sound::TraceSweep),
    (5_050, Sound::NodePing(5)),
    (5_350, Sound::NodePing(8)),
    (6_100, Sound::LogoChord),
];

/// Mixes the whole of [`INTRO_SCORE`] into one take, for listening to or testing.
pub fn render_intro(sample_rate: u32) -> Vec<f32> {
    let at = |ms: u32| (u64::from(ms) * u64::from(sample_rate) / 1000) as usize;
    let mut mix = Vec::new();
    for (take, (ms, sound)) in (0..).zip(INTRO_SCORE) {
        let samples = render(sound, Variation(take), sample_rate);
        if samples.is_empty() {
            return Vec::new();
        }
        if mix.is_empty() {
            mix = vec![0.0; at(INTRO_LENGTH_MS)];
        }
        for (out, s) in mix.iter_mut().skip(at(ms)).zip(samples) {
            *out += s;
        }
    }
    mix
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::peak;

    #[test]
    fn the_first_launch_mix_stays_clear_of_the_limiter_and_ends_silent() {
        let mix = render_intro(48_000);
        assert_eq!(mix.len(), 48 * INTRO_LENGTH_MS as usize);
        assert!(peak(&mix) < crate::mixer::KNEE, "peak {}", peak(&mix));
        assert!(peak(&mix[mix.len() - 48..]) < 1e-3);
    }

    #[test]
    fn every_piece_fits_inside_the_sequence() {
        for (ms, sound) in INTRO_SCORE {
            assert!(sound.is_intro());
            assert!(ms + sound.spec().length_ms <= INTRO_LENGTH_MS, "{sound:?} at {ms}");
        }
    }
}
