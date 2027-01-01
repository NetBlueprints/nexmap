//! A crafted file must not turn an export into something that runs, fetches or
//! breaks when the person it was sent to opens it.

// A failed unwrap here is a failed test.
#![allow(clippy::unwrap_used)]

use std::collections::{BTreeSet, HashMap};

use nexmap_engine::LengthUnit;
use nexmap_export::{
    Export, colour, config, csv,
    diagram::{self, DiagramOptions, Scope},
    document,
    draw::{Drawing, Text},
    labels::{self, Fields, Job, JobOptions, Kind, LabelScope, Stock},
    package::{self, PackageOptions},
    pages::{self, Pages, PdfOptions},
    racks::{self, ElevationOptions},
    sheet::Paper,
    viewer,
};
use nexmap_model::{Document, Projection};
use nexmap_plan::colour::ColourBy;
use nexmap_rack::schedules::Scope as RackScope;
use resvg::usvg::roxmltree;
use serde_json::Value;

#[path = "../src/testing.rs"]
#[allow(dead_code)]
mod testing;

const EVIL: &str = "1\"/><script>alert(1)</script><img src=x onerror=\"alert(1)\"><image href=\"https://evil.example/x.png\"/>'-->]]>";
const FORMULA: &str = "=cmd|' /C calc'!A0";
const ODD: &str = "a\u{1}\u{0}b\u{202e}c\u{ffff}\r\n\u{1b}[2J日本語 العربية 🙂&&&";

fn text(export: Export) -> String {
    String::from_utf8(export.bytes).unwrap()
}

/// Reads an SVG and checks each element and attribute against what a drawing needs.
fn check_svg(what: &str, svg: &str) {
    const ELEMENTS: [&str; 13] = [
        "svg", "title", "style", "defs", "g", "use", "path", "rect", "ellipse", "text", "image", "circle",
        "line",
    ];
    let tree = roxmltree::Document::parse(svg).unwrap_or_else(|e| panic!("{what}: {e}"));
    for node in tree.descendants().filter(|n| n.is_element()) {
        assert!(ELEMENTS.contains(&node.tag_name().name()), "{what}: <{}>", node.tag_name().name());
        for a in node.attributes() {
            assert!(!a.name().starts_with("on"), "{what}: {}", a.name());
            if a.name() == "href" {
                assert!(
                    a.value().starts_with('#') || a.value().starts_with("data:image/"),
                    "{what}: {}",
                    a.value()
                );
            }
            if a.name() != "data-id" {
                assert!(!a.value().contains("evil") && !a.value().contains("url("), "{what}: {}", a.value());
            }
        }
        if node.tag_name().name() == "style" {
            assert!(!node.text().unwrap_or_default().contains("http"), "{what}");
        }
    }
}

fn check_html(what: &str, html: &str, scripts: usize) {
    assert_eq!(html.matches("<script").count(), scripts, "{what}");
    for bad in ["<img", "\"https:", " onerror=\"", "\"javascript:"] {
        // The viewer's own fixed script is not markup.
        let markup = html.split("<script>").next().unwrap();
        assert!(!markup.contains(bad), "{what}: {bad}");
    }
}

/// The cells of a CSV, as a spreadsheet reads them.
fn cells(text: &str) -> Vec<String> {
    let (mut out, mut cell, mut quoted) = (Vec::new(), String::new(), false);
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' => quoted = !quoted,
            ',' | '\r' | '\n' if !quoted => out.push(std::mem::take(&mut cell)),
            c => cell.push(c),
        }
    }
    out
}

