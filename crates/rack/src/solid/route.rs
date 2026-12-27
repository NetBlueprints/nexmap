//! The way each patch cable takes: out of its port, through the managers, down
//! a side channel, and overhead to another rack.

use std::collections::HashMap;

use nexmap_engine::fit::cable::Family;
use nexmap_model::{Id, PortRef, RackCable};

use super::{Box3, Piece, Plug, PortPlace, RackSolid, V3, build::Unit, v3};
use crate::{
    Fleet,
    cable_look::form,
    cabling::Managers,
    gear::{Side, Width},
    joining::facts,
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
/// Lanes across a side channel.
const LANES: usize = 7;
/// How tightly a cable turns.
const BEND: f32 = 34.;
const STEPS: usize = 2;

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
    pub lead: [Option<V3>; 2],
}

/// A whole cable.
#[derive(Clone, Debug, PartialEq)]
pub struct Cord {
    pub id: Id,
    pub colour: String,
    pub family: Family,
    pub points: Vec<V3>,
    pub length: f32,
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
                let done =
                    piece(std::mem::replace(&mut own, (vec![cut], vec![way])), from, [lead, Some(beyond)]);
                let back = self.points[..=i].iter().rev();
                lead = Some(if t > near { on(t - near) } else { walk(cut, back, far) });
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

/// Height of a cable's lane in the tray, above the tray's floor.
fn tray_lane(count: usize) -> f32 {
    5. + (count % 5) as f32 * LAYER
}

/// How far above the tray's floor cables cross from the front to the rear.
pub(super) const TRAY_CROSSING: f32 = 58.;

struct End<'a> {
    place: PortPlace,
    unit: &'a Unit,
    exit: f32,
    manager: Option<&'a Id>,
    /// Whether its vertical manager is on the left, seen from the front.
    channel: Option<bool>,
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
    // How many cables have gone down each side channel, and into each manager.
    let mut channels: HashMap<(usize, Side, bool), usize> = HashMap::new();
    let mut level: HashMap<&Id, usize> = HashMap::new();
    let mut overhead = 0usize;
    let mut out = Vec::new();

    let end = |at: &PortRef, index: usize| -> Option<End> {
        let place = *ports.get(at)?;
        let unit = *by_id.get(&at.device_id)?;
        let device = fleet.device(&at.device_id)?;
        let stagger = (index % 7) as f32 - 3.;
        // The managers on the other side of the rack hold nothing from here.
        let own = unit.slot.side == place.side;
        let [flat, upright] = if own { managers.beside(device) } else { [None, None] };
        let manager = flat.and_then(|m| by_id.get(&m.id));
        let exit = match manager {
            Some(m) => m.body.middle().y + stagger * 2.6,
            // Just under the unit, or a hand's width under the port on a tall one.
            None => unit.body.min.y.max(place.at.y - 34.) + stagger * 0.7,
        };
        let channel = upright.map(|m| (Slot::of(m).channel() == Width::Left) == (place.side == Side::Front));
        Some(End { place, unit, exit, manager: manager.map(|m| &m.id), channel })
    };

