//! The way each patch cable takes: out of its port, through the managers, down
//! a side channel, and overhead to another rack.

use std::collections::HashMap;

use nexmap_engine::fit::cable::Family;
use nexmap_model::{Id, PortRef};

use super::{
    Box3, Piece, Plug, PortPlace, RackSolid, V3,
    build::{RING_HALF, Unit, has_rings, ring_places},
    v3,
};
use crate::{
    Fleet,
    cable_look::form,
    cabling::{ABOVE_MM, MANAGER_REACH, Managers, NEAR_MM},
    gear::{Side, Width},
    joining::facts,
    layout::UNIT_MM,
    placement::{Fixing, Slot},
};

/// Half the thickness of a patch cable, and the most any kind has, as so many of those.
const CABLE_MM: f32 = 3.;
const THICKEST: f64 = 1.7;
/// How much of a cable is inside its plug, so that no gap shows, and how far it goes on
/// straight when it comes out.
const INSIDE: f32 = 0.3;
const STRAIGHT: f32 = 2.;
/// Where the first cables run in front of the gear, how far apart the layers are, and how
/// many there are before they are shared. All plugs are shorter than the first.
const FIRST_LAYER: f32 = 44.;
const LAYER: f32 = 6.;
const LAYERS: usize = 6;
/// Lanes across a side channel, inside the arms of its rings: where the first is, and how many.
const FIRST_LANE: f32 = 14.5;
const LANES: usize = 6;
/// What a ring takes of its manager's height, above and below.
const RING_MM: f32 = 5.;
/// How tightly a cable turns.
const BEND: f32 = 34.;
const STEPS: usize = 2;

/// How far apart two ports are that a plain cable joins where no manager is.
const REACH: f32 = (MANAGER_REACH + 1) as f32 * UNIT_MM as f32;

/// How far the cables and what holds them stand out from the gear.
pub(super) const CABLE_ROOM: f32 = 80.;

/// One stretch of cable, as the middle of a round tube.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// The cable's place in [`super::Room::cords`].
    pub cord: u32,
    pub points: Vec<V3>,
    /// Which way it goes at each of its points, so that a bend needs few of them.
    pub ways: Vec<V3>,
    pub radius: f32,
    /// The plug it is, from its socket to where the cable comes out.
    pub plug: Option<Plug>,
    /// How much of the cable comes before it, in millimetres.
    pub from: f32,
    /// Where the cable came from and where it goes on, a little beyond its ends, when it was
    /// cut there. Pieces that reach into each other show no seam.
    pub lead: [Option<Lead>; 2],
    /// The longest straight stretch of the whole cable: a point of it, and its way. It says
    /// which of two is in front where they lie side by side, the same all along.
    pub main: (V3, V3),
}

/// Where a cable goes on beyond a cut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lead {
    pub at: V3,
    /// Square to the plane of the cut, towards the other side of it.
    pub out: V3,
}

/// A whole cable.
#[derive(Clone, Debug, PartialEq)]
pub struct Cord {
    pub id: Id,
    pub colour: String,
    pub family: Family,
    pub points: Vec<V3>,
    pub radius: f32,
    pub length: f32,
    /// The plugs at its ends.
    pub plugs: [Line; 2],
    /// The box round all of it, to pass over it quickly.
    pub around: Box3,
}

impl Line {
    /// The box it is put in order by. A plug counts as being close to its socket, but in front
    /// of the plate it is in, and stays whole: no cable runs among the plugs.
    pub fn bounds(&self) -> Box3 {
        if self.plug.is_some()
            && let [from, to] = self.points[..]
        {
            let way = (to - from).unit();
            return Box3::new(from + way * 2., from + way * 3.);
        }
        let whole = Box3::round(self.points.iter().copied());
        whole.unwrap_or(Box3 { min: V3::default(), max: V3::default() }).grown(0.)
    }

    pub(super) fn cuts(&self, axis: usize, at: f32) -> usize {
        self.points.windows(2).filter(|p| (p[0].on(axis) < at) != (p[1].on(axis) < at)).count()
    }

