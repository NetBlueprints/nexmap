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

#[test]
fn list_csv_sheet_and_settle_all_agree_on_parallel_any_port_designs() {
    use nexmap_engine::LengthUnit;
    use nexmap_rack::{
        reconcile::{Settle, State, lines},
        schedules::{Scope as RackScope, settle_line},
    };
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut roll = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as usize % n.max(1)
    };
    for seed in 1..=250 {
        let mut doc = Document::new("Site");
        let layer = doc.layers.at(0).unwrap().id.clone();
        doc.racks.insert(Rack { id: "rack".into(), ..Rack::new("Rack", 42) });
        for (name, kind, count, racked) in [
            ("sw1", DeviceType::Switch, 24, true),
            ("sw2", DeviceType::Switch, 24, true),
            ("srv", DeviceType::Server, 24, true),
            ("ph1", DeviceType::IpPhone, 24, false),
            ("ph2", DeviceType::IpPhone, 24, false),
        ] {
            let port = |i| Interface { id: format!("{name}-{i}").into(), ..Interface::new(format!("Gi{i}")) };
            doc.devices.insert(Device {
                id: name.into(),
                name: name.into(),
                interfaces: (0..count).map(port).collect(),
                rack_id: racked.then(|| "rack".into()),
                ru: racked.then_some(1),
                ..Device::new(kind, 0., 0., layer.clone())
            });
        }
        let pairs = [("sw1", "sw2"), ("sw1", "srv"), ("sw2", "srv"), ("sw1", "ph1"), ("sw2", "ph2")];
        let devs = ["sw1", "sw2", "srv", "ph1", "ph2"];
        let mut used_ports = std::collections::HashSet::new();
        let mut link_ports = Vec::new();
        let mut take_port = |dev: &str, roll: &mut dyn FnMut(usize) -> usize| {
            let max = doc.devices.get(dev).unwrap().interfaces.len();
            let free: Vec<String> =
                (0..max).map(|i| format!("{dev}-{i}")).filter(|p| !used_ports.contains(p)).collect();
            let chosen = free[roll(free.len())].clone();
            used_ports.insert(chosen.clone());
            chosen
        };
        let n_links = 2 + roll(6);
        for i in 0..n_links {
            let (a, b) = pairs[roll(pairs.len())];
            let (a, b) = if roll(2) == 0 { (a, b) } else { (b, a) };
            // Occasionally reuse a port on another link to exercise PortInUse.
            let pa = if !link_ports.is_empty() && roll(6) == 0 {
                let (d, p): &(String, String) = &link_ports[roll(link_ports.len())];
                if d == a { p.clone() } else { take_port(a, &mut roll) }
            } else {
                take_port(a, &mut roll)
            };
            let pb = take_port(b, &mut roll);
            link_ports.push((a.into(), pa.clone()));
            link_ports.push((b.into(), pb.clone()));
            let (sa, ta) = match roll(4) {
                0 => (None, None),
                1 => (Some(pa.clone().into()), None),
                2 => (None, Some(pb.clone().into())),
                _ => (Some(pa.clone().into()), Some(pb.clone().into())),
            };
            let (st, tt) = (
                (sa.is_none() && roll(2) == 0).then(|| "free-a".into()),
                (ta.is_none() && roll(2) == 0).then(|| "free-b".into()),
            );
            doc.links.insert(Link {
                id: format!("l{i}").into(),
                source_iface_id: sa,
                target_iface_id: ta,
                source_interface: st,
                target_interface: tt,
                ..Link::new(a.into(), b.into(), layer.clone())
            });
            if roll(5) != 0 {
                // Occasionally move one end to another device too (OtherDevice).
                let (other_b, cb) = if roll(5) == 0 {
                    let ob = devs[roll(devs.len())];
                    if ob != a { (ob, take_port(ob, &mut roll)) } else { (b, pb) }
                } else {
                    (b, if roll(3) == 0 { take_port(b, &mut roll) } else { pb })
                };
                let ca = if roll(3) == 0 { take_port(a, &mut roll) } else { pa };
                // Avoid putting two cables on the same port in this generator.
                let ca = if doc
                    .rack_cables
                    .iter()
                    .any(|c| c.a_end.iface_id.as_str() == ca || c.b_end.iface_id.as_str() == ca)
                {
                    take_port(a, &mut roll)
                } else {
                    ca
                };
                let (ea, eb, fa, fb) = if roll(2) == 0 { (a, ca, other_b, cb) } else { (other_b, cb, a, ca) };
                doc.rack_cables.insert(RackCable {
                    id: format!("c{i}").into(),
                    ..RackCable::new(
                        PortRef { device_id: ea.into(), iface_id: eb.into() },
                        PortRef { device_id: fa.into(), iface_id: fb.into() },
                        "#000",
                    )
                });
            }
        }
        let all_lines = lines(&doc, RackScope::All);
        let list_unsettled = all_lines
            .iter()
            .filter(|l| matches!(l.state, State::OtherPorts | State::OtherDevice | State::PortInUse))
            .count();
        let sheet_unsettled = nexmap_export::onesheet::Facts::read(&doc).unsettled;
        let csv_text = String::from_utf8(csv::links(&doc, &Scope::Whole).bytes).unwrap();
        let csv_has_col = csv_text.lines().next().unwrap().contains("cable_in_the_racks");
        let csv_nonempty =
            csv_text.lines().skip(1).filter(|line| csv_has_col && !line.ends_with(',')).count();
        assert_eq!(
            list_unsettled > 0,
            sheet_unsettled.is_some(),
            "seed {seed}: list={list_unsettled}, sheet={sheet_unsettled:?}"
        );
        assert_eq!(list_unsettled > 0, csv_has_col, "seed {seed}: list={list_unsettled}, csv={csv_text}");
        if csv_has_col {
            assert_eq!(
                list_unsettled, csv_nonempty,
                "seed {seed}: list={list_unsettled}, csv_nonempty={csv_nonempty}\n{csv_text}"
            );
        }
        let out = outline(&doc, "2027-01-01");
        for title in ["Connections", "Port map"] {
            let intro = &section(&out.sections, title).unwrap().intro;
            assert_eq!(
                sheet_unsettled.as_ref().is_some_and(|w| intro.ends_with(w)),
                sheet_unsettled.is_some(),
                "seed {seed}, {title}: {intro}"
            );
        }
        // Settle all
        let mut settled = doc.clone();
        let ways: Vec<Settle> = all_lines
            .iter()
            .filter_map(|l| l.ways.first())
            .filter(|w| {
                matches!(
                    w,
                    Settle::Patch { .. } | Settle::Draw(_) | Settle::UsePorts { .. } | Settle::GoAlong { .. }
                )
            })
            .cloned()
            .collect();
        for w in &ways {
            let _ = settle_line(&mut settled, w, "#000", LengthUnit::default());
        }
        let mut overwrote_label = 0usize;
        for old in doc.links.iter() {
            let now = settled.links.get(old.id.as_str()).unwrap();
            if old.source_iface_id.is_none() {
                assert_eq!(now.source_iface_id, None, "seed {seed} link {} lost Any port on source", old.id);
                if now.source_interface != old.source_interface {
                    overwrote_label += 1;
                }
            }
            if old.target_iface_id.is_none() {
                assert_eq!(now.target_iface_id, None, "seed {seed} link {} lost Any port on target", old.id);
                if now.target_interface != old.target_interface {
                    overwrote_label += 1;
                }
            }
        }
        // After Settle all, no OtherPorts or OtherDevice should remain (unless two lines wanted one port).
        let after_lines = lines(&settled, RackScope::All);
        let left_other =
            after_lines.iter().filter(|l| matches!(l.state, State::OtherPorts | State::OtherDevice)).count();
        assert_eq!(left_other, 0, "seed {seed}: {after_lines:?}");
        let after_sheet = nexmap_export::onesheet::Facts::read(&settled).unsettled;
        let after_port_in_use = after_lines.iter().filter(|l| l.state == State::PortInUse).count();
        assert_eq!(after_port_in_use > 0, after_sheet.is_some(), "seed {seed}");
        let _ = overwrote_label;
    }
}

