//! What is switched off in the export window is not in the file, in no form: not as data, as a
//! title, as the text beside a picture or in what the search goes through.

use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read as _,
};

use base64::Engine as _;
use nexmap_engine::rules::make_rule;
use nexmap_export::{csv::Group, labels, pages::Pages};
use nexmap_images::Source;
use nexmap_model::{to_json, *};
use nexmap_plan::{colour::ColourBy, sites::Level};
use nexmap_rack::templates::template;
use serde_json::Value;

use super::formats::{Choices, Drawn, Kind, Picture, RackPicture, Reach, make, rack_only};

/// A design with all there is, each text in it one that nothing else says, and what each is.
struct Full {
    design: Document,
    /// Every text by what it is of, such as `devices.serial`.
    said: BTreeMap<String, String>,
}

/// What a person can write beside what the samples have.
const MORE: [(&str, &[&str]); 9] = [
    (
        "devices",
        &[
            "hostname", "owner", "serial", "assetTag", "role", "location", "vendor", "model", "system",
            "notes",
        ],
    ),
    ("links", &["name", "circuitId"]),
    ("rackCables", &["label"]),
    ("racks", &["site", "notes"]),
    ("vlans", &["notes", "zone"]),
    ("subnets", &["name", "notes", "zone"]),
    ("locations", &["notes", "code"]),
    ("services", &["notes", "publicName", "data", "backup", "group", "project", "container", "priority"]),
    ("people", &["notes", "contact", "role"]),
];

/// Texts that are looked up somewhere, so another would make no sense.
const KEPT: [&str; 6] = ["linkType", "bandwidth", "ground", "createdAt", "updatedAt", "units"];

fn full() -> Full {
    let mut office = nexmap_plan::templates::build("redundant-office").unwrap();
    for key in ["office-server-room-24u", "office-idf-12u"] {
        template(key).unwrap().add_to(&mut office).unwrap();
    }
    let mut all: Value = Value::Null;
    let mut said = BTreeMap::new();
    for sample in [office, nexmap_running::sizes::lab(), nexmap_ground::samples::to_try()] {
        let mut one: Value = serde_json::from_str(&to_json(&sample).unwrap()).unwrap();
        for (many, fields) in MORE {
            for thing in one.get_mut(many).and_then(Value::as_array_mut).into_iter().flatten() {
                for field in fields {
                    thing[field] = "x".into();
                }
            }
        }
        for device in one["devices"].as_array_mut().unwrap() {
            if let Some(port) = device.get_mut("interfaces").and_then(|ports| ports.get_mut(0)) {
                port["notes"] = "x".into();
            }
        }
        // The same thing has the same new id wherever it is spoken of.
        let mut ids = BTreeMap::new();
        name_ids(&one, &mut ids, said.len());
        mark(&mut one, "", "", &ids, &mut said);
        if all.is_null() {
            all = one;
            continue;
        }
        for (key, own) in one.as_object_mut().unwrap() {
            match (all.get_mut(key), own) {
                (Some(Value::Array(all)), Value::Array(own)) => all.append(own),
                (None, own) => all[key] = own.take(),
                _ => {}
            }
        }
    }
    all["project"]["description"] = "qdescription0x".into();
    for cable in all["rackCables"].as_array_mut().unwrap() {
        cable["color"] = CABLE.into();
    }
    let mut design: Document = serde_json::from_value(all).unwrap();
    let logo = include_bytes!("../../../images/tests/pictures/kestrel-light.svg").to_vec();
    let light = Some(crate::pictures::take(Source::Bytes(logo), &Default::default()).unwrap().0);
    design.set_logos(&Logos { light, dark: None, organisation: "qorganisation0x".into() });
    more(&mut design);
    let own = [
        "description",
        "organisation",
        "view",
        "floor",
        "site",
        "room",
        "between",
        "block",
        "pattern",
        "zone",
        "author",
    ];
    said.extend(own.map(|w| (format!("q{w}0x"), w.to_owned())));
    said.insert("qwritten0x".into(), "objects".into());
    Full { design, said }
}

/// The colour of every cable, which nothing else has.
const CABLE: &str = "#12ab34";
/// An address in a text on the drawing.
const WRITTEN: &str = "10.88.0.1";

/// What the samples have none of.
fn more(d: &mut Document) {
    let layer = d.layers.at(0).unwrap().id.clone();
    let text = |words: &str, as_role: Option<&str>| {
        let mut note = CanvasObject::text(0., -200., words, layer.clone());
        if let ObjectContent::Text { role, .. } = &mut note.content {
            *role = as_role.map(Into::into);
        }
        note
    };
    d.objects.insert(text(&format!("qwritten0x {WRITTEN}"), None));
    d.objects.insert(text("password: hunter2hunter", None));
    d.objects.insert(text("qblock0x", Some("title-block")));
    d.views.insert(View::new("qview0x"));
    let floor = Location::new("qfloor0x", LocationKind::Floor);
    let second = d.racks.at(1).unwrap().id.clone();
    d.racks.update(second.as_str(), |r| {
        r.location_id = Some(floor.id.clone());
        r.notes = Some("password: hunter2hunter".into());
    });
    // Two rooms in two places, and a cable from one to the other.
    let (site, first) = (Location::new("qsite0x", LocationKind::Site), d.racks.at(0).unwrap().id.clone());
    let mut room = Location::new("qroom0x", LocationKind::Room);
    room.parent_id = Some(site.id.clone());
    d.racks.update(first.as_str(), |r| r.location_id = Some(room.id.clone()));
    d.locations.extend([site, room]);
    let free = |rack: &Id| {
        let mounted = d.devices.iter().filter(|x| x.rack_id.as_ref() == Some(rack));
        let mut ports = mounted.flat_map(|x| x.interfaces.iter().map(|p| (x.id.clone(), p.id.clone())));
        let used = |(_, port): &(Id, Id)| {
            d.rack_cables.iter().any(|c| [&c.a_end, &c.b_end].iter().any(|e| e.iface_id == *port))
        };
        let (device_id, iface_id) = ports.find(|at| !used(at)).unwrap();
        PortRef { device_id, iface_id }
    };
    let mut between = RackCable::new(free(&first), free(&second), CABLE);
    between.label = Some("qbetween0x".into());
    between.notes = Some("password: hunter2hunter".into());
    let end = between.a_end.clone();
    d.devices.update(end.device_id.as_str(), |x| {
        let port = x.interfaces.iter_mut().find(|p| p.id == end.iface_id).unwrap();
        port.notes = Some(format!("password: hunter2hunter {}", port.notes.take().unwrap_or_default()));
    });
    d.rack_cables.insert(between);
    // A sheet shows the first line of these.
    let services: Vec<Id> = d.services.ids().cloned().collect();
    for id in &services {
        d.services.update(id.as_str(), |s| {
            s.notes = Some(format!("password: hunter2hunter\n{}", s.notes.take().unwrap_or_default()));
        });
    }
    d.floor_plans.insert(FloorPlan::new(Some(floor.id.clone()), 1000., 800.));
    d.locations.insert(floor);

    let bought = nexmap_rack::buying::add_line(d, "qbought0x");
    d.purchases.update(bought.as_str(), |p| p.note = Some("password: hunter2hunter\nqdiscount0x".into()));

    let ids: Vec<Id> = d.devices.ids().cloned().collect();
    d.devices.update(ids[0].as_str(), |x| x.price_usd = Some(640.));
    for (i, id) in ids.iter().enumerate() {
        d.devices.update(id.as_str(), |x| {
            let role = x.role.take().unwrap_or_default();
            x.role = Some(format!("{role} 10.98.{}.{}", i / 250, i % 250 + 1));
            if i % 5 == 0 {
                x.notes = Some(format!("password: hunter2hunter\n{}", x.notes.take().unwrap_or_default()));
            }
        });
        let role = d.devices.get(id.as_str()).unwrap().role.clone().unwrap();
        d.custom_rules.insert(make_rule(RuleKind::Naming, &role, "qpattern0x-#", 0));
    }
    let of = |x: &str| d.devices.get(x).unwrap().role.clone().unwrap();
    let across = make_rule(RuleKind::Isolation, &of(ids[0].as_str()), &of(ids[3].as_str()), 0);
    d.custom_rules.insert(across);
    d.invariants.extend(["no-single-point-of-failure", "every-device-addressed"].map(String::from));
    let subnet = d.subnets.at(0).unwrap().id.clone();
    d.subnets.update(subnet.as_str(), |s| s.name = Some("Guests 10.97.0.0/24".into()));
    let port = d.devices.iter().find(|x| !x.interfaces.is_empty()).unwrap().id.clone();
    d.devices.update(port.as_str(), |x| {
        x.interfaces[0].ip = Some("2001:db8:99::7/64".into());
    });
}

