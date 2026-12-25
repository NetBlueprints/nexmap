//! Blocks on shelves with room between them, and links that run in that room.
//!
//! A link leaves its block at the top or at the bottom, runs along the aisle there,
//! passes other shelves between two blocks, and comes in from the aisle at its end.
//! Links in one aisle keep apart, and the aisle is as wide as they need.

use std::collections::HashMap;

use nexmap_model::Point;

/// The grid that corners are on, so that laying out again changes nothing.
pub(super) const GRID: f64 = 16.;
/// How far apart links in one aisle run.
const LANE: f64 = 12.;
/// An aisle gets no wider than this for its links. Past it they run closer.
const WIDEST: f64 = 480.;

#[derive(Clone, Copy, Debug)]
pub(super) struct Block {
    pub width: f64,
    pub height: f64,
    /// Has a shelf to itself.
    pub alone: bool,
}

/// One end of a link: how it gets out of its block at the top, and at the bottom.
/// Points are from the corner of the block, from the device outwards. The last is on
/// the edge.
#[derive(Clone, Debug)]
pub(super) struct End {
    pub block: usize,
    pub up: Vec<(f64, f64)>,
    pub down: Vec<(f64, f64)>,
    /// Whether something is in the way, up and down.
    pub shut: (bool, bool),
}

/// The least room between blocks beside each other, and between shelves.
#[derive(Clone, Copy)]
pub(super) struct Room {
    pub across: f64,
    pub down: f64,
    /// How much wider than high the whole should be, about.
    pub shape: f64,
}

pub(super) struct Laid {
    /// The top left corner of each block. The first shelf starts at 0.
    pub corners: Vec<Point>,
    pub ways: Vec<Vec<Point>>,
}

/// Whether a link leaves its two ends at the top, and the aisles it runs along: which, from
/// where and to where.
type Course = (bool, bool, Vec<(usize, f64, f64)>);

pub(super) fn snap(v: f64) -> f64 {
    (v / GRID).round() * GRID
}

/// Up to the next line of the grid.
pub(super) fn whole(v: f64) -> f64 {
    (v / GRID - 1e-9).ceil() * GRID
}

struct Shelf {
    blocks: Vec<usize>,
    height: f64,
}

/// A part of a link along an aisle.
struct Run {
    /// Of a link, or of the links that share a line.
    line: usize,
    from: f64,
    to: f64,
}

