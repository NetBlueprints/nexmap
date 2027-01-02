//! Links of the diagram go along with their cables, and where a file has them apart that is said once.

#![allow(clippy::unwrap_used)]

use nexmap_engine::LengthUnit;
use nexmap_model::{Device, DeviceType, Document, Id, Interface, Link, PortRef, Rack, RackCable};
use nexmap_rack::{
    cabling::{Plug, connect},
    moves::{move_all, places, swap},
    onto_diagram,
    patching::plan_patches,
    reconcile::{Settle, State, keep_links, lines},
    schedules::{Scope, bill_of_materials},
    trace::{Wiring, compare_with_diagram},
};

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % sides.max(1)
    }
}

fn at(device: &str, port: usize) -> PortRef {
    PortRef { device_id: device.into(), iface_id: format!("{device}-{port}").into() }
}

/// Two switches with a few lines between them, a server with two, and phones, one of them in no rack.
fn office() -> Document {
    let mut doc = Document::new("Office");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let rack = Rack::new("R1", 42);
    let rack_id = rack.id.clone();
    doc.racks.insert(rack);
    let gear = [
        ("sw1", DeviceType::Switch, 12, 1),
        ("sw2", DeviceType::Switch, 12, 2),
        ("srv", DeviceType::Server, 4, 4),
        ("ph1", DeviceType::IpPhone, 2, 0),
        ("ph2", DeviceType::IpPhone, 2, 0),
    ];
    for (id, kind, count, ru) in gear {
        let own = Device::new(kind, 0., 0., layer.clone());
        let port = |i| Interface { id: format!("{id}-{i}").into(), ..Interface::new(format!("Gi{i}")) };
        doc.devices.insert(Device {
            id: id.into(),
            name: id.into(),
            interfaces: (0..count).map(port).collect(),
            rack_id: (ru > 0).then(|| rack_id.clone()),
            ru: (ru > 0).then_some(ru),
            ru_span: Some(1),
            ..own
        });
    }
    let all = [
        (at("sw1", 0), at("sw2", 0)),
        (at("sw1", 1), at("sw2", 1)),
        (at("sw1", 2), at("srv", 0)),
        (at("sw1", 3), at("srv", 1)),
        (at("sw1", 4), at("ph1", 0)),
        (at("sw1", 5), at("ph2", 0)),
    ];
    for (i, (a, b)) in all.into_iter().enumerate() {
        doc.links.insert(link(&doc, &format!("l{i}"), &a, &b));
        doc.rack_cables.insert(RackCable { id: format!("c{i}").into(), ..RackCable::new(a, b, "#000") });
    }
    doc
}

fn link(doc: &Document, id: &str, a: &PortRef, b: &PortRef) -> Link {
    let name = |at: &PortRef| {
        let device = doc.devices.get(at.device_id.as_str()).unwrap();
        device.interface(at.iface_id.as_str()).map(|p| p.name.clone())
    };
    Link {
        id: id.into(),
        source_iface_id: Some(a.iface_id.clone()),
        target_iface_id: Some(b.iface_id.clone()),
        source_interface: name(a),
        target_interface: name(b),
        ..Link::new(a.device_id.clone(), b.device_id.clone(), doc.layers.at(0).unwrap().id.clone())
    }
}

/// Which devices are joined, in no order.
fn joined(doc: &Document) -> Vec<(Id, Id)> {
    let runs = Wiring::new(doc).circuits();
    let mut all: Vec<(Id, Id)> = runs
        .into_iter()
        .map(|r| {
            let (a, b) = (r.a.device_id, r.b.device_id);
            if a < b { (a, b) } else { (b, a) }
        })
        .collect();
    all.sort();
    all
}

