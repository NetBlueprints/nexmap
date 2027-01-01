//! Links that go along with their cables, against rules of their own: between several lines of the same
//! two devices, through panels, beside planned links, links without a port and old leftovers.

#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet};

use nexmap_engine::LengthUnit;
use nexmap_model::{Device, DeviceType, Document, Id, Interface, Link, PortRef, Rack, RackCable};
use nexmap_rack::{
    cabling::{Plug, connect},
    moves::{move_all, places, swap},
    reconcile::{Settle, State, keep_links, lines},
    schedules::Scope,
    trace::wire_panel,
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

type Port = (String, String);

fn port(device: &str, n: usize) -> PortRef {
    PortRef { device_id: device.into(), iface_id: format!("{device}-{n}").into() }
}

fn key(at: &PortRef) -> Port {
    (at.device_id.to_string(), at.iface_id.to_string())
}

/// Two switches, two servers, a phone in no rack, and two panels that are joined at the back.
fn hall(dice: &mut Dice) -> Document {
    let mut doc = Document::new("Hall");
    let layer = doc.layers.at(0).unwrap().id.clone();
    doc.racks.insert(Rack { id: "r1".into(), ..Rack::new("R1", 42) });
    let gear = [
        ("one", DeviceType::Switch, 16, 1),
        ("two", DeviceType::Switch, 16, 2),
        ("srv", DeviceType::Server, 4, 4),
        ("nas", DeviceType::Server, 4, 5),
        ("tel", DeviceType::IpPhone, 2, 0),
        ("pa", DeviceType::PatchPanel, 8, 8),
        ("pb", DeviceType::PatchPanel, 8, 9),
    ];
    for (id, kind, count, ru) in gear.clone() {
        let port = |i| Interface { id: format!("{id}-{i}").into(), ..Interface::new(format!("Gi{i}")) };
        let mut device = Device {
            id: id.into(),
            name: id.into(),
            interfaces: (0..count).map(port).collect(),
            rack_id: (ru > 0).then(|| "r1".into()),
            ru: (ru > 0).then_some(ru),
            ru_span: Some(1),
            ..Device::new(kind, 0., 0., layer.clone())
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
    // What is joined, straight or through the panels.
    let mut free: BTreeMap<&str, Vec<usize>> =
        gear.iter().map(|(id, _, count, _)| (*id, (0..*count).collect())).collect();
    let mut all = Vec::new();
    let pairs = [
        ("one", "two"),
        ("one", "two"),
        ("one", "two"),
        ("one", "srv"),
        ("two", "srv"),
        ("one", "nas"),
        ("two", "nas"),
        ("one", "tel"),
        ("two", "nas"),
    ];
    for (i, (a, b)) in pairs.into_iter().enumerate() {
        let mut take = |id: &'static str, dice: &mut Dice| {
            let own = free.get_mut(id).unwrap();
            port(id, own.remove(dice.roll(own.len())))
        };
        let (a, b) = (take(a, dice), take(b, dice));
        let is_planned = dice.roll(5) == 0;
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
        let (has_ports, has_names) = match dice.roll(6) {
            0 => (false, false),
            1 => (false, true),
            _ => (true, true),
        };
        doc.links.insert(Link {
            id: format!("l{i}").into(),
            name: Some(format!("line {i}")),
            source_iface_id: has_ports.then(|| a.iface_id.clone()),
            target_iface_id: has_ports.then(|| b.iface_id.clone()),
            source_interface: name(&a).filter(|_| has_names),
            target_interface: name(&b).filter(|_| has_names),
            ..Link::new(a.device_id.clone(), b.device_id.clone(), layer.clone())
        });
    }
    doc
}

/// Every run between two devices that are no panel, with its cables. Counted here, by nothing of the app.
fn runs(doc: &Document) -> Vec<(Port, Port, BTreeSet<String>)> {
    let mut at: BTreeMap<Port, (String, Port)> = BTreeMap::new();
    for c in doc.rack_cables.iter() {
        let (a, b) = (key(&c.a_end), key(&c.b_end));
        at.insert(a.clone(), (c.id.to_string(), b.clone()));
        at.insert(b, (c.id.to_string(), a));
    }
    let across = |p: &Port| {
        let device = doc.devices.get(&p.0)?;
        let to = device.interface(&p.1)?.through_to.clone()?;
        Some((p.0.clone(), to.to_string()))
    };
    let mut out = Vec::new();
    for start in at.keys().filter(|p| !p.0.starts_with('p')) {
        let (mut here, mut cables) = (start.clone(), BTreeSet::new());
        while let Some((id, far)) = at.get(&here) {
            cables.insert(id.clone());
            here = far.clone();
            if !here.0.starts_with('p') {
                break;
            }
            match across(&here) {
                Some(next) if at.contains_key(&next) => here = next,
                _ => break,
            }
        }
        if !here.0.starts_with('p') && *start < here {
            out.push((start.clone(), here, cables));
        }
    }
    out
}

fn ends(link: &Link) -> Option<(Port, Port)> {
    let a = (link.source_id.to_string(), link.source_iface_id.as_ref()?.to_string());
    let b = (link.target_id.to_string(), link.target_iface_id.as_ref()?.to_string());
    Some(if a < b { (a, b) } else { (b, a) })
}

fn change(doc: &mut Document, dice: &mut Dice) {
    let ids: Vec<Id> = doc.rack_cables.ids().cloned().collect();
    let plug = |dice: &mut Dice| if dice.roll(2) == 0 { Plug::A } else { Plug::B };
    let (id, own) = (ids[dice.roll(ids.len())].clone(), plug(dice));
    let unit = LengthUnit::default();
    let all = places(doc, id.as_str(), own);
    let to = (!all.is_empty()).then(|| all[dice.roll(all.len())].port.clone());
    match (dice.roll(6), to) {
        (0 | 1, Some(to)) => drop(move_all(doc, &[(id, own, to)], unit)),
        (2 | 3, _) => {
            let (other, end) = (ids[dice.roll(ids.len())].clone(), plug(dice));
            let goal = end.of(doc.rack_cables.get(other.as_str()).unwrap()).0.clone();
            if let Ok(moves) = swap(doc, id.as_str(), own, &goal) {
                move_all(doc, &moves, unit).unwrap();
            }
        }
        (4, Some(to)) => {
            let old = doc.rack_cables.remove(id.as_str()).unwrap();
            let _ = connect(doc, to, own.of(&old).1.clone(), "#000", unit);
        }
        _ => drop(doc.rack_cables.remove(id.as_str())),
    }
}

fn check(before: &Document, after: &Document, said: &str) -> usize {
    let (was, now) = (runs(before), runs(after));
    let moved: BTreeSet<String> = after
        .rack_cables
        .iter()
        .filter(|c| {
            before.rack_cables.get(c.id.as_str()).is_none_or(|o| (&o.a_end, &o.b_end) != (&c.a_end, &c.b_end))
        })
        .map(|c| c.id.to_string())
        .collect();
    assert_eq!(before.links.iter().count(), after.links.iter().count());
    let mut changed = 0;
    for old in before.links.iter() {
        let new = after.links.get(old.id.as_str()).unwrap();
        let bare = Link {
            source_iface_id: old.source_iface_id.clone(),
            target_iface_id: old.target_iface_id.clone(),
            source_interface: old.source_interface.clone(),
            target_interface: old.target_interface.clone(),
            source_id: old.source_id.clone(),
            target_id: old.target_id.clone(),
            ..new.clone()
        };
        assert_eq!(bare, *old, "{said}: more than its ports has changed");
        assert_eq!(new.source_iface_id.is_some(), old.source_iface_id.is_some(), "{said}");
        // A port and its name say the same.
        for (device, port, label) in [
            (&new.source_id, &new.source_iface_id, &new.source_interface),
            (&new.target_id, &new.target_iface_id, &new.target_interface),
        ] {
            if let Some(port) = port {
                let port = after.devices.get(device.as_str()).unwrap().interface(port.as_str()).unwrap();
                assert_eq!(label.as_ref(), Some(&port.name), "{said}");
            }
        }
        let Some(own) = ends(old) else { continue };
        let next = ends(new).unwrap();
        let old_run = was.iter().find(|(a, b, _)| *a == own.0 && *b == own.1);
        let same_now = now.iter().find(|(a, b, _)| *a == own.0 && *b == own.1);
        if next != own {
            changed += 1;
            let run = now.iter().find(|(a, b, _)| *a == next.0 && *b == next.1);
            let run = run.unwrap_or_else(|| panic!("{said}: {} went to where no cable is: {next:?}", old.id));
            assert!(!run.2.is_disjoint(&moved), "{said}: {} went to a cable nobody touched", old.id);
        }
        if let Some((_, _, cables)) = old_run {
            if cables.is_disjoint(&moved) && same_now.is_some() {
                assert_eq!(next, own, "{said}: the cable of {} is where it was", old.id);
            }
            // Its own cables still join the two, in whatever ports.
            let still = now.iter().find(|(a, b, c)| c == cables && a.0 == own.0.0 && b.0 == own.1.0);
            if let Some((a, b, _)) = still {
                assert_eq!(next, (a.clone(), b.clone()), "{said}: {} was left behind", old.id);
            }
        }
    }
    // No two links on one port, but where somebody had planned for the port that was taken.
    let double = |doc: &Document| {
        let mut seen: BTreeMap<Port, Vec<String>> = BTreeMap::new();
        for l in doc.links.iter() {
            for p in ends(l).into_iter().flat_map(|(a, b)| [a, b]) {
                seen.entry(p).or_default().push(l.id.to_string());
            }
        }
        seen.retain(|_, all| all.len() > 1);
        seen
    };
    let had = double(before);
    for (p, all) in double(after) {
        // Two for one cable may have been drawn by hand before.
        let with_cable = all.iter().filter_map(|id| {
            let own = ends(after.links.get(id.as_str()).unwrap()).unwrap();
            now.iter().position(|(a, b, _)| (a, b) == (&own.0, &own.1))
        });
        let cables: BTreeSet<usize> = with_cable.collect();
        assert!(had.contains_key(&p) || cables.len() <= 1, "{said}: {all:?} are both in {p:?}");
    }
    changed
}

#[test]
fn a_link_goes_where_its_own_cable_goes_and_nowhere_else() {
    let rounds = std::env::var("ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(1500);
    let mut changed = 0;
    for seed in 1..rounds {
        let mut dice = Dice::new(seed);
        let mut doc = hall(&mut dice);
        for step in 0..12 {
            let before = doc.clone();
            change(&mut doc, &mut dice);
            let bare = doc.clone();
            let count = keep_links(&before, &mut doc);
            assert_eq!(doc.rack_cables, bare.rack_cables);
            assert_eq!(doc.devices, bare.devices);
            let own = check(&before, &doc, &format!("seed {seed}, step {step}"));
            assert!(count >= own);
            changed += own;
            if doc.rack_cables.iter().count() < 9 {
                break;
            }
        }
    }
    assert!(changed as u64 > rounds, "{changed}");
}

/// A file of 0.8.0, in which the cables went without their links, and then all of it is settled.
#[test]
fn what_an_older_version_left_is_settled_without_a_new_cable_or_link() {
    let mut settled = 0;
    for seed in 1..1500 {
        let mut dice = Dice::new(seed);
        let mut doc = hall(&mut dice);
        for _ in 0..3 {
            change(&mut doc, &mut dice);
        }
        let all: Vec<_> =
            lines(&doc, Scope::All).into_iter().filter(|l| l.state == State::OtherPorts).collect();
        let (links, cables) = (doc.links.iter().count(), doc.rack_cables.clone());
        for line in &all {
            assert!(matches!(line.ways[0], Settle::UsePorts { .. }), "{line:?}");
            line.ways[0].apply(&mut doc, "#000", LengthUnit::default()).unwrap();
            settled += 1;
        }
        assert_eq!((doc.links.iter().count(), &doc.rack_cables), (links, &cables));
        let now = runs(&doc);
        for line in &all {
            let own = ends(doc.links.get(line.link.as_ref().unwrap().as_str()).unwrap()).unwrap();
            assert!(now.iter().any(|(a, b, _)| (a, b) == (&own.0, &own.1)), "seed {seed}: {line:?}");
        }
        assert!(lines(&doc, Scope::All).iter().all(|l| l.state != State::OtherPorts), "seed {seed}");
    }
    assert!(settled > 300, "{settled}");
}

/// The history must include the ports, their notes and the links as well as the cable ends.
/// Check each step on its own and then walk the whole history both ways.
#[test]
fn a_move_or_a_swap_with_its_links_is_one_step() {
    let rounds = std::env::var("ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(100).max(10);
    let (mut moves, mut swaps, mut across, mut links) = (0, 0, 0, 0);
    for seed in 1..=rounds {
        let mut dice = Dice::new(seed);
        let mut doc = hall(&mut dice);
        for id in ["one", "two"] {
            doc.devices.update(id, |d| {
                for p in &mut d.interfaces {
                    p.vlan = Some(if dice.roll(2) == 0 { 10 } else { 20 });
                    p.notes = (dice.roll(2) == 0).then(|| format!("At {}", p.name));
                }
            });
        }
        let mut history = vec![doc.clone()];
        let mut editor = nexmap_model::Editor::new(doc);
        for step in 0..12 {
            let before = editor.document().clone();
            let at = |dice: &mut Dice| port(if dice.roll(2) == 0 { "one" } else { "two" }, dice.roll(16));
            let from = at(&mut dice);
            let Some((id, plug)) = nexmap_rack::moves::in_port(&before, &from) else { continue };
            let to = at(&mut dice);
            let is_swap = nexmap_rack::moves::in_port(&before, &to).is_some();
            let ends = if is_swap {
                let Ok(ends) = swap(&before, id.as_str(), plug, &to) else { continue };
                ends
            } else {
                vec![(id, plug, to.clone())]
            };
            let label = if is_swap { "Swap" } else { "Move" };
            if !editor.edit(label, |d| {
                if move_all(d, &ends, LengthUnit::default()).is_err() {
                    return;
                }
                nexmap_rack::power::keep_feeds(&before, d);
                nexmap_rack::trace::keep_backs(&before, d);
                links += keep_links(&before, d);
                let _ = nexmap_rack::areas::let_lengths_go(&before, d);
                d.settle_names();
            }) {
                continue;
            }
            let after = editor.document().clone();
            assert_ne!(before.rack_cables, after.rack_cables);
            assert_eq!(editor.undo().as_deref(), Some(label));
            assert_eq!(*editor.document(), before, "undo, seed {seed}, step {step}");
            assert_eq!(editor.redo().as_deref(), Some(label));
            assert_eq!(*editor.document(), after, "redo, seed {seed}, step {step}");
            history.push(after);
            if is_swap {
                swaps += 1;
            } else {
                moves += 1;
            }
            across += usize::from(from.device_id != to.device_id);
        }
        for d in history.iter().rev().skip(1) {
            assert!(editor.undo().is_some());
            assert_eq!(editor.document(), d, "undo, seed {seed}");
        }
        assert!(editor.undo().is_none());
        for d in history.iter().skip(1) {
            assert!(editor.redo().is_some());
            assert_eq!(editor.document(), d, "redo, seed {seed}");
        }
        assert!(editor.redo().is_none());
    }
    println!("{moves} moves, {swaps} swaps, {across} between switches, {links} links");
    assert!(moves > 0 && swaps > 0 && across > 0 && links > 0);
}
