//! The order to draw solids in.
//!
//! Space is cut in two by a plane along an axis, again and again, until each
//! cell holds one thing. Whatever is on the eye's side of a plane can never be
//! hidden by what is on the other side, so drawing the far side of every plane
//! before the near side is right from anywhere, and holds in perspective. The
//! cuts do not depend on the camera, so they are made once.

use super::{V3, v3};

/// A box along the axes. A flat one, with no thickness one way, is a sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box3 {
    pub min: V3,
    pub max: V3,
}

/// How much two solids may share before they count as overlapping.
const SLACK: f32 = 0.05;
/// Deeper than any sound cut goes. Only overlapping solids get here.
const MAX_DEPTH: usize = 60;

impl Box3 {
    pub fn new(a: V3, b: V3) -> Self {
        Self {
            min: v3(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z)),
            max: v3(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z)),
        }
    }

    /// The box round some points, or nothing without any.
    pub fn round(points: impl IntoIterator<Item = V3>) -> Option<Self> {
        points.into_iter().map(|p| Self { min: p, max: p }).reduce(|a, b| a.with(&b))
    }

    pub fn with(&self, o: &Self) -> Self {
        Self {
            min: v3(self.min.x.min(o.min.x), self.min.y.min(o.min.y), self.min.z.min(o.min.z)),
            max: v3(self.max.x.max(o.max.x), self.max.y.max(o.max.y), self.max.z.max(o.max.z)),
        }
    }

    pub fn grown(&self, by: f32) -> Self {
        Self { min: self.min - v3(by, by, by), max: self.max + v3(by, by, by) }
    }

    pub fn middle(&self) -> V3 {
        (self.min + self.max) * 0.5
    }

    pub fn holds(&self, p: V3) -> bool {
        (0..3).all(|a| p.on(a) >= self.min.on(a) && p.on(a) <= self.max.on(a))
    }

    pub fn corners(&self) -> [V3; 8] {
        let (a, b) = (self.min, self.max);
        [
            v3(a.x, a.y, a.z),
            v3(b.x, a.y, a.z),
            v3(b.x, b.y, a.z),
            v3(a.x, b.y, a.z),
            v3(a.x, a.y, b.z),
            v3(b.x, a.y, b.z),
            v3(b.x, b.y, b.z),
            v3(a.x, b.y, b.z),
        ]
    }

    /// How far along a ray it is met, in lengths of `along`.
    pub fn meets(&self, from: V3, along: V3) -> Option<f32> {
        let (mut near, mut far) = (0f32, f32::INFINITY);
        for axis in 0..3 {
            let (o, d) = (from.on(axis), along.on(axis));
            let (low, high) = (self.min.on(axis), self.max.on(axis));
            if d.abs() < 1e-12 {
                if o < low || o > high {
                    return None;
                }
                continue;
            }
            let (a, b) = ((low - o) / d, (high - o) / d);
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
        // A sheet is met at a single distance, so allow for rounding.
        (near <= far + near.abs() * 1e-5).then_some(near)
    }
}

/// Something with a place in the order.
pub trait Piece: Sized {
    fn bounds(&self) -> Box3;

    /// The parts of it below and above a plane.
    fn split(self, axis: usize, at: f32) -> (Option<Self>, Option<Self>);

    /// Whether it may be cut wherever that helps, as cables may. Solids are cut
    /// only when there is no other way.
    fn is_loose(&self) -> bool {
        false
    }

    /// How thick a layer of loose pieces may be before they are drawn as one.
    fn layer(&self) -> f32 {
        f32::INFINITY
    }

    /// How many loose pieces it is.
    fn count(&self) -> usize {
        1
    }

    /// How many cuts a plane would make through it.
    fn cuts(&self, axis: usize, at: f32) -> usize {
        let b = self.bounds();
        usize::from(b.min.on(axis) < at && b.max.on(axis) > at)
    }
}

/// A plane across one axis. Sheets lying in it go to the side it names.
#[derive(Clone, Copy, Debug)]
struct Plane {
    axis: usize,
    at: f32,
    ties_above: bool,
}

