//! Links: where each line runs, its arrowheads, and labels set where they hide
//! nothing.

use std::collections::{BTreeMap, HashMap, HashSet};

use nexmap_art::Rgb;
use nexmap_engine::health::HealthReport;
use nexmap_model::{Arrow, Document, Id, LineStyle, Link, LinkMode, Point, Rect, Routing};
use nexmap_plan::colour::{ColourBy, ColourView, parse_vlan_list};

use super::{Floor, Look, Placed};
use crate::{
    colour,
    draw::{Item, Paint, Text},
    fonts::Font,
    names::{filled, short},
};

pub(super) struct Input<'a> {
    pub document: &'a Document,
    pub links: &'a [(&'a Link, usize, usize)],
    pub placed: &'a [Placed<'a>],
    pub look: &'a Look,
    pub floor: Floor,
    pub labels: bool,
    pub view: Option<&'a ColourView>,
    pub health: Option<&'a HealthReport>,
    /// Notes and zone names, which labels keep clear of.
    pub busy: [&'a Vec<Item>; 2],
}

pub(super) struct Drawn {
    pub lines: Vec<Item>,
    pub labels: Vec<Item>,
    /// Labels there was no room for.
    pub left_out: usize,
}

/// Space between lines side by side.
const LANE: f64 = 7.;
/// VLANs of a split link that get a line of their own.
const MOST_LANES: usize = 8;

fn sub(a: Point, b: Point) -> Point {
    Point { x: a.x - b.x, y: a.y - b.y }
}

fn along(a: Point, b: Point, t: f64) -> Point {
    Point { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t }
}

fn length(points: &[Point]) -> f64 {
    points.windows(2).map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y)).sum()
}

/// The point `distance` along a line, and the direction it runs there.
fn walk(points: &[Point], distance: f64) -> Option<(Point, Point)> {
    let mut left = distance.max(0.);
    let mut last = None;
    for w in points.windows(2) {
        let d = sub(w[1], w[0]);
        let long = d.x.hypot(d.y);
        if long == 0. {
            continue;
        }
        let way = Point { x: d.x / long, y: d.y / long };
        if left <= long {
            return Some((along(w[0], w[1], left / long), way));
        }
        left -= long;
        last = Some((w[1], way));
    }
    last
}

/// The line's points on the plan: straight, through its bends, or an elbow or a
/// curve through the middle.
fn route(link: &Link, a: Point, b: Point) -> Vec<Point> {
    let bends: Vec<Point> = link
        .waypoints
        .iter()
        .flatten()
        .filter(|p| p.x.is_finite() && p.y.is_finite())
        .take(500)
        .copied()
        .collect();
    if !bends.is_empty() {
        return std::iter::once(a).chain(bends).chain([b]).collect();
    }
    if a.x == b.x || a.y == b.y {
        return vec![a, b];
    }
    // It leaves along the longer way, so it never makes a detour.
    let (c1, c2) = if (b.y - a.y).abs() > (b.x - a.x).abs() {
        let y = (a.y + b.y) / 2.;
        (Point { x: a.x, y }, Point { x: b.x, y })
    } else {
        let x = (a.x + b.x) / 2.;
        (Point { x, y: a.y }, Point { x, y: b.y })
    };
    match link.routing {
        Some(Routing::Orthogonal) => vec![a, c1, c2, b],
        Some(Routing::Curved) => (0..=32)
            .map(|i| {
                let t = f64::from(i) / 32.;
                let u = 1. - t;
                let (w0, w1, w2, w3) = (u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t);
                Point {
                    x: w0 * a.x + w1 * c1.x + w2 * c2.x + w3 * b.x,
                    y: w0 * a.y + w1 * c1.y + w2 * c2.y + w3 * b.y,
                }
            })
            .collect(),
        _ => vec![a, b],
    }
}

