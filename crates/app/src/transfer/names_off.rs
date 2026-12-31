//! With names off no drawing says one, in any file that has the switch: every text that a design can
//! hold is a word of its own here, and is looked for in all of them. A field that is new in the model
//! gets such a word by itself, and a new export has to be decided about below.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;

use base64::Engine as _;
use nexmap_export::pages::Pages;
use nexmap_model::*;
use nexmap_plan::{colour::ColourBy, sites::Level};
use serde_json::Value;

use super::formats::{Choices, Drawn, Kind, Picture, RackPicture, make};

#[path = "../../../model/tests/support/maximal.rs"]
mod maximal;

/// The words that stay: what somebody wrote on the drawing.
const STAYS: [&str; 2] = ["objects.text", "objects.label"];

/// What a package and a documentation say all of whatever the switch is, as the window tells.
const LISTS: [&str; 9] = [
    "project.nexmap",
    "documentation.md",
    "inventory.csv",
    "ports.csv",
    "links.csv",
    "services.csv",
    "rules.csv",
    "validation-report.txt",
    "racks/install-packet.pdf",
];

/// Whether the names of a kind can be left out, for each kind there is.
fn has_switch(kind: Kind) -> bool {
    match kind {
        Kind::Diagram
        | Kind::RackDrawing
        | Kind::Pdf
        | Kind::Viewer
        | Kind::Documentation
        | Kind::Package
        | Kind::Plan => true,
        // Lists, labels and configurations are names, and a safe copy has others in their place.
        Kind::InstallPacket
        | Kind::Inventory
        | Kind::Links
        | Kind::Ports
        | Kind::Rules
        | Kind::Cables
        | Kind::PowerCords
        | Kind::PowerStrips
        | Kind::PartsList
        | Kind::Configs
        | Kind::Labels
        | Kind::SafeCopy
        | Kind::Services
        | Kind::Sheet
        | Kind::TypedList => false,
    }
}

/// Fields that hold one of a few words, a date, a number or a colour. All others are marked.
const FIXED: [&str; 47] = [
    "airflow",
    "align",
    "appVersion",
    "arrow",
    "bay",
    "cidr",
    "color",
    "createdAt",
    "dash",
    "enforcedRules",
    "feed",
    "fill",
    "gateway",
    "href",
    "invariants",
    "ip",
    "kind",
    "linkType",
    "look",
    "madeWith",
    "managementIp",
    "marks",
    "mode",
    "mount",
    "nativeVlan",
    "postType",
    "powerFeed",
    "presetId",
    "projection",
    "protocol",
    "rackAccessory",
    "reach",
    "redundancy",
    "routing",
    "shape",
    "side",
    "status",
    "stroke",
    "style",
    "subnet",
    "suggested",
    "topologyRole",
    "type",
    "units",
    "updatedAt",
    "vlan",
    "warrantyExpiry",
];
/// How those of them begin that nobody else may see.
const NUMBERS: [&str; 5] = ["192.0.2.", "2001:db8:10:", "10.77.41.", "2029-06-30", "10,20-22"];

struct Marked {
    design: Document,
    /// What each word is of, such as `devices.name`.
    said: BTreeMap<String, BTreeSet<String>>,
}