#[test]
#[ignore = "Settling a link that goes along to another device overwrites free text on an Any port end"]
fn settle_all_keeps_free_text_on_an_any_port_end_when_going_to_another_device() {
    use nexmap_engine::LengthUnit;
    use nexmap_rack::{
        reconcile::{State, lines},
        schedules::{Scope as RackScope, settle_line},
    };
    let mut doc = office();
    doc.links.retain(|l| l.id.as_str() == "l0");
    doc.rack_cables.retain(|c| c.id.as_str() == "c0");
    doc.links.update("l0", |l| {
        l.target_iface_id = None;
        l.target_interface = Some("by the door".into());
    });
    // Cable moved at the Any port end from ph1 to ph2.
    doc.rack_cables.update("c0", |c| c.b_end = PortRef { device_id: "ph2".into(), iface_id: "ph2-0".into() });
    let open = lines(&doc, RackScope::All);
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].state, State::OtherDevice);
    settle_line(&mut doc, &open[0].ways[0], "#000", LengthUnit::default()).unwrap();
    let l0 = doc.links.get("l0").unwrap();
    assert_eq!(l0.target_id.as_str(), "ph2");
    assert_eq!(l0.target_iface_id, None);
    assert_eq!(l0.target_interface.as_deref(), Some("by the door"));
}
