//! Putting devices and racks on plans, moving them, and what is not placed yet.

use std::collections::{HashMap, HashSet};

use nexmap_model::{Device, DeviceType, Document, Id, Point, Rect, RoomOutline, Spot, SpotKind, SpotThing};
use nexmap_plan::{
    colour::location_chain,
    places,
    text::{natural_cmp, type_label},
};
use nexmap_rack::gear::{is_pdu, kind_label};

use crate::{
    Refusal, plans, sane, shape,
    written::{self, Homes},
};

/// What a room on the plan says about where a thing belongs. Nothing of it is done unasked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offer {
    /// It belongs there already, or it does not stand in a room that has a name.
    Nothing,
    /// It has no place yet, so it may get this one.
    Set(Id),
    /// Its place is one round this room, such as the floor, so this says it more exactly.
    Narrow { from: Id, to: Id },
    /// It is said to be somewhere else.
    Change { from: Id, to: Id },
    /// Words say that it is somewhere else, in what is no place of the design.
    Said { words: String, to: Id },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub spot: Id,
    pub offer: Offer,
}

/// What a device is: its type, but for a power strip and a transfer switch, which files keep as a UPS.
pub fn kind_of(device: &Device) -> &str {
    if is_pdu(device) { kind_label(device) } else { type_label(&device.device_type) }
}

/// What a thing is called.
pub fn name(doc: &Document, what: &SpotThing) -> String {
    let own = match what.kind {
        SpotKind::Device => doc.devices.get(what.id.as_str()).map(|d| (&d.name, kind_of(d))),
        SpotKind::Rack => doc.racks.get(what.id.as_str()).map(|r| (&r.name, "Rack")),
        SpotKind::Other(_) => None,
    };
    match own {
        Some((name, _)) if !name.trim().is_empty() => name.trim().to_owned(),
        Some((_, kind)) => kind.to_owned(),
        None => String::new(),
    }
}

/// Whether a thing is written down to be in a place, or in something that is in it.
pub fn belongs(doc: &Document, what: &SpotThing, room: &Id) -> bool {
    Homes::new(doc).belongs(what, room)
}

/// The devices of a room, with those in its racks.
pub fn devices_in(doc: &Document, room: &Id) -> Vec<Id> {
    let homes = Homes::new(doc);
    let here = |d: &&Device| {
        homes.belongs(&SpotThing::device(d.id.clone()), room)
            || doc.rack_of(d).is_some_and(|rack| homes.belongs(&SpotThing::rack(rack.id.clone()), room))
    };
    doc.devices.iter().filter(here).map(|d| d.id.clone()).collect()
}

/// What to ask about a thing that stands at a point of a plan.
pub fn offer(doc: &Document, what: &SpotThing, plan: &Id, at: Point) -> Offer {
    let room = doc.outline_at(plan, at).and_then(|o| o.location_id.as_ref());
    let Some(to) = room.filter(|id| doc.locations.contains(id.as_str())) else { return Offer::Nothing };
    let named;
    let from = match (written::given(doc, what), written::words(doc, what)) {
        (Some(from), _) => from,
        (None, None) => return Offer::Set(to.clone()),
        // Two rooms may have one name, and then it is the one that it stands in.
        (None, Some(words)) if places::is_named(doc, to, words) => return Offer::Nothing,
        (None, Some(words)) => {
            named = places::Names::of(doc);
            match named.find(words) {
                Some(from) => from,
                None => return Offer::Said { words: words.to_owned(), to: to.clone() },
            }
        }
    };
    let within = |inner: &Id, outer: &Id| location_chain(doc, inner).iter().any(|l| l.id == *outer);
    if within(from, to) {
        Offer::Nothing
    } else if within(to, from) {
        Offer::Narrow { from: from.clone(), to: to.clone() }
    } else {
        Offer::Change { from: from.clone(), to: to.clone() }
    }
}

/// Does what was offered: writes down that a thing is in a room. A rack takes its turn there
/// as in the rack designer.
pub fn accept(doc: &mut Document, what: &SpotThing, room: &Id) -> Result<(), Refusal> {
    if !doc.locations.contains(room.as_str()) {
        return Err(Refusal::NoPlace);
    }
    if !doc.has_thing(what) {
        return Err(Refusal::NoThing);
    }
    if what.kind == SpotKind::Rack {
        nexmap_rack::areas::put(doc, std::slice::from_ref(&what.id), Some(room), None);
    } else {
        doc.devices.update(what.id.as_str(), |d| d.location_id = Some(room.clone()));
    }
    Ok(())
}

