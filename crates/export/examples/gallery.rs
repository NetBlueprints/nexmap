//! Writes an invented design in every format to a folder.
//!
//! `cargo run -p nexmap-export --release --example gallery -- <folder>`

use std::{collections::HashMap, error::Error, fs, path::PathBuf, time::Instant};

use nexmap_engine::LengthUnit;
use nexmap_export::{
    Export, config, csv,
    diagram::{self, DiagramOptions},
    document,
    labels::{self, Fields, Job, JobOptions, Kind, LabelScope, Stock, Style},
    package::{self, PackageOptions},
    pages::{self, Pages, PdfOptions},
    racks::{self, ElevationOptions},
    sheet::{Page, Paper},
    viewer,
};
use nexmap_model::Projection;
use nexmap_plan::colour::ColourBy;

#[path = "../src/testing.rs"]
mod testing;

fn main() -> Result<(), Box<dyn Error>> {
    let folder = PathBuf::from(std::env::args().nth(1).ok_or("Give a folder to write to.")?);
    fs::create_dir_all(&folder)?;
    let save = |name: &str, export: Export| -> Result<(), Box<dyn Error>> {
        println!("{name:<34} {:>8} KB  {}", export.bytes.len() / 1024, export.file_name);
        export.notes.iter().for_each(|n| println!("    {n}"));
        Ok(fs::write(folder.join(name), export.bytes)?)
    };
    let design = testing::office();
    let plain = DiagramOptions { date: "2026-03-14".into(), ..Default::default() };
    let start = Instant::now();

    save("diagram.svg", diagram::svg(&design, &plain))?;
    save("diagram.png", diagram::png(&design, &plain, 2.)?)?;
    save("diagram.jpg", diagram::jpg(&design, &plain, 1., 90)?)?;
    let iso = DiagramOptions { projection: Projection::Iso, ..plain.clone() };
    save("diagram-iso.png", diagram::png(&design, &iso, 2.)?)?;
    let blueprint = DiagramOptions { projection: Projection::Blueprint, ..plain.clone() };
    save("diagram-blueprint.png", diagram::png(&design, &blueprint, 2.)?)?;
    let vlans = DiagramOptions { colour_by: Some(ColourBy::Vlan), ..plain.clone() };
    save("diagram-vlan.png", diagram::png(&design, &vlans, 2.)?)?;
    let risks = DiagramOptions { risks: true, ground: None, ..plain.clone() };
    save("diagram-risks-clear.png", diagram::png(&design, &risks, 2.)?)?;
    let dark =
        DiagramOptions { colour_by: Some(ColourBy::Location), ground: Some([10, 10, 10]), ..plain.clone() };
    save("diagram-dark.png", diagram::png(&design, &dark, 2.)?)?;

    let wide = Page { paper: Paper::A4, landscape: true };
    for (name, pages, options) in [
        ("diagram.pdf", Pages::One, &plain),
        ("diagram-blueprint.pdf", Pages::One, &blueprint),
        ("diagram-areas.pdf", Pages::Areas, &plain),
        ("diagram-sheets.pdf", Pages::Sheets, &vlans),
    ] {
        save(name, pages::pdf(&design, options, &PdfOptions { page: wide, pages }))?;
    }

    // Letters that the document's own fonts lack.
    let mut world = design.clone();
    for (id, name) in [
        ("core-01", "東京 コア"),
        ("core-02", "العربية"),
        ("fw-01", "Łódź Ελλάδα Київ"),
        ("fw-02", "한국 🙂"),
    ] {
        world.devices.update(id, |d| d.name = name.into());
    }
    let one = PdfOptions { page: wide, pages: Pages::One };
    save("diagram-letters.pdf", pages::pdf(&world, &plain, &one))?;
    save("viewer.html", viewer::html(&design, &plain))?;
    save("documentation.html", document::html(&design, &plain))?;
    save("documentation.md", document::markdown(&design, "2026-03-14"))?;
    let (whole, all) = (diagram::Scope::Whole, nexmap_rack::schedules::Scope::All);
    save("inventory.csv", csv::inventory(&design, &whole))?;
    save("links.csv", csv::links(&design, &whole))?;
    save("rules.csv", csv::rules(&design))?;
    save("cables.csv", csv::cable_schedule(&design, all, LengthUnit::Metres))?;
    save("power-cords.csv", csv::power_cords(&design, all))?;
    save("power-strips.csv", csv::power_sources(&design, all))?;
    save("bill-of-materials.csv", csv::bill_of_materials(&design, all))?;

    let front = ElevationOptions::default();
    let mut noted = design.clone();
    use nexmap_rack::notes::{self, Written};
    let body = "The spare is in the store room.\nCall the night desk first.";
    notes::add(&mut noted, "ra", Some(&"core-01".into()), "Swap on Friday", body);
    notes::add(&mut noted, "ra", Some(&"ups-01".into()), "Battery due in May", "");
    notes::add_written(&mut noted, "ra", Written::TitleBlock);
    notes::add_written(&mut noted, "ra", Written::Legend);
    save("rack-notes.png", racks::elevation_png(&noted, all, &front, 0.8)?)?;
    save("rack-notes.pdf", racks::elevation_pdf(&noted, all, &front, Paper::A4))?;
    save("rack.png", racks::elevation_png(&design, all, &front, 0.8)?)?;
    save("rack.svg", racks::elevation_svg(&design, all, &front))?;
    save("rack.pdf", racks::elevation_pdf(&design, all, &front, Paper::A4))?;
    save(
        "install-packet.pdf",
        racks::install_packet(&design, all, Paper::A4, "2026-03-14", LengthUnit::Metres),
    )?;

    let fields = Fields { qr: true, ..Fields::default() };
    let every = LabelScope::All;
    for (name, kind, stock, style) in [
        ("labels-cables.pdf", Kind::Cables, Stock::Sheet(labels::sheets()[1]), Style::Flat),
        ("labels-flags.pdf", Kind::Cables, Stock::Sheet(labels::sheets()[5]), Style::Flag),
        ("labels-devices.pdf", Kind::Devices, Stock::Sheet(labels::sheets()[0]), Style::Flat),
        ("labels-tape.pdf", Kind::Ports, Stock::Tape(labels::tapes()[1]), Style::Flat),
    ] {
        let items = labels::labels(&design, kind, &every, fields, false);
        let job = Job::new(&items, JobOptions { style, ..JobOptions::new(stock) });
        save(name, labels::pdf(&design, &job).ok_or("There is nothing to label.")?)?;
    }

    save("configs.zip", config::all_configs(&design, &HashMap::new())?)?;
    let options = PackageOptions { diagram: plain, ..PackageOptions::default() };
    save("handoff.zip", package::handoff(&design, &options)?)?;

    println!("done in {:?}", start.elapsed());
    Ok(())
}
