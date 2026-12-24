//! Finishing the arrangement a drawing already has.
//!
//! Devices almost in a row or column go exactly in it, gaps almost equal become
//! equal, and things lying on one another move just clear. What was left of or
//! above something else still is, nobody leaves their zone, and a drawing this
//! cannot improve comes back as it was. So it is always safe to press.

use std::collections::HashMap;

use nexmap_model::{Point, Rect};

use super::round;

/// Centres this close belong to one row or column. Well under half a device.
const LINE: f64 = 18.;
/// Gaps this close to their average, and within this share of it, are meant to be equal.
const GAP: f64 = 22.;
const GAP_SHARE: f64 = 0.15;
/// The furthest anything is moved at a time.
pub const MAX_PUSH: f64 = 90.;
/// Space left between two devices that overlapped.
const CLEAR: f64 = 12.;

/// One device to tidy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TidyItem {
    pub bounds: Rect,
    /// The area it takes up when drawn, artwork and name included.
    pub covers: Rect,
    /// Stays put, but others line up with it.
    pub fixed: bool,
}

const AXES: [usize; 2] = [0, 1];
type Pair = [f64; 2];

#[derive(Clone, Copy)]
struct Node {
    fixed: bool,
    /// The centre, as it moves.
    at: Pair,
    from: Pair,
    half: Pair,
    /// The drawn area, relative to the centre.
    low: Pair,
    high: Pair,
}

impl Node {
    fn new(item: &TidyItem) -> Self {
        let c = item.bounds.center();
        let covers = item.covers;
        Self {
            fixed: item.fixed,
            at: [c.x, c.y],
            from: [c.x, c.y],
            half: [item.bounds.width / 2., item.bounds.height / 2.],
            low: [covers.x - c.x, covers.y - c.y],
            high: [covers.x + covers.width - c.x, covers.y + covers.height - c.y],
        }
    }

    fn left(&self) -> f64 {
        self.at[0] + self.low[0]
    }

    fn right(&self) -> f64 {
        self.at[0] + self.high[0]
    }

    fn overlap(&self, other: &Self, axis: usize) -> f64 {
        (self.at[axis] + self.high[axis]).min(other.at[axis] + other.high[axis])
            - (self.at[axis] + self.low[axis]).max(other.at[axis] + other.low[axis])
    }
}

/// New top-left corners in item order, `None` for what stays where it is.
pub fn tidy_positions(items: &[TidyItem], zones: &[Rect]) -> Vec<Option<Point>> {
    let mut now = items.to_vec();
    // One device's move can make room for the next. Going on until nothing moves
    // means pressing it again has nothing left to do.
    for _ in 0..12 {
        let step = one_pass(&now, zones);
        if step.iter().all(Option::is_none) {
            break;
        }
        for (item, to) in now.iter_mut().zip(step) {
            if let Some(to) = to {
                item.covers.x += to.x - item.bounds.x;
                item.covers.y += to.y - item.bounds.y;
                item.bounds.x = to.x;
                item.bounds.y = to.y;
            }
        }
    }
    now.iter()
        .zip(items)
        .map(|(now, was)| {
            let moved = now.bounds.x != was.bounds.x || now.bounds.y != was.bounds.y;
            moved.then_some(Point { x: now.bounds.x, y: now.bounds.y })
        })
        .collect()
}

