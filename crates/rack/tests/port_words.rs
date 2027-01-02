//! A port described by its standard, and units in a pasted equipment list.
#![allow(clippy::unwrap_used)]
use nexmap_model::*;
use nexmap_rack::{
    parts_list::parse,
    poe::{Why, unfed},
};

fn warning(medium: &str, watts: f64) -> Option<Why> {
    let mut doc = Document::new("Office");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let end = |id: &str| PortRef { device_id: id.into(), iface_id: format!("{id}-1").into() };
    for (id, kind, media) in [("Switch", DeviceType::Switch, medium), ("AP", DeviceType::AccessPoint, "RJ45")]
    {
        let port = Interface { id: end(id).iface_id, kind: Some(media.into()), ..Interface::new("1") };
        doc.devices.insert(Device {
            id: id.into(),
            name: id.into(),
            interfaces: vec![port],
            watts: (id == "AP").then_some(watts),
            ..Device::new(kind, 0., 0., layer.clone())
        });
    }
    doc.rack_cables.insert(RackCable::new(end("Switch"), end("AP"), "#000"));
    unfed(&doc).first().map(|u| u.why)
}

#[test]
fn a_disabled_port_does_not_feed_an_access_point() {
    assert_eq!(warning("RJ45 PoE off", 5.), Some(Why::None));
    for kind in ["RJ45 802.3at off", "RJ45 802.3af disabled", "RJ45 PoE: no, 1 Gbps"] {
        assert_eq!(warning(kind, 5.), Some(Why::None), "{kind}");
    }
    for kind in ["RJ45 802.3at, no LLDP", "RJ45 PoE+, no 802.1X", "RJ45 802.3af 1 Gbps"] {
        assert_eq!(warning(kind, 5.), None, "{kind}");
    }
}

#[test]
fn type_four_has_the_same_power_with_or_without_a_space() {
    assert_eq!(warning("RJ45 802.3bt Type 4", 60.), None);
    for kind in ["RJ45 802.3bt Type-4", "RJ45 802.3bt Type4"] {
        assert_eq!(warning(kind, 60.), None, "{kind}");
    }
}

#[test]
fn a_leading_rating_is_not_a_quantity() {
    for text in ["3 kVA UPS 2U", "12 disk NAS 2U", "12 drive NAS 2U", "8 outlet PDU"] {
        assert_eq!(parse(text).unwrap()[0].quantity, 1, "{text}");
    }
    for (text, count) in [("3 disk shelves", 3), ("2 UPS 3 kVA", 2), ("4 NAS 2U", 4)] {
        assert_eq!(parse(text).unwrap()[0].quantity, count, "{text}");
    }
}

#[test]
fn an_exact_rating_is_used_however_the_unit_is_separated() {
    for text in ["UPS 10000 VA", "UPS 10.0kVA", "UPS 3,000VA"] {
        let lines = parse(text).unwrap();
        let own = &lines[0];
        assert!(!own.is_guess && own.gear.is_some());
        assert_eq!(own.remark(), None, "{text}: {}", own.label);
    }
}

#[test]
fn the_height_on_the_line_agrees_with_the_space_taken() {
    let lines = parse("12 bay NAS 2U").unwrap();
    let line = &lines[0];
    assert_eq!((line.quantity, line.span), (1, 2));
    assert!(!line.label.contains("1U"), "{}", line.label);
}

