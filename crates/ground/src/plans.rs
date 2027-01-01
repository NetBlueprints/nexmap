//! Adding plans, their order, scale and picture.

use nexmap_engine::LengthUnit;
use nexmap_model::{
    Document, FloorPlan, Id, Location, LocationKind, MAX_COORD, Picture, PlanPicture, Point, Rect, SpotKind,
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

/// Its floor alone, and with the places round it where another plan is called the same. If that
/// does not tell them apart either, they are counted.
pub fn told_apart(doc: &Document, plan: &FloorPlan) -> String {
    let own = name(doc, plan);
    let twin = doc.floor_plans.iter().any(|p| p.id != plan.id && name(doc, p) == own);
    if twin { counted(doc, plan, long(doc, plan)) } else { own }
}

/// Its floor with the places round it, counted where another plan has the same.
pub fn in_full(doc: &Document, plan: &FloorPlan) -> String {
    counted(doc, plan, long(doc, plan))
}

/// Its floor alone, for a list where the building stands over it.
pub fn beside_others(doc: &Document, plan: &FloorPlan) -> String {
    counted(doc, plan, name(doc, plan))
}

fn long(doc: &Document, plan: &FloorPlan) -> String {
    floor(doc, plan).map(|f| label(doc, &f.id)).filter(|n| !n.is_empty()).unwrap_or_else(|| name(doc, plan))
}

/// Other plans that nothing but their place in the list tells from this one.
pub fn twins<'a>(doc: &'a Document, plan: &FloorPlan) -> Vec<&'a FloorPlan> {
    let own = long(doc, plan);
    in_order(doc).into_iter().filter(|p| p.id != plan.id && long(doc, p) == own).collect()
}

