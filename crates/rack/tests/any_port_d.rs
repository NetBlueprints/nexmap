//! Randomized and targeted checks of links with "Any port" and cables that move,
//! swap, unplug, replace and add, through patch panels and with Undo.
#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, HashMap, HashSet};

use nexmap_engine::LengthUnit;
use nexmap_model::{Device, DeviceType, Document, Editor, Id, Interface, Link, PortRef, Rack, RackCable};
use nexmap_rack::{
    cabling::{Plug, connect},
    gear::{PARKED, is_parked},
    moves::{move_all, places, swap},
    reconcile::keep_links,
    trace::{Circuit, Wiring, compare_with_diagram, wire_panel},
};

struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % sides.max(1)
    }
}

fn port(device: &str, n: usize) -> PortRef {
    PortRef { device_id: device.into(), iface_id: format!("{device}-{n}").into() }
}

fn base_switches() -> Document {
    let mut doc = Document::new("Site");
    let layer = doc.layers.at(0).unwrap().id.clone();
    doc.racks.insert(Rack { id: "r1".into(), ..Rack::new("R1", 42) });
    for (id, kind, count, ru) in [
        ("sw1", DeviceType::Switch, 10, 1),
        ("sw2", DeviceType::Switch, 10, 2),
        ("nas", DeviceType::Server, 4, 3),
    ] {
        let port = |i| Interface { id: format!("{id}-{i}").into(), ..Interface::new(format!("Gi{i}")) };
        doc.devices.insert(Device {
            id: id.into(),
            name: id.into(),
            interfaces: (0..count).map(port).collect(),
            rack_id: Some("r1".into()),
            ru: Some(ru),
            ru_span: Some(1),
            ..Device::new(kind, 0., 0., layer.clone())
        });
    }
    doc
}

fn random_design(dice: &mut Dice) -> Document {
    let mut doc = Document::new("Hall");
    let layer = doc.layers.at(0).unwrap().id.clone();
    doc.racks.insert(Rack { id: "r1".into(), ..Rack::new("R1", 42) });
    let gear = [
        ("one", DeviceType::Switch, 14, 1),
        ("two", DeviceType::Switch, 14, 2),
        ("srv", DeviceType::Server, 4, 4),
        ("far", DeviceType::Switch, 14, 6),
        ("nas", DeviceType::Server, 4, 5),
        ("tel", DeviceType::IpPhone, 2, 0),
        ("pa", DeviceType::PatchPanel, 8, 8),
        ("pb", DeviceType::PatchPanel, 8, 9),
    ];
    for &(id, ref kind, count, ru) in &gear {
        let port = |i| Interface { id: format!("{id}-{i}").into(), ..Interface::new(format!("Gi{i}")) };
        let spot = if id == "far" { PARKED } else { 0. };
        let mut device = Device {
            id: id.into(),
            name: id.into(),
            interfaces: (0..count).map(port).collect(),
            rack_id: (ru > 0).then(|| "r1".into()),
            ru: (ru > 0).then_some(ru),
            ru_span: Some(1),
            ..Device::new(kind.clone(), spot, spot, layer.clone())
        };
        if id.starts_with('p') {
            wire_panel(&mut device);
        }
        doc.devices.insert(device);
    }
    let rear = |doc: &Document, panel: &str, n: usize| {
        let device = doc.devices.get(panel).unwrap();
        let front = device.interface(&format!("{panel}-{n}")).unwrap();
        PortRef { device_id: panel.into(), iface_id: front.through_to.clone().unwrap() }
    };
    let mut cables = Vec::new();
    for n in 0..8 {
        cables.push((rear(&doc, "pa", n), rear(&doc, "pb", n)));
    }
    let mut free: BTreeMap<&str, Vec<usize>> =
        gear.iter().map(|(id, _, count, _)| (*id, (0..*count).collect())).collect();
    let pairs = [
        ("one", "two"),
        ("one", "two"),
        ("one", "two"),
        ("one", "srv"),
        ("two", "srv"),
        ("one", "nas"),
        ("two", "nas"),
        ("one", "tel"),
    ];
    let mut all = Vec::new();
    for (i, (a, b)) in pairs.into_iter().enumerate() {
        let mut take = |id: &'static str, dice: &mut Dice| {
            let own = free.get_mut(id).unwrap();
            port(id, own.remove(dice.roll(own.len())))
        };
        let (a, b) = (take(a, dice), take(b, dice));
        let is_planned = dice.roll(4) == 0;
        if !is_planned && i < 8 && dice.roll(2) == 0 {
            cables.push((a.clone(), port("pa", i)));
            cables.push((port("pb", i), b.clone()));
        } else if !is_planned {
            cables.push((a.clone(), b.clone()));
        }
        all.push((a, b));
    }
    for (i, (a, b)) in cables.into_iter().enumerate() {
        let (a, b) = if dice.roll(2) == 0 { (a, b) } else { (b, a) };
        doc.rack_cables.insert(RackCable { id: format!("c{i}").into(), ..RackCable::new(a, b, "#000") });
    }
    for (i, (a, b)) in all.into_iter().enumerate() {
        if dice.roll(8) == 0 {
            continue;
        }
        let (a, b) = if dice.roll(2) == 0 { (a, b) } else { (b, a) };
        let name = |at: &PortRef| {
            let device = doc.devices.get(at.device_id.as_str()).unwrap();
            device.interface(at.iface_id.as_str()).map(|p| p.name.clone())
        };
        let (sa, ta) = match dice.roll(4) {
            0 => (None, None),
            1 => (Some(a.iface_id.clone()), None),
            2 => (None, Some(b.iface_id.clone())),
            _ => (Some(a.iface_id.clone()), Some(b.iface_id.clone())),
        };
        let (st, tt) = (
            sa.as_ref().and_then(|_| name(&a)).or_else(|| (dice.roll(3) == 0).then(|| "uplink".into())),
            ta.as_ref().and_then(|_| name(&b)).or_else(|| (dice.roll(3) == 0).then(|| "door".into())),
        );
        doc.links.insert(Link {
            id: format!("l{i}").into(),
            name: Some(format!("line {i}")),
            vlan: Some(format!("{} voice", i + 1)),
            source_iface_id: sa,
            target_iface_id: ta,
            source_interface: st,
            target_interface: tt,
            ..Link::new(a.device_id.clone(), b.device_id.clone(), layer.clone())
        });
    }
    doc
}

