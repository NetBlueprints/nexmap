//! A link on paper whose cable is in another port has nobody beside it who says so, so the paper does.

#![allow(clippy::unwrap_used)]

use nexmap_export::{
    csv,
    diagram::Scope,
    document::{Section, outline},
};
use nexmap_model::*;

/// Two phones on a switch in a rack, each with its link and its cable.
fn office() -> Document {
    let mut doc = Document::new("Office");
    let layer = doc.layers.at(0).unwrap().id.clone();
    doc.racks.insert(Rack { id: "rack".into(), ..Rack::new("Rack", 42) });
    for (name, kind, count) in
        [("sw", DeviceType::Switch, 8), ("ph1", DeviceType::IpPhone, 1), ("ph2", DeviceType::IpPhone, 1)]
    {
        let port = |i| Interface { id: format!("{name}-{i}").into(), ..Interface::new(format!("Gi{i}")) };
        let is_switch = name == "sw";
        doc.devices.insert(Device {
            id: name.into(),
            name: name.into(),
            interfaces: (0..count).map(port).collect(),
            rack_id: is_switch.then(|| "rack".into()),
            ru: is_switch.then_some(1),
            ..Device::new(kind, 0., 0., layer.clone())
        });
    }
    for (i, phone) in ["ph1", "ph2"].into_iter().enumerate() {
        doc.links.insert(Link {
            id: format!("l{i}").into(),
            source_iface_id: Some(format!("sw-{i}").into()),
            target_iface_id: Some(format!("{phone}-0").into()),
            ..Link::new("sw".into(), phone.into(), layer.clone())
        });
        let end = |device: &str, port: usize| PortRef {
            device_id: device.into(),
            iface_id: format!("{device}-{port}").into(),
        };
        doc.rack_cables.insert(RackCable {
            id: format!("c{i}").into(),
            ..RackCable::new(end("sw", i), end(phone, 0), "#000")
        });
    }
    doc
}

fn section<'a>(all: &'a [Section], title: &str) -> Option<&'a Section> {
    all.iter().find_map(|s| if s.title == title { Some(s) } else { section(&s.sections, title) })
}

#[test]
fn a_link_on_another_port_than_its_cable_is_named_on_paper() {
    let mut doc = office();
    let intros = |doc: &Document| {
        let made = outline(doc, "2027-01-01");
        ["Connections", "Port map"].map(|title| section(&made.sections, title).unwrap().intro.clone())
    };
    let sheet = |doc: &Document| String::from_utf8(csv::links(doc, &Scope::Whole).bytes).unwrap();
    for intro in intros(&doc) {
        assert!(!intro.contains("cable in the racks"), "{intro}");
    }
    assert!(!sheet(&doc).contains("cable_in_the_racks"));

    // As an older version left it: the cable is in another port, and the link stayed.
    doc.rack_cables.update("c0", |c| c.a_end.iface_id = "sw-5".into());
    for intro in intros(&doc) {
        assert!(
            intro.ends_with("One link names another port or device than the cable in the racks."),
            "{intro}"
        );
    }
    let text = sheet(&doc);
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[0].trim_start_matches('\u{feff}').ends_with(",cable_in_the_racks"), "{text}");
    assert!(
        lines[1].contains("Gi0") && lines[1].contains("sw Gi5") && lines[1].contains("ph1 Gi0"),
        "{text}"
    );
    assert!(lines[2].ends_with(','), "{text}");
}

#[test]
fn one_named_port_still_has_to_match_the_cable() {
    let mut doc = office();
    doc.links.update("l0", |l| l.target_iface_id = None);
    doc.rack_cables.update("c0", |c| c.a_end.iface_id = "sw-5".into());
    let text = String::from_utf8(csv::links(&doc, &Scope::Whole).bytes).unwrap();
    assert!(text.contains("cable_in_the_racks") && text.contains("sw Gi5"), "{text}");
    let warning = nexmap_export::onesheet::Facts::read(&doc).unsettled.unwrap();
    let made = outline(&doc, "2027-01-01");
    for title in ["Connections", "Port map"] {
        assert!(section(&made.sections, title).unwrap().intro.ends_with(&warning));
    }
    let report = nexmap_rack::analyse(&doc, nexmap_rack::Focus::default());
    assert!(report.suggestions.iter().any(|s| s.id == nexmap_rack::suggestions::OTHER_PORTS));
}