    /// Cuts it at a plane into the stretches below and above.
    fn split(self, axis: usize, at: f32, below: &mut Vec<Self>, above: &mut Vec<Self>) {
        let (Some(first), Some(last)) = (self.points.first().copied(), self.points.last().copied()) else {
            return;
        };
        if self.plug.is_some() || self.cuts(axis, at) == 0 {
            // One that only touches the plane goes where the rest of it is.
            let under = match self.plug {
                Some(_) => self.bounds().middle().on(axis) < at,
                None => first.on(axis).min(last.on(axis)) < at,
            };
            return if under { below.push(self) } else { above.push(self) };
        }
        let piece = |(points, ways): (Vec<V3>, Vec<V3>), from: f32, lead| Self {
            points,
            ways,
            from,
            plug: None,
            lead,
            ..self
        };
        let across = V3::default().with(axis, 1.);
        let first_way = self.ways.first().copied().unwrap_or_default();
        let (mut own, mut from, mut run) = ((vec![first], vec![first_way]), self.from, self.from);
        let mut lead = self.lead[0];
        let far = self.radius * 1.5;
        for (i, (pair, ways)) in self.points.windows(2).zip(self.ways.windows(2)).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            let long = (b - a).length();
            let under = a.on(axis) < at;
            if under != (b.on(axis) < at) {
                // On the bend, and not on the straight line between two of its points.
                let bulge = (ways[0] - ways[1]) * (long / (ways[0] + ways[1]).length().max(1.));
                let on = |t: f32| a.lerp(b, t) + bulge * (t * (1. - t));
                let near = far / long.max(1e-3);
                let mut t = (at - a.on(axis)) / (b.on(axis) - a.on(axis));
                for _ in 0..3 {
                    let steep = b.on(axis) - a.on(axis) + bulge.on(axis) * (1. - 2. * t);
                    if steep.abs() > long * 0.05 {
                        t = (t - (on(t).on(axis) - at) / steep).clamp(0., 1.);
                    }
                }
                let cut = on(t).with(axis, at);
                let way = ways[0].lerp(ways[1], t).unit();
                own.0.push(cut);
                own.1.push(way);
                let beyond =
                    if t + near < 1. { on(t + near) } else { walk(cut, self.points[i + 1..].iter(), far) };
                let out = across * if under { 1. } else { -1. };
                let ends = [lead, Some(Lead { at: beyond, out })];
                let done = piece(std::mem::replace(&mut own, (vec![cut], vec![way])), from, ends);
                let back = self.points[..=i].iter().rev();
                let at = if t > near { on(t - near) } else { walk(cut, back, far) };
                lead = Some(Lead { at, out: out * -1. });
                if under {
                    below.push(done)
                } else {
                    above.push(done)
                }
                from = run + long * t;
            }
            run += long;
            own.0.push(b);
            own.1.push(ways[1]);
        }
        let done = piece(own, from, [lead, self.lead[1]]);
        if last.on(axis) < at { below.push(done) } else { above.push(done) }
    }
}

/// The point so far along a way, or its end.
fn walk<'a>(mut from: V3, way: impl Iterator<Item = &'a V3>, mut far: f32) -> V3 {
    for next in way {
        let long = (*next - from).length();
        if long >= far {
            return from.lerp(*next, far / long.max(1e-6));
        }
        (from, far) = (*next, far - long);
    }
    from
}

/// Lines that are cut, layered and drawn together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lines(pub Vec<Line>);

impl Piece for Lines {
    fn bounds(&self) -> Box3 {
        let all = self.0.iter().map(Line::bounds).reduce(|a, b| a.with(&b));
        all.unwrap_or(Box3 { min: V3::default(), max: V3::default() })
    }

    fn split(self, axis: usize, at: f32) -> (Option<Self>, Option<Self>) {
        let (mut below, mut above) = (Vec::new(), Vec::new());
        for line in self.0 {
            line.split(axis, at, &mut below, &mut above);
        }
        let some = |lines: Vec<Line>| (!lines.is_empty()).then_some(Self(lines));
        (some(below), some(above))
    }

    fn is_loose(&self) -> bool {
        true
    }

    fn layer(&self) -> f32 {
        LAYER
    }

    fn cuts(&self, axis: usize, at: f32) -> usize {
        self.0.iter().map(|l| l.cuts(axis, at)).sum()
    }
}

/// How far from the bottom or the top of a rack cables go round the gear.
const ROUND: f32 = 53.;
/// Where [`Beds`] keeps the cables over the racks.
const OVERHEAD: usize = usize::MAX;

/// How far above the tray's floor cables cross from the front to the rear.
pub(super) const TRAY_CROSSING: f32 = 58.;

struct End<'a> {
    place: PortPlace,
    unit: &'a Unit,
    /// The heights where it can leave the gear.
    exits: Vec<f32>,
    manager: Option<&'a Id>,
    /// The rings it must not go through: where they are, and between which heights they are open.
    rings: Option<([f32; 5], (f32, f32))>,
    /// Whether its vertical manager is on the left, seen from the front.
    channel: Option<bool>,
}

/// A straight stretch of cable that has its place.
#[derive(Clone, Copy)]
struct Bed {
    from: V3,
    to: V3,
    radius: f32,
}

/// The cables that have their place, so that the next one lies beside them.
#[derive(Default)]
struct Beds(Vec<Bed>);

