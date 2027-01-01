//! Which file has what things cost, what lies in stock, what somebody noted at a port or a cable, and
//! who looks after a service. Each is a mark that nothing else says.

#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, HashSet};

use nexmap_app::transfer::{self, Choices, Kind};
use nexmap_model::*;
use nexmap_rack::templates::template;

const PRICE: &str = "73519.17";

fn unpacked(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    if bytes.starts_with(b"PK") {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        for i in 0..zip.len() {
            let mut one = Vec::new();
            std::io::Read::read_to_end(&mut zip.by_index(i).unwrap(), &mut one).unwrap();
            out.extend(unpacked(&one));
        }
    }
    out
}

/// What is hidden in a design, and how it is called here.
const MARKS: [(&str, &str); 14] = [
    ("price", PRICE),
    ("stock", "4711.25"),
    ("spare", "815.75"),
    ("buying note", "Qbuynote"),
    ("own line", "Qownline"),
    ("own amount", "6173.5"),
    ("stock model", "Qstockmodel"),
    ("port note", "Qportnote"),
    ("cable note", "Qcablenote"),
    ("keeper", "Qkeeper"),
    ("contact", "qcontact@example.net"),
    ("priority", "Qpriority"),
    ("open place", "Qopenplace"),
    ("open need", "Qopenneed"),
];

fn design() -> Document {
    let mut d = nexmap_plan::templates::build("redundant-office").unwrap();
    for key in ["office-server-room-24u", "office-idf-12u"] {
        template(key).unwrap().add_to(&mut d).unwrap();
    }
    let ids: Vec<Id> = d.devices.ids().cloned().collect();
    for id in &ids {
        d.devices.update(id.as_str(), |x| {
            x.price_usd = Some(73519.17);
            x.interfaces.iter_mut().for_each(|p| p.notes = Some("Qportnote".into()));
        });
    }
    let mounted: Vec<&Device> =
        d.devices.iter().filter(|x| x.ru.is_some() && x.interfaces.len() > 3).collect();
    let end =
        |x: &Device, i: usize| PortRef { device_id: x.id.clone(), iface_id: x.interfaces[i].id.clone() };
    let made: Vec<RackCable> =
        mounted.windows(2).map(|w| RackCable::new(end(w[0], 0), end(w[1], 1), "#112233")).collect();
    d.rack_cables.extend(made);
    let cables: Vec<Id> = d.rack_cables.ids().cloned().collect();
    assert!(cables.len() > 5);
    for id in &cables {
        d.rack_cables.update(id.as_str(), |c| {
            (c.notes, c.label) = (Some("Qcablenote".into()), Some("L-1".into()));
        });
    }
    d.purchases.insert(Purchase {
        own: Some(true),
        name: Some("Qownline".into()),
        quantity: Some(6173.5),
        have: Some(4711.25),
        spare: Some(815.75),
        note: Some("Qbuynote".into()),
        ..Purchase::new()
    });
    d.purchases.insert(Purchase {
        kind: Some("Switch".into()),
        model: Some("Qstockmodel".into()),
        have: Some(4711.25),
        spare: Some(815.75),
        note: Some("Qbuynote".into()),
        ..Purchase::new()
    });
    let who =
        Person { contact: Some("qcontact@example.net".into()), ..Person::new("Qkeeper", PersonKind::Person) };
    let mut one = Service::new("Wiki");
    one.keepers = vec![who.id.clone()];
    one.priority = Some("Qpriority".into());
    one.runs_on_named = Some("Qopenplace".into());
    one.needs = vec![Need { named: Some("Qopenneed".into()), ..Need::new([]) }];
    let mut two = Service::new("Mail");
    two.runs_on = vec![Target::device(ids[0].clone())];
    two.keepers = one.keepers.clone();
    two.needs = vec![Need::new([Target::service(one.id.clone())])];
    d.people.insert(who);
    d.services.insert(one);
    d.services.insert(two);
    d
}

fn found(d: &Document, choices: &Choices) -> Option<BTreeMap<&'static str, bool>> {
    let made = transfer::make_as(d, choices).ok()?;
    let text = String::from_utf8_lossy(&unpacked(&made.bytes)).into_owned();
    Some(MARKS.iter().map(|(name, mark)| (*name, text.contains(mark))).filter(|(_, is)| *is).collect())
}

