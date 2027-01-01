//! Areas: racks grouped by where they are. An area is a place of the design, so the tree
//! of places, the colours by location and the lists all say the same.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

use nexmap_engine::LengthUnit;
use nexmap_model::{
    Device, Document, Id, Location, LocationKind, PortRef, Rack, RackCable, RoomOutline, Spot, SpotKind,
};

use crate::{
    Fleet,
    budget::rack_budget,
    cabling::Lengths,
    catalogue::RackKind,
    copy::{Copied, Goes},
    gear::{Names, is_parked},
    mounting::on_wall,
    placement::remove_rack,
    schedules::{CableRow, Scope, cable_rows},
};

/// What the racks without a place go under.
pub const NOWHERE: &str = "No room yet";

/// Racks that stand together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Area {
    /// `None` for the racks that have no place.
    pub place: Option<Id>,
    /// Its racks, by their place in the row.
    pub racks: Range<usize>,
}

/// The area a rack is in: the nearest room round its place, or that place itself where
/// there is no room, so that the rows of one hall are one area.
pub fn area_of<'a>(document: &'a Document, rack: &Rack) -> Option<&'a Location> {
    let own = document.locations.get(rack.location_id.as_ref()?.as_str())?;
    let mut seen = HashSet::new();
    let mut next = Some(own);
    // A damaged file can have places inside each other.
    while let Some(place) = next.filter(|p| seen.insert(&p.id)) {
        if place.kind == LocationKind::Room {
            return Some(place);
        }
        next = place.parent_id.as_ref().and_then(|id| document.locations.get(id.as_str()));
    }
    Some(own)
}

/// The room round a place, itself included.
fn room_of<'a>(document: &'a Document, place: &Id) -> Option<&'a Location> {
    let mut seen = HashSet::new();
    let mut next = document.locations.get(place.as_str());
    while let Some(place) = next.filter(|p| seen.insert(&p.id)) {
        if place.kind == LocationKind::Room {
            return Some(place);
        }
        next = place.parent_id.as_ref().and_then(|id| document.locations.get(id.as_str()));
    }
    None
}

/// The row of its room a rack is in, when the design says so.
pub fn row_of<'a>(document: &'a Document, rack: &Rack) -> Option<&'a Location> {
    let own = document.locations.get(rack.location_id.as_ref()?.as_str())?;
    let within = area_of(document, rack).is_some_and(|area| area.id != own.id);
    (own.kind == LocationKind::Row && within).then_some(own)
}

/// Puts racks that are in their order into their areas, each area where its first rack is
/// and the racks without one at the end. In an area, the racks of a row stand together.
pub(crate) fn grouped<'a>(document: &Document, racks: Vec<&'a Rack>) -> (Vec<&'a Rack>, Vec<Area>) {
    if document.locations.is_empty() {
        return (racks, Vec::new());
    }
    type Rows<'b, 'a> = Vec<(Option<&'b Id>, Vec<&'a Rack>)>;
    let mut groups: Vec<(Option<&Id>, Rows)> = Vec::new();
    let mut at: HashMap<Option<&Id>, usize> = HashMap::new();
    for rack in racks {
        let place = area_of(document, rack).map(|l| &l.id);
        let index = *at.entry(place).or_insert_with(|| {
            groups.push((place, Vec::new()));
            groups.len() - 1
        });
        let row = row_of(document, rack).map(|l| &l.id);
        let rows = &mut groups[index].1;
        // Racks mostly come row by row, so the last one is the likeliest.
        match rows.iter_mut().rev().find(|(r, _)| *r == row) {
            Some((_, racks)) => racks.push(rack),
            None => rows.push((row, vec![rack])),
        }
    }
    groups.sort_by_key(|(place, _)| place.is_none());
    let mut out = Vec::new();
    let mut areas = Vec::with_capacity(groups.len());
    for (place, rows) in groups {
        let from = out.len();
        out.extend(rows.into_iter().flat_map(|(_, racks)| racks));
        areas.push(Area { place: place.cloned(), racks: from..out.len() });
    }
    (out, areas)
}

/// The racks and areas from left to right, with the rooms that wait for a rack. No areas
/// when no rack has a place and no room waits.
pub(crate) fn arranged<'a>(document: &Document, racks: Vec<&'a Rack>) -> (Vec<&'a Rack>, Vec<Area>) {
    let (racks, mut areas) = grouped(document, racks);
    let held: HashSet<&Id> = areas.iter().filter_map(|a| a.place.as_ref()).collect();
    let waiting = waiting(document, &held);
    if waiting.is_empty() {
        let none = areas.iter().all(|a| a.place.is_none());
        return (racks, if none { Vec::new() } else { areas });
    }
    // Each stands after the room before it in the list of places.
    let mut after: HashMap<Option<Id>, Vec<Id>> = HashMap::new();
    let mut last = None;
    for id in document.locations.ids() {
        if waiting.contains(id) {
            after.entry(last.clone()).or_default().push(id.clone());
        } else if held.contains(id) {
            last = Some(id.clone());
        }
    }
    let none = areas.pop_if(|a| a.place.is_none());
    let mut out: Vec<Area> = Vec::with_capacity(areas.len() + waiting.len() + 1);
    let mut wait = |out: &mut Vec<Area>, last: Option<Id>, at: usize| {
        let rooms = after.remove(&last).into_iter().flatten();
        out.extend(rooms.map(|id| Area { place: Some(id), racks: at..at }));
    };
    wait(&mut out, None, 0);
    for area in areas {
        let (place, end) = (area.place.clone(), area.racks.end);
        out.push(area);
        wait(&mut out, place, end);
    }
    out.extend(none);
    (racks, out)
}

/// The rooms without a rack that belong in the rack design: all but those in which only
/// devices of the diagram stand, those that are drawn on a floor plan, where every room of a
/// building is, and those that are only round other rooms.
fn waiting<'a>(document: &'a Document, held: &HashSet<&Id>) -> HashSet<&'a Id> {
    let rooms = document.locations.iter().filter(|l| l.kind == LocationKind::Room && !held.contains(&l.id));
    let mut rooms: HashSet<&Id> = rooms.map(|l| &l.id).collect();
    if rooms.is_empty() {
        return rooms;
    }
    for place in document.locations.iter().filter(|l| l.kind == LocationKind::Room) {
        if let Some(round) = place.parent_id.as_ref().and_then(|id| room_of(document, id))
            && round.id != place.id
        {
            rooms.remove(&round.id);
        }
    }
    for room in document.room_outlines.iter().filter_map(|o| o.location_id.as_ref()) {
        rooms.remove(room);
    }
    let mut known: HashSet<&Id> = HashSet::new();
    for device in document.devices.iter().filter(|d| d.rack_id.is_none() && !is_parked(d)) {
        if let Some(place) = device.location_id.as_ref().filter(|id| known.insert(id))
            && let Some(room) = room_of(document, place)
        {
            rooms.remove(&room.id);
        }
    }
    rooms
}

