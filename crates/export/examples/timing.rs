//! Times the diagram exports on a design with 500 devices.
//!
//! `cargo run -p nexmap-export --release --example timing`

use std::{error::Error, time::Instant};

use nexmap_export::{
    diagram::{self, DiagramOptions},
    document,
    pages::{self, Pages, PdfOptions},
    viewer,
};
use nexmap_model::{Device, DeviceType, Document, Link};

fn design(count: usize) -> Document {
    let mut d = Document::new("Timing");
    let Some(layer) = d.layers.at(0).map(|l| l.id.clone()) else { return d };
    let mut last = Vec::new();
    for i in 0..count {
        let kind = DeviceType::ALL[i % (DeviceType::ALL.len() - 1)].clone();
        let (x, y) = ((i % 25) as f64 * 170., (i / 25) as f64 * 170.);
        let device = Device { name: format!("device-{i:03}"), ..Device::new(kind, x, y, layer.clone()) };
        last.push(device.id.clone());
        d.devices.insert(device);
        for to in [i.checked_sub(1), i.checked_sub(25)].into_iter().flatten() {
            let mut link = Link::new(last[i].clone(), last[to].clone(), layer.clone());
            link.source_interface = Some(format!("Gi1/0/{}", i % 48));
            link.target_interface = Some(format!("Te1/1/{}", to % 4));
            link.vlan = Some("10,20,30".into());
            d.links.insert(link);
        }
    }
    d
}

fn main() -> Result<(), Box<dyn Error>> {
    let count = std::env::args().nth(1).and_then(|n| n.parse().ok()).unwrap_or(500);
    let d = design(count);
    let options = DiagramOptions::default();
    println!("{} devices, {} links", d.devices.len(), d.links.len());
    // The second run shows the time without loading fonts and models.
    for _ in 0..2 {
        let time = |name: &str, bytes: usize, start: Instant| {
            println!("  {name:<16} {:>8.1} ms {:>7} KB", start.elapsed().as_secs_f64() * 1000., bytes / 1024);
        };
        let start = Instant::now();
        time("SVG", diagram::svg(&d, &options).bytes.len(), start);
        let start = Instant::now();
        let png = diagram::png(&d, &options, 2.)?;
        time("PNG at 2×", png.bytes.len(), start);
        for (name, pages) in [("PDF, one page", Pages::One), ("PDF, sheets", Pages::Sheets)] {
            let start = Instant::now();
            let bytes = pages::pdf(&d, &options, &PdfOptions { pages, ..Default::default() }).bytes.len();
            time(name, bytes, start);
        }
        let start = Instant::now();
        time("viewer", viewer::html(&d, &options).bytes.len(), start);
        let start = Instant::now();
        time("documentation", document::html(&d, &options).bytes.len(), start);
    }
    Ok(())
}