/// Two sites with racks, cables between them, places in words only, and everything filled in. Each
/// text is a word that begins with this letter, but for those that stay.
fn marked(letter: char) -> Marked {
    let mut design = maximal::maximal("Harbour office");
    spread(&mut design);
    let mut json: Value = serde_json::from_str(&to_json(&design).unwrap()).unwrap();
    let mut ids = BTreeSet::new();
    find_ids(&json, &mut ids);
    let mut words = BTreeMap::new();
    let mut said = BTreeMap::new();
    mark(&mut json, ("", ""), &mut |text, of| {
        // A zone that tidying draws has its place in its id, by id or in words.
        let ours = ZONES.iter().find(|z| text.starts_with(**z)).map_or(0, |z| z.len());
        let (before, text) = text.split_at(ours);
        let n = words.len() + 100;
        // What stays is the same for any letter too.
        let same = ids.contains(text) || STAYS.contains(&of) && !text.starts_with("Ours");
        let first = if same { 'q' } else { letter };
        let word = words.entry(text.to_owned()).or_insert_with(|| format!("{first}{n}x")).clone();
        let of = if text.starts_with("Ours") { "ours" } else { of };
        said.entry(word.clone()).or_insert_with(BTreeSet::new).insert(of.to_owned());
        format!("{before}{word}")
    });
    said.insert("qauthor0x".into(), ["author".to_owned()].into());
    let mut design: Document = serde_json::from_value(json).unwrap();
    let ports: Vec<Id> = design.devices.ids().take(6).cloned().collect();
    for id in ports {
        design.devices.update(id.as_str(), |d| d.interfaces[1].name = "lan 10.77.41.9".into());
    }
    Marked { design, said }
}

const ZONES: [&str; 2] = ["site-zone:place:", "site-zone:text:"];

fn spread(d: &mut Document) {
    for id in d.layers.ids().cloned().collect::<Vec<_>>() {
        d.layers.update(id.as_str(), |l| l.visible = true);
    }
    let place = |id: &str, kind, parent: Option<&str>| Location {
        id: id.into(),
        parent_id: parent.map(Id::from),
        code: Some(format!("code of {id}")),
        notes: Some(format!("notes of {id}")),
        ..Location::new(format!("name of {id}"), kind)
    };
    d.locations.insert(place("second-site", LocationKind::Site, None));
    d.locations.insert(place("second-room", LocationKind::Room, Some("second-site")));
    d.racks.update("rack-2", |r| r.location_id = Some("second-room".into()));
    d.racks.update("rack-3", |r| r.location_id = None);
    let devices: Vec<Id> = d.devices.ids().cloned().collect();
    for (i, id) in devices.iter().enumerate() {
        d.devices.update(id.as_str(), |x| {
            x.vendor = Some(format!("Maker {}", i % 3));
            // The place of their rack, but for some that only say one in words.
            x.location_id = None;
            x.location = (i % 4 == 3).then(|| format!("hall {}, corner", i % 3));
            x.rack_id = (i % 4 < 3).then(|| format!("rack-{}", i % 4 + 1).as_str().into());
        });
    }
    let kinds = CableKind::ALL.iter().cloned().chain([CableKind::from("a-later-cable")]);
    let one = d.rack_cables.at(0).unwrap().clone();
    d.rack_cables = kinds
        .zip(devices.as_chunks::<4>().0.iter().cycle())
        .enumerate()
        .map(|(n, (kind, ends))| {
            let end = |at: usize, port: usize| {
                let device = d.devices.get(ends[at].as_str()).unwrap();
                PortRef { device_id: device.id.clone(), iface_id: device.interfaces[port].id.clone() }
            };
            let id = format!("cable-{n}").as_str().into();
            RackCable {
                id,
                a_end: end(0, n % 2),
                b_end: end(1 + n % 2, n % 2),
                kind: Some(kind),
                ..one.clone()
            }
        })
        .collect();
    // Ours are the blocks that are made from the design, and the zone that tidying draws.
    let layer = d.layers.at(0).unwrap().id.clone();
    for (n, rack) in [None, Some("rack-1")].into_iter().enumerate() {
        for role in [None, Some("title-block"), Some("legend")] {
            let words = if role.is_some() { "Ours" } else { "Written by hand" };
            let mut note = CanvasObject::text(-300., 200. * n as f64, words, layer.clone());
            if let ObjectContent::Text { role: own, rack_scope, .. } = &mut note.content {
                (*own, *rack_scope) = (role.map(Into::into), rack.map(Into::into));
            }
            d.objects.insert(note);
        }
    }
    d.objects.remove("object-note");
    d.objects.remove("object-legend");
    d.objects.remove("object-sketch");
    let zone = d.objects.iter().find(|o| matches!(o.content, ObjectContent::Shape { .. })).unwrap().clone();
    let written = d.devices.iter().find_map(|x| x.location.clone()).unwrap();
    for (start, place) in ZONES.into_iter().zip(["second-site", &written]) {
        let mut zone = zone.clone();
        zone.id = format!("{start}{place}").as_str().into();
        if let ObjectContent::Shape { label, .. } = &mut zone.content {
            *label = Some(format!("Ours round {place}"));
        }
        d.objects.insert(zone);
    }
}