#[test]
fn fifty_offer_port_power_lines_that_hold() {
    let cases: &[(&str, f64, Option<Why>)] = &[
        ("RJ45 PoE", 5., None),
        ("RJ45 PoE+", 20., None),
        ("RJ45 PoE+", 30., Some(Why::TooLittle)),
        ("RJ45 PoE++", 45., None),
        ("RJ45 PoE++", 60., Some(Why::TooLittle)),
        ("RJ45 802.3af", 10., None),
        ("RJ45 802.3af", 20., Some(Why::TooLittle)),
        ("RJ45 802.3at", 20., None),
        ("RJ45 802.3at", 30., Some(Why::TooLittle)),
        ("RJ45 802.3bt", 45., None),
        ("RJ45 802.3bt Type 3", 45., None),
        ("RJ45 802.3bt Type 4", 60., None),
        ("RJ45 802.3bt Type-4", 60., None),
        ("RJ45 802.3bt Type4", 60., None),
        ("1G/2.5G/5G/10GBASE-T PoE++ (802.3bt Type 4)", 60., None),
        ("10/100/1000BASE-T IEEE 802.3af/at/bt", 45., None),
        ("RJ45 60W PoE", 5., None),
        ("RJ45 90W PoE", 5., None),
        ("RJ45 Power over Ethernet (802.3at)", 20., None),
        ("RJ45 PoE+ (30W)", 20., None),
        ("1000BASE-T PoE+ (up to 30W)", 20., None),
        ("RJ45 802.3at, no LLDP", 5., None),
        ("RJ45 PoE+, no 802.1X", 5., None),
        ("RJ45 passive PoE 24V", 5., None),
        ("2.5G mGig PoE+", 20., None),
        ("10GBASE-T PoE++", 45., None),
        ("RJ45, PoE: yes", 5., None),
        ("RJ45 PoE / 1 Gbps", 5., None),
        ("RJ45 (PoE+ enabled)", 20., None),
        ("RJ45 IEEE 802.3at Type 2", 20., None),
        ("RJ45 PoE off", 5., Some(Why::None)),
        ("RJ45 PoE: no", 5., Some(Why::None)),
        ("RJ45 PoE: no, 1 Gbps", 5., Some(Why::None)),
        ("RJ45, PoE disabled", 5., Some(Why::None)),
        ("RJ45, non-PoE", 5., Some(Why::None)),
        ("RJ45, without PoE", 5., Some(Why::None)),
        ("RJ45, 802.3at off", 5., Some(Why::None)),
        ("RJ45, Power over Ethernet: off", 5., Some(Why::None)),
    ];
    for &(kind, watts, want) in cases {
        assert_eq!(warning(kind, watts), want, "{kind} @ {watts}W");
    }
}

#[test]
fn disabled_or_non_poe_offer_lines_give_no_power() {
    let mut bad = Vec::new();
    for kind in [
        "RJ45, PoE: no, copper",
        "RJ45, PoE: no, Gigabit",
        "RJ45, PoE: no, uplink",
        "RJ45, PoE: false",
        "RJ45, PoE: N/A",
        "RJ45, PoE: 0W",
        "RJ45, PoE not supported",
        "RJ45, 802.3bt Type 4 off",
        "RJ45, PoE (30W) disabled",
    ] {
        let got = warning(kind, 5.);
        if got != Some(Why::None) {
            bad.push(format!("{kind:?}: got {got:?}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn upoe_spaced_standards_and_no_speed_give_power() {
    let mut bad = Vec::new();
    for (kind, watts) in [
        ("RJ45 UPOE", 45.),
        ("RJ45 UPOE+", 60.),
        ("RJ45 Cisco UPOE", 45.),
        ("RJ45 PoE+, no 10G", 5.),
        ("RJ45 802.3 at", 20.),
        ("RJ45 802.3 bt Type 4", 60.),
    ] {
        let got = warning(kind, watts);
        if got.is_some() {
            bad.push(format!("{kind:?} @ {watts}W: got {got:?}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn multi_standard_and_90w_offer_lines_give_full_watts() {
    let mut bad = Vec::new();
    for (kind, watts) in [
        ("RJ45 802.3af/at", 20.),
        ("2.5GbE RJ45 802.3bt 90W PoE++", 60.),
        ("RJ45 802.3bt Class 8 (90W)", 60.),
    ] {
        let got = warning(kind, watts);
        if got.is_some() {
            bad.push(format!("{kind:?} @ {watts}W: got {got:?}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn more_real_offer_power_lines() {
    for (kind, watts, want) in [
        ("2.5GBASE-T, PoE: off (802.3at)", 5., Some(Why::None)),
        ("RJ45, 802.3bt Type 4, PoE not available", 5., Some(Why::None)),
        ("RJ45, PoE+ (no PoE)", 5., Some(Why::None)),
        ("RJ45, PoE: 0.0W", 5., Some(Why::None)),
        ("RJ45, PoE: 0 watts", 5., Some(Why::None)),
        ("RJ45, PoE: no, 2.5G uplink", 5., Some(Why::None)),
        ("RJ45 PoE-less", 5., Some(Why::None)),
        ("RJ45, PoE+, no 2.5G", 5., None),
        ("RJ45, PoE (no LLDP)", 5., None),
        ("RJ45 802.3at/bt", 45., None),
        ("RJ45 802.3af/at/bt Type 4", 60., None),
        ("RJ45 802.3af, PoE at 1 Gbps", 20., Some(Why::TooLittle)),
        ("RJ45 PoE+ (15.4W)", 20., Some(Why::TooLittle)),
        ("RJ45 802.3bt Class 7", 60., None),
        ("RJ45 PoE (30 watts)", 28., None),
    ] {
        assert_eq!(warning(kind, watts), want, "{kind} @ {watts}W");
    }
}
