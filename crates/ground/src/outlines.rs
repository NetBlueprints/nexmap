//! Drawing rooms by their corners, and changing them.

use std::collections::{HashMap, HashSet};

use nexmap_model::{Document, Id, Location, LocationKind, Point, RoomOutline, SpotThing};
use nexmap_plan::{colour::location_chain, places, text::plural};

use crate::{
    MOST_OUTLINES, Refusal, away, sane,
    shape::{Fault, fault, fault_of_draft},
    written::{self, Homes},
};

/// A room that is being drawn, corner by corner.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Draft {
    corners: Vec<Point>,
}

/// What a click did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawn {
    /// There is one more corner.
    Corner,
    /// It was where the last corner is, as with a double click.
    Nothing,
    /// It went back to the first corner, so the room is done.
    Closed,
}

impl Draft {
    pub fn corners(&self) -> &[Point] {
        &self.corners
    }

    pub fn is_empty(&self) -> bool {
        self.corners.is_empty()
    }

    /// Goes to a point. One nearer to the first corner than `reach` closes the room. A wall
    /// that would cross another is refused, and the draft stays as it was.
    pub fn go(&mut self, to: Point, reach: f64) -> Result<Drawn, Fault> {
        let to = sane(to);
        if self.corners.last() == Some(&to) {
            return Ok(Drawn::Nothing);
        }
        if self.corners.len() > 2 && self.corners.first().is_some_and(|first| away(*first, to) <= reach) {
            return fault(&self.corners).map_or(Ok(Drawn::Closed), Err);
        }
        let mut next = self.corners.clone();
        next.push(to);
        if let Some(wrong) = fault_of_draft(&next) {
            return Err(wrong);
        }
        self.corners = next;
        Ok(Drawn::Corner)
    }

    /// Takes the last corner back. Returns whether there was one.
    pub fn back(&mut self) -> bool {
        self.corners.pop().is_some()
    }
}

/// Draws a room on a plan. `room` is the place it is of, if that is known already.
pub fn draw(doc: &mut Document, plan: &Id, corners: &[Point], room: Option<&Id>) -> Result<Id, Refusal> {
    if !doc.floor_plans.contains(plan.as_str()) {
        return Err(Refusal::NoPlan);
    }
    if room.is_some_and(|id| !doc.locations.contains(id.as_str())) {
        return Err(Refusal::NoPlace);
    }
    if doc.room_outlines.len() >= MOST_OUTLINES {
        return Err(Refusal::TooManyOutlines);
    }
    let corners: Vec<Point> = corners.iter().copied().map(sane).collect();
    fault(&corners).map_or(Ok(()), Err)?;
    let outline = RoomOutline::new(plan.clone(), room.cloned(), corners);
    let id = outline.id.clone();
    doc.room_outlines.insert(outline);
    Ok(id)
}

/// Makes a new room on the floor of a plan, for an outline to be of. A plan of no floor gives
/// one that is in nothing.
///
/// A list often says all of "Finch Lane, Ground floor, Reception". Under that floor the room is
/// only "Reception", and the one of that name that is there already is taken. The words of the
/// list still mean it; where they would not, it is called what they say.
pub fn new_room(doc: &mut Document, plan: &Id, name: &str) -> Result<Id, Refusal> {
    let plan = doc.floor_plans.get(plan.as_str()).ok_or(Refusal::NoPlan)?;
    let parent_id = plan.location_id.clone().filter(|id| doc.locations.contains(id.as_str()));
    let name = name.trim();
    let short = parent_id.as_ref().map_or(name, |floor| places::without_parents(doc, floor, name));
    let make = |doc: &mut Document, name: &str| {
        let room = Location { parent_id: parent_id.clone(), ..Location::new(name, LocationKind::Room) };
        let id = room.id.clone();
        doc.locations.insert(room);
        id
    };
    if short == name {
        return Ok(make(doc, name));
    }
    let there = doc.locations.iter().find(|l| {
        l.kind == LocationKind::Room
            && l.parent_id == parent_id
            && places::plainly(&l.name) == places::plainly(short)
    });
    let there = there.map(|l| l.id.clone());
    let is_new = there.is_none();
    let id = there.unwrap_or_else(|| make(doc, short));
    if places::Names::of(doc).find(name) == Some(&id) {
        return Ok(id);
    }
    if is_new {
        doc.locations.remove(id.as_str());
    }
    Ok(make(doc, name))
}

