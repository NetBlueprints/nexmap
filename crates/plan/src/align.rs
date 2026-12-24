//! Snap guides while dragging: line up with what is near, or keep equal gaps.
//!
//! Build a [`SnapIndex`] when a drag starts and ask it on every frame. The index
//! holds the still objects sorted by edge, so a frame looks only at edges close to
//! the moving ones.

use std::collections::HashSet;

use nexmap_engine::topology::is_parked;
use nexmap_model::{Document, Id, ObjectContent, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

impl Axis {
    fn other(self) -> Self {
        match self {
            Self::X => Self::Y,
            Self::Y => Self::X,
        }
    }

    fn low(self, r: &Rect) -> f64 {
        match self {
            Self::X => r.x,
            Self::Y => r.y,
        }
    }

    fn size(self, r: &Rect) -> f64 {
        match self {
            Self::X => r.width,
            Self::Y => r.height,
        }
    }

    fn high(self, r: &Rect) -> f64 {
        self.low(r) + self.size(r)
    }
}

/// A line to draw while dragging, in scene coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Guide {
    /// Edges or centres that line up. For `Axis::X` the line is vertical at x = `at`.
    Line { axis: Axis, at: f64, start: f64, end: f64 },
    /// One of a set of equal gaps, measured along `axis` and drawn at `at` across it.
    Gap { axis: Axis, at: f64, start: f64, end: f64 },
}

/// How far to move the dragged box, and what to draw. An axis without a snap is
/// `None`, so the caller can fall back to the grid there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snap {
    pub dx: Option<f64>,
    pub dy: Option<f64>,
    pub guides: Vec<Guide>,
}

struct Edge {
    at: f64,
    of: usize,
}

/// The objects that stay still during a drag.
pub struct SnapIndex {
    boxes: Vec<Rect>,
    /// Both edges and the centre of every box, sorted, per axis.
    edges: [Vec<Edge>; 2],
    /// Boxes sorted by their low edge, per axis.
    order: [Vec<usize>; 2],
}

impl SnapIndex {
    pub fn new(boxes: impl IntoIterator<Item = Rect>) -> Self {
        let boxes: Vec<Rect> = boxes.into_iter().collect();
        let edges = [Axis::X, Axis::Y].map(|axis| {
            let mut edges: Vec<Edge> = boxes
                .iter()
                .enumerate()
                .flat_map(|(of, b)| edges_of(axis, b).map(|at| Edge { at, of }))
                .collect();
            edges.sort_by(|a, b| a.at.total_cmp(&b.at));
            edges
        });
        let order = [Axis::X, Axis::Y].map(|axis| {
            let mut order: Vec<usize> = (0..boxes.len()).collect();
            order.sort_by(|&a, &b| axis.low(&boxes[a]).total_cmp(&axis.low(&boxes[b])));
            order
        });
        Self { boxes, edges, order }
    }

    /// Everything on a visible layer that is not being dragged.
    pub fn for_drag(doc: &Document, moving: &HashSet<Id>) -> Self {
        let hidden: HashSet<&Id> = doc.layers.iter().filter(|l| !l.visible).map(|l| &l.id).collect();
        let devices = doc
            .devices
            .iter()
            .filter(|d| !moving.contains(&d.id) && !hidden.contains(&d.layer_id) && !is_parked(d))
            .map(|d| d.bounds());
        let on_diagram = |c: &ObjectContent| {
            !matches!(c, ObjectContent::Text { rack_scope: Some(_), .. } | ObjectContent::Unknown { .. })
        };
        let objects = doc
            .objects
            .iter()
            .filter(|o| !moving.contains(&o.id) && !hidden.contains(&o.layer_id) && on_diagram(&o.content))
            .map(|o| o.bounds());
        Self::new(devices.chain(objects))
    }

