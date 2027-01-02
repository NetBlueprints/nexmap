//! Links that go along to devices that are and are not on the diagram, in designs with planned links,
//! links without ports, runs nobody has drawn and links that somebody else's cable is not behind.

#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet};

use nexmap_engine::LengthUnit;
use nexmap_model::{Device, DeviceType, Document, Editor, Id, Interface, Link, PortRef, Rack, RackCable};
use nexmap_rack::{
    cabling::{Plug, connect},
    gear::{PARKED, is_parked},
    moves::{move_all, places, swap},
    onto_diagram,
    reconcile::{State, keep_links, lines},
    schedules::Scope,
    trace::{compare_with_diagram, wire_panel},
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
        ("far", DeviceType::Switch, 16, 6),
        ("odd", DeviceType::Server, 4, 7),
        ("nas", DeviceType::Server, 4, 5),
        ("tel", DeviceType::IpPhone, 2, 0),
        ("pa", DeviceType::PatchPanel, 8, 8),
        ("pb", DeviceType::PatchPanel, 8, 9),
    ];
    for (id, kind, count, ru) in gear.clone() {
        let port = |i| Interface { id: format!("{id}-{i}").into(), ..Interface::new(format!("Gi{i}")) };
        // Two that the diagram does not have yet.
        let spot = if matches!(id, "far" | "odd") { PARKED } else { 0. };
        let mut device = Device {
            id: id.into(),
            name: id.into(),
            interfaces: (0..count).map(port).collect(),
            rack_id: (ru > 0).then(|| "r1".into()),
            ru: (ru > 0).then_some(ru),
            ru_span: Some(1),
            ..Device::new(kind, spot, spot, layer.clone())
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

/// No link ends at a device that is not on the diagram, and a planned one is where it was.
fn check_far(before: &Document, after: &Document, said: &str) {
    let (had, was) = (runs(before), compare_with_diagram(before));
    // A new cable in a planned port is what was planned, perhaps.
    let is_new = after.rack_cables.iter().any(|c| before.rack_cables.get(c.id.as_str()).is_none());
    for new in after.links.iter() {
        for id in [&new.source_id, &new.target_id] {
            assert!(!is_parked(after.devices.get(id.as_str()).unwrap()), "{said}: {} ends nowhere", new.id);
        }
        let old = before.links.get(new.id.as_str()).unwrap();
        let Some(own) = ends(old) else { continue };
        let waits = was.elsewhere.iter().chain(&was.moved).any(|(id, _)| *id == old.id);
        if old == new || waits || had.iter().any(|(a, b, _)| (a, b) == (&own.0, &own.1)) {
            continue;
        }
        // Only a new cable, a single plan or a port in common can explain a change of plan.
        let joins = |l: &&Link| l.touches(&old.source_id) && l.touches(&old.target_id);
        let is_only = before.links.iter().filter(joins).count() == 1;
        let now = ends(new).unwrap();
        let is_met = [&now.0, &now.1].iter().any(|p| **p == own.0 || **p == own.1);
        assert!(is_new || is_only || is_met, "{said}: nothing was behind {}", old.id);
        // Even then the plan cannot take a cable that already had a link.
        let (_, _, cables) = runs(after).into_iter().find(|(a, b, _)| (a, b) == (&now.0, &now.1)).unwrap();
        for (id, run) in was.cabled.iter().chain(&was.elsewhere).chain(&was.moved) {
            assert!(
                !run.cables.iter().any(|c| cables.contains(c.as_str())),
                "{said}: {} took a cable from {id}",
                old.id
            );
        }
    }
}

#[test]
fn links_go_along_to_devices_that_are_there_and_wait_for_others() {
    let rounds = std::env::var("ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(600);
    let (mut far, mut waited, mut came) = (0, 0, 0);
    for seed in 1..=rounds {
        let mut dice = Dice::new(seed);
        let mut doc = hall(&mut dice);
        for step in 0..12 {
            let before = doc.clone();
            change(&mut doc, &mut dice);
            keep_links(&before, &mut doc);
            let said = format!("seed {seed}, step {step}");
            check(&before, &doc, &said);
            check_far(&before, &doc, &said);
            far += before
                .links
                .iter()
                .filter(|l| {
                    let new = doc.links.get(l.id.as_str()).unwrap();
                    (&l.source_id, &l.target_id) != (&new.source_id, &new.target_id)
                })
                .count();
            waited += compare_with_diagram(&doc).elsewhere.len();
            if dice.roll(8) == 0 {
                let before = doc.clone();
                let plan = onto_diagram::plan(&doc);
                came += plan.moves.len();
                let new = plan.links.len() + plan.between.len();
                plan.apply(&mut doc);
                assert_eq!(doc.links.len(), before.links.len() + new, "{said}");
                assert_eq!(doc.rack_cables, before.rack_cables, "{said}");
                for old in before.links.iter() {
                    let now = doc.links.get(old.id.as_str()).unwrap();
                    assert_eq!((&old.name, &old.vlan), (&now.name, &now.vlan), "{said}");
                }
                break;
            }
            if doc.rack_cables.iter().count() < 9 {
                break;
            }
        }
    }
    eprintln!("{far} to another device, {waited} waited, {came} came along");
    assert!(far > 0 && waited > 0 && came > 0);
}

/// A file of 0.8.0, in which the cables went without their links: the first answer to every line is taken
/// until none is left, and no link and no cable is lost on the way.
#[test]
fn what_an_older_version_left_loses_nothing() {
    let (mut settled, mut stuck) = (0, 0);
    for seed in 1..1500 {
        let mut dice = Dice::new(seed);
        let mut doc = hall(&mut dice);
        for _ in 0..3 {
            change(&mut doc, &mut dice);
        }
        let first = doc.clone();
        onto_diagram::plan(&doc).apply(&mut doc);
        for _ in 0..60 {
            let next = lines(&doc, Scope::All)
                .into_iter()
                .find(|l| matches!(l.state, State::OtherPorts | State::OtherDevice) && !l.ways.is_empty());
            let Some(line) = next else { break };
            let was = doc.clone();
            line.ways[0].apply(&mut doc, "#000", LengthUnit::default()).unwrap();
            assert_eq!(doc.links.len(), was.links.len(), "seed {seed}: {line:?}");
            assert_eq!(doc.rack_cables, was.rack_cables, "seed {seed}: {line:?}");
            if doc == was {
                stuck += 1;
                break;
            }
            settled += 1;
        }
        let left = lines(&doc, Scope::All)
            .into_iter()
            .filter(|l| matches!(l.state, State::OtherPorts | State::OtherDevice))
            .count();
        assert_eq!(left, 0, "seed {seed}");
        for old in first.links.iter() {
            let now = doc.links.get(old.id.as_str()).unwrap();
            assert_eq!((&old.name, &old.vlan), (&now.name, &now.vlan), "seed {seed}");
        }
    }
    eprintln!("{settled} settled");
    assert!(settled > 0 && stuck == 0, "{settled} {stuck}");
}

fn draw(doc: &mut Document, id: &str, a: PortRef, b: PortRef, vlan: &str) {
    let layer = doc.layers.at(0).unwrap().id.clone();
    let label = |p: &PortRef| Some(p.iface_id.as_str().replace(p.device_id.as_str(), "Gi").replace('-', ""));
    doc.links.insert(Link {
        id: id.into(),
        name: Some(id.into()),
        vlan: Some(vlan.into()),
        source_interface: label(&a),
        target_interface: label(&b),
        source_iface_id: Some(a.iface_id),
        target_iface_id: Some(b.iface_id),
        ..Link::new(a.device_id, b.device_id, layer)
    });
}

/// "uplink" has a cable from the nas to the switch. "backup" is only planned, on ports of its own.
fn before_move(has_plan: bool) -> Document {
    let mut doc = hall(&mut Dice::new(1));
    doc.links.retain(|_| false);
    doc.rack_cables.retain(|_| false);
    draw(&mut doc, "uplink", port("nas", 1), port("two", 1), "20");
    if has_plan {
        draw(&mut doc, "backup", port("srv", 0), port("two", 5), "99");
    }
    doc.rack_cables
        .insert(RackCable { id: "c".into(), ..RackCable::new(port("nas", 1), port("two", 1), "#000") });
    doc
}

fn with_a_plan(has_plan: bool) -> (Document, Document) {
    let mut doc = before_move(has_plan);
    let before = doc.clone();
    move_all(&mut doc, &[("c".into(), Plug::A, port("srv", 2))], LengthUnit::default()).unwrap();
    keep_links(&before, &mut doc);
    (before, doc)
}

#[test]
fn a_link_goes_along_to_a_server_that_has_no_other() {
    let (_, doc) = with_a_plan(false);
    assert_eq!(ends(doc.links.get("uplink").unwrap()), Some((key(&port("srv", 2)), key(&port("two", 1)))));
}

#[test]
fn a_planned_link_does_not_take_the_cable_of_another() {
    let (before, doc) = with_a_plan(true);
    assert_eq!(doc.links.get("backup"), before.links.get("backup"));
    assert_eq!(ends(doc.links.get("uplink").unwrap()), Some((key(&port("srv", 2)), key(&port("two", 1)))));
    assert_eq!(check(&before, &doc, "move"), 1);
}

#[test]
fn the_move_and_its_link_undo_and_redo_together_even_through_a_panel() {
    for panel in [false, true] {
        let mut before = before_move(true);
        if panel {
            let front = port("pa", 0);
            let panel = before.devices.get("pa").unwrap();
            let rear = panel.interface(front.iface_id.as_str()).unwrap().through_to.clone().unwrap();
            before.rack_cables.update("c", |c| c.b_end = front);
            let rear = PortRef { device_id: "pa".into(), iface_id: rear };
            connect(&mut before, rear, port("two", 1), "#000", LengthUnit::default()).unwrap();
        }
        let mut editor = Editor::new(before.clone());
        assert!(editor.edit("Move cable", |doc| {
            move_all(doc, &[("c".into(), Plug::A, port("srv", 2))], LengthUnit::default()).unwrap();
            keep_links(&before, doc);
        }));
        let after = editor.document().clone();
        assert_eq!(after.links.get("backup"), before.links.get("backup"));
        assert_eq!(
            ends(after.links.get("uplink").unwrap()),
            Some((key(&port("srv", 2)), key(&port("two", 1))))
        );
        assert_eq!(check(&before, &after, "move"), 1);
        let found = compare_with_diagram(&after);
        assert_eq!(found.cabled[0].0.as_str(), "uplink");
        assert_eq!(found.not_cabled[0].0.as_str(), "backup");
        assert!(found.left_over.is_empty());
        assert!(editor.undo().is_some());
        assert_eq!(editor.document(), &before);
        assert!(editor.redo().is_some());
        assert_eq!(editor.document(), &after);
    }
}

#[test]
fn both_links_follow_their_cables_in_a_swap_beside_a_plan() {
    let mut doc = before_move(true);
    draw(&mut doc, "other", port("srv", 2), port("one", 3), "30");
    let unit = LengthUnit::default();
    connect(&mut doc, port("srv", 2), port("one", 3), "#000", unit).unwrap();
    let before = doc.clone();
    let moves = swap(&doc, "c", Plug::A, &port("srv", 2)).unwrap();
    move_all(&mut doc, &moves, unit).unwrap();
    assert_eq!(keep_links(&before, &mut doc), 2);
    assert_eq!(doc.links.get("backup"), before.links.get("backup"));
    assert_eq!(ends(doc.links.get("uplink").unwrap()), Some((key(&port("srv", 2)), key(&port("two", 1)))));
    assert_eq!(ends(doc.links.get("other").unwrap()), Some((key(&port("nas", 1)), key(&port("one", 3)))));
    assert_eq!(check(&before, &doc, "swap"), 2);
}

#[test]
fn a_link_goes_along_twice_past_two_plans() {
    let mut doc = before_move(true);
    draw(&mut doc, "spare", port("one", 0), port("two", 6), "98");
    for to in [port("one", 2), port("srv", 2)] {
        let before = doc.clone();
        move_all(&mut doc, &[("c".into(), Plug::A, to.clone())], LengthUnit::default()).unwrap();
        assert_eq!(keep_links(&before, &mut doc), 1);
        assert_eq!(doc.links.get("backup"), before.links.get("backup"));
        assert_eq!(doc.links.get("spare"), before.links.get("spare"));
        assert_eq!(ends(doc.links.get("uplink").unwrap()), Some((key(&to), key(&port("two", 1)))));
        assert_eq!(check(&before, &doc, "move again"), 1);
    }
}

#[test]
fn a_planned_link_can_take_a_new_cable_on_other_ports() {
    let mut doc = before_move(true);
    let before = doc.clone();
    connect(&mut doc, port("srv", 2), port("two", 3), "#000", LengthUnit::default()).unwrap();
    assert_eq!(keep_links(&before, &mut doc), 1);
    assert_eq!(doc.links.get("uplink"), before.links.get("uplink"));
    assert_eq!(ends(doc.links.get("backup").unwrap()), Some((key(&port("srv", 2)), key(&port("two", 3)))));
    assert_eq!(check(&before, &doc, "new cable"), 1);
    assert!(compare_with_diagram(&doc).matches());
}

#[test]
#[ignore = "A planned link with Any port takes another link's moved cable instead of letting it follow"]
fn a_planned_any_port_link_does_not_take_a_moved_cable() {
    for (source_port, target_port) in [(None::<&str>, None::<&str>), (None, Some("two-1"))] {
        let mut doc = before_move(true);
        doc.links.update("backup", |l| {
            l.source_iface_id = source_port.map(Into::into);
            l.target_iface_id = target_port.map(Into::into);
            (l.source_interface, l.target_interface) = (None, None);
        });
        let before = doc.clone();
        move_all(&mut doc, &[("c".into(), Plug::A, port("srv", 2))], LengthUnit::default()).unwrap();
        keep_links(&before, &mut doc);
        assert_eq!(doc.links.get("backup"), before.links.get("backup"));
        assert_eq!(
            ends(doc.links.get("uplink").unwrap()),
            Some((key(&port("srv", 2)), key(&port("two", 1))))
        );
    }
}