fn counted(doc: &Document, plan: &FloorPlan, words: String) -> String {
    let twins = twins(doc, plan);
    if twins.is_empty() {
        return words;
    }
    let order = in_order(doc);
    let at = |id: &Id| order.iter().position(|p| p.id == *id);
    let before = twins.iter().filter(|p| at(&p.id) < at(&plan.id)).count();
    format!("{words}, plan {}", before + 1)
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
/// of a new one. Which floor it is and how large can be said afterwards. In a building that has a
/// plan with a scale it is as large as that one, and else as large as is said here.
pub fn begin(doc: &mut Document, (width, height): (f64, f64)) -> Result<Id, Refusal> {
    let id = begin_with(doc, Start::Sized { width, height })?;
    let within = |p: &FloorPlan| building(doc, p).map(|l| l.id.clone());
    let own = doc.floor_plans.get(id.as_str()).and_then(within);
    let mut others = in_order(doc).into_iter().filter(|p| p.id != id && within(p) == own);
    let size = others.find_map(|p| metre(p).map(|m| (p.width / m, p.height / m)));
    if let Some((width, height)) = size.filter(|(w, h)| LIKELY.contains(w) && LIKELY.contains(h)) {
        doc.floor_plans.update(id.as_str(), |p| {
            (p.width, p.height) = (width * PER_METRE, height * PER_METRE);
        });
    }
    Ok(id)
}

/// The same with a picture of the floor under it.
pub fn begin_over(doc: &mut Document, picture: &Picture) -> Result<Id, Refusal> {
    begin_with(doc, Start::Picture(picture))
}

fn begin_with(doc: &mut Document, start: Start) -> Result<Id, Refusal> {
    let free = |id: &Id| !doc.floor_plans.iter().any(|p| p.location_id.as_ref() == Some(id));
    let floor = floors_to_choose(doc).into_iter().map(|c| c.id).find(free);
    if doc.floor_plans.len() >= MOST_PLANS {
        return Err(Refusal::TooManyPlans);
    }
    if let Start::Picture(picture) = start {
        doc.room_for([picture])?;
    }
    let floor = floor.unwrap_or_else(|| new_floor(doc, None));
    add(doc, Some(&floor), start)
}

/// Adds a floor to the places of the design. Without a name it gets the next number. It is in
/// the building there is, when there is only one.
pub fn new_floor(doc: &mut Document, name: Option<&str>) -> Id {
    let taken = |name: &str| doc.locations.iter().any(|l| l.name.trim().eq_ignore_ascii_case(name));
    // Beside a ground floor and a first floor the next one is hardly the first.
    let from = doc.locations.iter().filter(|l| l.kind == LocationKind::Floor).count().max(1);
    let next = || (from..).map(|n| format!("Floor {n}")).find(|n| !taken(n)).unwrap_or_default();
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

/// Gives the floor of a plan another name. A plan of no floor in particular gets one with it.
pub fn rename(doc: &mut Document, id: &Id, name: &str) -> Result<(), Refusal> {
    let own = floor(doc, plan(doc, id)?).map(|l| l.id.clone());
    match own {
        Some(own) => {
            doc.locations.update(own.as_str(), |l| l.name = name.trim().to_owned());
            Ok(())
        }
        None => {
            let new = new_floor(doc, Some(name));
            set_floor(doc, id, Some(&new))
        }
    }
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

/// How high a floor is, from what people call floors. The lowest comes first where nobody has
/// said anything, as plans mostly begin with the ground floor.
fn level(name: &str) -> i32 {
    let name = name.trim().to_lowercase();
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let has = |all: &[&str]| words.iter().any(|w| all.contains(w));
    const COUNTED: [&str; 10] =
        ["first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth"];
    if has(&["ground", "lobby", "erdgeschoss", "eg", "rdc"]) {
        return 0;
    }
    if has(&["basement", "cellar", "parking", "keller", "ug"]) {
        return 200;
    }
    if let Some(n) = COUNTED.iter().position(|w| words.contains(w)) {
        return n as i32 + 1;
    }
    words.iter().find_map(|w| w.parse::<i32>().ok()).filter(|n| (0..150).contains(n)).unwrap_or(150)
}

/// Every floor a new plan may be of. Those without a plan come first, the lowest above the
/// others.
pub fn floors_to_choose(doc: &Document) -> Vec<Choice> {
    type Rank<'a> = (u8, Option<&'a Id>, i32);
    let mut all: Vec<(Rank, Choice)> = Vec::new();
    for (id, _) in places::paths(doc) {
        let Some(place) = doc.locations.get(id.as_str()).filter(|l| l.kind == LocationKind::Floor) else {
            continue;
        };
        let has = doc.floor_plans.iter().any(|p| p.location_id.as_ref() == Some(&place.id));
        let (rank, reason) = if has { (1, "Has a plan already") } else { (0, "Has no plan yet") };
        let rank = (rank, place.parent_id.as_ref(), level(&place.name));
        all.push((rank, Choice { name: label(doc, &id), id, reason: reason.into() }));
    }
    // Those of one building stay together, in the order of the names of the buildings.
    let mut buildings: Vec<_> = all.iter().map(|((_, building, _), _)| *building).collect();
    buildings.dedup();
    let nth = |building| buildings.iter().position(|b| *b == building);
    all.sort_by_key(|((rank, building, level), _)| (*rank, nth(*building), *level));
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
    sized(plan, metres / long)
}

/// How large a floor is when so many metres are one unit, if a floor can be that large.
pub fn sized(plan: &FloorPlan, metres_per_unit: f64) -> Result<Sized, Refusal> {
    let (width, height) = (plan.width * metres_per_unit, plan.height * metres_per_unit);
    likely(&[width.max(height)], (width, height))?;
    Ok(Sized { metres_per_unit, width, height })
}

/// What the scale of a plan is, from what the page under it says: how many millimetres of paper
/// one pixel of the picture is, and how many times larger the building is than the paper.
pub fn from_paper(plan: &FloorPlan, mm_per_pixel: f64, ratio: f64) -> Option<f64> {
    let metres = plan.picture.as_ref()?.scale.recip() * mm_per_pixel * ratio / 1000.;
    (metres.is_finite() && metres > 0.).then_some(metres)
}

/// How many times larger the building is than the paper, from the scale that a plan has already.
pub fn on_paper(plan: &FloorPlan, mm_per_pixel: f64) -> Option<f64> {
    let metres = plan.metres_per_unit.filter(|m| *m > 0.)?;
    let ratio = metres * 1000. * plan.picture.as_ref()?.scale / mm_per_pixel;
    (ratio.is_finite() && ratio > 0.).then_some(ratio)
}

/// Sets the scale as it was worked out before, such as by [`from_paper`].
pub fn set_metres(doc: &mut Document, id: &Id, metres_per_unit: f64) -> Result<Sized, Refusal> {
    let sized = sized(plan(doc, id)?, metres_per_unit)?;
    doc.floor_plans.update(id.as_str(), |p| p.metres_per_unit = Some(metres_per_unit));
    Ok(sized)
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
    let whole = !is_cropped(doc, plan);
    let lies = match old {
        Some((lies, (was_wide, was_high))) => {
            // By its width, about its top left corner, as a plan drawn anew mostly gets longer
            // at the bottom, where its title is.
            let scale = lies.scale * was_wide / wide;
            let same = (was_high * lies.scale - high * scale).abs() <= was_high * lies.scale * 0.005;
            let unsure = if same { lies.unsure } else { Some(true) };
            let new = PlanPicture { picture_id: picture.id.clone(), scale, unsure, ..lies.clone() };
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
                    unsure: Some(true),
                    ..PlanPicture::new(picture.id.clone())
                };
                (new, Lies::Check)
            }
        }
    };
    doc.add_picture(picture);
    doc.floor_plans.update(id.as_str(), |p| p.picture = Some(lies.0));
    // A page that is longer than the one before it is not cut off for that.
    if whole {
        let _ = whole_page(doc, id);
    }
    Ok(lies.1)
}