/// The line moved sideways, corners kept sharp.
fn shifted(points: &[Point], by: f64) -> Vec<Point> {
    if by == 0. {
        return points.to_vec();
    }
    let ways: Vec<Point> = points
        .windows(2)
        .map(|w| {
            let d = sub(w[1], w[0]);
            let long = d.x.hypot(d.y).max(1e-9);
            Point { x: -d.y / long, y: d.x / long }
        })
        .collect();
    points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let before = i.checked_sub(1).and_then(|i| ways.get(i)).or(ways.first());
            let after = ways.get(i).or(ways.last());
            let (Some(n), Some(m)) = (before, after) else { return *p };
            let (x, y) = (n.x + m.x, n.y + m.y);
            // A hairpin would throw the corner far away.
            let k = by * 2. / (x * x + y * y).max(0.6);
            Point { x: p.x + x * k, y: p.y + y * k }
        })
        .collect()
}

/// How far along a line leaves the shape in a box, taken as an ellipse, plus a
/// little air.
fn clears(points: &[Point], box_: Rect) -> f64 {
    let c = box_.center();
    let (rx, ry) = (box_.width / 2. + 3., box_.height / 2. + 3.);
    let inside = |p: Point| ((p.x - c.x) / rx).powi(2) + ((p.y - c.y) / ry).powi(2) < 1.;
    let mut done = 0.;
    for w in points.windows(2) {
        let long = (w[1].x - w[0].x).hypot(w[1].y - w[0].y);
        if inside(w[1]) {
            done += long;
            continue;
        }
        if !inside(w[0]) {
            return done;
        }
        let (mut lo, mut hi) = (0., 1.);
        for _ in 0..20 {
            let mid = (lo + hi) / 2.;
            if inside(along(w[0], w[1], mid)) { lo = mid } else { hi = mid }
        }
        return done + long * hi;
    }
    done
}

/// How far along a line leaves a device's name, when it runs through it. A line
/// starts below the name rather than behind it.
fn clears_name(points: &[Point], placed: &Placed) -> f64 {
    let Some(name) = placed.name else { return 0. };
    let reach = placed.bounds.width + placed.bounds.height;
    let steps = (reach / 2.) as usize;
    let inside = |i: &usize| walk(points, *i as f64 * 2.).is_some_and(|(p, _)| name.contains(p));
    (0..steps.min(400)).rev().find(inside).map_or(0., |i| i as f64 * 2. + 3.)
}

/// The part of a line between two distances along it.
fn part(points: &[Point], from: f64, to: f64) -> Vec<Point> {
    let mut out: Vec<Point> = walk(points, from).map(|w| w.0).into_iter().collect();
    let mut done = 0.;
    for w in points.windows(2) {
        done += (w[1].x - w[0].x).hypot(w[1].y - w[0].y);
        if done > from && done < to {
            out.push(w[1]);
        }
    }
    out.extend(walk(points, to).map(|w| w.0));
    out
}

fn arrowhead(tip: Point, way: Point, width: f64, colour: Rgb) -> Item {
    let (long, half) = (7. + width * 1.6, 2.6 + width * 0.9);
    let back = Point { x: tip.x - way.x * long, y: tip.y - way.y * long };
    let side = |s: f64| Point { x: back.x - way.y * half * s, y: back.y + way.x * half * s };
    Item::polygon(&[tip, side(1.), side(-1.)], Paint::fill(colour))
}

/// Boxes already taken, found by where they are.
#[derive(Default)]
struct Room {
    cells: HashMap<(i64, i64), Vec<Rect>>,
    /// Points on lines, with the line's number.
    lines: HashMap<(i64, i64), Vec<(Point, usize)>>,
}

const CELL: f64 = 48.;

impl Room {
    fn cells(r: Rect) -> impl Iterator<Item = (i64, i64)> {
        let cell = |n: f64| (n / CELL).floor() as i64;
        // Nothing placed here is large; a damaged size must not fill the memory.
        let end = |from: i64, to: f64| cell(to).min(from + 200);
        let (x0, y0) = (cell(r.x), cell(r.y));
        let (x1, y1) = (end(x0, r.x + r.width), end(y0, r.y + r.height));
        (x0..=x1).flat_map(move |x| (y0..=y1).map(move |y| (x, y)))
    }

    fn take(&mut self, r: Rect) {
        Self::cells(r).for_each(|c| self.cells.entry(c).or_default().push(r));
    }

    fn is_free(&self, r: Rect) -> bool {
        Self::cells(r).all(|c| self.cells.get(&c).is_none_or(|taken| !taken.iter().any(|t| t.intersects(&r))))
    }

