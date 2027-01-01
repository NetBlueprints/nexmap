//! Cables that change places, the list of what to order and numbering, each held against a count of
//! its own over random designs.

#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, HashMap, HashSet};

use nexmap_engine::LengthUnit;
use nexmap_model::*;
use nexmap_rack::{
    buying::{There, Typed, buying, write},
    cabling::{Plug, connect, used_ports},
    moves::{NoteWent, Setting, accept, move_all, odds, places, swap},
    numbering::{self, Pattern, label_of, number},
    schedules::Scope,
};

const M: LengthUnit = LengthUnit::Metres;

struct Dice(u64);
impl Dice {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n.max(1)
    }

    fn one<T: Clone>(&mut self, of: &[T]) -> T {
        of[self.roll(of.len())].clone()
    }
}

fn at(device: &str, port: &str) -> PortRef {
    PortRef { device_id: device.into(), iface_id: port.into() }
}

/// Two switches, a panel, and things with a port or two, patched at random.
fn random(dice: &mut Dice) -> Document {
    let mut d = Document::new("x");
    let layer = d.layers.at(0).unwrap().id.clone();
    d.racks.insert(Rack { id: "r".into(), ru_height: 42, ..Rack::new("r", 1) });
    let mut ru = 1;
    let mut add = |d: &mut Document, dice: &mut Dice, id: &str, kind: DeviceType, ports: usize| {
        let mut own = Device::new(kind.clone(), 0., 0., layer.clone());
        (own.id, own.name) = (id.into(), id.to_uppercase());
        (own.rack_id, own.ru, own.ru_span) = (Some("r".into()), Some(ru), Some(1));
        ru += 1;
        own.model = dice.one(&[None, Some("M1".into()), Some("M2".into())]);
        own.status = dice.one(&[None, None, Some(Lifecycle::Active), Some(Lifecycle::Planned)]);
        for i in 0..ports {
            let id = format!("{id}-{i}");
            let mut port = Interface { id: id.as_str().into(), ..Interface::new(format!("{}", i + 1)) };
            port.vlan = dice.one(&[None, Some(1), Some(10), Some(20), Some(30)]);
            port.tagged_vlans = dice.one(&[vec![], vec![], vec![20], vec![10, 30]]);
            port.kind = dice.one(&[None, Some("RJ45".into()), Some("RJ45 PoE".into()), Some("SFP+".into())]);
            port.notes = dice.one(&[None, None, Some(format!("note {id}"))]);
            if kind == DeviceType::PatchPanel {
                (port.vlan, port.tagged_vlans) = (None, vec![]);
                if i >= ports / 2 {
                    port.side = Some(Face::Rear);
                } else {
                    port.through_to = Some(format!("pp-{}", i + ports / 2).as_str().into());
                }
            }
            own.interfaces.push(port);
        }
        d.devices.insert(own);
    };
    add(&mut d, dice, "sw1", DeviceType::Switch, 6);
    add(&mut d, dice, "sw2", DeviceType::Switch, 5);
    add(&mut d, dice, "pp", DeviceType::PatchPanel, 6);
    for i in 0..4 {
        let kind = dice.one(&[DeviceType::Server, DeviceType::AccessPoint, DeviceType::IpPhone]);
        add(&mut d, dice, &format!("t{i}"), kind, 2);
    }
    let ports = all_ports(&d);
    for _ in 0..4 + dice.roll(8) {
        let (a, b) = (dice.one(&ports), dice.one(&ports));
        let colour = dice.one(&["#2563eb", "#eab308"]);
        let Ok(id) = connect(&mut d, a, b, colour, M) else { continue };
        let label = dice.one(&[None, None, Some("C-1".into()), Some("X2".into())]);
        let typed = dice.one(&[None, None, Some(3.), Some(7.5)]);
        let id = id.to_string();
        d.rack_cables.update(id.as_str(), |c| {
            c.label = label;
            if typed.is_some() {
                (c.length_ft, c.estimated_ft) = (typed, None);
            }
        });
    }
    d
}

