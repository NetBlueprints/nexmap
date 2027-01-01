//! Writes an invented design in every format to a folder.
//!
//! `cargo run -p nexmap-export --release --example gallery -- <folder> [logo] [logo for dark]`

use std::{collections::HashMap, error::Error, fs, path::PathBuf, time::Instant};

use nexmap_engine::LengthUnit;
use nexmap_export::{
    Export, config, csv,
    diagram::{self, DiagramOptions},
    document, floors,
    labels::{self, Fields, Job, JobOptions, Kind, LabelScope, Stock, Style},
    logo::Mark,
    package::{self, PackageOptions},
    pages::{self, Pages, PdfOptions},
    racks::{self, ElevationOptions},
    sheet::{Page, Paper},
    viewer,
};
use nexmap_model::{Logos, Picture, Projection};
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
    let mut design = testing::office();
    let picture = |n: usize| -> Result<Option<Picture>, Box<dyn Error>> {
        let Some(path) = std::env::args().nth(n).filter(|p| p != "-") else { return Ok(None) };
        let made = nexmap_images::take_in(nexmap_images::Source::File(path.into()), &Default::default())?;
        made.notes.iter().for_each(|note| println!("logo: {note}"));
        Ok(Some(Picture {
            id: made.id.into(),
            href: made.href.into(),
            width: made.width,
            height: made.height,
        }))
    };
    let mut logos = Logos { light: picture(2)?, dark: picture(3)?, organisation: String::new() };
    if logos.has_picture() {
        logos.organisation = "Kestrel Harbour Works".into();
    }
    design.set_logos(&logos);
    let design = design;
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
    let cables = DiagramOptions { colour_by: Some(ColourBy::Cable), ..plain.clone() };
    save("diagram-cable.png", diagram::png(&design, &cables, 2.)?)?;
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
    save("bill-of-materials.csv", csv::bill_of_materials(&design, all, LengthUnit::Metres))?;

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
        racks::install_packet(&design, all, Paper::A4, "2026-03-14", &Default::default(), LengthUnit::Metres),
    )?;

    let floor = floors::FloorOptions { date: "2026-03-14".into(), ..Default::default() };
    let office = nexmap_ground::samples::drawn();
    save("floor.png", floors::png(&office, &floor, 2.)?)?;
    save("floor.svg", floors::svg(&office, &floor)?)?;
    save("floor.pdf", floors::pdf(&office, &floor))?;
    let bare = floors::FloorOptions { names: false, picture: false, ..floor.clone() };
    save("floor-no-names.pdf", floors::pdf(&office, &bare))?;
    save("floor-large.pdf", floors::pdf(&nexmap_ground::samples::large(), &floor))?;
    save("floor-large.png", floors::png(&nexmap_ground::samples::large(), &floor, 1.)?)?;

    // Racks in several areas, on the floor and on walls.
    let mut school = nexmap_model::Document::new("Alder School");
    let site = nexmap_rack::templates::template("site-school").ok_or("The school is gone.")?;
    site.add_to(&mut school);
    let unmeasured = school.rack_cables.iter().find(|c| c.label.as_deref() == Some("T-05"));
    if let Some(id) = unmeasured.map(|c| c.id.clone()) {
        school.rack_cables.update(id.as_str(), |c| c.length_ft = None);
    }
    let hall = school.locations.iter().find(|l| l.name == "Sports hall").map(|l| l.id.clone());
    if let Some(id) = &hall {
        school.locations.update(id.as_str(), |l| l.color = Some("#9333ea".into()));
    }
    let metres = ElevationOptions { unit: LengthUnit::Metres, ..front.clone() };
    save("areas.png", racks::elevation_png(&school, all, &metres, 0.5)?)?;
    save("areas.pdf", racks::elevation_pdf(&school, all, &metres, Paper::A4))?;
    save(
        "areas-packet.pdf",
        racks::install_packet(&school, all, Paper::A4, "2026-03-14", &Default::default(), LengthUnit::Metres),
    )?;
    let one = nexmap_rack::schedules::Scope::Area(hall.as_ref().map(|id| id.as_str()));
    save("area.pdf", racks::elevation_pdf(&school, one, &metres, Paper::A4))?;
    let mut yard = nexmap_model::Document::new("Osprey Yard");
    nexmap_rack::templates::template("site-warehouse").ok_or("The yard is gone.")?.add_to(&mut yard);
    save("yard.png", racks::elevation_png(&yard, all, &metres, 0.5)?)?;
    // Vertical brackets, one each way.
    let mut flat = nexmap_model::Document::new("Tern Street shop");
    let _ = nexmap_rack::templates::template("office-idf-12u").and_then(|t| t.add_to(&mut flat));
    for facing in nexmap_rack::mounting::Facing::ALL {
        let made = nexmap_rack::templates::template("counter-bracket-5u").and_then(|t| t.add_to(&mut flat));
        if let Some(rack) = made {
            flat.racks.update(rack.as_str(), |r| {
                (r.post_type, r.name) = (Some(facing.post_type()), facing.label().to_owned());
            });
        }
    }
    save("brackets.png", racks::elevation_png(&flat, all, &metres, 0.5)?)?;
    save("brackets.pdf", racks::elevation_pdf(&flat, all, &metres, Paper::A4))?;
    save("yard.pdf", racks::elevation_pdf(&yard, all, &metres, Paper::A4))?;
    save("areas.csv", csv::areas(&school))?;
    save("areas.html", document::html(&school, &plain))?;

    let fields = Fields { qr: true, ..Fields::default() };
    let every = LabelScope::All;
    let logo = Mark::of(&design, None);
    for (name, kind, stock, style) in [
        ("labels-cables.pdf", Kind::Cables, Stock::Sheet(labels::sheets()[1]), Style::Flat),
        ("labels-flags.pdf", Kind::Cables, Stock::Sheet(labels::sheets()[5]), Style::Flag),
        ("labels-devices.pdf", Kind::Devices, Stock::Sheet(labels::sheets()[0]), Style::Flat),
        ("labels-tape.pdf", Kind::Ports, Stock::Tape(labels::tapes()[1]), Style::Flat),
    ] {
        let items = labels::labels(&design, kind, &every, fields, false);
        let job = Job::new(&items, JobOptions { style, logo: logo.clone(), ..JobOptions::new(stock) });
        save(name, labels::pdf(&design, &job).ok_or("There is nothing to label.")?)?;
    }

    save("configs.zip", config::all_configs(&design, &HashMap::new())?)?;
    let options = PackageOptions { diagram: plain, ..PackageOptions::default() };
    save("handoff.zip", package::handoff(&design, &options)?)?;

    println!("done in {:?}", start.elapsed());
    Ok(())
}