fn may_stand(doc: &Document, what: &SpotThing) -> Result<(), Refusal> {
    if !doc.has_thing(what) {
        return Err(Refusal::NoThing);
    }
    let device = doc.devices.get(what.id.as_str()).filter(|_| what.kind == SpotKind::Device);
    match device.and_then(|d| doc.rack_of(d)) {
        Some(rack) => Err(Refusal::InRack {
            device: name(doc, what),
            rack: name(doc, &SpotThing::rack(rack.id.clone())),
        }),
        None => Ok(()),
    }
}

/// Keeps a point on what there is to see of the plan.
pub(crate) fn inside(all: Rect, p: Point) -> Point {
    let p = sane(p);
    Point { x: p.x.clamp(all.x, all.x + all.width), y: p.y.clamp(all.y, all.y + all.height) }
}

/// Puts a thing on a plan. One that stands somewhere already, on this plan or on another,
/// goes from there, as there is only one of it.
pub fn put(doc: &mut Document, plan: &Id, what: &SpotThing, at: Point) -> Result<Placed, Refusal> {
    let own = doc.floor_plans.get(plan.as_str()).ok_or(Refusal::NoPlan)?;
    may_stand(doc, what)?;
    let at = inside(plans::bounds(doc, own), at);
    let old = doc.spot_of(what).cloned();
    let spot = match old {
        Some(old) => Spot { floor_plan_id: plan.clone(), x: at.x, y: at.y, ..old },
        None => Spot::new(plan.clone(), SpotThing::new(what.kind.clone(), what.id.clone()), at),
    };
    let id = spot.id.clone();
    doc.spots.insert(spot);
    let offer = offer(doc, what, plan, at);
    // Words that name the room it stands in now mean that very room.
    let room = doc.outline_at(plan, at).and_then(|o| o.location_id.clone());
    if let Some(room) = room.filter(|_| offer == Offer::Nothing)
        && written::words(doc, what).is_some()
    {
        accept(doc, what, &room)?;
    }
    Ok(Placed { spot: id, offer })
}

/// What came of [`settle`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settled {
    /// How many of those that stand in the room belong there now.
    pub here: usize,
    /// Those that are said to be in another room. Nobody has asked about them yet.
    pub elsewhere: Vec<SpotThing>,
}

/// Writes down the room of an outline for what stands in it, if no other is written there, and
/// for all whose words mean that room.
pub fn settle(doc: &mut Document, outline: &Id) -> Settled {
    let mut done = Settled::default();
    let Some(drawn) = doc.room_outlines.get(outline.as_str()) else { return done };
    let (plan, room) = (drawn.floor_plan_id.clone(), drawn.location_id.clone());
    let Some(room) = room.filter(|id| doc.locations.contains(id.as_str())) else { return done };
    written::take_up(doc, &room);
    let inside = |s: &&Spot| {
        s.floor_plan_id == plan
            && doc.is_standing(s)
            && doc.outline_at(&plan, s.at()).is_some_and(|o| o.id == *outline)
    };
    let here: Vec<Spot> = doc.spots.iter().filter(inside).cloned().collect();
    for spot in here {
        let missing = match offer(doc, &spot.what, &plan, spot.at()) {
            Offer::Nothing => written::words(doc, &spot.what).is_some(),
            Offer::Set(_) | Offer::Narrow { .. } => true,
            Offer::Change { .. } | Offer::Said { .. } => {
                done.elsewhere.push(spot.what);
                continue;
            }
        };
        if !missing || accept(doc, &spot.what, &room).is_ok() {
            done.here += 1;
        }
    }
    done
}