fn find_ids(value: &Value, ids: &mut BTreeSet<String>) {
    match value {
        Value::Array(all) => all.iter().for_each(|v| find_ids(v, ids)),
        Value::Object(map) => {
            ids.extend(map.get("id").and_then(Value::as_str).map(str::to_owned));
            map.values().for_each(|v| find_ids(v, ids));
        }
        _ => {}
    }
}

/// Gives every text to `word`, with the list and the field that it is in.
fn mark(value: &mut Value, (list, key): (&str, &str), word: &mut impl FnMut(&str, &str) -> String) {
    match value {
        Value::Array(all) => all.iter_mut().for_each(|v| mark(v, (list, key), word)),
        Value::Object(map) => {
            for (key, v) in map.iter_mut() {
                mark(v, (if list.is_empty() { key } else { list }, key), word);
            }
        }
        // Of a list of a few words, one from a later version can be anything.
        Value::String(text) => {
            let known = FIXED.contains(&key) || (key, list) == ("role", "objects") || list == "joinChoices";
            if !known || text.starts_with("a-later") {
                *text = word(text, &format!("{list}.{key}"));
            }
        }
        _ => {}
    }
}

fn words(bytes: &[u8]) -> String {
    let mut out = String::new();
    if bytes.starts_with(b"PK") {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        for i in 0..zip.len() {
            let mut file = zip.by_index(i).unwrap();
            let mut own = Vec::new();
            file.read_to_end(&mut own).unwrap();
            out += &format!("\n=== {}\n{}", file.name().unwrap().into_owned(), words(&own));
        }
        return out;
    }
    if bytes.starts_with(b"%PDF") {
        return pdf_words(bytes);
    }
    if let Some(chunks) = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n") {
        return png_words(chunks);
    }
    out += &String::from_utf8_lossy(bytes);
    // Pictures inside, which may be drawings with words.
    for part in out.clone().split("base64,").skip(1) {
        let end =
            part.find(|c: char| !(c.is_ascii_alphanumeric() || "+/=".contains(c))).unwrap_or(part.len());
        let inner = base64::engine::general_purpose::STANDARD.decode(&part[..end]).unwrap_or_default();
        out += &String::from_utf8_lossy(&inner);
    }
    out
}

/// What a PNG says beside its dots, as packed dots can spell a short word by chance.
fn png_words(mut chunks: &[u8]) -> String {
    let mut out = String::new();
    while let Some((long, rest)) = chunks.split_first_chunk::<4>() {
        let (own, next) = rest.split_at(4 + u32::from_be_bytes(*long) as usize);
        if !own.starts_with(b"IDAT") {
            out += &format!("{}\n", String::from_utf8_lossy(own));
        }
        chunks = &next[4..];
    }
    out
}

fn find(bytes: &[u8], what: &[u8], from: usize) -> Option<usize> {
    bytes.get(from..)?.windows(what.len()).position(|w| w == what).map(|i| i + from)
}

