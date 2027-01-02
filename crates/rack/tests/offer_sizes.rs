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
fn a_separator_in_a_watt_rating_does_not_change_the_power() {
    let plain = mounted("UPS 3000VA / 2700W 2U");
    assert_eq!(plain.devices.at(0).unwrap().rated_watts, Some(2700.));
    let doc = mounted("UPS 3,000 VA / 2,700 W");
    assert_eq!(doc.devices.at(0).unwrap().rated_watts, Some(2700.));
}

#[test]
fn a_kilowatt_rating_does_not_become_a_higher_output() {
    let doc = mounted("UPS 3 kVA / 2.7 kW");
    let watts = doc.devices.at(0).unwrap().rated_watts;
    assert!(watts.is_none() || watts == Some(2700.), "{watts:?}");
}

#[test]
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
fn a_four_bay_unit_is_a_guess_for_a_twelve_bay_nas() {
    let lines = parse("12 bay NAS 2U").unwrap();
    let line = &lines[0];
    assert!(line.is_guess || !line.label.contains("4-bay"), "{} {:?}", line.label, line.remark());
}

#[test]
fn a_plural_port_count_does_not_leave_a_stray_letter() {
    let lines = parse("48 ports switch 1U").unwrap();
    let line = &lines[0];
    assert_eq!(line.gear.unwrap().ports, 48);
    assert_eq!(line.remark(), None);
}

#[test]
fn an_outlet_count_used_to_pick_a_strip_is_not_unused() {
    let lines = parse("8 outlet PDU").unwrap();
    let line = &lines[0];
    assert_eq!(line.gear.unwrap().ports, 8);
    assert_eq!(line.remark(), None);
}

#[test]
fn a_watt_rating_ending_in_three_zeroes_does_not_default_to_a_larger_unit() {
    let doc = mounted("UPS 10 kVA 9,000 W");
    let watts = doc.devices.at(0).unwrap().rated_watts;
    assert!(watts.is_none() || watts == Some(9000.), "{watts:?}");
}