fn name_ids(value: &Value, ids: &mut BTreeMap<String, String>, from: usize) {
    match value {
        Value::Array(all) => all.iter().for_each(|v| name_ids(v, ids, from)),
        Value::Object(map) => {
            // That of a picture is made from what is in it.
            let own = map.get("id").and_then(Value::as_str).filter(|_| !map.contains_key("href"));
            if let Some(id) = own {
                let next = from + ids.len();
                ids.entry(id.to_owned()).or_insert(format!("qid{next}x"));
            }
            map.values().for_each(|v| name_ids(v, ids, from));
        }
        _ => {}
    }
}

fn mark(
    value: &mut Value,
    list: &str,
    key: &str,
    ids: &BTreeMap<String, String>,
    said: &mut BTreeMap<String, String>,
) {
    match value {
        Value::Array(all) => all.iter_mut().for_each(|v| mark(v, list, key, ids, said)),
        Value::Object(map) => {
            for (key, v) in map.iter_mut() {
                let nested = (v.is_array() || v.is_object()) && list != "objects";
                let inner = if nested { key } else { list };
                mark(v, inner, key, ids, said);
            }
        }
        Value::String(text) => {
            // A look can be the same word as an id.
            if let Some(id) = ids.get(text.as_str()).filter(|_| !["look", "type", "kind"].contains(&key)) {
                *text = id.clone();
                said.insert(id.clone(), "id".into());
                return;
            }
            // What a strip gives out is told from what goes in by its name.
            let outlet = list == "interfaces" && text.starts_with('C');
            let kind = match key {
                "name" | "label" | "hostname" | "owner" | "serial" | "assetTag" | "role" | "location"
                | "vendor" | "model" | "system" | "notes" | "circuitId" | "site" | "zone" | "code"
                | "project" | "container" | "priority" | "publicName" | "data" | "backup" | "group"
                | "contact" | "sourceInterface" | "targetInterface" | "text" | "title" => key.to_lowercase(),
                _ => return,
            };
            if outlet || ["hardware", "parts", "layers", "invariants"].contains(&list) || KEPT.contains(&key)
            {
                return;
            }
            let n = said.len();
            let word = format!("q{kind}{n}x");
            *text = word.clone();
            if key == "notes" {
                text.push_str(&format!(" is at 10.99.{}.{}", n / 250, n % 250 + 1));
            }
            said.insert(word, format!("{list}.{key}"));
        }
        _ => {}
    }
}

/// All text in a file: packed files and streams are unpacked, and the letters of a PDF read.
pub(super) fn words(bytes: &[u8]) -> String {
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
pub(super) fn marks(text: &str) -> BTreeSet<String> {
    let words = text.split(|c: char| !c.is_ascii_alphanumeric()).map(str::to_ascii_lowercase);
    words.filter(|w| w.starts_with('q') && w.ends_with('x') && w.len() > 3).collect()
}

/// The addresses in it, written in the usual way.
fn addresses(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for word in text.split(|c: char| !(c.is_ascii_digit() || c == '.')) {
        let word = word.trim_matches('.');
        let parts: Vec<&str> = word.split('.').collect();
        if parts.len() == 4 && parts.iter().all(|p| !p.is_empty() && p.parse::<u8>().is_ok()) {
            out.insert(word.to_owned());
        }
    }
    for word in text.split(|c: char| !(c.is_ascii_hexdigit() || c == ':')) {
        if word.len() > 6 && word.parse::<std::net::Ipv6Addr>().is_ok() {
            out.insert(word.to_owned());
        }
    }
    out
}

/// The switches of the export window that leave something out.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Switch {
    Names,
    Addresses,
    Risks,
    RackGear,
    Selection,
    OneRack,
    OneArea,
    Cables,
    Logo,
    FloorPicture,
    OneFloor,
    LeaveKinds,
    /// Everything but one kind, as the floor's "Only cameras" does it.
    OnlyKind,
    FloorRacks,
    Hardware,
    Floors,
    FloorPictures,
    Configs,
    Secrets,
    /// The columns of a list about people, about buying, and the notes.
    Columns,
    Buying,
}

/// Whether a file of a package has everything whatever is switched off, as the window says of the
/// lists and of the project file, and of all gear also in the Sheet and the racks. Anything else
/// in it is a drawing, and looked at.
fn has_all(file: &str, switch: Switch) -> bool {
    let not_of_network = ["sheet.pdf", "services.svg", "services.pdf", "racks/elevation.svg"];
    if switch == Switch::RackGear && not_of_network.contains(&file) {
        return true;
    }
    let lists = ["project.nexmap", "documentation.md", "validation-report.txt", "racks/install-packet.pdf"];
    lists.contains(&file) || file.ends_with(".csv") || file.starts_with("configs/")
}

