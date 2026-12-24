//! The building blocks: ringing modes, filtered noise and gliding tones.

use crate::level::{loudness, peak};
use std::f32::consts::{PI, TAU};

/// No single sound may peak above this, leaving room for several at once.
pub(crate) const CEILING: f32 = 0.5;

/// How a stretch of noise rises and falls.
#[derive(Clone, Copy)]
pub(crate) enum Shape {
    /// Hits at once and dies away with this time constant.
    Burst(f32),
    /// Swells to a peak this far through (0 to 1) and falls away again.
    Hump(f32),
}

/// Band-passed noise whose centre moves from one pitch to another.
pub(crate) struct Noise {
    pub at: f32,
    pub len: f32,
    pub amp: f32,
    pub from: f32,
    pub to: f32,
    pub q: f32,
    pub shape: Shape,
}

/// A sound being built up. Times are in milliseconds, pitches in hertz.
pub(crate) struct Canvas {
    out: Vec<f32>,
    rate: f32,
    seed: u32,
}

impl Canvas {
    pub fn new(length_ms: u32, rate: u32, seed: u32) -> Self {
        let samples = u64::from(length_ms) * u64::from(rate) / 1000;
        // Xorshift needs a seed other than zero.
        let seed = seed.wrapping_mul(0x9E37_79B9) ^ 0x5EED_1E55;
        Self { out: vec![0.0; samples as usize], rate: rate as f32, seed: seed.max(1) }
    }

    fn index(&self, ms: f32) -> usize {
        (ms.max(0.0) * 0.001 * self.rate) as usize
    }

    fn audible(&self, hz: f32) -> bool {
        hz > 0.0 && hz < self.rate * 0.45
    }

