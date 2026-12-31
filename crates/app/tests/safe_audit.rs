//! The safe copy, tried from outside: whatever is written anywhere in a file must not be in it. The
//! file `safe/full.nexmap` has something in every field, each with a word of its own that starts with
//! "Quokka", also in fields that a newer version wrote.

#![allow(clippy::unwrap_used)]

use std::collections::HashSet;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use nexmap_app::transfer::{Choices, Kind, make_as};
use nexmap_model::{Document, load};
use serde_json::Value;

const FULL: &str = include_str!("safe/full.nexmap");

/// Every combination of the choices of a safe copy.
fn choices() -> impl Iterator<Item = Choices> {
    (0..16).map(|n| {
        let on = |bit: u32| n >> bit & 1 == 1;
        Choices {
            kind: Kind::SafeCopy,
            keep_hardware: on(0),
            keep_floors: on(1),
            keep_floor_pictures: on(2),
            keep_secrets: on(3),
            ..Default::default()
        }
    })
}

fn copy(design: &Document, choices: &Choices) -> String {
    let made = make_as(design, choices).unwrap();
    format!("{}\n{}", made.file_name, String::from_utf8(made.bytes).unwrap())
}

fn ids(value: &Value, out: &mut HashSet<String>) {
    match value {
        Value::Object(fields) => {
            out.extend(fields.get("id").and_then(Value::as_str).map(str::to_owned));
            fields.values().for_each(|own| ids(own, out));
        }
        Value::Array(all) => all.iter().for_each(|own| ids(own, out)),
        _ => {}
    }
}

/// A copy without what is new in each and can spell any few letters by chance: its ids, and the time
/// at which it was made. That it is that time is looked at here.
fn lasting(design: &Document, choices: &Choices) -> String {
    let now = || jiff::Timestamp::now().to_string();
    let from = now();
    let made = copy(design, choices);
    let to = now();
    let file: Value = serde_json::from_str(made.split_once('\n').unwrap().1).unwrap();
    let mut new = HashSet::new();
    ids(&file, &mut new);
    for field in ["createdAt", "updatedAt"] {
        let time = file["project"][field].as_str().unwrap();
        let (second, rest) = time.split_at(19);
        assert!((&from[..19]..=&to[..19]).contains(&second), "{field}: {time}");
        assert!(rest.chars().all(|c| c.is_ascii_digit() || ".Z".contains(c)), "{field}: {time}");
        new.insert(time.to_owned());
    }
    // What points to nothing that is in the copy is new too.
    let is_new = |line: &str| {
        if line.contains("Id\":") {
            return true;
        }
        let value = line.trim().trim_end_matches(',');
        let value = value.split_once("\": ").map_or(value, |(_, value)| value);
        new.contains(value.trim_matches('"'))
    };
    made.lines().filter(|line| !is_new(line)).collect::<Vec<_>>().join("\n").to_lowercase()
}

/// Where a part of something hidden is in a copy. New addresses are random too, so one that has a few
/// numbers in a row by chance is told from one that was kept: what was kept is in other copies as well.
fn told(design: &Document, choices: &Choices, made: &str, part: &str) -> Option<String> {
    let at = made.find(part)?;
    let can_be_drawn = part.chars().all(|c| c.is_ascii_hexdigit() || ".:".contains(c));
    if can_be_drawn && !(0..3).any(|_| lasting(design, choices).contains(part)) {
        return None;
    }
    let near = made[..at].chars().rev().take(60).collect::<Vec<_>>().into_iter().rev();
    Some(near.chain(made[at..].chars().take(40)).collect())
}

fn read(file: &Value) -> Document {
    load(file.to_string().as_bytes()).unwrap().document
}

/// Without what says who made the gear: that is asked for, and has a test of its own.
fn without_makers(file: &mut Value) {
    for device in file["devices"].as_array_mut().unwrap() {
        for field in ["vendor", "model", "hardware"] {
            device.as_object_mut().unwrap().remove(field);
        }
    }
}

/// Every text but ids, what points to them, and pictures.
fn texts<'a>(value: &'a mut Value, name: &str, out: &mut Vec<&'a mut Value>) {
    match value {
        Value::Object(fields) => fields.iter_mut().for_each(|(name, own)| texts(own, name, out)),
        Value::Array(all) => all.iter_mut().for_each(|own| texts(own, name, out)),
        Value::String(text) => {
            let points = name == "id"
                || name.ends_with("Id")
                || ["hiddenLayers", "throughTo", "href", "light", "dark", "madeWith"].contains(&name);
            if !points && !text.ends_with("-quokka") && !text.starts_with("dev-") {
                out.push(value);
            }
        }
        _ => {}
    }
}

#[test]
fn nothing_that_somebody_wrote_is_in_a_copy() {
    let mut file: Value = serde_json::from_str(FULL).unwrap();
    without_makers(&mut file);
    let design = read(&file);
    for choices in choices() {
        let made = copy(&design, &choices);
        assert!(!made.to_lowercase().contains("quokka"), "{made}");
    }
}