/// Reads only what our own writer writes: a font says which letter each of its numbers is.
fn pdf_words(bytes: &[u8]) -> String {
    let mut objects: BTreeMap<usize, (String, Vec<u8>)> = BTreeMap::new();
    let mut at = 0;
    while let Some(begin) = find(bytes, b" 0 obj", at) {
        let head = bytes[..begin].iter().rposition(|b| !b.is_ascii_digit()).map_or(0, |i| i + 1);
        let id = std::str::from_utf8(&bytes[head..begin]).unwrap().parse().unwrap_or(0);
        let end = find(bytes, b"endobj", begin).unwrap();
        let (dict, stream) = match find(bytes, b"stream\n", begin).filter(|s| *s < end) {
            Some(s) => {
                let dict = String::from_utf8_lossy(&bytes[begin..s]).into_owned();
                let long = dict.split("/Length ").nth(1).unwrap();
                let long: usize = long.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap();
                let raw = &bytes[s + 7..s + 7 + long];
                let mut own = Vec::new();
                if dict.contains("/FlateDecode") {
                    flate2::read::ZlibDecoder::new(raw).read_to_end(&mut own).unwrap();
                } else {
                    own = raw.to_vec();
                }
                at = s + 7 + long;
                (dict, own)
            }
            None => {
                at = end;
                (String::from_utf8_lossy(&bytes[begin..end]).into_owned(), Vec::new())
            }
        };
        objects.insert(id, (dict, stream));
    }
    let number = |text: &str| -> usize {
        text.trim_start().split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap_or(0)
    };
    let mut fonts: BTreeMap<char, BTreeMap<u16, String>> = BTreeMap::new();
    let mut out = String::new();
    for (dict, _) in objects.values() {
        out += dict;
        for font in dict.split("/F").skip(1).filter(|f| f.as_bytes().get(1) == Some(&b' ')) {
            let own = &objects.get(&number(&font[1..])).map_or("", |o| o.0.as_str());
            let Some(map) = own.split("/ToUnicode ").nth(1) else { continue };
            let map = String::from_utf8_lossy(&objects[&number(map)].1).into_owned();
            let mut letters = BTreeMap::new();
            for line in map.lines().filter(|l| l.starts_with('<')) {
                let all: Vec<&str> = line.split(['<', '>']).filter(|t| !t.trim().is_empty()).collect();
                if let [from, to] = all[..] {
                    let units: Vec<u16> = (0..to.len() / 4)
                        .map(|i| u16::from_str_radix(&to[i * 4..i * 4 + 4], 16).unwrap())
                        .collect();
                    letters.insert(u16::from_str_radix(from, 16).unwrap(), String::from_utf16_lossy(&units));
                }
            }
            fonts.insert(font.chars().next().unwrap(), letters);
        }
    }
    for (_, stream) in objects.values() {
        let mut font = None;
        let mut i = 0;
        while i < stream.len() {
            match stream[i] {
                b'/' if stream.get(i + 1) == Some(&b'F') => font = fonts.get(&char::from(stream[i + 2])),
                b'(' | b'<' if font.is_some() => {
                    let (own, next) = string(stream, i);
                    let codes = own.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c));
                    out +=
                        &codes.filter_map(|c| font.unwrap().get(&c)).map(String::as_str).collect::<String>();
                    out.push('\n');
                    i = next;
                    continue;
                }
                _ => {}
            }
            i += 1;
        }
    }
    out
}

/// A string of a PDF that begins here, and where it ends.
fn string(bytes: &[u8], from: usize) -> (Vec<u8>, usize) {
    let mut out = Vec::new();
    let mut i = from + 1;
    if bytes[from] == b'<' {
        let end = find(bytes, b">", i).unwrap_or(bytes.len());
        let digits = &bytes[i..end];
        let digit = |b: u8| char::from(b).to_digit(16).unwrap_or(0) as u8;
        return (digits.as_chunks::<2>().0.iter().map(|p| digit(p[0]) * 16 + digit(p[1])).collect(), end + 1);
    }
    let mut deep = 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                i += 1;
                match bytes[i] {
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'b' => out.push(8),
                    b'f' => out.push(12),
                    b @ b'0'..=b'7' if bytes[i + 1..i + 3].iter().all(|b| (b'0'..=b'7').contains(b)) => {
                        out.push((b - b'0') * 64 + (bytes[i + 1] - b'0') * 8 + bytes[i + 2] - b'0');
                        i += 2;
                    }
                    b => out.push(b),
                }
            }
            b'(' => (deep, _) = (deep + 1, out.push(b'(')),
            b')' if deep == 1 => return (out, i + 1),
            b')' => (deep, _) = (deep - 1, out.push(b')')),
            b => out.push(b),
        }
        i += 1;
    }
    (out, i)
}