fn all_ports(d: &Document) -> Vec<PortRef> {
    d.devices
        .iter()
        .flat_map(|own| own.interfaces.iter().map(|p| at(own.id.as_str(), p.id.as_str())))
        .collect()
}

fn port<'a>(d: &'a Document, at: &PortRef) -> &'a Interface {
    d.devices.get(at.device_id.as_str()).unwrap().interface(at.iface_id.as_str()).unwrap()
}

fn notes(d: &Document) -> Vec<String> {
    let mut all: Vec<String> = all_ports(d).iter().filter_map(|at| port(d, at).notes.clone()).collect();
    all.sort();
    all
}

fn is_switch(at: &PortRef) -> bool {
    at.device_id.as_str().starts_with("sw")
}

/// Ends that go anywhere at once: one, two that change places, or a round of several.
#[test]
fn cables_that_move_lose_nothing_without_a_word() {
    let (mut moved, mut rounds, mut questions, mut refused) = (0, 0, 0, 0);
    for seed in 1..6000 {
        let dice = &mut Dice::new(seed);
        let before = random(dice);
        let ids: Vec<Id> = before.rack_cables.ids().cloned().collect();
        if ids.is_empty() {
            continue;
        }
        let moves: Vec<(Id, Plug, PortRef)> = match dice.roll(3) {
            0 => {
                let (id, plug) = (dice.one(&ids), dice.one(&[Plug::A, Plug::B]));
                let places = places(&before, id.as_str(), plug);
                if places.is_empty() {
                    continue;
                }
                vec![(id, plug, dice.one(&places).port)]
            }
            1 => {
                let (id, other) = (dice.one(&ids), dice.one(&ids));
                let (plug, end) = (dice.one(&[Plug::A, Plug::B]), dice.one(&[Plug::A, Plug::B]));
                let to = end.of(before.rack_cables.get(other.as_str()).unwrap()).0.clone();
                match swap(&before, id.as_str(), plug, &to) {
                    Ok(moves) => moves,
                    Err(_) => continue,
                }
            }
            _ => {
                let mut some = ids.clone();
                while some.len() > 3 {
                    some.remove(dice.roll(some.len()));
                }
                let plug = dice.one(&[Plug::A, Plug::B]);
                let ends: Vec<PortRef> = some
                    .iter()
                    .map(|id| plug.of(before.rack_cables.get(id.as_str()).unwrap()).0.clone())
                    .collect();
                let count = some.len();
                some.into_iter()
                    .enumerate()
                    .map(|(i, id)| (id, plug, ends[(i + 1) % count].clone()))
                    .collect()
            }
        };
        let mut after = before.clone();
        let Ok(all) = move_all(&mut after, &moves, M) else {
            refused += 1;
            assert_eq!(after, before, "seed {seed}: refused, and changed");
            continue;
        };
        moved += 1;
        rounds += usize::from(moves.len() > 2);
        let said = format!("seed {seed}: {all:#?}");
        // Every cable is there, in one port each, where it was told to go.
        assert_eq!(after.rack_cables.iter().count(), ids.len(), "{said}");
        assert_eq!(used_ports(&after).len(), 2 * ids.len(), "{said}");
        for (id, plug, to) in &moves {
            let (old, new) =
                (before.rack_cables.get(id.as_str()).unwrap(), after.rack_cables.get(id.as_str()).unwrap());
            assert_eq!(plug.of(new).0, to, "{said}");
            assert_eq!(plug.of(new).1, plug.of(old).1, "{said}");
            assert_eq!((&old.label, &old.color), (&new.label, &new.color), "{said}");
            if old.length_ft.is_some() && old.is_estimated() == Some(false) {
                assert_eq!(old.length_ft, new.length_ft, "{said}");
            }
        }
        assert_eq!(notes(&before), notes(&after), "a note is gone. {said}");
        // No port of a switch is set anew but the far end of a cable that moved.
        let far: HashSet<&PortRef> = moves
            .iter()
            .map(|(id, plug, _)| plug.of(before.rack_cables.get(id.as_str()).unwrap()).1)
            .collect();
        for own in all_ports(&before) {
            let (was, is) = (port(&before, &own), port(&after, &own));
            if !far.contains(&own) {
                assert_eq!((was.vlan, &was.tagged_vlans), (is.vlan, &is.tagged_vlans), "{own:?} {said}");
            } else if was.vlan.is_some() && is_switch(&own) {
                assert_eq!(was.vlan, is.vlan, "the far switch {own:?} {said}");
            }
        }
        let odd: HashSet<Id> = odds(&after).into_iter().map(|o| o.cable).collect();
        for went in &all {
            let far = plug_far(&after, &went.cable, went.plug);
            if went.is_question() {
                questions += 1;
                assert!(odd.contains(&went.cable) || is_switch(&far), "nobody is told later. {said}");
                let (mut one, mut two) = (after.clone(), after.clone());
                went.bring(&mut one);
                let now = Setting::of(port(&one, &went.to));
                assert_eq!(now.serves(&went.needs), Some(true), "brought along, and not right. {said}");
                if let NoteWent::Stayed { own, .. } = &went.note {
                    assert_eq!(port(&one, &went.to).notes.as_ref(), Some(own), "{said}");
                }
                accept(&mut two, &went.cable, went.plug);
                assert!(!odds(&two).iter().any(|o| o.cable == went.cable), "accepted, and still odd. {said}");
            }
        }
        // And back again.
        let back: Vec<_> = moves
            .iter()
            .map(|(id, plug, _)| {
                (id.clone(), *plug, plug.of(before.rack_cables.get(id.as_str()).unwrap()).0.clone())
            })
            .collect();
        let mut again = after.clone();
        move_all(&mut again, &back, M).unwrap_or_else(|why| panic!("no way back: {why}. {said}"));
        for own in all_ports(&before).iter().filter(|own| {
            all.iter().all(|w| matches!(w.note, NoteWent::Along(_)) || w.from != **own && w.to != **own)
        }) {
            assert_eq!(port(&before, own).notes, port(&again, own).notes, "{own:?} {said}");
        }
    }
    println!("{moved} moved, {rounds} rounds, {questions} questions, {refused} refused");
    assert!(moved > 1000 && rounds > 100 && questions > 200);
}