/// `line_of` says which links share a line where they run the same way. Numbers mean
/// nothing by themselves.
pub(super) fn lay_out(
    blocks: &[Block],
    wires: &[(End, End)],
    line_of: impl Fn(usize) -> usize,
    room: Room,
) -> Laid {
    let shelves = fill(blocks, room);
    let mut shelf_of = vec![0; blocks.len()];
    for (s, shelf) in shelves.iter().enumerate() {
        shelf.blocks.iter().for_each(|&b| shelf_of[b] = s);
    }
    let lefts = across(blocks, &shelves, room);
    let widest = blocks.iter().zip(&lefts).map(|(b, x)| x + b.width).fold(0., f64::max);
    let gaps: Vec<Vec<f64>> = shelves
        .iter()
        .map(|shelf| {
            let inner = shelf.blocks.windows(2).map(|w| {
                let end = lefts[w[0]] + blocks[w[0]].width;
                end.midpoint(lefts[w[1]])
            });
            let edges = [-room.across / 2., widest + room.across / 2.];
            edges.into_iter().chain(inner).collect()
        })
        .collect();

    // Which aisles each link runs along, and between which places.
    let mut runs: Vec<Vec<Run>> = (0..=shelves.len()).map(|_| Vec::new()).collect();
    let mut passing: Vec<HashMap<u64, Vec<usize>>> = vec![HashMap::new(); shelves.len()];
    let plans: Vec<Course> = wires
        .iter()
        .enumerate()
        .map(|(way, (a, b))| {
            let (sa, sb) = (shelf_of[a.block], shelf_of[b.block]);
            // The most direct way, but not through anything where there is a way round.
            let cost = |up_a: bool, up_b: bool| {
                let aisles = (sa + usize::from(!up_a)).abs_diff(sb + usize::from(!up_b));
                let part = |end: &End, up: bool| {
                    let (way, shut) = if up { (&end.up, end.shut.0) } else { (&end.down, end.shut.1) };
                    way.len() + if shut { 100 } else { 0 }
                };
                aisles * 4 + part(a, up_a) + part(b, up_b)
            };
            let ways = [(false, true), (true, false), (false, false), (true, true)];
            let (up_a, up_b) = ways.into_iter().min_by_key(|w| cost(w.0, w.1)).unwrap_or((false, true));
            let out = |end: &End, up: bool| {
                let way = if up { &end.up } else { &end.down };
                lefts[end.block] + way.last().map_or(0., |p| p.0)
            };
            let (from, to) = (out(a, up_a), out(b, up_b));
            let (first, last) = (sa + usize::from(!up_a), sb + usize::from(!up_b));
            let mut at = from;
            let mut aisle = first;
            let mut parts = Vec::new();
            while aisle != last {
                let shelf = if aisle < last { aisle } else { aisle - 1 };
                let near = |x: &f64| (x - at).abs() + (x - to).abs();
                let gap =
                    gaps[shelf].iter().copied().min_by(|a, b| near(a).total_cmp(&near(b))).unwrap_or(to);
                // Side by side through the gap, from the middle outwards.
                let lines = passing[shelf].entry(gap.to_bits()).or_default();
                let own = line_of(way);
                let turn = lines.iter().position(|l| *l == own).unwrap_or_else(|| {
                    lines.push(own);
                    lines.len() - 1
                }) + 1;
                let side = if turn.is_multiple_of(2) { -1. } else { 1. };
                let most = room.across / 2. - 8.;
                let through = gap + side * ((turn / 2) as f64 * 8.) % most.max(1.);
                parts.push((aisle, at, through));
                at = through;
                aisle = if aisle < last { aisle + 1 } else { aisle - 1 };
            }
            parts.push((aisle, at, to));
            for &(aisle, a, b) in &parts {
                runs[aisle].push(Run { line: line_of(way), from: a.min(b), to: a.max(b) });
            }
            (up_a, up_b, parts)
        })
        .collect();

    // Links that overlap in an aisle get a lane each. Then it is known how high it is.
    let mut lane_of: HashMap<(usize, usize), f64> = HashMap::new();
    let mut tops = Vec::with_capacity(shelves.len());
    let mut y = 0.;
    for (aisle, runs) in runs.iter_mut().enumerate() {
        // One run for all that share a line.
        runs.sort_by_key(|r| r.line);
        runs.dedup_by(|next, kept| {
            let same = next.line == kept.line;
            if same {
                (kept.from, kept.to) = (kept.from.min(next.from), kept.to.max(next.to));
            }
            same
        });
        runs.sort_by(|a, b| a.from.total_cmp(&b.from).then(b.to.total_cmp(&a.to)).then(a.line.cmp(&b.line)));
        let mut ends: Vec<f64> = Vec::new();
        let lanes: Vec<usize> = runs
            .iter()
            .map(|run| {
                let free = ends.iter().position(|end| *end + LANE < run.from);
                let lane = free.unwrap_or(ends.len());
                if lane == ends.len() {
                    ends.push(run.to)
                } else {
                    ends[lane] = run.to
                }
                lane
            })
            .collect();
        let count = ends.len() as f64;
        let apart = LANE.min(WIDEST / count.max(1.));
        let high = whole((count * apart + room.down).max(room.down));
        // The aisle above the first shelf is above 0.
        let top = if aisle == 0 { -high } else { y };
        for (run, lane) in runs.iter().zip(lanes) {
            let at = top + high / 2. + (lane as f64 - (count - 1.) / 2.) * apart;
            lane_of.insert((aisle, run.line), at.round());
        }
        if aisle > 0 {
            y += high;
        }
        if let Some(shelf) = shelves.get(aisle) {
            tops.push(y);
            y += shelf.height;
        }
    }

    let corners: Vec<Point> = (0..blocks.len())
        .map(|b| Point { x: lefts[b], y: tops.get(shelf_of[b]).copied().unwrap_or(0.) })
        .collect();
    let ways = wires
        .iter()
        .zip(&plans)
        .enumerate()
        .map(|(way, ((a, b), (up_a, up_b, parts)))| {
            let out = |end: &End, up: bool| -> Vec<Point> {
                let corner = corners[end.block];
                let way = if up { &end.up } else { &end.down };
                way.iter().map(|p| Point { x: corner.x + p.0, y: corner.y + p.1 }).collect()
            };
            let mut points = out(a, *up_a);
            for &(aisle, from, to) in parts {
                let y = lane_of.get(&(aisle, line_of(way))).copied().unwrap_or(0.);
                points.extend([Point { x: from, y }, Point { x: to, y }]);
            }
            points.extend(out(b, *up_b).into_iter().rev());
            straighten(points)
        })
        .collect();
    Laid { corners, ways }
}

/// Puts blocks on shelves, in order, so that the whole is about as wide as a screen.
fn fill(blocks: &[Block], room: Room) -> Vec<Shelf> {
    let area: f64 = blocks.iter().map(|b| (b.width + room.across) * (b.height + room.down * 1.5)).sum();
    let widest = blocks.iter().map(|b| b.width).fold(0., f64::max);
    let limit = (area * room.shape).sqrt().max(widest);
    let mut shelves: Vec<Shelf> = Vec::new();
    let mut used = f64::INFINITY;
    for (i, block) in blocks.iter().enumerate() {
        if used + block.width > limit || block.alone {
            shelves.push(Shelf { blocks: Vec::new(), height: 0. });
            used = 0.;
        }
        if let Some(shelf) = shelves.last_mut() {
            shelf.blocks.push(i);
            shelf.height = shelf.height.max(block.height);
        }
        used += block.width + room.across;
        if block.alone {
            used = f64::INFINITY;
        }
    }
    shelves
}

/// The left edge of each block, with every shelf in the middle.
fn across(blocks: &[Block], shelves: &[Shelf], room: Room) -> Vec<f64> {
    let width = |shelf: &Shelf| {
        shelf.blocks.iter().map(|&b| blocks[b].width).sum::<f64>()
            + room.across * shelf.blocks.len().saturating_sub(1) as f64
    };
    let widest = shelves.iter().map(width).fold(0., f64::max);
    let mut lefts = vec![0.; blocks.len()];
    for shelf in shelves {
        let mut x = snap((widest - width(shelf)) / 2.);
        for &b in &shelf.blocks {
            lefts[b] = x;
            x += blocks[b].width + room.across;
        }
    }
    lefts
}

/// Leaves out points that change nothing.
pub(super) fn straighten(points: Vec<Point>) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(points.len());
    for p in points {
        let p = Point { x: p.x.round(), y: p.y.round() };
        if out.last() == Some(&p) {
            continue;
        }
        if let [.., a, b] = out.as_slice()
            && ((a.x == b.x && b.x == p.x) || (a.y == b.y && b.y == p.y))
        {
            out.pop();
        }
        out.push(p);
    }
    out
}