/// The rooms that only the diagram and the floor plans use, in the order of the places. The
/// rack design does not show them until one gets a rack.
pub fn without_racks_elsewhere(document: &Document) -> Vec<Id> {
    let fleet = Fleet::new(document);
    let shown: HashSet<&Id> = fleet.areas().iter().filter_map(|a| a.place.as_ref()).collect();
    let rooms = document.locations.iter().filter(|l| l.kind == LocationKind::Room);
    rooms.filter(|l| !shown.contains(&l.id)).map(|l| l.id.clone()).collect()
}

/// An area's name.
pub fn name(document: &Document, place: Option<&Id>) -> String {
    let place = place.and_then(|id| document.locations.get(id.as_str()));
    match place {
        Some(place) if !place.name.trim().is_empty() => place.name.trim().to_owned(),
        Some(_) => "Unnamed".into(),
        None => NOWHERE.into(),
    }
}

/// Where an area is, such as "Head office / 1st floor", or nothing for one at the top.
pub fn within(document: &Document, place: Option<&Id>) -> String {
    let mut names = Vec::new();
    let mut next =
        place.and_then(|id| document.locations.get(id.as_str())).and_then(|l| l.parent_id.as_ref());
    while let Some(place) =
        next.and_then(|id| document.locations.get(id.as_str())).filter(|_| names.len() < 12)
    {
        names.push(place.name.trim());
        next = place.parent_id.as_ref();
    }
    names.reverse();
    names.join(" / ")
}

/// The room each end of a cable is in: that of its rack, or where something outside the racks is, such
/// as a phone.
pub struct Rooms<'a> {
    fleet: &'a Fleet<'a>,
    spots: HashMap<&'a Id, &'a Spot>,
}

impl<'a> Rooms<'a> {
    pub fn new(fleet: &'a Fleet<'a>) -> Self {
        let spots = fleet.document.spots.iter().filter(|s| s.what.kind == SpotKind::Device);
        Self { fleet, spots: spots.map(|s| (&s.what.id, s)).collect() }
    }

    /// The area of the rack it is in.
    fn of_rack(&self, device: &Id) -> Option<&'a Area> {
        let rack = self.fleet.device(device).filter(|d| self.fleet.is_mounted(d))?.rack_id.as_ref()?;
        self.fleet.areas().get(self.fleet.area_at(self.fleet.place_of(rack.as_str())?)?)
    }

    /// Where something is that is in no rack: the room drawn round it, or else the place that was set,
    /// unless it stands on another floor.
    fn outside(&self, device: &Id) -> Option<&'a Id> {
        let document = self.fleet.document;
        let own = self.fleet.device(device).filter(|d| !self.fleet.is_mounted(d))?;
        let set = own.location_id.as_ref().filter(|id| document.locations.contains(id.as_str()));
        let spot = self.spots.get(device);
        let floor = spot.and_then(|s| document.floor_plans.get(s.floor_plan_id.as_str()));
        let floor = floor.and_then(|plan| plan.location_id.as_ref());
        let drawn = spot.and_then(|s| document.outline_at(&s.floor_plan_id, s.at())?.location_id.as_ref());
        let is_drawn = |id: &Id| {
            let own = |o: &RoomOutline| Some(&o.floor_plan_id) == spot.map(|s| &s.floor_plan_id);
            document.room_outlines.iter().any(|o| own(o) && o.location_id.as_ref() == Some(id))
        };
        let set = set.filter(|id| floor.is_none_or(|floor| is_in(document, id, floor) && !is_drawn(id)));
        let place = drawn.or(set).or(floor)?;
        room_of(document, place).or_else(|| document.locations.get(place.as_str())).map(|l| &l.id)
    }

    /// What the room of a device is called, as far as that is known.
    pub fn name(&self, device: &Id) -> Option<String> {
        let place = match self.of_rack(device) {
            Some(area) => area.place.as_ref(),
            None => Some(self.outside(device)?),
        };
        Some(name(self.fleet.document, place))
    }

    /// Whether a cable leaves one room for another. If all that is known of one end is the floor that
    /// the other room is on, nobody can tell.
    pub fn are_apart(&self, a: &Id, b: &Id) -> bool {
        let document = self.fleet.document;
        let place = |id: &Id| match self.of_rack(id) {
            Some(area) => Some(area.place.as_ref()),
            None => self.outside(id).map(Some),
        };
        match (self.of_rack(a), self.of_rack(b), place(a), place(b)) {
            (Some(a), Some(b), ..) => a != b,
            (.., Some(Some(a)), Some(Some(b))) => !is_in(document, a, b) && !is_in(document, b, a),
            _ => false,
        }
    }
}

/// Whether a place is another one, or somewhere in it.
fn is_in(document: &Document, inner: &Id, outer: &Id) -> bool {
    let mut seen = HashSet::new();
    let mut next = Some(inner);
    while let Some(id) = next.filter(|id| seen.insert(*id)) {
        if id == outer {
            return true;
        }
        next = document.locations.get(id.as_str()).and_then(|l| l.parent_id.as_ref());
    }
    false
}

/// Whether a cable goes from a rack to one in another area. Its length cannot be told from the row.
pub fn is_between(fleet: &Fleet, cable: &RackCable) -> bool {
    let area = |id: &Id| {
        let rack = fleet.device(id).filter(|d| fleet.is_mounted(d))?.rack_id.as_ref()?;
        fleet.area_at(fleet.place_of(rack.as_str())?)
    };
    match (area(&cable.a_end.device_id), area(&cable.b_end.device_id)) {
        (Some(a), Some(b)) => a != b,
        _ => false,
    }
}

/// Every cable that leaves one area for another, in file order.
pub fn cables_between(document: &Document, scope: Scope, unit: LengthUnit) -> Vec<CableRow> {
    cable_rows(document, scope, unit).into_iter().filter(CableRow::is_between).collect()
}

/// What an area holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AreaRow {
    pub place: Option<Id>,
    pub name: String,
    /// The places round it.
    pub within: String,
    pub note: String,
    pub colour: Option<String>,
    pub racks: Vec<Id>,
    /// How many of them hang on a wall.
    pub on_wall: usize,
    pub used: i32,
    pub height: i32,
    /// How many devices are in them.
    pub gear: usize,
    pub watts: f64,
    pub weight_kg: f64,
    /// Cables to other areas, and how many of those have no length.
    pub runs: usize,
    pub unmeasured: usize,
    /// Cables to devices that stand in no rack, such as a phone, in this room or in another. One to
    /// another room is among those above as well.
    pub beside: usize,
}