impl Bed {
    /// Whether the boxes round two are clear of each other.
    fn apart(&self, o: &Self) -> bool {
        let both = self.radius + o.radius;
        (0..3).any(|axis| {
            let ends = |b: &Self| (b.from.on(axis).min(b.to.on(axis)), b.from.on(axis).max(b.to.on(axis)));
            let ((a, b), (c, d)) = (ends(self), ends(o));
            a >= d + both || c >= b + both
        })
    }

    /// How much two run through each other.
    fn meets(&self, o: &Self) -> f32 {
        /// Two that cross count as if they did so for this long.
        const CROSSING: f32 = 40.;
        if self.apart(o) {
            return 0.;
        }
        let both = self.radius + o.radius;
        let (u, v, between) = (self.to - self.from, o.to - o.from, o.from - self.from);
        let (long, way) = (u.length(), u.unit());
        if way.cross(v.unit()).length() < 0.1 {
            let (a, b) = (between.dot(way), (o.to - self.from).dot(way));
            let shared = a.max(b).min(long) - a.min(b).max(0.);
            return (both - (between - way * a).length()).max(0.) * shared.max(0.);
        }
        // Where the two are closest to each other.
        let (uu, uv, vv) = (u.dot(u), u.dot(v), v.dot(v));
        let along = |by: V3, on: V3, size: f32| (by.dot(on) / size.max(1e-6)).clamp(0., 1.);
        let s = (between.dot(u) * vv - between.dot(v) * uv) / (uu * vv - uv * uv).max(1e-6);
        let t = along(u * s.clamp(0., 1.) - between, v, vv);
        let s = along(between + v * t, u, uu);
        (both - (between + v * t - u * s).length()).max(0.) * CROSSING
    }
}

impl Beds {
    fn crowd(&self, beds: &[Bed]) -> f32 {
        beds.iter().map(|bed| self.0.iter().map(|o| bed.meets(o)).sum::<f32>()).sum()
    }

    /// Those that any of some beds can meet. There are many cables and many ways to try for
    /// each, so the ones far off are left out once and not every time.
    fn near(&self, tried: impl IntoIterator<Item = Bed>) -> Self {
        let mut radius = 0_f32;
        let points = tried.into_iter().flat_map(|bed| {
            radius = radius.max(bed.radius);
            [bed.from, bed.to]
        });
        let Some(all) = Box3::round(points) else { return Self::default() };
        let all = Bed { from: all.min, to: all.max, radius };
        Self(self.0.iter().filter(|o| !all.apart(o)).copied().collect())
    }
}

/// The one that costs least, and what it costs. Of equals it is the first.
fn cheapest<T>(all: impl IntoIterator<Item = T>, cost: impl Fn(&T) -> f32) -> Option<(f32, T)> {
    all.into_iter().map(|one| (cost(&one), one)).min_by(|a, b| a.0.total_cmp(&b.0))
}