/// Whether the picture under a floor took the place of another, and nobody has lined it up yet.
pub fn is_unsure(plan: &FloorPlan) -> bool {
    plan.picture.as_ref().is_some_and(|lies| lies.unsure == Some(true))
}

/// Whether the picture under a floor is one that a camera may have made, so that nobody knows whether
/// it was taken straight from the front.
pub fn may_be_photo(doc: &Document, plan: &FloorPlan) -> bool {
    let own = plan.picture.as_ref().and_then(|lies| doc.picture_or_drawing(&lies.picture_id));
    own.is_some_and(|p| p.href.starts_with("data:image/jpeg"))
}

/// Says that the picture lies right as it is.
pub fn lies_right(doc: &mut Document, id: &Id) -> Result<(), Refusal> {
    let sure = |p: &mut FloorPlan| p.picture.iter_mut().for_each(|lies| lies.unsure = None);
    doc.floor_plans.update(id.as_str(), sure).ok_or(Refusal::NoPlan)
}

/// Puts back the picture that lay there before, and the sheet as large as it was. What has been
/// drawn or placed since then stays, each thing where it was over that picture.
pub fn put_back(doc: &mut Document, id: &Id, before: &FloorPlan) -> Result<(), Refusal> {
    let now = plan(doc, id)?;
    // All of the new picture is shown, and for that everything may have moved with it.
    let by = match (&now.picture, &before.picture) {
        (Some(now), Some(before)) => Point { x: now.x - before.x, y: now.y - before.y },
        _ => Point { x: 0., y: 0. },
    };
    let picture =
        before.picture.clone().map(|lies| PlanPicture { x: lies.x + by.x, y: lies.y + by.y, ..lies });
    doc.floor_plans.update(id.as_str(), |p| p.picture = picture);
    crop(doc, id, Rect { x: by.x, y: by.y, width: before.width, height: before.height })
}

/// Takes the picture away. All that is drawn over it stays.
pub fn remove_picture(doc: &mut Document, id: &Id) -> Result<(), Refusal> {
    doc.floor_plans.update(id.as_str(), |p| p.picture = None).ok_or(Refusal::NoPlan)
}