impl Plane {
    /// Whether a box is above the plane, or nothing when it is on both sides.
    fn side(&self, b: &Box3) -> Option<bool> {
        let (low, high) = (b.min.on(self.axis), b.max.on(self.axis));
        match (high <= self.at + SLACK, low >= self.at - SLACK) {
            (true, true) => Some(self.ties_above),
            (true, false) => Some(false),
            (false, true) => Some(true),
            (false, false) => None,
        }
    }

    /// How many of some solids it leaves below, above and cut.
    fn count(&self, solids: &[Box3]) -> (usize, usize, usize) {
        solids.iter().fold((0, 0, 0), |(below, above, cut), b| match self.side(b) {
            Some(false) => (below + 1, above, cut),
            Some(true) => (below, above + 1, cut),
            None => (below, above, cut + 1),
        })
    }
}

/// Things cut up so that they can be drawn from back to front.
#[derive(Clone, Debug)]
pub enum Order<T> {
    Cell(Vec<T>),
    Cut {
        axis: usize,
        at: f32,
        below: Box<Self>,
        above: Box<Self>,
    },
    /// Loose pieces with nothing solid among them: as they are, and cut into layers.
    Loose {
        whole: Vec<T>,
        bounds: Box3,
        layers: Box<Self>,
    },
}

/// What to visit of loose pieces that lie together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loose {
    Nothing,
    Whole,
    Layers,
}

impl<T> Default for Order<T> {
    fn default() -> Self {
        Self::Cell(Vec::new())
    }
}

impl<T: Piece + Clone> Order<T> {
    pub fn new(pieces: Vec<T>) -> Self {
        Self::cut(pieces, 0, false)
    }

    fn cut(pieces: Vec<T>, depth: usize, loose: bool) -> Self {
        if depth >= MAX_DEPTH {
            return Self::Cell(pieces);
        }
        let solids: Vec<Box3> = pieces.iter().filter(|p| !p.is_loose()).map(Piece::bounds).collect();
        if solids.is_empty() && !loose {
            let Some(bounds) = pieces.iter().map(Piece::bounds).reduce(|a, b| a.with(&b)) else {
                return Self::default();
            };
            let layers = Box::new(Self::cut(pieces.clone(), depth, true));
            return Self::Loose { whole: pieces, bounds, layers };
        }
        let plane = match solids.as_slice() {
            [] => layer_plane(&pieces),
            [one] => face_plane(one, &pieces),
            _ => clean_plane(&solids, &pieces).or_else(|| forced_plane(&solids)),
        };
        let Some(plane) = plane else {
            // What is loose and still here is inside the solid, so out of sight.
            let alone = solids.len() == 1;
            return Self::Cell(pieces.into_iter().filter(|p| !alone || !p.is_loose()).collect());
        };
        let Plane { axis, at, .. } = plane;
        let (mut below, mut above) = (Vec::new(), Vec::new());
        for piece in pieces {
            match plane.side(&piece.bounds()) {
                Some(false) => below.push(piece),
                Some(true) => above.push(piece),
                None => {
                    let (low, high) = piece.split(axis, at);
                    below.extend(low);
                    above.extend(high);
                }
            }
        }
        let [below, above] = [below, above].map(|side| Box::new(Self::cut(side, depth + 1, loose)));
        Self::Cut { axis, at, below, above }
    }
}

impl<T> Order<T> {
    /// Visits everything so that nothing is hidden by what came before it.
    pub fn back_to_front<'a>(&'a self, eye: V3, visit: &mut impl FnMut(&'a T)) {
        self.visit(eye, &|_| Loose::Layers, visit);
    }

    /// The same, where `loose` says from their bounds how to take loose pieces.
    pub fn visit<'a>(&'a self, eye: V3, loose: &impl Fn(&Box3) -> Loose, visit: &mut impl FnMut(&'a T)) {
        match self {
            Self::Cell(things) => things.iter().for_each(visit),
            Self::Loose { whole, bounds, layers } => match loose(bounds) {
                Loose::Nothing => {}
                Loose::Whole => whole.iter().for_each(visit),
                Loose::Layers => layers.visit(eye, loose, visit),
            },
            Self::Cut { axis, at, below, above } => {
                let (far, near) = if eye.on(*axis) < *at { (above, below) } else { (below, above) };
                far.visit(eye, loose, visit);
                near.visit(eye, loose, visit);
            }
        }
    }

