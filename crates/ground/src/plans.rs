//! Adding plans, their order, scale and picture.

use nexmap_engine::LengthUnit;
use nexmap_model::{
    Document, FloorPlan, Id, Location, LocationKind, MAX_COORD, Picture, PlanPicture, Point, Rect,
};
use nexmap_plan::{colour::location_chain, places};

use crate::{MOST_PLANS, Refusal, away, sane, units};

/// Units to a metre on a sheet that begins empty, so that one is a centimetre.
const PER_METRE: f64 = 100.;
/// An empty sheet of which nobody says how large it is.
const EMPTY: (f64, f64) = (2000., 1500.);
/// Lengths that a floor may have, in metres. Beyond them a scale is a mistake.
const LIKELY: std::ops::RangeInclusive<f64> = 0.5..=20_000.;

/// What a new plan begins with.
#[derive(Clone, Copy, Debug)]
pub enum Start<'a> {
    /// Nothing to draw over. No lengths are shown until a scale is set.
    Empty,
    /// Nothing to draw over, on a floor of this size in metres.
    Sized { width: f64, height: f64 },
    /// A picture. Its scale is set afterwards, or never.
    Picture(&'a Picture),
}

/// Every plan in the order the person gave. New ones come last.
pub fn in_order(doc: &Document) -> Vec<&FloorPlan> {
    let mut all: Vec<&FloorPlan> = doc.floor_plans.iter().collect();
    all.sort_by(|a, b| a.order.unwrap_or(f64::MAX).total_cmp(&b.order.unwrap_or(f64::MAX)));
    all
}

/// The floor a plan is of, when it is still there.
pub fn floor<'a>(doc: &'a Document, plan: &FloorPlan) -> Option<&'a Location> {
    doc.locations.get(plan.location_id.as_ref()?.as_str())
}

/// Its floor with the places round it, such as "Harbour/Floor 1".
pub fn title(doc: &Document, plan: &FloorPlan) -> String {
    match floor(doc, plan) {
        Some(floor) => places::path(doc, &floor.id),
        None => "Floor without a name".into(),
    }
}

/// Its floor alone, such as "Floor 1".
pub fn name(doc: &Document, plan: &FloorPlan) -> String {
    let name = floor(doc, plan).map(|l| l.name.trim()).filter(|n| !n.is_empty());
    name.unwrap_or("Floor without a name").to_owned()
}

/// The places round a floor from the outermost, such as "Harbour, North wing". Nothing when
/// there are none.
pub fn round(doc: &Document, floor: &Id) -> String {
    let chain = location_chain(doc, floor);
    let names: Vec<&str> = chain[..chain.len().saturating_sub(1)].iter().map(|l| l.name.trim()).collect();
    names.join(", ")
}

/// Its floor first, as that is what tells it apart, with the places round it after that:
/// "Floor 1 (Harbour)".
pub fn label(doc: &Document, floor: &Id) -> String {
    let name = doc.locations.get(floor.as_str()).map(|l| l.name.trim()).unwrap_or_default();
    match round(doc, floor) {
        around if around.is_empty() => name.to_owned(),
        around => format!("{name} ({around})"),
    }
}

/// What a plan stands under where several buildings are listed: the building its floor is
/// in, or whatever that is in.
pub fn building<'a>(doc: &'a Document, plan: &FloorPlan) -> Option<&'a Location> {
    let floor = floor(doc, plan)?;
    let chain = location_chain(doc, &floor.id);
    let round = &chain[..chain.len().saturating_sub(1)];
    round.iter().rev().find(|l| l.kind == LocationKind::Building).or(round.last()).copied()
}

fn plan<'a>(doc: &'a Document, id: &Id) -> Result<&'a FloorPlan, Refusal> {
    doc.floor_plans.get(id.as_str()).ok_or(Refusal::NoPlan)
}

/// Adds a plan of a floor, after the others. A floor may have several.
pub fn add(doc: &mut Document, floor: Option<&Id>, start: Start) -> Result<Id, Refusal> {
    if doc.floor_plans.len() >= MOST_PLANS {
        return Err(Refusal::TooManyPlans);
    }
    if floor.is_some_and(|id| !doc.locations.contains(id.as_str())) {
        return Err(Refusal::NoPlace);
    }
    let mut plan = FloorPlan::new(floor.cloned(), EMPTY.0, EMPTY.1);
    match start {
        Start::Empty => {}
        Start::Sized { width, height } => {
            likely(&[width, height], (width, height))?;
            (plan.width, plan.height) = (width * PER_METRE, height * PER_METRE);
            plan.metres_per_unit = Some(1. / PER_METRE);
        }
        Start::Picture(picture) => {
            doc.room_for([picture])?;
            (plan.width, plan.height) = (picture.width.into(), picture.height.into());
            plan.picture = Some(PlanPicture::new(picture.id.clone()));
        }
    }
    let last = doc.floor_plans.iter().filter_map(|p| p.order).fold(-1., f64::max);
    plan.order = Some(last + 1.);
    if let Start::Picture(picture) = start {
        doc.add_picture(picture);
    }
    let id = plan.id.clone();
    doc.floor_plans.insert(plan);
    Ok(id)
}

