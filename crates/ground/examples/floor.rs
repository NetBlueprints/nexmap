//! Draws a floor to SVG, to judge it by eye.
//!
//! `cargo run -p nexmap-ground --example floor -- <dir>`
//!
//! It writes the made-up office of the tests, empty and with a picture under it, with its
//! last room filled by "put all of this room here", and says the JSON of the plan.

#![allow(clippy::unwrap_used)]

use std::{env, fmt::Write as _, fs, io, path::PathBuf};

use nexmap_art::{Detail, Look, Theme, VIEW, hex, model, model_svg_parts};
use nexmap_engine::LengthUnit;
use nexmap_ground::{
    picture, placing,
    plans::{self, in_order},
    samples::{office, page},
    sheet::Sheet,
    units,
};
use nexmap_model::*;

/// How large a thing is drawn, in units of the plan.
fn size(what: &SpotThing) -> f64 {
    if what.kind == SpotKind::Rack { 100. } else { 90. }
}

/// Text that may hold anything.
fn safe(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;")
}

fn draw(doc: &Document, plan: &FloorPlan, theme: Theme) -> String {
    let sheet = Sheet::new(doc, &plan.id).unwrap();
    let (ink, page, accent) = (hex(theme.ink()), hex(theme.page()), hex(theme.accent()));
    let mut out = String::new();
    if let Some(lies) = &plan.picture
        && let Some(picture) = doc.picture(&lies.picture_id)
    {
        let _ = write!(
            out,
            r#"<image href="{}" width="{}" height="{}" opacity="0.55" transform="translate({} {}) rotate({}) scale({})"/>"#,
            picture.href,
            picture.width,
            picture.height,
            lies.x,
            lies.y,
            lies.turn.unwrap_or_default(),
            lies.scale
        );
    }
    let mut names = String::new();
    for room in &sheet.rooms {
        let corners: Vec<String> = room.outline.corners.iter().map(|p| format!("{},{}", p.x, p.y)).collect();
        let _ = write!(
            out,
            r#"<polygon points="{}" fill="{accent}" fill-opacity="0.06" stroke="{ink}" stroke-width="5" stroke-linejoin="round"/>"#,
            corners.join(" ")
        );
        let name = room.outline.location_id.as_ref().and_then(|id| doc.locations.get(id.as_str()));
        let name = name.map_or("Room without a name", |l| &l.name);
        let area = plan.metres_per_unit.map(|m| units::show_area(room.area * m * m, LengthUnit::Metres));
        let Point { x, y } = room.middle;
        let _ = write!(
            names,
            r#"<text x="{x}" y="{y}" font-size="26" text-anchor="middle" fill="{ink}" opacity="0.75">{} <tspan opacity="0.6">{}</tspan></text>"#,
            safe(name),
            area.unwrap_or_default()
        );
    }
    out += &names;
    for spot in &sheet.spots {
        let (side, turn) = (size(&spot.what), spot.turn.unwrap_or_default());
        let half = side / 2.;
        if spot.what.kind == SpotKind::Rack {
            let _ = write!(
                out,
                r#"<g transform="translate({} {}) rotate({turn})"><rect x="-30" y="-50" width="60" height="100" rx="4" fill="{page}" stroke="{ink}" stroke-width="4"/><path d="M-30 40H30M-22 -42V32M22 -42V32" stroke="{ink}" stroke-width="2.5"/></g>"#,
                spot.x, spot.y
            );
        } else {
            let device = doc.devices.get(spot.what.id.as_str()).unwrap();
            let kind = nexmap_art::Device::from_slug(device.device_type.as_str())
                .unwrap_or(nexmap_art::Device::Generic);
            let look = Look::named(kind, device.look.as_deref());
            let inner = model_svg_parts(model(look, Detail::Medium), theme, VIEW / side as f32);
            // The art has a view of its own, so the turn is shown beside it.
            let _ = write!(
                out,
                r#"<g transform="translate({} {})"><path d="M-9 -{half}L0 -{}L9 -{half}Z" fill="{accent}" transform="rotate({turn})"/><svg x="-{half}" y="-{half}" width="{side}" height="{side}" viewBox="0 0 {VIEW} {VIEW}">{inner}</svg></g>"#,
                spot.x,
                spot.y,
                half + 14.
            );
        }
        let _ = write!(
            out,
            r#"<text x="{}" y="{}" font-size="19" fill="{ink}" text-anchor="middle">{}</text>"#,
            spot.x,
            spot.y + half + 16.,
            safe(&placing::name(doc, &spot.what))
        );
    }
    let area = plans::bounds(doc, plan);
    let mut head = safe(&plans::title(doc, plan));
    if let Some(metres) = plan.metres_per_unit {
        let sides = [plan.width, plan.height].map(|n| units::show(n * metres, LengthUnit::Metres));
        let _ = write!(head, ", {} by {}", sides[0], sides[1]);
        // Two metres, to measure by.
        let (x, y, long) = (area.x + area.width - 40., area.y + area.height + 20., 2. / metres);
        let _ = write!(
            out,
            r#"<path d="M{} {y}v12h{long}v-12" fill="none" stroke="{ink}" stroke-width="3"/><text x="{}" y="{}" font-size="22" fill="{ink}" text-anchor="end">2 m</text>"#,
            x - long,
            x - long - 10.,
            y + 14.
        );
    }
    let (width, height) = (area.width + 40., area.height + 120.);
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="{} {} {width} {height}" font-family="Geist, sans-serif"><rect x="{}" y="{}" width="100%" height="100%" fill="{page}"/><text x="{}" y="{}" font-size="34" fill="{ink}">{head}</text>{out}</svg>"#,
        width * 0.8,
        height * 0.8,
        area.x - 20.,
        area.y - 70.,
        area.x - 20.,
        area.y - 70.,
        area.x + 10.,
        area.y - 20.
    )
}