    fn add_line(&mut self, points: &[Point], number: usize) {
        const STEP: f64 = 9.;
        let long = length(points);
        let steps = ((long / STEP) as usize).min(4000);
        for i in 0..=steps {
            if let Some((p, _)) = walk(points, long * i as f64 / steps.max(1) as f64) {
                let cell = ((p.x / CELL).floor() as i64, (p.y / CELL).floor() as i64);
                self.lines.entry(cell).or_default().push((p, number));
            }
        }
    }

    /// How much of other lines a label here would cover.
    fn covers(&self, r: Rect, number: usize) -> usize {
        Self::cells(r)
            .filter_map(|c| self.lines.get(&c))
            .flatten()
            .filter(|(p, n)| *n != number && r.contains(*p))
            .count()
    }
}

/// One line to draw.
struct Lane {
    points: Vec<Point>,
    colour: Rgb,
    width: f64,
}

struct Label {
    rows: Vec<Vec<Text>>,
    width: f64,
    height: f64,
}

const LABEL_ROW: f64 = 13.;

impl Label {
    /// Rows of pieces set side by side with a gap between.
    fn new(rows: Vec<Vec<Text>>) -> Option<Self> {
        let rows: Vec<Vec<Text>> = rows.into_iter().filter(|r| !r.is_empty()).collect();
        let wide = |row: &Vec<Text>| row.iter().map(Text::width).sum::<f64>() + 5. * (row.len() as f64 - 1.);
        let width = rows.iter().map(wide).fold(0., f64::max) + 9.;
        let height = rows.len() as f64 * LABEL_ROW + 2.;
        (!rows.is_empty()).then_some(Self { rows, width, height })
    }

    fn around(&self, p: Point) -> Rect {
        Rect { x: p.x - self.width / 2., y: p.y - self.height / 2., width: self.width, height: self.height }
    }

    fn draw(self, at: Rect, look: &Look, edge: Rgb) -> Vec<Item> {
        let mut items =
            vec![Item::Rect { rect: at, radius: 2.5, paint: Paint::fill(look.card).edge(edge, 0.9) }];
        for (i, row) in self.rows.into_iter().enumerate() {
            let wide = row.iter().map(Text::width).sum::<f64>() + 5. * (row.len() as f64 - 1.);
            let mut x = at.center().x - wide / 2.;
            let y = at.y + 1. + (i as f64 + 0.5) * LABEL_ROW;
            for text in row {
                let at = Point { x, y: y + text.size * 0.35 };
                x += text.width() + 5.;
                items.push(Item::Text(Text { at, ..text }));
            }
        }
        items
    }
}

fn port_name<'a>(
    input: &Input<'a>,
    end: usize,
    iface: Option<&Id>,
    typed: Option<&'a str>,
) -> Option<&'a str> {
    let device = input.placed[end].device;
    let named = iface.and_then(|id| device.interface(id.as_str())).map(|i| i.name.as_str());
    filled(named).or(filled(typed))
}

/// What a link is: its name and speed, then its VLANs.
fn describe(input: &Input, link: &Link, names: &HashMap<i64, &str>) -> Option<Label> {
    let look = input.look;
    let text = |s: String, font, colour| Text::new(0., 0., 9.5, s).font(font).colour(colour);
    let mut first = Vec::new();
    if let Some(name) = filled(link.name.as_deref()) {
        first.push(text(short(name, 32), Font::SansSemi, look.ink));
    }
    if let Some(speed) = filled(link.bandwidth.as_deref()) {
        first.push(text(short(speed, 16), Font::MonoMedium, look.ink));
    }
    if let Some(kind) = filled(link.link_type.as_deref()) {
        first.push(text(short(kind, 20), Font::Sans, look.muted));
    }
    // The kind of cable in words, for a print without colour.
    let cable = input.view.filter(|v| v.by == ColourBy::Cable).and_then(|v| v.links.get(&link.id));
    if let Some(mark) = cable.and_then(|tag| tag.marks.first()) {
        first.push(text(mark.text.clone(), Font::SansSemi, look.hue(mark.style)));
    }
    let mut second = Vec::new();
    if let Some(list) = filled(link.vlan.as_deref()) {
        // One VLAN has room for its name; a list says its numbers as they were typed.
        let named = list.parse::<i64>().ok().and_then(|id| names.get(&id)).and_then(|n| filled(Some(n)));
        let spaced = list.split(',').map(str::trim).collect::<Vec<_>>().join(", ");
        let list = match list.to_lowercase().starts_with("vlan") {
            true => short(&spaced, 30),
            false => format!("VLAN {}", short(&spaced, 26)),
        };
        second.push(text(list, Font::Mono, look.muted));
        second.extend(named.map(|n| text(short(n, 18), Font::Sans, look.muted)));
    } else if link.mode == Some(LinkMode::Trunk) {
        second.push(text("trunk".into(), Font::Mono, look.muted));
    }
    if let Some(native) = filled(link.native_vlan.as_deref()) {
        second.push(text(format!("native {}", short(native, 8)), Font::Mono, look.muted));
    }
    Label::new(vec![first, second])
}