fn likely(sides: &[f64], (width, height): (f64, f64)) -> Result<(), Refusal> {
    if sides.iter().all(|side| LIKELY.contains(side)) {
        return Ok(());
    }
    let show = |n| units::show(n, LengthUnit::Metres);
    Err(Refusal::Unlikely(format!("{} by {}", show(width), show(height))))
}

/// An empty floor to begin with, in metres. It is easily made larger or smaller.
pub const FIRST: (f64, f64) = (20., 15.);
/// The same for whoever thinks in feet: 60 by 50.
pub const FIRST_IN_FEET: (f64, f64) = (60. * 0.3048, 50. * 0.3048);

/// Begins an empty floor at once: of the first floor of the design that has no plan, or else
/// of a new one. Which floor it is and how large can be said afterwards.
pub fn begin(doc: &mut Document, (width, height): (f64, f64)) -> Result<Id, Refusal> {
    let start = Start::Sized { width, height };
    let free = |id: &Id| !doc.floor_plans.iter().any(|p| p.location_id.as_ref() == Some(id));
    let floor = floors_to_choose(doc).into_iter().map(|c| c.id).find(free);
    if doc.floor_plans.len() >= MOST_PLANS {
        return Err(Refusal::TooManyPlans);
    }
    let floor = floor.unwrap_or_else(|| new_floor(doc, None));
    add(doc, Some(&floor), start)
}

/// Adds a floor to the places of the design. Without a name it is the next number. It is in
/// the building there is, when there is only one.
pub fn new_floor(doc: &mut Document, name: Option<&str>) -> Id {
    let taken = |name: &str| doc.locations.iter().any(|l| l.name.trim().eq_ignore_ascii_case(name));
    let next = || (1..).map(|n| format!("Floor {n}")).find(|n| !taken(n)).unwrap_or_default();
    let name = name.map(str::trim).filter(|n| !n.is_empty()).map_or_else(next, str::to_owned);
    let only = |kind: LocationKind| {
        let mut all = doc.locations.iter().filter(|l| l.kind == kind);
        all.next().filter(|_| all.next().is_none()).map(|l| l.id.clone())
    };
    let parent_id = only(LocationKind::Building).or_else(|| only(LocationKind::Site));
    let floor = Location { parent_id, ..Location::new(name, LocationKind::Floor) };
    let id = floor.id.clone();
    doc.locations.insert(floor);
    id
}

/// How many units there are to a metre, when a floor has a scale.
pub fn metre(plan: &FloorPlan) -> Option<f64> {
    plan.metres_per_unit.filter(|m| *m > 0.).map(|m| 1. / m)
}

/// How wide and deep a floor is in metres, when it has a scale.
pub fn size_of(plan: &FloorPlan) -> Option<(f64, f64)> {
    let metres = plan.metres_per_unit.filter(|m| *m > 0.)?;
    Some((plan.width * metres, plan.height * metres))
}

/// Makes the sheet of a floor wider or deeper. What is on it stays where it is, also what is
/// outside then: that is still shown.
pub fn set_size(doc: &mut Document, id: &Id, width: f64, height: f64) -> Result<(), Refusal> {
    let metres = plan(doc, id)?.metres_per_unit.filter(|m| *m > 0.).ok_or(Refusal::NoScale)?;
    likely(&[width, height], (width, height))?;
    let long = |n: f64| (n / metres).clamp(1., MAX_COORD);
    doc.floor_plans.update(id.as_str(), |p| (p.width, p.height) = (long(width), long(height)));
    Ok(())
}

/// Says which floor a plan is of.
pub fn set_floor(doc: &mut Document, id: &Id, floor: Option<&Id>) -> Result<(), Refusal> {
    if floor.is_some_and(|id| !doc.locations.contains(id.as_str())) {
        return Err(Refusal::NoPlace);
    }
    doc.floor_plans.update(id.as_str(), |p| p.location_id = floor.cloned()).ok_or(Refusal::NoPlan)
}