/// Works out the way of every cable with both ends in a rack.
pub(super) fn routes(
    fleet: &Fleet,
    racks: &[RackSolid],
    units: &[Unit],
    ports: &HashMap<PortRef, PortPlace>,
    tray: f32,
) -> Vec<(Cord, Vec<Line>)> {
    let managers = Managers::new(fleet);
    let by_id: HashMap<&Id, &Unit> = units.iter().map(|u| (&u.id, u)).collect();

    let end = |at: &PortRef| -> Option<End> {
        let place = *ports.get(at)?;
        let unit = *by_id.get(&at.device_id)?;
        let device = fleet.device(&at.device_id)?;
        // The managers on the other side of the rack hold nothing from here.
        let own = unit.slot.side == place.side;
        let [flat, upright] = if own { managers.beside(device) } else { [None, None] };
        let manager = flat.and_then(|m| by_id.get(&m.id));
        let exits = match manager {
            _ if unit.slot.fixing == Fixing::Rail => vec![place.at.y],
            Some(m) => {
                let room = (m.body.max.y - m.body.min.y) / 2. - RING_MM - CABLE_MM;
                let count = (room / LAYER).floor().max(0.) as i32;
                (-count..=count).map(|i| m.body.middle().y + i as f32 * LAYER).collect()
            }
            // Just under the unit, or a hand's width under the port on a tall one.
            None => [0., LAYER].map(|by| unit.body.min.y.max(place.at.y - 34.) - by).to_vec(),
        };
        let channel = upright.map(|m| (Slot::of(m).channel() == Width::Left) == (place.side == Side::Front));
        let rings = flat
            .filter(|m| has_rings(m))
            .and(manager)
            .map(|m| (ring_places(&m.body), (m.body.min.y + RING_MM, m.body.max.y - RING_MM)));
        Some(End { place, unit, exits, manager: manager.map(|m| &m.id), rings, channel })
    };

    // They lie down in the order they were added, the thick ones no sooner than the others. So
    // a new cable finds a place beside those that are there, and they stay where they are.
    let mut beds: HashMap<usize, Beds> = HashMap::new();
    let mut out = Vec::new();
    for cable in fleet.document.rack_cables.iter() {
        let (Some(a), Some(b)) = (end(&cable.a_end), end(&cable.b_end)) else { continue };
        let family = facts(fleet.document, cable).map_or(Family::Unknown, |f| f.family());
        // As thick as its kind is, and no thicker than what it goes into.
        let narrow = [&a, &b].map(|e| e.place.seat.width.min(e.place.seat.height));
        let radius =
            (CABLE_MM * form(family).width.min(THICKEST) as f32).min(narrow[0].min(narrow[1]) * 0.46);
        let on_rail = |e: &End| e.unit.slot.fixing == Fixing::Rail;
        let near_left =
            |e: &End| racks.get(e.place.rack).is_none_or(|r| e.place.at.x < (r.own.min.x + r.own.max.x) / 2.);
        let same_rack = a.place.rack == b.place.rack;
        let same_side = a.place.side == b.place.side;
        let shares = a.manager.is_some() && a.manager == b.manager;
        let own = a.unit.id == b.unit.id && !on_rail(&a);
        let middle = |e: &End| e.exits[e.exits.len() / 2];
        // Two that leave at the same height, as halves of a unit do, meet there. To a side
        // channel and back the cable would run over itself.
        let beside = (middle(&a) - middle(&b)).abs() < BEND;
        let here = same_rack && same_side;
        let level = here && (shares || own || beside);
        // One port nearly straight above the other, and what holds the cables not between them.
        let (across, up) = ((a.place.at.x - b.place.at.x).abs(), (a.place.at.y - b.place.at.y).abs());
        let holds = |e: &End| (middle(e) - a.place.at.y) * (middle(e) - b.place.at.y) < 0.;
        let free = |e: &End| e.manager.is_none() && e.channel.is_none() && !on_rail(e);
        let near = here && across < ABOVE_MM as f32 && free(&a) && free(&b) && up < REACH;
        let plain = (level || near) && across < NEAR_MM as f32 && across <= up && !(holds(&a) && holds(&b));
        let plugs = [&a, &b].map(|e| Plug::new(family, &e.place.seat, radius));
        // A thick cable with a long plug needs more room to turn, and has fewer layers to go to.
        let need = plugs[0].long.max(plugs[1].long) + STRAIGHT + radius * 3.;
        let least = (((need - FIRST_LAYER) / LAYER).ceil().max(0.) as usize).min(LAYERS - 1);
        let layers = least..LAYERS;
        let layer_at = |layer: usize| FIRST_LAYER + layer as f32 * LAYER;
        let depth = |e: &End, layer: usize| {
            let base = racks.get(e.place.rack).map_or(0., |r| if e.place.out > 0. { 0. } else { r.rear });
            base + e.place.out * layer_at(layer)
        };
        // With little height to turn in, it slants down on its way along instead. And from
        // an upper row it goes down between the ports of the lower one.
        let slant = |e: &End, y: f32, x: f32| {
            let at = e.place.at;
            let between = if e.place.seat.latch > 0. { e.place.seat.width + 2. } else { 0. };
            // It never goes past where it is going, and two that come from both sides stay apart.
            let far = (x - at.x).abs();
            let most = if level { (far * 0.5 - radius * 2.).max(0.) } else { far };
            let along = (BEND - (at.y - y).abs()).max(between).min(far * 0.5).min(most);
            let to = (x - at.x).signum();
            let Some((places, (low, high))) = e.rings else { return along * to };
            // It comes in beside a ring and not through its arm, where it may have begun to turn.
            let (drop, inside) = ((at.y - y).abs(), if at.y > y { high - y } else { y - low });
            let enters = |along: f32| {
                let steep = (drop * drop + along * along).sqrt().max(1.);
                let bend = BEND.min(steep / 2.);
                let left = (inside / (drop / steep * bend).max(1e-3)).sqrt();
                let turned = if left < 1. {
                    bend * (1. - left).powi(2) - along / steep * bend * left * left
                } else {
                    -along / drop.max(1.) * inside
                };
                at.x + (along + turned) * to
            };
            let free =
                |along: &f32| places.iter().all(|r| (enters(*along) - r).abs() > RING_HALF + radius + 1.);
            (0..12).map(|i| along + i as f32 * 2.).take_while(|by| *by <= most).find(free).unwrap_or(along)
                * to
        };
        // From the port out to its layer, and along to where it leaves the gear.
        let leave = |e: &End, y: f32, z: f32, x: f32| -> Vec<V3> {
            let at = e.place.at;
            vec![at, v3(at.x, at.y, z), v3(at.x + slant(e, y, x), y, z), v3(x, y, z)]
        };
        let bed = |(from, to): (V3, V3)| Bed { from, to, radius };
        // Its plug is where no other cable goes.
        let start = |e: &End, z: f32| {
            let at = e.place.at;
            bed((at.with(2, at.z + e.place.out * (FIRST_LAYER - radius)), at.with(2, z)))
        };
        // The same as what it takes up in front of the gear.
        let takes = |e: &End, y: f32, z: f32, x: f32| {
            let (at, along) = (e.place.at, slant(e, y, x));
            let (over, down) = (v3(at.x, at.y, z), v3(at.x + along, y, z));
            [start(e, z), bed((over, down)), bed((down, v3(x, y, z)))]
        };
        // A free place is as good as another, but the nearest looks best.
        let leaving = |beds: &Beds, e: &End, y: f32, z: f32, x: f32| {
            beds.crowd(&takes(e, y, z, x)) + (y - e.place.at.y).abs() * 0.02
        };
        let deeper = |layer: usize| layer as f32 * 0.3;
        // From the rack as it is built to the room.
        let out_of = |e: &End, p: V3| racks.get(e.place.rack).map_or(p, |r| r.out(p));
        let hangs = |e: &End| racks.get(e.place.rack).is_some_and(|r| r.turn.is_some());
        let mut points;
        if plain {
            // Out of the one and into the other, as anybody would patch them.
            let taken = |layer: usize| {
                let z = depth(&a, layer);
                let [from, to] = [&a, &b].map(|e| start(e, z));
                [from, bed((from.to, to.to)), to]
            };
            let beds = beds.entry(a.place.rack).or_default();
            let near = beds.near(layers.clone().flat_map(taken));
            let cost = |layer: &usize| near.crowd(&taken(*layer)) + deeper(*layer);
            let Some((_, layer)) = cheapest(layers, cost) else { continue };
            let way = taken(layer);
            beds.0.extend(way);
            points = vec![a.place.at, way[1].from, way[1].to, b.place.at];
        } else if level {
            let ((xa, xb), rack) = ((a.place.at.x, b.place.at.x), a.place.rack);
            let ways =
                layers.flat_map(|layer| a.exits.iter().zip(&b.exits).map(move |(ya, yb)| (layer, *ya, *yb)));
            let taken = |(layer, ya, yb): (usize, f32, f32)| {
                let z = depth(&a, layer);
                let ([out_a, down_a, _], [out_b, down_b, _]) = (takes(&a, ya, z, xb), takes(&b, yb, z, xa));
                [out_a, down_a, out_b, down_b, bed((v3(xa, ya, z), v3(xb, ya, z)))]
            };
            let beds = beds.entry(rack).or_default();
            let near = beds.near(ways.clone().flat_map(taken));
            let cost = |way: &(usize, f32, f32)| {
                let far = (way.1 - a.place.at.y).abs().min((way.2 - b.place.at.y).abs());
                near.crowd(&taken(*way)) + far * 0.02 + deeper(way.0)
            };
            let Some((_, way)) = cheapest(ways, cost) else { continue };
            beds.0.extend(taken(way));
            let (layer, ya, yb) = way;
            let z = depth(&a, layer);
            points = leave(&a, ya, z, xb);
            let mut back = leave(&b, yb, z, xa);
            // Both name the same level stretch.
            back.pop();
            points.pop();
            points.extend(back.into_iter().rev());
        } else {
            // Where the lanes of a side channel are, the outer one first.
            let lanes = |e: &End, left: bool| {
                let whole = racks.get(e.place.rack).map(|r| (r.own.min.x, r.own.max.x));
                let (low, high) = whole.unwrap_or_default();
                let lane = |i: usize| FIRST_LANE + i as f32 * LAYER;
                (0..LANES).map(|i| if left { low + lane(i) } else { high - lane(i) }).collect::<Vec<_>>()
            };
            // Finds a layer, a height for each end and a lane for some ends that share a lane.
            // Each goes along it to one of some heights, or else straight to the other end.
            let mut settle = |ends: &[&End], xs: &[f32], upto: &[f32]| {
                let first = ends.first()?;
                let (rack, middle) = (first.place.rack, *xs.get(LANES / 2)?);
                let along = |ys: &[f32], layer: usize, x: f32, to: f32| -> Vec<Bed> {
                    let ends = ends.iter().map(|e| depth(e, layer)).zip(ys);
                    let mut all: Vec<Bed> = ends.map(|(z, y)| bed((v3(x, *y, z), v3(x, to, z)))).collect();
                    if let ([a, b], false) = (&all[..], upto.is_empty()) {
                        all.push(bed((a.to, b.to)));
                    }
                    all
                };
                let beds = beds.entry(rack).or_default();
                let near: Vec<Beds> = ends
                    .iter()
                    .map(|e| {
                        let ways = layers.clone().flat_map(|l| e.exits.iter().map(move |y| (l, *y)));
                        beds.near(ways.flat_map(|(layer, y)| takes(e, y, depth(e, layer), middle)))
                    })
                    .collect();
                let ways = layers.clone().filter_map(|layer| {
                    let mut cost = deeper(layer);
                    let mut ys = Vec::with_capacity(2);
                    for (e, near) in ends.iter().zip(&near) {
                        let z = depth(e, layer);
                        let of = |y: &f32| leaving(near, e, *y, z, middle);
                        let (more, y) = cheapest(e.exits.iter().copied(), of)?;
                        cost += more;
                        ys.push(y);
                    }
                    let to = if upto.is_empty() { &ys[ys.len() - 1..] } else { upto };
                    let places = to.iter().enumerate().flat_map(|(row, to)| {
                        xs.iter().enumerate().map(move |(i, x)| ((row + i) as f32 * 0.1, *x, *to))
                    });
                    let near = beds.near(places.clone().flat_map(|(_, x, to)| along(&ys, layer, x, to)));
                    let of = |(far, x, to): &(f32, f32, f32)| far + near.crowd(&along(&ys, layer, *x, *to));
                    let (more, (_, x, to)) = cheapest(places, of)?;
                    Some((cost + more, layer, ys, x, to))
                });
                let (_, layer, ys, x, to) = ways.min_by(|a, b| a.0.total_cmp(&b.0))?;
                for (e, y) in ends.iter().zip(&ys) {
                    beds.0.extend(takes(e, *y, depth(e, layer), x));
                }
                beds.0.extend(along(&ys, layer, x, to));
                Some((layer, ys, x, to))
            };
            let left_a =
                a.channel.or(b.channel.filter(|_| same_rack && same_side)).unwrap_or_else(|| near_left(&a));
            let xs = lanes(&a, left_a);
            if same_rack {
                // Round the gear, under the lowest unit or over the highest.
                let mut round = Vec::new();
                if let Some(rack) = racks.get(a.place.rack).filter(|_| !same_side) {
                    let (low, top) = (rack.own.min.y, rack.own.max.y);
                    if a.exits[0] + b.exits[0] > low + top {
                        round.push(top - ROUND);
                    } else {
                        round.extend([0., 1., 2.].map(|row| low + ROUND - row * LAYER));
                    }
                }
                let Some((layer, ys, x, y)) = settle(&[&a, &b], &xs, &round) else { continue };
                let [ya, yb] = ys[..] else { continue };
                let (za, zb) = (depth(&a, layer), depth(&b, layer));
                points = leave(&a, ya, za, x);
                if !same_side {
                    points.extend([v3(x, y, za), v3(x, y, zb)]);
                }
                points.extend(leave(&b, yb, zb, x).into_iter().rev());
            } else {
                let Some((layer, ys, xa, _)) = settle(&[&a], &xs, &[tray]) else { continue };
                let za = depth(&a, layer);
                points = leave(&a, ys[0], za, xa);
                let xs = lanes(&b, b.channel.unwrap_or_else(|| near_left(&b)));
                let Some((layer_b, ys, xb, _)) = settle(&[&b], &xs, &[tray]) else { continue };
                let mut zb = depth(&b, layer_b);
                let mut far = leave(&b, ys[0], zb, xb);
                let (mut xa, mut za, mut xb) = (xa, za, xb);
                // From a bracket the cable comes out to the front of the row first.
                for (e, way, x, z, layer) in
                    [(&a, &mut points, &mut xa, &mut za, layer), (&b, &mut far, &mut xb, &mut zb, layer_b)]
                {
                    if hangs(e) {
                        way.iter_mut().for_each(|p| *p = out_of(e, *p));
                        *z = layer_at(layer);
                        if let Some(last) = way.last().copied() {
                            *x = last.x;
                            way.push(last.with(2, *z));
                        }
                    }
                }
                let (hang_a, hang_b) = (hangs(&a), hangs(&b));
                let same_side = match (hang_a, hang_b) {
                    (true, true) => true,
                    (true, false) => b.place.side == Side::Front,
                    (false, true) => a.place.side == Side::Front,
                    (false, false) => same_side,
                };
                // Beside the others over there, and clear of those that come up.
                let ups = |y: f32| [(xa, za), (xb, zb)].map(|(x, z)| bed((v3(x, tray, z), v3(x, y, z))));
                let across = |y: f32| bed((v3(xa, y, za), v3(xb, y, za)));
                let takes = |y: f32| {
                    let [up, down] = ups(y);
                    [across(y), up, down]
                };
                let heights = (0..LANES).map(|i| tray + 5. + i as f32 * LAYER);
                let beds = beds.entry(OVERHEAD).or_default();
                let near = [0, 1, 2].map(|i| beds.near(heights.clone().map(|y| takes(y)[i])));
                let of = |y: &f32| {
                    let crowd: f32 = near.iter().zip(takes(*y)).map(|(near, bed)| near.crowd(&[bed])).sum();
                    crowd + (y - tray) * 0.01
                };
                let y = cheapest(heights, of).map_or(tray, |(_, y)| y);
                beds.0.extend(takes(y));
                points.extend([v3(xa, y, za), v3(xb, y, za)]);
                if (za - zb).abs() > 0.1 {
                    // Changes layer, or side, above the others.
                    let over = tray + TRAY_CROSSING + (layer_b % 4) as f32 * LAYER;
                    if same_side {
                        points.pop();
                        points.extend([v3(xb - (xb - xa).clamp(-60., 60.), y, za), v3(xb, y, zb)]);
                    } else {
                        points.extend([v3(xb, over, za), v3(xb, over, zb)]);
                    }
                }
                points.extend(far.into_iter().rev());
            }
        }
        if same_rack && hangs(&a) {
            points.iter_mut().for_each(|p| *p = out_of(&a, *p));
        }
        let (points, ways) = rounded(&points, [plugs[0].long + STRAIGHT, plugs[1].long + STRAIGHT]);
        let length = points.windows(2).map(|p| (p[1] - p[0]).length()).sum();
        let cord = out.len() as u32;
        let long = |p: &&[V3]| (p[1] - p[0]).length();
        let main = points.windows(2).max_by(|a, b| long(a).total_cmp(&long(b)));
        let main = main.map(|p| (p[0], (p[1] - p[0]).unit())).unwrap_or_default();
        // The rest of it begins inside its plugs.
        let mut open = points.clone();
        let (first, last) = (plugs[0].long - INSIDE, plugs[1].long - INSIDE);
        shorten(&mut open, first);
        open.reverse();
        shorten(&mut open, last);
        open.reverse();
        let [plug_a, plug_b] = plugs;
        let out_way = |e: &End| out_of(e, v3(0., 0., e.place.out)) - out_of(e, V3::default());
        let ends = [(&a, plug_a, 0.), (&b, plug_b, length)].map(|(end, plug, from)| Line {
            cord,
            ways: vec![out_way(end); 2],
            points: [0., plug.long]
                .map(|far| out_of(end, end.place.at + v3(0., 0., end.place.out * far)))
                .to_vec(),
            radius: plug.reach,
            main,
            from: (from - plug.long).max(0.),
            plug: Some(plug),
            lead: [None; 2],
        });
        let line = Line { cord, points: open, ways, radius, plug: None, from: first, lead: [None; 2], main };
        let (id, colour) = (cable.id.clone(), cable.color.clone());
        let own = Box3::round(points.iter().copied()).map(|b| b.grown(radius));
        let plugs = ends.iter().filter_map(|end| {
            let plug = end.plug.as_ref()?;
            Some(Box3::round(end.points.iter().copied())?.grown(plug.long + 2. * plug.wide))
        });
        let around = own.into_iter().chain(plugs).reduce(|a, b| a.with(&b));
        let around = around.unwrap_or(Box3 { min: V3::default(), max: V3::default() });
        let whole = Cord { id, colour, family, points, radius, length, plugs: ends.clone(), around };
        let lines = std::iter::once(line).chain(ends).collect();
        out.push((whole, lines));
    }
    out
}

