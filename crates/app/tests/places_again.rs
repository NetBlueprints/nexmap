//! The list of devices that NexMap writes, read again: no device goes to a place that the list does not
//! say, and one that is not put there is named.

#![allow(clippy::unwrap_used)]

use nexmap_app::transfer::{Choices, Kind, make_as};
use nexmap_model::*;
use nexmap_plan::places::{Located, path};

struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % n
    }
}

/// Rooms on floors, some of them drawn, with gear on the floors and in racks there. Every name of a
/// place or a rack begins with "Quokka", and nothing else does.
fn drawn(dice: &mut Dice, twice: bool) -> Document {
    let mut doc = Document::new("Plan");
    let layer = doc.layers.at(0).unwrap().id.clone();
    let name = |what: &str, n: usize| format!("{what}{}", if twice { n % 2 } else { n });
    let mut places: Vec<Id> = Vec::new();
    let mut plans: Vec<(Id, Vec<Id>)> = Vec::new();
    for f in 0..1 + dice.roll(2) {
        let site = Location::new(name("site", f), LocationKind::Site);
        let floor = Location {
            parent_id: Some(site.id.clone()),
            ..Location::new(name("floor", f), LocationKind::Floor)
        };
        let plan = FloorPlan::new((dice.roll(5) > 0).then(|| floor.id.clone()), 90., 50.);
        for r in 0..3 {
            let room = Location {
                parent_id: Some(floor.id.clone()),
                code: Some(name("code", r)),
                notes: Some(name("note", r)),
                ..Location::new(name("room", 10 * f + r), LocationKind::Room)
            };
            if dice.roll(4) > 0 {
                let x = 30. * r as f64;
                let corners = [(x, 0.), (x + 30., 0.), (x + 30., 50.), (x, 50.)].map(|(x, y)| Point { x, y });
                let of = (dice.roll(6) > 0).then(|| room.id.clone());
                doc.room_outlines.insert(RoomOutline::new(plan.id.clone(), of, corners.into()));
            }
            places.push(room.id.clone());
            doc.locations.insert(room);
        }
        places.extend([site.id.clone(), floor.id.clone()]);
        doc.locations.extend([site, floor]);
        plans.push((plan.id.clone(), Vec::new()));
        doc.floor_plans.insert(plan);
    }
    let any = |dice: &mut Dice| places.get(dice.roll(places.len() + 3)).cloned();
    let mut racks = Vec::new();
    for r in 0..1 + dice.roll(3) {
        let mut rack = Rack::new(name("rack", r), 42);
        rack.location_id = any(dice);
        rack.site = (dice.roll(3) == 0).then(|| name("words", r));
        racks.push(rack.id.clone());
        doc.racks.insert(rack);
    }
    let put = |doc: &mut Document, dice: &mut Dice, what: SpotThing| {
        if dice.roll(4) > 0 {
            let plan = plans[dice.roll(plans.len())].0.clone();
            let at = Point { x: dice.roll(90) as f64, y: dice.roll(50) as f64 };
            doc.spots.insert(Spot::new(plan, what, at));
        }
    };
    racks.iter().for_each(|r| put(&mut doc, dice, SpotThing::rack(r.clone())));
    let mut before: Option<Id> = None;
    for d in 0..6 {
        let kind = [DeviceType::Switch, DeviceType::Server, DeviceType::Printer][d % 3].clone();
        let mut own = Device::new(kind, 150. * d as f64, 0., layer.clone());
        own.name = format!("gear {d}");
        own.location_id = any(dice);
        own.location = match dice.roll(4) {
            0 => Some(name("typed", d)),
            1 => Some(name("room", dice.roll(3))),
            _ => None,
        };
        if dice.roll(2) == 0 {
            (own.rack_id, own.ru) = (Some(racks[dice.roll(racks.len())].clone()), Some(1 + 4 * d as i32));
        }
        let id = own.id.clone();
        doc.devices.insert(own);
        put(&mut doc, dice, SpotThing::device(id.clone()));
        if let Some(before) = before.replace(id.clone()) {
            doc.links.insert(Link::new(before, id, layer.clone()));
        }
    }
    doc
}

fn list(d: &Document) -> Vec<u8> {
    make_as(d, &Choices { kind: Kind::Inventory, ..Default::default() }).unwrap().bytes
}

#[test]
fn a_list_read_again_moves_nothing() {
    let (mut devices, mut placed, mut notes) = (0, 0, 0);
    for seed in 0..800 {
        let d = drawn(&mut Dice(seed), seed % 2 == 0);
        let preview = nexmap_import::read(&list(&d), Some("inventory.csv"), &d).unwrap();
        let mut again = d.clone();
        preview.apply(&mut again);
        assert_eq!(again, d, "seed {seed}: {:?}", preview.chosen().collect::<Vec<_>>());
        let moves: Vec<_> = preview.changes.iter().filter(|c| c.id.starts_with("place|")).collect();
        assert!(moves.is_empty(), "seed {seed}: {moves:?}");

        // Into the same places without the devices.
        let mut bare = d.clone();
        let ids: Vec<Id> = d.devices.ids().cloned().collect();
        ids.iter().for_each(|id| drop(bare.devices.remove(id.as_str())));
        bare.links = Default::default();
        bare.spots = Default::default();
        let preview = nexmap_import::read(&list(&d), Some("inventory.csv"), &bare).unwrap();
        preview.apply(&mut bare);
        let said = Located::of(&d);
        for own in d.devices.iter() {
            devices += 1;
            let new = bare.devices.iter().find(|n| n.name == own.name).unwrap();
            let Some(wanted) = said.put(&own.id) else {
                assert_eq!(new.location_id, None, "seed {seed} {}", own.name);
                continue;
            };
            match &new.location_id {
                Some(id) => {
                    placed += 1;
                    assert_eq!(path(&bare, id), wanted, "seed {seed} {}", own.name);
                    assert_eq!(said.at(&own.id), Some(id), "seed {seed} {}", own.name);
                }
                None => {
                    notes += 1;
                    assert!(
                        preview.notes.iter().any(|n| n.contains(wanted)),
                        "seed {seed} {} not in {wanted}: {:?}",
                        own.name,
                        preview.notes
                    );
                }
            }
        }
    }
    println!("{devices} devices, {placed} placed, {notes} not, with a note");
}