/// Moves what was chosen together, and stops where the first of them reaches the edge, so
/// that they stay as they are to each other.
pub fn move_by(doc: &mut Document, spots: &HashSet<Id>, by: Point) {
    let own: Vec<Spot> = spots.iter().filter_map(|id| doc.spots.get(id.as_str())).cloned().collect();
    let mut areas: HashMap<&Id, Rect> = HashMap::new();
    let mut by = sane(by);
    for spot in &own {
        let Some(plan) = doc.floor_plans.get(spot.floor_plan_id.as_str()) else { continue };
        let all = *areas.entry(&spot.floor_plan_id).or_insert_with(|| plans::bounds(doc, plan));
        // One that is outside already may at least stay where it is.
        by.x = by.x.clamp((all.x - spot.x).min(0.), (all.x + all.width - spot.x).max(0.));
        by.y = by.y.clamp((all.y - spot.y).min(0.), (all.y + all.height - spot.y).max(0.));
    }
    for spot in &own {
        doc.spots.update(spot.id.as_str(), |s| (s.x, s.y) = (s.x + by.x, s.y + by.y));
    }
}

/// Turns things so that their front looks so many degrees clockwise from down the sheet.
pub fn turn(doc: &mut Document, spots: &HashSet<Id>, degrees: f64) {
    if !degrees.is_finite() {
        return;
    }
    let degrees = degrees.rem_euclid(360.);
    for id in spots {
        doc.spots.update(id.as_str(), |s| s.turn = Some(if degrees < 360. { degrees + 0. } else { 0. }));
    }
}

/// Takes things off their plans. They stay in the project, and are not placed any more.
pub fn take_away(doc: &mut Document, spots: &HashSet<Id>) {
    doc.spots.retain(|s| !spots.contains(&s.id));
}

/// What stands over those at the end of the list: they are nothing one can walk up to.
pub const NOWHERE: &str = "Not on a floor";

/// Something that is on no plan yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Waiting {
    pub what: SpotThing,
    pub name: String,
    /// Such as "Camera" or "Rack".
    pub kind: String,
    /// Why it is where it is in the list.
    pub reason: String,
    /// Where it is said to be, in full, or nothing.
    pub path: String,
    /// It usually stands nowhere, so it is not counted as missing. It can be placed all the
    /// same.
    pub nowhere: bool,
}

/// Things that stand nowhere, as they are bought by the month or run on something else. They
/// can be placed all the same.
fn has_no_body(kind: &DeviceType) -> bool {
    use DeviceType::*;
    matches!(
        kind,
        Isp | Cloud
            | Vm
            | Container
            | Vpc
            | CloudSubnet
            | InternetGateway
            | NatGateway
            | RouteTable
            | SecurityGroup
            | VpnGateway
            | Kubernetes
            | ManagedDb
            | ObjectStorage
            | WebApp
            | ApiGateway
            | Serverless
            | Queue
            | MessageBroker
            | Cache
            | Cdn
            | Dns
            | Identity
            | SecretStore
            | Monitoring
            | MailServer
            | Repository
    )
}

/// Everything that is on no plan, with what belongs nearest to this plan, or to one room of
/// it, first. What is in a rack is not in the list, as it stands where its rack does.
pub fn not_placed(doc: &Document, plan: Option<&Id>, room: Option<&Id>) -> Vec<Waiting> {
    let placed: HashSet<(&SpotKind, &Id)> = doc
        .spots
        .iter()
        .filter(|s| doc.floor_plans.contains(s.floor_plan_id.as_str()))
        .map(|s| (&s.what.kind, &s.what.id))
        .collect();
    let floor = plan.and_then(|id| doc.floor_plans.get(id.as_str())).and_then(|p| p.location_id.as_ref());
    let building = floor.and_then(|f| places::parent(doc, f));
    // How near a place is, and why, each worked out once.
    let mut near: HashMap<Id, (u8, String, String)> = HashMap::new();
    let homes = Homes::new(doc);
    let mut nearness = |what: &SpotThing| match homes.of(what) {
        None => match written::words(doc, what) {
            // Its room is known by name, and only has to be drawn.
            Some(words) => (3, format!("In {words}"), String::new()),
            None => (3, "No place yet".to_owned(), String::new()),
        },
        Some(id) => near
            .entry(id.clone())
            .or_insert_with(|| {
                let chain = location_chain(doc, id);
                let within = |outer: Option<&Id>| outer.is_some_and(|o| chain.iter().any(|l| l.id == *o));
                let own = doc.locations.get(id.as_str()).map_or("", |l| l.name.trim());
                let rank = match () {
                    () if within(room) => 0,
                    () if within(floor) => 1,
                    () if within(building) => 2,
                    () => 4,
                };
                (rank, format!("In {own}"), places::path(doc, id))
            })
            .clone(),
    };
    let mut all: Vec<(u8, Waiting)> = Vec::new();
    for rack in doc.racks.iter().filter(|r| !placed.contains(&(&SpotKind::Rack, &r.id))) {
        let what = SpotThing::rack(rack.id.clone());
        let (rank, reason, path) = nearness(&what);
        all.push((
            rank,
            Waiting { name: name(doc, &what), what, kind: "Rack".into(), reason, path, nowhere: false },
        ));
    }
    let free = |d: &&Device| !placed.contains(&(&SpotKind::Device, &d.id)) && doc.rack_of(d).is_none();
    for device in doc.devices.iter().filter(free) {
        let what = SpotThing::device(device.id.clone());
        let (rank, reason, path) = nearness(&what);
        let nowhere = has_no_body(&device.device_type);
        let rank = if nowhere { 5 } else { rank };
        let kind = kind_of(device).to_owned();
        all.push((rank, Waiting { name: name(doc, &what), what, kind, reason, path, nowhere }));
    }
    let is_device = |w: &Waiting| w.what.kind == SpotKind::Device;
    all.sort_by(|(a, x), (b, y)| {
        (a, is_device(x)).cmp(&(b, is_device(y))).then_with(|| natural_cmp(&x.name, &y.name))
    });
    all.into_iter().map(|(_, waiting)| waiting).collect()
}