fn step_change(doc: &mut Document, dice: &mut Dice) {
    let unit = LengthUnit::default();
    let ids: Vec<Id> = doc.rack_cables.ids().cloned().collect();
    if ids.is_empty() {
        return;
    }
    let plug = |dice: &mut Dice| if dice.roll(2) == 0 { Plug::A } else { Plug::B };
    let (id, own) = (ids[dice.roll(ids.len())].clone(), plug(dice));
    let all = places(doc, id.as_str(), own);
    let to = (!all.is_empty()).then(|| all[dice.roll(all.len())].port.clone());
    match (dice.roll(7), to) {
        (0 | 1, Some(to)) => drop(move_all(doc, &[(id, own, to)], unit)),
        (2 | 3, _) => {
            let (other, end) = (ids[dice.roll(ids.len())].clone(), plug(dice));
            let goal = end.of(doc.rack_cables.get(other.as_str()).unwrap()).0.clone();
            if let Ok(moves) = swap(doc, id.as_str(), own, &goal) {
                let _ = move_all(doc, &moves, unit);
            }
        }
        (4, Some(to)) => {
            let old = doc.rack_cables.remove(id.as_str()).unwrap();
            let _ = connect(doc, to, own.of(&old).1.clone(), "#000", unit);
        }
        (5, _) => {
            let free: Vec<PortRef> = doc
                .devices
                .iter()
                .filter(|d| !d.device_type.is_wall_outlet() && d.device_type != DeviceType::PatchPanel)
                .flat_map(|d| {
                    d.interfaces
                        .iter()
                        .map(move |p| PortRef { device_id: d.id.clone(), iface_id: p.id.clone() })
                })
                .filter(|r| !doc.rack_cables.iter().any(|c| c.a_end == *r || c.b_end == *r))
                .collect();
            if free.len() >= 2 {
                let a = free[dice.roll(free.len())].clone();
                let b = free[dice.roll(free.len())].clone();
                if a.device_id != b.device_id {
                    let _ = connect(doc, a, b, "#000", unit);
                }
            }
        }
        _ => {
            doc.rack_cables.remove(id.as_str());
        }
    }
}

