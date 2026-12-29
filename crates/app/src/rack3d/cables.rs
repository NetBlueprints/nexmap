//! Draws the cables of the room and the plugs at their ends.
//!
//! What is drawn depends on how large it is in the picture, and never on whether the view
//! moves, so nothing comes or goes when it stops. Everything that is left out from far away
//! first gets so thin, or so close to the colour under it, that nobody sees it go.

use gpui_kit::Hsla;
use nexmap_engine::fit::cable::Family;
use nexmap_rack::{
    cable_look::form,
    faceplate::Material,
    solid::{CORD_LAYER_MM, End, Frame, Line, NEAR, Plug, Skin, Slab, V3, v3},
};

use super::{
    super::kinds::{Shown, stripe_colour},
    ink::{Ink, P2, along, stretches},
    paint::{Artist, CIRCLE, mix, shift},
};

/// A point of a cable in the picture.
#[derive(Clone, Copy)]
pub(super) struct Spot {
    pub at: P2,
    /// Half its thickness there.
    pub half: f32,
    /// Which way it goes there.
    pub way: P2,
    /// How much of the cable comes before it, by the cable's width.
    pub gone: f32,
}

impl Spot {
    /// The point a cable bends towards on its way from here to another place, or nothing when
    /// it is as good as straight.
    fn bend(&self, to: &Self) -> Option<P2> {
        let (dx, dy) = (to.at.0 - self.at.0, to.at.1 - self.at.1);
        let turn = self.way.0 * to.way.1 - self.way.1 * to.way.0;
        if turn.abs() < 0.01 {
            return None;
        }
        // Where the ways out of the one place and into the other meet.
        let from_here = (dx * to.way.1 - dy * to.way.0) / turn;
        let from_there = (dy * self.way.0 - dx * self.way.1) / turn;
        let long = dx.hypot(dy);
        (from_here > 0. && from_there > 0. && from_here < long && from_there < long)
            .then(|| beside(self.at, self.way, from_here))
    }

    /// The place on the way to another where so much of the cable has gone by.
    fn on(&self, to: &Self, gone: f32) -> Self {
        let share = ((gone - self.gone) / (to.gone - self.gone).max(1e-3)).clamp(0., 1.);
        // What is farther away is shorter in the picture, as it is thinner.
        let t = share * self.half / (to.half + share * (self.half - to.half));
        let lerp = |a: f32, b: f32| a + (b - a) * t;
        let between = |a: P2, b: P2| (lerp(a.0, b.0), lerp(a.1, b.1));
        let by = self.bend(to).unwrap_or_else(|| between(self.at, to.at));
        let (a, b) = (between(self.at, by), between(by, to.at));
        let way = match self.bend(to) {
            Some(_) => unit((b.0 - a.0, b.1 - a.1)),
            None => unit((to.at.0 - self.at.0, to.at.1 - self.at.1)),
        };
        let at = if self.bend(to).is_some() { between(a, b) } else { by };
        Self { at, half: lerp(self.half, to.half), way, gone }
    }

    /// Whether the cable looks the same without it, a part of a pixel aside.
    fn between(&self, a: &Self, b: &Self) -> bool {
        let cross = |u: P2, v: P2| u.0 * v.1 - u.1 * v.0;
        let to = |p: &Self| (p.at.0 - self.at.0, p.at.1 - self.at.1);
        let ((ax, ay), (bx, by)) = (to(a), to(b));
        let (u, v) = (ax.hypot(ay), bx.hypot(by));
        let straight = (b.at.0 - a.at.0, b.at.1 - a.at.1);
        let bend = a.bend(b);
        // The sides of a thick one need a point more in a bend, to stay beside it.
        let least = if self.half < 3. { -0.1 } else { 0.7 };
        if a.way.0 * b.way.0 + a.way.1 * b.way.1 < least
            || bend.is_none() && [a, b].iter().any(|p| cross(p.way, straight).abs() > 0.8)
        {
            return false;
        }
        let middle = beside(a.at, straight, 0.5);
        let (by, t) = (bend.unwrap_or(middle), u / (u + v).max(1e-3));
        let there = along(a.at, by, b.at, t);
        let off = (there.0 - self.at.0, there.1 - self.at.1);
        // Where it goes a little another way it ends up far off on a long stretch.
        let on = |a: P2, b: P2| (b.0 - a.0) * (1. - t) + (b.1 - a.1) * t;
        let way = unit((on((a.at.0, by.0), (by.0, b.at.0)), on((a.at.1, by.1), (by.1, b.at.1))));
        cross(self.way, off).abs() < if self.half < 1. { 0.35 } else { 0.2 }
            && cross(self.way, way).abs() * u.max(v) < 1.5
            && (a.half + b.half - 2. * self.half).abs() < 0.3
    }
}

/// One side of a line: where each step goes to, after the point it bends towards.
pub(super) type Bent = Vec<(P2, P2)>;

/// The points of a line drawn in the picture itself.
pub(super) fn spots(points: &[(f32, f32, f32)]) -> Vec<Spot> {
    (0..points.len())
        .map(|i| {
            let (a, b) = (points[i.saturating_sub(1)], points[(i + 1).min(points.len() - 1)]);
            let (x, y, half) = points[i];
            Spot { at: (x, y), half, way: unit((b.0 - a.0, b.1 - a.1)), gone: 0. }
        })
        .collect()
}

fn unit((x, y): P2) -> P2 {
    let long = x.hypot(y).max(1e-6);
    (x / long, y / long)
}

/// A stretch of one cable in the picture.
struct Run {
    cord: u32,
    /// How much of the cable comes before it, and how much this is.
    before: f32,
    own: f32,
    /// Its points.
    from: usize,
    to: usize,
    lead: [Joint; 2],
    /// How far it is from the eye, for a slice of cables that lie side by side. Those on their
    /// way out of a socket are over the others.
    far: f32,
    /// How far the layer is that it lies in, in front of the gear.
    layer: f32,
}

/// Where a run has got to.
struct Tail<'l> {
    line: &'l Line,
    at: V3,
    /// The same as the camera has it.
    looked: V3,
    way: V3,
    /// How much of the cable comes before it, in millimetres.
    gone: f32,
    /// It is too close to the point before to be one of its own.
    skipped: bool,
    /// Part of a run. Otherwise it is hidden, by the same as what comes before it.
    open: bool,
    cover: Option<usize>,
}