/// One of the ways in which a cable comes to another port.
fn change(doc: &mut Document, dice: &mut Dice) {
    let ids: Vec<Id> = doc.rack_cables.ids().cloned().collect();
    let plug = |dice: &mut Dice| if dice.roll(2) == 0 { Plug::A } else { Plug::B };
    let (id, own) = (ids[dice.roll(ids.len())].clone(), plug(dice));
    let unit = LengthUnit::default();
    let to = {
        let all = places(doc, id.as_str(), own);
        if all.is_empty() {
            return;
        }
        all[dice.roll(all.len())].port.clone()
    };
    match dice.roll(4) {
        // In a free port.
        0 => drop(move_all(doc, &[(id, own, to)], unit)),
        // Two change places, at whichever end.
        1 | 2 => {
            let (other, end) = (ids[dice.roll(ids.len())].clone(), plug(dice));
            let goal = end.of(doc.rack_cables.get(other.as_str()).unwrap()).0.clone();
            if let Ok(moves) = swap(doc, id.as_str(), own, &goal) {
                move_all(doc, &moves, unit).unwrap();
            }
        }
        // Taken out, and put back in another port.
        _ => {
            let old = doc.rack_cables.remove(id.as_str()).unwrap();
            connect(doc, to, own.of(&old).1.clone(), "#000", unit).unwrap();
        }
    }
}

#[test]
fn links_and_cables_agree_after_any_row_of_moves() {
    let (mut kept, mut others) = (0, 0);
    for seed in 1..300u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let mut doc = office();
        for step in 0..12 {
            let before = doc.clone();
            change(&mut doc, &mut dice);
            keep_links(&before, &mut doc);
            if joined(&before) != joined(&doc) {
                // Other devices are joined now. That is for a person to say, so nothing is renamed but
                // what still has its cable.
                others += 1;
                doc = before;
                continue;
            }
            kept += 1;
            let found = compare_with_diagram(&doc);
            assert!(found.matches(), "seed {seed}, step {step}: {found:?}");
            for (id, run) in &found.cabled {
                let link = doc.links.get(id.as_str()).unwrap();
                for (device, port, label) in [
                    (&link.source_id, &link.source_iface_id, &link.source_interface),
                    (&link.target_id, &link.target_iface_id, &link.target_interface),
                ] {
                    let end = if run.a.device_id == *device { &run.a } else { &run.b };
                    assert_eq!(port.as_ref(), Some(&end.iface_id));
                    let name = &doc
                        .devices
                        .get(device.as_str())
                        .unwrap()
                        .interface(end.iface_id.as_str())
                        .unwrap()
                        .name;
                    assert_eq!(label.as_ref(), Some(name));
                }
            }
        }
    }
    assert!(kept > 1000 && others > 50, "{kept} {others}");
}

#[test]
fn a_link_without_a_port_stays_without_one() {
    let mut doc = office();
    doc.links.update("l4", |l| (l.source_iface_id, l.target_iface_id) = (None, None));
    doc.links.update("l5", |l| (l.source_iface_id, l.source_interface) = (None, Some("by the door".into())));
    let before = doc.clone();
    let moves = [("c4".into(), Plug::A, at("sw1", 8)), ("c5".into(), Plug::A, at("sw1", 9))];
    move_all(&mut doc, &moves, LengthUnit::default()).unwrap();
    keep_links(&before, &mut doc);
    let own = |id: &str| doc.links.get(id).unwrap();
    assert_eq!((&own("l4").source_iface_id, own("l4").source_interface.as_deref()), (&None, Some("Gi8")));
    assert_eq!(own("l5").source_interface.as_deref(), Some("by the door"));
    assert!(compare_with_diagram(&doc).matches());
    // To another switch, and still without a port.
    let (before, mut next) = (doc.clone(), doc.clone());
    move_all(&mut next, &[("c4".into(), Plug::A, at("sw2", 8))], LengthUnit::default()).unwrap();
    assert_eq!(keep_links(&before, &mut next), 1);
    let own = next.links.get("l4").unwrap();
    assert!(own.touches(&"sw2".into()) && !own.touches(&"sw1".into()));
    assert_eq!((&own.source_iface_id, &own.target_iface_id), (&None, &None));
    assert_eq!(own.source_interface.as_deref(), Some("Gi8"));
    // Ports that somebody gives a link in the same edit stay as they are.
    let (before, mut next) = (office(), office());
    move_all(&mut next, &[("c0".into(), Plug::A, at("sw1", 8))], LengthUnit::default()).unwrap();
    next.links.update("l0", |l| l.source_iface_id = Some("sw1-9".into()));
    assert_eq!(keep_links(&before, &mut next), 0);
}