/// Says which room an outline is of, or that nobody knows.
pub fn set_room(doc: &mut Document, outline: &Id, room: Option<&Id>) -> Result<(), Refusal> {
    if room.is_some_and(|id| !doc.locations.contains(id.as_str())) {
        return Err(Refusal::NoPlace);
    }
    doc.room_outlines.update(outline.as_str(), |o| o.location_id = room.cloned()).ok_or(Refusal::NoOutline)
}

/// A room that an outline may be of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomChoice {
    /// None for one that so far is only written down for things, as in a list of equipment.
    pub id: Option<Id>,
    pub name: String,
    pub reason: String,
}

/// Every room an outline with these corners may be of: first those that are not drawn yet, of
/// this floor or of a list, and all the others after them. What stands there already and how
/// much belongs to a room say which is the likeliest.
pub fn rooms_to_choose(doc: &Document, plan: &Id, corners: &[Point]) -> Vec<RoomChoice> {
    let floor = doc.floor_plans.get(plan.as_str()).and_then(|p| p.location_id.as_ref());
    let homes = Homes::new(doc);
    let drawn = RoomOutline::new(plan.clone(), None, corners.to_vec());
    let here: HashSet<&Id> = doc
        .spots
        .iter()
        .filter(|s| s.floor_plan_id == *plan && doc.is_standing(s) && drawn.contains(s.at()))
        .map(|s| &s.what.id)
        .collect();
    // How many belong to each room, and how many of those stand in these walls.
    let mut held: HashMap<&Id, (usize, usize)> = HashMap::new();
    let loose = doc.devices.iter().filter(|d| doc.rack_of(d).is_none());
    let things: Vec<SpotThing> = doc
        .racks
        .iter()
        .map(|r| SpotThing::rack(r.id.clone()))
        .chain(loose.map(|d| SpotThing::device(d.id.clone())))
        .collect();
    for what in &things {
        if let Some(room) = homes.of(what) {
            let held = held.entry(room).or_default();
            held.0 += 1;
            held.1 += usize::from(here.contains(&what.id));
        }
    }
    let mut all: Vec<(u8, (usize, usize), RoomChoice)> = Vec::new();
    let mut add = |rank: u8, held: (usize, usize), id: Option<Id>, name: String, about: &str| {
        let (belong, stand) = held;
        // Whatever stands there says more than where the room is said to be.
        let rank = if stand > 0 && rank < 2 { 0 } else { rank };
        let reason = match (stand, belong) {
            (0, 0) => about.to_owned(),
            (0, n) => format!("{about} \u{b7} {}", plural(n, "thing")),
            (1, _) => format!("{about} \u{b7} 1 thing here belongs to it"),
            (n, _) => format!("{about} \u{b7} {n} things here belong to it"),
        };
        all.push((rank, held, RoomChoice { id, name, reason }));
    };
    for unknown in written::unknown_rooms(doc, &homes) {
        let stand = unknown.things.iter().filter(|w| here.contains(&w.id)).count();
        add(0, (unknown.things.len(), stand), None, unknown.name, "In your list, not drawn yet");
    }
    let outlines: HashMap<&Id, &RoomOutline> =
        doc.room_outlines.iter().rev().filter_map(|o| Some((o.location_id.as_ref()?, o))).collect();
    for (id, name) in places::paths(doc) {
        let Some(place) = doc.locations.get(id.as_str()).filter(|l| l.kind == LocationKind::Room) else {
            continue;
        };
        let here = floor.is_some_and(|f| location_chain(doc, &id).iter().any(|l| l.id == *f));
        let (rank, about) = match (outlines.get(&id).map(|o| o.floor_plan_id == *plan), here) {
            (None, true) => (0, "On this floor, not drawn yet"),
            (None, false) if place.parent_id.is_none() => (1, "On no floor yet"),
            (Some(true), _) => (2, "Drawn on this plan already"),
            (None, false) => (3, "On another floor"),
            (Some(false), _) => (4, "Drawn on another plan"),
        };
        add(rank, held.get(&id).copied().unwrap_or_default(), Some(id), name, about);
    }
    // Among those that wait to be drawn, the fullest are the likeliest. The rest is easier to
    // find by name.
    all.sort_by_key(|(rank, (belong, stand), _)| {
        let full = if *rank < 2 { (*stand, *belong) } else { (0, 0) };
        (*rank, std::cmp::Reverse(full))
    });
    all.into_iter().map(|(_, _, choice)| choice).collect()
}

