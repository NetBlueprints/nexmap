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
#[ignore = "Off after a standard, or no followed by the speed, is read as power on"]
fn a_disabled_port_does_not_feed_an_access_point() {
    assert_eq!(warning("RJ45 PoE off", 5.), Some(Why::None));
    for kind in ["RJ45 802.3at off", "RJ45 802.3af disabled", "RJ45 PoE: no, 1 Gbps"] {
        assert_eq!(warning(kind, 5.), Some(Why::None), "{kind}");
    }
}

#[test]
#[ignore = "Type-4 and Type4 get the lower limit of Type 3"]
fn type_four_has_the_same_power_with_or_without_a_space() {
    assert_eq!(warning("RJ45 802.3bt Type 4", 60.), None);
    for kind in ["RJ45 802.3bt Type-4", "RJ45 802.3bt Type4"] {
        assert_eq!(warning(kind, 60.), None, "{kind}");
    }
}

#[test]
#[ignore = "A capacity in kVA before UPS or the number of disks before NAS is read as a quantity"]
fn a_leading_rating_is_not_a_quantity() {
    for text in ["3 kVA UPS 2U", "12 disk NAS 2U", "12 drive NAS 2U"] {
        assert_eq!(parse(text).unwrap()[0].quantity, 1, "{text}");
    }
}

#[test]
#[ignore = "An exact UPS rating still says Not used with a space or a decimal"]
fn an_exact_rating_is_used_however_the_unit_is_separated() {
    for text in ["UPS 10000 VA", "UPS 10.0kVA", "UPS 3,000VA"] {
        let lines = parse(text).unwrap();
        let own = &lines[0];
        assert!(!own.is_guess && own.gear.is_some());
        assert_eq!(own.remark(), None, "{text}: {}", own.label);
    }
}

#[test]
#[ignore = "The preview says 1U for a NAS that occupies two units"]
fn the_height_on_the_line_agrees_with_the_space_taken() {
    let lines = parse("12 bay NAS 2U").unwrap();
    let line = &lines[0];
    assert_eq!((line.quantity, line.span), (1, 2));
    assert!(!line.label.contains("1U"), "{}", line.label);
}