/// The points of a picture for [`line_up`], when they say to turn it by so little (or by so
/// little more than a quarter) that it is only a hand that was not steady: the second is off by
/// no more than `reach`. They say the quarter then.
pub fn not_quite([a, b]: [Point; 2], [to, too]: [Point; 2], reach: f64) -> [Point; 2] {
    let turn = (too.y - to.y).atan2(too.x - to.x) - (b.y - a.y).atan2(b.x - a.x);
    let quarter = std::f64::consts::FRAC_PI_2;
    let over = turn - (turn / quarter).round() * quarter;
    if over == 0. || over.abs() * away(a, b) > reach {
        return [a, b];
    }
    let (sin, cos) = over.sin_cos();
    let (x, y) = (b.x - a.x, b.y - a.y);
    [a, Point { x: a.x + x * cos - y * sin, y: a.y + x * sin + y * cos }]
}

/// Lines a picture up by two points: what is at `from` on the plan now comes to lie at `to`.
/// It is moved, turned and made larger or smaller, but never pulled out of shape.
pub fn line_up(doc: &mut Document, id: &Id, from: [Point; 2], to: [Point; 2]) -> Result<(), Refusal> {
    let plan = plan(doc, id)?;
    let least = plan.width.max(plan.height) / 1000.;
    let whole = !is_cropped(doc, plan);
    let (was, is) = (away(from[0], from[1]), away(to[0], to[1]));
    if !(was.is_finite() && is.is_finite()) || was < least || is < least {
        return Err(Refusal::TooClose);
    }
    let way = |[a, b]: [Point; 2]| (b.y - a.y).atan2(b.x - a.x);
    let (turn, larger) = (way(to) - way(from), is / was);
    let (sin, cos) = turn.sin_cos();
    doc.floor_plans.update(id.as_str(), |p| {
        let Some(lies) = &mut p.picture else { return };
        lies.unsure = None;
        let (x, y) = ((lies.x - from[0].x) * larger, (lies.y - from[0].y) * larger);
        let at = sane(Point { x: to[0].x + x * cos - y * sin, y: to[0].y + x * sin + y * cos });
        (lies.x, lies.y) = (at.x, at.y);
        lies.scale = (lies.scale * larger).clamp(1e-6, 1e6);
        let whole = (lies.turn.unwrap_or(0.) + turn.to_degrees()).rem_euclid(360.);
        // What is left of a turn that was none is rounding.
        lies.turn = Some(whole).filter(|t| *t > 1e-7 && *t < 360. - 1e-7);
    });
    // Nobody has cut anything off it, so nothing of it may be lost beside the sheet now.
    if whole {
        let _ = whole_page(doc, id);
    }
    Ok(())
}

/// How much of a side may be missing before a picture counts as cut off.
const EDGE: f64 = 0.005;

/// The sheet and all of the picture, also what is not shown of it.
fn page(doc: &Document, plan: &FloorPlan) -> Rect {
    let sheet = Rect { x: 0., y: 0., width: plan.width, height: plan.height };
    let corners = picture_corners(doc, plan).into_iter().flatten().map(sane);
    corners.fold(sheet, |all, p| all.union(&Rect { x: p.x, y: p.y, width: 0., height: 0. }))
}

/// Whether part of the picture lies beside the sheet, and so is not shown.
pub fn is_cropped(doc: &Document, plan: &FloorPlan) -> bool {
    let all = page(doc, plan);
    all.width > plan.width * (1. + EDGE) || all.height > plan.height * (1. + EDGE)
}

/// Cuts the sheet to a part of itself, or makes it larger. All that is on it stays where it is
/// over the picture, and is still there if it lies outside then.
pub fn crop(doc: &mut Document, id: &Id, to: Rect) -> Result<(), Refusal> {
    let plan = plan(doc, id)?;
    let least = plan.width.max(plan.height) / 100.;
    if !(to.width >= least && to.height >= least && to.x.is_finite() && to.y.is_finite()) {
        return Err(Refusal::TooSmall);
    }
    if to.width.max(to.height) > MAX_COORD {
        return Err(Refusal::TooFar);
    }
    let by = Point { x: -to.x, y: -to.y };
    each_point(doc, id, |p| Point { x: p.x + by.x, y: p.y + by.y })?;
    doc.floor_plans.update(id.as_str(), |p| {
        (p.width, p.height) = (to.width, to.height);
    });
    Ok(())
}