/// Puts a plan before another one, or last.
pub fn move_before(doc: &mut Document, id: &Id, before: Option<&Id>) -> Result<(), Refusal> {
    plan(doc, id)?;
    let mut order: Vec<Id> = in_order(doc).into_iter().map(|p| p.id.clone()).collect();
    if before == Some(id) {
        return Ok(());
    }
    order.retain(|other| other != id);
    let at = before.and_then(|b| order.iter().position(|other| other == b)).unwrap_or(order.len());
    order.insert(at, id.clone());
    for (n, id) in order.iter().enumerate() {
        doc.floor_plans.update(id.as_str(), |p| p.order = Some(n as f64));
    }
    Ok(())
}

/// A choice of a list, best first, with a reason for its place.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub id: Id,
    /// With the places round it after its own name.
    pub name: String,
    pub reason: String,
}

/// Every floor a new plan may be of. Those without a plan come first.
pub fn floors_to_choose(doc: &Document) -> Vec<Choice> {
    let mut all: Vec<(u8, Choice)> = Vec::new();
    for (id, _) in places::paths(doc) {
        let Some(place) = doc.locations.get(id.as_str()).filter(|l| l.kind == LocationKind::Floor) else {
            continue;
        };
        let has = doc.floor_plans.iter().any(|p| p.location_id.as_ref() == Some(&place.id));
        let (rank, reason) = if has { (1, "Has a plan already") } else { (0, "Has no plan yet") };
        all.push((rank, Choice { name: label(doc, &id), id, reason: reason.into() }));
    }
    all.sort_by_key(|(rank, _)| *rank);
    all.into_iter().map(|(_, choice)| choice).collect()
}

/// How large a whole floor is with a scale, in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sized {
    pub metres_per_unit: f64,
    pub width: f64,
    pub height: f64,
}

/// What the scale would be if two points were so many metres apart. Changes nothing, so that
/// the size of the floor can be shown while somebody types.
pub fn scale_of(doc: &Document, id: &Id, a: Point, b: Point, metres: f64) -> Result<Sized, Refusal> {
    let plan = plan(doc, id)?;
    let (long, sheet) = (away(a, b), plan.width.max(plan.height));
    // A click beside the point is off by about a thousandth of the sheet.
    if !long.is_finite() || long < sheet / 1000. {
        return Err(Refusal::TooClose);
    }
    let per_unit = metres / long;
    let (width, height) = (plan.width * per_unit, plan.height * per_unit);
    likely(&[width.max(height)], (width, height))?;
    Ok(Sized { metres_per_unit: per_unit, width, height })
}

/// Sets the scale from two points and the length between them. Nothing on the plan moves.
pub fn set_scale(doc: &mut Document, id: &Id, a: Point, b: Point, metres: f64) -> Result<Sized, Refusal> {
    let sized = scale_of(doc, id, a, b, metres)?;
    doc.floor_plans.update(id.as_str(), |p| p.metres_per_unit = Some(sized.metres_per_unit));
    Ok(sized)
}

/// Takes the scale away again, and with it all lengths.
pub fn clear_scale(doc: &mut Document, id: &Id) -> Result<(), Refusal> {
    doc.floor_plans.update(id.as_str(), |p| p.metres_per_unit = None).ok_or(Refusal::NoPlan)
}

/// Says which way north is, in degrees clockwise from the top of the sheet, or that nobody knows.
pub fn set_north(doc: &mut Document, id: &Id, degrees: Option<f64>) -> Result<(), Refusal> {
    let north =
        degrees.filter(|d| d.is_finite()).map(|d| d.rem_euclid(360.)).map(|d| if d < 360. { d } else { 0. });
    doc.floor_plans.update(id.as_str(), |p| p.north = north).ok_or(Refusal::NoPlan)
}

/// How far apart two points are, in metres. `None` without a scale.
pub fn metres(plan: &FloorPlan, a: Point, b: Point) -> Option<f64> {
    Some(away(a, b) * plan.metres_per_unit?)
}

/// How a picture came to lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lies {
    /// Over all of the sheet, as the first one there.
    Whole,
    /// Exactly where the one before it was.
    Same,
    /// Where the one before it was, but its proportions are others. It should be looked at,
    /// and perhaps be lined up by two points.
    Check,
}