/// What a file has nothing of at any time, so that nobody can look for it there.
fn never_has(file: &str, switch: Switch) -> bool {
    match switch {
        _ if file.ends_with(".png") => true,
        Switch::Addresses => ["floor-plans.pdf", "racks/elevation.svg"].contains(&file),
        Switch::Risks | Switch::RackGear => !file.starts_with("diagram") && file != "documentation.html",
        _ => false,
    }
}

/// The parts of what is saved that a switch is about, by name.
fn about(kind: Kind, switch: Switch, text: String) -> Vec<(String, String)> {
    let drawings = matches!(switch, Switch::Names | Switch::Addresses | Switch::Risks | Switch::RackGear);
    // Of a page with lists only the drawings in it.
    let diagram = matches!(switch, Switch::Risks | Switch::RackGear);
    let of_page = |text: &str| -> String {
        // The Sheet beside the diagram has all gear.
        let from = if diagram { text.find("aria-label=\"Network diagram\"").unwrap_or(0) } else { 0 };
        text[from..]
            .split("<svg")
            .skip(1)
            .filter_map(|s| s.split("</svg>").next())
            .collect::<Vec<_>>()
            .join("\n")
    };
    match kind {
        Kind::Documentation if drawings => vec![("documentation.html".into(), of_page(&text))],
        Kind::Package if drawings => {
            let files = text.split("\n=== ").skip(1).filter_map(|f| f.split_once('\n'));
            files
                .filter(|(name, _)| !has_all(name, switch))
                .map(|(name, own)| {
                    let own = if name.ends_with(".html") { of_page(own) } else { own.to_owned() };
                    (name.to_owned(), own)
                })
                .collect()
        }
        _ => vec![(String::new(), text)],
    }
}

/// What the samples have to bring into a file, or a switch would be tried on too little.
const SHOWN: [(Kind, &str); 5] = [
    (Kind::RackDrawing, "Between rooms"),
    (Kind::InstallPacket, "Between rooms"),
    (Kind::Plan, "What is written down"),
    (Kind::Documentation, "Network diagram"),
    (Kind::Sheet, "Find an address"),
];

/// What a list is of is chosen by picking the list.
const NO_SWITCH: &str = "has no such switch";

/// Every export by every switch: what the test looks at, and why it does not look at the rest. One
/// that is neither fails, so that somebody has to decide about it.
fn decided(kind: Kind, switch: Switch) -> Result<(), &'static str> {
    use Kind::*;
    let checked: &[Kind] = match switch {
        Switch::Names => &[Diagram, Pdf, Viewer, RackDrawing, Plan, Floor, Documentation, Package],
        Switch::Addresses | Switch::Risks | Switch::RackGear => {
            &[Diagram, Pdf, Viewer, Documentation, Package]
        }
        Switch::Selection => &[Diagram, Pdf, Viewer, Inventory, Links, Ports],
        Switch::OneRack | Switch::OneArea => &[
            Diagram,
            Pdf,
            Viewer,
            Inventory,
            Links,
            Ports,
            RackDrawing,
            InstallPacket,
            Cables,
            PowerCords,
            PowerStrips,
            PartsList,
            Labels,
        ],
        Switch::Cables => &[RackDrawing],
        Switch::Logo => {
            &[Diagram, RackDrawing, Pdf, Viewer, Documentation, InstallPacket, Plan, Floor, Sheet, Labels]
        }
        Switch::FloorPicture | Switch::OneFloor | Switch::OnlyKind | Switch::FloorRacks => &[Floor],
        Switch::LeaveKinds => &[SafeCopy, Floor],
        Switch::Hardware | Switch::Floors | Switch::FloorPictures => &[SafeCopy],
        Switch::Configs | Switch::Buying => &[Package],
        Switch::Columns => &[Inventory, Links, Ports, Services, Cables],
        Switch::Secrets => &[
            Diagram,
            Pdf,
            Viewer,
            Documentation,
            InstallPacket,
            Sheet,
            Inventory,
            Services,
            TypedList,
            Package,
            Cables,
            PartsList,
            Ports,
            Labels,
        ],
    };
    if checked.contains(&kind) {
        return Ok(());
    }
    Err(match (switch, kind) {
        (Switch::Logo, Package) => "the project file keeps it, and the window says so",
        (Switch::Secrets, SafeCopy) => "it has no notes at all",
        (Switch::Secrets, Configs) => "it has the names of things only, and says what is to be filled in",
        (Switch::Secrets, _) => "it has no notes",
        (Switch::Selection, Labels) => "a cable is labelled with both of its ends",
        _ => NO_SWITCH,
    })
}

const SWITCHES: [Switch; 21] = [
    Switch::Names,
    Switch::Addresses,
    Switch::Risks,
    Switch::RackGear,
    Switch::Selection,
    Switch::OneRack,
    Switch::OneArea,
    Switch::Cables,
    Switch::Logo,
    Switch::FloorPicture,
    Switch::OneFloor,
    Switch::LeaveKinds,
    Switch::OnlyKind,
    Switch::FloorRacks,
    Switch::Hardware,
    Switch::Floors,
    Switch::FloorPictures,
    Switch::Configs,
    Switch::Secrets,
    Switch::Columns,
    Switch::Buying,
];

/// Fails to compile when there is a new choice, so that it gets a switch above or a reason here.
fn nothing_new(choices: Choices) {
    let Choices {
        labels: _,
        addresses: _,
        // Only a person who switches it on has them without names.
        bare_addresses: _,
        risks: _,
        rack_gear: _,
        // Tested by itself below, as the design has to have some.
        hidden: _,
        reach: _,
        reach_as_open: _,
        selection: _,
        cables: _,
        names: _,
        logo: _,
        floor: _,
        floor_picture: _,
        // How large it is drawn.
        floor_ratio: _,
        leave_out: _,
        floor_leave_out: _,
        floor_racks: _,
        keep_hardware: _,
        // Tested where the safe copy is, in the tests of the window.
        keep_words: _,
        keep_floors: _,
        keep_floor_pictures: _,
        configs: _,
        keep_secrets: _,
        // Tested by itself below, as each kind of label has its own.
        label: _,
        // Puts names back that the drawing does not have. The window says so.
        names_on_click: _,
        no_columns: _,
        buying: _,
        // It says what is left to order, and leaves no line out.
        there: _,
        // The same rack from another side. The list beside it says what is mounted at the back.
        rear: _,
        // These choose how it looks, and not what is in it.
        kind: _,
        picture: _,
        rack_picture: _,
        packet_png: _,
        markdown: _,
        scale: _,
        ground: _,
        projection: _,
        colour_by: _,
        paper: _,
        landscape: _,
        pages: _,
        page: _,
        syntaxes: _,
        unit: _,
        by_kind: _,
        arranged: _,
        sheet_paper: _,
        // The day, and who made it: the person says so in the settings.
        date: _,
        author: _,
        // A project with a password goes along as it was saved, and the window says so.
        sealed: _,
    } = choices;
}