/// Shows all of the picture again.
pub fn whole_page(doc: &mut Document, id: &Id) -> Result<(), Refusal> {
    let plan = plan(doc, id)?;
    let all = page(doc, plan);
    let sheet = Rect { x: 0., y: 0., width: plan.width, height: plan.height };
    if all == sheet { Ok(()) } else { crop(doc, id, all) }
}

/// The other floors that show this picture, in their order.
pub fn showing<'a>(doc: &'a Document, picture: &Id, but: &Id) -> Vec<&'a FloorPlan> {
    let shows = |p: &&FloorPlan| p.picture.as_ref().is_some_and(|lies| lies.picture_id == *picture);
    in_order(doc).into_iter().filter(shows).filter(|p| p.id != *but).collect()
}

/// Another floor that is on the same page: the same picture, all of it, at the same scale.
pub fn another_of(doc: &mut Document, id: &Id) -> Result<Id, Refusal> {
    let own = plan(doc, id)?.clone();
    let picture = own.picture.as_ref().and_then(|p| doc.picture_or_drawing(&p.picture_id));
    let new = begin_with(doc, Start::Picture(&picture.ok_or(Refusal::NoPicture)?))?;
    doc.floor_plans.update(new.as_str(), |p| {
        let (Some(lies), Some(own_lies)) = (&mut p.picture, &own.picture) else { return };
        (lies.scale, lies.turn, lies.strength) = (own_lies.scale, own_lies.turn, own_lies.strength);
        (lies.x, lies.y) = (own_lies.x, own_lies.y);
        (p.width, p.height) = (own.width, own.height);
        (p.metres_per_unit, p.north) = (own.metres_per_unit, own.north);
    });
    let _ = whole_page(doc, &new);
    Ok(new)
}

/// Moves everything that is on a plan by the same rule: rooms, things and the corner of the
/// picture. If one of them would be further away than a file can say, nothing moves, as a room
/// would lose its shape.
fn each_point(doc: &mut Document, id: &Id, to: impl Fn(Point) -> Point) -> Result<(), Refusal> {
    let corners = doc.room_outlines.iter().filter(|o| o.floor_plan_id == *id).flat_map(|o| &o.corners);
    let spots = doc.spots.iter().filter(|s| s.floor_plan_id == *id).map(|s| s.at());
    let picture = plan(doc, id)?.picture.as_ref().map(|lies| Point { x: lies.x, y: lies.y });
    if corners.copied().chain(spots).chain(picture).map(&to).any(|p| sane(p) != p) {
        return Err(Refusal::TooFar);
    }
    let rooms: Vec<Id> =
        doc.room_outlines.iter().filter(|o| o.floor_plan_id == *id).map(|o| o.id.clone()).collect();
    for room in rooms {
        doc.room_outlines.update(room.as_str(), |o| o.corners.iter_mut().for_each(|p| *p = to(*p)));
    }
    let spots: Vec<Id> = doc.spots.iter().filter(|s| s.floor_plan_id == *id).map(|s| s.id.clone()).collect();
    for spot in spots {
        doc.spots.update(spot.as_str(), |s| {
            let at = to(s.at());
            (s.x, s.y) = (at.x, at.y);
        });
    }
    doc.floor_plans.update(id.as_str(), |p| {
        if let Some(lies) = &mut p.picture {
            let at = to(Point { x: lies.x, y: lies.y });
            (lies.x, lies.y) = (at.x, at.y);
        }
    });
    Ok(())
}