    /// Everything, in no useful order.
    pub fn all(&self) -> Vec<&T> {
        let mut out = Vec::new();
        self.back_to_front(V3::default(), &mut |t| out.push(t));
        out
    }
}

/// A plane with every solid wholly on one side: the one that cuts the fewest
/// loose pieces, and of those the one nearest the middle.
fn clean_plane<T: Piece>(solids: &[Box3], pieces: &[T]) -> Option<Plane> {
    let mut best: Option<((usize, usize), Plane)> = None;
    for axis in 0..3 {
        let mut spans: Vec<(f32, f32)> = solids.iter().map(|b| (b.min.on(axis), b.max.on(axis))).collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut reach = f32::NEG_INFINITY;
        let mut clean: Vec<(usize, f32, f32)> = Vec::new();
        for (i, (low, high)) in spans.iter().enumerate() {
            if i > 0 && reach <= *low + SLACK {
                clean.push((i.abs_diff(spans.len() - i), reach, *low));
            }
            reach = reach.max(*high);
        }
        clean.sort_by_key(|c| c.0);
        // Counting the cuts takes a while, so only the most even few are tried.
        for (uneven, from, to) in clean.into_iter().take(6) {
            for plane in
                [Plane { axis, at: from, ties_above: false }, Plane { axis, at: to, ties_above: true }]
            {
                let (below, above, _) = plane.count(solids);
                if below == 0 || above == 0 {
                    continue;
                }
                let cuts = pieces.iter().filter(|p| p.is_loose()).map(|p| p.cuts(axis, plane.at)).sum();
                if best.is_none_or(|(score, _)| (cuts, uneven) < score) {
                    best = Some(((cuts, uneven), plane));
                }
            }
        }
    }
    best.map(|(_, plane)| plane)
}

/// Solids that lock together: the plane along one of their faces that cuts the
/// fewest of them and still tells some apart. Nothing if they fill the same space.
fn forced_plane(solids: &[Box3]) -> Option<Plane> {
    let mut best: Option<((usize, usize), Plane)> = None;
    for axis in 0..3 {
        for solid in solids {
            let (low, high) = (solid.min.on(axis), solid.max.on(axis));
            for plane in
                [Plane { axis, at: low, ties_above: true }, Plane { axis, at: high, ties_above: false }]
            {
                let (below, above, cut) = plane.count(solids);
                // Each side has to end up with less than all of it.
                if below > 0 && above > 0 {
                    let score = (cut, below.abs_diff(above));
                    if best.is_none_or(|(b, _)| score < b) {
                        best = Some((score, plane));
                    }
                }
            }
        }
    }
    best.map(|(_, plane)| plane)
}

/// A face of the only solid in a cell that has loose pieces beyond it.
fn face_plane<T: Piece>(solid: &Box3, pieces: &[T]) -> Option<Plane> {
    let loose: Vec<(&T, Box3)> = pieces.iter().filter(|p| p.is_loose()).map(|p| (p, p.bounds())).collect();
    let mut best: Option<(usize, Plane)> = None;
    for axis in 0..3 {
        let (low, high) = (solid.min.on(axis), solid.max.on(axis));
        for (at, ties_above, beyond) in [
            (low, true, loose.iter().any(|(_, b)| b.min.on(axis) < low - SLACK)),
            (high, false, loose.iter().any(|(_, b)| b.max.on(axis) > high + SLACK)),
        ] {
            let cuts = loose.iter().map(|(p, _)| p.cuts(axis, at)).sum();
            if beyond && best.is_none_or(|(least, _)| cuts < least) {
                best = Some((cuts, Plane { axis, at, ties_above }));
            }
        }
    }
    best.map(|(_, plane)| plane)
}