fn check_all(d: &Document) {
    for projection in [Projection::Flat, Projection::Iso, Projection::Blueprint] {
        let options =
            DiagramOptions { projection, risks: true, colour_by: Some(ColourBy::Vlan), ..Default::default() };
        check_svg("diagram", &text(diagram::svg(d, &options)));
    }
    for by in ColourBy::ALL {
        let options = DiagramOptions { colour_by: Some(by), ground: None, ..Default::default() };
        check_svg(
            "coloured",
            &nexmap_export::svg::write(&diagram::draw(d, &options), nexmap_export::svg::Fonts::Named),
        );
    }
    check_svg("racks", &text(racks::elevation_svg(d, RackScope::All, &ElevationOptions::default())));
    let plain = DiagramOptions::default();
    check_html("viewer", &text(viewer::html(d, &plain)), 1);
    check_html("document", &text(document::html(d, &plain)), 0);
    let words = text(document::markdown(d, "2026-03-14"));
    assert!(!words.replace("<a id=\"", "").replace("</a>", "").contains('<'), "markdown");
    let (whole, all) = (Scope::Whole, RackScope::All);
    for list in [
        csv::inventory(d, &whole),
        csv::links(d, &whole),
        csv::rules(d),
        csv::cable_schedule(d, all, LengthUnit::Metres),
        csv::power_cords(d, all),
        csv::power_sources(d, all),
        csv::bill_of_materials(d, all, nexmap_engine::LengthUnit::Metres),
    ] {
        let name = list.file_name.clone();
        assert!(!name.contains(['/', '\\', ':', '<', '>', '"', '\n']), "{name}");
        for cell in cells(&text(list)) {
            assert!(!cell.starts_with(['=', '+', '-', '@', '\t', '\r']), "{name}: {cell:?}");
        }
    }
    for kind in [Kind::Cables, Kind::Devices, Kind::Ports] {
        let items =
            labels::labels(d, kind, &LabelScope::All, Fields { qr: true, ..Fields::default() }, false);
        let job = Job::new(&items, JobOptions::new(Stock::Sheet(labels::sheets()[1])));
        if job.pages > 0 {
            check_svg("labels", &labels::page_svg(&job, 0));
        }
    }
    for x in d.devices.iter().take(8) {
        let text = config::device_config(d, x, None).text;
        assert!(text.lines().all(|l| !l.contains("script>")), "{text}");
    }
}

