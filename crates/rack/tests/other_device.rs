//! A cable that goes to another device, and its link on the diagram: one run of cable, one link, whether
//! the other device is on the diagram already or waits beside it, and no link of another cable touched.

#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet};

use nexmap_engine::LengthUnit;
use nexmap_model::{Device, DeviceType, Document, Id, Interface, Link, PortRef, Rack, RackCable};
use nexmap_rack::{
    cabling::{Plug, connect},
    gear::{PARKED, is_parked},
    moves::{move_all, swap},
    onto_diagram,
    reconcile::{Settle, State, keep_links, lines},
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

const UNIT: LengthUnit = LengthUnit::Metres;

fn at(device: &str, n: usize) -> PortRef {
    PortRef { device_id: device.into(), iface_id: format!("{device}-{n}").into() }
}

fn rear(doc: &Document, panel: &str, n: usize) -> PortRef {
    let front = doc.devices.get(panel).unwrap().interface(&format!("{panel}-{n}")).unwrap();
    PortRef { device_id: panel.into(), iface_id: front.through_to.clone().unwrap() }
}

/// Two switches that are drawn, two that wait, servers, an access point and phones in no rack, a pair of
/// panels and some wall outlets. What is cabled is drawn, port for port.
fn house(outlets_drawn: bool) -> Document {
    let mut doc = Document::new("House");
    let layer = doc.layers.at(0).unwrap().id.clone();
    doc.racks.insert(Rack { id: "r1".into(), ..Rack::new("R1", 42) });
    let gear = [
        ("one", DeviceType::Switch, 16, 1),
        ("two", DeviceType::Switch, 16, 2),
        ("new", DeviceType::Switch, 16, 3),
        ("odd", DeviceType::Switch, 16, 4),
        ("srv", DeviceType::Server, 4, 6),
        ("nas", DeviceType::Server, 4, 8),
        ("ap", DeviceType::AccessPoint, 1, 0),
        ("tel", DeviceType::IpPhone, 1, 0),
        ("cam", DeviceType::Camera, 1, 0),
        ("pa", DeviceType::PatchPanel, 8, 10),
        ("pb", DeviceType::PatchPanel, 8, 11),
        ("out", DeviceType::from("wall-outlet"), 2, 0),
    ];
    for (i, (id, kind, count, ru)) in gear.into_iter().enumerate() {
        let port = |i| Interface { id: format!("{id}-{i}").into(), ..Interface::new(format!("Gi{i}")) };
        let waits = matches!(id, "new" | "odd" | "pa" | "pb") || id == "out" && !outlets_drawn;
        let place = if waits { PARKED } else { 200. * i as f64 };
        let mut device = Device {
            id: id.into(),
            name: id.into(),
            interfaces: (0..count).map(port).collect(),
            rack_id: (ru > 0).then(|| "r1".into()),
            ru: (ru > 0).then_some(ru),
            ru_span: Some(1),
            ..Device::new(kind, place, place, layer.clone())
        };
        if matches!(id, "pa" | "pb" | "out") {
            wire_panel(&mut device);
        }
        doc.devices.insert(device);
    }
    let mut cables: Vec<(PortRef, PortRef)> =
        (0..8).map(|n| (rear(&doc, "pa", n), rear(&doc, "pb", n))).collect();
    let mut joined: Vec<(PortRef, PortRef)> = Vec::new();
    // Three between the switches, one of them through the panels.
    for n in 0..2 {
        cables.push((at("one", n), at("two", n)));
        joined.push((at("one", n), at("two", n)));
    }
    for (n, (a, b)) in [
        (at("one", 2), at("two", 2)),
        (at("one", 3), at("srv", 0)),
        (at("two", 3), at("srv", 1)),
        (at("one", 4), at("ap", 0)),
    ]
    .into_iter()
    .enumerate()
    {
        cables.push((a.clone(), at("pa", n)));
        cables.push((at("pb", n), b.clone()));
        joined.push((a, b));
    }
    for (a, b) in [(at("one", 5), at("nas", 0)), (at("nas", 1), at("two", 5)), (at("one", 6), at("cam", 0))] {
        cables.push((a.clone(), b.clone()));
        joined.push((a, b));
    }
    cables.push((at("one", 7), rear(&doc, "out", 0)));
    cables.push((at("out", 0), at("tel", 0)));
    if outlets_drawn {
        joined.push((at("one", 7), at("out", 0)));
        joined.push((at("tel", 0), at("out", 0)));
    } else {
        joined.push((at("one", 7), at("tel", 0)));
    }
    // An outlet that nothing is plugged into is on the diagram as well, if outlets are.
    cables.push((at("one", 8), rear(&doc, "out", 1)));
    if outlets_drawn {
        joined.push((at("one", 8), at("out", 1)));
    }
    for (i, (a, b)) in cables.into_iter().enumerate() {
        doc.rack_cables.insert(RackCable { id: format!("c{i:02}").into(), ..RackCable::new(a, b, "#000") });
    }
    for (i, (a, b)) in joined.into_iter().enumerate() {
        let name = |at: &PortRef| {
            let device = doc.devices.get(at.device_id.as_str()).unwrap();
            device.interface(at.iface_id.as_str()).map(|p| p.name.clone())
        };
        doc.links.insert(Link {
            id: format!("l{i:02}").into(),
            name: Some(format!("line {i}")),
            vlan: Some((i + 10).to_string()),
            source_interface: name(&a),
            target_interface: name(&b),
            source_iface_id: Some(a.iface_id),
            target_iface_id: Some(b.iface_id),
            ..Link::new(a.device_id, b.device_id, layer.clone())
        });
    }
    doc
}

type Port = (String, String);

/// Every line there should be: each run from device to device, or in two parts where an outlet on the
/// diagram is between them. Followed here by hand, by nothing of the app.
fn wanted(doc: &Document) -> BTreeMap<(Port, Port), BTreeSet<String>> {
    let key = |p: &PortRef| (p.device_id.to_string(), p.iface_id.to_string());
    let mut to: BTreeMap<Port, (String, Port)> = BTreeMap::new();
    for c in doc.rack_cables.iter() {
        to.insert(key(&c.a_end), (c.id.to_string(), key(&c.b_end)));
        to.insert(key(&c.b_end), (c.id.to_string(), key(&c.a_end)));
    }
    let is_panel = |p: &Port| matches!(p.0.as_str(), "pa" | "pb" | "out");
    let is_drawn = |p: &Port| !is_parked(doc.devices.get(&p.0).unwrap());
    let mut out = BTreeMap::new();
    for start in to.keys().filter(|p| !is_panel(p)) {
        let (mut here, mut cables, mut outlet) = (start.clone(), BTreeSet::new(), None);
        let end = loop {
            let Some((id, far)) = to.get(&here) else { break None };
            cables.insert(id.clone());
            if !is_panel(far) {
                break Some(far.clone());
            }
            let device = doc.devices.get(&far.0).unwrap();
            let across = device.interface(&far.1).unwrap().through_to.clone().unwrap();
            let across = (far.0.clone(), across.to_string());
            if far.0 == "out" && is_drawn(far) {
                // The link names the port in the room.
                let front = if far.1.starts_with("out-") { far } else { &across };
                outlet = Some((front.clone(), cables.clone()));
            }
            here = across;
        };
        let (far, cables) = match (outlet, end) {
            (Some(part), _) => part,
            (None, Some(far)) => (far, cables),
            (None, None) => continue,
        };
        let pair = if *start < far { (start.clone(), far) } else { (far, start.clone()) };
        out.insert(pair, cables);
    }
    out
}

fn ends(link: &Link) -> (Port, Port) {
    let a = (link.source_id.to_string(), link.source_iface_id.as_ref().unwrap().to_string());
    let b = (link.target_id.to_string(), link.target_iface_id.as_ref().unwrap().to_string());
    if a < b { (a, b) } else { (b, a) }
}

/// Every run between drawn devices has one link and no other, and every link that is left over waits for a
/// device that is not on the diagram.
fn check(doc: &Document, said: &str) {
    let all = wanted(doc);
    let waits = |p: &Port| is_parked(doc.devices.get(&p.0).unwrap());
    let drawn: BTreeSet<_> = all.keys().filter(|(a, b)| !waits(a) && !waits(b)).cloned().collect();
    let mut has: BTreeMap<(Port, Port), Vec<String>> = BTreeMap::new();
    for link in doc.links.iter() {
        has.entry(ends(link)).or_default().push(link.id.to_string());
        for (device, port, label) in [
            (&link.source_id, &link.source_iface_id, &link.source_interface),
            (&link.target_id, &link.target_iface_id, &link.target_interface),
        ] {
            let device = doc.devices.get(device.as_str()).unwrap();
            let port = device.interface(port.as_ref().unwrap().as_str()).expect(said);
            assert_eq!(label.as_ref(), Some(&port.name), "{said}");
        }
    }
    for pair in &drawn {
        assert_eq!(has.get(pair).map(Vec::len), Some(1), "{said}: {pair:?} in {has:#?}");
    }
    assert_eq!(doc.links.len(), all.len(), "{said}: a link too many or too few");
    let waiting = all.len() - drawn.len();
    let found = compare_with_diagram(doc);
    assert!(found.not_drawn.len() <= all.len() && found.left_over.is_empty(), "{said}: {found:#?}");
    assert_eq!(found.elsewhere.len(), waiting, "{said}: {:#?}", found.elsewhere);
    let open = lines(doc, Scope::All).iter().filter(|l| l.state.is_open()).count();
    assert!(open >= waiting, "{said}: nobody is told");
}

fn change(doc: &mut Document, dice: &mut Dice) -> String {
    let movable: Vec<(Id, Plug)> = doc
        .rack_cables
        .iter()
        .flat_map(|c| [(c.id.clone(), Plug::A), (c.id.clone(), Plug::B)])
        .filter(|(id, plug)| {
            let end = plug.of(doc.rack_cables.get(id.as_str()).unwrap()).0;
            // What is behind a panel or in the wall stays there.
            !matches!(end.device_id.as_str(), "pa" | "pb" | "out")
                || end.iface_id.as_str().starts_with(end.device_id.as_str())
        })
        .filter(|(id, _)| {
            let c = doc.rack_cables.get(id.as_str()).unwrap();
            let is_rear = |p: &PortRef| {
                matches!(p.device_id.as_str(), "pa" | "pb")
                    && !p.iface_id.as_str().starts_with(p.device_id.as_str())
            };
            !is_rear(&c.a_end) && !is_rear(&c.b_end)
        })
        .collect();
    let (id, plug) = movable[dice.roll(movable.len())].clone();
    let own = plug.of(doc.rack_cables.get(id.as_str()).unwrap()).0.clone();
    let used: BTreeSet<(String, String)> = doc
        .rack_cables
        .iter()
        .flat_map(|c| [&c.a_end, &c.b_end])
        .map(|p| (p.device_id.to_string(), p.iface_id.to_string()))
        .collect();
    let is_switch = |id: &str| matches!(id, "one" | "two" | "new" | "odd");
    if dice.roll(3) > 0 && is_switch(own.device_id.as_str()) {
        let to = loop {
            let to = at(["one", "two", "new", "odd"][dice.roll(4)], dice.roll(16));
            if !used.contains(&(to.device_id.to_string(), to.iface_id.to_string())) {
                break to;
            }
        };
        let said = format!("{id} from {own:?} to {to:?}");
        if dice.roll(4) == 0 {
            // Taken out, and a new one put in, in one step.
            let old = doc.rack_cables.remove(id.as_str()).unwrap();
            let _ = connect(doc, to, plug.of(&old).1.clone(), "#000", UNIT);
        } else {
            let _ = move_all(doc, &[(id, plug, to)], UNIT);
        }
        return said;
    }
    let (other, end) = movable[dice.roll(movable.len())].clone();
    let goal = end.of(doc.rack_cables.get(other.as_str()).unwrap()).0.clone();
    if let Ok(moves) = swap(doc, id.as_str(), plug, &goal) {
        move_all(doc, &moves, UNIT).unwrap();
    }
    format!("{id} at {own:?} changes places with {other} at {goal:?}")
}

/// Whether every line there was is a line still, if at other devices: nothing ends where it began, and
/// nothing joins two that are both not on the diagram, of which the diagram can know nothing.
fn is_whole(doc: &Document, count: usize) -> bool {
    let all = wanted(doc);
    let waits = |p: &Port| is_parked(doc.devices.get(&p.0).unwrap());
    all.len() == count && all.keys().all(|(a, b)| a.0 != b.0 && !(waits(a) && waits(b)))
}

#[test]
fn one_run_of_cable_has_one_link_wherever_it_goes() {
    let rounds = std::env::var("ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(600);
    let (mut waited, mut went) = (0, 0);
    for seed in 1..=rounds {
        let mut dice = Dice::new(seed);
        let mut doc = house(seed % 2 == 0);
        let count = doc.links.len();
        check(&doc, "at first");
        for step in 0..12 {
            let before = doc.clone();
            let mut said = change(&mut doc, &mut dice);
            if doc.rack_cables == before.rack_cables || !is_whole(&doc, count) {
                doc = before;
                continue;
            }
            keep_links(&before, &mut doc);
            said = format!("seed {seed}, step {step}: {said}");
            check(&doc, &said);
            // Nothing of a link is lost, and one whose cable was not touched is as it was.
            let (was, now) = (wanted(&before), wanted(&doc));
            for old in before.links.iter() {
                let new = doc.links.get(old.id.as_str()).unwrap();
                assert_eq!((&old.name, &old.vlan), (&new.name, &new.vlan), "{said}");
                let pair = ends(old);
                if was.contains_key(&pair) && was.get(&pair) == now.get(&pair) {
                    assert_eq!(old, new, "{said}");
                }
                went += usize::from((&old.source_id, &old.target_id) != (&new.source_id, &new.target_id));
            }
            if dice.roll(4) == 0 {
                // The switches that wait come onto the diagram, or one of them does.
                let plan = match dice.roll(2) {
                    0 => onto_diagram::plan(&doc),
                    _ => onto_diagram::plan_these(&doc, &std::iter::once("new".into()).collect()),
                };
                waited += plan.moves.len();
                assert!(
                    plan.links.is_empty() && plan.between.is_empty(),
                    "{said}: a second one, {:?} {:?} {:?}",
                    plan.links,
                    plan.between,
                    plan.moves
                );
                plan.apply(&mut doc);
                check(&doc, &format!("{said}, and added"));
            }
        }
        // A link that waited goes along when its cable comes back to gear that is drawn.
        onto_diagram::plan(&doc).apply(&mut doc);
        check(&doc, &format!("seed {seed}, at the end"));
        assert!(compare_with_diagram(&doc).matches(), "seed {seed}");
    }
    assert!(went as u64 > rounds && waited as u64 > rounds / 2, "{went} {waited}");
}

fn taken_to(doc: &mut Document, moves: &[(&str, Plug, PortRef)]) {
    let moves: Vec<_> = moves.iter().map(|(id, plug, to)| (Id::from(*id), *plug, to.clone())).collect();
    move_all(doc, &moves, UNIT).unwrap();
}

/// The cable of the link "line 0", and the end of it that is in the first switch.
fn first(doc: &Document) -> (String, Plug) {
    let cable = doc.rack_cables.iter().find(|c| c.a_end == at("one", 0)).unwrap();
    (cable.id.to_string(), Plug::A)
}

#[test]
fn a_link_waits_for_a_switch_that_is_not_on_the_diagram() {
    let mut doc = house(false);
    let before = doc.clone();
    let (cable, plug) = first(&doc);
    taken_to(&mut doc, &[(&cable, plug, at("new", 4))]);
    assert_eq!(keep_links(&before, &mut doc), 0);
    assert_eq!(doc.links, before.links);
    let all = lines(&doc, Scope::All);
    let line = all.iter().find(|l| l.state == State::OtherDevice).unwrap();
    assert_eq!(
        line.detail,
        "The cable in two Gi0 goes to new Gi4. new is not on the diagram yet. When you add it, this link goes along."
    );
    assert!(matches!(line.ways[..], [Settle::RemoveLink(_)]));
    let plan = onto_diagram::plan(&doc);
    assert_eq!((plan.links.len(), plan.between.len(), plan.moves.len()), (0, 0, 1));
    let came = plan.apply(&mut doc);
    assert_eq!(plan.summary(came), "Added 2 devices and moved 1 connection.");
    assert_eq!(doc.links.len(), before.links.len());
    let link = doc.links.get("l00").unwrap();
    assert_eq!((link.source_id.as_str(), link.source_interface.as_deref()), ("new", Some("Gi4")));
    assert_eq!((link.target_id.as_str(), link.target_interface.as_deref()), ("two", Some("Gi0")));
    assert_eq!(link.vlan.as_deref(), Some("10"));
}

/// A file of 0.8.0: the cable went to another switch, its link stayed, and somebody had a second one
/// drawn for it. Nothing says that all agree until one of them is gone.
#[test]
fn a_second_link_for_one_cable_is_listed_and_can_be_joined() {
    for end in ["srv", "cam"] {
        let mut doc = house(false);
        let (from, far) =
            if end == "srv" { (at("one", 3), at("srv", 0)) } else { (at("one", 6), at("cam", 0)) };
        let cable = doc.rack_cables.iter().find(|c| c.a_end == from).unwrap().id.to_string();
        taken_to(&mut doc, &[(&cable, Plug::A, at("two", 9))]);
        // The old link stands for the cable still, and would only have to go along.
        let found = compare_with_diagram(&doc);
        assert_eq!((found.elsewhere.len(), found.not_drawn.len()), (1, 0), "{end}");
        let old = found.elsewhere[0].0.clone();
        let layer = doc.layers.at(0).unwrap().id.clone();
        doc.links.insert(Link {
            id: "second".into(),
            source_iface_id: Some(at("two", 9).iface_id),
            target_iface_id: Some(far.iface_id.clone()),
            ..Link::new("two".into(), far.device_id.clone(), layer)
        });
        let count = doc.links.len();
        let all = lines(&doc, Scope::All);
        let open: Vec<_> = all.iter().filter(|l| l.state.is_open() && l.link.is_some()).collect();
        let [line] = open[..] else { panic!("{end}: {open:#?}") };
        assert_eq!((line.state, line.link.as_ref()), (State::PortInUse, Some(&old)), "{end}");
        let [Settle::RemoveLink(_), join @ Settle::Join { .. }] = &line.ways[..] else { panic!("{line:?}") };
        let words = doc.links.get(old.as_str()).unwrap().vlan.clone();
        for way in [&line.ways[0], join] {
            let mut doc = doc.clone();
            way.apply(&mut doc, "#000", UNIT).unwrap();
            assert_eq!(doc.links.len(), count - 1, "{end}");
            assert!(compare_with_diagram(&doc).matches(), "{end}");
            let second = doc.links.get("second").unwrap();
            let joined = matches!(way, Settle::Join { .. });
            assert_eq!(second.vlan, words.clone().filter(|_| joined), "{end}");
        }
    }
}

/// What somebody has drawn for later names other ports, and no cable was ever behind it.
#[test]
fn a_planned_link_stays_where_it_is() {
    let mut doc = house(false);
    let layer = doc.layers.at(0).unwrap().id.clone();
    for (id, a, b) in [("p1", at("one", 12), at("srv", 3)), ("p2", at("one", 13), at("srv", 2))] {
        doc.links.insert(Link {
            id: id.into(),
            source_iface_id: Some(a.iface_id),
            target_iface_id: Some(b.iface_id),
            ..Link::new(a.device_id, b.device_id, layer.clone())
        });
    }
    let before = doc.clone();
    let cable = doc.rack_cables.iter().find(|c| c.a_end == at("one", 3)).unwrap().id.to_string();
    taken_to(&mut doc, &[(&cable, Plug::A, at("two", 9))]);
    assert_eq!(keep_links(&before, &mut doc), 1);
    for id in ["p1", "p2"] {
        assert_eq!(doc.links.get(id), before.links.get(id));
    }
    let found = compare_with_diagram(&doc);
    assert_eq!((found.not_cabled.len(), found.elsewhere.len(), found.left_over.len()), (2, 0, 0));
}