impl Full {
    /// The texts and ids that are in this, whatever it is.
    fn of(&self, thing: &impl std::fmt::Debug) -> BTreeSet<String> {
        marks(&format!("{thing:?}"))
    }

    /// Everything but what somebody wrote on the drawing itself, which stays, and the window says
    /// that it does.
    fn words(&self) -> BTreeSet<String> {
        let all = self.said.keys().filter(|w| self.said[*w] != "objects");
        all.cloned().collect()
    }

    /// What is said only of these devices and of what is joined to them.
    fn devices(&self, are: impl Fn(&Device) -> bool) -> BTreeSet<String> {
        let d = &self.design;
        let own: Vec<&Device> = d.devices.iter().filter(|x| are(x)).collect();
        let mut out: BTreeSet<String> = own.iter().flat_map(|x| self.of(*x)).collect();
        for l in d.links.iter().filter(|l| own.iter().any(|x| l.touches(&x.id))) {
            out.extend(self.of(l));
        }
        // Where they stand and what is on them is said of others too.
        let others = d.devices.iter().filter(|x| !are(x)).flat_map(|x| self.of(x));
        let shared: BTreeSet<String> = others.collect();
        out.into_iter().filter(|w| !shared.contains(w)).collect()
    }
}

/// Turns the switch, and says what must not be in the file then.
fn turn(full: &Full, switch: Switch, c: &mut Choices) -> BTreeSet<String> {
    let d = &full.design;
    let rack = d.racks.at(0).unwrap().id.clone();
    let words = |all: &[&str]| all.iter().map(|w| (*w).to_owned()).collect::<BTreeSet<String>>();
    let outside = |inside: &dyn Fn(&Device) -> bool| {
        let mut out = full.devices(|x| !inside(x));
        out.extend(d.services.iter().flat_map(|x| full.of(x)));
        out.extend(d.people.iter().flat_map(|x| full.of(x)));
        out
    };
    match switch {
        Switch::Names => {
            (c.labels, c.names) = (false, false);
            full.words()
        }
        Switch::Addresses => {
            c.addresses = false;
            // The one that is written on the drawing itself stays in a picture of it.
            let written = if c.kind == Kind::Viewer { "" } else { WRITTEN };
            addresses(&to_json(d).unwrap()).into_iter().filter(|a| a != written).collect()
        }
        Switch::Risks => {
            c.risks = false;
            words(&["link with no backup", "links that disagree"])
        }
        Switch::RackGear => {
            c.rack_gear = false;
            let gone: BTreeSet<Id> = rack_only(d).cloned().collect();
            assert!(!gone.is_empty());
            full.devices(|x| gone.contains(&x.id))
        }
        Switch::Selection => {
            let own: std::collections::HashSet<Id> =
                d.links.iter().take(2).flat_map(|l| [l.source_id.clone(), l.target_id.clone()]).collect();
            (c.reach, c.selection) = (Reach::Selection, own.clone());
            outside(&|x| own.contains(&x.id))
        }
        Switch::OneRack | Switch::OneArea => {
            let place = d.racks.at(0).unwrap().location_id.clone();
            let area = switch == Switch::OneArea;
            let inside = |r: &Rack| if area { r.location_id == place } else { r.id == rack };
            let mut gone = outside(&|x| {
                x.rack_id.as_ref().is_some_and(|id| d.racks.get(id.as_str()).is_some_and(inside))
            });
            gone.extend(d.racks.iter().filter(|r| !inside(r)).flat_map(|r| full.of(r)));
            // Where the racks inside are is said of others that stand there.
            for own in d.racks.iter().filter(|r| inside(r)).map(|r| full.of(r)) {
                gone.retain(|w| !own.contains(w));
            }
            // A cable that leaves says where it goes.
            for cable in d.rack_cables.iter() {
                let ends = [&cable.a_end, &cable.b_end].map(|e| d.devices.get(e.device_id.as_str()).unwrap());
                let racks = ends.map(|x| x.rack_id.as_ref().and_then(|r| d.racks.get(r.as_str())));
                if racks.iter().flatten().any(|r| inside(r)) {
                    for (end, own) in [&cable.a_end, &cable.b_end].into_iter().zip(ends) {
                        let port = own.interfaces.iter().find(|p| p.id == end.iface_id).unwrap();
                        // Its note often says what hangs there.
                        gone.retain(|w| !full.of(&(&own.name, &port.name, &port.notes)).contains(w));
                    }
                    // It may go past the cable managers there.
                    let past = d.devices.iter().filter(|x| nexmap_rack::gear::is_cable_manager(x));
                    past.for_each(|x| gone.retain(|w| !full.of(&x.name).contains(w)));
                    racks.iter().flatten().for_each(|r| gone.retain(|w| !full.of(&r.name).contains(w)));
                }
            }
            c.reach = if area { Reach::Area(place) } else { Reach::Rack(rack) };
            gone
        }
        Switch::Cables => {
            c.cables = false;
            d.rack_cables.iter().flat_map(|x| x.label.clone()).chain([CABLE.to_owned()]).collect()
        }
        Switch::Logo => {
            (c.logo, c.label.logo) = (false, false);
            let picture: &[&str] = match c.kind {
                Kind::Viewer => &["data:image/png"],
                Kind::Sheet | Kind::Labels => &["data:image/png", "/subtype /image"],
                _ => &[],
            };
            words(&[&["qorganisation0x"], picture].concat())
        }
        Switch::FloorPicture => {
            // Only its pixels go out, so no word on it can be looked for. The logo is a picture too.
            (c.floor_picture, c.logo) = (false, false);
            words(&["data:image/png", "/subtype /image"])
        }
        Switch::OneFloor => {
            c.floor = Some(d.floor_plans.at(0).unwrap().id.clone());
            let other = d.floor_plans.at(1).unwrap();
            other
                .location_id
                .iter()
                .flat_map(|l| full.of(&d.locations.get(l.as_str()).unwrap().name))
                .collect()
        }
        Switch::LeaveKinds => {
            c.left_out_mut().insert(nexmap_rack::kinds::cameras().to_owned());
            let is = |x: &Device| nexmap_rack::kinds::kind_of(x) == nexmap_rack::kinds::cameras();
            let own: Vec<&Device> = d.devices.iter().filter(|x| is(x)).collect();
            assert!(!own.is_empty());
            let mut gone = full.devices(is);
            gone.extend(own.iter().flat_map(|x| addresses(&format!("{x:?}"))));
            gone.extend(words(&["\"camera\""]));
            gone
        }
        Switch::OnlyKind => {
            let is = |x: &Device| nexmap_rack::kinds::kind_of(x) == nexmap_rack::kinds::cameras();
            let rest =
                d.devices.iter().filter(|x| !is(x)).map(|x| nexmap_rack::kinds::kind_of(x).to_string());
            c.left_out_mut().extend(rest);
            c.floor_racks = false;
            let mut gone = full.devices(|x| !is(x));
            gone.extend(
                d.racks.iter().flat_map(|r| full.of(&r.name)).chain(words(&["rack", "access point"])),
            );
            gone
        }
        Switch::FloorRacks => {
            c.floor_racks = false;
            d.racks.iter().flat_map(|r| full.of(&r.name)).chain(words(&["rack"])).collect()
        }
        Switch::Hardware => {
            c.keep_hardware = false;
            full.words()
        }
        Switch::Floors => words(&["\"floorplans\":[{", "\"spots\":[{"]),
        Switch::FloorPictures => {
            c.keep_floors = true;
            words(&["data:image/png"])
        }
        Switch::Configs => {
            c.configs = false;
            words(&["=== configs/"])
        }
        Switch::Columns => {
            c.no_columns = Group::ALL.to_vec();
            let own: &[&str] = match c.kind {
                Kind::Inventory => &["devices.owner", "devices.serial", "devices.assetTag", "devices.notes"],
                Kind::Links => &["links.circuitId"],
                Kind::Ports => &["interfaces.notes"],
                Kind::Cables => &["interfaces.notes", "rackCables.notes"],
                _ => &["people.name", "services.notes"],
            };
            let is_own = |of: &str| own.contains(&of);
            full.said.iter().filter(|(_, of)| is_own(of)).map(|(word, _)| word.clone()).collect()
        }
        Switch::Secrets => {
            c.keep_secrets = false;
            words(&["hunter2hunter"])
        }
        Switch::Buying => {
            c.buying = false;
            words(&["\"priceusd\":", "price_usd", "qdiscount0x"])
        }
    }
}

