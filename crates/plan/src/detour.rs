//! Taking links round the devices that stand in their way.
//!
//! Each link is laid along the shortest way that is clear, bending only at the
//! corners of what it passes. Only devices it would run into are looked at, so the
//! cost follows the crossings and not the size of the design.

use std::{
    cmp::Ordering,
    collections::{BinaryHeap, HashMap, HashSet},
};

use nexmap_model::{Id, Point, Rect};

/// How far a link keeps from a device and its name.
const CLEAR: f64 = 10.;
/// Devices one link may go round. Past this there is no way worth drawing.
const MOST_PASSED: usize = 24;
/// What a bend costs, as extra length, so a plainer way wins over a slightly shorter one.
const BEND: f64 = 30.;

/// Something a link must not run through.
#[derive(Clone, Debug)]
pub struct Obstacle {
    pub id: Id,
    /// The device itself. A link that crosses this is hard to follow.
    pub body: Rect,
    /// The device with its name, which a detour keeps clear of.
    pub with_name: Rect,
}

/// A link as it is drawn now.
#[derive(Clone, Debug)]
pub struct Drawn {
    pub id: Id,
    pub ends: [Id; 2],
    pub path: Vec<Point>,
    /// Whether it runs across and down only.
    pub right_angled: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Detours {
    /// New bends for the links that need them.
    pub bends: Vec<(Id, Vec<Point>)>,
    /// Links that cross a device and have no clear way round it.
    pub stuck: Vec<Id>,
}

/// Plans bends for the links that run through a device that is not one of their ends.
pub fn plan_detours(links: &[Drawn], obstacles: &[Obstacle]) -> Detours {
    let index = Index::new(obstacles);
    let mut plan = Detours::default();
    for link in links {
        let (Some(&from), Some(&to)) = (link.path.first(), link.path.last()) else { continue };
        let own = |o: &Obstacle| link.ends.contains(&o.id);
        let crosses = |path: &[Point]| {
            path.windows(2).any(|p| {
                index
                    .near(p[0], p[1])
                    .into_iter()
                    .any(|i| !own(&obstacles[i]) && meets(p[0], p[1], &shrink(obstacles[i].body)))
            })
        };
        if !crosses(&link.path) {
            continue;
        }
        let around = |o: &Obstacle| widen(o.with_name, CLEAR);
        // A device drawn over one of the ends cannot be gone round.
        let passable = |i: usize| {
            let o = &obstacles[i];
            !own(o) && !around(o).contains(from) && !around(o).contains(to)
        };
        match way_round(from, to, link.right_angled, |a, b| {
            let near = index.near(a, b).into_iter().filter(|&i| passable(i));
            near.map(|i| (i, around(&obstacles[i]))).filter(|(_, r)| meets(a, b, r)).collect()
        }) {
            Some(path) if !crosses(&path) => {
                let bends = &path[1..path.len() - 1];
                plan.bends.push((link.id.clone(), bends.to_vec()));
            }
            _ => plan.stuck.push(link.id.clone()),
        }
    }
    plan
}

/// Finds the shortest way that is clear, meeting obstacles one by one: a way is found
/// round those met so far, and whatever it runs into is added, until it is clear.
fn way_round(
    from: Point,
    to: Point,
    right_angled: bool,
    hits: impl Fn(Point, Point) -> Vec<(usize, Rect)>,
) -> Option<Vec<Point>> {
    let mut met: Vec<Rect> = Vec::new();
    let mut known = HashSet::new();
    loop {
        let path = if right_angled { along_grid(from, to, &met) } else { by_corners(from, to, &met) }?;
        let before = met.len();
        for leg in path.windows(2) {
            for (i, area) in hits(leg[0], leg[1]) {
                if known.insert(i) {
                    met.push(area);
                }
            }
        }
        if met.len() == before {
            return Some(path);
        }
        if met.len() > MOST_PASSED {
            return None;
        }
    }
}

/// The shortest way that bends only at corners.
fn by_corners(from: Point, to: Point, met: &[Rect]) -> Option<Vec<Point>> {
    let corners = met.iter().map(|r| widen(*r, 2.)).flat_map(|r| {
        let (right, bottom) = (r.x + r.width, r.y + r.height);
        [(r.x, r.y), (right, r.y), (right, bottom), (r.x, bottom)].map(|(x, y)| Point { x, y })
    });
    let points: Vec<Point> = [from, to].into_iter().chain(corners).collect();
    let clear = |a: Point, b: Point| !met.iter().any(|r| meets(a, b, r));
    let mut far = vec![f64::INFINITY; points.len()];
    let mut back = vec![usize::MAX; points.len()];
    let mut done = vec![false; points.len()];
    far[0] = 0.;
    loop {
        let open = (0..points.len()).filter(|&i| !done[i] && far[i].is_finite());
        let at = open.min_by(|&a, &b| far[a].total_cmp(&far[b]))?;
        if at == 1 {
            break;
        }
        done[at] = true;
        for next in 0..points.len() {
            let there = far[at] + span(points[at], points[next]) + BEND;
            if !done[next] && there < far[next] && clear(points[at], points[next]) {
                (far[next], back[next]) = (there, at);
            }
        }
    }
    let mut path = vec![to];
    let mut at = 1;
    while back[at] != usize::MAX {
        at = back[at];
        path.push(points[at]);
    }
    path.reverse();
    Some(path)
}

#[derive(PartialEq)]
struct Reached {
    far: f64,
    place: (usize, usize, usize),
}

impl Eq for Reached {}

impl Ord for Reached {
    fn cmp(&self, other: &Self) -> Ordering {
        // The nearest first out of a heap that gives the greatest.
        other.far.total_cmp(&self.far).then_with(|| other.place.cmp(&self.place))
    }
}

impl PartialOrd for Reached {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The shortest way across and down, with few bends.
fn along_grid(from: Point, to: Point, met: &[Rect]) -> Option<Vec<Point>> {
    let lines = |ends: [f64; 2], sides: &dyn Fn(&Rect) -> [f64; 2]| {
        let mut lines: Vec<f64> = met.iter().map(|r| widen(*r, 2.)).flat_map(|r| sides(&r)).collect();
        lines.extend([ends[0], ends[1], ends[0].midpoint(ends[1])]);
        lines.sort_by(f64::total_cmp);
        lines.dedup();
        lines
    };
    let xs = lines([from.x, to.x], &|r| [r.x, r.x + r.width]);
    let ys = lines([from.y, to.y], &|r| [r.y, r.y + r.height]);
    let place = |p: Point| Some((xs.iter().position(|x| *x == p.x)?, ys.iter().position(|y| *y == p.y)?));
    let (start, end) = (place(from)?, place(to)?);
    let at = |x: usize, y: usize| Point { x: xs[x], y: ys[y] };
    // Which way it was going matters, because turning costs.
    let slot = |(x, y, way): (usize, usize, usize)| (x * ys.len() + y) * 2 + way;
    let mut far = vec![f64::INFINITY; xs.len() * ys.len() * 2];
    let mut back: Vec<Option<(usize, usize, usize)>> = vec![None; far.len()];
    let mut heap = BinaryHeap::new();
    for way in 0..2 {
        far[slot((start.0, start.1, way))] = 0.;
        heap.push(Reached { far: 0., place: (start.0, start.1, way) });
    }
    while let Some(Reached { far: here, place }) = heap.pop() {
        let (x, y, way) = place;
        if here > far[slot(place)] {
            continue;
        }
        if (x, y) == end {
            let mut path = vec![at(x, y)];
            let mut on = place;
            while let Some(before) = back[slot(on)] {
                path.push(at(before.0, before.1));
                on = before;
            }
            path.reverse();
            return Some(straighten(path));
        }
        let steps = [
            (x.checked_sub(1), Some(y), 0),
            ((x + 1 < xs.len()).then_some(x + 1), Some(y), 0),
            (Some(x), y.checked_sub(1), 1),
            (Some(x), (y + 1 < ys.len()).then_some(y + 1), 1),
        ];
        for (nx, ny, going) in steps {
            let (Some(nx), Some(ny)) = (nx, ny) else { continue };
            let (a, b) = (at(x, y), at(nx, ny));
            let there = here + span(a, b) + if going == way { 0. } else { BEND };
            let next = (nx, ny, going);
            if there < far[slot(next)] && !met.iter().any(|r| meets(a, b, r)) {
                far[slot(next)] = there;
                back[slot(next)] = Some(place);
                heap.push(Reached { far: there, place: next });
            }
        }
    }
    None
}

/// Drops the points a path goes straight through.
fn straighten(path: Vec<Point>) -> Vec<Point> {
    let mut kept: Vec<Point> = Vec::with_capacity(path.len());
    for p in path {
        if let [.., a, b] = kept[..]
            && ((a.x == b.x && b.x == p.x) || (a.y == b.y && b.y == p.y))
        {
            kept.pop();
        }
        kept.push(p);
    }
    kept
}

fn span(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn widen(r: Rect, by: f64) -> Rect {
    Rect { x: r.x - by, y: r.y - by, width: r.width + 2. * by, height: r.height + 2. * by }
}

/// Artwork does not fill its box, so a link past the edge of one is not in the way.
fn shrink(r: Rect) -> Rect {
    widen(r, -r.width.min(r.height) * 0.12)
}

/// Whether a line passes through the inside of a box.
fn meets(a: Point, b: Point, r: &Rect) -> bool {
    let (mut enter, mut leave) = (0f64, 1f64);
    for (from, by, low, high) in [(a.x, b.x - a.x, r.x, r.x + r.width), (a.y, b.y - a.y, r.y, r.y + r.height)]
    {
        if by.abs() < 1e-9 {
            if from <= low || from >= high {
                return false;
            }
            continue;
        }
        let (s, t) = ((low - from) / by, (high - from) / by);
        enter = enter.max(s.min(t));
        leave = leave.min(s.max(t));
    }
    leave - enter > 1e-9
}

/// Finds the obstacles near a line without looking at every one.
struct Index(HashMap<(i32, i32), Vec<usize>>);

const CELL: f64 = 160.;

fn cell(v: f64) -> i32 {
    (v / CELL).floor() as i32
}

impl Index {
    fn new(obstacles: &[Obstacle]) -> Self {
        /// A box from a damaged file may be of any size.
        const MOST: i32 = 32;
        let mut cells: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (i, o) in obstacles.iter().enumerate() {
            let r = widen(o.with_name.union(&o.body), CLEAR);
            let (left, top) = (cell(r.x), cell(r.y));
            for x in left..=cell(r.x + r.width).min(left.saturating_add(MOST)) {
                for y in top..=cell(r.y + r.height).min(top.saturating_add(MOST)) {
                    cells.entry((x, y)).or_default().push(i);
                }
            }
        }
        Self(cells)
    }

    fn near(&self, a: Point, b: Point) -> Vec<usize> {
        let mut found = Vec::new();
        let (a, b) = if a.x <= b.x { (a, b) } else { (b, a) };
        let at = |x: f64| {
            let t = if b.x - a.x > 1e-9 { ((x - a.x) / (b.x - a.x)).clamp(0., 1.) } else { 0. };
            a.y + (b.y - a.y) * t
        };
        /// Longer than any real link, so a stray coordinate cannot stall it.
        const MOST: usize = 4000;
        for column in (cell(a.x)..=cell(b.x)).take(MOST) {
            let (y, z) = if cell(a.x) == cell(b.x) {
                (a.y, b.y)
            } else {
                (at(f64::from(column) * CELL), at(f64::from(column + 1) * CELL))
            };
            for row in (cell(y.min(z))..=cell(y.max(z))).take(MOST) {
                found.extend(self.0.get(&(column, row)).into_iter().flatten());
            }
        }
        found.sort_unstable();
        found.dedup();
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Random;

    fn obstacle(id: &str, x: f64, y: f64) -> Obstacle {
        let body = Rect { x: x - 40., y: y - 30., width: 80., height: 60. };
        Obstacle { id: id.into(), body, with_name: Rect { height: 80., ..body } }
    }

    fn link(from: &Obstacle, to: &Obstacle, right_angled: bool) -> Drawn {
        let (a, b) = (from.body.center(), to.body.center());
        let ends = [from.id.clone(), to.id.clone()];
        Drawn { id: "link".into(), ends, path: vec![a, b], right_angled }
    }

    fn clear(link: &Drawn, bends: &[Point], obstacles: &[Obstacle]) -> bool {
        let ends = [link.path[0], *link.path.last().unwrap()];
        let path: Vec<Point> = [ends[0]].into_iter().chain(bends.iter().copied()).chain([ends[1]]).collect();
        path.windows(2)
            .all(|p| obstacles.iter().all(|o| link.ends.contains(&o.id) || !meets(p[0], p[1], &o.body)))
    }

    #[test]
    fn a_link_goes_round_what_is_in_its_way_and_a_clear_one_is_left_alone() {
        let row = [obstacle("a", 0., 0.), obstacle("b", 200., 0.), obstacle("c", 400., 0.)];
        for right_angled in [false, true] {
            let long = link(&row[0], &row[2], right_angled);
            let plan = plan_detours(std::slice::from_ref(&long), &row);
            let bends = &plan.bends[0].1;
            assert_eq!(bends.len(), 2, "{bends:?}");
            assert!(clear(&long, bends, &row));
            // Over the top is shorter, because the name hangs below.
            assert!(bends.iter().all(|p| p.y < -30.), "{bends:?}");
            let short = link(&row[0], &row[1], right_angled);
            assert_eq!(plan_detours(&[short], &row), Detours::default());
        }
    }

    #[test]
    fn right_angled_detours_only_run_across_and_down() {
        let all = [obstacle("a", 0., 0.), obstacle("b", 200., 100.), obstacle("c", 400., 200.)];
        let long = link(&all[0], &all[2], true);
        let plan = plan_detours(std::slice::from_ref(&long), &all);
        let bends = &plan.bends[0].1;
        assert!(clear(&long, bends, &all));
        let path: Vec<Point> = [long.path[0]].iter().chain(bends).chain(&long.path[1..]).copied().collect();
        assert!(path.windows(2).all(|p| p[0].x == p[1].x || p[0].y == p[1].y), "{path:?}");
    }

    #[test]
    fn a_way_that_is_found_is_always_clear() {
        let mut random = Random(5);
        for case in 0..200 {
            let mut all: Vec<Obstacle> = Vec::new();
            for i in 0..18 {
                let next = obstacle(&format!("d{i}"), random.unit() * 1200., random.unit() * 900.);
                // Devices drawn over each other are another matter.
                if !all.iter().any(|o| widen(o.with_name, 26.).intersects(&next.with_name)) {
                    all.push(next);
                }
            }
            let long = link(&all[0], &all[1], case % 2 == 0);
            let plan = plan_detours(std::slice::from_ref(&long), &all);
            assert!(plan.stuck.is_empty(), "case {case}");
            for (_, bends) in &plan.bends {
                assert!(clear(&long, bends, &all), "case {case}: {bends:?}");
            }
        }
    }

    #[test]
    fn a_link_that_cannot_get_out_is_reported() {
        let mut all = vec![obstacle("a", 0., 0.), obstacle("c", 600., 0.)];
        // A wall of devices, too long to be worth going round.
        all.extend((-40..40).map(|i| obstacle(&format!("w{i}"), 300., f64::from(i) * 70.)));
        let plan = plan_detours(&[link(&all[0], &all[1], false)], &all);
        assert_eq!((plan.bends.len(), plan.stuck.len()), (0, 1));
    }
}