pub(super) fn draw(input: &Input) -> Drawn {
    let Input { document, links, placed, look, floor, .. } = *input;
    let ids = |list: Option<&'_ Vec<Id>>| -> HashSet<Id> { list.into_iter().flatten().cloned().collect() };
    let critical = ids(input.health.map(|h| &h.critical_links));
    let conflicting = ids(input.health.map(|h| &h.conflicting_links));
    let known: std::collections::BTreeSet<u16> =
        document.vlans.iter().filter_map(|v| u16::try_from(v.vlan_id).ok()).collect();
    let mut vlan_names: HashMap<i64, &str> = HashMap::new();
    let mut vlan_hues: HashMap<u16, Rgb> = HashMap::new();
    for vlan in document.vlans.iter() {
        vlan_names.entry(vlan.vlan_id).or_insert(&vlan.name);
        if let (Ok(id), Some(own)) =
            (u16::try_from(vlan.vlan_id), vlan.color.as_deref().and_then(colour::parse))
        {
            vlan_hues.entry(id).or_insert(own);
        }
    }

    // Links between the same two devices run side by side, in file order.
    let mut bundles: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (i, (_, a, b)) in links.iter().enumerate() {
        bundles.entry((*a.min(b), *a.max(b))).or_default().push(i);
    }

    let mut lanes_of: Vec<Vec<Lane>> = (0..links.len()).map(|_| Vec::new()).collect();
    let mut warnings: Vec<Option<Rgb>> = vec![None; links.len()];
    for members in bundles.values() {
        let mut plan: Vec<(usize, Rgb, f64)> = Vec::new();
        for &i in members {
            let link = links[i].0;
            let width = link.width.filter(|w| w.is_finite()).unwrap_or(1.5).clamp(0.5, 12.);
            let own = link.color.as_deref().and_then(colour::parse).filter(|_| !look.blueprint);
            let warning = if conflicting.contains(&link.id) {
                Some(look.bad)
            } else if critical.contains(&link.id) && members.len() == 1 {
                Some(look.warning)
            } else {
                None
            };
            warnings[i] = warning;
            let mut hues: Vec<Rgb> = Vec::new();
            if let Some(view) = input.view {
                hues.extend(
                    view.links.get(&link.id).iter().flat_map(|t| &t.marks).map(|m| look.hue(m.style)),
                );
            } else if link.split_vlans == Some(true) {
                let vlans = parse_vlan_list(link.vlan.as_deref().unwrap_or_default(), &known);
                hues.extend(vlans.iter().enumerate().map(|(n, id)| {
                    let own = vlan_hues.get(id).copied().filter(|_| !look.blueprint);
                    own.unwrap_or(look.hues[n % look.hues.len()])
                }));
            }
            hues.truncate(MOST_LANES);
            match hues.as_slice() {
                [] => {
                    let plain = if input.view.is_some() { look.cable } else { own.unwrap_or(look.cable) };
                    plan.push((i, warning.unwrap_or(plain), width));
                }
                [one] => plan.push((i, *one, width.max(2.))),
                many => plan.extend(many.iter().map(|hue| (i, *hue, width.min(2.)))),
            }
        }
        let count = plan.len() as f64;
        // Many lanes squeeze together so that they stay on the device.
        let gap = LANE.min(44. / count);
        for (n, (i, hue, width)) in plan.into_iter().enumerate() {
            let (link, a, b) = links[i];
            let (from, to) = (placed[a].device.bounds().center(), placed[b].device.bounds().center());
            let mut points: Vec<Point> = route(link, from, to).into_iter().map(|p| floor.at(p)).collect();
            if floor == Floor::Iso {
                // Devices stand on the floor; lines meet the middle of what is seen.
                let lift = |i: usize| {
                    let (box_, foot) =
                        (placed[i].bounds.center(), floor.at(placed[i].device.bounds().center()));
                    (box_.y - foot.y) * 0.35
                };
                let last = points.len() - 1;
                points[0].y += lift(a);
                points[last].y += lift(b);
            }
            // Side by side is the same side whichever way the link was drawn.
            let side = if a <= b { 1. } else { -1. };
            let points = shifted(&points, (n as f64 - (count - 1.) / 2.) * gap * side);
            let back: Vec<Point> = points.iter().rev().copied().collect();
            let clear = |line: &[Point], p: &Placed| clears(line, p.bounds).max(clears_name(line, p));
            let (start, end) = (clear(&points, &placed[a]), clear(&back, &placed[b]));
            let long = length(&points);
            let points = if start + end < long - 6. { part(&points, start, long - end) } else { points };
            if points.len() > 1 {
                lanes_of[i].push(Lane { points, colour: hue, width });
            }
        }
    }

    let mut room = Room::default();
    placed.iter().for_each(|p| {
        room.take(p.bounds);
        p.name.into_iter().for_each(|n| room.take(n));
        if p.single_point {
            room.take(Rect { x: p.bounds.center().x - 37., y: p.bounds.y - 14., width: 74., height: 14. });
        }
        if p.tag.is_some() {
            let b = p.bounds;
            room.take(Rect { x: b.center().x - 58., y: b.y + b.height, width: 116., height: 15. });
        }
    });
    input.busy.into_iter().flatten().filter_map(Item::bounds).for_each(|r| room.take(r));

    let mut lines = Vec::new();
    for (i, (link, ..)) in links.iter().enumerate() {
        let mut items = Vec::new();
        let dashed = link.inferred == Some(true) || link.style == Some(LineStyle::Dashed);
        for lane in &lanes_of[i] {
            room.add_line(&lane.points, i);
            if let Some(warning) = warnings[i] {
                items.push(Item::line(&lane.points, Paint::line(warning, lane.width + 6.).faded(0.2)));
            } else if let Some(paper) = look.paper {
                // A break in the lines it crosses shows which one runs on top.
                items.push(Item::line(&lane.points, Paint::line(paper, lane.width + 3.)));
            }
            let long = length(&lane.points);
            let (ends, heads) = match link.arrow {
                Some(Arrow::None) => ([false, false], [false, false]),
                Some(Arrow::Both) => ([true, true], [true, true]),
                _ => ([false, true], [false, true]),
            };
            // The line stops inside its arrowhead, so its end never shows past the tip.
            let cut = |on: bool| if on { 5. } else { 0. };
            let body = if long > 24. {
                part(&lane.points, cut(ends[0]), long - cut(ends[1]))
            } else {
                lane.points.clone()
            };
            let paint = Paint::line(lane.colour, lane.width);
            let paint = if dashed { paint.dashed(&[lane.width * 2. + 3., lane.width + 3.5]) } else { paint };
            items.push(Item::line(&body, paint));
            if heads[0]
                && let Some((p, way)) = walk(&lane.points, 0.)
            {
                items.push(arrowhead(p, Point { x: -way.x, y: -way.y }, lane.width, lane.colour));
            }
            if heads[1]
                && let Some((p, way)) = walk(&lane.points, long)
            {
                items.push(arrowhead(p, way, lane.width, lane.colour));
            }
        }
        if !items.is_empty() {
            lines.push(Item::group(Some(link.id.as_str().to_owned()), items));
        }
    }

    let mut labels = Vec::new();
    let mut left_out = 0;
    if input.labels {
        // Ports first: they only make sense at their own end.
        for (i, (link, a, b)) in links.iter().enumerate() {
            let Some(lane) = middle(&lanes_of[i]) else { continue };
            let long = length(&lane.points);
            let ends = [
                (
                    port_name(input, *a, link.source_iface_id.as_ref(), link.source_interface.as_deref()),
                    false,
                ),
                (port_name(input, *b, link.target_iface_id.as_ref(), link.target_interface.as_deref()), true),
            ];
            for (name, far) in ends {
                let Some(name) = name else { continue };
                let text = Text::new(0., 0., 8.5, short(name, 20)).font(Font::Mono).colour(look.ink);
                let Some(label) = Label::new(vec![vec![text]]) else { continue };
                let most = (long * 0.45).min(150.);
                // An arrowhead stays in view.
                let first = match (&link.arrow, far) {
                    (Some(Arrow::None), _) | (Some(Arrow::End) | None, false) => 8.,
                    _ => walk(&lane.points, if far { long } else { 0. }).map_or(8., |(_, way)| {
                        14. + (way.x * label.width / 2.).abs().max((way.y * label.height / 2.).abs())
                    }),
                };
                let tries = (0..).map(|n| first + f64::from(n) * 8.).take_while(|d| *d <= most.max(first));
                let spots = tries.filter_map(|d| walk(&lane.points, if far { long - d } else { d }));
                match best(&room, &label, spots.map(|s| s.0), i) {
                    Some(at) => {
                        room.take(grown(at, 1.5));
                        labels.push(Item::group(
                            Some(link.id.as_str().to_owned()),
                            label.draw(at, look, look.edge),
                        ));
                    }
                    None => left_out += 1,
                }
            }
        }
        for (i, (link, ..)) in links.iter().enumerate() {
            let Some(lane) = middle(&lanes_of[i]) else { continue };
            let Some(label) = describe(input, link, &vlan_names) else { continue };
            let long = length(&lane.points);
            let wanted = link.label_at.filter(|t| t.is_finite()).map(|t| t.clamp(0., 1.));
            let shares =
                wanted.into_iter().chain([0.5, 0.45, 0.55, 0.4, 0.6, 0.34, 0.66, 0.28, 0.72, 0.22, 0.78]);
            let on: Vec<(Point, Point)> = shares.filter_map(|t| walk(&lane.points, long * t)).collect();
            let edge = warnings[i].unwrap_or(look.edge);
            let straight = match wanted {
                // Where someone put it, it stays.
                Some(_) => on.first().map(|(p, _)| label.around(*p)).filter(|r| room.is_free(*r)),
                None => None,
            }
            .or_else(|| best(&room, &label, on.iter().map(|s| s.0), i));
            let mut items = Vec::new();
            let found = straight.or_else(|| {
                // Beside the line, tied to it by a dot and a short line.
                [16., 28., 44.].into_iter().find_map(|gap| {
                    on.iter().flat_map(|s| [(s, 1.), (s, -1.)]).find_map(|((p, way), side)| {
                        let reach =
                            gap + (way.y * label.width / 2.).abs() + (way.x * label.height / 2.).abs();
                        let at = Point { x: p.x - way.y * reach * side, y: p.y + way.x * reach * side };
                        let r = label.around(at);
                        (room.is_free(r) && room.covers(r, i) < 3).then(|| {
                            items.push(Item::line(&[*p, at], Paint::line(edge, 0.9)));
                            items.push(Item::dot(*p, 2., Paint::fill(edge)));
                            r
                        })
                    })
                })
            });
            match found {
                Some(at) => {
                    room.take(grown(at, 1.5));
                    items.extend(label.draw(at, look, edge));
                    labels.push(Item::group(Some(link.id.as_str().to_owned()), items));
                }
                None => left_out += 1,
            }
        }
    }
    Drawn { lines, labels, left_out }
}

fn grown(r: Rect, by: f64) -> Rect {
    Rect { x: r.x - by, y: r.y - by, width: r.width + 2. * by, height: r.height + 2. * by }
}

fn middle(lanes: &[Lane]) -> Option<&Lane> {
    lanes.get(lanes.len() / 2)
}

/// The free spot that covers the least of other lines, the earlier one on a tie.
fn best(room: &Room, label: &Label, spots: impl Iterator<Item = Point>, line: usize) -> Option<Rect> {
    let mut found: Option<(usize, Rect)> = None;
    for r in spots.map(|p| label.around(p)).filter(|r| room.is_free(*r)) {
        let covers = room.covers(r, line);
        if found.is_none_or(|f| covers < f.0) {
            found = Some((covers, r));
        }
        if covers == 0 {
            break;
        }
    }
    found.map(|f| f.1)
}