/// Several lines are planned between two switches. A cable in other ports is none of them.
#[test]
fn a_new_cable_takes_no_line_of_several_that_are_only_planned() {
    let mut doc = office();
    doc.rack_cables.remove("c0");
    doc.rack_cables.remove("c1");
    let before = doc.clone();
    connect(&mut doc, at("sw1", 8), at("sw2", 8), "#000", LengthUnit::default()).unwrap();
    assert_eq!(keep_links(&before, &mut doc), 0);
}

/// A file in which cables went to other ports before links went along, as 0.8.0 leaves it.
#[test]
fn a_link_on_old_ports_is_neither_missing_nor_drawn_twice() {
    let mut doc = office();
    let unit = LengthUnit::default();
    let moves = swap(&doc, "c4", Plug::A, &at("sw1", 5)).unwrap();
    move_all(&mut doc, &moves, unit).unwrap();
    move_all(&mut doc, &[("c0".into(), Plug::A, at("sw1", 8))], unit).unwrap();
    assert!(onto_diagram::plan(&doc).is_empty(), "nothing is offered to be drawn twice");
    assert!(plan_patches(&doc, unit).patches.is_empty(), "nor a second cable");
    let materials = bill_of_materials(&doc, Scope::All, unit);
    let said = format!("{materials:?}");
    assert!(!said.contains("have no cable yet") && !said.contains("has no cable yet"), "{said}");
    let found = nexmap_rack::analyse(&doc, nexmap_rack::Focus::default());
    assert!(found.suggestions.iter().all(|s| s.id != nexmap_rack::suggestions::UNCABLED));
    let own = found.suggestions.iter().find(|s| s.id == nexmap_rack::suggestions::OTHER_PORTS).unwrap();
    assert_eq!(own.title, "3 links are drawn on other ports than their cables");
    // "Settle all" puts it right.
    let open: Vec<_> = lines(&doc, Scope::All).into_iter().filter(|l| l.state.is_open()).collect();
    assert!(open.iter().all(|l| l.state == State::OtherPorts) && open.len() == 3);
    for line in open {
        assert!(matches!(line.ways[0], Settle::UsePorts { .. }));
        line.ways[0].apply(&mut doc, "#000", unit).unwrap();
    }
    assert!(compare_with_diagram(&doc).matches());
}