/// The same with everything in it that the switch is about.
fn before(full: &Full, switch: Switch, on: &Choices) -> Choices {
    let mut c = on.clone();
    match switch {
        Switch::Secrets => c.keep_secrets = true,
        Switch::Buying => c.buying = true,
        Switch::FloorPicture => c.logo = false,
        // NexMap knows none of these words, so each has to be let through.
        Switch::Hardware => {
            let all = full.design.devices.iter();
            c.keep_words = all.flat_map(|x| [x.vendor.clone(), x.model.clone()]).flatten().collect();
        }
        Switch::Floors => c.keep_floors = true,
        Switch::FloorPictures => (c.keep_floors, c.keep_floor_pictures) = (true, true),
        _ => {}
    }
    c
}

/// The files that a kind is saved as, but for pictures: those are made from the same drawing.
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
    let with = |change: &dyn Fn(&mut Choices)| {
        let mut c = base.clone();
        change(&mut c);
        c
    };
    match kind {
        Kind::Diagram | Kind::Viewer => vec![
            base.clone(),
            with(&|c| (c.projection, c.colour_by) = (Drawn::Iso, Some(ColourBy::Subnet))),
            with(&|c| (c.projection, c.colour_by) = (Drawn::Blueprint, Some(ColourBy::Vlan))),
            with(&|c| c.colour_by = Some(ColourBy::Location)),
            with(&|c| c.colour_by = Some(ColourBy::Vendor)),
        ],
        Kind::Pdf => {
            let site = Pages::Sites(Level::Site);
            let all = [Pages::One, Pages::Sheets, Pages::Areas, site, Pages::Views];
            all.into_iter().map(|pages| with(&|c| c.pages = pages)).collect()
        }
        Kind::Floor => [RackPicture::Svg, RackPicture::Pdf, RackPicture::Png]
            .into_iter()
            .map(|picture| with(&|c| c.rack_picture = picture))
            .collect(),
        Kind::RackDrawing | Kind::Plan | Kind::Sheet => {
            vec![base.clone(), with(&|c| c.rack_picture = RackPicture::Pdf)]
        }
        Kind::Documentation => vec![base.clone(), with(&|c| c.markdown = true)],
        Kind::Labels => {
            let all = [labels::Kind::Cables, labels::Kind::Devices, labels::Kind::Ports];
            all.into_iter().map(|k| with(&|c| (c.label.kind, c.label.logo) = (k, true))).collect()
        }
        _ => vec![base],
    }
}

/// Which of these are in a text, whatever the size of their letters.
fn still_in<'a>(text: &str, gone: &'a BTreeSet<String>) -> Vec<&'a String> {
    let marked = marks(text);
    let numbers = addresses(text);
    let small = text.to_lowercase();
    let tight: String = small.split_whitespace().collect();
    let is_in = |w: &String| match w.as_bytes() {
        [b'q', .., b'x'] => marked.contains(w),
        [b'0'..=b'9', ..] => numbers.contains(w),
        [b'"', ..] => tight.contains(w),
        _ => small.contains(&w.to_lowercase()),
    };
    gone.iter().filter(|w| is_in(w)).collect()
}

