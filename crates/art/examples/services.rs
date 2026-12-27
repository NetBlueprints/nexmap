//! Writes a sheet of the service symbols as SVG, to look them over while drawing.
//!
//! `cargo run -p nexmap-art --example services -- <file> [first] [count]`

use std::fmt::Write as _;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let file = args.next().ok_or("usage: services <file> [first] [count]")?;
    let first = args.next().and_then(|n| n.parse().ok()).unwrap_or(0usize);
    let count = args.next().and_then(|n| n.parse().ok()).unwrap_or(usize::MAX);
    let all: Vec<_> = nexmap_art::service::symbols().iter().skip(first).take(count).collect();
    let (across, wide, high) = (10, 150, 112);
    let (w, h) = (across * wide, all.len().div_ceil(across) * high);
    let mut out = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" color="#f4f4f4"><rect width="100%" height="100%" fill="#0a0a0a"/>"##
    );
    for (i, symbol) in all.iter().enumerate() {
        let (x, y) = (i % across * wide, i / across * high);
        let whole = symbol.svg();
        let inner = whole.split_once('>').map_or("", |s| s.1).trim_end_matches("</svg>");
        for (dx, dy, side) in [(14., 10., 64.), (90., 14., 32.), (92., 56., 16.)] {
            write!(
                out,
                r#"<g transform="translate({} {}) scale({})">{inner}</g>"#,
                x as f32 + dx,
                y as f32 + dy,
                side / 24.
            )?;
        }
        write!(
            out,
            r##"<text x="{}" y="{}" font-size="11" font-family="Geist, sans-serif" fill="#a1a1a1">{}</text>"##,
            x + 12,
            y + 96,
            symbol.slug
        )?;
    }
    std::fs::write(file, out + "</svg>")?;
    println!("{} symbols", all.len());
    Ok(())
}