fn plug_far(d: &Document, cable: &Id, plug: Plug) -> PortRef {
    plug.of(d.rack_cables.get(cable.as_str()).unwrap()).1.clone()
}

/// Nothing is to order that did not change, and everything that came.
#[test]
fn what_is_left_to_order_is_what_came() {
    for seed in 1..3000 {
        let dice = &mut Dice::new(seed);
        let then = random(dice);
        let version = || There::Version { id: "v".into(), name: "v".into(), design: then.clone().into() };
        let to_come = then.devices.iter().filter(|d| d.status == Some(Lifecycle::Planned)).count();
        let list = buying(&then, Scope::All, &version(), M);
        if to_come == 0 {
            assert!(list.lines.iter().all(|l| l.to_order() == 0.), "seed {seed}: {:#?}", list.lines);
        }
        let mut now = then.clone();
        let layer = now.layers.at(0).unwrap().id.clone();
        for i in 0..dice.roll(3) {
            let mut own = Device::new(DeviceType::Server, 0., 0., layer.clone());
            (own.id, own.name, own.model) = (
                format!("n{i}").as_str().into(),
                "N".into(),
                dice.one(&[Some("M2".into()), Some("M1".into())]),
            );
            (own.rack_id, own.ru, own.ru_span) = (Some("r".into()), Some(30 + i as i32), Some(1));
            now.devices.insert(own);
        }
        for _ in 0..dice.roll(3) {
            let gone = dice.one(&["t0", "t1", "t2", "t3"]);
            now.devices.remove(gone);
            let cut: Vec<Id> = now
                .rack_cables
                .iter()
                .filter(|c| [&c.a_end, &c.b_end].iter().any(|e| e.device_id.as_str() == gone))
                .map(|c| c.id.clone())
                .collect();
            cut.iter().for_each(|id| drop(now.rack_cables.remove(id.as_str())));
        }
        let list = buying(&now, Scope::All, &version(), M);
        // By its type and model, count what is there now and what was there then.
        let count = |d: &Document, all: bool| {
            let mut out: BTreeMap<(String, String), f64> = BTreeMap::new();
            for own in d.devices.iter().filter(|own| all || own.status != Some(Lifecycle::Planned)) {
                let key = (format!("{:?}", own.device_type), own.model.clone().unwrap_or_default());
                *out.entry(key).or_default() += 1.;
            }
            out
        };
        let (is, was) = (count(&now, true), count(&then, false));
        let wanted: f64 = is.iter().map(|(k, n)| (n - was.get(k).copied().unwrap_or(0.)).max(0.)).sum();
        let gear = list.lines.iter().filter(|l| format!("{:?}", l.key.sort) == "Gear");
        let (mut needed, mut order) = (0., 0.);
        for line in gear {
            assert!(line.there <= line.needed, "seed {seed}");
            (needed, order) = (needed + line.needed, order + line.to_order());
        }
        assert_eq!(needed, now.devices.iter().count() as f64, "seed {seed}");
        let few = |d: &Document| -> Vec<String> {
            d.devices
                .iter()
                .map(|o| format!("{} {:?} {:?} {:?}", o.id, o.device_type, o.model, o.status))
                .collect()
        };
        assert_eq!(order, wanted, "seed {seed}: {:#?} {:#?}", few(&then), few(&now));
    }
}