/// Every area with what it holds, in row order. Without areas, nothing.
pub fn area_rows(document: &Document) -> Vec<AreaRow> {
    let fleet = Fleet::new(document);
    let mut rows: Vec<AreaRow> = fleet
        .areas()
        .iter()
        .map(|area| {
            let place = area.place.as_ref().and_then(|id| document.locations.get(id.as_str()));
            let mut row = AreaRow {
                place: area.place.clone(),
                name: name(document, area.place.as_ref()),
                within: within(document, area.place.as_ref()),
                note: place.and_then(|p| p.notes.clone()).unwrap_or_default().trim().to_owned(),
                colour: place.and_then(|p| p.color.clone()),
                ..AreaRow::default()
            };
            for rack in &fleet.racks()[area.racks.clone()] {
                let budget = rack_budget(rack, fleet.gear_in(rack.id.as_str()));
                row.racks.push(rack.id.clone());
                row.on_wall += usize::from(on_wall(rack));
                row.used += budget.used;
                row.height += budget.height;
                row.gear += budget.gear;
                row.watts += budget.watts;
                row.weight_kg += budget.weight_kg;
            }
            row
        })
        .collect();
    let rooms = Rooms::new(&fleet);
    for cable in document.rack_cables.iter() {
        let is_apart = rooms.are_apart(&cable.a_end.device_id, &cable.b_end.device_id);
        let in_rack = |end: &PortRef| fleet.device(&end.device_id).is_some_and(|d| d.rack_id.is_some());
        let is_beside = in_rack(&cable.a_end) != in_rack(&cable.b_end);
        if !is_apart && !is_beside {
            continue;
        }
        for end in [&cable.a_end, &cable.b_end] {
            let rack = fleet.device(&end.device_id).and_then(|d| d.rack_id.as_ref());
            let area = rack.and_then(|r| fleet.area_at(fleet.place_of(r.as_str())?));
            if let Some(row) = area.and_then(|i| rows.get_mut(i)) {
                row.beside += usize::from(is_beside);
                row.runs += usize::from(is_apart);
                row.unmeasured += usize::from(is_apart && cable.length_ft.is_none());
            }
        }
    }
    rows
}

/// Makes a room for racks, after all the others. Returns its id.
pub fn make(document: &mut Document, name: &str, parent: Option<Id>, colour: Option<String>) -> Id {
    let place =
        Location { parent_id: parent, color: colour, ..Location::new(name.trim(), LocationKind::Room) };
    let id = place.id.clone();
    keeping_order(document, |d| {
        d.locations.insert(place);
    });
    id
}

/// The areas with a place, from left to right.
fn turns(document: &Document) -> Vec<Id> {
    Fleet::new(document).areas().iter().filter_map(|a| a.place.clone()).collect()
}

/// Makes a change that puts racks in rooms or takes them out, and leaves the rooms in the
/// order they had. New ones come last.
pub fn keeping_order<T>(document: &mut Document, change: impl FnOnce(&mut Document) -> T) -> T {
    let before = turns(document);
    let out = change(document);
    let now = turns(document);
    let mut wanted: Vec<Id> = before.iter().filter(|id| now.contains(id)).cloned().collect();
    wanted.extend(now.iter().filter(|id| !before.contains(id)).cloned());
    if wanted != now {
        set_order(document, &wanted);
    }
    out
}

/// Gives the areas this order from left to right. `wanted` is all of them.
fn set_order(document: &mut Document, wanted: &[Id]) {
    let fleet = Fleet::new(document);
    let racks = |area: &Area| fleet.racks()[area.racks.clone()].iter().map(|r| r.id.clone());
    let turn: HashMap<&Id, usize> = wanted.iter().enumerate().map(|(i, id)| (id, i)).collect();
    let mut areas: Vec<&Area> = fleet.areas().iter().collect();
    // The racks without an area stay at the end.
    areas.sort_by_key(|a| a.place.as_ref().and_then(|id| turn.get(id)).copied().unwrap_or(usize::MAX));
    let row: Vec<Id> = areas.iter().flat_map(|a| racks(a)).collect();
    // Only a room without racks is told apart by its place in the list.
    let waits = areas.iter().any(|a| a.racks.is_empty());
    number(document, &row);
    if waits {
        order_places(document, wanted);
    }
}

/// Gives the racks these places in the row, from left to right.
fn number(document: &mut Document, row: &[Id]) {
    for (i, id) in row.iter().enumerate() {
        let order = Some(i as f64);
        if document.racks.get(id.as_str()).is_some_and(|r| r.order != order) {
            document.racks.update(id.as_str(), |r| r.order = order);
        }
    }
}

/// Gives rooms this order among the places, each in a spot that one of them had.
fn order_places(document: &mut Document, rooms: &[Id]) {
    let mut spots: Vec<usize> =
        rooms.iter().filter_map(|id| document.locations.position(id.as_str())).collect();
    let was = spots.clone();
    spots.sort_unstable();
    if spots == was || spots.len() != rooms.len() {
        return;
    }
    let mut places: Vec<Location> = document.locations.iter().cloned().collect();
    for (spot, id) in spots.into_iter().zip(rooms) {
        if let (Some(place), Some(at)) = (document.locations.get(id.as_str()), places.get_mut(spot)) {
            *at = place.clone();
        }
    }
    document.locations = places.into_iter().collect();
}

/// Says where a rack is. Gear of it that was said to be in the room it leaves goes along.
fn relocate(document: &mut Document, rack: &Id, place: Option<Id>) {
    let Some(was) = document.racks.get(rack.as_str()) else { return };
    if was.location_id == place {
        return;
    }
    let room = area_of(document, was).map(|l| l.id.clone());
    document.racks.update(rack.as_str(), |r| r.location_id = place);
    let now = document.racks.get(rack.as_str()).and_then(|r| area_of(document, r)).map(|l| &l.id);
    if room.is_none() || room.as_ref() == now {
        return;
    }
    let left: Vec<Id> = document
        .devices
        .iter()
        .filter(|d| d.rack_id.as_ref() == Some(rack))
        .filter(|d| {
            let at = d.location_id.as_ref();
            at.is_some_and(|id| at == room.as_ref() || room_of(document, id).map(|l| &l.id) == room.as_ref())
        })
        .map(|d| d.id.clone())
        .collect();
    for id in left {
        document.devices.update(id.as_str(), |d| d.location_id = None);
    }
}

/// Puts racks in an area, or in none, before another rack or after the last one there. A
/// rack that is in the area already keeps its own place, such as a row.
pub fn put(document: &mut Document, racks: &[Id], place: Option<&Id>, before: Option<&Id>) {
    keeping_order(document, |document| {
        for id in racks {
            let Some(rack) = document.racks.get(id.as_str()) else { continue };
            if area_of(document, rack).map(|l| &l.id) != place {
                relocate(document, id, place.cloned());
            }
        }
        line_up(document, racks, place, before);
    });
}

/// Puts racks exactly in one place, such as a row of a room, before another rack or after
/// the last one there.
pub fn stand(document: &mut Document, racks: &[Id], place: Option<&Id>, before: Option<&Id>) {
    keeping_order(document, |document| {
        for id in racks {
            relocate(document, id, place.cloned());
        }
        line_up(document, racks, place, before);
    });
}