/// The words of a text that are marked.
fn marks(text: &str) -> BTreeSet<String> {
    let words = text.split(|c: char| !c.is_ascii_alphanumeric()).map(str::to_ascii_lowercase);
    words.filter(|w| w.starts_with('q') && w.ends_with('x') && w.len() > 3).collect()
}

/// The files of a kind with every choice that changes what is written.
fn files(kind: Kind) -> Vec<Choices> {
    let base = Choices {
        kind,
        picture: Picture::Svg,
        rack_picture: RackPicture::Svg,
        addresses: true,
        risks: true,
        scale: 1,
        author: "qauthor0x".into(),
        ..Choices::default()
    };
    match kind {
        Kind::RackDrawing | Kind::Plan => [RackPicture::Svg, RackPicture::Pdf, RackPicture::Png]
            .map(|rack_picture| Choices { rack_picture, ..base.clone() })
            .into(),
        _ => {
            let colours = [None].into_iter().chain(ColourBy::ALL.map(Some));
            let mut out: Vec<Choices> = colours
                .zip([Drawn::Blueprint, Drawn::Flat, Drawn::Iso].into_iter().cycle())
                .map(|(colour_by, projection)| Choices { colour_by, projection, ..base.clone() })
                .collect();
            if kind == Kind::Pdf {
                let ways = [Pages::One, Pages::Sheets, Pages::Areas, Pages::Views];
                let ways = ways.into_iter().chain(Level::ALL.map(Pages::Sites));
                out.extend(ways.map(|pages| Choices { pages, ..base.clone() }));
            }
            out
        }
    }
}

/// The parts that are drawings, by name.
fn drawings(kind: Kind, text: &str) -> Vec<(String, String)> {
    let of_page = |text: &str| -> String {
        text.split("<svg").skip(1).filter_map(|s| s.split("</svg>").next()).collect::<Vec<_>>().join("\n")
    };
    match kind {
        Kind::Documentation => vec![("documentation.html".into(), of_page(text))],
        Kind::Package => text
            .split("\n=== ")
            .skip(1)
            .filter_map(|f| f.split_once('\n'))
            .filter(|(name, _)| {
                let is_list = name.starts_with("racks/") && name.ends_with(".csv");
                !LISTS.contains(name) && !is_list && !name.starts_with("configs/")
            })
            .map(|(name, own)| {
                (name.to_owned(), if name.ends_with(".html") { of_page(own) } else { own.to_owned() })
            })
            .collect(),
        _ => vec![(String::new(), text.to_owned())],
    }
}