fn check_step(before: &Document, after: &Document, seed: u64, step: usize, failures: &mut Vec<String>) {
    let was = compare_with_diagram(before);
    let now = compare_with_diagram(after);

    let mut seen_cables: HashMap<Id, Id> = HashMap::new();
    for (link_id, run) in now.cabled.iter().chain(&now.moved) {
        for c in &run.cables {
            if let Some(prev) = seen_cables.insert(c.clone(), link_id.clone())
                && prev != *link_id
            {
                failures
                    .push(format!("seed {seed} step {step}: cable {c} claimed by both {prev} and {link_id}"));
            }
        }
    }

    // A link may have a cable that was another's where it names the port that the cable is in now, where two
    // runs became one at a panel, or where the two links say the same and nobody can tell them apart.
    let is_fair = |by: &Id, of: &Id, run: &Circuit| {
        let ends = |id: &Id| {
            let l = after.links.get(id.as_str()).unwrap();
            let mut ends = [(&l.source_id, &l.source_iface_id), (&l.target_id, &l.target_iface_id)];
            ends.sort_by_key(|(device, _)| device.to_string());
            ends
        };
        let names_it = ends(by).iter().any(|(device, p)| {
            p.as_ref().is_some_and(|p| {
                [&run.a, &run.b].iter().any(|at| at.device_id == **device && at.iface_id == *p)
            })
        });
        let mut old = was.cabled.iter().chain(&was.moved).chain(&was.elsewhere);
        let had_part = old.any(|(id, old)| id == by && old.cables.iter().any(|c| run.cables.contains(c)));
        names_it || had_part || ends(by) == ends(of)
    };
    let mut was_owner: HashMap<Id, Id> = HashMap::new();
    for (link_id, run) in &was.cabled {
        for c in &run.cables {
            was_owner.insert(c.clone(), link_id.clone());
        }
    }
    let after_circuits = Wiring::new(after).circuits();
    let circuit_by_cable: HashMap<Id, usize> = after_circuits
        .iter()
        .enumerate()
        .flat_map(|(idx, c)| c.cables.iter().map(move |cid| (cid.clone(), idx)))
        .collect();

    for (link_id, run) in now.cabled.iter().chain(&now.moved) {
        for c in &run.cables {
            if let Some(prev_link) = was_owner.get(c)
                && prev_link != link_id
            {
                let prev_now_has = now.cabled.iter().chain(&now.moved).any(|(id, _)| id == prev_link);
                if !prev_now_has && !is_fair(link_id, prev_link, run) {
                    failures.push(format!(
                        "seed {seed} step {step}: link {link_id} stole cable {c} from {prev_link}, leaving {prev_link} without a cable"
                    ));
                }
            }
        }
    }

    for (link_id, old_run) in &was.cabled {
        let all_cables_still_exist = old_run.cables.iter().all(|c| after.rack_cables.contains(c.as_str()));
        if !all_cables_still_exist {
            continue;
        }
        let Some(&c_idx) = old_run.cables.iter().find_map(|c| circuit_by_cable.get(c)) else {
            continue;
        };
        let circ = &after_circuits[c_idx];
        if circ.a.device_id == circ.b.device_id {
            continue;
        }
        let owners_in_circ: HashSet<&Id> = circ.cables.iter().filter_map(|c| was_owner.get(c)).collect();
        if owners_in_circ.len() > 1 {
            continue;
        }
        let both_drawn = [&circ.a.device_id, &circ.b.device_id]
            .iter()
            .all(|d| after.devices.get(d.as_str()).is_some_and(|dev| !is_parked(dev)));
        if !both_drawn {
            continue;
        }
        let now_has = now.cabled.iter().chain(&now.moved).chain(&now.elsewhere).any(|(id, _)| id == link_id);
        let by = now
            .cabled
            .iter()
            .chain(&now.moved)
            .find(|(_, run)| old_run.cables.iter().any(|c| run.cables.contains(c)));
        if !now_has && !by.is_some_and(|(by, run)| is_fair(by, link_id, run)) {
            failures.push(format!(
                "seed {seed} step {step}: link {link_id} lost its cable {:?} even though circuit ({} <-> {}) is still there",
                old_run.cables, circ.a.device_id, circ.b.device_id
            ));
        }
    }
}