#[test]
fn real_offer_lines_keep_their_counts_sizes_and_outputs() {
    type OfferCase = (&'static str, usize, Option<Option<f64>>, Option<bool>, Option<bool>);
    // (line, expected_quantity, expected_watts_when_ups, expected_is_guess, expected_unused_empty)
    let cases: &[OfferCase] = &[
        // 1. UPS outputs in various formats, taking precedence over library output
        ("UPS 2,700 W", 1, Some(Some(2700.)), Some(false), Some(true)),
        ("UPS 2.7 kW", 1, Some(Some(2700.)), Some(false), Some(true)),
        ("UPS 9 000 W", 1, Some(Some(9000.)), Some(false), Some(true)),
        ("UPS 2700W", 1, Some(Some(2700.)), Some(false), Some(true)),
        ("UPS 3 kVA / 2,700 W", 1, Some(Some(2700.)), Some(false), Some(true)),
        ("UPS 3,000 VA / 2.7 kW", 1, Some(Some(2700.)), Some(false), Some(true)),
        ("UPS 10 kVA / 9 000 W", 1, Some(Some(9000.)), Some(false), Some(true)),
        ("UPS 5 kVA / 4.5 kW 3U", 1, Some(Some(4500.)), Some(false), Some(true)),
        ("UPS 1 kVA / 900 W 1U", 1, Some(Some(900.)), Some(false), Some(true)),
        ("UPS 1,000 VA / 0.8 kW 1U", 1, Some(Some(800.)), Some(false), Some(true)),
        ("UPS 3 kVA / 2,7 kW", 1, Some(Some(2700.)), Some(false), Some(true)),
        ("2x UPS 3 kVA / 2,700 W", 2, Some(Some(2700.)), Some(false), Some(true)),
        ("3 UPS 5 kVA / 4.2 kW", 3, Some(Some(4200.)), Some(false), Some(true)),
        ("2,700 W UPS 2U", 1, Some(Some(2700.)), Some(false), Some(true)),
        ("9 000 W UPS 6U", 1, Some(Some(9000.)), Some(false), Some(true)),
        ("2.7 kW UPS 2U", 1, Some(Some(2700.)), Some(false), Some(true)),
        ("UPS 1.5 kVA / 1,350 W", 1, Some(Some(1350.)), Some(true), Some(false)),
        ("Smart-UPS SRT 2200VA 1,980 W", 1, Some(Some(1980.)), Some(false), None),
        // 2. Unreadable / ambiguous UPS outputs: named under "Not used", no larger figure stored unmarked
        ("UPS 3 kVA / 2400-2700 W", 1, Some(None), None, Some(false)),
        ("UPS 10 kVA / 8,500-9,000 W", 1, Some(None), None, Some(false)),
        ("UPS 3 kVA / 2.4-2.7 kW", 1, Some(None), None, Some(false)),
        ("UPS 3 kVA / 2.7.5 kW", 1, Some(None), None, Some(false)),
        ("UPS 3 kVA / ~2700 W", 1, Some(None), None, Some(false)),
        ("UPS 3 kVA / 2,400 W / 2,700 W", 1, Some(None), None, Some(false)),
        ("UPS 3 kVA / 2,700 kW", 1, Some(None), None, Some(false)),
        ("UPS 3 kVA / 2,400 - 2,700 W", 1, Some(None), None, Some(false)),
        ("UPS 3 kVA / approx 2,700 W", 1, Some(None), None, Some(false)),
        // 3. Single items with leading measures or parts (must stay 1)
        ("16 A PDU 230 V", 1, None, Some(false), Some(true)),
        ("32 A 400 V 3-phase PDU", 1, None, Some(false), Some(true)),
        ("3 phase PDU 30A 208V", 1, None, Some(false), Some(true)),
        ("30 amps 208V PDU", 1, None, Some(false), Some(true)),
        ("230 V 16 A PDU", 1, None, Some(false), Some(true)),
        ("24 outlet metered PDU", 1, None, Some(false), None),
        ("8 socket PDU 1U", 1, None, Some(false), Some(true)),
        ("24 way switched PDU", 1, None, Some(false), None),
        ("16 outlet vertical PDU", 1, None, Some(false), Some(true)),
        ("8 way power strip 1U", 1, None, Some(false), Some(true)),
        ("8 drive storage array 2U", 1, None, Some(false), None),
        ("16 channel NVR 2U", 1, None, Some(false), None),
        ("32 channel rackmount NVR 2U", 1, None, Some(false), None),
        ("12 disk rackmount NAS 2U", 1, None, Some(true), Some(false)),
        ("8 drive rackmount NAS 2U", 1, None, Some(false), Some(true)),
        ("16 drive storage server 2U", 1, None, Some(false), None),
        ("24 disk JBOD storage enclosure 4U", 1, None, Some(false), None),
        ("48 V rectifier shelf 2U", 1, None, Some(false), None),
        ("100 Gbps spine switch 1U", 1, None, Some(false), None),
        // 4. Multi-unit counts that must stay counts
        ("3 disk shelves", 3, None, Some(false), Some(true)),
        ("2 UPS 3 kVA", 2, Some(Some(3000.)), Some(false), Some(true)),
        ("4 NAS 2U", 4, None, Some(false), Some(true)),
        ("2x 16 A PDU", 2, None, Some(false), None),
        ("3 24-port switches", 3, None, Some(false), Some(true)),
        ("2 16 A 230 V PDUs", 2, None, Some(false), Some(true)),
        ("4 48-port PoE switches", 4, None, Some(false), Some(true)),
        ("2 1U servers", 2, None, Some(false), Some(true)),
        ("3 2U UPS 3 kVA", 3, Some(Some(3000.)), Some(false), Some(true)),
        ("2x 24 outlet metered PDU", 2, None, Some(false), None),
        ("qty 3 16 channel NVR 2U", 3, None, Some(false), None),
        ("(2) 8 drive storage array 2U", 2, None, Some(false), None),
        ("3 units 12 disk rackmount NAS 2U", 3, None, Some(true), Some(false)),
        ("2 8-bay NAS 2U", 2, None, Some(false), Some(true)),
        // 5. NAS bay counts and switch/PDU small unused words
        ("4 bay NAS 1U", 1, None, Some(false), Some(true)),
        ("8 bay NAS 2U", 1, None, Some(false), Some(true)),
        ("8-bay rackmount NAS 2U", 1, None, Some(false), Some(true)),
        ("12 bay NAS 2U", 1, None, Some(true), Some(false)),
        ("16 bay NAS 2U", 1, None, Some(true), Some(false)),
        ("6 bay NAS", 1, None, Some(true), Some(false)),
        ("24 ports switch 1U", 1, None, Some(false), Some(true)),
        ("48 ports PoE switch 1U", 1, None, Some(false), Some(true)),
        ("16 ports switch", 1, None, Some(false), Some(true)),
        ("8 outlet 1U PDU", 1, None, Some(false), Some(true)),
        ("24 outlet PDU", 1, None, Some(false), Some(true)),
        ("12 outlet PDU", 1, None, Some(true), Some(false)),
    ];
    assert!(cases.len() >= 60, "expected at least 60 offer lines, got {}", cases.len());
    for &(text, expected_qty, expected_watts, expected_guess, expected_clean) in cases {
        let lines = parse(text).unwrap();
        assert_eq!(lines.len(), 1, "{text}");
        let line = &lines[0];
        assert_eq!(line.quantity, expected_qty, "qty for {text:?}");
        if let Some(guess) = expected_guess {
            assert_eq!(line.is_guess, guess, "is_guess for {text:?} (label={})", line.label);
        }
        if let Some(clean) = expected_clean {
            assert_eq!(line.unused.is_empty(), clean, "unused for {text:?}: {:?}", line.unused);
        }
        if let Some(watts) = expected_watts {
            let doc = mounted(text);
            assert_eq!(doc.devices.len(), expected_qty, "mounted count for {text:?}");
            let actual = doc.devices.at(0).unwrap().rated_watts;
            assert_eq!(actual, watts, "rated_watts for {text:?}");
        }
    }
}