/// What came of [`put_all`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Filled {
    /// New spots, to select.
    pub spots: Vec<Id>,
    /// How many had no room any more without lying on top of each other. They are still not
    /// placed.
    pub left: usize,
}

/// Puts everything that belongs to a room and is not placed yet into its outlines on a plan:
/// in rows, racks first, inside the walls, and clear of each other and of what is there.
/// `size` is how large something is drawn, in units of the plan.
pub fn put_all(
    doc: &mut Document,
    plan: &Id,
    room: &Id,
    size: &dyn Fn(&SpotThing) -> f64,
) -> Result<Filled, Refusal> {
    if !doc.floor_plans.contains(plan.as_str()) {
        return Err(Refusal::NoPlan);
    }
    if !doc.locations.contains(room.as_str()) {
        return Err(Refusal::NoPlace);
    }
    let own = |o: &&RoomOutline| o.floor_plan_id == *plan && o.location_id.as_ref() == Some(room);
    let mut outlines: Vec<&RoomOutline> = doc.room_outlines.iter().filter(own).collect();
    if outlines.is_empty() {
        return Err(Refusal::NoOutline);
    }
    outlines.sort_by(|a, b| b.area().total_cmp(&a.area()));
    let homes = Homes::new(doc);
    let belongs = |w: &Waiting| !w.nowhere && homes.belongs(&w.what, room);
    let mut waiting: Vec<Waiting> =
        not_placed(doc, Some(plan), Some(room)).into_iter().filter(belongs).collect();
    // Racks first, then all of one kind beside each other.
    waiting.sort_by(|a, b| {
        let key = |w: &Waiting| (w.what.kind == SpotKind::Device, w.kind.clone());
        key(a).cmp(&key(b)).then_with(|| natural_cmp(&a.name, &b.name))
    });
    let side = |what: &SpotThing| Some(size(what)).filter(|n| n.is_finite() && *n > 0.).unwrap_or(1.);
    let sized: Vec<(SpotThing, f64)> = waiting.into_iter().map(|w| (w.what.clone(), side(&w.what))).collect();
    let there: Vec<Rect> = doc
        .spots
        .iter()
        .filter(|s| s.floor_plan_id == *plan && doc.is_standing(s))
        .map(|s| square(s.at(), side(&s.what)))
        .collect();
    let mut best: Vec<Option<Point>> = Vec::new();
    let mut most = None;
    // As much air as there is room for. The last try is no grid any more: a quarter of a thing
    // at a time, which finds the gaps between what is there.
    // Where there is room enough, the top is left to the name of the room.
    let largest = sized.iter().map(|(_, side)| *side).fold(0., f64::max);
    let name = outlines[0].bounds().map(|b| Rect { height: (largest * 0.9).min(b.height), ..b });
    let below: Vec<Rect> = there.iter().copied().chain(name).collect();
    let tries = [(2., &below), (1., &below), (0.6, &below)];
    let others = [1., 0.6, 0.3, 0.1, 0., -0.75].map(|air| (air, &there));
    for (air, there) in tries.into_iter().chain(others) {
        let tried = rows(&outlines, there, &sized, air);
        let count = tried.iter().flatten().count();
        if most.is_none_or(|m| count > m) {
            (best, most) = (tried, Some(count));
        }
        if count == sized.len() {
            break;
        }
    }
    let mut filled = Filled::default();
    for ((what, _), at) in sized.into_iter().zip(best) {
        match at {
            Some(at) => {
                // In a damaged design it may still be said to stand on a floor that is gone.
                doc.spots.retain(|s| !s.what.is(&what));
                let spot = Spot::new(plan.clone(), what, at);
                filled.spots.push(spot.id.clone());
                doc.spots.insert(spot);
            }
            None => filled.left += 1,
        }
    }
    Ok(filled)
}