    let cables: Vec<&RackCable> = fleet.document.rack_cables.iter().collect();
    for (index, cable) in cables.into_iter().enumerate() {
        let (Some(a), Some(b)) = (end(&cable.a_end, index), end(&cable.b_end, index)) else { continue };
        let on_rail = |e: &End| e.unit.slot.fixing == Fixing::Rail;
        let near_left =
            |e: &End| racks.get(e.place.rack).is_none_or(|r| e.place.at.x < (r.own.min.x + r.own.max.x) / 2.);
        let same_rack = a.place.rack == b.place.rack;
        let same_side = a.place.side == b.place.side;
        let shares = a.manager.is_some() && a.manager == b.manager;
        let own = a.unit.id == b.unit.id && !on_rail(&a);
        let family = facts(fleet.document, cable).map_or(Family::Unknown, |f| f.family());
        // As thick as its kind is, and no thicker than what it goes into.
        let narrow = [&a, &b].map(|e| e.place.seat.width.min(e.place.seat.height));
        let radius =
            (CABLE_MM * form(family).width.min(THICKEST) as f32).min(narrow[0].min(narrow[1]) * 0.46);
        let plugs = [&a, &b].map(|e| Plug::new(family, &e.place.seat, radius));
        // A thick cable with a long plug needs more room to turn, and has fewer layers to go to.
        let need = plugs[0].long.max(plugs[1].long) + STRAIGHT + radius * 3.;
        let least = (((need - FIRST_LAYER) / LAYER).ceil().max(0.) as usize).min(LAYERS - 1);
        let layer_at = |layer: usize| FIRST_LAYER + (least + layer % (LAYERS - least)) as f32 * LAYER;
        let depth = |e: &End, layer: usize| {
            let base = racks.get(e.place.rack).map_or(0., |r| if e.place.out > 0. { 0. } else { r.rear });
            base + e.place.out * layer_at(layer)
        };
        // From the port out to its layer, and along to where it leaves the gear.
        let leave = |e: &End, z: f32, x: f32| -> Vec<V3> {
            let at = e.place.at;
            let y = if on_rail(e) { at.y } else { e.exit };
            // With little height to turn in, it slants down on its way along instead. And from
            // an upper row it goes down between the ports of the lower one.
            let between = if e.place.seat.latch > 0. { e.place.seat.width + 2. } else { 0. };
            let along = (BEND - (at.y - y).abs()).max(between).min((x - at.x).abs() * 0.5);
            let along = along * (x - at.x).signum();
            vec![at, v3(at.x, at.y, z), v3(at.x + along, y, z), v3(x, y, z)]
        };
        // From the rack as it is built to the room.
        let out_of = |e: &End, p: V3| racks.get(e.place.rack).map_or(p, |r| r.out(p));
        let hangs = |e: &End| racks.get(e.place.rack).is_some_and(|r| r.turn.is_some());
        let mut points;
        if same_rack && same_side && (shares || own) {
            let count = level.entry(a.manager.unwrap_or(&a.unit.id)).or_default();
            let z = depth(&a, *count);
            *count += 1;
            points = leave(&a, z, b.place.at.x);
            let mut back = leave(&b, z, a.place.at.x);
            // Both name the same level stretch.
            back.pop();
            points.pop();
            points.extend(back.into_iter().rev());
        } else {
            let mut lane = |e: &End, left: bool| {
                let count = channels.entry((e.place.rack, e.place.side, left)).or_default();
                let (x, layer) = (11. + (*count % LANES) as f32 * LAYER, *count / LANES + *count % LANES);
                *count += 1;
                let whole = racks.get(e.place.rack).map(|r| (r.own.min.x, r.own.max.x));
                let (low, high) = whole.unwrap_or_default();
                (if left { low + x } else { high - x }, layer)
            };
            let left_a =
                a.channel.or(b.channel.filter(|_| same_rack && same_side)).unwrap_or_else(|| near_left(&a));
            let (xa, layer) = lane(&a, left_a);
            let za = depth(&a, layer);
            points = leave(&a, za, xa);
            if same_rack {
                let zb = if same_side { za } else { depth(&b, layer) };
                if !same_side && let Some(rack) = racks.get(a.place.rack) {
                    // Round the gear, under the lowest unit or over the highest.
                    let (low, top) = (rack.own.min.y, rack.own.max.y);
                    let high = a.exit + b.exit > low + top;
                    let y = 53. + (layer % 3) as f32 * 2.5;
                    let y = if high { top - y } else { low + y };
                    points.extend([v3(xa, y, za), v3(xa, y, zb)]);
                }
                points.extend(leave(&b, zb, xa).into_iter().rev());
            } else {
                let (xb, layer_b) = lane(&b, b.channel.unwrap_or_else(|| near_left(&b)));
                let mut zb = depth(&b, layer_b);
                let mut far = leave(&b, zb, xb);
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
                let y = tray + tray_lane(overhead);
                overhead += 1;
                points.extend([v3(xa, y, za), v3(xb, y, za)]);
                if (za - zb).abs() > 0.1 {
                    // Changes layer, or side, above the others.
                    let over = tray + TRAY_CROSSING + (overhead % 4) as f32 * LAYER;
                    if same_side {
                        points.pop();
                        points.extend([v3(xb - (xb - xa).signum() * 60., y, za), v3(xb, y, zb)]);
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
            from: (from - plug.long).max(0.),
            plug: Some(plug),
            lead: [None; 2],
        });
        let line = Line { cord, points: open, ways, radius, plug: None, from: first, lead: [None; 2] };
        let lines = std::iter::once(line).chain(ends).collect();
        out.push((Cord { id: cable.id.clone(), colour: cable.color.clone(), family, points, length }, lines));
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
        Line { cord: 0, points, ways, radius: 3., plug: None, from: 0., lead: [None; 2] }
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
