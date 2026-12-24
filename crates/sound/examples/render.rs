//! Writes every sound as a WAV file: `cargo run -p nexmap-sound --example render -- <dir>`.

use nexmap_sound::{INTRO_SCORE, NODE_PINGS, Sound, Variation, loudness, peak, render, render_intro};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const RATE: u32 = 48_000;

fn main() -> io::Result<()> {
    let Some(dir) = std::env::args_os().nth(1).map(PathBuf::from) else {
        return Err(io::Error::other("Give a folder to write to."));
    };
    std::fs::create_dir_all(&dir)?;
    println!(
        "{:<14}{:>8}{:>10}{:>11}{:>11}{:>10}",
        "sound", "ms", "peak dB", "loudness", "attack ms", "centre"
    );
    for sound in Sound::ALL {
        save(&dir, sound.name(), &render(sound, Variation(0), RATE))?;
    }
    for n in 1..NODE_PINGS {
        save(&dir, &format!("node_ping_{n}"), &render(Sound::NodePing(n), Variation(0), RATE))?;
    }
    save(&dir, "intro", &render_intro(RATE))?;
    println!("The intro has {} cues.", INTRO_SCORE.len());

    // Eight takes in a row, to check that repeats vary.
    for sound in [Sound::Press, Sound::Place, Sound::Connect] {
        let mut row = Vec::new();
        for take in 1..=8 {
            row.extend(render(sound, Variation(take), RATE));
            row.extend(std::iter::repeat_n(0.0, RATE as usize / 12));
        }
        save(&dir, &format!("{}_repeats", sound.name()), &row)?;
    }
    Ok(())
}

fn save(dir: &Path, name: &str, samples: &[f32]) -> io::Result<()> {
    let top = peak(samples);
    let attack = samples.iter().position(|s| s.abs() >= top * 0.9).unwrap_or(0);
    println!(
        "{name:<18}{:>4}{:>10.1}{:>11.1}{:>11.1}{:>10.0}",
        samples.len() * 1000 / RATE as usize,
        20.0 * top.log10(),
        loudness(samples, RATE),
        attack as f32 * 1000.0 / RATE as f32,
        centre(samples),
    );
    let mut file = io::BufWriter::new(std::fs::File::create(dir.join(format!("{name}.wav")))?);
    let bytes = samples.len() as u32 * 4;
    file.write_all(b"RIFF")?;
    file.write_all(&(36 + bytes).to_le_bytes())?;
    file.write_all(b"WAVEfmt ")?;
    file.write_all(&16_u32.to_le_bytes())?;
    // 32-bit float, one channel.
    file.write_all(&3_u16.to_le_bytes())?;
    file.write_all(&1_u16.to_le_bytes())?;
    file.write_all(&RATE.to_le_bytes())?;
    file.write_all(&(RATE * 4).to_le_bytes())?;
    file.write_all(&4_u16.to_le_bytes())?;
    file.write_all(&32_u16.to_le_bytes())?;
    file.write_all(b"data")?;
    file.write_all(&bytes.to_le_bytes())?;
    for sample in samples {
        file.write_all(&sample.to_le_bytes())?;
    }
    file.flush()
}

/// The effective centre frequency in hertz, from how fast the samples change against how large they are.
fn centre(samples: &[f32]) -> f32 {
    let size: f32 = samples.iter().map(|s| s * s).sum();
    let change: f32 = samples.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
    let half_step = (change / size.max(1e-12)).sqrt() / 2.0;
    half_step.min(1.0).asin() * RATE as f32 / std::f32::consts::PI
}