/// Gives racks their turn: before another, or after the last in `place`, a room or a row.
fn line_up(document: &mut Document, racks: &[Id], place: Option<&Id>, before: Option<&Id>) {
    let fleet = Fleet::new(document);
    let mut row: Vec<Id> = fleet.racks().iter().map(|r| r.id.clone()).collect();
    let moving: HashSet<&Id> = racks.iter().collect();
    row.retain(|id| !moving.contains(id));
    let there = |id: &Id| {
        document
            .racks
            .get(id.as_str())
            .is_some_and(|r| r.location_id.as_ref() == place || area_of(document, r).map(|l| &l.id) == place)
    };
    let at = before.and_then(|b| row.iter().position(|id| id == b));
    let at = at.or_else(|| row.iter().rposition(there).map(|i| i + 1)).unwrap_or(row.len());
    let moved: Vec<Id> = racks.iter().filter(|id| document.racks.contains(id.as_str())).cloned().collect();
    row.splice(at..at, moved);
    number(document, &row);
}

/// Says exactly where a rack is, such as the row of a room.
pub fn set_place(document: &mut Document, rack: &str, place: Option<&Id>) {
    keeping_order(document, |d| relocate(d, &rack.into(), place.cloned()));
}

/// After an edit, whatever it was: a length that was estimated says nothing once its cable has
/// come to run between areas, so it goes. One that somebody typed stays. Returns how many went.
pub fn let_lengths_go(before: &Document, after: &mut Document) -> usize {
    let rack = |d: &Document, end: &PortRef| d.devices.get(end.device_id.as_str())?.rack_id.clone();
    let went = |end: &PortRef| rack(before, end) != rack(after, end);
    // This is asked after every edit, and nearly none of them moves a rack.
    if before.racks == after.racks
        && before.locations == after.locations
        && !after.rack_cables.iter().any(|c| went(&c.a_end) || went(&c.b_end))
    {
        return 0;
    }
    let (was, now) = (Fleet::new(before), Fleet::new(after));
    let lengths = Lengths::new(&was, LengthUnit::default());
    // The cable itself says it since format 14. Before that, the length has to tell.
    let was_estimate = |old: &RackCable, feet: f64| {
        old.is_estimated().unwrap_or_else(|| lengths.may_be_estimate(feet, &old.a_end, &old.b_end))
    };
    let gone = after.rack_cables.iter().filter(|c| {
        let old = before.rack_cables.get(c.id.as_str()).filter(|old| old.length_ft == c.length_ft);
        is_between(&now, c)
            && old.is_some_and(|old| old.length_ft.is_some_and(|feet| was_estimate(old, feet)))
    });
    let gone: Vec<Id> = gone.map(|c| c.id.clone()).collect();
    for id in &gone {
        after.rack_cables.update(id.as_str(), |c| c.estimate(None));
    }
    gone.len()
}

/// Moves a whole area past others along the row. Returns whether it went.
pub fn move_area(document: &mut Document, place: &Id, to: usize) -> bool {
    let mut areas = turns(document);
    let Some(from) = areas.iter().position(|id| id == place) else { return false };
    let to = to.min(areas.len() - 1);
    if from == to {
        return false;
    }
    let area = areas.remove(from);
    areas.insert(to, area);
    set_order(document, &areas);
    true
}

/// Where an area is among those with a place, from left to right.
pub fn turn_of(document: &Document, place: &Id) -> Option<usize> {
    turns(document).iter().position(|id| id == place)
}

/// Names for new racks: the first as it is typed, then counted on. None is taken already.
pub fn names_from(document: &Document, first: &str, count: usize) -> Vec<String> {
    let mut names = Names::of_racks(document);
    let mut last = names.free(first.trim());
    let mut out = vec![last.clone()];
    while out.len() < count {
        // One without a number is counted from itself, so that it does not say "Rack 2 2".
        let counts = last.ends_with(|c: char| c.is_ascii_digit());
        last = names.copy_of(if counts { &last } else { first.trim() });
        out.push(last.clone());
    }
    out.truncate(count);
    out
}

/// Adds empty racks to an area, or to none, after another rack or the last one there.
pub fn add_racks(
    document: &mut Document,
    kind: &RackKind,
    names: Vec<String>,
    place: Option<&Id>,
    after: Option<&Id>,
) -> Vec<Id> {
    let beside = after.and_then(|id| document.racks.get(id.as_str()));
    let beside = beside.filter(|r| area_of(document, r).map(|l| &l.id) == place);
    let own = beside.map_or(place.cloned(), |r| r.location_id.clone());
    let after = beside.map(|r| r.id.clone());
    let racks: Vec<Rack> =
        names.into_iter().map(|name| Rack { location_id: own.clone(), ..kind.rack(name) }).collect();
    let made: Vec<Id> = racks.iter().map(|r| r.id.clone()).collect();
    let next = after.and_then(|after| {
        let row = crate::racks_in_order(document);
        let at = row.iter().position(|r| r.id == after)?;
        row.get(at + 1).map(|r| r.id.clone())
    });
    keeping_order(document, |document| {
        document.racks.extend(racks);
        line_up(document, &made, place, next.as_ref());
    });
    made
}

/// What becomes of the racks of a room that is deleted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fate {
    /// They stay, without a room.
    Stay,
    /// They go to another room, each in the row it was in.
    Move(Id),
    /// They are deleted with their gear and its cables.
    Delete,
}

/// What is in a room, before it is deleted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Holds {
    pub racks: Vec<Id>,
    /// Devices in those racks, and how many of them are on the diagram as well.
    pub gear: usize,
    pub drawn: usize,
    /// Cables with an end in those racks.
    pub cables: usize,
    /// Other devices that are said to be here.
    pub others: usize,
    /// The rows of the room, which are nothing without it.
    pub rows: Vec<String>,
    /// Other places inside it, which move out.
    pub places: Vec<String>,
    /// What runs on that gear and nowhere else, in words. It goes when the gear is deleted.
    pub running: Option<String>,
}