/// Lays a picture under a plan, in the place of the one that is there. Rooms, devices and the
/// scale stay as they are.
pub fn set_picture(doc: &mut Document, id: &Id, picture: &Picture) -> Result<Lies, Refusal> {
    let plan = plan(doc, id)?;
    let mut without = doc.clone();
    without.floor_plans.update(id.as_str(), |p| p.picture = None);
    without.room_for([picture])?;
    let (wide, high) = (f64::from(picture.width), f64::from(picture.height));
    let old = plan.picture.as_ref().and_then(|lies| Some((lies, size(doc, &lies.picture_id)?)));
    let lies = match old {
        Some((lies, (was_wide, was_high))) => {
            // By its width, about its top left corner, as a plan drawn anew mostly gets longer
            // at the bottom, where its title is.
            let scale = lies.scale * was_wide / wide;
            let same = (was_high * lies.scale - high * scale).abs() <= was_high * lies.scale * 0.005;
            let new = PlanPicture { picture_id: picture.id.clone(), scale, ..lies.clone() };
            (new, if same { Lies::Same } else { Lies::Check })
        }
        None => {
            let empty = plan.metres_per_unit.is_none()
                && !doc.room_outlines.iter().any(|o| o.floor_plan_id == *id)
                && !doc.spots.iter().any(|s| s.floor_plan_id == *id);
            if empty {
                doc.floor_plans.update(id.as_str(), |p| (p.width, p.height) = (wide, high));
                (PlanPicture::new(picture.id.clone()), Lies::Whole)
            } else {
                let scale = (plan.width / wide).min(plan.height / high);
                let new = PlanPicture {
                    x: (plan.width - wide * scale) / 2.,
                    y: (plan.height - high * scale) / 2.,
                    scale,
                    ..PlanPicture::new(picture.id.clone())
                };
                (new, Lies::Check)
            }
        }
    };
    doc.add_picture(picture);
    doc.floor_plans.update(id.as_str(), |p| p.picture = Some(lies.0));
    Ok(lies.1)
}

/// Takes the picture away. All that is drawn over it stays.
pub fn remove_picture(doc: &mut Document, id: &Id) -> Result<(), Refusal> {
    doc.floor_plans.update(id.as_str(), |p| p.picture = None).ok_or(Refusal::NoPlan)
}

/// Lines a picture up by two points: what is at `from` on the plan now comes to lie at `to`.
/// It is moved, turned and made larger or smaller, but never pulled out of shape.
pub fn line_up(doc: &mut Document, id: &Id, from: [Point; 2], to: [Point; 2]) -> Result<(), Refusal> {
    let plan = plan(doc, id)?;
    let least = plan.width.max(plan.height) / 1000.;
    let (was, is) = (away(from[0], from[1]), away(to[0], to[1]));
    if !(was.is_finite() && is.is_finite()) || was < least || is < least {
        return Err(Refusal::TooClose);
    }
    let way = |[a, b]: [Point; 2]| (b.y - a.y).atan2(b.x - a.x);
    let (turn, larger) = (way(to) - way(from), is / was);
    let (sin, cos) = turn.sin_cos();
    doc.floor_plans.update(id.as_str(), |p| {
        let Some(lies) = &mut p.picture else { return };
        let (x, y) = ((lies.x - from[0].x) * larger, (lies.y - from[0].y) * larger);
        let at = sane(Point { x: to[0].x + x * cos - y * sin, y: to[0].y + x * sin + y * cos });
        (lies.x, lies.y) = (at.x, at.y);
        lies.scale = (lies.scale * larger).clamp(1e-6, 1e6);
        let whole = (lies.turn.unwrap_or(0.) + turn.to_degrees()).rem_euclid(360.);
        // What is left of a turn that was none is rounding.
        lies.turn = Some(whole).filter(|t| *t > 1e-7 && *t < 360. - 1e-7);
    });
    Ok(())
}

/// The size of a picture in its own pixels, from its entry, whatever kind that is.
fn size(doc: &Document, picture: &Id) -> Option<(f64, f64)> {
    let entry = doc.assets.iter().find(|entry| entry["id"].as_str() == Some(picture.as_str()))?;
    let side = |name: &str| entry[name].as_f64().filter(|n| *n >= 1. && *n <= MAX_COORD);
    Some((side("width")?, side("height")?))
}

/// The corners of the picture on the plan, clockwise from its own top left.
pub fn picture_corners(doc: &Document, plan: &FloorPlan) -> Option<[Point; 4]> {
    let lies = plan.picture.as_ref()?;
    let (x, y) = size(doc, &lies.picture_id)?;
    Some([(0., 0.), (x, 0.), (x, y), (0., y)].map(|(x, y)| lies.onto_plan(Point { x, y })))
}

/// All there is to see of a plan: the sheet, the picture and the rooms. Things are placed
/// inside this, so none is ever lost far out.
pub fn bounds(doc: &Document, plan: &FloorPlan) -> Rect {
    let dot = |p: Point| Rect { x: p.x, y: p.y, width: 0., height: 0. };
    let sheet = Rect { x: 0., y: 0., width: plan.width, height: plan.height };
    let rooms = doc.room_outlines.iter().filter(|o| o.floor_plan_id == plan.id).filter_map(|o| o.bounds());
    let picture = picture_corners(doc, plan).into_iter().flatten().map(|p| dot(sane(p)));
    rooms.chain(picture).fold(sheet, |all, one| all.union(&one))
}