fn square(middle: Point, side: f64) -> Rect {
    Rect { x: middle.x - side / 2., y: middle.y - side / 2., width: side, height: side }
}

/// Places looked at in one room at most.
const MOST_PLACES: f64 = 40_000.;

/// Finds each its place in rows from the top left, or none.
fn rows(
    outlines: &[&RoomOutline],
    there: &[Rect],
    things: &[(SpotThing, f64)],
    air: f64,
) -> Vec<Option<Point>> {
    let mut taken: Vec<Rect> = there.to_vec();
    let mut out: Vec<Option<Point>> = vec![None; things.len()];
    for outline in outlines {
        let Some(b) = outline.bounds() else { continue };
        let mut next = 0;
        while next < things.len() {
            // All of one size that follow each other share their rows.
            let side = things[next].1;
            let same = things[next..].iter().take_while(|t| t.1 == side).count();
            let group = next..next + same;
            next += same;
            let mut waiting = group.filter(|i| out[*i].is_none()).collect::<Vec<_>>().into_iter().peekable();
            if waiting.peek().is_none() || side > b.width || side > b.height {
                continue;
            }
            let mut step = side * (1. + air);
            let many = (b.width / step) * (b.height / step);
            if many > MOST_PLACES {
                step *= (many / MOST_PLACES).sqrt();
            }
            let count = |long: f64| ((long - side) / step + 1e-9).floor() as usize + 1;
            // What is left over goes to both sides.
            let start = |from: f64, long: f64, n: usize| from + (long - (n - 1) as f64 * step) / 2.;
            let (columns, lines) = (count(b.width), count(b.height));
            let (left, top) = (start(b.x, b.width, columns), start(b.y, b.height, lines));
            'places: for line in 0..lines {
                for column in 0..columns {
                    let Some(thing) = waiting.peek().copied() else { break 'places };
                    let at = Point { x: left + column as f64 * step, y: top + line as f64 * step };
                    let own = square(at, side);
                    // Two that only touch are beside each other.
                    let bare = Rect {
                        x: own.x + side * 0.005,
                        y: own.y + side * 0.005,
                        width: side * 0.99,
                        height: side * 0.99,
                    };
                    if shape::holds(outline, bare) && !taken.iter().any(|t| t.intersects(&bare)) {
                        taken.push(bare);
                        out[thing] = Some(at);
                        waiting.next();
                    }
                }
            }
        }
    }
    out
}

/// Where a thing is to be found.
#[derive(Clone, Debug, PartialEq)]
pub struct Whereabouts {
    pub plan: Id,
    pub at: Point,
    pub spot: Id,
    /// The rack it is in, when it is that which stands there.
    pub rack: Option<Id>,
}

/// Where a thing stands, or the rack it is in. `None` when that is not placed yet.
pub fn whereabouts(doc: &Document, what: &SpotThing) -> Option<Whereabouts> {
    let device = doc.devices.get(what.id.as_str()).filter(|_| what.kind == SpotKind::Device);
    let rack = device.and_then(|d| doc.rack_of(d)).map(|r| r.id.clone());
    let spot = match &rack {
        Some(rack) => doc.spot_of(&SpotThing::rack(rack.clone())),
        None => doc.spot_of(what),
    };
    let spot = spot.filter(|s| doc.is_standing(s) && doc.floor_plans.contains(s.floor_plan_id.as_str()))?;
    Some(Whereabouts { plan: spot.floor_plan_id.clone(), at: spot.at(), spot: spot.id.clone(), rack })
}