/// Adds a point to those from a place on, without the ones that it makes needless.
fn add(spots: &mut Vec<Spot>, from: usize, spot: Spot) {
    while let Some([.., a, b]) = spots.get(from..)
        && b.between(a, &spot)
    {
        spots.pop();
    }
    spots.push(spot);
}

impl Run {
    fn of<'s>(&self, spots: &'s [Spot]) -> Stretch<'s> {
        Stretch { spots: spots.get(self.from..self.to).unwrap_or_default(), lead: self.lead }
    }
}

/// How a piece of a cable ends.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Joint {
    None,
    /// It goes on in a piece that is nearer, so it reaches a little under that.
    Under,
    /// It goes on in one that is farther, and as good as stops there. Where it reaches over
    /// that, it shows on whatever else is over it.
    Over,
}

/// How far the lines on a cable reach under the piece beside it, in pixels.
const LINE: f32 = 2.;

impl Joint {
    /// How far a line on the cable reaches past the cut, where so much is enough under another.
    fn lap(self, under: f32) -> f32 {
        match self {
            Self::Under => under,
            // Enough to close the seam, and only inside its darker edge. A line on the cable
            // goes a little farther, or a hair of the cable would show across it.
            Self::Over if under >= LINE => 1.3,
            Self::Over => (under - 0.5).clamp(0., 0.3),
            Self::None => 0.,
        }
    }
}

/// Points along a cable. The first and the last of them are part of the pieces beside it,
/// where there are any.
#[derive(Clone, Copy)]
pub(super) struct Stretch<'s> {
    pub spots: &'s [Spot],
    pub lead: [Joint; 2],
}

impl<'s> From<&'s [Spot]> for Stretch<'s> {
    fn from(spots: &'s [Spot]) -> Self {
        Self { spots, lead: [Joint::None; 2] }
    }
}

impl<'s> Stretch<'s> {
    /// Its points without those that are part of the pieces beside it.
    fn own(&self) -> &'s [Spot] {
        let [from, to] = self.lead.map(|l| usize::from(l != Joint::None));
        self.spots.get(from..self.spots.len().saturating_sub(to)).unwrap_or_default()
    }

    /// The place where it meets the piece before it or after it, and the ways into and out of
    /// there, if it turns sharply at that place.
    fn turn(&self, end: usize) -> Option<(P2, (P2, P2))> {
        let [a, b, c] = match end {
            0 => self.spots.first_chunk::<3>()?,
            _ => self.spots.last_chunk::<3>()?,
        };
        let way = |a: &Spot, b: &Spot| unit((b.at.0 - a.at.0, b.at.1 - a.at.1));
        let (was, way) = if end == 0 { (way(a, b), b.way) } else { (b.way, way(b, c)) };
        (self.lead[end] == Joint::Under && was.0 * way.0 + was.1 * way.1 < 0.94).then_some((b.at, (was, way)))
    }
}

/// A point so far to one side of another.
fn beside(at: P2, way: P2, by: f32) -> P2 {
    (at.0 + way.0 * by, at.1 + way.1 * by)
}

/// Where a line lies across a cable.
#[derive(Clone, Copy)]
pub(super) enum Across {
    /// So far from its middle, to one side or the other.
    At(f32),
    /// Where the light falls on it.
    Lit,
}

/// Where the light comes from in the picture: above, and a little from the left.
const LIGHT: P2 = (-0.34, -0.94);

/// Half the width of a cable from which it has a darker edge.
pub(super) const EDGED: f32 = 1.5;

/// Half the width of a plug up to which it is drawn as part of its cable.
pub(super) const THIN: f32 = 1.1;

/// Half the larger side of a plug in the picture up to which its parts do not show.
const SMALL: f32 = 3.5;

/// How a plug is coloured.
#[derive(Clone, Copy)]
enum Coat {
    Own,
    /// All in one colour, as part of a cable that is not the one looked at.
    Flat(Hsla),
}

/// From 0 to 1 while something goes from one size to another.
fn grown(size: f32, from: f32, to: f32) -> f32 {
    ((size - from) / (to - from)).clamp(0., 1.)
}

/// How much of a cable is inside its darker edge.
fn inside(half: f32) -> f32 {
    1. - 0.32 * grown(half, EDGED, 1.6 * EDGED)
}

impl<'a> Artist<'a> {
    /// Draws the cables that wait.
    pub(super) fn hang(&mut self) {
        if !self.waiting.is_empty() {
            let mut lines = std::mem::take(&mut self.waiting);
            // Back together, now that nothing goes between them.
            lines.sort_by(|a, b| a.cord.cmp(&b.cord).then(a.from.total_cmp(&b.from)));
            self.cables(lines.iter().copied(), true);
            lines.clear();
            self.waiting = lines;
        }
    }