/// Turns a whole floor about the middle of its sheet, with all that is on it.
fn turn_all(doc: &mut Document, id: &Id, degrees: f64) -> Result<(), Refusal> {
    let plan = plan(doc, id)?;
    let (sin, cos) = match degrees.rem_euclid(360.) {
        90. => (1., 0.),
        180. => (0., -1.),
        270. => (-1., 0.),
        turn => turn.to_radians().sin_cos(),
    };
    let from = (plan.width / 2., plan.height / 2.);
    // A quarter lays the sheet on its other side. A little only turns what is on it.
    let (width, height) = if cos == 0. { (plan.height, plan.width) } else { (plan.width, plan.height) };
    let round = |n: Option<f64>| {
        let n = (n.unwrap_or(0.) + degrees).rem_euclid(360.);
        Some(n).filter(|n| *n > 1e-7 && *n < 360. - 1e-7)
    };
    each_point(doc, id, |p| {
        let (x, y) = (p.x - from.0, p.y - from.1);
        Point { x: x * cos - y * sin + width / 2., y: x * sin + y * cos + height / 2. }
    })?;
    doc.floor_plans.update(id.as_str(), |p| {
        (p.width, p.height) = (width, height);
        p.north = p.north.map(|n| round(Some(n)).unwrap_or(0.));
        if let Some(lies) = &mut p.picture {
            lies.turn = round(lies.turn);
        }
    });
    // Things look the same way in the building as before. Only a turn that one can see is
    // written down for a rack that nobody has turned.
    let spots: Vec<Id> = doc.spots.iter().filter(|s| s.floor_plan_id == *id).map(|s| s.id.clone()).collect();
    for spot in spots {
        doc.spots.update(spot.as_str(), |s| {
            if s.turn.is_some() || (cos.abs() < 0.8 && s.what.kind == SpotKind::Rack) {
                s.turn = Some(round(s.turn).unwrap_or(0.));
            }
        });
    }
    Ok(())
}

/// Turns a floor to the right by so many quarters.
pub fn turn(doc: &mut Document, id: &Id, quarters: u8) -> Result<(), Refusal> {
    turn_all(doc, id, f64::from(quarters % 4) * 90.)
}

/// By how many degrees the line between two points would have to turn to be level or upright.
pub fn lean(a: Point, b: Point) -> f64 {
    let way = (b.y - a.y).atan2(b.x - a.x).to_degrees();
    (way / 90.).round() * 90. - way
}

/// Turns a floor by as little as it takes for a line between two points to be level or upright,
/// for a page that lay crooked when it was scanned. Returns the degrees.
pub fn straighten(doc: &mut Document, id: &Id, a: Point, b: Point) -> Result<f64, Refusal> {
    let plan = plan(doc, id)?;
    let long = away(a, b);
    if !long.is_finite() || long < plan.width.max(plan.height) / 1000. {
        return Err(Refusal::TooClose);
    }
    let by = lean(a, b);
    let whole = !is_cropped(doc, plan);
    turn_all(doc, id, by)?;
    // Its corners reach further than before, and what is there is not to be cut off.
    if whole {
        let _ = whole_page(doc, id);
    }
    Ok(by)
}

/// How strongly the picture shows when nobody has said.
pub const STRENGTH: f64 = 0.6;

pub fn strength(lies: &PlanPicture) -> f64 {
    lies.strength.filter(|n| n.is_finite()).unwrap_or(STRENGTH).clamp(0., 1.)
}

pub fn set_strength(doc: &mut Document, id: &Id, strength: f64) -> Result<(), Refusal> {
    plan(doc, id)?;
    let strength = if strength.is_finite() { strength.clamp(0., 1.) } else { STRENGTH };
    doc.floor_plans.update(id.as_str(), |p| {
        if let Some(lies) = &mut p.picture {
            lies.strength = Some(strength);
        }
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

/// All there is to see of a plan: the sheet, which the picture ends with, and the rooms. Things
/// are placed inside this, so none is ever lost far out.
pub fn bounds(doc: &Document, plan: &FloorPlan) -> Rect {
    let sheet = Rect { x: 0., y: 0., width: plan.width, height: plan.height };
    let rooms = doc.room_outlines.iter().filter(|o| o.floor_plan_id == plan.id).filter_map(|o| o.bounds());
    rooms.fold(sheet, |all, one| all.union(&one))
}