impl Holds {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The places inside an area that go with it, and those that only move out.
fn inside(document: &Document, place: &Id) -> (Vec<Id>, Vec<Id>) {
    let (mut rows, mut others) = (Vec::new(), Vec::new());
    let mut under: HashMap<&Id, Vec<&Location>> = HashMap::new();
    for l in document.locations.iter() {
        if let Some(parent) = &l.parent_id {
            under.entry(parent).or_default().push(l);
        }
    }
    let mut seen = HashSet::from([place]);
    let mut waiting = vec![place];
    while let Some(at) = waiting.pop() {
        for l in under.get(at).into_iter().flatten().filter(|l| seen.insert(&l.id)) {
            if l.kind == LocationKind::Row {
                rows.push(l.id.clone());
                waiting.push(&l.id);
            } else {
                others.push(l.id.clone());
            }
        }
    }
    (rows, others)
}

fn racks_of(document: &Document, place: &Id) -> Vec<Id> {
    let racks = crate::racks_in_order(document).into_iter();
    let own = racks.filter(|r| area_of(document, r).is_some_and(|l| l.id == *place));
    own.map(|r| r.id.clone()).collect()
}

/// What is in a room.
pub fn holds(document: &Document, place: &Id) -> Holds {
    let racks = racks_of(document, place);
    let own: HashSet<&Id> = racks.iter().collect();
    let (rows, places) = inside(document, place);
    let in_racks = |d: &Device| d.rack_id.as_ref().is_some_and(|r| own.contains(r));
    let gear: HashSet<&Id> = document.devices.iter().filter(|d| in_racks(d)).map(|d| &d.id).collect();
    let drawn = document.devices.iter().filter(|d| gear.contains(&d.id) && !is_parked(d)).count();
    let here = |id: &Id| id == place || rows.contains(id);
    let others = document.devices.iter().filter(|d| !in_racks(d));
    let others = others.filter(|d| d.location_id.as_ref().is_some_and(here)).count();
    let ends = |c: &&RackCable| gear.contains(&c.a_end.device_id) || gear.contains(&c.b_end.device_id);
    let named = |ids: &[Id]| ids.iter().map(|id| name(document, Some(id))).collect();
    let all: HashSet<Id> = gear.iter().map(|id| (*id).clone()).collect();
    Holds {
        running: document.goes_with(&all, &HashSet::new()).words(document),
        gear: gear.len(),
        drawn,
        cables: document.rack_cables.iter().filter(ends).count(),
        others,
        rows: named(&rows),
        places: named(&places),
        racks,
    }
}

/// Deletes a room. Its rows go with it. Other places in it, and devices that stand there
/// without being in one of its racks, move out to the place round it, or to the room the
/// racks go to.
pub fn remove(document: &mut Document, place: &Id, fate: &Fate) {
    keeping_order(document, |document| take_away(document, place, fate));
}

fn take_away(document: &mut Document, place: &Id, fate: &Fate) {
    if !document.locations.contains(place.as_str()) {
        return;
    }
    let racks = racks_of(document, place);
    let (rows, places) = inside(document, place);
    let up = document.locations.get(place.as_str()).and_then(|l| l.parent_id.clone());
    let up = up.filter(|id| document.locations.contains(id.as_str()) && !rows.contains(id) && id != place);
    let mut out = up.clone();
    match fate {
        Fate::Stay => put(document, &racks, None, None),
        Fate::Move(to) if to != place && document.locations.contains(to.as_str()) => {
            for id in &racks {
                let row = document.racks.get(id.as_str()).and_then(|r| row_of(document, r)).cloned();
                let to = row.map_or(to.clone(), |row| row_in(document, to, &row));
                relocate(document, id, Some(to));
            }
            line_up(document, &racks, Some(to), None);
            out = Some(to.clone());
        }
        // The room they were to go to is not there.
        Fate::Move(_) => put(document, &racks, None, None),
        Fate::Delete => {
            let own: HashSet<&Id> = racks.iter().collect();
            let gear =
                document.devices.iter().filter(|d| d.rack_id.as_ref().is_some_and(|r| own.contains(r)));
            let gear: HashSet<Id> = gear.map(|d| d.id.clone()).collect();
            document.remove_devices(&gear);
            for rack in &racks {
                remove_rack(document, rack.as_str());
            }
        }
    }
    let gone: HashSet<&Id> = rows.iter().chain([place]).collect();
    for id in places {
        document.locations.update(id.as_str(), |l| l.parent_id = up.clone());
    }
    let here = document.devices.iter().filter(|d| d.location_id.as_ref().is_some_and(|id| gone.contains(id)));
    let here: Vec<Id> = here.map(|d| d.id.clone()).collect();
    for id in here {
        document.devices.update(id.as_str(), |d| d.location_id = out.clone());
    }
    document.locations.retain(|l| !gone.contains(&l.id));
    document.forget_places(&gone.into_iter().cloned().collect());
}

/// The row of a room with the name of another, made if it is not there.
pub fn row_in(document: &mut Document, room: &Id, like: &Location) -> Id {
    let name = like.name.trim().to_lowercase();
    let same = |l: &&Location| {
        let inside = l.kind == LocationKind::Row && l.parent_id.as_ref() == Some(room);
        inside && l.name.trim().to_lowercase() == name
    };
    let found = document.locations.iter().find(same).map(|l| l.id.clone());
    if let Some(row) = found {
        return row;
    }
    let row = Location { id: Id::new(), parent_id: Some(room.clone()), ..like.clone() };
    let id = row.id.clone();
    document.locations.insert(row);
    id
}

/// Puts everything of one room in another, its note too, and deletes the first.
pub fn merge(document: &mut Document, from: &Id, into: &Id) {
    if from == into || !document.locations.contains(into.as_str()) {
        return;
    }
    let note = document.locations.get(from.as_str()).and_then(|l| l.notes.clone()).unwrap_or_default();
    // Where the one was, the other is now as well.
    document.move_outlines(from, into);
    remove(document, from, &Fate::Move(into.clone()));
    let note = note.trim();
    document.locations.update(into.as_str(), |l| {
        let own = l.notes.clone().unwrap_or_default();
        if !note.is_empty() && !own.contains(note) {
            l.notes = Some(if own.trim().is_empty() { note.to_owned() } else { format!("{own}\n{note}") });
        }
    });
}

/// Makes another room like one, beside it: its rows, its racks with their gear, and the
/// cables inside it. Those to other rooms stay with the first. Returns the new room.
pub fn duplicate(document: &mut Document, place: &Id) -> Option<Id> {
    let original = document.locations.get(place.as_str())?.clone();
    let taken = document.locations.iter().map(|l| l.name.clone());
    let mut copy = Location { id: Id::new(), name: Names::among(taken).copy_of(&original.name), ..original };
    // A code names one place.
    copy.code = None;
    let new = copy.id.clone();
    let turn = turn_of(document, place);
    let racks = racks_of(document, place);
    let copied = Copied::racks(document, &racks);
    document.locations.insert(copy);
    let (rows, _) = inside(document, place);
    let mut now: HashMap<Id, Id> = HashMap::from([(place.clone(), new.clone())]);
    for id in rows {
        let Some(row) = document.locations.get(id.as_str()).cloned() else { continue };
        let parent = row.parent_id.as_ref().and_then(|p| now.get(p)).cloned();
        let row = Location { id: Id::new(), parent_id: parent.or(Some(new.clone())), code: None, ..row };
        now.insert(id, row.id.clone());
        document.locations.insert(row);
    }
    if let Some(copied) = copied {
        copied.paste_racks(document, &Goes::Mapped(&now), None);
    }
    if let Some(turn) = turn {
        move_area(document, &new, turn + 1);
    }
    Some(new)
}

#[cfg(test)]
mod tests {
    use nexmap_model::DeviceType::Switch;

    use super::*;
    use crate::testing::*;

