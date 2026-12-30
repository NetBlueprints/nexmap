//! One plan made ready for the pointer: what is under it, and what a point snaps to.
//!
//! Make it when the design changes, and ask it as often as the pointer moves. It looks
//! through everything on its plan, which even for a thousand things takes some millionths of
//! a second, so there is no index to keep right.

use nexmap_model::{Document, FloorPlan, Id, Point, Rect, RoomOutline, Spot};

use crate::{
    away,
    shape::{middle, nearest},
};

/// A room as it is drawn.
#[derive(Clone, Debug)]
pub struct Drawn<'a> {
    pub outline: &'a RoomOutline,
    pub bounds: Rect,
    /// In square units.
    pub area: f64,
    /// Where its name goes.
    pub middle: Point,
}

pub struct Sheet<'a> {
    pub plan: &'a FloorPlan,
    /// The largest first, so that a small one in it lies over it.
    pub rooms: Vec<Drawn<'a>>,
    /// Everything that stands here, the last one on top. Things in racks are not.
    pub spots: Vec<&'a Spot>,
}

/// What is under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit<'a> {
    /// A corner of the room that is being changed.
    Corner(&'a RoomOutline, usize),
    /// A wall of that room, by the corner it begins at, and the point on it.
    Wall(&'a RoomOutline, usize, Point),
    Spot(&'a Spot),
    Room(&'a RoomOutline),
}

/// How large things are on the plan, for [`Sheet::hit`].
pub struct Sizes<'s> {
    /// How far from a corner or a wall still counts as on it.
    pub reach: f64,
    /// The width and height of what is drawn at a spot, before it is turned.
    pub spot: &'s dyn Fn(&Spot) -> (f64, f64),
}

/// What a point is to snap to.
#[derive(Clone, Copy, Debug)]
pub struct Aim<'a> {
    pub at: Point,
    /// How far it may be pulled.
    pub reach: f64,
    /// The corners that walls go to from here: the last one of a draft, or both neighbours of
    /// a corner that is moved. Walls to them become square.
    pub from: &'a [Point],
    /// The wall before the next one. The next one may be square to it, in a building that
    /// stands askew on the sheet.
    pub before: Option<(Point, Point)>,
    /// The first corner of a draft, to close it, or to be square with it.
    pub first: Option<Point>,
    /// An outline whose own corners and walls do not count, as it is the one being changed.
    pub leave_out: Option<&'a Id>,
}

/// What a point snapped to, for drawing the lines that say so.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum To {
    /// The first corner of the draft: a click here closes the room.
    First,
    /// A corner of another room.
    Corner,
    /// A wall of another room.
    Wall(Point, Point),
    /// Square to a wall or to the sheet, seen from this point.
    Square(Point),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snapped {
    pub at: Point,
    /// Empty when nothing is near. Two when it is where two lines meet.
    pub to: Vec<To>,
}

/// A line that a point may be pulled onto.
#[derive(Clone, Copy)]
struct Guide {
    from: Point,
    /// Of length one.
    way: (f64, f64),
    /// How far it goes. A wall ends, and a square line does not.
    long: Option<f64>,
    to: To,
    /// Where the point comes to lie on it, and how far that is.
    at: Point,
    away: f64,
}

impl Guide {
    fn new(from: Point, way: (f64, f64), long: Option<f64>, to: To, p: Point) -> Self {
        let mut along = (p.x - from.x) * way.0 + (p.y - from.y) * way.1;
        if let Some(long) = long {
            along = along.clamp(0., long);
        }
        let at = Point { x: from.x + way.0 * along, y: from.y + way.1 * along };
        Self { from, way, long, to, at, away: away(at, p) }
    }

    fn meets(&self, other: &Self) -> Option<Point> {
        let cross = self.way.0 * other.way.1 - self.way.1 * other.way.0;
        // Lines that are nearly the same meet anywhere.
        if cross.abs() < 0.05 {
            return None;
        }
        let (x, y) = (other.from.x - self.from.x, other.from.y - self.from.y);
        let along = (x * other.way.1 - y * other.way.0) / cross;
        let its = (x * self.way.1 - y * self.way.0) / cross;
        let on = |long: Option<f64>, t: f64| long.is_none_or(|l| (-1e-9 * l..=l * (1. + 1e-9)).contains(&t));
        if !on(self.long, along) || !on(other.long, its) {
            return None;
        }
        let mut at = Point { x: self.from.x + self.way.0 * along, y: self.from.y + self.way.1 * along };
        // Along the sheet it is exact, so that square rooms stay square.
        for line in [self, other] {
            if line.way.0 == 0. {
                at.x = line.from.x;
            }
            if line.way.1 == 0. {
                at.y = line.from.y;
            }
        }
        Some(at)
    }
}

impl<'a> Sheet<'a> {
    /// `None` when the plan is not there.
    pub fn new(doc: &'a Document, plan: &Id) -> Option<Self> {
        let plan = doc.floor_plans.get(plan.as_str())?;
        let own = doc.room_outlines.iter().filter(|o| o.floor_plan_id == plan.id);
        let mut rooms: Vec<Drawn> = own
            .filter_map(|outline| {
                Some(Drawn {
                    outline,
                    bounds: outline.bounds()?,
                    area: outline.area(),
                    middle: middle(outline),
                })
            })
            .collect();
        rooms.sort_by(|a, b| b.area.total_cmp(&a.area));
        let spots = doc.spots.iter().filter(|s| s.floor_plan_id == plan.id && doc.is_standing(s)).collect();
        Some(Self { plan, rooms, spots })
    }

    /// The smallest room round a point.
    pub fn room_at(&self, p: Point) -> Option<&Drawn<'a>> {
        self.room_index(p).map(|i| &self.rooms[i])
    }

    /// The same, by its place among the rooms.
    pub fn room_index(&self, p: Point) -> Option<usize> {
        self.rooms.iter().rposition(|r| r.bounds.contains(p) && r.outline.contains(p))
    }

    /// What is under the pointer: corners and walls of the room that is being changed, then
    /// things, then rooms. Where things overlap it is the one whose middle is nearest.
    pub fn hit(&self, p: Point, sizes: &Sizes, changing: Option<&Id>) -> Option<Hit<'a>> {
        if let Some(room) = changing.and_then(|id| self.rooms.iter().find(|r| r.outline.id == *id)) {
            let corners = room.outline.corners.iter().enumerate().map(|(i, c)| (away(*c, p), i));
            let corner = corners.min_by(|a, b| a.0.total_cmp(&b.0)).filter(|(far, _)| *far <= sizes.reach);
            if let Some((_, i)) = corner {
                return Some(Hit::Corner(room.outline, i));
            }
        }
        let over = self.spots.iter().rev().filter(|s| {
            let (wide, high) = (sizes.spot)(s);
            let (sin, cos) = s.turn.unwrap_or(0.).to_radians().sin_cos();
            let (x, y) = (p.x - s.x, p.y - s.y);
            // The point as the thing sees it, turned back.
            (x * cos + y * sin).abs() <= wide / 2. && (y * cos - x * sin).abs() <= high / 2.
        });
        // Of two at the same place it is the one on top, as the first of equals is kept.
        if let Some(spot) = over.min_by(|a, b| away(a.at(), p).total_cmp(&away(b.at(), p))) {
            return Some(Hit::Spot(spot));
        }
        if let Some(room) = changing.and_then(|id| self.rooms.iter().find(|r| r.outline.id == *id)) {
            let walls = room.outline.sides().enumerate().map(|(i, wall)| (nearest(wall, p).0, i));
            let wall = walls.min_by(|a, b| away(a.0, p).total_cmp(&away(b.0, p)));
            if let Some((at, i)) = wall.filter(|(at, _)| away(*at, p) <= sizes.reach) {
                return Some(Hit::Wall(room.outline, i, at));
            }
        }
        self.room_at(p).map(|r| Hit::Room(r.outline))
    }

    /// Everything whose middle is in a rectangle that was drawn round it.
    pub fn within(&self, area: Rect) -> Vec<&'a Spot> {
        self.spots.iter().copied().filter(|s| area.contains(s.at())).collect()
    }

    /// Where a corner goes that is meant to be about here: to a corner there is, to where two
    /// lines meet, to a line, or else exactly here. Lines are the walls of other rooms, and
    /// those that make a wall square.
    pub fn snap(&self, aim: &Aim) -> Snapped {
        let (p, reach) = (aim.at, aim.reach);
        if let Some(first) = aim.first.filter(|f| away(*f, p) <= reach) {
            return Snapped { at: first, to: vec![To::First] };
        }
        let near = |r: &&Drawn| {
            let b = r.bounds;
            aim.leave_out != Some(&r.outline.id)
                && p.x >= b.x - reach
                && p.y >= b.y - reach
                && p.x <= b.x + b.width + reach
                && p.y <= b.y + b.height + reach
        };
        let rooms: Vec<&Drawn> = self.rooms.iter().filter(near).collect();
        let corners = rooms.iter().flat_map(|r| &r.outline.corners).map(|c| (away(*c, p), *c));
        if let Some((_, at)) = corners.filter(|(far, _)| *far <= reach).min_by(|a, b| a.0.total_cmp(&b.0)) {
            return Snapped { at, to: vec![To::Corner] };
        }

        let mut guides: Vec<Guide> = Vec::new();
        for (a, b) in rooms.iter().flat_map(|r| r.outline.sides()) {
            let long = away(a, b);
            if long > 0. {
                let way = ((b.x - a.x) / long, (b.y - a.y) / long);
                guides.push(Guide::new(a, way, Some(long), To::Wall(a, b), p));
            }
        }
        let mut ways = vec![(1., 0.), (0., 1.)];
        if let Some((a, b)) = aim.before {
            let long = away(a, b);
            let way = ((b.x - a.x) / long, (b.y - a.y) / long);
            // One that is along the sheet is there already, and more exactly.
            if way.0.abs() > 1e-6 && way.1.abs() > 1e-6 && long > 0. {
                ways.extend([way, (-way.1, way.0)]);
            }
        }
        for from in aim.from.iter().copied().chain(aim.first) {
            guides.extend(ways.iter().map(|way| Guide::new(from, *way, None, To::Square(from), p)));
        }
        guides.retain(|g| g.away <= reach);
        guides.sort_by(|a, b| a.away.total_cmp(&b.away));
        // More lines than that in one place are a tangle.
        guides.truncate(12);

        let mut best: Option<(f64, Snapped)> = None;
        for (i, a) in guides.iter().enumerate() {
            for b in &guides[i + 1..] {
                let Some(at) = a.meets(b) else { continue };
                let far = away(at, p);
                if far <= reach && best.as_ref().is_none_or(|(least, _)| far < *least) {
                    best = Some((far, Snapped { at, to: vec![a.to, b.to] }));
                }
            }
        }
        match (best, guides.first()) {
            (Some((_, found)), _) => found,
            (None, Some(line)) => Snapped { at: line.at, to: vec![line.to] },
            (None, None) => Snapped { at: p, to: Vec::new() },
        }
    }
}