/// Deletes an outline. The room and what is in it stay.
pub fn remove(doc: &mut Document, outline: &Id) -> bool {
    doc.room_outlines.remove(outline.as_str()).is_some()
}

/// Changes the corners of an outline if they still make a room. One that made none to begin
/// with, from a damaged file, may be mended step by step.
fn change(doc: &mut Document, outline: &Id, edit: impl FnOnce(&mut Vec<Point>)) -> Result<(), Refusal> {
    let own = doc.room_outlines.get(outline.as_str()).ok_or(Refusal::NoOutline)?;
    let mut corners = own.corners.clone();
    edit(&mut corners);
    corners.iter_mut().for_each(|p| *p = sane(*p));
    if let Some(wrong) = fault(&corners)
        && (wrong == Fault::TooFew || fault(&own.corners).is_none())
    {
        return Err(wrong.into());
    }
    doc.room_outlines.update(outline.as_str(), |o| o.corners = corners);
    Ok(())
}

/// Gives an outline other corners, all at once.
pub fn set_corners(doc: &mut Document, outline: &Id, to: Vec<Point>) -> Result<(), Refusal> {
    change(doc, outline, |corners| *corners = to)
}

/// Puts a corner into the wall that begins at corner `after`.
pub fn add_corner(doc: &mut Document, outline: &Id, after: usize, at: Point) -> Result<usize, Refusal> {
    let mut place = 0;
    change(doc, outline, |corners| {
        place = after.saturating_add(1).min(corners.len());
        corners.insert(place, at);
    })?;
    Ok(place)
}

/// Moves a corner. One that is not there changes nothing.
pub fn move_corner(doc: &mut Document, outline: &Id, corner: usize, to: Point) -> Result<(), Refusal> {
    change(doc, outline, |corners| {
        if let Some(own) = corners.get_mut(corner) {
            *own = to;
        }
    })
}

/// Moves a whole wall, the one that begins at `corner`, with the corners at its ends.
pub fn move_wall(doc: &mut Document, outline: &Id, corner: usize, by: Point) -> Result<(), Refusal> {
    change(doc, outline, |corners| {
        let n = corners.len();
        for i in [corner, corner + 1].into_iter().filter(|_| corner < n) {
            corners[i % n].x += by.x;
            corners[i % n].y += by.y;
        }
    })
}

/// Moves a whole outline. What stands in it stays where it is.
pub fn move_all(doc: &mut Document, outline: &Id, by: Point) -> Result<(), Refusal> {
    change(doc, outline, |corners| {
        for own in corners {
            (own.x, own.y) = (own.x + by.x, own.y + by.y);
        }
    })
}

pub fn remove_corner(doc: &mut Document, outline: &Id, corner: usize) -> Result<(), Refusal> {
    change(doc, outline, |corners| {
        if corner < corners.len() {
            corners.remove(corner);
        }
    })
}
