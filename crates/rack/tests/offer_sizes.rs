//! Numbers in a quote can name the size of a single unit.
#![allow(clippy::unwrap_used)]
use nexmap_model::{Document, Rack};
use nexmap_rack::{
    parts_list::{mount, parse, plan},
    placement::Space,
};

fn mounted(text: &str) -> Document {
    let lines = parse(text).unwrap();
    let mut doc = Document::new("Site");
    doc.racks.insert(Rack { id: "r".into(), ..Rack::new("Rack", 42) });
    let places = plan(&Space::in_document(&doc, "r").unwrap(), &lines);
    mount(&mut doc, "r", &lines, &places);
    doc
}

#[test]
#[ignore = "A 2,700 W UPS is mounted with 700 W"]
fn a_separator_in_a_watt_rating_does_not_change_the_power() {
    let plain = mounted("UPS 3000VA / 2700W 2U");
    assert_eq!(plain.devices.at(0).unwrap().rated_watts, Some(2700.));
    let doc = mounted("UPS 3,000 VA / 2,700 W");
    assert_eq!(doc.devices.at(0).unwrap().rated_watts, Some(2700.));
}

#[test]
#[ignore = "A 2.7 kW UPS is mounted with 3000 W"]
fn a_kilowatt_rating_does_not_become_a_higher_output() {
    let doc = mounted("UPS 3 kVA / 2.7 kW");
    let watts = doc.devices.at(0).unwrap().rated_watts;
    assert!(watts.is_none() || watts == Some(2700.), "{watts:?}");
}

#[test]
#[ignore = "Amps and phases are taken for quantities of power strips"]
fn a_rating_is_not_the_number_of_strips_to_mount() {
    let mut wrong = Vec::new();
    for text in ["16 A PDU 230 V", "32 A 400 V 3-phase PDU", "3 phase PDU 30A 208V"] {
        let doc = mounted(text);
        if doc.devices.len() != 1 {
            wrong.push((text, doc.devices.len()));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
#[ignore = "Outlets, disks and channels are taken for quantities of devices"]
fn a_part_count_does_not_multiply_the_whole_item() {
    let mut wrong = Vec::new();
    for text in [
        "24 outlet metered PDU",
        "8 socket PDU 1U",
        "24 way switched PDU",
        "12 disk rackmount NAS 2U",
        "8 drive storage array 2U",
        "16 channel NVR 2U",
    ] {
        let doc = mounted(text);
        if doc.devices.len() != 1 {
            wrong.push((text, doc.devices.len()));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
#[ignore = "A 12-bay NAS is called a 4-bay unit without marking it as a guess"]
fn a_four_bay_unit_is_a_guess_for_a_twelve_bay_nas() {
    let lines = parse("12 bay NAS 2U").unwrap();
    let line = &lines[0];
    assert!(line.is_guess || !line.label.contains("4-bay"), "{} {:?}", line.label, line.remark());
}

#[test]
#[ignore = "The plural in 48 ports is reported as an unused letter"]
fn a_plural_port_count_does_not_leave_a_stray_letter() {
    let lines = parse("48 ports switch 1U").unwrap();
    let line = &lines[0];
    assert_eq!(line.gear.unwrap().ports, 48);
    assert_eq!(line.remark(), None);
}

#[test]
#[ignore = "The outlet unit is reported as unused on an eight-outlet strip"]
fn an_outlet_count_used_to_pick_a_strip_is_not_unused() {
    let lines = parse("8 outlet PDU").unwrap();
    let line = &lines[0];
    assert_eq!(line.gear.unwrap().ports, 8);
    assert_eq!(line.remark(), None);
}

#[test]
#[ignore = "A 9,000 W UPS is mounted with 10000 W"]
fn a_watt_rating_ending_in_three_zeroes_does_not_default_to_a_larger_unit() {
    let doc = mounted("UPS 10 kVA 9,000 W");
    let watts = doc.devices.at(0).unwrap().rated_watts;
    assert!(watts.is_none() || watts == Some(9000.), "{watts:?}");
}