#[test]
fn what_stays_with_you_is_in_no_file_for_others() {
    let d = design();
    let buying: HashSet<&str> = ["price", "stock", "spare", "buying note", "stock model"].into();
    let mut wrong = Vec::new();
    for kind in Kind::all() {
        for names in [true, false] {
            for more in [false, true] {
                let mut choices = Choices {
                    kind,
                    picture: transfer::Picture::Svg,
                    rack_picture: transfer::RackPicture::Svg,
                    markdown: more,
                    names,
                    keep_floors: more,
                    keep_secrets: more,
                    ..Choices::default()
                };
                choices.show_names(names);
                let Some(all) = found(&d, &choices) else {
                    println!("{kind:?}: none");
                    continue;
                };
                let all: Vec<&str> = all.into_keys().collect();
                println!("{kind:?} names={names} more={more}: {all:?}");
                let told: Vec<&&str> = all.iter().filter(|m| buying.contains(**m)).collect();
                if kind != Kind::PartsList && !told.is_empty() {
                    wrong.push(format!("{kind:?} {told:?}"));
                }
                if kind == Kind::SafeCopy && !all.is_empty() {
                    wrong.push(format!("{kind:?} {all:?}"));
                }
            }
        }
    }
    let package = Choices { kind: Kind::Package, buying: true, ..Choices::default() };
    println!("package, asked: {:?}", found(&d, &package).unwrap().keys().collect::<Vec<_>>());
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The cells of a list, as a spreadsheet reads them.
fn cells(text: &str) -> Vec<String> {
    let (mut out, mut own, mut quoted) = (Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                own.push('"');
            }
            '"' => quoted = !quoted,
            ',' | '\n' | '\r' if !quoted => out.push(std::mem::take(&mut own)),
            c => own.push(c),
        }
    }
    out.push(own);
    out
}

/// Every new field with a formula in it, and with numbers that nobody has.
fn made_up(turn: usize) -> Document {
    let words =
        ["=HYPERLINK(\"http://a.example\")", "+1+cmd|' /C calc'!A0", "-2+3", "@SUM(A1)", "\t=1+1", "\r=1+1"]
            [turn % 6];
    let huge = [f64::MAX, 1e300, 0.1, 1e-300, 5e15, 0.][turn % 6];
    let mut value: serde_json::Value = serde_json::from_str(&to_json(&design()).unwrap()).unwrap();
    let all = value.as_object_mut().unwrap();
    for own in all["purchases"].as_array_mut().unwrap() {
        for field in ["name", "note", "model", "vendor", "color"] {
            own[field] = words.into();
        }
        for field in ["have", "spare", "quantity", "lengthFt"] {
            own[field] = huge.into();
        }
    }
    let mut more = all["purchases"][0].clone();
    more["id"] = "again".into();
    more["lengthFt"] = (-3).into();
    more["kind"] = "Cable in the wall".into();
    more["own"] = false.into();
    all["purchases"].as_array_mut().unwrap().extend([more.clone(), more]);
    for own in all["services"].as_array_mut().unwrap() {
        for field in ["startOrder", "priority", "runsOnNamed", "notes", "name"] {
            own[field] = words.into();
        }
        own["needs"] =
            serde_json::json!([{ "anyOf": [], "named": words }, { "anyOf": 7, "named": 5 }, { "named": "" }]);
    }
    for own in all["rackCables"].as_array_mut().unwrap() {
        for field in ["notes", "status", "label"] {
            own[field] = words.into();
        }
    }
    for own in all["people"].as_array_mut().unwrap() {
        own["name"] = words.into();
    }
    all["project"]["labelScheme"] =
        ["{", "{number:999999999}", "{panel", &"x".repeat(100_000), "", "{port}{port}"][turn % 6].into();
    load(value.to_string().as_bytes()).unwrap().document
}

#[test]
fn a_made_up_file_gives_no_formula_and_no_fall() {
    let mut wrong = HashSet::new();
    for turn in 0..6 {
        let d = made_up(turn);
        let again = load(to_json(&d).unwrap().as_bytes()).unwrap().document;
        assert_eq!(again, d, "{turn}: saved and opened");
        for kind in Kind::all() {
            let choices = Choices { kind, buying: true, ..Choices::default() };
            let Ok(made) = transfer::make_as(&d, &choices) else { continue };
            let mut lists = Vec::new();
            if made.bytes.starts_with(b"PK") {
                let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&made.bytes)).unwrap();
                for i in 0..zip.len() {
                    let mut file = zip.by_index(i).unwrap();
                    let name = file.name().unwrap().into_owned();
                    if name.ends_with(".csv") {
                        let mut text = String::new();
                        std::io::Read::read_to_string(&mut file, &mut text).unwrap();
                        lists.push((name, text));
                    }
                }
            } else if made.file_name.ends_with(".csv") {
                lists.push((made.file_name.clone(), String::from_utf8(made.bytes.clone()).unwrap()));
            }
            for (name, text) in lists {
                for cell in cells(text.trim_start_matches('\u{feff}')) {
                    let is_formula =
                        cell.starts_with(['=', '+', '-', '@', '\t', '\r']) && cell.parse::<f64>().is_err();
                    if is_formula {
                        wrong.insert(format!("{kind:?} {turn} {name}: {cell:?}"));
                    }
                }
            }
        }
    }
    let mut wrong: Vec<_> = wrong.into_iter().collect();
    wrong.sort();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