    /// Draws cables that are not hidden by each other in any way that matters.
    /// `lines` must have the pieces of one cable in a row to have them joined. They are
    /// `whole` when they are not one thin slice of what is there.
    pub(super) fn cables<'l>(&mut self, lines: impl ExactSizeIterator<Item = &'l Line>, whole: bool) {
        // Points in the picture, run after run.
        let mut spots: Vec<Spot> = Vec::with_capacity(lines.len() * 12);
        let mut drawn: Vec<Run> = Vec::with_capacity(lines.len());
        // Those that point this way are behind the cables, and the others in front.
        let mut plugs: [Vec<(&Line, &Plug)>; 2] = Default::default();
        let mut last: Option<Tail> = None;
        for line in lines {
            let (mut points, mut ways) = (line.points.as_slice(), line.ways.as_slice());
            let mut thin: ([V3; 2], [V3; 2]);
            if let (Some(plug), [from, to], [way, _]) = (&line.plug, points, ways) {
                if plug.reach * self.frame.scale_at(self.frame.look(*from).z) >= THIN {
                    let cover = self.hidden_by(*from, plug.wide + 2.);
                    if cover.is_some() && cover == self.hidden_by(*to, plug.wide + 2.) {
                        continue;
                    }
                    let away = (self.frame.eye - *from).dot(*to - *from) < 0.;
                    plugs[usize::from(away)].push((line, plug));
                    continue;
                }
                // From far away it is no more than the last of its cable, and drawn with it.
                thin = ([*from, *to], [*way; 2]);
                if line.from > 0. {
                    thin = ([*to, *from], [*way * -1.; 2]);
                }
                (points, ways) = (&thin.0, &thin.1);
            }
            // How long it is matters only while light goes along it.
            let lit = self.cords.get(line.cord as usize).is_some_and(|c| c.1.is_some());
            let own = if lit { points.windows(2).map(|p| (p[1] - p[0]).length()).sum() } else { 0f32 };
            // Goes on from the piece before when it starts where that one ended.
            let start = points.first();
            let joins = last.as_ref().is_some_and(|tail| {
                tail.line.cord == line.cord && start.is_some_and(|p| (*p - tail.at).length() < 0.5)
            });
            if !joins {
                self.end(&mut drawn, &mut spots, last.take());
            }
            let (mut gone, mut before) = (line.from, points.first().copied().unwrap_or_default());
            for (point, way) in points.iter().zip(ways) {
                gone += (*point - before).length();
                before = *point;
                let looked = self.frame.look(*point);
                if looked.z < NEAR {
                    continue;
                }
                let cover = if lit { None } else { self.hidden_by(*point, line.radius * 1.5 + 2.) };
                let mut tail =
                    Tail { line, at: *point, looked, way: *way, gone, skipped: true, open: false, cover };
                // Between two places that one thing hides nothing is seen of it.
                if cover.is_some() && last.as_ref().is_some_and(|before| before.cover == cover) {
                    self.end(&mut drawn, &mut spots, last.take());
                    last = Some(tail);
                    continue;
                }
                if !last.as_ref().is_some_and(|before| before.open) {
                    let from = spots.len();
                    let mut lead = [Joint::None; 2];
                    match &last {
                        // It comes out from behind something.
                        Some(hidden) => {
                            spots.push(self.spot(hidden.line, hidden.looked, hidden.way, hidden.gone))
                        }
                        None => lead[0] = self.lead(line, 0, line.from, &mut spots),
                    }
                    let (cord, before, layer) = (line.cord, line.from, f32::INFINITY);
                    drawn.push(Run {
                        cord,
                        before,
                        own: 0.,
                        from,
                        to: from,
                        lead,
                        far: f32::INFINITY,
                        layer,
                    });
                }
                let Some(run) = drawn.last_mut() else { continue };
                run.layer = run.layer.min((self.frame.eye.z - point.z).abs());
                let from = run.from + usize::from(run.lead[0] != Joint::None);
                // Bends need fewer points when they are small.
                let step = if line.radius * self.frame.scale_at(looked.z) < 1. { 3. } else { 1.8 };
                let at = self.frame.place(looked);
                let before = spots.get(from..).and_then(<[_]>::last);
                tail.skipped = before.is_some_and(|l| (l.at.0 - at.0).hypot(l.at.1 - at.1) < step);
                tail.open = true;
                if !tail.skipped {
                    // A straight stretch starts where the bend before it ends, however small
                    // that is, or it would bend as well.
                    if let Some(before) = last.as_ref().filter(|b| b.open && b.skipped)
                        && (*point - before.at).length() > 40.
                    {
                        add(&mut spots, from, self.spot(before.line, before.looked, before.way, before.gone));
                    }
                    add(&mut spots, from, self.spot(line, looked, *way, gone));
                }
                last = Some(tail);
            }
            let Some(run) = drawn.last_mut().filter(|_| last.as_ref().is_some_and(|tail| tail.open)) else {
                continue;
            };
            run.own += own;
            if let [first, .., last] = points[..]
                && !whole
            {
                let to = |p: V3| p - self.frame.eye;
                run.far = if (last - first).unit().z.abs() > 0.7 {
                    to(first.lerp(last, 0.5)).length()
                } else {
                    let (at, way) = (to(line.main.0), line.main.1);
                    1e6 + (at - way * at.dot(way)).length()
                };
            }
        }
        self.end(&mut drawn, &mut spots, last);
        let (w, h) = (self.frame.width + 40., self.frame.height + 40.);
        drawn.retain(|run| {
            let points = run.of(&spots).spots;
            let seen = |s: &Spot| s.at.0 > -40. && s.at.1 > -40. && s.at.0 < w && s.at.1 < h;
            // Of a thin cable, a piece this short is lost between those beside it.
            let speck = |a: &Spot, b: &Spot| a.half < 0.9 && (a.at.0 - b.at.0).hypot(a.at.1 - b.at.1) < 1.2;
            let long = points.len() > 2 || points.len() == 2 && !speck(&points[0], &points[1]);
            long && points.iter().any(seen)
        });
        let [behind, before] = plugs;
        self.plugs(behind);
        self.runs(drawn, &spots, whole);
        self.plugs(before);
    }

    /// What hides a point of a cable that is so thick.
    fn hidden_by(&self, point: V3, near: f32) -> Option<usize> {
        // The fronts are all in one plane, and most points are on this side of it.
        let eye = self.frame.eye;
        let behind = self.covers.first().is_some_and(|c| {
            let at = c.area.min.z;
            c.axis == 2 && (eye.z - at) * (point.z - at) < 0.
        });
        let from = if behind { 0 } else { self.fronts };
        let hiding = self.covers.get(from..)?.iter().position(|c| c.hides(eye, point, near));
        hiding.map(|i| i + from)
    }

    /// Ends the last run where its cable was seen last.
    fn end(&self, drawn: &mut [Run], spots: &mut Vec<Spot>, tail: Option<Tail>) {
        let (Some(run), Some(tail)) = (drawn.last_mut(), tail.filter(|t| t.open)) else { return };
        let from = run.from + usize::from(run.lead[0] != Joint::None);
        if tail.skipped {
            add(spots, from, self.spot(tail.line, tail.looked, tail.way, tail.gone));
        }
        let whole = tail.line.points.last().is_some_and(|p| (*p - tail.at).length() < 0.5);
        if whole {
            run.lead[1] = self.lead(tail.line, 1, tail.gone, spots);
        }
        run.to = spots.len();
    }

    /// A point of a cable in the picture, from where it is in front of the camera.
    fn spot(&self, line: &Line, p: V3, way: V3, gone: f32) -> Spot {
        let d = self.frame.turn(way);
        let half = (line.radius * self.frame.scale_at(p.z)).max(0.55);
        // How the place in the picture changes along the cable, so that two pieces that meet
        // agree on it however few points each has.
        let way = unit((d.x * p.z - p.x * d.z, d.y * p.z - p.y * d.z));
        Spot { at: self.frame.place(p), half, way, gone: gone / (2. * line.radius) }
    }

    /// Adds the point where a cable goes on beyond an end that was cut. In a thin one no seam
    /// shows.
    fn lead(&self, line: &Line, end: usize, gone: f32, spots: &mut Vec<Spot>) -> Joint {
        let from = if end == 0 { line.points.first() } else { line.points.last() };
        let (Some(lead), Some(from)) = (line.lead[end], from.copied()) else { return Joint::None };
        let p = self.frame.look(lead.at);
        if p.z < NEAR || line.radius * self.frame.scale_at(p.z) <= EDGED {
            return Joint::None;
        }
        let (way, by) = if end == 0 { (from - lead.at, -1.) } else { (lead.at - from, 1.) };
        spots.push(self.spot(line, p, way, gone + by * way.length()));
        if (self.frame.eye - from).dot(lead.out) > 0. { Joint::Under } else { Joint::Over }
    }

    fn kind(&self, cord: u32) -> (Family, Shown) {
        self.kinds.get(cord as usize).copied().unwrap_or((Family::Unknown, Shown::Full))
    }

    /// The colour of a cable that is not the one looked at.
    fn faint(&self, colour: Hsla) -> Hsla {
        mix(self.c.deep, colour, 0.3).opacity(0.45)
    }

    fn edge(&self, colour: Hsla) -> Hsla {
        // What is nearly black has a lighter edge, or it would have none.
        shift(
            colour,
            if colour.l < 0.24 {
                0.13
            } else if self.c.dark {
                -0.2
            } else {
                -0.17
            },
        )
    }

    fn runs(&mut self, drawn: Vec<Run>, spots: &[Spot], whole: bool) {
        let of = |run: &Run| run.of(spots);
        let cords = self.cords.clone();
        let tone = |run: &Run| cords.get(run.cord as usize).copied();
        let key = |run: &Run| tone(run).map_or(0, |(c, _)| code(c));
        let (mut live, mut rest): (Vec<_>, Vec<_>) =
            drawn.into_iter().partition(|r| tone(r).is_some_and(|(_, lit)| lit.is_some()));
        rest.retain(|r| self.kind(r.cord).1 != Shown::Hidden);
        let (busy, kinds) = (self.busy, self.kinds.clone());
        let still = |r: &Run| busy || kinds.get(r.cord as usize).is_some_and(|k| k.1 == Shown::Faint);
        // Of whole cables those in the farthest layer go first, and of a layer one colour at a
        // time. Of a slice it is one cable at a time.
        let thin = !rest.iter().any(|r| of(r).spots.iter().any(|s| s.half > EDGED));
        let far = |r: &Run| match whole {
            // What is over what does not show in thin lines, and one colour is quicker.
            true if thin => 0.,
            true => r.layer,
            false => r.far,
        };
        rest.sort_by_cached_key(|r| {
            let far =
                if still(r) { 0 } else { -(far(r) / CORD_LAYER_MM * if whole { 1. } else { 100. }) as i64 };
            (!still(r), far, if whole || still(r) { key(r) } else { r.cord }, self.kind(r.cord).0)
        });
        let mut group = rest.as_slice();
        while let Some(first) = group.first() {
            let own = key(first);
            let what = self.kind(first.cord);
            let alike = |r: &&Run| key(r) == own && self.kind(r.cord) == what;
            let count = if !whole && !still(first) { 1 } else { group.iter().take_while(alike).count() };
            let (these, others) = group.split_at(count);
            group = others;
            let Some((colour, _)) = tone(first) else { continue };
            if still(first) {
                let faint = self.faint(colour);
                for run in these {
                    self.tube(faint, of(run), Across::At(0.), |_| 1., 0.);
                }
                continue;
            }
            let thick = these.iter().any(|r| of(r).spots.iter().any(|s| s.half > EDGED));
            if thick {
                let edge = self.edge(colour);
                for run in these {
                    self.tube(edge, of(run), Across::At(0.), |_| 1., 0.5);
                }
            }
            for run in these {
                self.tube(colour, of(run), Across::At(0.), inside, 1.2);
            }
            if !thick {
                continue;
            }
            self.lines(what.0, colour, these.iter().map(of));
        }
        live.sort_by_key(|r| r.cord);
        for piece in live {
            let Some((colour, Some(reach))) = tone(&piece) else { continue };
            let Stretch { spots, lead } = of(&piece);
            let bold: Vec<Spot> = spots.iter().map(|s| Spot { half: s.half.max(1.1), ..*s }).collect();
            let run = Stretch { spots: &bold, lead };
            self.glow(run, (reach - piece.before) / piece.own.max(1.));
            self.whole(colour, run);
            self.lines(self.kind(piece.cord).0, colour, std::iter::once(run));
        }
    }

    /// Draws a cable that has its darker edge however thin it is.
    pub(super) fn whole(&mut self, colour: Hsla, run: Stretch) {
        self.tube(self.edge(colour), run, Across::At(0.), |_| 1., 0.5);
        self.tube(colour, run, Across::At(0.), |half| inside(half).min(0.8), 1.2);
    }

    /// Draws the lines along cables of one kind and colour that say what they are, and the
    /// light on them.
    fn lines<'s>(&mut self, kind: Family, colour: Hsla, runs: impl Iterator<Item = Stretch<'s>> + Clone) {
        for stripe in form(kind).stripes {
            let ink = stripe_colour(stripe, colour);
            let share = stripe.share as f32;
            let wide = |half: f32| share.min(inside(half)) * grown(half * 2. * share, 0.7, 1.4);
            for run in runs.clone().filter(|r| r.spots.iter().any(|s| wide(s.half) > 0.)) {
                let across = Across::At(stripe.aside as f32);
                match stripe.dash {
                    Some(dash) => self.dashes(ink, run, dash, across, wide),
                    None => self.tube(ink, run, across, wide, LINE),
                }
            }
        }
        // A thin line of light along the upper side of each.
        let light = shift(colour, 0.16);
        let wide = |half: f32| 0.16 * grown(half, 2.4, 4.);
        for run in runs.filter(|r| r.spots.iter().any(|s| wide(s.half) > 0.)) {
            self.tube(light, run, Across::Lit, wide, LINE);
        }
    }

    /// Fills dashes along a cable. They stay where they are on it, wherever it is cut and
    /// however it is looked at.
    fn dashes(
        &mut self,
        colour: Hsla,
        cable: Stretch,
        (long, gap): (f64, f64),
        across: Across,
        share: impl Fn(f32) -> f32,
    ) {
        let spots = cable.own();
        let (Some(first), Some(last)) = (spots.first(), spots.last()) else { return };
        let (long, step) = (long as f32, (long + gap) as f32);
        // One that is cut goes on in the piece beside this one.
        let laps = cable.lead.map(|joint| joint.lap(LINE));
        let place = |a: &Spot, b: &Spot, gone: f32| {
            let spot = a.on(b, gone);
            let by =
                if gone <= first.gone { -laps[0] } else { 0. } + if gone >= last.gone { laps[1] } else { 0. };
            Spot { at: beside(spot.at, spot.way, by), ..spot }
        };
        let (w, h) = (self.frame.width, self.frame.height);
        let mut dash: Vec<Spot> = Vec::new();
        for (a, b) in spots.iter().zip(&spots[1..]) {
            // Only what is in the picture.
            let out = |k: fn(&Spot) -> f32, most: f32| {
                let round = a.half.max(b.half);
                k(a).max(k(b)) < -round || k(a).min(k(b)) > most + round
            };
            let seen = !out(|s| s.at.0, w) && !out(|s| s.at.1, h);
            let mut at = (a.gone / step).floor() * step;
            while at < b.gone {
                let (start, end) = (at.max(first.gone), (at + long).min(last.gone));
                at += step;
                if seen && start < b.gone && end > a.gone {
                    if start >= a.gone {
                        dash.clear();
                        dash.push(place(a, b, start));
                    } else if dash.is_empty() {
                        dash.push(*a);
                    }
                    if end > b.gone {
                        dash.push(*b);
                        continue;
                    }
                    dash.push(place(a, b, end));
                    self.tube(colour, dash.as_slice().into(), across, &share, 0.);
                }
                dash.clear();
            }
            if !seen {
                dash.clear();
            }
        }
    }

    /// Light round a line that is part of a lit run, as far along it as it has come.
    fn glow(&mut self, run: Stretch, share: f32) {
        if share <= 0. {
            return;
        }
        // Not over the pieces beside it.
        let spots = run.own();
        let step = |p: &[Spot]| (p[1].at.0 - p[0].at.0).hypot(p[1].at.1 - p[0].at.1);
        let mut left = spots.windows(2).map(step).sum::<f32>() * share.min(1.);
        let mut glow: Vec<Spot> = Vec::with_capacity(spots.len());
        glow.extend(spots.first());
        for pair in spots.windows(2) {
            let long = step(pair).max(1e-4);
            let t = (left / long).min(1.);
            let at = |a: f32, b: f32| a + (b - a) * t;
            let ends = (pair[0].at, pair[1].at);
            glow.push(Spot { at: (at(ends.0.0, ends.1.0), at(ends.0.1, ends.1.1)), ..pair[1] });
            left -= long;
            if left <= 0. {
                break;
            }
        }
        glow.iter_mut().for_each(|s| s.half += 3.2);
        let colour = mix(self.c.page, self.c.spark, 0.62);
        self.tube(colour, glow.as_slice().into(), Across::At(0.), |_| 1., 0.);
    }

    /// Fills a line along a cable that gets wider and narrower with it, as something round
    /// does in perspective. `share` is how much of the cable it takes where that is so thick.
    pub(super) fn tube(
        &mut self,
        colour: Hsla,
        cable: Stretch,
        across: Across,
        share: impl Fn(f32) -> f32,
        lap: f32,
    ) {
        let (Stretch { spots, lead }, all) = (cable, cable.spots.len());
        // Only round a sharp turn does it reach into the pieces beside it. Elsewhere a hair is
        // enough, and more would show on a cable in front.
        let turns = [cable.turn(0), cable.turn(1)];
        let whole = turns.map(|t| t.is_some() && lap > 1.);
        let from = usize::from(lead[0] != Joint::None && !whole[0]);
        let to = all - usize::from(lead[1] != Joint::None && !whole[1]);
        let Some(spots) = spots.get(from..to).filter(|s| s.len() > 1) else { return };
        let (count, mut gentle) = (spots.len(), true);
        let offset = |way: P2, half: f32| match across {
            Across::At(aside) => aside * half,
            // The same place whichever way the cable runs, and it does not jump in a bend.
            Across::Lit => (way.0 * LIGHT.1 - way.1 * LIGHT.0) * 0.4 * half,
        };
        let laps = lead.map(|joint| joint.lap(lap));
        // Its middle, and from there its two sides, each with the point it bends towards.
        let mut line = std::mem::take(&mut self.line);
        let (mut left, mut right) = std::mem::take(&mut self.sides);
        line.clear();
        left.clear();
        right.clear();
        let mut last: Option<(&Spot, [P2; 3])> = None;
        for (i, spot) in spots.iter().enumerate() {
            let over = match i {
                0 if !whole[0] => -laps[0],
                _ if i == count - 1 && !whole[1] => laps[1],
                _ => 0.,
            };
            let (way, normal) = (spot.way, (-spot.way.1, spot.way.0));
            let half = spot.half * share(spot.half);
            let at = beside(beside(spot.at, way, over), normal, offset(way, spot.half));
            let now = [at, beside(at, normal, half), beside(at, normal, -half)];
            let ahead = |a: P2, b: P2, way: P2| (b.0 - a.0) * way.0 + (b.1 - a.1) * way.1 > 0.;
            let Some((before, was)) = last else {
                last = Some((spot, now));
                line.push(Spot { at, half, way, gone: 0. });
                left.push((now[1], now[1]));
                right.push((now[2], now[2]));
                continue;
            };
            // On the inner side of a tight bend a line beside the middle would run back over
            // itself. It waits there until the cable has come round.
            if offset(way, 1.) != 0. && i + 1 < count && !ahead(was[0], at, way) {
                continue;
            }
            let turn = before.way.0 * way.0 + before.way.1 * way.1;
            let by = before.bend(spot).map(|by| {
                let way = unit((before.way.0 + way.0, before.way.1 + way.1));
                let (normal, half) = ((-way.1, way.0), (before.half + spot.half) / 2.);
                let more = (2. / (1. + turn).max(0.1)).sqrt();
                let (aside, half) = (offset(way, half), half * share(half));
                [0., half, -half].map(|h| beside(by, normal, (aside + h) * more))
            });
            let by = by.unwrap_or_else(|| [0, 1, 2].map(|k| along(was[k], was[k], now[k], 0.7)));
            // Neither side may run back over itself. In a thin line nobody sees that.
            let on = |k: usize| ahead(was[k], by[k], before.way) && ahead(by[k], now[k], way);
            gentle &= half < 1.2 || turn > -0.2 && on(1) && on(2);
            line.push(Spot { at, half, way, gone: 0. });
            left.push((by[1], now[1]));
            right.push((by[2], now[2]));
            last = Some((spot, now));
        }
        if gentle {
            // Up the one side and back along the other, whose steps go the other way round.
            let Some(&(_, end)) = right.last() else { return };
            left.push((end, end));
            for i in (1..right.len()).rev() {
                left.push((right[i].0, right[i - 1].1));
            }
            let start = left[0].1;
            left[0].0 = start;
            self.ink.bent(colour, &left);
        } else {
            self.joints(colour, &line);
        }
        (self.sides, self.line) = ((left, right), line);
        if lap <= 1. {
            for ((at, ways), spot) in turns.into_iter().flatten().zip([spots[0], spots[count - 1]]) {
                self.corner(colour, at, spot.half * share(spot.half), ways);
            }
        }
    }

    /// Fills a line with turns so sharp that its sides would fold over themselves: one
    /// straight stretch after the other, with the outside of each turn filled up.
    fn joints(&mut self, colour: Hsla, line: &[Spot]) {
        let mut before: Option<P2> = None;
        for pair in line.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let by = a.bend(&b).unwrap_or(beside(a.at, (b.at.0 - a.at.0, b.at.1 - a.at.1), 0.5));
            let long = (b.at.0 - a.at.0).hypot(b.at.1 - a.at.1).max(1e-3);
            let (mut at, mut half) = (a.at, a.half);
            for next in stretches(a.at, by, b.at) {
                let gone = (next.0 - a.at.0).hypot(next.1 - a.at.1) / long;
                let wide = a.half + (b.half - a.half) * gone.min(1.);
                let way = unit((next.0 - at.0, next.1 - at.1));
                let n = (-way.1, way.0);
                let sides = [
                    beside(at, n, half),
                    beside(next, n, wide),
                    beside(next, n, -wide),
                    beside(at, n, -half),
                ];
                self.ink.fill(colour, &sides);
                if let Some(was) = before.replace(way) {
                    self.corner(colour, at, half, (was, way));
                }
                (at, half) = (next, wide);
            }
        }
    }

    /// Fills up the outside of a turn from one way to another.
    fn corner(&mut self, colour: Hsla, at: P2, half: f32, (was, way): (P2, P2)) {
        let half = if was.0 * way.1 - was.1 * way.0 > 0. { -half } else { half };
        let between = |a: P2, b: P2| unit((a.0 + b.0, a.1 + b.1));
        let middle = between(was, way);
        let ways = [was, between(was, middle), middle, between(middle, way), way];
        let [a, b, c, d, e] = ways.map(|w| beside(at, (-w.1, w.0), half));
        self.ink.fill(colour, &[at, a, b, c, d, e]);
    }

    pub(super) fn round(&mut self, colour: Hsla, at: P2, r: f32) {
        let circle = CIRCLE.map(|(x, y)| (at.0 + (x - 0.5) * 2. * r, at.1 + (y - 0.5) * 2. * r));
        self.ink.fill(colour, &circle);
    }

    // ---- plugs -----------------------------------------------------------

    /// Draws plugs that all point the same way out of one plane.
    fn plugs(&mut self, mut plugs: Vec<(&Line, &Plug)>) {
        plugs.retain(|(line, _)| self.kind(line.cord).1 != Shown::Hidden);
        let scale =
            |line: &Line| line.points.first().map_or(0., |p| self.frame.scale_at(self.frame.look(*p).z));
        let eye = self.frame.eye;
        let far = plugs.iter().all(|(line, _)| scale(line) < 0.5);
        if far {
            plugs.sort_by_cached_key(|(line, _)| self.cords.get(line.cord as usize).map(|c| code(c.0)));
        } else {
            // They stand side by side, so how far away the socket is settles it.
            let away = |line: &Line| {
                line.points.first().map_or(0., |p| (p.x - eye.x).powi(2) + (p.y - eye.y).powi(2))
            };
            plugs.sort_by(|a, b| away(b.0).total_cmp(&away(a.0)));
        }
        let mut painted = Painted::default();
        for (line, plug) in plugs {
            let Some((colour, lit)) = self.cords.get(line.cord as usize).copied() else { continue };
            let faint = lit.is_none() && (self.busy || self.kind(line.cord).1 == Shown::Faint);
            let looked = [line.points[0], line.points[1]].map(|p| self.frame.look(p));
            if looked.iter().any(|p| p.z < NEAR) {
                continue;
            }
            let run = spots(&looked.map(|p| {
                let (x, y) = self.frame.place(p);
                (x, y, (plug.reach * self.frame.scale_at(p.z)).max(0.55))
            }));
            let half = plug.wide * self.frame.scale_at(looked[0].z);
            let (w, h) = (self.frame.width + 40., self.frame.height + 40.);
            let out = |s: &Spot| s.at.0 < -80. || s.at.1 < -80. || s.at.0 > w + 40. || s.at.1 > h + 40.;
            if run.iter().all(out) {
                continue;
            }
            painted.next(run.iter().map(|s| s.at), half * 1.5 + 3.);
            if let Some(reach) = lit {
                painted.paint(&mut self.ink);
                self.glow(run.as_slice().into(), (reach - line.from) / plug.long);
            }
            let coat = if faint { Coat::Flat(self.faint(colour)) } else { Coat::Own };
            if faint || half <= SMALL {
                let colour = if let Coat::Flat(faint) = coat { faint } else { colour };
                self.silhouette(line, plug, colour, &mut painted);
            } else {
                self.plug(line, plug, colour, coat, half, &mut painted);
            }
        }
        painted.paint(&mut self.ink);
    }

    /// The shape of a plug as a whole, in one colour. Its sides are where they are when it is
    /// drawn in full.
    fn silhouette(&self, line: &Line, plug: &Plug, colour: Hsla, painted: &mut Painted) {
        for hull in outlines(&self.frame, line, plug) {
            painted.fill(colour, &hull);
        }
    }

    /// One plug, slab after slab. `half` is about half its width in the picture.
    fn plug(&self, line: &Line, plug: &Plug, colour: Hsla, coat: Coat, half: f32, painted: &mut Painted) {
        let socket = line.points[0];
        let out = (line.points[1] - socket).unit().z;
        // Its parts come out of the one colour as it gets larger.
        let detail = if matches!(coat, Coat::Own) { grown(half, SMALL, 1.8 * SMALL) } else { 0. };
        let eye = self.frame.eye - socket;
        // Seen from beyond its end the parts nearest the socket are the farthest.
        let ahead = eye.z * out > plug.long * 0.5;
        let hidden = |s: &Slab| s.aside && (eye.y - s.at.1) * s.at.1 < 0.;
        let trunk = |s: &&Slab| !s.aside && (!s.fine || detail > 0.);
        let first = plug.slabs.iter().filter(|s| hidden(s));
        let last = plug.slabs.iter().filter(|s| s.aside && !hidden(s));
        let order: Vec<&Slab> = if ahead {
            first.chain(plug.slabs.iter().filter(trunk)).chain(last).collect()
        } else {
            first.chain(plug.slabs.iter().rev().filter(trunk)).chain(last).collect()
        };
        for slab in order {
            let skin = match (coat, slab.skin) {
                (Coat::Flat(faint), _) => faint,
                (_, Skin::Clear) => shift(colour, 0.16),
                (_, Skin::Metal) => {
                    shift(self.c.material(Material::Cage), if self.c.dark { 0.24 } else { 0.08 })
                }
                (_, Skin::Body) => colour,
                (_, Skin::Boot) => shift(colour, -0.04),
            };
            let skin =
                if detail < 1. && matches!(coat, Coat::Own) { mix(colour, skin, detail) } else { skin };
            self.slab(slab, socket, out, skin, detail, painted);
        }
        if detail > 0. && eye.z * out > plug.long {
            // Where the cable comes out of it.
            let edge = mix(colour, self.edge(colour), detail);
            for (colour, r) in [(edge, plug.cable), (colour, plug.cable * inside(f32::INFINITY))] {
                let ring = CIRCLE.map(|(x, y)| {
                    let across = v3(x - 0.5, y - 0.5, 0.) * (2. * r);
                    self.frame.place(self.frame.look(line.points[1] + across))
                });
                painted.step();
                painted.fill(colour, &ring);
            }
        }
    }

    fn slab(&self, slab: &Slab, socket: V3, out: f32, skin: Hsla, detail: f32, painted: &mut Painted) {
        let eye = self.frame.eye;
        // Corners cut off by less than a pixel are as good as whole.
        let plain = slab.from.cut.max(slab.to.cut) * self.frame.scale_at(self.frame.look(socket).z) < 0.8;
        let count = if plain { 4 } else { 8 };
        let ring = |e: &End| {
            let around = if plain { square(e) } else { corners(e) };
            around.map(|(x, y)| socket + v3(slab.at.0 + x, slab.at.1 + y, e.out * out))
        };
        let (near, far) = (ring(&slab.from), ring(&slab.to));
        let axis = socket + v3(slab.at.0, slab.at.1, slab.from.out * out);
        let mut faces: [Option<V3>; 8] = [None; 8];
        for (i, face) in faces.iter_mut().enumerate().take(count) {
            let next = (i + 1) % count;
            // From corner to corner across it: a side that has come to a point has no edge.
            let normal = (far[next] - near[i]).cross(far[i] - near[next]);
            let normal =
                if normal.dot(near[i] + near[next] - axis * 2.) < 0. { normal * -1. } else { normal };
            *face = (normal.dot(eye - near[i]) > 0.).then(|| normal.unit());
        }
        let cap = (eye.z - far[0].z) * out > 0.;
        let place = |p: V3| self.frame.place(self.frame.look(p));
        let (near, far) = (near.map(place), far.map(place));
        painted.step();
        let edged = grown(detail, 0.35, 1.);
        if edged > 0. {
            // The dark edge that cables have too: along whatever is seen against something else.
            let scale = self.frame.scale_at(self.frame.look(axis).z);
            let wide = (scale * 0.8).min(2.6) * edged;
            let edge = self.edge(skin);
            for i in 0..count {
                let (before, next) = ((i + count - 1) % count, (i + 1) % count);
                if faces[before].is_some() != faces[i].is_some() {
                    painted.line(edge, near[i], far[i], wide);
                }
                if faces[i].is_some() {
                    painted.line(edge, near[i], near[next], wide);
                }
                if faces[i].is_some() != cap {
                    painted.line(edge, far[i], far[next], wide);
                }
            }
        }
        painted.step();
        for (i, face) in faces.iter().enumerate() {
            let Some(normal) = face else { continue };
            let next = (i + 1) % count;
            let colour = self.shaded(skin, *normal, detail);
            painted.fill(colour, &[near[i], near[next], far[next], far[i]]);
        }
        if cap {
            let colour = self.shaded(skin, v3(0., 0., out), detail);
            painted.fill(colour, &far[..count]);
        }
    }

    /// A colour as the light of the room falls on it from one side.
    fn shaded(&self, colour: Hsla, normal: V3, detail: f32) -> Hsla {
        if detail <= 0. {
            return colour;
        }
        // From above and a little from the left, as on the gear.
        const LIGHT: [f32; 6] = [0.02, -0.06, -0.13, 0.07, -0.06, 0.];
        let on = |axis: usize| {
            let along = normal.on(axis);
            let side = 2 * axis + usize::from(along > 0.);
            along * along * LIGHT[self.turn.map_or(side, |t| t.side(side))]
        };
        // In steps, so that plugs that stand alike are one colour.
        let light = ((on(0) + on(1) + on(2)) * detail * 100.).round() / 100.;
        shift(colour, light)
    }
}