    /// Snaps `moving`, the unsnapped box around everything dragged. Edges within
    /// `threshold` count, on objects no further than `reach` across: lining up with
    /// something far off the screen is noise. Lining up wins over equal gaps.
    pub fn snap(&self, moving: &Rect, threshold: f64, reach: f64) -> Snap {
        let lines = [Axis::X, Axis::Y].map(|axis| self.line(axis, moving, threshold, reach));
        // Equal gaps matter within a row, and the row is the one being snapped to.
        let mut placed = *moving;
        placed.x += lines[0].map_or(0., |(d, _)| d);
        placed.y += lines[1].map_or(0., |(d, _)| d);
        let gaps = [Axis::X, Axis::Y].map(|axis| match lines[axis as usize] {
            Some(_) => None,
            None => self.gap(axis, &placed, threshold),
        });
        placed.x += gaps[0].as_ref().map_or(0., |g| g.0);
        placed.y += gaps[1].as_ref().map_or(0., |g| g.0);

        let mut guides = Vec::new();
        for axis in [Axis::X, Axis::Y] {
            let across = axis.other();
            if let Some((_, edge)) = lines[axis as usize] {
                let still = &self.boxes[edge.of];
                guides.push(Guide::Line {
                    axis,
                    at: edge.at,
                    start: across.low(&placed).min(across.low(still)),
                    end: across.high(&placed).max(across.high(still)),
                });
            }
            if let Some((_, spans)) = &gaps[axis as usize] {
                let at = across.low(&placed) + across.size(&placed) / 2.;
                guides.extend(spans.iter().map(|&(start, end)| Guide::Gap { axis, at, start, end }));
            }
        }
        let delta = |i: usize| lines[i].map(|(d, _)| d).or(gaps[i].as_ref().map(|g| g.0));
        Snap { dx: delta(0), dy: delta(1), guides }
    }

    /// The closest edge to line up with; of equally close ones, the nearest object.
    fn line(&self, axis: Axis, moving: &Rect, threshold: f64, reach: f64) -> Option<(f64, &Edge)> {
        let across = axis.other();
        let distance =
            |b: &Rect| (across.low(b) - across.high(moving)).max(across.low(moving) - across.high(b)).max(0.);
        let edges = &self.edges[axis as usize];
        let mut best: Option<(f64, f64, &Edge)> = None;
        for own in edges_of(axis, moving) {
            let from = edges.partition_point(|e| e.at < own - threshold);
            for edge in edges[from..].iter().take_while(|e| e.at <= own + threshold) {
                let (delta, far) = (edge.at - own, distance(&self.boxes[edge.of]));
                let closer =
                    best.is_none_or(|(d, f, _)| delta.abs() < d.abs() || (delta.abs() == d.abs() && far < f));
                if closer && far <= reach {
                    best = Some((delta, far, edge));
                }
            }
        }
        best.map(|(delta, _, edge)| (delta, edge))
    }

    /// A place in the row of `moving` where its gap equals one that is already there.
    fn gap(&self, axis: Axis, moving: &Rect, threshold: f64) -> Option<(f64, Vec<(f64, f64)>)> {
        let across = axis.other();
        let size = axis.size(moving);
        let in_row = |b: &Rect| across.low(b) < across.high(moving) && across.low(moving) < across.high(b);
        let mut best: Option<(f64, Vec<(f64, f64)>)> = None;
        let mut consider = |low: f64, gaps: [(f64, f64); 2]| {
            let delta = low - axis.low(moving);
            if delta.abs() <= threshold && best.as_ref().is_none_or(|(d, _)| delta.abs() < d.abs()) {
                best = Some((delta, gaps.to_vec()));
            }
        };
        let (mut before, mut after): (Option<f64>, Option<f64>) = (None, None);
        let mut previous: Option<(f64, f64)> = None;
        for b in self.order[axis as usize].iter().map(|&i| &self.boxes[i]).filter(|b| in_row(b)) {
            let (low, high) = (axis.low(b), axis.high(b));
            if let Some((left_low, left_high)) = previous {
                let gap = low - left_high;
                if gap > 0. {
                    let there = (left_high, low);
                    consider(high + gap, [there, (high, high + gap)]);
                    consider(left_low - gap - size, [(left_low - gap, left_low), there]);
                }
            }
            previous = Some((low, high));
            if high <= axis.low(moving) {
                before = Some(before.map_or(high, |b| b.max(high)));
            }
            if low >= axis.high(moving) {
                after = Some(after.map_or(low, |a| a.min(low)));
            }
        }
        if let (Some(before), Some(after)) = (before, after) {
            let gap = (after - before - size) / 2.;
            if gap > 0. {
                consider(before + gap, [(before, before + gap), (after - gap, after)]);
            }
        }
        best
    }
}

