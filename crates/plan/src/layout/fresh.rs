//! First positions for devices that have none.
//!
//! Drawn the way networks are read: the way in on top, each hop from it one row
//! down, and rows ordered so links cross as little as possible. Parts that are not
//! connected stand side by side.

use std::collections::{HashMap, VecDeque};

use nexmap_model::{Device, DeviceType, Point};

use super::round;

/// Room for the names above devices and the labels on cables between them.
const COLUMN_GAP: f64 = 104.;
const ROW_GAP: f64 = 152.;
const PART_GAP: f64 = 128.;
/// Parts wrap to a new shelf past this width, or past the side of a square with room for all.
const SHELF_WIDTH: f64 = 1400.;
const GRID: f64 = 16.;
const MARGIN: f64 = 40.;

/// What the layout needs to know about a device.
#[derive(Clone, Copy, Debug)]
pub struct LayoutNode<'a> {
    /// Decides what goes on top.
    pub device_type: &'a DeviceType,
    /// "fw-01" and "fw-02" are a pair, and belong on one row.
    pub name: &'a str,
    pub width: f64,
    pub height: f64,
}

impl<'a> From<&'a Device> for LayoutNode<'a> {
    fn from(d: &'a Device) -> Self {
        Self { device_type: &d.device_type, name: &d.name, width: d.width, height: d.height }
    }
}

/// Top-left corners for `nodes`, in order. `links` join nodes by position; links to
/// nowhere and to the same node are ignored. The same input gives the same result.
pub fn layout_positions(nodes: &[LayoutNode], links: &[(usize, usize)]) -> Vec<Point> {
    layout_in_blocks(nodes, links, usize::MAX)
}

/// The same, with rows of more than `most` broken into several, so that what hangs from
/// one switch is a block and not a line that goes on for ever.
pub(crate) fn layout_in_blocks(nodes: &[LayoutNode], links: &[(usize, usize)], most: usize) -> Vec<Point> {
    let mut neighbours: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for &(a, b) in links {
        if a != b && a < nodes.len() && b < nodes.len() {
            neighbours[a].push(b);
            neighbours[b].push(a);
        }
    }
    for list in &mut neighbours {
        list.sort_unstable();
        list.dedup();
    }
    let layout = Layout { nodes, neighbours, most: most.max(1) };

    let room: f64 = nodes.iter().map(|n| (n.width + PART_GAP) * (n.height + PART_GAP)).sum();
    let shelf = room.sqrt().max(SHELF_WIDTH);
    let mut places = vec![Point::default(); nodes.len()];
    let (mut left, mut top, mut shelf_height) = (0., 0., 0_f64);
    for part in layout.parts() {
        let (width, height) = layout.place_part(&part, &mut places);
        if left > 0. && left + width > shelf {
            left = 0.;
            top += shelf_height + PART_GAP;
            shelf_height = 0.;
        }
        for &i in &part {
            places[i].x += left;
            places[i].y += top;
        }
        left += width + PART_GAP;
        shelf_height = shelf_height.max(height);
    }
    let snap = |v: f64| round((v + MARGIN) / GRID) * GRID;
    places.iter().map(|p| Point { x: snap(p.x), y: snap(p.y) }).collect()
}

struct Layout<'a> {
    nodes: &'a [LayoutNode<'a>],
    /// Sorted, each neighbour once.
    neighbours: Vec<Vec<usize>>,
    /// The longest a row may be.
    most: usize,
}

type Rows = Vec<Vec<usize>>;