/// Shapes of plugs that wait to be drawn. Those that do not touch need no order among them,
/// so all that are at the same step go together, colour by colour.
#[derive(Default)]
struct Painted {
    points: Vec<P2>,
    /// The step, the colour, and its points.
    shapes: Vec<(u32, u32, Hsla, std::ops::Range<usize>)>,
    /// Where each plug is, and the step after its last.
    places: Vec<([f32; 4], u32)>,
    step: u32,
}

impl Painted {
    /// Starts a plug that covers these points and so much round them.
    fn next(&mut self, points: impl Iterator<Item = P2>, round: f32) {
        self.done();
        let mut area = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for (x, y) in points {
            area = [
                area[0].min(x - round),
                area[1].min(y - round),
                area[2].max(x + round),
                area[3].max(y + round),
            ];
        }
        let touches = |o: &[f32; 4]| o[0] < area[2] && area[0] < o[2] && o[1] < area[3] && area[1] < o[3];
        // On top of all that it may cover.
        self.step = self.places.iter().filter(|p| touches(&p.0)).map(|p| p.1).max().unwrap_or(0);
        self.places.push((area, self.step));
    }

    fn done(&mut self) {
        if let Some(last) = self.places.last_mut() {
            last.1 = self.step + 1;
        }
    }

    fn step(&mut self) {
        self.step += 1;
    }