fn edges_of(axis: Axis, b: &Rect) -> [f64; 3] {
    let (low, size) = (axis.low(b), axis.size(b));
    [low, low + size / 2., low + size]
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAR: f64 = 1e6;

    fn square(x: f64, y: f64) -> Rect {
        Rect { x, y, width: 10., height: 10. }
    }

    fn snap(moving: Rect, still: &[(f64, f64)], threshold: f64) -> Snap {
        SnapIndex::new(still.iter().map(|&(x, y)| square(x, y))).snap(&moving, threshold, FAR)
    }

    #[test]
    fn an_edge_snaps_to_a_nearby_edge_and_draws_the_line() {
        let s = snap(square(0., 0.), &[(12., 100.)], 3.);
        assert_eq!((s.dx, s.dy), (Some(2.), None));
        assert_eq!(s.guides, [Guide::Line { axis: Axis::X, at: 12., start: 0., end: 110. }]);
    }

    #[test]
    fn nothing_close_means_no_snap() {
        assert_eq!(snap(square(0., 0.), &[(40., 40.)], 3.), Snap::default());
        assert_eq!(snap(square(0., 0.), &[], 3.), Snap::default());
    }

    #[test]
    fn both_axes_snap_on_their_own_and_exact_counts() {
        let s = snap(square(0., 0.), &[(0., 0.)], 3.);
        assert_eq!((s.dx, s.dy, s.guides.len()), (Some(0.), Some(0.), 2));
    }

    #[test]
    fn the_closest_edge_wins_then_the_nearest_object() {
        assert_eq!(snap(square(0., 0.), &[(13., 100.), (11., 100.)], 4.).dx, Some(1.));
        let s = snap(square(0., 0.), &[(1., 900.), (1., 50.)], 4.);
        assert!(s.guides.contains(&Guide::Line { axis: Axis::X, at: 1., start: 0., end: 60. }));
    }

    #[test]
    fn objects_beyond_reach_do_not_snap() {
        let index = SnapIndex::new([square(1., 900.)]);
        assert_eq!(index.snap(&square(0., 0.), 4., 500.).dx, None);
        assert_eq!(index.snap(&square(0., 0.), 4., 1000.).dx, Some(1.));
    }

    #[test]
    fn continues_a_row_with_the_same_gap_on_either_side() {
        let row = [(0., 0.), (30., 0.)];
        let s = snap(square(57., 0.), &row, 4.);
        assert_eq!(s.dx, Some(3.));
        let gap = |start, end| Guide::Gap { axis: Axis::X, at: 5., start, end };
        assert!(s.guides.contains(&gap(10., 30.)) && s.guides.contains(&gap(40., 60.)));
        assert_eq!(snap(square(-28., 0.), &row, 4.).dx, Some(-2.));
        assert_eq!(snap(square(100., 0.), &row, 4.).dx, None);
        let column = snap(square(0., 57.), &[(0., 0.), (0., 30.)], 4.);
        assert_eq!(column.dy, Some(3.));
    }

    #[test]
    fn centres_between_two_neighbours() {
        assert_eq!(snap(square(47., 0.), &[(0., 0.), (90., 0.)], 4.).dx, Some(-2.));
        assert_eq!(snap(square(57., 0.), &[(0., 0.)], 4.).dx, None, "one neighbour has no gap");
    }

    #[test]
    fn gaps_in_another_row_are_ignored() {
        assert_eq!(snap(square(57., 0.), &[(0., 200.), (30., 200.)], 4.).dx, None);
    }

    #[test]
    fn dragged_and_hidden_things_are_left_out() {
        use crate::testing::*;
        let mut doc = design("switch:A switch:B switch:C", "");
        let mut hidden = nexmap_model::Layer::new("Hidden", 1.);
        hidden.visible = false;
        doc.devices.update("B", |d| d.layer_id = hidden.id.clone());
        doc.layers.insert(hidden);
        assert_eq!(SnapIndex::for_drag(&doc, &ids("A")).boxes.len(), 1);
    }
}
