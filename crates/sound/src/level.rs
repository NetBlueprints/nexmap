//! Measuring how loud something is.

/// The largest absolute sample.
pub fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |top, s| top.max(s.abs()))
}

/// Perceived level in dB: the loudest 200 ms after the ITU-R BS.1770 frequency weighting.
///
/// The standard's own 400 ms window under-reads clicks; the ear adds up sound over
/// roughly 200 ms, so ticks and tones can be balanced on one scale. Shorter sounds
/// count as padded with silence. Silence returns negative infinity.
pub fn loudness(samples: &[f32], sample_rate: u32) -> f32 {
    if sample_rate == 0 {
        return f32::NEG_INFINITY;
    }
    let rate = f64::from(sample_rate);
    let mut shelf = Biquad::high_shelf(rate);
    let mut high_pass = Biquad::high_pass(rate);
    let energy: Vec<f64> = samples.iter().map(|s| high_pass.run(shelf.run(f64::from(*s))).powi(2)).collect();

    let window = (sample_rate / 5).max(1) as usize;
    let (mut sum, mut loudest) = (0.0_f64, 0.0_f64);
    for (i, e) in energy.iter().enumerate() {
        sum += e;
        if let Some(gone) = i.checked_sub(window) {
            sum -= energy[gone];
        }
        loudest = loudest.max(sum);
    }
    if loudest <= 0.0 {
        return f32::NEG_INFINITY;
    }
    (10.0 * (loudest / window as f64).log10() - 0.691) as f32
}

struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}

impl Biquad {
    /// The head-diffraction shelf from BS.1770, worked out for any rate.
    fn high_shelf(rate: f64) -> Self {
        let k = warp(1_681.974_450_955_533, rate);
        let q = 0.707_175_236_955_419_6;
        let vh = 10_f64.powf(3.999_843_853_973_347 / 20.0);
        let vb = vh.powf(0.499_666_774_154_541_6);
        let a0 = 1.0 + k / q + k * k;
        Self {
            b: [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0],
            a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
            z: [0.0; 2],
        }
    }

    fn high_pass(rate: f64) -> Self {
        let k = warp(38.135_470_876_024_44, rate);
        let q = 0.500_327_037_323_877_3;
        let a0 = 1.0 + k / q + k * k;
        Self { b: [1.0, -2.0, 1.0], a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0], z: [0.0; 2] }
    }

    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

fn warp(hz: f64, rate: f64) -> f64 {
    (std::f64::consts::PI * hz.min(rate * 0.45) / rate).tan()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_scale_1k_sine_reads_minus_three() {
        // The calibration point given in BS.1770: -3.01 for a 997 Hz sine in one channel.
        for rate in [44_100, 48_000, 96_000] {
            let sine: Vec<f32> =
                (0..rate).map(|i| (i as f32 / rate as f32 * 997.0 * std::f32::consts::TAU).sin()).collect();
            assert!((loudness(&sine, rate) + 3.01).abs() < 0.1, "at {rate}");
        }
    }

    #[test]
    fn silence_and_nothing_are_negative_infinity() {
        assert_eq!(loudness(&[], 48_000), f32::NEG_INFINITY);
        assert_eq!(loudness(&[0.0; 100], 48_000), f32::NEG_INFINITY);
        assert_eq!(loudness(&[1.0; 100], 0), f32::NEG_INFINITY);
    }
}