    fn fill(&mut self, colour: Hsla, points: &[P2]) {
        let from = self.points.len();
        self.points.extend_from_slice(points);
        self.shapes.push((self.step, code(colour), colour, from..self.points.len()));
    }

    fn line(&mut self, colour: Hsla, a: P2, b: P2, width: f32) {
        let way = unit((b.0 - a.0, b.1 - a.1));
        let normal = (-way.1, way.0);
        let by = width / 2.;
        self.fill(
            colour,
            &[beside(a, normal, by), beside(b, normal, by), beside(b, normal, -by), beside(a, normal, -by)],
        );
    }

    fn paint(&mut self, ink: &mut Ink) {
        self.shapes.sort_by_key(|s| (s.0, s.1));
        for (.., colour, points) in self.shapes.drain(..) {
            ink.fill(colour, self.points.get(points).unwrap_or_default());
        }
        self.points.clear();
        self.places.clear();
        self.step = 0;
    }
}

/// A number for a colour, for putting those that are the same together.
pub(super) fn code(c: Hsla) -> u32 {
    ((c.h * 255.) as u32) << 16 | ((c.s * 255.) as u32) << 8 | (c.l * 255.) as u32
}

/// The shape a rope takes round some points.
fn round_about(points: &mut [P2]) -> Vec<P2> {
    points.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut out: Vec<P2> = Vec::with_capacity(points.len());
    for back in [false, true] {
        let start = out.len();
        for i in 0..points.len() {
            let p = points[if back { points.len() - 1 - i } else { i }];
            while let Some([.., a, b]) = out.get(start..)
                && (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0) <= 0.
            {
                out.pop();
            }
            out.push(p);
        }
        // The last of one way is the first of the other.
        out.pop();
    }
    out
}

