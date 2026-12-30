//! Drawing rooms by their corners, and changing them.

use nexmap_model::{Document, Id, Location, LocationKind, Point, RoomOutline};
use nexmap_plan::{colour::location_chain, places};

use crate::{
    MOST_OUTLINES, Refusal, away,
    plans::Choice,
    sane,
    shape::{Fault, fault, fault_of_draft},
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
pub fn new_room(doc: &mut Document, plan: &Id, name: &str) -> Result<Id, Refusal> {
    let plan = doc.floor_plans.get(plan.as_str()).ok_or(Refusal::NoPlan)?;
    let parent_id = plan.location_id.clone().filter(|id| doc.locations.contains(id.as_str()));
    let room = Location { parent_id, ..Location::new(name.trim(), LocationKind::Room) };
    let id = room.id.clone();
    doc.locations.insert(room);
    Ok(id)
}

/// Says which room an outline is of, or that nobody knows.
pub fn set_room(doc: &mut Document, outline: &Id, room: Option<&Id>) -> Result<(), Refusal> {
    if room.is_some_and(|id| !doc.locations.contains(id.as_str())) {
        return Err(Refusal::NoPlace);
    }
    doc.room_outlines.update(outline.as_str(), |o| o.location_id = room.cloned()).ok_or(Refusal::NoOutline)
}

/// Every room an outline on this plan may be of: first those of this floor that are not drawn
/// yet, and all the others after them.
pub fn rooms_to_choose(doc: &Document, plan: &Id) -> Vec<Choice> {
    let floor = doc.floor_plans.get(plan.as_str()).and_then(|p| p.location_id.as_ref());
    let mut all: Vec<(u8, Choice)> = Vec::new();
    for (id, name) in places::paths(doc) {
        let Some(place) = doc.locations.get(id.as_str()).filter(|l| l.kind == LocationKind::Room) else {
            continue;
        };
        let here = floor.is_some_and(|f| location_chain(doc, &id).iter().any(|l| l.id == *f));
        let drawn = doc.room_outlines.iter().find(|o| o.location_id.as_ref() == Some(&id));
        let (rank, reason) = match (drawn.map(|o| o.floor_plan_id == *plan), here) {
            (None, true) => (0, "On this floor, not drawn yet"),
            (None, false) if place.parent_id.is_none() => (1, "On no floor yet"),
            (Some(true), _) => (2, "Drawn on this plan already"),
            (None, false) => (3, "On another floor"),
            (Some(false), _) => (4, "Drawn on another plan"),
        };
        all.push((rank, Choice { id, name, reason: reason.into() }));
    }
    all.sort_by_key(|(rank, _)| *rank);
    all.into_iter().map(|(_, choice)| choice).collect()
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