    fn place(id: &str, kind: LocationKind, parent: Option<&str>) -> Location {
        Location { id: id.into(), parent_id: parent.map(Into::into), ..Location::new(id, kind) }
    }

    /// Racks a to e: a and d in the server room, c in a row of it, b in reception, e nowhere.
    fn office() -> Document {
        let at = |id: &str, place: Option<&str>| Rack { location_id: place.map(Into::into), ..rack(id, 12) };
        let racks = [
            at("e", None),
            at("a", Some("server")),
            at("b", Some("reception")),
            at("c", Some("row")),
            at("d", Some("server")),
        ];
        let gear = |id: &str, rack: &str| nexmap_model::Device {
            rack_id: Some(rack.into()),
            ..with_ports(racked(id, Switch, 1, 1), 3)
        };
        let mut doc = document(
            racks,
            [gear("sa", "a"), gear("sb", "b"), gear("sc", "c"), gear("se", "e")],
            [
                cable("same", ("sa", "sa-0"), ("sc", "sc-0")),
                RackCable { length_ft: None, ..cable("far", ("sa", "sa-1"), ("sb", "sb-1")) },
                cable("out", ("sb", "sb-2"), ("se", "se-2")),
            ],
        );
        doc.locations.extend([
            place("hq", LocationKind::Building, None),
            place("server", LocationKind::Room, Some("hq")),
            place("row", LocationKind::Row, Some("server")),
            place("reception", LocationKind::Room, Some("hq")),
        ]);
        doc
    }

    fn row(doc: &Document) -> Vec<(String, String)> {
        let fleet = Fleet::new(doc);
        let areas = fleet.areas().iter();
        areas
            .map(|a| {
                let racks: Vec<&str> = fleet.racks()[a.racks.clone()].iter().map(|r| r.id.as_str()).collect();
                (name(doc, a.place.as_ref()), racks.join(" "))
            })
            .collect()
    }
    fn pairs(row: &[(String, String)]) -> Vec<(&str, &str)> {
        row.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect()
    }

    #[test]
    fn racks_stand_in_their_rooms_and_those_without_one_at_the_end() {
        let doc = office();
        assert_eq!(pairs(&row(&doc)), [("server", "a d c"), ("reception", "b"), (NOWHERE, "e")]);
        // Without a place on any rack there are no areas, and the row is as it was.
        let mut plain = doc;
        for id in ["a", "b", "c", "d"] {
            plain.racks.update(id, |r| r.location_id = None);
        }
        assert_eq!(pairs(&row(&plain)), [("server", ""), ("reception", ""), (NOWHERE, "e a b c d")]);
        plain.locations.retain(|l| l.kind != LocationKind::Room);
        assert!(row(&plain).is_empty());
        assert_eq!(Fleet::new(&plain).racks()[0].id.as_str(), "e");
    }

    #[test]
    fn places_inside_each_other_in_a_damaged_file_end_the_search() {
        let mut doc = office();
        doc.locations.update("hq", |l| l.parent_id = Some("floor".into()));
        doc.locations.insert(place("floor", LocationKind::Floor, Some("hq")));
        doc.racks.update("e", |r| r.location_id = Some("floor".into()));
        assert_eq!(area_of(&doc, doc.racks.get("e").unwrap()).unwrap().id, "floor".into());
        assert!(within(&doc, Some(&"floor".into())).len() < 200);
        doc.racks.update("e", |r| r.location_id = Some("gone".into()));
        assert!(area_of(&doc, doc.racks.get("e").unwrap()).is_none());
    }

    #[test]
    fn a_rack_goes_into_an_area_where_it_is_let_go() {
        let mut doc = office();
        put(&mut doc, &["b".into()], Some(&"server".into()), Some(&"c".into()));
        assert_eq!(pairs(&row(&doc)), [("server", "a d b c"), ("reception", ""), (NOWHERE, "e")]);
        // One that only moves along keeps its row.
        put(&mut doc, &["c".into()], Some(&"server".into()), Some(&"a".into()));
        assert_eq!(pairs(&row(&doc)), [("server", "c a d b"), ("reception", ""), (NOWHERE, "e")]);
        assert_eq!(doc.racks.get("c").unwrap().location_id, Some("row".into()));
        let new = make(&mut doc, "  Warehouse ", None, None);
        put(&mut doc, &["e".into(), "a".into()], Some(&new), None);
        assert_eq!(pairs(&row(&doc)), [("server", "c d b"), ("reception", ""), ("Warehouse", "e a")]);
        put(&mut doc, &["a".into()], None, None);
        let now = [("server", "c d b"), ("reception", ""), ("Warehouse", "e"), (NOWHERE, "a")];
        assert_eq!(pairs(&row(&doc)), now);
    }

    #[test]
    fn an_estimate_goes_when_its_cable_comes_to_run_between_areas() {
        let mut doc = office();
        let estimate =
            Lengths::new(&Fleet::new(&doc), LengthUnit::Metres).between(&at("sa", "sa-0"), &at("sc", "sc-0"));
        doc.rack_cables.update("same", |c| c.length_ft = estimate);
        doc.rack_cables.insert(cable("measured", ("sa", "sa-2"), ("sc", "sc-2")));
        doc.rack_cables.update("measured", |c| c.length_ft = Some(33.3));
        let was = doc.clone();
        put(&mut doc, &["d".into()], Some(&"server".into()), None);
        assert_eq!(let_lengths_go(&was, &mut doc), 0, "it is there already");
        put(&mut doc, &["c".into()], Some(&"reception".into()), None);
        assert_eq!(let_lengths_go(&was, &mut doc), 1);
        let length = |id: &str| doc.rack_cables.get(id).unwrap().length_ft;
        assert_eq!((length("same"), length("measured")), (None, Some(33.3)));
        // And no new one is made up.
        assert_eq!(crate::cabling::fill_lengths(&mut doc.clone(), LengthUnit::Metres), 0);
    }

    #[test]
    fn a_length_that_somebody_gave_never_goes_and_an_estimate_does_whatever_it_says() {
        let mut doc = office();
        let estimate =
            Lengths::new(&Fleet::new(&doc), LengthUnit::Metres).between(&at("sa", "sa-0"), &at("sc", "sc-0"));
        let gone = |set: &dyn Fn(&mut RackCable), doc: &mut Document| {
            doc.rack_cables.update("same", set);
            let was = doc.clone();
            put(doc, &["c".into()], Some(&"reception".into()), None);
            let gone = let_lengths_go(&was, doc);
            put(doc, &["c".into()], Some(&"server".into()), None);
            gone
        };
        assert_eq!(gone(&|c| c.give_length(estimate), &mut doc), 0);
        // No such length is on sale, so only the mark can tell.
        assert_eq!(gone(&|c| c.estimate(Some(33.3)), &mut doc), 1);
        let cable = doc.rack_cables.get("same").unwrap();
        assert_eq!((cable.length_ft, cable.estimated_ft, cable.given_ft), (None, None, None));
    }