/// The two halves of a plug as it is in the picture, one after the other along it.
pub(super) fn outlines(frame: &Frame, line: &Line, plug: &Plug) -> [Vec<P2>; 2] {
    let way = (line.points[1] - line.points[0]) * (1. / plug.long);
    let ends = plug.outline.map(|e| {
        let middle = line.points[0] + way * e.out;
        corners(&e).map(|(x, y)| frame.place(frame.look(middle + v3(x, y, 0.))))
    });
    [0, 1].map(|i| {
        let mut points = [(0., 0.); 16];
        points[..8].copy_from_slice(&ends[i]);
        points[8..].copy_from_slice(&ends[i + 1]);
        round_about(&mut points)
    })
}

/// The same as if nothing were cut off. The last four are not used.
fn square(e: &End) -> [P2; 8] {
    let (w, h) = e.half;
    [(w, h), (-w, h), (-w, -h), (w, -h), (w, h), (-w, h), (-w, -h), (w, -h)]
}

/// The corners of one end of a slab, one after the other round it.
fn corners(e: &End) -> [P2; 8] {
    let ((w, h), c) = (e.half, e.cut);
    [(w, h - c), (w - c, h), (c - w, h), (-w, h - c), (-w, c - h), (c - w, -h), (w - c, -h), (w, c - h)]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Light and dashes keep off the pieces beside it, however short this one is.
    #[test]
    fn a_piece_has_its_own_points_without_those_of_its_neighbours() {
        let spot = |x: f32| Spot { at: (x, 0.), half: 2., way: (1., 0.), gone: x };
        let spots = [spot(0.), spot(1.), spot(2.), spot(3.)];
        let own = |lead| Stretch { spots: &spots, lead }.own().iter().map(|s| s.gone).collect::<Vec<_>>();
        assert_eq!(own([Joint::None; 2]), [0., 1., 2., 3.]);
        assert_eq!(own([Joint::Under, Joint::None]), [1., 2., 3.]);
        assert_eq!(own([Joint::Over, Joint::Under]), [1., 2.]);
        assert!(Stretch { spots: &spots[..1], lead: [Joint::Under; 2] }.own().is_empty());
    }

    /// A dash is where it is on the cable, also where that goes away from the eye.
    #[test]
    fn a_place_between_two_is_found_by_how_much_of_the_cable_has_gone_by() {
        let spot = |x: f32, half: f32, gone: f32| Spot { at: (x, 0.), half, way: (1., 0.), gone };
        let (near, far) = (spot(0., 4., 10.), spot(90., 2., 30.));
        assert_eq!(near.on(&far, 10.).at, near.at);
        assert_eq!(near.on(&far, 30.).at, far.at);
        // Twice as far away it is half as long, so the first half takes two thirds.
        let middle = near.on(&far, 20.);
        assert!((middle.at.0 - 60.).abs() < 0.01 && (middle.half - 8. / 3.).abs() < 0.01);
    }
}