/// A plan as an architect would hand it over, twice as small as the sheet.
const PICTURE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="1000" height="650" viewBox="0 0 1000 650"><rect width="1000" height="650" fill="#fff"/><g fill="none" stroke="#333" stroke-width="9"><path d="M25 25H975V625H25Z"/><path d="M710 25V280H975M710 380H975M710 380V625M25 380H320V625M25 205H450V380H320"/></g><g fill="none" stroke="#999" stroke-width="2"><path d="M710 280a50 50 0 0 1 50 50M320 480a50 50 0 0 0 50 50M450 260a44 44 0 0 1 44 44M735 595h200v-60h-200z"/><path d="M80 60h60v30h-60zM170 60h60v30h-60zM520 270h40v60h-40z"/></g></svg>"##;

fn main() -> io::Result<()> {
    let Some(dir) = env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("Give a folder to write the floors to.");
        std::process::exit(2);
    };
    fs::create_dir_all(&dir)?;
    let mut doc = office();
    fs::write(dir.join("floor.nexmap"), to_json(&doc).unwrap())?;
    let plan = in_order(&doc)[0].id.clone();
    let filled = placing::put_all(&mut doc, &plan, &"meeting".into(), &|what| size(what).into()).unwrap();
    println!("{} placed in the meeting room, {} left", filled.spots.len(), filled.left);
    fs::write(dir.join("floor-light.svg"), draw(&doc, in_order(&doc)[0], Theme::Light))?;
    fs::write(dir.join("floor-dark.svg"), draw(&doc, in_order(&doc)[0], Theme::Dark))?;
    let read = nexmap_picture::read(PICTURE.as_bytes()).unwrap();
    let kept = picture::keep(&read.href, read.width, read.height).unwrap();
    println!("the picture lies {:?}", plans::set_picture(&mut doc, &plan, &kept).unwrap());
    fs::write(dir.join("floor-picture.svg"), draw(&doc, in_order(&doc)[0], Theme::Light))?;
    // The pages of the PDF in crates/app/tests/plans: two floors, and both on one page. It is
    // made of these with `rsvg-convert -f pdf`.
    let ground = page(&office(), "plan", "Ground floor");
    let mut upper = office();
    upper.room_outlines.remove("outline-meeting");
    let upper = page(&upper, "plan", "First floor");
    let half = |svg: &str, x: i32| {
        svg.replacen(
            "width=\"420mm\" height=\"297mm\"",
            &format!("x=\"{x}\" y=\"370\" width=\"1050\" height=\"742\""),
            1,
        )
    };
    let both = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="420mm" height="297mm" viewBox="0 0 2100 1485"><rect width="2100" height="1485" fill="#fff"/>{}{}</svg>"##,
        half(&ground, 0),
        half(&upper, 1050)
    )
    .replace("1:50", "1:100");
    for (n, svg) in [ground, upper, both].iter().enumerate() {
        fs::write(dir.join(format!("page-{}.svg", n + 1)), svg)?;
    }
    println!("{}", dir.display());
    Ok(())
}