    #[test]
    fn a_whole_area_moves_past_another() {
        let mut doc = office();
        assert!(move_area(&mut doc, &"reception".into(), 0));
        assert_eq!(pairs(&row(&doc)), [("reception", "b"), ("server", "a d c"), (NOWHERE, "e")]);
        // Not past the racks that have none.
        assert!(move_area(&mut doc, &"reception".into(), 9));
        assert_eq!(pairs(&row(&doc)), [("server", "a d c"), ("reception", "b"), (NOWHERE, "e")]);
        assert!(!move_area(&mut doc, &"reception".into(), 1) && !move_area(&mut doc, &"hq".into(), 0));
    }

    #[test]
    fn cables_between_areas_are_counted_at_both_ends() {
        let doc = office();
        let rows = area_rows(&doc);
        let runs: Vec<_> = rows.iter().map(|r| (r.name.as_str(), r.runs, r.unmeasured)).collect();
        assert_eq!(runs, [("server", 1, 1), ("reception", 2, 1), (NOWHERE, 1, 0)]);
        assert_eq!((rows[0].racks.len(), rows[0].height, rows[0].within.as_str()), (3, 36, "hq"));
        let listed = cables_between(&doc, Scope::Area(Some("server")), LengthUnit::Metres);
        assert_eq!(listed.len(), 1);
        assert_eq!((listed[0].from_area.as_str(), listed[0].to_area.as_str()), ("server", "reception"));
        assert_eq!(listed[0].length, "");
        assert_eq!(cables_between(&doc, Scope::All, LengthUnit::Metres).len(), 2);
    }

    #[test]
    fn a_cable_to_a_phone_in_another_room_leaves_the_room() {
        let mut doc = office();
        let mut phone = |id: &str, place: Option<&str>| {
            doc.devices.insert(Device {
                location_id: place.map(Into::into),
                ..with_ports(racked(id, nexmap_model::DeviceType::IpPhone, 1, 1), 1)
            });
            doc.devices.update(id, |d| (d.rack_id, d.ru) = (None, None));
        };
        phone("desk", Some("reception"));
        phone("beside", Some("row"));
        phone("house", Some("hq"));
        phone("lost", None);
        for (i, id) in ["desk", "beside", "house", "lost"].into_iter().enumerate() {
            let port = format!("{id}-0");
            doc.rack_cables.insert(cable(&format!("to-{id}"), ("sa", &format!("sa-{i}")), (id, &port)));
        }
        let beside: Vec<_> = area_rows(&doc).iter().map(|r| r.beside).collect();
        assert_eq!(beside.iter().sum::<usize>(), 4, "each ends at a phone, wherever that stands: {beside:?}");
        // Only that to the desk: one is beside the rack, and of two nobody knows the room.
        let runs = |doc: &Document| -> Vec<_> { area_rows(doc).iter().map(|r| r.runs).collect() };
        assert_eq!(runs(&doc), [2, 2, 1]);
        let rows = cable_rows(&doc, Scope::All, LengthUnit::Metres);
        let to = |doc: &Document, id: &str| {
            let rows = cable_rows(doc, Scope::All, LengthUnit::Metres);
            rows.into_iter().find(|r| r.cable.as_str() == id).unwrap().to_area
        };
        assert_eq!(rows.iter().filter(|r| r.is_between()).count(), 3);
        let all = ["to-desk", "to-beside", "to-house", "to-lost"].map(|id| to(&doc, id));
        assert_eq!(all, ["reception", "server", "hq", ""]);
        // Where it stands counts, and not what was once set.
        let plan = nexmap_model::FloorPlan::new(Some("hq".into()), 90., 50.);
        let corners = [(0., 0.), (20., 0.), (20., 20.), (0., 20.)].map(|(x, y)| nexmap_model::Point { x, y });
        let room = RoomOutline::new(plan.id.clone(), Some("server".into()), corners.into());
        let what = nexmap_model::SpotThing::device("desk".into());
        doc.spots.insert(Spot::new(plan.id.clone(), what, nexmap_model::Point { x: 9., y: 9. }));
        doc.floor_plans.insert(plan);
        doc.room_outlines.insert(room);
        assert_eq!((to(&doc, "to-desk").as_str(), runs(&doc)[0]), ("server", 1));
    }

    /// Every room with its racks, without the devices that are nowhere.
    fn shown(doc: &Document) -> Vec<String> {
        row(doc).into_iter().map(|(name, racks)| format!("{name}: {racks}").trim_end().to_owned()).collect()
    }

    #[test]
    fn a_room_waits_for_a_rack_unless_only_the_diagram_uses_it() {
        let mut doc = office();
        doc.locations.extend([
            place("spare", LocationKind::Room, Some("hq")),
            place("canteen", LocationKind::Room, Some("hq")),
            place("suite", LocationKind::Room, Some("hq")),
            place("cage", LocationKind::Room, Some("suite")),
        ]);
        let ap = |id: &str, at: &str| nexmap_model::Device {
            location_id: Some(at.into()),
            ..crate::testing::device(id, Switch)
        };
        doc.devices.insert(ap("ap", "canteen"));
        // Gear that waits for a rack is not on the diagram.
        doc.devices.insert(nexmap_model::Device { x: -9999., y: -9999., ..ap("waits", "spare") });
        let all = ["server: a d c", "reception: b", "spare:", "cage:", "No room yet: e"];
        assert_eq!(shown(&doc), all);
        assert_eq!(without_racks_elsewhere(&doc), ["canteen".into(), "suite".into()] as [Id; 2]);
        // Nor does one wait that is drawn on a floor plan, as every kitchen there is.
        let corners = [(0., 0.), (9., 0.), (9., 9.)].map(|(x, y)| nexmap_model::Point { x, y });
        let mut drawn = doc.clone();
        drawn.room_outlines.insert(nexmap_model::RoomOutline::new(
            "plan".into(),
            Some("cage".into()),
            corners.to_vec(),
        ));
        assert_eq!(shown(&drawn), ["server: a d c", "reception: b", "spare:", "No room yet: e"]);
        assert_eq!(without_racks_elsewhere(&drawn).len(), 3);
        // It shows once it has a rack, and goes on showing while something else is on none.
        put(&mut doc, &["e".into()], Some(&"canteen".into()), None);
        assert_eq!(shown(&doc).last().unwrap(), "canteen: e");
    }