    fn white(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// One mode of something struck: a sine that starts at zero, rises over `attack` and rings away.
    pub fn ring(&mut self, at: f32, hz: f32, amp: f32, attack: f32, decay: f32) {
        if !self.audible(hz) {
            return;
        }
        let start = self.index(at);
        let step = f64::from(hz / self.rate) * std::f64::consts::TAU;
        let (turn_sin, turn_cos) = step.sin_cos();
        let (mut s, mut c) = (0.0_f64, 1.0_f64);
        let fall = (-1.0 / (decay * 0.001 * self.rate)).exp();
        let rise = (-1.0 / (attack.max(0.05) * 0.001 * self.rate)).exp();
        let (mut level, mut lag) = (amp, 1.0_f32);
        for out in self.out.iter_mut().skip(start) {
            *out += s as f32 * level * (1.0 - lag);
            (s, c) = (s * turn_cos + c * turn_sin, c * turn_cos - s * turn_sin);
            level *= fall;
            lag *= rise;
            if level.abs() < 1e-6 {
                break;
            }
        }
    }

    /// A solid thing being hit: several modes at once, each `(hz, amp, decay)`.
    pub fn knock(&mut self, at: f32, amp: f32, pitch: f32, modes: &[(f32, f32, f32)]) {
        for &(hz, level, decay) in modes {
            self.ring(at, hz * pitch, amp * level, 0.25, decay);
        }
    }

    /// The bright scratch of two surfaces touching.
    pub fn tick(&mut self, at: f32, amp: f32, hz: f32, decay: f32) {
        self.noise(Noise { at, len: decay * 8.0, amp, from: hz, to: hz, q: 0.9, shape: Shape::Burst(decay) });
    }

    /// The signal ping: a small glass body, with overtones that vanish before the note does.
    pub fn glass(&mut self, at: f32, hz: f32, amp: f32, decay: f32) {
        self.ring(at, hz, amp, 1.2, decay);
        // A slightly sharp twin beats slowly against the note, as a real bell's two axes do.
        self.ring(at, hz * 1.0017, amp * 0.35, 1.2, decay * 0.8);
        self.ring(at, hz * 2.003, amp * 0.16, 0.8, decay * 0.45);
        self.ring(at, hz * 2.756, amp * 0.10, 0.5, decay * 0.16);
        self.ring(at, hz * 5.404, amp * 0.05, 0.3, decay * 0.05);
    }

    pub fn noise(&mut self, noise: Noise) {
        let start = self.index(noise.at);
        let count = self.index(noise.len);
        // White noise spreads its power up to half the sample rate, so a fixed band
        // gets quieter as the rate goes up unless this puts it back.
        let amp = noise.amp * (self.rate / 48_000.0).sqrt();
        let damping = 1.0 / noise.q.max(0.1);
        let (mut low, mut band) = (0.0_f32, 0.0_f32);
        for i in 0..count {
            let x = self.white();
            let Some(out_index) = Some(start + i).filter(|n| *n < self.out.len()) else { break };
            let through = i as f32 / count as f32;
            let hz = (noise.from * (noise.to / noise.from).powf(through)).min(self.rate * 0.45);
            let g = (PI * hz / self.rate).tan();
            let a = 1.0 / (1.0 + g * (g + damping));
            let high = x - low;
            let mid = a * (band + g * high);
            let bottom = low + g * mid;
            band = 2.0 * mid - band;
            low = 2.0 * bottom - low;

            let ms = i as f32 * 1000.0 / self.rate;
            let envelope = match noise.shape {
                Shape::Burst(decay) => (1.0 - (-ms / 0.15).exp()) * (-ms / decay).exp(),
                Shape::Hump(top) => {
                    let bent = if through < top {
                        through / top * 0.5
                    } else {
                        0.5 + (through - top) / (1.0 - top) * 0.5
                    };
                    (PI * bent).sin().powi(2)
                }
            };
            self.out[out_index] += mid * damping * amp * envelope;
        }
    }

    /// Adds a tone worked out sample by sample; `at_time` maps progress (0 to 1) to `(hz, level)`.
    pub fn glide(&mut self, at: f32, len: f32, overtones: &[f32], at_time: impl Fn(f32) -> (f32, f32)) {
        let start = self.index(at);
        let count = self.index(len);
        let mut phase = 0.0_f32;
        for (i, out) in self.out.iter_mut().skip(start).take(count).enumerate() {
            let (hz, level) = at_time(i as f32 / count as f32);
            for (n, amp) in overtones.iter().enumerate() {
                let multiple = (n + 1) as f32;
                if hz * multiple < self.rate * 0.45 {
                    *out += (phase * multiple).sin() * amp * level;
                }
            }
            phase = (phase + TAU * hz / self.rate) % TAU;
        }
    }

    /// Removes any offset, closes both ends and sets the level.
    pub fn finish(mut self, target: f32, gain_db: f32) -> Vec<f32> {
        // Below 30 Hz is wasted travel for a small speaker.
        let keep = (-TAU * 30.0 / self.rate).exp();
        let (mut before, mut y) = (0.0, 0.0);
        for s in &mut self.out {
            y = keep * (y + *s - before);
            before = *s;
            *s = y;
        }

        let count = self.out.len();
        let fade_in = self.index(0.4).min(count / 4).max(1);
        // A sixth of the length, but never so slow that the tail sounds turned down by hand.
        let fade_out = (count / 6).min(self.index(400.0)).max(1);
        for (i, s) in self.out.iter_mut().take(fade_in).enumerate() {
            *s *= i as f32 / fade_in as f32;
        }
        for (i, s) in self.out.iter_mut().rev().take(fade_out).enumerate() {
            *s *= (0.5 * PI * i as f32 / fade_out as f32).sin().powi(2);
        }

        let measured = loudness(&self.out, self.rate as u32);
        if !measured.is_finite() {
            return self.out;
        }
        let wanted = 10_f32.powf((target + gain_db - measured) / 20.0);
        let gain = wanted.min(CEILING / peak(&self.out).max(1e-9));
        for s in &mut self.out {
            *s *= gain;
        }
        self.out
    }
}