/// Takes so much off the start of a cable, which is straight for longer than that.
fn shorten(points: &mut [V3], by: f32) {
    if let [first, second, ..] = points {
        *first = first.lerp(*second, (by / (*second - *first).length().max(by + 0.1)).min(1.));
    }
}

/// Turns corners into bends, and leaves so much of each end straight. Gives the points with
/// the way it goes at each.
fn rounded(corners: &[V3], straight: [f32; 2]) -> (Vec<V3>, Vec<V3>) {
    let mut clean: Vec<V3> = Vec::with_capacity(corners.len());
    for corner in corners {
        if clean.last().is_none_or(|last| (*last - *corner).length() > 0.5) {
            clean.push(*corner);
        }
    }
    let (Some(first), Some(last)) = (clean.first().copied(), clean.last().copied()) else {
        return Default::default();
    };
    let toward = |i: usize, j: usize| match (clean.get(i), clean.get(j)) {
        (Some(a), Some(b)) => (*b - *a).unit(),
        _ => V3::default(),
    };
    let (mut out, mut ways) = (vec![first], vec![toward(0, 1)]);
    // How much of each stretch the bend at one end of it may take.
    let count = clean.len() - 1;
    let room = |i: usize| {
        let long = clean.get(i + 1).map_or(0., |next| (*next - clean[i]).length());
        match (i == 0, i + 1 == count) {
            (true, false) => (long - straight[0]).max(long * 0.1),
            (false, true) => (long - straight[1]).max(long * 0.1),
            _ => long * 0.5,
        }
    };
    for (i, three) in clean.windows(3).enumerate() {
        let (from, at, to) = (three[0], three[1], three[2]);
        let (before, after) = (at - from, to - at);
        let straight = before.unit().dot(after.unit()) > 0.999;
        if straight {
            continue;
        }
        let bend = BEND.min(room(i)).min(room(i + 1));
        let (start, end) = (at - before.unit() * bend, at + after.unit() * bend);
        for step in 0..=STEPS {
            let t = step as f32 / STEPS as f32;
            let point = start.lerp(at, t).lerp(at.lerp(end, t), t);
            if out.last().is_none_or(|last| (*last - point).length() > 0.2) {
                out.push(point);
                ways.push(before.unit().lerp(after.unit(), t).unit());
            }
        }
    }
    out.push(last);
    ways.push(toward(clean.len().saturating_sub(2), clean.len() - 1));
    (out, ways)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(points: Vec<V3>) -> Line {
        let ways = vec![V3::default(); points.len()];
        Line {
            cord: 0,
            points,
            ways,
            radius: 3.,
            plug: None,
            from: 0.,
            lead: [None; 2],
            main: Default::default(),
        }
    }

    fn length(l: &Line) -> f32 {
        l.points.windows(2).map(|p| (p[1] - p[0]).length()).sum()
    }

    #[test]
    fn a_cut_cable_loses_nothing_and_each_piece_keeps_to_its_side() {
        let whole = line(vec![v3(0., 0., 0.), v3(10., 0., 0.), v3(10., 10., 0.), v3(-10., 10., 0.)]);
        let long = length(&whole);
        let (below, above) = Lines(vec![whole]).split(0, 4.);
        let (below, above) = (below.unwrap().0, above.unwrap().0);
        assert_eq!((below.len(), above.len()), (2, 1));
        assert!(below.iter().all(|l| l.points.iter().all(|p| p.x <= 4.)));
        assert!(above.iter().all(|l| l.points.iter().all(|p| p.x >= 4.)));
        let sum: f32 = below.iter().chain(&above).map(length).sum();
        assert!((sum - long).abs() < 1e-3);
        // Each knows how much of the cable comes before it.
        assert!((above[0].from - 4.).abs() < 1e-3 && (below[1].from - 26.).abs() < 1e-3);
    }

    #[test]
    fn a_cable_that_touches_a_plane_is_not_cut() {
        let (below, above) = Lines(vec![line(vec![v3(4., 0., 0.), v3(9., 0., 0.)])]).split(0, 4.);
        assert!(below.is_none() && above.is_some_and(|l| l.0.len() == 1));
    }

    #[test]
    fn two_cables_meet_where_they_touch() {
        let bed = |from: V3, to: V3| Bed { from, to, radius: 3. };
        let one = bed(v3(0., 0., 0.), v3(100., 0., 0.));
        // Beside each other they just touch, and halfway into each other for ninety millimetres
        // they do not.
        assert_eq!(one.meets(&bed(v3(0., 6., 0.), v3(100., 6., 0.))), 0.);
        let half = one.meets(&bed(v3(140., 0., 3.), v3(10., 0., 3.)));
        assert!((half - 270.).abs() < 0.1, "{half}");
        // Crossing in one place counts for less than that.
        let across = one.meets(&bed(v3(50., -50., 3.), v3(50., 50., 3.)));
        assert!(across > 0. && across < half, "{across}");
        assert_eq!(one.meets(&bed(v3(50., 20., 0.), v3(50., 90., 0.))), 0.);
        assert_eq!(one.meets(&bed(v3(50., -50., 7.), v3(50., 50., 7.))), 0.);
    }

    #[test]
    fn corners_become_bends_with_the_ends_where_they_were() {
        let (bent, ways) =
            rounded(&[v3(0., 0., 0.), v3(100., 0., 0.), v3(100., 0., 0.), v3(100., 100., 0.)], [0.; 2]);
        assert_eq!((bent[0], bent[bent.len() - 1]), (v3(0., 0., 0.), v3(100., 100., 0.)));
        assert!(bent.len() == 3 + STEPS && bent.iter().all(|p| (*p - v3(100., 0., 0.)).length() > 10.));
        assert!(ways.len() == bent.len() && ways.iter().all(|w| (w.length() - 1.).abs() < 1e-3));
        assert!(rounded(&[], [0.; 2]).0.is_empty());
        assert_eq!(rounded(&[v3(1., 1., 1.); 3], [0.; 2]).0.len(), 2);
    }
}