impl Layout<'_> {
    fn linked(&self, a: usize, b: usize) -> bool {
        self.neighbours[a].binary_search(&b).is_ok()
    }

    /// Groups of connected nodes, each in input order.
    fn parts(&self) -> Vec<Vec<usize>> {
        let mut seen = vec![false; self.nodes.len()];
        let mut parts = Vec::new();
        for start in 0..self.nodes.len() {
            if std::mem::replace(&mut seen[start], true) {
                continue;
            }
            let mut part = vec![start];
            let mut next = 0;
            while let Some(&at) = part.get(next) {
                next += 1;
                for &to in &self.neighbours[at] {
                    if !std::mem::replace(&mut seen[to], true) {
                        part.push(to);
                    }
                }
            }
            part.sort_unstable();
            parts.push(part);
        }
        parts
    }

    /// Places one part with its corner at the origin and returns its size.
    fn place_part(&self, part: &[usize], places: &mut [Point]) -> (f64, f64) {
        let rows = self.order_rows(self.rows(part));
        let rows: Rows = rows.iter().flat_map(|row| row.chunks(self.most)).map(<[usize]>::to_vec).collect();
        // Neighbours cabled to each other stand further apart, for the label between.
        let gap = |a: usize, b: usize| if self.linked(a, b) { COLUMN_GAP * 2. } else { COLUMN_GAP };
        let widths: Vec<f64> = rows
            .iter()
            .map(|row| {
                row.iter().map(|&i| self.nodes[i].width).sum::<f64>()
                    + row.windows(2).map(|w| gap(w[0], w[1])).sum::<f64>()
            })
            .collect();
        let width = widths.iter().copied().fold(0., f64::max);
        let mut y = 0.;
        for (row, row_width) in rows.iter().zip(widths) {
            let mut x = (width - row_width) / 2.;
            for (k, &i) in row.iter().enumerate() {
                places[i] = Point { x, y };
                x += self.nodes[i].width + row.get(k + 1).map_or(0., |&next| gap(i, next));
            }
            y += row.iter().map(|&i| self.nodes[i].height).fold(0., f64::max) + ROW_GAP;
        }
        (width, (y - ROW_GAP).max(0.))
    }

    /// One row per hop from the top.
    fn rows(&self, part: &[usize]) -> Rows {
        let mut depth: HashMap<usize, usize> = self.top_row(part).into_iter().map(|i| (i, 0)).collect();
        let mut queue: VecDeque<usize> = part.iter().copied().filter(|i| depth.contains_key(i)).collect();
        let mut deepest = 0;
        while let Some(at) = queue.pop_front() {
            let next = depth[&at] + 1;
            for &to in &self.neighbours[at] {
                depth.entry(to).or_insert_with(|| {
                    deepest = next;
                    queue.push_back(to);
                    next
                });
            }
        }
        let mut rows = vec![Vec::new(); deepest + 1];
        for i in part {
            rows[depth[i]].push(*i);
        }
        rows
    }

    /// What a part hangs from: every internet node, or one edge device and its twins.
    fn top_row(&self, part: &[usize]) -> Vec<usize> {
        use DeviceType::{
            CellularRouter, Firewall, InternetGateway, Isp, Modem, Ont, Router, SatelliteTerminal, SdwanEdge,
        };
        let of = |types: &[DeviceType]| -> Vec<usize> {
            part.iter().copied().filter(|&i| types.contains(self.nodes[i].device_type)).collect()
        };
        let internet = of(&[Isp, InternetGateway]);
        if !internet.is_empty() {
            return internet;
        }
        let modems = of(&[Modem, Ont, SatelliteTerminal]);
        if modems.is_empty() {
            // Routers that lead only to firewalls stand outside them: the undrawn way out.
            let is = |i: usize, t: &DeviceType| self.nodes[i].device_type == t;
            let mut outside = of(&[Router]);
            outside.retain(|&i| {
                let near = &self.neighbours[i];
                near.iter().any(|&n| is(n, &Firewall))
                    && near.iter().all(|&n| is(n, &Firewall) || is(n, &Router))
            });
            if !outside.is_empty() {
                return outside;
            }
        }
        let candidates = [modems, of(&[Firewall]), of(&[Router, SdwanEdge, CellularRouter])];
        let Some(found) = candidates.into_iter().find(|c| !c.is_empty()) else {
            return self.busiest(part).into_iter().collect();
        };
        let Some(top) = self.busiest(&found) else { return found };
        let others = |a: usize, b: usize| self.neighbours[a].iter().filter(move |&&n| n != b);
        found
            .into_iter()
            .filter(|&i| {
                i == top
                    || others(i, top).eq(others(top, i))
                    || paired(self.nodes[i].name, self.nodes[top].name)
            })
            .collect()
    }

    /// The best connected; the first given wins a tie.
    fn busiest(&self, of: &[usize]) -> Option<usize> {
        of.iter()
            .copied()
            .reduce(|best, i| if self.neighbours[i].len() > self.neighbours[best].len() { i } else { best })
    }

    /// Orders each row by where its neighbours stand, keeping the least tangled try.
    fn order_rows(&self, rows: Rows) -> Rows {
        let mut least = self.tangle(&rows);
        let mut current = rows.clone();
        let mut best = rows;
        for sweep in 0..6 {
            if least == 0 {
                break;
            }
            let rows = current.len();
            for k in 1..rows {
                let (row, beside) = if sweep % 2 == 0 { (k, k - 1) } else { (rows - 1 - k, rows - k) };
                let place: HashMap<usize, f64> = current[beside]
                    .iter()
                    .enumerate()
                    .map(|(i, &n)| (n, (i as f64 + 0.5) / current[beside].len() as f64))
                    .collect();
                let count = current[row].len() as f64;
                let mut weighed: Vec<(f64, usize)> = current[row]
                    .iter()
                    .enumerate()
                    .map(|(i, &n)| {
                        let near: Vec<f64> =
                            self.neighbours[n].iter().filter_map(|m| place.get(m).copied()).collect();
                        let own = (i as f64 + 0.5) / count;
                        let mean = near.iter().sum::<f64>() / near.len() as f64;
                        (if near.is_empty() { own } else { mean }, n)
                    })
                    .collect();
                weighed.sort_by(|a, b| a.0.total_cmp(&b.0));
                current[row] = weighed.into_iter().map(|(_, n)| n).collect();
            }
            let chained = current.iter().map(|row| self.chained(row)).collect();
            for candidate in [current.clone(), chained] {
                let cost = self.tangle(&candidate);
                if cost < least {
                    least = cost;
                    best = candidate;
                }
            }
        }
        best
    }

    /// How hard rows are to read: links that cross, and links that run behind a
    /// device in their own row.
    fn tangle(&self, rows: &Rows) -> usize {
        let mut cost = 0;
        for (r, row) in rows.iter().enumerate() {
            let at: HashMap<usize, usize> = row.iter().enumerate().map(|(i, &n)| (n, i)).collect();
            let below: HashMap<usize, usize> =
                rows.get(r + 1).into_iter().flatten().enumerate().map(|(i, &n)| (n, i)).collect();
            // Lower ends so far, counted by place: each one further right is a crossing.
            let mut ends = Counts::new(below.len());
            for (i, n) in row.iter().enumerate() {
                let mut lower = Vec::new();
                for to in &self.neighbours[*n] {
                    match (at.get(to), below.get(to)) {
                        (Some(&j), _) if j > i => cost += 2 * (j - i - 1),
                        (_, Some(&k)) => lower.push(k),
                        _ => {}
                    }
                }
                cost += lower.iter().map(|&k| ends.after(k)).sum::<usize>();
                lower.into_iter().for_each(|k| ends.add(k));
            }
        }
        cost
    }

    /// The same row, with devices linked to each other side by side.
    fn chained(&self, row: &[usize]) -> Vec<usize> {
        let place: HashMap<usize, usize> = row.iter().enumerate().map(|(i, &n)| (n, i)).collect();
        let peers = |n: usize| self.neighbours[n].iter().copied().filter(|m| place.contains_key(m));
        // Which chain each device is in, and the devices at the ends of each chain.
        let mut chain_of: HashMap<usize, usize> = HashMap::new();
        let mut ends: Vec<Vec<usize>> = Vec::new();
        for &start in row {
            if chain_of.contains_key(&start) {
                continue;
            }
            let chain = ends.len();
            chain_of.insert(start, chain);
            let mut stack = vec![start];
            let mut found = Vec::new();
            while let Some(n) = stack.pop() {
                if peers(n).count() == 1 {
                    found.push(n);
                }
                for m in peers(n) {
                    if chain_of.insert(m, chain).is_none() {
                        stack.push(m);
                    }
                }
            }
            found.sort_unstable_by_key(|n| place[n]);
            ends.push(found);
        }
        let mut taken = vec![false; row.len()];
        let mut out = Vec::with_capacity(row.len());
        let mut take = |first: usize, taken: &mut Vec<bool>| {
            let mut next = Some(first);
            while let Some(n) = next {
                taken[place[&n]] = true;
                out.push(n);
                next = peers(n).filter(|m| !taken[place[m]]).min_by_key(|m| place[m]);
            }
        };
        for (i, &n) in row.iter().enumerate() {
            // Starting from an end saves doubling back.
            if !taken[i]
                && peers(n).count() > 1
                && let Some(&end) = ends[chain_of[&n]].iter().find(|e| !taken[place[e]])
            {
                take(end, &mut taken);
            }
            if !taken[i] {
                take(n, &mut taken);
            }
        }
        out
    }
}