#[test]
fn what_is_switched_off_is_not_in_the_file() {
    nothing_new(Choices::default());
    let full = &full();
    let wrong: Vec<String> = std::thread::scope(|all| {
        let each: Vec<_> = Kind::all().map(|kind| all.spawn(move || wrong_in(full, kind))).collect();
        each.into_iter().flat_map(|one| one.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What is in the files of a kind with the switch that should leave it out turned off.
fn wrong_in(full: &Full, kind: Kind) -> Vec<String> {
    let mut wrong = Vec::new();
    let made =
        |c: &Choices| make(&full.design, c).map(|made| format!("{}\n{}", words(&made.bytes), made.file_name));
    // What a switch leaves out has to be in some file of the kind while it is on, or this would
    // prove nothing.
    let mut seen: BTreeSet<(usize, String)> = BTreeSet::new();
    let mut asked = seen.clone();
    let whole: Vec<(Choices, String)> = files(kind)
        .into_iter()
        .map(|on| {
            let text = made(&on).unwrap_or_default();
            (on, text)
        })
        .collect();
    let all: String = whole.iter().map(|(_, text)| text.to_lowercase()).collect();
    let missing = SHOWN.iter().filter(|(k, says)| *k == kind && !all.contains(&says.to_lowercase()));
    wrong.extend(missing.map(|(_, says)| format!("{kind:?} never says {says:?}")));
    for (on, whole) in whole {
        for switch in SWITCHES.into_iter().filter(|s| decided(kind, *s).is_ok()) {
            let mut off = on.clone();
            let gone = turn(full, switch, &mut off);
            assert!(!gone.is_empty(), "{kind:?} {switch:?}");
            // Labels of one kind may have nothing to say of a part.
            let Ok(text) = made(&off) else { continue };
            let had = match switch {
                Switch::Secrets
                | Switch::Buying
                | Switch::Hardware
                | Switch::Floors
                | Switch::FloorPicture
                | Switch::FloorPictures => made(&before(full, switch, &on)).unwrap(),
                _ => whole.clone(),
            };
            for (file, had) in about(kind, switch, had) {
                if !never_has(&file, switch) {
                    asked.insert((switch as usize, file.clone()));
                }
                if !still_in(&had, &gone).is_empty() {
                    seen.insert((switch as usize, file));
                }
            }
            for (file, text) in about(kind, switch, text) {
                let left = still_in(&text, &gone);
                if left.is_empty() {
                    continue;
                }
                let what = |w: &&String| full.said.get(*w).map_or(w.as_str(), String::as_str).to_owned();
                let kinds: BTreeSet<String> = left.iter().map(what).collect();
                wrong.push(format!(
                    "{kind:?} {file} {:?} {:?} {:?} without {switch:?}: {} such as {} of {kinds:?}",
                    on.projection,
                    on.colour_by,
                    on.pages,
                    left.len(),
                    left[0]
                ));
            }
        }
    }
    let blind = asked.difference(&seen);
    wrong.extend(blind.map(|(switch, file)| {
        format!(
            "{kind:?} {file} never had what {:?} leaves out",
            SWITCHES.iter().find(|s| **s as usize == *switch)
        )
    }));
    wrong
}

/// Racks alone have other files: there is no diagram, and the page with the lists has the racks.
/// What a Compose file called them is a name, and no list says that it has it.
#[test]
fn without_names_no_container_is_named_in_any_file() {
    use Kind::*;
    let full = &full();
    let named = |c: &Choices| {
        let all = marks(&words(&make(&full.design, c).unwrap().bytes));
        let of = |w: &String| full.said.get(w).map_or("", String::as_str);
        all.iter().any(|w| ["services.project", "services.container"].contains(&of(w)))
    };
    for kind in [Diagram, Pdf, Viewer, RackDrawing, Plan, Floor, Documentation, Package, Sheet, SafeCopy] {
        let bare = Choices { kind, labels: false, names: false, ..Default::default() };
        assert!(!named(&bare), "{kind:?}");
    }
    for kind in [Package, Services] {
        assert!(named(&Choices { kind, ..Default::default() }), "{kind:?}");
    }
}

/// What a table called something that nobody has explained yet is a name as well.
#[test]
fn without_names_nobodys_own_words_are_in_any_file() {
    use Kind::*;
    let mut design = full().design;
    let named = |name: &str| Need { named: Some(name.into()), ..Need::new([]) };
    let ids: Vec<Id> = design.services.iter().map(|s| s.id.clone()).collect();
    for id in &ids[..3] {
        design.services.update(id.as_str(), |s| {
            s.needs.push(named("qopenneed"));
            (s.runs_on, s.runs_on_named) = (Vec::new(), Some("qopenplace".into()));
            s.priority = Some("qhowmuch".into());
        });
    }
    let says = |c: &Choices| {
        let all = words(&make(&design, c).unwrap().bytes);
        ["qopenneed", "qopenplace", "qhowmuch"].map(|w| all.contains(w))
    };
    for kind in [Diagram, Pdf, Viewer, RackDrawing, Plan, Floor, Documentation, Package, SafeCopy] {
        let bare = Choices { kind, labels: false, names: false, ..Default::default() };
        assert_eq!(says(&bare), [false; 3], "{kind:?}");
    }
    assert_eq!(says(&Choices { kind: Services, ..Default::default() }), [true; 3]);
}

/// Some people call a port by its address. Without names nobody looks for one in a drawing.
#[test]
fn without_names_no_port_is_named_by_an_address() {
    const NAMED: [&str; 5] =
        ["10.77.41.7", "lan 10.77.41.8/24", "2a02:4b1d:77::5", "024b.1d77.192a", "02:4b:1d:77:19:2b"];
    const TELLS: [&str; 5] = ["10.77.41", "2a02:4b1d", "4b1d", "1d77", "4b:1d"];
    let mut full = full();
    let d = &mut full.design;
    for (i, id) in d.devices.ids().cloned().collect::<Vec<Id>>().iter().enumerate() {
        d.devices.update(id.as_str(), |x| {
            for (j, port) in x.interfaces.iter_mut().enumerate() {
                port.name = if j == 1 { "Gi1/0/77".into() } else { NAMED[(i + j) % 5].into() };
            }
        });
    }
    for (i, id) in d.links.ids().cloned().collect::<Vec<Id>>().iter().enumerate() {
        d.links.update(id.as_str(), |l| {
            l.source_interface = Some(NAMED[i % 5].into());
            l.target_interface = Some("Gi1/0/77".into());
        });
    }
    let (mut told, mut ordinary) = (0, 0);
    for kind in Kind::all().filter(|k| decided(*k, Switch::Names).is_ok()) {
        for on in files(kind) {
            let mut off = on.clone();
            turn(&full, Switch::Names, &mut off);
            let text = |c| about(kind, Switch::Names, words(&make(&full.design, c).unwrap().bytes));
            let tells = |text: &str| TELLS.iter().any(|t| text.contains(t));
            told += text(&on).iter().filter(|(_, text)| tells(text)).count();
            for (file, text) in text(&off) {
                assert!(!tells(&text), "{kind:?} {file} {:?}", on.projection);
                ordinary += usize::from(text.contains("Gi1/0/77"));
            }
        }
    }
    assert!(told > 0 && ordinary > 0, "{told} {ordinary}");
}

#[test]
fn racks_alone_say_no_names_either() {
    let mut full = full();
    let d = &mut full.design;
    d.devices.retain(|x| x.rack_id.is_some());
    for id in d.devices.ids().cloned().collect::<Vec<Id>>() {
        d.devices.update(id.as_str(), |x| (x.x, x.y) = (-9999., -9999.));
    }
    d.links.retain(|_| false);
    d.subnets.retain(|_| false);
    d.objects.retain(|_| false);
    assert!(nexmap_export::document::is_only_racks(d));
    for kind in [Kind::Documentation, Kind::Package, Kind::RackDrawing] {
        for on in files(kind).into_iter().filter(|c| !c.markdown) {
            let mut off = on.clone();
            let gone = turn(&full, Switch::Names, &mut off);
            let text = |c| about(kind, Switch::Names, words(&make(&full.design, c).unwrap().bytes));
            assert!(text(&on).iter().any(|(_, text)| !still_in(text, &gone).is_empty()), "{kind:?}");
            for (file, text) in text(&off) {
                assert_eq!(still_in(&text, &gone), Vec::<&String>::new(), "{kind:?} {file}");
            }
        }
    }
}

/// No text can be looked for in the dots of a PNG, so it is compared: a floor without something is
/// the same file as one that never had it.
#[test]
fn a_floor_without_something_is_the_same_as_one_that_never_had_it() {
    let full = &full();
    let cameras = nexmap_rack::kinds::cameras();
    let is = |x: &Device| nexmap_rack::kinds::kind_of(x) == cameras;
    let mut renamed = full.design.clone();
    renamed.project.name = "Another".into();
    let ids = |d: &Document| d.devices.ids().cloned().collect::<Vec<Id>>();
    for id in ids(&renamed) {
        renamed.devices.update(id.as_str(), |x| (x.name, x.notes) = ("Another".into(), None));
    }
    for id in renamed.racks.ids().cloned().collect::<Vec<Id>>() {
        renamed.racks.update(id.as_str(), |x| x.name = "Another".into());
    }
    for id in renamed.locations.ids().cloned().collect::<Vec<Id>>() {
        renamed.locations.update(id.as_str(), |x| x.name = "Another".into());
    }
    let stays = |keep: &dyn Fn(&Spot) -> bool| {
        let mut out = full.design.clone();
        out.spots.retain(|s| keep(s));
        out
    };
    let camera = |s: &Spot| full.design.devices.get(s.what.id.as_str()).is_some_and(is);
    let rack = |s: &Spot| s.what.kind == SpotKind::Rack;
    // A floor on which nothing is left gets no page.
    let mut only_cameras = stays(&camera);
    let with: BTreeSet<Id> = only_cameras.spots.iter().map(|s| s.floor_plan_id.clone()).collect();
    only_cameras.floor_plans.retain(|p| with.contains(&p.id));
    let each = [
        (Switch::Names, renamed),
        (Switch::LeaveKinds, stays(&|s| !camera(s))),
        (Switch::OnlyKind, only_cameras),
        (Switch::FloorRacks, stays(&|s| !rack(s))),
    ];
    for on in files(Kind::Floor) {
        for (switch, never) in &each {
            let mut off = on.clone();
            turn(full, *switch, &mut off);
            let (one, other) = (make(&full.design, &off).unwrap(), make(never, &off).unwrap());
            assert!(one.bytes == other.bytes, "{:?} {switch:?}", on.rack_picture);
            assert_eq!(one.file_name, other.file_name);
            assert!(one.bytes != make(&full.design, &on).unwrap().bytes, "{:?} {switch:?}", on.rack_picture);
        }
    }
}

/// Pictures too: nothing of a name is in their dots. They are compared with those of the same design
/// where every name is another one.
#[test]
fn a_picture_without_names_is_the_same_whatever_the_names_are() {
    let full = &full();
    let mut other = full.design.clone();
    let mut text = to_json(&other).unwrap();
    for word in full.said.iter().filter(|(_, of)| of.as_str() != "id" && of.as_str() != "objects") {
        // As long as before, so that only what is said can differ.
        text = text.replace(word.0.as_str(), &format!("z{}y", &word.0[1..word.0.len() - 1]));
    }
    other = nexmap_model::load(text.as_bytes()).unwrap().document;
    for kind in [Kind::Diagram, Kind::RackDrawing, Kind::Plan] {
        for picture in [(Picture::Png, RackPicture::Png), (Picture::Svg, RackPicture::Svg)] {
            // Which colour a place or a maker has goes by its name, as on the screen.
            let plain = |c: &Choices| {
                c.rack_picture != RackPicture::Pdf
                    && !matches!(c.colour_by, Some(ColourBy::Location | ColourBy::Vendor))
            };
            for on in files(kind).into_iter().filter(plain) {
                let named = Choices { picture: picture.0, rack_picture: picture.1, ..on };
                let bare = Choices { labels: false, names: false, ..named.clone() };
                let of = |d: &Document, c: &Choices| make(d, c).unwrap().bytes;
                assert!(of(&full.design, &bare) == of(&other, &bare), "{kind:?} {picture:?}");
                assert!(of(&full.design, &named) != of(&other, &named), "{kind:?} {picture:?}");
            }
        }
    }
}

/// What stands on a hidden layer is in no drawing, and not in the page around one.
#[test]
fn a_hidden_layer_is_in_the_file_only_when_it_is_asked_for() {
    let full = &full();
    let mut design = full.design.clone();
    let layer = Layer { id: Id::from("away"), name: "Away".into(), ..design.layers.at(0).unwrap().clone() };
    design.layers.insert(Layer { visible: false, ..layer.clone() });
    let drawn: Vec<Id> = design.devices.iter().filter(|d| !d.is_parked()).map(|d| d.id.clone()).collect();
    let gone = &drawn[0];
    design.devices.update(gone.as_str(), |d| d.layer_id = layer.id.clone());
    let link = design.links.iter().find(|l| !l.touches(gone)).unwrap().id.clone();
    design.links.update(link.as_str(), |l| l.layer_id = layer.id.clone());
    let link_said = full.of(design.links.get(link.as_str()).unwrap());
    let ends = design.links.get(link.as_str()).unwrap().clone();
    let mut never = design.clone();
    never.links.remove(link.as_str());
    never.remove_devices(&[gone.clone()].into());
    let mut said = full.devices(|d| d.id == *gone);
    said.extend(link_said);
    for end in [&ends.source_id, &ends.target_id] {
        let near = full.of(design.devices.get(end.as_str()).unwrap());
        said.retain(|w| !near.contains(w));
    }
    let others: BTreeSet<String> = never.devices.iter().flat_map(|d| full.of(d)).collect();
    said.retain(|w| !others.contains(w));
    assert!(said.len() > 3);
    for kind in [Kind::Diagram, Kind::Pdf, Kind::Viewer, Kind::Documentation, Kind::Package] {
        // A saved view says by itself which layers it has.
        for on in files(kind).into_iter().filter(|c| !c.markdown && c.pages != Pages::Views) {
            assert_eq!(on.on_hidden_layers(&design), 2, "{kind:?}");
            let text = |c: &Choices| {
                let made = make(&design, c).unwrap();
                let parts = about(kind, Switch::RackGear, words(&made.bytes)).into_iter();
                parts.filter(|(name, _)| !has_all(name, Switch::RackGear)).map(|(_, t)| t).collect::<String>()
            };
            let left = still_in(&text(&on), &said);
            assert!(
                left.is_empty(),
                "{kind:?} {:?} {left:?} {:?}",
                on.pages,
                left.iter().map(|w| &full.said[*w]).collect::<Vec<_>>()
            );
            let asked = Choices { hidden: true, ..on };
            assert!(!still_in(&text(&asked), &said).is_empty(), "{kind:?}");
        }
    }
    for picture in [Picture::Png, Picture::Svg] {
        let choices = Choices { kind: Kind::Diagram, picture, scale: 1, ..Choices::default() };
        let of = |d: &Document| make(d, &choices).unwrap().bytes;
        assert!(of(&design) == of(&never), "{picture:?}");
        assert!(of(&design) != of(&full.design), "{picture:?}");
    }
    // The project in a package keeps its layers as they are, also when all is drawn.
    let choices = Choices { kind: Kind::Package, hidden: true, scale: 1, ..Choices::default() };
    let made = make(&design, &choices).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&made.bytes[..])).unwrap();
    let mut project = String::new();
    zip.by_name("project.nexmap").unwrap().read_to_string(&mut project).unwrap();
    let kept = nexmap_model::load(project.as_bytes()).unwrap().document;
    assert!(!kept.layers.get("away").unwrap().visible);
}

/// Each thing that a label can say, left off.
#[test]
fn a_label_does_not_say_what_is_left_off_it() {
    // Fails to compile when there is a new one, so that it gets a line below or a reason here.
    let labels::Fields {
        cable_label: _,
        near: _,
        far: _,
        note: _,
        colour: _,
        length: _,
        kind: _,
        model: _,
        asset_tag: _,
        goes_to: _,
        rack_unit: _,
        // Which of the same labels are printed, or what their lengths are in.
        unused: _,
        unit: _,
        panel: _,
        // Has the whole path of the thing, whatever else is off. The window says so.
        qr: _,
    } = labels::Fields::default();
    let mut full = full();
    let cables: Vec<Id> = full.design.rack_cables.ids().cloned().collect();
    for id in &cables {
        full.design.rack_cables.update(id.as_str(), |c| {
            c.length_ft = Some(nexmap_engine::LengthUnit::Metres.to_feet(77.7));
            c.kind = Some(CableKind::Cat6a);
        });
    }
    let end = full.design.rack_cables.at(0).unwrap().a_end.clone();
    full.design.devices.update(end.device_id.as_str(), |d| {
        let port = d.interfaces.iter_mut().find(|p| p.id == end.iface_id).unwrap();
        port.notes = Some("Till 77".into());
    });
    let of = |field: &str| -> BTreeSet<String> {
        full.said.iter().filter(|(_, f)| f.as_str() == field).map(|(w, _)| w.clone()).collect()
    };
    let one = |word: &str| BTreeSet::from([word.to_owned()]);
    let panel = |d: &&Device| d.device_type == DeviceType::PatchPanel;
    let ends = full.design.devices.iter().filter(|d| !panel(d)).flat_map(|d| marks(&d.name)).collect();
    type Off = fn(&mut labels::Fields);
    let each: [(labels::Kind, Off, BTreeSet<String>); 10] = [
        (labels::Kind::Cables, |f| f.cable_label = false, of("rackCables.label")),
        (labels::Kind::Cables, |f| (f.near, f.far) = (false, false), of("devices.name")),
        (labels::Kind::Cables, |f| f.note = false, one("till 77")),
        (labels::Kind::Cables, |f| f.colour = false, one("green")),
        (labels::Kind::Cables, |f| f.length = false, one(" 77.7 m")),
        (labels::Kind::Cables, |f| f.kind = false, one("cat 6a")),
        (labels::Kind::Cables, |f| f.rack_unit = false, of("racks.name")),
        (labels::Kind::Devices, |f| f.model = false, of("devices.model")),
        (labels::Kind::Devices, |f| f.asset_tag = false, of("devices.assetTag")),
        (labels::Kind::Ports, |f| f.goes_to = false, ends),
    ];
    for (i, (kind, turn, gone)) in each.into_iter().enumerate() {
        let mut fields = labels::Fields { unit: nexmap_engine::LengthUnit::Metres, ..Default::default() };
        let text = |fields| {
            let all = labels::labels(&full.design, kind, &labels::LabelScope::All, fields, false);
            let tape = labels::Stock::Tape(labels::tapes()[labels::tapes().len() - 1]);
            words(
                &labels::pdf(&full.design, &labels::Job::new(&all, labels::JobOptions::new(tape)))
                    .unwrap()
                    .bytes,
            )
        };
        assert!(!still_in(&text(fields), &gone).is_empty(), "{i} never had it: {gone:?}");
        turn(&mut fields);
        assert_eq!(still_in(&text(fields), &gone), Vec::<&String>::new(), "{i}");
    }
}

/// From somebody's table to the printed page, with every question still open.
#[test]
fn a_messy_table_is_on_the_printed_page() {
    let machines = include_str!("../../../import/tests/fixtures/services_machines.txt");
    for (vms, table) in [
        ("", include_str!("../../../import/tests/fixtures/services_school.txt")),
        ("", include_str!("../../../import/tests/fixtures/services_wiki.txt")),
        (machines, include_str!("../../../import/tests/fixtures/services_company.txt")),
    ] {
        let mut design = Document::new("From a table");
        for text in [vms, table].iter().filter(|t| !t.is_empty()) {
            let preview = nexmap_import::read_text(text, &design).unwrap();
            preview.apply(&mut design);
        }
        let flat = |t: &str| t.split_whitespace().collect::<String>().to_lowercase();
        let page =
            flat(&words(&make(&design, &Choices { kind: Kind::Sheet, ..Default::default() }).unwrap().bytes));
        let gone: Vec<&str> =
            design.services.iter().map(|s| s.name.as_str()).filter(|n| !page.contains(&flat(n))).collect();
        assert!(design.services.len() >= 40 && gone.is_empty(), "{gone:?}");
        let open = design.open_names();
        assert!(!open.is_empty(), "the test asks for nothing");
        let first = flat(&open[0].name);
        assert!(page.contains(&first), "{first} is not on the page");
    }
}