/// Replaces every string that is free text: not an id, a kind or a reference.
fn poison(value: &mut Value, bad: &str) {
    const FIXED: [&str; 28] = [
        "id",
        "kind",
        "type",
        "layerId",
        "sourceId",
        "targetId",
        "sourceIfaceId",
        "targetIfaceId",
        "deviceId",
        "ifaceId",
        "rackId",
        "locationId",
        "parentId",
        "throughTo",
        "mode",
        "arrow",
        "style",
        "routing",
        "status",
        "side",
        "bay",
        "mount",
        "powerFeed",
        "rackAccessory",
        "createdAt",
        "updatedAt",
        "schemaVersion",
        "madeWith",
    ];
    match value {
        Value::Object(fields) => {
            for (_, value) in fields.iter_mut().filter(|(n, _)| !FIXED.contains(&n.as_str())) {
                match value {
                    Value::String(text) => text.push_str(bad),
                    other => poison(other, bad),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| match v {
            Value::String(_) => {}
            other => poison(other, bad),
        }),
        _ => {}
    }
}

fn load(value: &Value) -> Option<Document> {
    nexmap_model::load(value.to_string().as_bytes()).ok().map(|l| l.document)
}

#[test]
fn hostile_text_in_every_field_at_once_stays_text() {
    for bad in [EVIL, FORMULA, ODD, "\"; drop"] {
        let mut value: Value = serde_json::to_value(testing::office()).unwrap();
        poison(&mut value, bad);
        // Skipping the loader's own repairs shows that the exports hold by themselves.
        let raw: Document = serde_json::from_value(value.clone()).unwrap();
        check_all(&raw);
        check_all(&load(&value).unwrap());
    }
    // A formula must also be caught where it is the whole value.
    let mut value: Value = serde_json::to_value(testing::office()).unwrap();
    for (list, field) in [
        ("devices", "name"),
        ("devices", "vendor"),
        ("devices", "notes"),
        ("links", "name"),
        ("racks", "name"),
    ] {
        for item in value[list].as_array_mut().unwrap() {
            item[field] = FORMULA.into();
        }
    }
    check_all(&load(&value).unwrap());
}

/// Every place in the file, with lists shortened to one of each shape.
fn places(value: &Value, at: &str, seen: &mut BTreeSet<String>, out: &mut Vec<String>) {
    let mut add = |shape: String, path: String, child: &Value| {
        let own = seen.insert(shape);
        if own {
            out.push(path.clone());
        }
        places(child, &path, seen, out);
    };
    let shape = |at: &str| {
        at.split('/').map(|p| if p.parse::<usize>().is_ok() { "#" } else { p }).collect::<Vec<_>>().join("/")
    };
    match value {
        Value::Object(fields) => {
            fields.iter().for_each(|(k, v)| add(shape(&format!("{at}/{k}")), format!("{at}/{k}"), v))
        }
        Value::Array(items) => {
            items
                .iter()
                .enumerate()
                .take(40)
                .for_each(|(i, v)| add(shape(&format!("{at}/{i}")), format!("{at}/{i}"), v));
        }
        _ => {}
    }
}

#[test]
fn one_wrong_field_at_a_time_never_breaks_an_export() {
    let clean: Value = serde_json::to_value(testing::office()).unwrap();
    let mut paths = Vec::new();
    places(&clean, "", &mut BTreeSet::new(), &mut paths);
    assert!(paths.len() > 100);
    let mut opened = 0;
    for (n, path) in paths.iter().enumerate() {
        // Each place gets a different one of these; together they cover each kind.
        let bad: [Value; 5] =
            [EVIL.into(), 1e300.into(), Value::Null, (-7).into(), Value::Object(Default::default())];
        let mut value = clean.clone();
        *value.pointer_mut(path).unwrap() = bad[n % bad.len()].clone();
        let Some(d) = load(&value) else { continue };
        opened += 1;
        let plain = DiagramOptions::default();
        check_svg(
            path,
            &nexmap_export::svg::write(&diagram::draw(&d, &plain), nexmap_export::svg::Fonts::Named),
        );
        check_svg(
            path,
            &nexmap_export::svg::write(
                &racks::elevation(&d, RackScope::All, &ElevationOptions::default()),
                nexmap_export::svg::Fonts::Named,
            ),
        );
        document::outline(&d, "2026-03-14");
        config::all_configs(&d, &HashMap::new()).unwrap();
        pages::pdf(&d, &plain, &PdfOptions { pages: Pages::Areas, ..Default::default() });
    }
    assert!(opened > 80, "{opened}");
}

#[test]
fn letters_the_fonts_lack_still_appear_in_a_pdf_and_a_picture() {
    let mut d = testing::office();
    d.devices.update("core-01", |x| x.name = "コア 🙂 Łódź".into());
    let plain = DiagramOptions::default();
    let print = PdfOptions { pages: Pages::One, ..Default::default() };
    assert!(pages::pdf(&d, &plain, &print).bytes.starts_with(b"%PDF"));
    assert!(diagram::png(&d, &plain, 0.5).unwrap().bytes.starts_with(b"\x89PNG"));
}

#[test]
fn a_picture_that_links_to_a_file_or_a_site_is_never_followed() {
    use base64::Engine as _;
    let inner = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><image href="/etc/hostname" width="10" height="10"/><image href="https://evil.example/x.png" width="5" height="5"/><rect width="4" height="4" fill="red"/></svg>"#;
    let href =
        format!("data:image/svg+xml;base64,{}", base64::engine::general_purpose::STANDARD.encode(inner));
    let mut d = Document::new("t");
    let layer = d.layers.at(0).unwrap().id.clone();
    let bounds = nexmap_model::Rect { x: 0., y: 0., width: 80., height: 80. };
    d.objects.insert(nexmap_model::CanvasObject::image(bounds, href, layer).unwrap());
    let plain = DiagramOptions::default();
    check_svg("picture", &text(diagram::svg(&d, &plain)));
    assert!(!diagram::png(&d, &plain, 1.).unwrap().bytes.is_empty());
    let pdf = pages::pdf(&d, &plain, &PdfOptions::default()).bytes;
    assert!(pdf.windows(6).any(|w| w == b"/Image"));
}

#[test]
fn pictures_that_ask_for_too_much_are_left_out_of_every_export_and_named() {
    use base64::Engine as _;
    let mut d = testing::office();
    let layer = d.layers.at(0).unwrap().id.clone();
    let mut add = |file: &str, kind: &str| {
        let path = format!("{}/../picture/tests/pictures/{file}", env!("CARGO_MANIFEST_DIR"));
        let data = base64::engine::general_purpose::STANDARD.encode(std::fs::read(path).unwrap());
        let bounds = nexmap_model::Rect { x: 0., y: 0., width: 400., height: 300. };
        let href = format!("data:image/{kind};base64,{data}");
        d.objects.insert(nexmap_model::CanvasObject::image(bounds, href, layer.clone()).unwrap());
    };
    for file in ["far-corner.svg", "large-tile.svg", "long-arc.svg", "flat-arc.svg"] {
        add(file, "svg+xml");
    }
    add("first-frame.gif", "gif");
    let began = std::time::Instant::now();
    let plain = DiagramOptions::default();
    for export in [
        diagram::svg(&d, &plain),
        diagram::png(&d, &plain, 1.).unwrap(),
        pages::pdf(&d, &plain, &PdfOptions::default()),
        viewer::html(&d, &plain),
    ] {
        let said = "5 pictures in this design cannot be shown and are left out.";
        assert!(export.notes.iter().any(|n| n.starts_with(said)), "{:?}", export.notes);
    }
    let drawn = text(diagram::svg(&d, &plain));
    assert!(!drawn.contains("<image") && drawn.contains("This picture cannot be shown"));
    assert!(began.elapsed().as_secs() < 60, "{:?}", began.elapsed());
}

#[test]
fn a_picture_that_moves_is_drawn_as_its_first_frame() {
    use base64::Engine as _;
    let gif =
        std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../picture/tests/pictures/second-frame.gif"));
    let data = base64::engine::general_purpose::STANDARD.encode(gif.unwrap());
    let mut d = Document::new("t");
    let layer = d.layers.at(0).unwrap().id.clone();
    let bounds = nexmap_model::Rect { x: 0., y: 0., width: 80., height: 80. };
    let href = format!("data:image/gif;base64,{data}");
    d.objects.insert(nexmap_model::CanvasObject::image(bounds, href, layer).unwrap());
    let drawn = text(diagram::svg(&d, &DiagramOptions::default()));
    assert!(drawn.contains("data:image/png;base64,") && !drawn.contains("image/gif"));
}

#[test]
fn files_say_nothing_about_the_computer_they_were_made_on() {
    let d = testing::office();
    let files = package::handoff(&d, &PackageOptions { scale: 0.25, ..Default::default() }).unwrap().bytes;
    let packet = racks::install_packet(
        &d,
        RackScope::All,
        Paper::A4,
        "2026-03-14",
        &Default::default(),
        LengthUnit::Metres,
    )
    .bytes;
    let mut private = vec![env!("CARGO_MANIFEST_DIR").to_owned()];
    private.extend(
        ["HOME", "USER", "HOSTNAME"].iter().filter_map(|v| std::env::var(v).ok()).filter(|v| v.len() > 3),
    );
    for word in private {
        for file in [&files, &packet] {
            assert!(!file.windows(word.len()).any(|w| w == word.as_bytes()));
        }
    }
}

#[test]
fn a_drawing_can_be_built_by_hand() {
    let mut drawing = Drawing { ground: Some(colour::WHITE), ..Drawing::default() };
    drawing.text(Text::new(0., 10., 10., "hello"));
    assert!(nexmap_export::svg::write(&drawing, nexmap_export::svg::Fonts::Embedded).contains("font-face"));
}