#[test]
fn non_port_and_undo_invariants_hold_for_500_random_designs() {
    for seed in 1..=500u64 {
        let mut dice = Dice::new(seed);
        let doc = random_design(&mut dice);
        let mut editor = Editor::new(doc.clone());
        let mut history = vec![doc];
        for step in 0..8 {
            let before = editor.document().clone();
            let changed = editor.edit("step", |d| {
                step_change(d, &mut dice);
                keep_links(&before, d);
            });
            let after = editor.document();
            for old in before.links.iter() {
                let new = after.links.get(old.id.as_str()).unwrap();
                assert_eq!(
                    old.source_iface_id.is_none(),
                    new.source_iface_id.is_none(),
                    "seed {seed} step {step}"
                );
                assert_eq!(
                    old.target_iface_id.is_none(),
                    new.target_iface_id.is_none(),
                    "seed {seed} step {step}"
                );
                let stripped = Link {
                    source_id: old.source_id.clone(),
                    target_id: old.target_id.clone(),
                    source_iface_id: old.source_iface_id.clone(),
                    target_iface_id: old.target_iface_id.clone(),
                    source_interface: old.source_interface.clone(),
                    target_interface: old.target_interface.clone(),
                    waypoints: old.waypoints.clone(),
                    ..new.clone()
                };
                assert_eq!(stripped, *old, "seed {seed} step {step}: non-port fields changed");
            }
            if changed {
                history.push(after.clone());
            }
        }
        history.pop();
        while let Some(expected) = history.pop() {
            assert!(editor.undo().is_some(), "seed {seed}: missing undo step");
            assert_eq!(editor.document(), &expected, "seed {seed}: undo mismatch");
        }
        assert!(editor.undo().is_none(), "seed {seed}: extra undo step");
    }
}

#[test]
fn probe_500_random_any_port_designs_cable_ownership() {
    let mut failures = Vec::new();
    for seed in 1..=500u64 {
        let mut dice = Dice::new(seed);
        let doc = random_design(&mut dice);
        let mut editor = Editor::new(doc);
        for step in 0..8 {
            let before = editor.document().clone();
            editor.edit("step", |d| {
                step_change(d, &mut dice);
                keep_links(&before, d);
            });
            check_step(&before, editor.document(), seed, step, &mut failures);
        }
    }
    assert!(
        failures.is_empty(),
        "Found {} failures: {:#?}",
        failures.len(),
        &failures[..failures.len().min(5)]
    );
}

#[test]
fn any_port_link_with_own_cable_steals_moved_cable_from_other_link() {
    let mut doc = base_switches();
    let layer = doc.layers.at(0).unwrap().id.clone();
    doc.links.insert(Link { id: "l1".into(), ..Link::new("sw1".into(), "sw2".into(), layer.clone()) });
    doc.links.insert(Link {
        id: "l2".into(),
        source_iface_id: Some("nas-0".into()),
        source_interface: Some("Gi0".into()),
        ..Link::new("nas".into(), "sw2".into(), layer)
    });
    doc.rack_cables
        .insert(RackCable { id: "c2".into(), ..RackCable::new(port("nas", 0), port("sw2", 1), "#000") });
    doc.rack_cables
        .insert(RackCable { id: "c1".into(), ..RackCable::new(port("sw1", 0), port("sw2", 0), "#000") });
    let before = doc.clone();
    doc.rack_cables.update("c2", |c| c.a_end = port("sw1", 5));
    keep_links(&before, &mut doc);

    let now = compare_with_diagram(&doc);
    let l2_has = now.cabled.iter().chain(&now.moved).any(|(id, _)| id.as_str() == "l2");
    assert!(l2_has, "l2 lost its moved cable c2 to l1 (which already had c1): {now:?}");
}

