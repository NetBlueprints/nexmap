//! Lengths of many cables estimated anew: what the window shows is what is written, and nothing else.

#![allow(clippy::unwrap_used)]

use std::collections::HashMap;

use nexmap_engine::LengthUnit;
use nexmap_model::*;
use nexmap_rack::cabling::{connect, estimate_anew, estimates};

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % sides.max(1)
    }
}

/// Two rooms with two racks each, one device in none, cables between all of them.
fn rooms(dice: &mut Dice, unit: LengthUnit) -> Document {
    let mut d = Document::new("Site");
    let layer = d.layers.at(0).unwrap().id.clone();
    for room in ["west", "east"] {
        d.locations.insert(Location { id: room.into(), ..Location::new(room, LocationKind::Room) });
    }
    for n in 0..4 {
        let room = if n < 2 { "west" } else { "east" };
        let own =
            Rack { id: format!("r{n}").into(), location_id: Some(room.into()), ..Rack::new("Rack", 42) };
        d.racks.insert(own);
    }
    for n in 0..9 {
        let id = format!("d{n}");
        let port = |i| Interface { id: format!("d{n}-{i}").into(), ..Interface::new(format!("{i}")) };
        let is_in = n < 8;
        d.devices.insert(Device {
            id: id.as_str().into(),
            name: id,
            interfaces: (0..6).map(port).collect(),
            rack_id: is_in.then(|| format!("r{}", n % 4).into()),
            ru: is_in.then(|| 1 + dice.roll(40) as i32),
            ru_span: Some(1),
            ..Device::new(DeviceType::Switch, 0., 0., layer.clone())
        });
    }
    let mut free: Vec<(usize, usize)> = (0..9).flat_map(|n| (0..6).map(move |i| (n, i))).collect();
    for n in 0..16 {
        let mut end = || {
            let (n, i) = free.remove(dice.roll(free.len()));
            PortRef { device_id: format!("d{n}").into(), iface_id: format!("d{n}-{i}").into() }
        };
        let (a, b) = (end(), end());
        let Ok(id) = connect(&mut d, a, b, "#000", unit) else { continue };
        let pick = dice.roll(4);
        d.rack_cables.update(id.as_str(), |c| {
            c.label = Some(format!("C-{n}"));
            c.notes = Some("by the door".into());
            match pick {
                0 => c.give_length(Some(2. + n as f64)),
                1 => c.estimate(None),
                _ => {}
            }
        });
    }
    // Some gear has moved since.
    for n in 0..3 {
        let ru = 1 + dice.roll(40) as i32;
        d.devices.update(&format!("d{n}"), |x| x.ru = Some(ru));
    }
    d
}

#[test]
fn what_is_shown_is_written_and_all_else_stays() {
    let (mut written, mut typed, mut between) = (0, 0, 0);
    for seed in 1..1500_u64 {
        let dice = &mut Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let unit = LengthUnit::ALL[dice.roll(2)];
        let before = rooms(dice, unit);
        let chosen: Vec<Id> = before.rack_cables.ids().filter(|_| dice.roll(3) > 0).cloned().collect();
        let shown: HashMap<Id, _> =
            estimates(&before, &chosen, unit).into_iter().map(|e| (e.cable.clone(), e)).collect();
        assert_eq!(shown.len(), chosen.len());
        // What the window ticks by itself: nothing that somebody may have typed.
        let on: Vec<Id> = chosen.iter().filter(|id| shown[*id].typed == Some(false)).cloned().collect();
        for (id, own) in &shown {
            let cable = before.rack_cables.get(id.as_str()).unwrap();
            if cable.length_ft.is_some() && cable.is_estimated() == Some(false) {
                typed += 1;
                assert_eq!(own.typed, Some(true), "seed {seed}");
            }
            let room = |at: &PortRef| {
                let rack = before.devices.get(at.device_id.as_str())?.rack_id.clone()?;
                before.racks.get(rack.as_str())?.location_id.clone()
            };
            let (a, b) = (room(&cable.a_end), room(&cable.b_end));
            let can_tell = a.is_some() && a == b;
            between += usize::from(!can_tell);
            assert_eq!(own.new.is_some(), can_tell, "seed {seed}: {a:?} {b:?}");
        }
        let mut after = before.clone();
        let count = estimate_anew(&mut after, &on, unit);
        let mut changed = 0;
        for old in before.rack_cables.iter() {
            let new = after.rack_cables.get(old.id.as_str()).unwrap();
            let wanted = on.contains(&old.id).then(|| shown[&old.id].new).flatten().or(old.length_ft);
            assert_eq!(new.length_ft, wanted, "seed {seed}");
            changed += usize::from(new.length_ft != old.length_ft);
            let rest = |c: &RackCable| RackCable {
                length_ft: None,
                estimated_ft: None,
                given_ft: None,
                ..c.clone()
            };
            assert_eq!(rest(new), rest(old));
        }
        assert_eq!((count, &after.devices), (changed, &before.devices), "seed {seed}");
        assert_eq!(estimate_anew(&mut after, &on, unit), 0, "seed {seed}: a second time");
        written += changed;
    }
    assert!(written > 1000 && typed > 1000 && between > 1000, "{written} {typed} {between}");
}