fn one_pass(items: &[TidyItem], zones: &[Rect]) -> Vec<Option<Point>> {
    let mut nodes: Vec<Node> = items.iter().map(Node::new).collect();
    let was_crowded = crowding(&nodes);
    let lines = Neighbours::new(&nodes);

    // Whoever cannot move without upsetting something stays put, and the rest is
    // worked out again around them.
    let mut settled = false;
    for round in 0..24 {
        let before: Vec<Pair> = nodes.iter().map(|n| n.at).collect();
        arrange(&mut nodes);
        let crowded = crowding(&nodes);
        let stuck: Vec<usize> = (0..nodes.len())
            .filter(|&i| {
                let n = &nodes[i];
                !n.fixed
                    && n.at != n.from
                    && (crowded[i] > was_crowded[i] + 0.5
                        || AXES.iter().any(|&a| (n.at[a] - n.from[a]).abs() > MAX_PUSH)
                        || zones.iter().any(|z| holds(z, n.from) != holds(z, n.at))
                        || lines.changed_places(i, &nodes))
            })
            .collect();
        if stuck.is_empty() {
            if round >= 5 || nodes.iter().zip(before).all(|(n, was)| n.at == was) {
                settled = true;
                break;
            }
            continue;
        }
        stuck.into_iter().for_each(|i| nodes[i].fixed = true);
        nodes.iter_mut().for_each(|n| n.at = n.from);
    }
    if !settled {
        // Hopelessly crowded: no change beats a bad one.
        return vec![None; items.len()];
    }
    nodes
        .iter()
        .zip(items)
        .map(|(n, item)| {
            let to = Point { x: round(n.at[0] - n.half[0]), y: round(n.at[1] - n.half[1]) };
            let moved = (to.x - item.bounds.x).abs() >= 1. || (to.y - item.bounds.y).abs() >= 1.;
            (!n.fixed && moved).then_some(to)
        })
        .collect()
}

fn holds(zone: &Rect, at: Pair) -> bool {
    zone.contains(Point { x: at[0], y: at[1] })
}

fn arrange(nodes: &mut [Node]) {
    AXES.iter().for_each(|&a| align_lines(nodes, a));
    AXES.iter().for_each(|&a| even_gaps(nodes, a));
    separate(nodes);
}

fn sorted_by(nodes: &[Node], key: impl Fn(&Node) -> f64) -> Vec<usize> {
    let mut order: Vec<usize> = (0..nodes.len()).collect();
    order.sort_by(|&a, &b| key(&nodes[a]).total_cmp(&key(&nodes[b])));
    order
}

/// How many nodes share each exact centre along an axis.
fn shared(nodes: &[Node], axis: usize) -> HashMap<u64, usize> {
    let mut count = HashMap::new();
    for n in nodes {
        *count.entry(key(n.at[axis])).or_insert(0) += 1;
    }
    count
}

fn key(v: f64) -> u64 {
    // Adding zero folds -0 into 0, which compare equal but differ in bits.
    (v + 0.).to_bits()
}

fn align_lines(nodes: &mut [Node], axis: usize) {
    let order = sorted_by(nodes, |n| n.at[axis]);
    let mut rest = order.as_slice();
    while let Some(&first) = rest.first() {
        let limit = nodes[first].at[axis] + LINE;
        let (line, after) = rest.split_at(rest.partition_point(|&i| nodes[i].at[axis] <= limit).max(1));
        rest = after;
        if line.len() > 1 {
            let at = line_at(nodes, line, axis);
            for &i in line.iter().filter(|&&i| !nodes[i].fixed).collect::<Vec<_>>() {
                nodes[i].at[axis] = at;
            }
        }
    }
}

/// Where a row or column belongs: on a device that cannot move, else where most
/// already are, else in the middle. `line` is sorted along the axis.
fn line_at(nodes: &[Node], line: &[usize], axis: usize) -> f64 {
    let at = |i: usize| nodes[i].at[axis];
    let middle = at(line[line.len() / 2]);
    let pinned = line.iter().filter(|&&i| nodes[i].fixed).map(|&i| at(i));
    if let Some(pin) = pinned.reduce(|a, b| if (b - middle).abs() < (a - middle).abs() { b } else { a }) {
        return pin;
    }
    let (mut most, mut place) = (1, middle);
    for same in line.chunk_by(|&a, &b| at(a) == at(b)) {
        if same.len() > most {
            (most, place) = (same.len(), at(same[0]));
        }
    }
    place
}

