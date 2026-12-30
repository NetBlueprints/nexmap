//! Finding things, rooms and floors by what somebody types.

use std::collections::HashMap;

use nexmap_model::{Device, Document, Id, LocationKind, Point, Rack, SpotKind, SpotThing};
use nexmap_plan::text::{natural_cmp, type_label};

use crate::{placing, plans, shape};

/// Results that are given at most.
pub const MOST_FOUND: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// A floor plan.
    Floor(Id),
    /// A room, by its place.
    Room(Id),
    Thing(SpotThing),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub target: Target,
    pub name: String,
    /// Where it is, or that it is not placed yet, and what matched when it is not the name.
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

/// Finds floors, rooms, racks and devices, placed or not. The best match is first, and of two
/// that match alike, the one on the plan that is open.
pub fn find(doc: &Document, typed: &str, open: Option<&Id>) -> Vec<Found> {
    let typed = typed.trim().to_lowercase();
    if typed.is_empty() || typed.len() > 200 {
        return Vec::new();
    }
    let mut all: Vec<(u8, bool, Found)> = Vec::new();
    let here = |at: &Option<(Id, Point)>| !at.as_ref().is_some_and(|(plan, _)| Some(plan) == open);

    for plan in doc.floor_plans.iter() {
        let name = plans::title(doc, plan);
        let own = plans::floor(doc, plan).map_or(name.as_str(), |l| l.name.as_str());
        if let Some(rank) = rank(own, &typed).or_else(|| rank(&name, &typed).map(|_| 4)) {
            let at = Some((plan.id.clone(), plans::bounds(doc, plan).center()));
            let found = Found { target: Target::Floor(plan.id.clone()), name, about: "Floor".into(), at };
            all.push((rank, here(&found.at), found));
        }
    }
    let titles: HashMap<&Id, String> =
        doc.floor_plans.iter().map(|p| (&p.id, plans::title(doc, p))).collect();
    let title = |plan: &Id| titles.get(plan).cloned().unwrap_or_default();
    let mut drawn: HashMap<&Id, _> = HashMap::new();
    for outline in doc.room_outlines.iter().filter(|o| titles.contains_key(&o.floor_plan_id)) {
        if let Some(room) = &outline.location_id {
            drawn.entry(room).or_insert(outline);
        }
    }
    for room in doc.locations.iter().filter(|l| l.kind == LocationKind::Room || drawn.contains_key(&l.id)) {
        let code = room.code.as_deref().and_then(|code| rank(code, &typed));
        let Some(rank) = rank(&room.name, &typed).into_iter().chain(code).min() else { continue };
        let at = drawn.get(&room.id).map(|o| (o.floor_plan_id.clone(), shape::middle(o)));
        let about =
            at.as_ref().map_or_else(|| "Room, not drawn yet".into(), |(p, _)| format!("Room, {}", title(p)));
        let found = Found { target: Target::Room(room.id.clone()), name: room.name.clone(), about, at };
        all.push((rank, here(&found.at), found));
    }

    let spots: HashMap<(&SpotKind, &Id), _> = doc
        .spots
        .iter()
        .rev()
        .filter(|s| titles.contains_key(&s.floor_plan_id))
        .map(|s| ((&s.what.kind, &s.what.id), s))
        .collect();
    let spot = |kind: &SpotKind, id: &Id| spots.get(&(kind, id)).map(|s| (s.floor_plan_id.clone(), s.at()));
    let mut add = |rank: u8, kind: SpotKind, id: &Id, rack: Option<&Rack>, matched: Option<String>| {
        let what = SpotThing::new(kind, id.clone());
        let at = match rack {
            Some(rack) => spot(&SpotKind::Rack, &rack.id),
            None => spot(&what.kind, id),
        };
        let place = at.as_ref().map_or_else(|| "Not placed yet".to_owned(), |(plan, _)| title(plan));
        let rack = rack.map(|r| format!("In {}", placing::name(doc, &SpotThing::rack(r.id.clone()))));
        let about = matched.into_iter().chain(rack).chain([place]).collect::<Vec<_>>().join(", ");
        let found = Found { name: placing::name(doc, &what), target: Target::Thing(what), about, at };
        all.push((rank, here(&found.at), found));
    };
    for rack in doc.racks.iter() {
        if let Some(rank) = rank(&rack.name, &typed) {
            add(rank, SpotKind::Rack, &rack.id, None, None);
        }
    }
    for device in doc.devices.iter() {
        let kind = type_label(&device.device_type);
        let own = rank(&device.name, &typed).map(|rank| (rank, None));
        let other = || {
            let best = words(device).filter_map(|(what, text)| Some((rank(text, &typed)?, what, text)));
            let best = best.min_by_key(|(rank, ..)| *rank)?;
            let text: String = best.2.trim().chars().take(60).collect();
            Some((best.0 + 4, Some(format!("{} {text}", best.1))))
        };
        let kind =
            || rank(kind, &typed).filter(|rank| *rank < 3).map(|rank| (rank + 4, Some(kind.to_owned())));
        if let Some((rank, matched)) = own.or_else(other).or_else(kind) {
            add(rank, SpotKind::Device, &device.id, doc.rack_of(device), matched);
        }
    }
    all.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then_with(|| natural_cmp(&a.2.name, &b.2.name)));
    all.truncate(MOST_FOUND);
    all.into_iter().map(|(.., found)| found).collect()
}