#[test]
fn follow_lets_non_owner_steal_cable_from_actual_owner() {
    let mut doc = base_switches();
    let layer = doc.layers.at(0).unwrap().id.clone();
    doc.links.insert(Link { id: "l0".into(), ..Link::new("sw1".into(), "sw2".into(), layer.clone()) });
    doc.rack_cables
        .insert(RackCable { id: "c0".into(), ..RackCable::new(port("sw1", 0), port("sw2", 0), "#000") });
    doc.links.insert(Link {
        id: "l2".into(),
        source_iface_id: Some("sw1-8".into()),
        target_iface_id: Some("nas-0".into()),
        source_interface: Some("Gi8".into()),
        target_interface: Some("Gi0".into()),
        ..Link::new("sw1".into(), "nas".into(), layer)
    });
    doc.rack_cables
        .insert(RackCable { id: "c2".into(), ..RackCable::new(port("sw1", 8), port("nas", 0), "#000") });

    let before = doc.clone();
    let moves = swap(&doc, "c0", Plug::B, &port("sw1", 8)).unwrap();
    move_all(&mut doc, &moves, LengthUnit::default()).unwrap();
    keep_links(&before, &mut doc);

    let l2 = doc.links.get("l2").unwrap();
    assert_eq!(
        (&l2.source_id, &l2.target_id),
        (&Id::from("sw2"), &Id::from("nas")),
        "l2 should have followed c2 to sw2-0 <-> nas-0, got l2={l2:?}, l0={:?}",
        doc.links.get("l0")
    );
}

#[test]
fn planned_named_link_steals_moved_cable_from_cabled_any_port_link_regression() {
    let mut doc = base_switches();
    let layer = doc.layers.at(0).unwrap().id.clone();
    doc.links.insert(Link {
        id: "l0".into(),
        source_iface_id: Some("sw1-0".into()),
        target_iface_id: Some("sw2-0".into()),
        source_interface: Some("Gi0".into()),
        target_interface: Some("Gi0".into()),
        ..Link::new("sw1".into(), "sw2".into(), layer.clone())
    });
    doc.links.insert(Link { id: "l1".into(), ..Link::new("sw1".into(), "sw2".into(), layer) });
    doc.rack_cables
        .insert(RackCable { id: "c1".into(), ..RackCable::new(port("sw1", 5), port("sw2", 5), "#000") });

    let before = doc.clone();
    assert!(compare_with_diagram(&before).cabled.iter().any(|(id, _)| id.as_str() == "l1"));

    move_all(&mut doc, &[("c1".into(), Plug::A, port("sw1", 0))], LengthUnit::default()).unwrap();
    keep_links(&before, &mut doc);

    let now = compare_with_diagram(&doc);
    assert!(
        now.cabled.iter().any(|(id, _)| id.as_str() == "l1"),
        "l1 lost its cable c1 to planned l0 when c1 moved onto sw1-0 (regression vs 40cca13a): {now:?}"
    );
}

#[test]
fn planned_any_port_link_steals_replaced_cable_from_one_port_link() {
    let mut doc = base_switches();
    let layer = doc.layers.at(0).unwrap().id.clone();
    doc.links.insert(Link {
        id: "l0".into(),
        source_iface_id: Some("sw1-0".into()),
        source_interface: Some("Gi0".into()),
        ..Link::new("sw1".into(), "sw2".into(), layer.clone())
    });
    doc.rack_cables
        .insert(RackCable { id: "c0".into(), ..RackCable::new(port("sw1", 0), port("sw2", 0), "#000") });
    doc.links.insert(Link { id: "l1".into(), ..Link::new("sw1".into(), "sw2".into(), layer) });

    let before = doc.clone();
    doc.rack_cables.remove("c0").unwrap();
    connect(&mut doc, port("sw1", 5), port("sw2", 0), "#000", LengthUnit::default()).unwrap();
    keep_links(&before, &mut doc);

    let now = compare_with_diagram(&doc);
    let l0 = doc.links.get("l0").unwrap();
    assert!(
        now.cabled.iter().chain(&now.moved).any(|(id, _)| id.as_str() == "l0")
            && l0.source_iface_id.as_ref().map(Id::as_str) == Some("sw1-5"),
        "l0 lost its replacement cable to planned l1: l0={l0:?}, now={now:?}"
    );
}