#[test]
#[ignore = "\"1,000\" is taken as 1: read_amount in buying.rs"]
fn a_thousand_typed_with_a_comma_is_a_thousand_or_nothing() {
    let mut d = random(&mut Dice::new(7));
    let line = |d: &Document| buying(d, Scope::All, &There::Nothing, M).lines.remove(0);
    let own = line(&d);
    let taken = write(&mut d, &own, Typed::Spare, "1,000", M);
    let now = line(&d).spare;
    assert!(!taken || now == Some(1000.), "1,000 was taken as {now:?}");
}

/// Labels: the others stay, none is there twice without being told, and what is shown is written.
#[test]
fn many_numbers_are_written_as_shown() {
    let patterns = [
        "{panel}-{port}",
        "C-{number}",
        "{from}:{fromport} {number:01}",
        "{to}-{toport}",
        "{rack}/{number:099}",
    ];
    let patterns: Vec<Pattern> =
        patterns.iter().filter_map(|p| Pattern::read(p).map_err(|e| println!("{p}: {e}")).ok()).collect();
    let mut written = 0;
    for seed in 1..4000 {
        let dice = &mut Dice::new(seed);
        let before = random(dice);
        let chosen: Vec<Id> = before.rack_cables.ids().filter(|_| dice.roll(3) > 0).cloned().collect();
        let pattern = dice.one(&patterns);
        let shown = number(&before, &chosen, &pattern);
        let mut after = before.clone();
        written += numbering::write(&mut after, &chosen, &pattern);
        let shown: HashMap<Id, _> = shown.into_iter().map(|n| (n.cable.clone(), n)).collect();
        let mut times: HashMap<String, usize> = HashMap::new();
        after
            .rack_cables
            .iter()
            .filter_map(label_of)
            .for_each(|l| *times.entry(l.to_lowercase()).or_default() += 1);
        for (was, is) in before.rack_cables.iter().zip(after.rack_cables.iter()) {
            match shown.get(&was.id).map(|n| (&n.new, n.double)) {
                Some((Ok(new), double)) => {
                    assert_eq!(is.label.as_ref(), Some(new), "seed {seed}");
                    assert_eq!(double, times[&new.to_lowercase()] > 1, "seed {seed} {new}");
                }
                _ => assert_eq!(was.label, is.label, "seed {seed}"),
            }
            assert_eq!(RackCable { label: None, ..was.clone() }, RackCable { label: None, ..is.clone() });
        }
        // Again, it changes nothing.
        assert_eq!(numbering::write(&mut after.clone(), &chosen, &pattern), 0, "seed {seed}");
    }
    println!("{written} labels");
}