/// Evens out almost-even gaps along each row (`along` = 0) or column.
fn even_gaps(nodes: &mut [Node], along: usize) {
    let across = 1 - along;
    let standing = shared(nodes, along);
    let mut order: Vec<usize> = (0..nodes.len()).collect();
    order.sort_by(|&a, &b| {
        let (a, b) = (&nodes[a].at, &nodes[b].at);
        a[across].total_cmp(&b[across]).then(a[along].total_cmp(&b[along]))
    });
    let lines: Vec<Vec<usize>> = order
        .chunk_by(|&a, &b| nodes[a].at[across] == nodes[b].at[across])
        .filter(|line| line.len() > 2)
        .map(<[usize]>::to_vec)
        .collect();
    for line in lines {
        let at = |i: usize| nodes[i].at[along];
        let (first, last) = (at(line[0]), at(line[line.len() - 1]));
        let step = (last - first) / (line.len() - 1) as f64;
        let near = GAP.min(step * GAP_SHARE);
        let even = line.windows(2).all(|w| (at(w[1]) - at(w[0]) - step).abs() <= near);
        // Not at the cost of a line the other way: those are kept.
        let free =
            line[1..line.len() - 1].iter().all(|&i| !nodes[i].fixed && standing.get(&key(at(i))) == Some(&1));
        if even && free {
            for (k, i) in line.into_iter().enumerate().filter(|(_, i)| !nodes[*i].fixed).collect::<Vec<_>>() {
                nodes[i].at[along] = round(first + step * k as f64);
            }
        }
    }
}

/// Moves devices that lie on one another just clear, the shorter way, in order.
fn separate(nodes: &mut [Node]) {
    // Of two in each other's way, the one standing in line with others stays.
    let in_line = AXES.map(|a| shared(nodes, a));
    let holding =
        |n: &Node, a: usize| n.fixed || in_line[a].get(&key(n.at[a])).is_some_and(|&count| count > 1);
    for _ in 0..12 {
        let mut moved = false;
        let order = sorted_by(nodes, Node::left);
        for (k, &i) in order.iter().enumerate() {
            for &j in &order[k + 1..] {
                let (a, b) = (nodes[i], nodes[j]);
                if b.left() >= a.right() {
                    break;
                }
                let over = AXES.map(|axis| a.overlap(&b, axis));
                if (a.fixed && b.fixed) || over[0] <= 1. || over[1] <= 1. {
                    continue;
                }
                let axis = usize::from(over[0] > over[1]);
                let gap = over[axis] + CLEAR;
                let (lo, hi) = if (a.from[axis], i) < (b.from[axis], j) { (i, j) } else { (j, i) };
                let (low, high) = (nodes[lo], nodes[hi]);
                let share = match (holding(&low, axis), holding(&high, axis)) {
                    _ if low.fixed => 0.,
                    _ if high.fixed => 1.,
                    (true, false) => 0.,
                    (false, true) => 1.,
                    _ => 0.5,
                };
                nodes[lo].at[axis] -= round(gap * share);
                nodes[hi].at[axis] += round(gap * (1. - share));
                moved = true;
            }
        }
        if !moved {
            return;
        }
    }
}

/// How much of each device lies under or over others.
fn crowding(nodes: &[Node]) -> Vec<f64> {
    let mut crowd = vec![0.; nodes.len()];
    let order = sorted_by(nodes, Node::left);
    for (k, &i) in order.iter().enumerate() {
        for &j in &order[k + 1..] {
            let (a, b) = (&nodes[i], &nodes[j]);
            if b.left() >= a.right() {
                break;
            }
            let (w, h) = (a.overlap(b, 0), a.overlap(b, 1));
            if w > 0. && h > 0. {
                crowd[i] += w * h;
                crowd[j] += w * h;
            }
        }
    }
    crowd
}

/// Who stood in a row or column with whom at the start, by sorted centre.
struct Neighbours {
    /// Per axis: starting centres, sorted, with the node each belongs to.
    sorted: [Vec<(f64, usize)>; 2],
}

impl Neighbours {
    fn new(nodes: &[Node]) -> Self {
        Self {
            sorted: AXES.map(|a| {
                sorted_by(nodes, |n| n.from[a]).into_iter().map(|i| (nodes[i].from[a], i)).collect()
            }),
        }
    }