/// As in an old file, move just the cables. Some links name one port, some both, some neither.
#[test]
fn parallel_links_keep_their_known_ports_and_leave_any_port_open() {
    for seed in 1..=500u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let mut doc = office();
        doc.links = Default::default();
        doc.rack_cables = Default::default();
        let mut ports: Vec<_> = (0..12).collect();
        let count = 3 + dice.roll(6);
        for i in 0..count {
            let (mut a, mut b) = (at("sw1", i), at("sw2", i));
            if dice.roll(2) == 0 {
                std::mem::swap(&mut a, &mut b);
            }
            let mut l = link(&doc, &format!("l{i}"), &a, &b);
            l.vlan = Some(format!("{} voice", i + 1));
            l.name = Some(format!("line {i}"));
            let mask = if seed % 5 == 0 { 0 } else { dice.roll(4) };
            if mask & 1 != 0 {
                (l.source_iface_id, l.source_interface) = (None, None);
            }
            if mask & 2 != 0 {
                (l.target_iface_id, l.target_interface) = (None, Some("at the door".into()));
            }
            doc.links.insert(l);
            let new = ports.remove(dice.roll(ports.len()));
            doc.rack_cables.insert(RackCable {
                id: format!("c{i}").into(),
                ..RackCable::new(at("sw1", new), at("sw2", i), "#000")
            });
        }
        let check = |d: &Document| {
            let found = compare_with_diagram(d);
            let mut seen = std::collections::HashSet::new();
            for (id, run) in found.cabled.iter().chain(&found.moved) {
                assert!(seen.insert(&run.cables[0]), "seed {seed}");
                let l = d.links.get(id.as_str()).unwrap();
                let (a, b) = if l.source_id == run.a.device_id { (&run.a, &run.b) } else { (&run.b, &run.a) };
                let agrees = l.source_iface_id.as_ref().is_none_or(|p| *p == a.iface_id)
                    && l.target_iface_id.as_ref().is_none_or(|p| *p == b.iface_id);
                assert_eq!(agrees, found.cabled.iter().any(|(i, _)| i == id), "seed {seed}, {id}");
            }
            assert_eq!(seen.len(), count);
            found
        };
        let before = check(&doc);
        if before.matches() {
            continue;
        }
        let all = lines(&doc, Scope::All);
        let mut expected = doc.clone();
        for (id, run) in &before.moved {
            expected.links.update(id.as_str(), |l| {
                for (device, port, label) in [
                    (&l.source_id, &mut l.source_iface_id, &mut l.source_interface),
                    (&l.target_id, &mut l.target_iface_id, &mut l.target_interface),
                ] {
                    if port.is_some() {
                        let end = if *device == run.a.device_id { &run.a } else { &run.b };
                        *port = Some(end.iface_id.clone());
                        *label = Some(
                            doc.devices
                                .get(device.as_str())
                                .unwrap()
                                .interface(end.iface_id.as_str())
                                .unwrap()
                                .name
                                .clone(),
                        );
                    }
                }
            });
        }
        let mut editor = nexmap_model::Editor::new(doc.clone());
        assert!(editor.edit("Settle all", |d| {
            for line in all.iter().filter(|l| l.state.is_open()) {
                assert_eq!(line.state, State::OtherPorts);
                nexmap_rack::schedules::settle_line(d, &line.ways[0], "#000", LengthUnit::default()).unwrap();
            }
        }));
        assert!(check(editor.document()).matches(), "seed {seed}");
        assert_eq!(editor.document(), &expected, "seed {seed}");
        assert!(editor.undo().is_some());
        assert_eq!(editor.document(), &doc);
        assert!(editor.undo().is_none());
    }
}

#[test]
#[ignore = "keep_links skips updating the named port of an Any port link when its cable is replaced"]
fn any_port_link_follows_a_replaced_cable() {
    let mut doc = office();
    doc.links.update("l2", |l| (l.target_iface_id, l.target_interface) = (None, None));
    let before = doc.clone();
    doc.rack_cables.remove("c2").unwrap();
    connect(&mut doc, at("sw1", 8), at("srv", 0), "#000", LengthUnit::default()).unwrap();
    keep_links(&before, &mut doc);
    let l2 = doc.links.get("l2").unwrap();
    assert_eq!(l2.source_iface_id, Some("sw1-8".into()));
    assert_eq!(l2.target_iface_id, None);
    assert!(compare_with_diagram(&doc).matches());
}

#[test]
#[ignore = "A parallel Any port link steals a moved cable that is still in another link's named port"]
fn parallel_any_port_does_not_steal_moved_cable_from_named_port() {
    let mut doc = office();
    doc.links.retain(|l| l.id.as_str() == "l0");
    doc.rack_cables.retain(|c| c.id.as_str() == "c0");
    // l0 is sw1-0 <-> sw2-0, c0 moved at sw1 to sw1-5 (still in sw2-0).
    doc.rack_cables.update("c0", |c| c.a_end = at("sw1", 5));
    // l1 is a planned parallel link with Any port <-> Any port.
    doc.links.insert(Link {
        id: "l1".into(),
        ..Link::new("sw1".into(), "sw2".into(), doc.layers.at(0).unwrap().id.clone())
    });
    let found = compare_with_diagram(&doc);
    assert!(
        found.moved.iter().any(|(id, _)| id.as_str() == "l0"),
        "l0 lost its cable in sw2-0 to an Any port link: {found:?}"
    );
}
