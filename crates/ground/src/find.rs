//! Finding things, rooms and floors by what somebody types.

use std::collections::HashMap;

use nexmap_model::{Device, Document, Id, LocationKind, Point, Rack, SpotKind, SpotThing};
use nexmap_plan::text::{natural_cmp, type_label};

use crate::{placing, plans, shape, written};

/// Results that are given at most.
pub const MOST_FOUND: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// A floor plan.
    Floor(Id),
    /// A room, by its place.
    Room(Id),
    Thing(SpotThing),
    /// Somebody who is at no device and in no room yet.
    Person(Id),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub target: Target,
    pub name: String,
    /// What matched when it is not the name, then the floor and the room, or that it is not
    /// placed yet.
    pub about: String,
    /// The plan and the point to go to.
    pub at: Option<(Id, Point)>,
}

/// How well a text matches what is typed: lower is better.
fn rank(text: &str, typed: &str) -> Option<u8> {
    let text = text.trim().to_lowercase();
    let at = text.find(typed)?;
    let begins = text[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
    Some(match (at, text.len() == typed.len()) {
        (0, true) => 0,
        (0, false) => 1,
        _ if begins => 2,
        _ => 3,
    })
}

/// Other words a device is known by, with what they are.
fn words(device: &Device) -> impl Iterator<Item = (&'static str, &str)> {
    let ports = device.interfaces.iter().filter_map(|p| Some(("Address", p.ip.as_deref()?)));
    [
        ("Address", device.management_ip.as_deref()),
        ("Name in the network", device.hostname.as_deref()),
        ("Serial number", device.serial.as_deref()),
        ("Asset tag", device.asset_tag.as_deref()),
        ("Owner", device.owner.as_deref()),
        ("Role", device.role.as_deref()),
        ("Model", device.model.as_deref()),
        ("Maker", device.vendor.as_deref()),
    ]
    .into_iter()
    .filter_map(|(what, text)| Some((what, text?)))
    .chain(ports)
}

/// Behind everything that answers as it is typed.
const BY_WORDS: u8 = 9;

/// Finds floors, rooms, racks, devices and people. What stands on a floor comes first, and what is
/// not placed yet after it. Of both the best match is first, and of two that match alike, the one
/// on the plan that is open. Several words also find a device that has each of them somewhere: in
/// its name, its kind, its address or where it is.
pub fn find(doc: &Document, typed: &str, open: Option<&Id>) -> Vec<Found> {
    let typed = typed.trim().to_lowercase();
    if typed.is_empty() || typed.len() > 200 {
        return Vec::new();
    }
    // With what is said before the floor and the room.
    let mut all: Vec<(u8, bool, Vec<String>, Found)> = Vec::new();
    // Where it stands is what one asked for, so what it was found by comes last.
    let mut by: HashMap<Id, String> = HashMap::new();
    let elsewhere = |at: &Option<(Id, Point)>| !at.as_ref().is_some_and(|(plan, _)| Some(plan) == open);
    let mut add = |rank: u8, target: Target, name: String, said: Vec<String>, at: Option<(Id, Point)>| {
        all.push((rank, elsewhere(&at), said, Found { target, name, about: String::new(), at }));
    };

    let names: HashMap<&Id, String> =
        doc.floor_plans.iter().map(|p| (&p.id, plans::told_apart(doc, p))).collect();
    for plan in doc.floor_plans.iter() {
        let name = plans::title(doc, plan);
        let own = plans::floor(doc, plan).map_or(name.as_str(), |l| l.name.as_str());
        if let Some(rank) = rank(own, &typed).or_else(|| rank(&name, &typed).map(|_| 4)) {
            let at = Some((plan.id.clone(), plans::bounds(doc, plan).center()));
            add(rank, Target::Floor(plan.id.clone()), plans::told_apart(doc, plan), Vec::new(), at);
        }
    }
    let mut drawn: HashMap<&Id, _> = HashMap::new();
    for outline in doc.room_outlines.iter().filter(|o| names.contains_key(&o.floor_plan_id)) {
        if let Some(room) = &outline.location_id {
            drawn.entry(room).or_insert(outline);
        }
    }
    let middle = |room: &Id| drawn.get(room).map(|o| (o.floor_plan_id.clone(), shape::middle(o)));
    for room in doc.locations.iter().filter(|l| l.kind == LocationKind::Room || drawn.contains_key(&l.id)) {
        let code = room.code.as_deref().and_then(|code| rank(code, &typed));
        let Some(rank) = rank(&room.name, &typed).into_iter().chain(code).min() else { continue };
        let at = middle(&room.id);
        add(rank, Target::Room(room.id.clone()), room.name.clone(), Vec::new(), at);
    }

    let spots: HashMap<(&SpotKind, &Id), _> = doc
        .spots
        .iter()
        .rev()
        .filter(|s| names.contains_key(&s.floor_plan_id))
        .map(|s| ((&s.what.kind, &s.what.id), s))
        .collect();
    let spot = |kind: &SpotKind, id: &Id| spots.get(&(kind, id)).map(|s| (s.floor_plan_id.clone(), s.at()));
    let stands = |device: &Device| match doc.rack_of(device) {
        Some(rack) => spot(&SpotKind::Rack, &rack.id),
        None => spot(&SpotKind::Device, &device.id),
    };
    let in_rack = |rack: &Rack| format!("In {}", placing::name(doc, &SpotThing::rack(rack.id.clone())));
    for rack in doc.racks.iter() {
        if let Some(rank) = rank(&rack.name, &typed) {
            let what = SpotThing::rack(rack.id.clone());
            let at = spot(&SpotKind::Rack, &rack.id);
            add(rank, Target::Thing(what.clone()), placing::name(doc, &what), Vec::new(), at);
        }
    }
    let several: Vec<&str> = typed.split_whitespace().collect();
    for device in doc.devices.iter() {
        let kind = type_label(&device.device_type);
        // Only its look says that a device is a tablet, or a dome camera.
        let look = device.known_look().map(|l| l.label);
        let by_words = || {
            let at = if several.len() > 1 { stands(device) } else { return None };
            let room = at.as_ref().and_then(|(plan, at)| doc.outline_at(plan, *at)?.location_id.clone());
            let room = room.or_else(|| device.location_id.clone());
            let room = room.and_then(|id| doc.locations.get(id.as_str()));
            let mut all = vec![device.name.as_str(), kind];
            all.extend(look);
            all.extend(words(device).map(|(_, text)| text));
            all.extend(room.map(|room| room.name.as_str()));
            all.extend(doc.rack_of(device).map(|rack| rack.name.as_str()));
            all.extend(at.as_ref().and_then(|(plan, _)| names.get(plan)).map(String::as_str));
            let all = all.join("\n").to_lowercase();
            several.iter().all(|word| all.contains(word)).then_some((BY_WORDS, None))
        };
        let own = rank(&device.name, &typed).map(|rank| (rank, None));
        let other = || {
            let best = words(device).filter_map(|(what, text)| Some((rank(text, &typed)?, what, text)));
            let best = best.min_by_key(|(rank, ..)| *rank)?;
            let text: String = best.2.trim().chars().take(60).collect();
            Some((best.0 + 4, Some(format!("{} {text}", best.1))))
        };
        let kind = || {
            let said = |text: &str| Some((rank(text, &typed).filter(|r| *r < 3)? + 4, Some(text.to_owned())));
            said(kind).or_else(|| look.and_then(said))
        };
        if let Some((rank, matched)) = own.or_else(other).or_else(kind).or_else(by_words) {
            let what = SpotThing::device(device.id.clone());
            by.extend(matched.map(|matched| (device.id.clone(), matched)));
            let said = doc.rack_of(device).map(in_rack).into_iter().collect();
            add(rank, Target::Thing(what.clone()), placing::name(doc, &what), said, stands(device));
        }
    }
    // Somebody is found at each device they use, or else in their room.
    for person in doc.people.iter() {
        let role = person.role.as_deref().and_then(|role| Some(rank(role, &typed)? + 4));
        let Some(rank) = rank(&person.name, &typed).or(role) else { continue };
        let name = person.name.trim().to_owned();
        let own: Vec<&Device> =
            person.devices.iter().filter_map(|id| doc.devices.get(id.as_str())).take(8).collect();
        for device in &own {
            let what = SpotThing::device(device.id.clone());
            let said = vec![format!("At {}", placing::name(doc, &what))];
            add(rank, Target::Thing(what), name.clone(), said, stands(device));
        }
        if own.is_empty() {
            let room = person.location_id.as_ref().filter(|id| doc.locations.contains(id.as_str()));
            let at = room.and_then(middle);
            let target =
                room.map_or_else(|| Target::Person(person.id.clone()), |id| Target::Room(id.clone()));
            add(rank, target, name, vec!["Person".into()], at);
        }
    }

    all.sort_by(|a, b| {
        let by = |f: &(u8, bool, Vec<String>, Found)| (f.3.at.is_none(), f.0, f.1);
        by(a).cmp(&by(b)).then_with(|| natural_cmp(&a.3.name, &b.3.name))
    });
    all.truncate(MOST_FOUND);
    let homes = written::Homes::new(doc);
    all.into_iter()
        .map(|(_, _, mut said, mut found)| {
            let floor = found.at.as_ref().and_then(|(plan, _)| names.get(plan)).cloned();
            let person = said.first().is_some_and(|s| s == "Person");
            match (&found.target, floor) {
                (Target::Floor(_), _) => said.push("Floor".into()),
                (Target::Room(id), floor) if person => {
                    said.extend(floor);
                    said.extend(doc.locations.get(id.as_str()).map(|l| l.name.trim().to_owned()));
                }
                (Target::Room(_), Some(floor)) => said.extend(["Room".into(), floor]),
                (Target::Room(_), None) => said.push("Room, not drawn yet".into()),
                (Target::Thing(what), Some(floor)) => {
                    said.push(floor);
                    let at = found.at.as_ref();
                    let outline = at.and_then(|(plan, at)| doc.outline_at(plan, *at));
                    let room = outline.and_then(|o| doc.locations.get(o.location_id.as_ref()?.as_str()));
                    said.extend(room.map(|room| room.name.trim().to_owned()));
                    if outline.is_none() {
                        // In a rack it is the rack that is said to be somewhere.
                        let rack = doc.devices.get(what.id.as_str()).and_then(|d| doc.rack_of(d));
                        let stands = rack.map_or_else(|| what.clone(), |r| SpotThing::rack(r.id.clone()));
                        said.extend(written::undrawn(doc, &homes, &stands));
                    }
                }
                (Target::Thing(_), None) => said.push("Not placed yet".into()),
                (Target::Person(_), _) => said.push("at no device yet".into()),
            }
            let person = said.first().is_some_and(|s| s.starts_with("At "));
            if let Target::Thing(what) = &found.target
                && what.kind == SpotKind::Device
                && !person
            {
                said.extend(by.get(&what.id).cloned());
            }
            found.about = said.join(", ");
            found
        })
        .collect()
}