    /// Whether a node has changed places with one in its row or column.
    fn changed_places(&self, i: usize, nodes: &[Node]) -> bool {
        let n = &nodes[i];
        if AXES.iter().map(|&a| (n.at[a] - n.from[a]).abs()).sum::<f64>() <= LINE / 2. {
            return false;
        }
        AXES.iter().any(|&along| {
            let across = 1 - along;
            let line = &self.sorted[across];
            let start = line.partition_point(|(at, _)| *at < n.from[across] - LINE);
            line[start..].iter().take_while(|(at, _)| *at <= n.from[across] + LINE).any(|&(_, j)| {
                let was = n.from[along] - nodes[j].from[along];
                // Close both ways is neither a row nor a column.
                j != i && was.abs() > LINE && was * (n.at[along] - nodes[j].at[along]) <= 0.
            })
        })
    }
}

/// Bends of a hand-routed link after its ends moved. A bend that was in line with
/// an end stays in line with it, so a straight leg comes out exactly straight.
pub(super) fn follow_bends(bends: &[Point], ends: &[(Point, Point)]) -> Vec<Point> {
    let follow = |v: f64, axis: fn(&Point) -> f64| {
        ends.iter()
            .filter(|(from, _)| (v - axis(from)).abs() <= LINE)
            .min_by(|a, b| (v - axis(&a.0)).abs().total_cmp(&(v - axis(&b.0)).abs()))
            .map_or(v, |(_, to)| axis(to))
    };
    bends.iter().map(|p| Point { x: follow(p.x, |p| p.x), y: follow(p.y, |p| p.y) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Random;

    fn item(x: f64, y: f64) -> TidyItem {
        let bounds = Rect { x, y, width: 56., height: 40. };
        TidyItem { bounds, covers: bounds, fixed: false }
    }

    fn moved(items: &[TidyItem], zones: &[Rect]) -> Vec<TidyItem> {
        let to = tidy_positions(items, zones);
        items
            .iter()
            .zip(to)
            .map(|(i, to)| {
                let to = to.unwrap_or(Point { x: i.bounds.x, y: i.bounds.y });
                let covers =
                    Rect { x: i.covers.x + to.x - i.bounds.x, y: i.covers.y + to.y - i.bounds.y, ..i.covers };
                TidyItem { bounds: Rect { x: to.x, y: to.y, ..i.bounds }, covers, ..*i }
            })
            .collect()
    }

    fn xs(items: &[TidyItem]) -> Vec<f64> {
        items.iter().map(|i| i.bounds.x).collect()
    }

    fn ys(items: &[TidyItem]) -> Vec<f64> {
        items.iter().map(|i| i.bounds.y).collect()
    }

    fn area(a: &Rect, b: &Rect) -> f64 {
        let w = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
        let h = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
        w.max(0.) * h.max(0.)
    }

    fn overlap(items: &[TidyItem]) -> f64 {
        let mut sum = 0.;
        for (i, a) in items.iter().enumerate() {
            sum += items[i + 1..].iter().map(|b| area(&a.covers, &b.covers)).sum::<f64>();
        }
        sum
    }

    /// A drawing the way people leave one: rows and columns a few pixels off, and
    /// some devices standing free.
    fn drawing(seed: u64, count: usize) -> Vec<TidyItem> {
        let mut r = Random(seed);
        (0..count)
            .map(|i| {
                let loose = r.chance(0.2);
                let x = if loose { r.unit() * 1200. } else { (i % 8) as f64 * 160. + (r.unit() - 0.5) * 16. };
                let y = if loose { r.unit() * 900. } else { (i / 8) as f64 * 170. + (r.unit() - 0.5) * 16. };
                let (x, y) = (x.round(), y.round());
                TidyItem {
                    fixed: r.chance(0.08),
                    covers: Rect { x: x - 12., y: y - 44., width: 80., height: 90. },
                    ..item(x, y)
                }
            })
            .collect()
    }

    #[test]
    fn a_nearly_straight_line_becomes_straight() {
        assert_eq!(ys(&moved(&[item(0., 100.), item(200., 107.), item(500., 100.)], &[])), [100.; 3]);
        assert_eq!(xs(&moved(&[item(100., 0.), item(94., 200.), item(100., 500.)], &[])), [100.; 3]);
    }

    #[test]
    fn centres_line_up_whatever_the_size() {
        let mut tall = item(200., 95.);
        tall.bounds.height = 60.;
        tall.covers.height = 60.;
        let got = moved(&[item(0., 100.), tall], &[]);
        assert_eq!(got[0].bounds.center().y, got[1].bounds.center().y);
    }

    #[test]
    fn almost_equal_gaps_become_equal_and_deliberate_ones_stay() {
        assert_eq!(xs(&moved(&[item(0., 0.), item(190., 0.), item(400., 0.)], &[])), [0., 200., 400.]);
        assert_eq!(xs(&moved(&[item(0., 0.), item(100., 0.), item(400., 0.)], &[])), [0., 100., 400.]);
        // Evening the row would break the column b stands in.
        let column = [item(190., 0.), item(0., 200.), item(190., 200.), item(400., 200.)];
        assert_eq!(moved(&column, &[])[2].bounds.x, 190.);
    }

    #[test]
    fn overlapping_names_move_just_clear_in_order() {
        let wide = |x: f64| TidyItem {
            covers: Rect { x: x - 40., y: -44., width: 136., height: 84. },
            ..item(x, 0.)
        };
        let got = moved(&[wide(0.), wide(100.)], &[]);
        assert_eq!(overlap(&got), 0.);
        assert!(got[0].bounds.x < got[1].bounds.x);
        let column = moved(&[item(300., 0.), item(300., 300.), item(340., 304.)], &[]);
        assert_eq!(column[1].bounds.x, 300., "the one in a column keeps its place");
        assert!(column[2].bounds.x >= 356.);
    }

    #[test]
    fn a_tidy_drawing_is_left_alone() {
        let grid: Vec<_> = (0..12).map(|i| item(f64::from(i % 4) * 200., f64::from(i / 4) * 180.)).collect();
        for items in [grid.as_slice(), &[], &[item(3., 7.)]] {
            assert!(tidy_positions(items, &[]).iter().all(Option::is_none));
        }
    }

    #[test]
    fn others_line_up_with_a_fixed_device() {
        let lock = TidyItem { fixed: true, ..item(400., 110.) };
        assert_eq!(ys(&moved(&[item(0., 100.), item(200., 100.), lock], &[])), [110.; 3]);
    }

    #[test]
    fn nobody_leaves_or_enters_a_zone() {
        let zone = Rect { x: 0., y: 0., width: 300., height: 124. };
        let got = moved(&[item(100., 100.), item(400., 112.), item(600., 112.)], &[zone]);
        assert_eq!(ys(&got), [100.; 3], "the others came to it instead");
    }

    #[test]
    fn any_drawing_keeps_its_order_and_gets_no_new_overlaps() {
        for seed in 1..=400 {
            let items = drawing(seed, 40);
            let got = moved(&items, &[]);
            assert!(overlap(&got) <= overlap(&items), "overlap, seed {seed}");
            assert!(tidy_positions(&got, &[]).iter().all(Option::is_none), "again, seed {seed}");
            for (i, a) in items.iter().enumerate() {
                let (dx, dy) = (got[i].bounds.x - a.bounds.x, got[i].bounds.y - a.bounds.y);
                assert!(!a.fixed || (dx, dy) == (0., 0.));
                assert!(dx.abs().max(dy.abs()) <= MAX_PUSH * 2.);
                for (j, b) in items.iter().enumerate() {
                    if area(&a.covers, &b.covers) > 0. {
                        continue; // lying on each other: either may give way
                    }
                    let (across, down) = (b.bounds.x - a.bounds.x, b.bounds.y - a.bounds.y);
                    if down.abs() <= LINE && across > LINE {
                        assert!(got[j].bounds.x > got[i].bounds.x, "row, seed {seed}");
                    }
                    if across.abs() <= LINE && down > LINE {
                        assert!(got[j].bounds.y > got[i].bounds.y, "column, seed {seed}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_straight_leg_stays_straight() {
        let p = |x: f64, y: f64| Point { x, y };
        let ends = [(p(100., 100.), p(100., 108.)), (p(500., 400.), p(496., 400.))];
        let got = follow_bends(&[p(300., 102.), p(300., 250.), p(499., 250.)], &ends);
        assert_eq!(got, [p(300., 108.), p(300., 250.), p(496., 250.)]);
    }
}