/// Cuts loose pieces into thin layers, the way they lie.
fn layer_plane<T: Piece>(pieces: &[T]) -> Option<Plane> {
    let thick = pieces.iter().map(Piece::layer).fold(f32::INFINITY, f32::min);
    let all = pieces.iter().map(Piece::bounds).reduce(|a, b| a.with(&b))?;
    let size = all.max - all.min;
    // Always by depth first, so that two cables are over each other the same way all along.
    let axis = 2;
    if !thick.is_finite() || size.on(axis) <= thick * 0.9 {
        return None;
    }
    // Near the middle, but between two layers and not through one.
    let middle = all.middle().on(axis);
    (0..8)
        .flat_map(|i| [middle + i as f32 * thick / 8., middle - i as f32 * thick / 8.])
        .filter(|at| *at > all.min.on(axis) + SLACK && *at < all.max.on(axis) - SLACK)
        .map(|at| (pieces.iter().map(|p| p.cuts(axis, at)).sum::<usize>(), at))
        .min_by(|a, b| a.0.cmp(&b.0).then((a.1 - middle).abs().total_cmp(&(b.1 - middle).abs())))
        // Two layers are always kept apart. What only passes through a single one stays whole.
        .filter(|(cuts, _)| size.on(axis) > thick * 1.3 || *cuts < pieces.iter().map(Piece::count).sum())
        .map(|(_, at)| Plane { axis, at, ties_above: true })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Dice;

    /// A box that remembers which one it was cut from.
    #[derive(Clone, Debug)]
    struct Brick(usize, Box3);

    /// The same as something that is cut into layers.
    #[derive(Clone, Debug)]
    enum Mixed {
        Solid(Brick),
        Soft(Brick),
    }

    impl Piece for Mixed {
        fn bounds(&self) -> Box3 {
            let (Self::Solid(b) | Self::Soft(b)) = self;
            b.1
        }
        fn split(self, axis: usize, at: f32) -> (Option<Self>, Option<Self>) {
            let (kind, b): (fn(Brick) -> Self, _) = match self {
                Self::Solid(b) => (Self::Solid, b),
                Self::Soft(b) => (Self::Soft, b),
            };
            let (low, high) = b.split(axis, at);
            (low.map(kind), high.map(kind))
        }
        fn is_loose(&self) -> bool {
            matches!(self, Self::Soft(_))
        }
        fn layer(&self) -> f32 {
            5.
        }
    }

    impl Piece for Brick {
        fn bounds(&self) -> Box3 {
            self.1
        }
        fn split(self, axis: usize, at: f32) -> (Option<Self>, Option<Self>) {
            let (mut low, mut high) = (self.1, self.1);
            low.max = low.max.with(axis, at);
            high.min = high.min.with(axis, at);
            (Some(Self(self.0, low)), Some(Self(self.0, high)))
        }
    }

    fn some(dice: &mut Dice, low: f32, high: f32) -> f32 {
        low + dice.below(10_000) as f32 / 10_000. * (high - low)
    }

    /// Draws from one eye along many rays, and checks that the last thing drawn
    /// on each ray is the first thing the ray meets.
    fn check(bricks: &[Brick], order: &Order<Brick>, eye: V3, dice: &mut Dice, rays: usize) -> usize {
        let mut drawn = Vec::new();
        order.back_to_front(eye, &mut |b: &Brick| drawn.push(b.clone()));
        let mut met = 0;
        for _ in 0..rays {
            let aim = v3(some(dice, 0., 100.), some(dice, 0., 100.), some(dice, 0., 100.));
            let along = (aim - eye).unit();
            let first = bricks
                .iter()
                .filter_map(|b| Some((b.1.meets(eye, along)?, b.0)))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let top = drawn.iter().rev().find_map(|b| Some((b.1.meets(eye, along)?, b.0)));
            let (Some(first), Some(top)) = (first, top) else {
                assert_eq!(first.is_some(), top.is_some());
                continue;
            };
            met += 1;
            // Two that touch can be met at one distance.
            assert!(first.1 == top.1 || (first.0 - top.0).abs() < 0.02, "eye {eye:?}: {first:?} {top:?}");
        }
        met
    }

    fn scatter(dice: &mut Dice, count: usize) -> Vec<Brick> {
        let mut bricks: Vec<Brick> = Vec::new();
        for _ in 0..count * 20 {
            if bricks.len() == count {
                break;
            }
            let at = v3(some(dice, 0., 90.), some(dice, 0., 90.), some(dice, 0., 90.));
            let size = v3(some(dice, 1., 50.), some(dice, 1., 50.), some(dice, 1., 50.));
            // Some are sheets, like the faces of gear.
            let size = if dice.one_in(4) { size.with(dice.below(3), 0.) } else { size };
            let new = Box3 { min: at, max: at + size };
            let apart = |b: &Box3| {
                (0..3).any(|a| new.max.on(a) + 0.5 < b.min.on(a) || b.max.on(a) + 0.5 < new.min.on(a))
            };
            if bricks.iter().all(|b| apart(&b.1)) {
                bricks.push(Brick(bricks.len(), new));
            }
        }
        bricks
    }

    #[test]
    fn whatever_is_nearest_is_drawn_last_from_anywhere() {
        let mut dice = Dice(7);
        let mut met = 0;
        for _ in 0..60 {
            let bricks = scatter(&mut dice, 24);
            let order = Order::new(bricks.clone());
            for _ in 0..12 {
                let eye = v3(
                    some(&mut dice, -300., 400.),
                    some(&mut dice, -300., 400.),
                    some(&mut dice, -300., 400.),
                );
                if bricks.iter().all(|b| !b.1.grown(0.1).holds(eye)) {
                    met += check(&bricks, &order, eye, &mut dice, 60);
                }
            }
        }
        assert!(met > 20_000, "only {met} rays met anything");
    }

    #[test]
    fn loose_pieces_are_visited_whole_in_layers_or_not_at_all() {
        let wall = Mixed::Solid(Brick(0, Box3::new(v3(0., 0., 0.), v3(100., 100., 10.))));
        let bundle = Mixed::Soft(Brick(1, Box3::new(v3(0., 0., 20.), v3(100., 100., 50.))));
        let order = Order::new(vec![bundle, wall]);
        let visited = |how: Loose| {
            let mut seen = Vec::new();
            order.visit(v3(50., 50., 300.), &|_| how, &mut |m: &Mixed| {
                seen.push((matches!(m, Mixed::Soft(_)), m.bounds()));
            });
            // The wall is behind the bundle, so it always comes first.
            assert!(!seen[0].0 && seen[1..].iter().all(|m| m.0), "{seen:?}");
            seen.split_off(1)
        };
        assert!(visited(Loose::Nothing).is_empty());
        let whole = visited(Loose::Whole);
        assert_eq!((whole.len(), whole[0].1.min.z, whole[0].1.max.z), (1, 20., 50.));
        let layers = visited(Loose::Layers);
        assert!(layers.len() > 2 && layers.windows(2).all(|l| l[0].1.max.z <= l[1].1.min.z + 0.01));
    }

    #[test]
    fn solids_locked_in_a_ring_are_cut_to_put_them_in_order() {
        // Four bars, each over the next one's end: no order of whole bars is right.
        let bar = |i, a, b| Brick(i, Box3::new(a, b));
        let bricks = vec![
            bar(0, v3(0., 0., 0.), v3(60., 20., 100.)),
            bar(1, v3(60., 0., 0.), v3(100., 60., 100.)),
            bar(2, v3(40., 60., 0.), v3(100., 100., 100.)),
            bar(3, v3(0., 20., 0.), v3(40., 100., 100.)),
        ];
        let order = Order::new(bricks.clone());
        assert!(order.all().len() > 4);
        let mut dice = Dice(3);
        for eye in [v3(-200., 50., 40.), v3(50., 300., 250.), v3(50., 50., 400.), v3(300., -90., -100.)] {
            check(&bricks, &order, eye, &mut dice, 300);
        }
    }

    #[test]
    fn solids_in_the_same_place_do_not_go_on_for_ever() {
        let same = Box3::new(v3(0., 0., 0.), v3(10., 10., 10.));
        let bricks: Vec<Brick> = (0..40).map(|i| Brick(i, same)).collect();
        assert_eq!(Order::new(bricks).all().len(), 40);
        let nested = vec![Brick(0, same), Brick(1, same.grown(-2.)), Brick(2, same.grown(3.))];
        assert!(!Order::new(nested).all().is_empty());
        assert!(Order::<Brick>::new(Vec::new()).all().is_empty());
    }

    #[test]
    fn a_ray_meets_boxes_and_sheets() {
        let sheet = Box3::new(v3(0., 0., 5.), v3(10., 10., 5.));
        assert_eq!(sheet.meets(v3(5., 5., 0.), v3(0., 0., 1.)), Some(5.));
        assert_eq!(sheet.meets(v3(50., 5., 0.), v3(0., 0., 1.)), None);
        assert_eq!(sheet.meets(v3(5., 5., 9.), v3(0., 0., 1.)), None);
    }
}