#[test]
fn a_value_hidden_in_any_field_is_not_in_a_copy() {
    // Each with the parts of it that would tell.
    let hidden: [(&str, &[&str]); 25] = [
        ("10.88.41.7", &["88.41"]),
        ("10.88.41.7/24", &["88.41"]),
        ("10.88.41.7:8443", &["88.41"]),
        ("10.88.41.7-19", &["88.41"]),
        ("Gi1/0/24 10.88.41.7", &["88.41"]),
        ("eth0-10.88.41.7", &["88.41"]),
        ("7.41.88.10.in-addr.arpa", &["41.88"]),
        ("0x0a582907", &["0a582907"]),
        ("2a02:4b1d:77:19::53/64", &["2a02:4b1d", "2a02"]),
        ("02:4b:1d:77:19:2a", &["4b:1d"]),
        ("Gi1/0/1 024b.1d77.192a", &["1d77"]),
        ("enx024b1d77192a", &["4b1d"]),
        ("srv-quokka-01", &["quokka"]),
        ("Gi1/0/24-quokkabank", &["quokka"]),
        ("Gi1/0/24\nquokkabank", &["quokka"]),
        ("vlan3107-quokka", &["quokka"]),
        ("anna.quokka@bank.example", &["quokka", "bank"]),
        ("+49 30 5550123", &["5550123"]),
        ("030/5550123", &["5550123"]),
        ("SN1234567890", &["1234567890"]),
        ("52.5200,13.4050", &["52.52"]),
        ("https://nas.bank.example/x?key=Zq7Kp2Vn9", &["bank", "zq7"]),
        ("cXVva2thYmFuaw==", &["cxvva2t"]),
        ("%71uokkabank", &["uokka"]),
        ("&#113;uokkabank", &["uokka"]),
    ];
    let mut file: Value = serde_json::from_str(FULL).unwrap();
    without_makers(&mut file);
    for (value, parts) in hidden {
        let mut file = file.clone();
        let mut own = Vec::new();
        texts(&mut file, "", &mut own);
        assert!(own.len() > 200);
        own.into_iter().for_each(|text| *text = value.into());
        let design = read(&file);
        for choices in choices() {
            let made = lasting(&design, &choices);
            for part in parts {
                assert_eq!(told(&design, &choices, &made, part), None, "{value}");
            }
        }
    }
}

#[test]
fn a_copy_opens_and_can_be_copied_again() {
    let design = read(&serde_json::from_str(FULL).unwrap());
    for choices in choices() {
        let made = make_as(&design, &choices).unwrap();
        let read = load(&made.bytes).unwrap();
        assert!(read.repairs.is_empty(), "{:?}", read.repairs);
        assert_eq!(read.document.devices.len(), design.devices.len());
        copy(&read.document, &choices);
    }
}

#[test]
fn makers_and_models_carry_no_names() {
    let mut file: Value = serde_json::from_str(FULL).unwrap();
    for device in file["devices"].as_array_mut().unwrap() {
        device["vendor"] = "Quokka GmbH".into();
        device["model"] = "DS920+ (Anna Quokka)".into();
        device["hardware"][0]["name"] = "WD Red S/N WX11D77QUOKKA".into();
        device["hardware"][0]["size"] = "12 TB, 10.88.41.7".into();
    }
    let (design, choices) = (read(&file), Choices { kind: Kind::SafeCopy, ..Default::default() });
    let made = lasting(&design, &choices);
    for part in ["quokka", "88.41"] {
        assert_eq!(told(&design, &choices, &made, part), None);
    }
}

/// What is in the pictures of a copy, unpacked.
fn pictures(design: &Document) -> String {
    let choices =
        Choices { kind: Kind::SafeCopy, keep_floors: true, keep_floor_pictures: true, ..Default::default() };
    let made: Value = serde_json::from_slice(&make_as(design, &choices).unwrap().bytes).unwrap();
    let all = made["assets"].as_array().unwrap();
    assert_eq!(all.len(), 1);
    let own = all[0]["href"].as_str().unwrap().split_once("base64,").unwrap().1;
    String::from_utf8_lossy(&STANDARD.decode(own).unwrap()).to_lowercase()
}

#[test]
fn a_drawing_under_a_floor_has_nothing_that_cannot_be_seen() {
    let page = br##"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="300">
        <g id="Quokka-layer"><rect width="300" height="200" fill="none" stroke="#000"/></g>
        <path d="M20 20h90v9h-90z" fill="#4b1d77"/><rect x="10" y="10" width="190" height="30"/>
        <path d="M20 60h90v9h-90z" fill="#4b1d77" opacity="0"/>
        <path d="M20 90h90v9h-90z" fill="#4b1d77" visibility="hidden"/>
        <path d="M900 90h90v9h-90z" fill="#4b1d77"/></svg>"##;
    let read = nexmap_picture::read(page).unwrap();
    let picture = nexmap_ground::picture::keep(&read.href, read.width, read.height).unwrap();
    for part in [1., 0.6] {
        let mut design = Document::new("Plan");
        let plan = nexmap_ground::plans::begin_over(&mut design, &picture).unwrap();
        if part < 1. {
            let own = design.floor_plans.get(plan.as_str()).unwrap();
            let to = nexmap_model::Rect { x: 0., y: 0., width: own.width * part, height: own.height * part };
            nexmap_ground::plans::crop(&mut design, &plan, to).unwrap();
        }
        let left = pictures(&design);
        assert!(!left.contains("4b1d77") && !left.contains("quokka"), "{left}");
    }
}

#[test]
fn a_gateway_does_not_tell_the_last_numbers_of_ipv6() {
    let mut file: Value = serde_json::from_str(FULL).unwrap();
    let ends = [0x1_u128, 0x53, 0x77, 0x1234];
    for (device, end) in file["devices"].as_array_mut().unwrap().iter_mut().zip(ends) {
        device["managementIp"] = format!("2a02:8108:4b1d:7701::{end:x}").into();
    }
    let made = make_as(&read(&file), &Choices { kind: Kind::SafeCopy, ..Default::default() }).unwrap();
    let made: Value = serde_json::from_slice(&made.bytes).unwrap();
    let new: Vec<u128> = made["devices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["managementIp"].as_str().unwrap().parse::<std::net::Ipv6Addr>().unwrap().into())
        .collect();
    let guessed: Vec<u128> = new.iter().map(|n| (n ^ new[0] ^ 1) & 0xffff).collect();
    assert_ne!(guessed, ends);
}