/// Counts by position with fast "how many lie further right" (a Fenwick tree).
struct Counts {
    tree: Vec<usize>,
    total: usize,
}

impl Counts {
    fn new(len: usize) -> Self {
        Self { tree: vec![0; len + 1], total: 0 }
    }

    fn add(&mut self, at: usize) {
        self.total += 1;
        let mut i = at + 1;
        while i < self.tree.len() {
            self.tree[i] += 1;
            i += i.isolate_lowest_one();
        }
    }

    fn after(&self, at: usize) -> usize {
        let (mut i, mut up_to) = (at + 1, 0);
        while i > 0 {
            up_to += self.tree[i];
            i &= i - 1;
        }
        self.total - up_to
    }
}

/// Named as one set: the same but for the number at the end.
fn paired(a: &str, b: &str) -> bool {
    let stem = |s: &str| {
        let s = s.trim().to_lowercase();
        let cut = s.trim_end_matches(|c: char| c.is_ascii_digit());
        let stem = cut.trim_end_matches(|c: char| c.is_whitespace() || c == '-' || c == '_');
        (cut.len() < s.len() && !stem.is_empty()).then(|| stem.to_owned())
    };
    stem(a).is_some_and(|a| Some(a) == stem(b))
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashSet};

    use super::*;
    use crate::testing::*;

    /// Names row by row, left to right.
    fn rows(devices: &str, links: &str) -> Vec<Vec<String>> {
        let links: Vec<(&str, &str)> = links.split_whitespace().map(|l| l.split_once('=').unwrap()).collect();
        let doc = design(devices, "");
        let nodes: Vec<LayoutNode> = doc.devices.iter().map(LayoutNode::from).collect();
        let index = |id: &str| doc.devices.position(id).unwrap();
        let links: Vec<_> = links.iter().map(|(a, b)| (index(a), index(b))).collect();
        let places = layout_positions(&nodes, &links);
        assert_eq!(places, layout_positions(&nodes, &links), "repeatable");
        assert!(places.iter().all(|p| p.x % GRID == 0. && p.y % GRID == 0.), "on the grid");
        let mut rows: BTreeMap<i64, Vec<(f64, String)>> = BTreeMap::new();
        for (n, p) in nodes.iter().zip(places) {
            rows.entry(p.y as i64).or_default().push((p.x, n.name.to_owned()));
        }
        rows.into_values()
            .map(|mut row| {
                row.sort_by(|a, b| a.0.total_cmp(&b.0));
                row.into_iter().map(|(_, n)| n).collect()
            })
            .collect()
    }

    fn sorted(rows: Vec<Vec<String>>) -> Vec<String> {
        rows.into_iter()
            .map(|mut r| {
                r.sort();
                r.join(" ")
            })
            .collect()
    }

    #[test]
    fn the_internet_is_on_top_and_each_tier_has_a_row() {
        let got = rows(
            "end-user:pc switch:a1 switch:a2 switch:c1 server:srv switch:c2 firewall:fw isp:isp",
            "isp=fw fw=c1 fw=c2 c1=c2 c1=a1 c2=a1 c1=a2 c2=a2 a1=pc c1=srv",
        );
        assert_eq!(sorted(got), ["isp", "fw", "c1 c2", "a1 a2 srv", "pc"]);
    }

    #[test]
    fn pairs_share_a_row() {
        let edge = "switch:core firewall:f1 firewall:f2";
        assert_eq!(sorted(rows(edge, "f1=f2 f1=core f2=core")), ["f1 f2", "core"]);
        let isps = format!("{edge} isp:i1 isp:i2");
        assert_eq!(sorted(rows(&isps, "i1=f1 i2=f2 f1=f2 f1=core f2=core")), ["i1 i2", "f1 f2", "core"]);
        // By name, when they share no neighbours.
        let got = rows(
            "router:r-1 router:r-2 firewall:fw-1 firewall:fw-2 switch:c-1 switch:c-2",
            "r-1=fw-1 r-2=fw-2 fw-1=c-1 fw-2=c-2 c-1=c-2",
        );
        assert_eq!(sorted(got), ["r-1 r-2", "fw-1 fw-2", "c-1 c-2"]);
    }

    #[test]
    fn the_hub_stands_above_what_hangs_from_it() {
        assert_eq!(rows("router:b1 router:hq router:b2", "hq=b1 hq=b2")[0], ["hq"]);
        assert_eq!(rows("switch:l1 switch:hub switch:l2 switch:l3", "hub=l1 hub=l2 hub=l3")[0], ["hub"]);
    }

    #[test]
    fn rows_are_ordered_to_uncross_links() {
        let got = rows("router:r switch:a switch:b end-user:pb end-user:pa", "r=a r=b a=pa b=pb");
        assert_eq!(got[1..], [["a", "b"], ["pa", "pb"]]);
        let ring = rows("router:r switch:a switch:b switch:c", "r=a r=b r=c a=c c=b");
        assert_eq!(ring[1][1], "c", "linked neighbours stand side by side");
    }

    #[test]
    fn separate_parts_cycles_and_odd_links_are_fine() {
        let got = rows("switch:a switch:b switch:x switch:y", "a=b x=y a=a");
        assert_eq!(got.iter().flatten().collect::<HashSet<_>>().len(), 4);
        assert_eq!(layout_positions(&[], &[]), []);
        let doc = design("switch:solo", "");
        let nodes: Vec<LayoutNode> = doc.devices.iter().map(LayoutNode::from).collect();
        assert_eq!(layout_positions(&nodes, &[(0, 9)]).len(), 1);
    }

    #[test]
    fn devices_never_overlap() {
        let doc = large();
        let nodes: Vec<LayoutNode> = doc.devices.iter().map(LayoutNode::from).collect();
        let links: Vec<_> = doc
            .links
            .iter()
            .filter_map(|l| {
                Some((
                    doc.devices.position(l.source_id.as_str())?,
                    doc.devices.position(l.target_id.as_str())?,
                ))
            })
            .collect();
        let places = layout_positions(&nodes, &links);
        let mut rows: BTreeMap<i64, Vec<f64>> = BTreeMap::new();
        places.iter().for_each(|p| rows.entry(p.y as i64).or_default().push(p.x));
        for row in rows.values_mut() {
            row.sort_by(f64::total_cmp);
            assert!(row.windows(2).all(|w| w[1] - w[0] >= 56.));
        }
    }
}