/// The words, addresses and numbers of VLANs in it that should not be there, by what they are of.
fn told(full: &Marked, text: &str) -> BTreeSet<String> {
    let low = text.to_lowercase();
    let mut out: BTreeSet<String> = marks(text)
        .iter()
        .filter_map(|word| full.said.get(word))
        .filter(|of| !of.iter().any(|of| STAYS.contains(&of.as_str())))
        .map(|of| of.iter().cloned().collect::<Vec<_>>().join("+"))
        .collect();
    out.extend(NUMBERS.iter().filter(|n| low.contains(**n)).map(|n| (*n).to_owned()));
    let vlan = low.split("vlan ").skip(1).any(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
    out.extend(vlan.then(|| "VLAN number".to_owned()));
    out
}

#[test]
fn without_names_no_drawing_says_one() {
    let full = &marked('q');
    let wrong: Vec<String> = std::thread::scope(|all| {
        let kinds = Kind::all().filter(|k| has_switch(*k));
        let each: Vec<_> = kinds.map(|kind| all.spawn(move || wrong_in(full, kind))).collect();
        each.into_iter().flat_map(|one| one.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn wrong_in(full: &Marked, kind: Kind) -> Vec<String> {
    let mut wrong = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for on in files(kind) {
        let off = Choices { labels: false, names: false, ..on.clone() };
        let made = [&on, &off].map(|c| make(&full.design, c).unwrap());
        let [with, without] = made.each_ref().map(|m| drawings(kind, &words(&m.bytes)));
        assert!(!without.is_empty());
        for (file, text) in &without {
            // It has to be there with names, or this would prove nothing.
            let has = with.iter().find(|(f, _)| f == file).map(|(_, text)| told(full, text));
            seen.extend(has.into_iter().flatten().map(|of| (file.clone(), of)));
            let how =
                || format!("{:?} {:?} {:?} {:?}", on.projection, on.colour_by, on.pages, on.rack_picture);
            told(full, text).into_iter().for_each(|of| {
                wrong.entry(format!("{kind:?} {file} says {of}")).or_insert_with(how);
            });
        }
        // The files with lists in them are called after the project, as their lists are.
        if !matches!(kind, Kind::Documentation | Kind::Package) {
            let beside = format!("{} {}", made[1].file_name, made[1].notes.join(" "));
            for of in told(full, &beside) {
                wrong.insert(format!("{kind:?} is called, or says beside it, {of}"), String::new());
            }
        }
    }
    let files: BTreeSet<&String> = seen.iter().map(|(file, _)| file).collect();
    assert!(!files.is_empty(), "{kind:?}");
    wrong.into_iter().map(|(what, how)| format!("{what}: {how}")).collect()
}

/// Whose it is goes with the names, so a logo leaves no trace: the drawings are those of a design that
/// has none.
#[test]
fn without_names_no_drawing_has_a_logo() {
    let plain = marked('q').design.without_logo();
    let mut signed = plain.clone();
    let logo = include_bytes!("../../../images/tests/pictures/kestrel-light.svg").to_vec();
    let light = crate::pictures::take(nexmap_images::Source::Bytes(logo), &Default::default()).unwrap().0;
    signed.set_logos(&Logos { light: Some(light), dark: None, organisation: "Kestrel".into() });
    for kind in Kind::all().filter(|k| has_switch(*k)) {
        for on in files(kind).into_iter().take(2) {
            let off = Choices { labels: false, names: false, ..on.clone() };
            // The page of a documentation has it above the drawing, as its lists have names.
            let of = |design: &Document, choices: &Choices| {
                let mut all = drawings(kind, &words(&make(design, choices).unwrap().bytes));
                all.retain(|(file, _)| file != "documentation.html");
                all
            };
            assert!(of(&signed, &off) == of(&plain, &off), "{kind:?} {:?}", on.projection);
            assert!(kind == Kind::Documentation || of(&signed, &on) != of(&plain, &on), "{kind:?}");
        }
    }
}

/// Nothing can be looked for in the dots of a picture, so they are compared: with other words in the
/// design they are the same.
#[test]
fn a_picture_without_names_is_the_same_whatever_the_names_are() {
    let (one, other) = (marked('q').design, marked('z').design);
    // Which colour a maker or a written place has goes by its name, as on the screen.
    let colours = [None, Some(ColourBy::Vlan), Some(ColourBy::Subnet)];
    let of_diagram = colours.map(|colour_by| Choices { colour_by, ..Choices::default() });
    let plain = |kind| Choices { kind, rack_picture: RackPicture::Png, scale: 1, ..Choices::default() };
    for on in of_diagram.into_iter().chain([plain(Kind::RackDrawing), plain(Kind::Plan)]) {
        let off = Choices { labels: false, names: false, ..on.clone() };
        let same = |c: &Choices| make(&one, c).unwrap().bytes == make(&other, c).unwrap().bytes;
        assert!(same(&off) && !same(&on), "{:?} {:?}", on.kind, on.colour_by);
    }
}