    #[test]
    fn rooms_keep_their_order_when_they_empty_and_fill() {
        let mut doc = office();
        for id in ["x", "y"] {
            doc.locations.insert(place(id, LocationKind::Room, None));
        }
        assert!(move_area(&mut doc, &"y".into(), 0));
        let order = ["y:", "server: a d c", "reception: b", "x:", "No room yet: e"];
        assert_eq!(shown(&doc), order);
        put(&mut doc, &["e".into()], Some(&"y".into()), None);
        assert_eq!(shown(&doc), ["y: e", "server: a d c", "reception: b", "x:"]);
        put(&mut doc, &["a".into(), "c".into(), "d".into()], Some(&"x".into()), None);
        assert_eq!(shown(&doc), ["y: e", "server:", "reception: b", "x: a c d"]);
        keeping_order(&mut doc, |d| remove_rack(d, "b"));
        assert_eq!(shown(&doc), ["y: e", "server:", "reception:", "x: a c d"]);
        // The order is in the file, so it is the same once it is opened again.
        let text = nexmap_model::to_json(&doc).unwrap();
        assert_eq!(shown(&nexmap_model::load(text.as_bytes()).unwrap().document), shown(&doc));
    }

    #[test]
    fn gear_that_was_said_to_be_in_the_room_goes_along_with_its_rack() {
        let mut doc = office();
        doc.devices.update("sa", |d| d.location_id = Some("server".into()));
        doc.devices.update("sc", |d| d.location_id = Some("hq".into()));
        put(&mut doc, &["a".into(), "c".into()], Some(&"reception".into()), None);
        assert_eq!(doc.devices.get("sa").unwrap().location_id, None);
        assert_eq!(doc.devices.get("sc").unwrap().location_id, Some("hq".into()), "somewhere of its own");
    }

    #[test]
    fn a_deleted_room_takes_only_what_it_was_told_to() {
        let mut doc = office();
        doc.locations.insert(place("cage", LocationKind::Room, Some("server")));
        doc.devices.insert(nexmap_model::Device {
            location_id: Some("row".into()),
            ..crate::testing::device("ap", Switch)
        });
        let held = holds(&doc, &"server".into());
        assert_eq!((held.racks.len(), held.gear, held.drawn, held.cables, held.others), (3, 2, 2, 2, 1));
        assert_eq!(
            (held.rows.as_slice(), held.places.as_slice()),
            (&["row".to_owned()][..], &["cage".into()][..])
        );

        let mut stay = doc.clone();
        remove(&mut stay, &"server".into(), &Fate::Stay);
        assert_eq!(shown(&stay), ["reception: b", "cage:", "No room yet: e a d c"]);
        assert_eq!((stay.devices.len(), stay.rack_cables.len(), stay.locations.len()), (5, 3, 3));
        assert_eq!(stay.devices.get("ap").unwrap().location_id, Some("hq".into()));
        assert_eq!(stay.locations.get("cage").unwrap().parent_id, Some("hq".into()));

        let mut moved = doc.clone();
        remove(&mut moved, &"server".into(), &Fate::Move("reception".into()));
        assert_eq!(shown(&moved), ["reception: b a d c", "cage:", "No room yet: e"]);
        let row = moved.racks.get("c").unwrap().location_id.clone().unwrap();
        let row = moved.locations.get(row.as_str()).unwrap();
        assert_eq!((row.name.as_str(), &row.parent_id), ("row", &Some("reception".into())));
        assert_eq!(moved.devices.get("ap").unwrap().location_id, Some("reception".into()));

        let mut gone = doc.clone();
        remove(&mut gone, &"server".into(), &Fate::Delete);
        assert_eq!(shown(&gone), ["reception: b", "cage:", "No room yet: e"]);
        assert_eq!((gone.devices.len(), gone.rack_cables.len()), (3, 1));
        for after in [&stay, &moved, &gone] {
            let dangling =
                |id: &Option<Id>| id.as_ref().is_some_and(|id| !after.locations.contains(id.as_str()));
            assert!(!after.racks.iter().any(|r| dangling(&r.location_id)));
            assert!(!after.devices.iter().any(|d| dangling(&d.location_id)));
            assert!(!after.locations.iter().any(|l| dangling(&l.parent_id)));
        }
        // A place that is not there takes nothing with it.
        let before = doc.clone();
        remove(&mut doc, &"gone".into(), &Fate::Delete);
        assert!(doc == before);
    }

    #[test]
    fn two_rooms_become_one_with_the_notes_of_both() {
        let mut doc = office();
        doc.locations.update("server", |l| l.notes = Some("Key at reception".into()));
        doc.locations.update("reception", |l| l.notes = Some("Staffed from 8".into()));
        merge(&mut doc, &"server".into(), &"reception".into());
        assert_eq!(shown(&doc), ["reception: b a d c", "No room yet: e"]);
        let note = doc.locations.get("reception").unwrap().notes.clone();
        assert_eq!(note.as_deref(), Some("Staffed from 8\nKey at reception"));
        let before = doc.clone();
        merge(&mut doc, &"reception".into(), &"reception".into());
        assert!(doc == before);
    }

    #[test]
    fn a_room_like_another_stands_beside_it_with_its_rows_racks_and_inner_cables() {
        let mut doc = office();
        doc.locations.update("server", |l| (l.name, l.color) = ("Hall 1".into(), Some("#2563eb".into())));
        let new = duplicate(&mut doc, &"server".into()).unwrap();
        let rows = area_rows(&doc);
        let names: Vec<_> = rows.iter().map(|r| (r.name.as_str(), r.racks.len())).collect();
        assert_eq!(names, [("Hall 1", 3), ("Hall 2", 3), ("reception", 1), (NOWHERE, 1)]);
        assert_eq!(rows[1].colour.as_deref(), Some("#2563eb"));
        // The one cable that stays inside comes along, and none that leaves.
        assert_eq!((doc.rack_cables.len(), rows[1].runs), (4, 0));
        let last = doc.racks.get(rows[1].racks[2].as_str()).unwrap();
        let row = row_of(&doc, last).unwrap();
        assert_eq!((row.name.as_str(), &row.parent_id), ("row", &Some(new)));
        let racks: HashSet<_> = doc.racks.iter().map(|r| r.name.clone()).collect();
        assert_eq!(racks.len(), doc.racks.len(), "every rack has a name of its own");
        assert_eq!(doc.devices.len(), 6);
        assert!(duplicate(&mut doc, &"gone".into()).is_none());
    }

    #[test]
    fn several_racks_are_added_beside_another_with_names_in_sequence() {
        let mut doc = office();
        let kind = crate::catalogue::rack_kind("std-42u").unwrap();
        doc.racks.update("e", |r| r.name = "Rack 3".into());
        let names = names_from(&doc, "Rack 2", 3);
        assert_eq!(names, ["Rack 2", "Rack 4", "Rack 5"]);
        assert_eq!(names_from(&doc, "Spare", 3), ["Spare", "Spare 2", "Spare 3"]);
        let made = add_racks(&mut doc, kind, names, Some(&"server".into()), Some(&"a".into()));
        let line = &row(&doc)[0].1;
        assert_eq!(*line, format!("a {} {} {} d c", made[0], made[1], made[2]));
        // Beside one in a row, they are in that row too.
        let made = add_racks(&mut doc, kind, vec!["r".into()], Some(&"server".into()), Some(&"c".into()));
        assert_eq!(doc.racks.get(made[0].as_str()).unwrap().location_id, Some("row".into()));
    }
}
