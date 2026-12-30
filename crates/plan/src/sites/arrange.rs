//! Tidying a drawing so that the devices of each site stand together, with the links
//! between sites in the room between them.
//!
//! What a person arranged is kept where it can be. A site that stands on its own is
//! moved as a whole, with its zones, notes and bends. Only one that is mixed up with
//! others is laid out afresh. What is locked stays, and the rest goes round it. The
//! same drawing gives the same result, so doing it again changes nothing.

use std::collections::{HashMap, HashSet};

use nexmap_engine::{fit::is_stack_link, topology::stacks_as_one};
use nexmap_model::{CanvasObject, Device, Document, Id, Link, ObjectContent, Point, Rect, ShapeKind};

use super::{
    Level, Split,
    shelves::{self, Block, End, GRID, Laid, Room, straighten, whole},
    split_where,
};
use crate::layout::{LayoutNode, is_fixed, is_shown, layer_locked, layout_in_blocks};

/// How to tidy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub level: Level,
    /// Draw a zone round each place.
    pub zones: bool,
}

/// What came of it.
#[derive(Clone, Debug)]
pub struct Arranged {
    pub document: Document,
    /// How many devices moved.
    pub moved: usize,
    /// How many places stand on their own now.
    pub places: usize,
    /// Devices that are locked, and so stayed.
    pub locked: usize,
    /// Zones that hold devices of several places, and so stayed.
    pub shared_zones: usize,
}

const ROOM: Room = Room { across: 128., down: 96., shape: 1.7 };
/// Room in a zone round what it holds.
const PAD: f64 = 28.;
/// More at the top, for the zone's name.
const HEAD: f64 = 20.;
/// Between parts of a site, and beside it for its notes.
const PART: f64 = 64.;
/// Parts of a site wrap past this width.
const WIDE: f64 = 1500.;
pub(crate) const OUR_ZONE: &str = "site-zone:";

/// Where the devices of one group go.
struct Stand {
    /// Each member by its place among the devices shown, and its new corner.
    to: Vec<(usize, Point)>,
    /// Notes, zones and pictures that go with it, with their new boxes.
    objects: Vec<(Id, Rect)>,
    /// All of it, on the grid, with room for a zone round it.
    area: Rect,
    /// It was moved as it is, so bends inside go along.
    kept: bool,
    /// Something in it is locked.
    anchored: bool,
}

fn grown(r: Rect, sides: f64, top: f64) -> Rect {
    Rect { x: r.x - sides, y: r.y - top, width: r.width + 2. * sides, height: r.height + sides + top }
}

fn on_grid(r: Rect) -> Rect {
    let floor = |v: f64| (v / GRID).floor() * GRID;
    let (x, y) = (floor(r.x), floor(r.y));
    Rect { x, y, width: whole(r.x + r.width - x), height: whole(r.y + r.height - y) }
}

fn union(boxes: impl Iterator<Item = Rect>) -> Option<Rect> {
    boxes.reduce(|a, b| a.union(&b))
}

fn moved(r: Rect, by: Point) -> Rect {
    Rect { x: r.x + by.x, y: r.y + by.y, ..r }
}

struct Work<'a> {
    document: &'a Document,
    shown: Vec<&'a Device>,
    /// The area each takes up when drawn.
    covers: Vec<Rect>,
    fixed: Vec<bool>,
    split: Split,
    index: HashMap<&'a Id, usize>,
    /// The members of each group, by their place in `shown`.
    members: Vec<Vec<usize>>,
    /// What goes with each group.
    objects: Vec<Vec<&'a CanvasObject>>,
    /// The last says whether it is a cable of a stack.
    links: Vec<Vec<(usize, usize, bool)>>,
}

/// Tidies a design by site. `covers` gives the area a device takes up when drawn.
/// `None` once `go_on` says to stop. The design itself is left alone.
pub fn arrange(
    document: &Document,
    plan: Plan,
    covers: impl Fn(&Device) -> Rect,
    go_on: impl Fn() -> bool,
) -> Option<Arranged> {
    let shown: Vec<&Device> = document.devices.iter().filter(|d| is_shown(document, d)).collect();
    let split = split_where(document, plan.level, |d| is_shown(document, d));
    let index: HashMap<&Id, usize> = shown.iter().enumerate().map(|(i, d)| (&d.id, i)).collect();
    let places = |ids: &[Id]| ids.iter().filter_map(|id| index.get(id).copied()).collect();
    let members: Vec<Vec<usize>> = split.groups.iter().map(|g| places(&g.devices)).collect();
    let mut links = vec![Vec::new(); split.groups.len()];
    for l in document.links.iter() {
        if let (Some(&a), Some(&b)) = (index.get(&l.source_id), index.get(&l.target_id))
            && let (Some(group), other) = (split.of(&l.source_id), split.of(&l.target_id))
            && other == Some(group)
        {
            links[group].push((a, b, is_stack_link(document, l)));
        }
    }
    let mut work = Work {
        document,
        covers: shown.iter().map(|d| covers(d)).collect(),
        fixed: shown.iter().map(|d| is_fixed(document, d)).collect(),
        objects: vec![Vec::new(); split.groups.len()],
        shown,
        split,
        index,
        members,
        links,
    };
    if work.split.places() == 0 {
        let document = document.clone();
        return Some(Arranged { document, moved: 0, places: 0, locked: 0, shared_zones: 0 });
    }
    let shared_zones = work.share_out_objects();

    let zones: Vec<bool> = work
        .split
        .groups
        .iter()
        .map(|g| (plan.zones && g.has_place()) || document.objects.contains(&our_zone(&g.key)))
        .collect();
    let mut stands = Vec::with_capacity(work.members.len());
    for (group, zone) in zones.iter().enumerate() {
        if !go_on() {
            return None;
        }
        stands.push(work.stand(group, *zone));
    }
    work.clear_of_the_locked(&mut stands, &zones);
    let ways = work.place(&mut stands, &go_on)?;

    let mut after = document.clone();
    let mut count = 0;
    for stand in &stands {
        for &(i, to) in &stand.to {
            let d = work.shown[i];
            if (d.x, d.y) != (to.x, to.y) {
                count += 1;
                after.devices.update(d.id.as_str(), |d| (d.x, d.y) = (to.x, to.y));
            }
        }
        for (id, r) in &stand.objects {
            let same = document.objects.get(id.as_str()).is_some_and(|o| o.bounds() == *r);
            if !same {
                after
                    .objects
                    .update(id.as_str(), |o| (o.x, o.y, o.width, o.height) = (r.x, r.y, r.width, r.height));
            }
        }
    }
    work.bend(&mut after, &stands, ways);
    work.draw_zones(&mut after, &stands, &zones);
    go_on().then_some(Arranged {
        document: after,
        moved: count,
        places: work.split.places(),
        locked: work.fixed.iter().filter(|f| **f).count(),
        shared_zones,
    })
}

/// Whether a zone is one that tidying drew round a site.
pub fn is_site_zone(id: &Id) -> bool {
    id.as_str().starts_with(OUR_ZONE)
}

fn our_zone(key: &str) -> String {
    format!("{OUR_ZONE}{key}")
}

impl Work<'_> {
    fn is_loose(&self, o: &CanvasObject) -> bool {
        !o.locked.unwrap_or(false) && !layer_locked(self.document.layers.get(o.layer_id.as_str()))
    }

    /// Says which notes, zones and pictures go with which group. Returns how many zones
    /// go with none, because several groups are in them.
    fn share_out_objects(&mut self) -> usize {
        let mut shared = 0;
        let areas: Vec<Option<Rect>> = self
            .members
            .iter()
            .map(|m| union(m.iter().map(|&i| self.covers[i])).map(|r| grown(r, 80., 80.)))
            .collect();
        let near = |r: Rect| {
            let c = r.center();
            if !areas.iter().flatten().any(|a| a.contains(c)) {
                return None;
            }
            let far = |i: &usize| {
                let d = self.covers[*i].center();
                (d.x - c.x).hypot(d.y - c.y)
            };
            let nearest = (0..self.shown.len()).min_by(|a, b| far(a).total_cmp(&far(b)))?;
            self.split.of(&self.shown[nearest].id)
        };
        let mut found: Vec<(usize, &CanvasObject)> = Vec::new();
        for o in self.document.objects.iter().filter(|o| o.is_on_diagram()) {
            if is_site_zone(&o.id) || !self.is_loose(o) {
                continue;
            }
            let group = match &o.content {
                ObjectContent::Shape { .. } => {
                    let zone = o.bounds();
                    let held: HashSet<Option<usize>> = self
                        .shown
                        .iter()
                        .filter(|d| zone.contains(d.bounds().center()))
                        .map(|d| self.split.of(&d.id))
                        .collect();
                    shared += usize::from(held.len() > 1);
                    match held.len() {
                        0 => near(zone),
                        1 => held.into_iter().next().flatten(),
                        _ => None,
                    }
                }
                ObjectContent::Text { anchor: Some(nexmap_model::Anchor::Device { id }), .. } => {
                    self.split.of(id)
                }
                // The title and the legend of the whole drawing go with no site.
                ObjectContent::Text { role: Some(_), .. } => None,
                _ => near(o.bounds()),
            };
            if let Some(group) = group {
                found.push((group, o));
            }
        }
        for (group, o) in found {
            self.objects[group].push(o);
        }
        shared
    }

    /// Whether a group already stands on its own, and can be moved as it is.
    fn stands_alone(&self, group: usize) -> bool {
        let own = &self.members[group];
        let Some(area) = union(own.iter().map(|&i| self.covers[i])) else { return false };
        let foreign = |i: usize| self.split.of(&self.shown[i].id) != Some(group);
        if (0..self.shown.len()).any(|i| foreign(i) && area.contains(self.shown[i].bounds().center())) {
            return false;
        }
        // Scattered over a wide area is not together.
        let taken: f64 = own.iter().map(|&i| self.covers[i].width * self.covers[i].height).sum();
        if area.width * area.height > taken * 60. + 1e6 {
            return false;
        }
        let mut order = own.clone();
        order.sort_by(|&a, &b| self.covers[a].x.total_cmp(&self.covers[b].x));
        order.iter().enumerate().all(|(k, &a)| {
            let a = self.covers[a];
            order[k + 1..].iter().map(|&b| self.covers[b]).take_while(|b| b.x < a.x + a.width).all(|b| {
                let over = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
                over <= 1. || a.x + a.width - b.x <= 1.
            })
        })
    }

    fn stand(&self, group: usize, zone: bool) -> Stand {
        let own = &self.members[group];
        let anchored = own.iter().any(|&i| self.fixed[i]);
        if self.stands_alone(group) {
            let to = own.iter().map(|&i| (i, Point { x: self.shown[i].x, y: self.shown[i].y })).collect();
            let objects: Vec<(Id, Rect)> =
                self.objects[group].iter().map(|o| (o.id.clone(), o.bounds())).collect();
            let boxes = own.iter().map(|&i| self.covers[i]).chain(objects.iter().map(|o| o.1));
            let area = around(union(boxes).unwrap_or_default(), zone);
            return Stand { to, objects, area, kept: true, anchored };
        }
        let free: Vec<usize> = own.iter().copied().filter(|&i| !self.fixed[i]).collect();
        let (mut to, objects, area) = self.afresh(group, &free, zone);
        to.extend(
            own.iter()
                .filter(|&&i| self.fixed[i])
                .map(|&i| (i, Point { x: self.shown[i].x, y: self.shown[i].y })),
        );
        Stand { to, objects, area, kept: false, anchored }
    }

    /// Lays a group out from the start: a part for each zone in it, and one for the rest.
    #[allow(clippy::type_complexity)]
    fn afresh(
        &self,
        group: usize,
        free: &[usize],
        zone: bool,
    ) -> (Vec<(usize, Point)>, Vec<(Id, Rect)>, Rect) {
        let is_zone = |o: &&&CanvasObject| matches!(o.content, ObjectContent::Shape { .. });
        let mut zones: Vec<&CanvasObject> = self.objects[group].iter().filter(is_zone).copied().collect();
        // The widest first: what is in it goes with it, along with the zones inside.
        let size = |o: &CanvasObject| o.width * o.height;
        zones.sort_by(|a, b| size(b).total_cmp(&size(a)).then(a.id.cmp(&b.id)));
        let holds = |o: &CanvasObject, i: usize| o.bounds().contains(self.shown[i].bounds().center());
        let mut parts: Vec<Vec<usize>> = vec![Vec::new(); zones.len() + 1];
        for &i in free {
            let part = zones.iter().position(|o| holds(o, i)).map_or(0, |z| z + 1);
            parts[part].push(i);
        }

        let mut to: Vec<(usize, Point)> = Vec::with_capacity(free.len());
        let mut covers: HashMap<usize, Rect> = HashMap::new();
        let (mut x, mut y, mut high) = (0., 0., 0_f64);
        for part in parts.iter().filter(|p| !p.is_empty()) {
            let at = self.rows(group, part);
            let boxes = part.iter().zip(&at).map(|(&i, p)| self.cover_at(i, *p));
            // Zones in zones need room for each other's edges.
            let nested = zones.iter().filter(|o| part.iter().any(|&i| holds(o, i))).count() as f64;
            let area = union(boxes).unwrap_or_default();
            let area = grown(area, PAD * nested, (PAD + HEAD) * nested);
            if x > 0. && x + area.width > WIDE {
                (x, y, high) = (0., y + high + PART, 0.);
            }
            let by = Point { x: whole(x - area.x), y: whole(y - area.y) };
            for (&i, p) in part.iter().zip(at) {
                let p = Point { x: p.x + by.x, y: p.y + by.y };
                covers.insert(i, self.cover_at(i, p));
                to.push((i, p));
            }
            x += area.width + PART;
            high = high.max(area.height);
        }

        let mut objects: Vec<(Id, Rect)> = Vec::new();
        // From the inside out, each round what it holds and the zones within.
        for (k, o) in zones.iter().enumerate().rev() {
            let held = free.iter().filter(|&&i| holds(o, i)).filter_map(|i| covers.get(i).copied());
            let inner = zones[k + 1..].iter().filter(|z| o.bounds().contains(z.bounds().center()));
            let inner = inner.filter_map(|z| objects.iter().find(|(id, _)| *id == z.id)).map(|(_, r)| *r);
            match union(held.chain(inner)) {
                Some(area) => objects.push((o.id.clone(), grown(area, PAD - 4., PAD + HEAD - 4.))),
                // Nothing in it that moves.
                None => objects.push((o.id.clone(), o.bounds())),
            }
        }
        let all = to.iter().filter_map(|(i, _)| covers.get(i).copied()).chain(objects.iter().map(|o| o.1));
        let mut area = union(all).unwrap_or_default();
        // Notes and pictures go beside, where they cover nothing.
        let (left, mut top) = (area.x + area.width + PAD, area.y);
        for o in self.objects[group].iter().filter(|o| !is_zone(o)) {
            let place = Rect { x: left.round(), y: top.round(), ..o.bounds() };
            top += o.height + PAD;
            objects.push((o.id.clone(), place));
            area = area.union(&place);
        }
        (to, objects, around(area, zone))
    }

    fn cover_at(&self, i: usize, at: Point) -> Rect {
        let d = self.shown[i];
        moved(self.covers[i], Point { x: at.x - d.x, y: at.y - d.y })
    }

    /// Rows from the way in down, with room for names.
    fn rows(&self, group: usize, part: &[usize]) -> Vec<Point> {
        let place: HashMap<usize, usize> = part.iter().enumerate().map(|(k, &i)| (i, k)).collect();
        let links: Vec<(usize, usize, bool)> = self.links[group]
            .iter()
            .filter_map(|(a, b, stack)| Some((*place.get(a)?, *place.get(b)?, *stack)))
            .collect();
        let links = stacks_as_one(part.len(), &links);
        let sizes: Vec<(f64, f64)> = part
            .iter()
            .map(|&i| {
                let (d, c) = (self.shown[i], self.covers[i]);
                (d.width.max(c.width - 72.), d.height.max(c.height - 100.))
            })
            .collect();
        let nodes: Vec<LayoutNode> = part
            .iter()
            .zip(&sizes)
            .map(|(&i, &(width, height))| LayoutNode { width, height, ..LayoutNode::from(self.shown[i]) })
            .collect();
        let most = ((part.len() as f64).sqrt() * 1.7).ceil().max(8.) as usize;
        layout_in_blocks(&nodes, &links, most)
            .into_iter()
            .zip(part)
            .zip(sizes)
            .map(|((p, &i), (width, height))| {
                let d = self.shown[i];
                Point {
                    x: (p.x + (width - d.width) / 2.).round(),
                    y: (p.y + (height - d.height) / 2.).round(),
                }
            })
            .collect()
    }

    /// Puts what may move of a group with something locked beside that, clear of what is
    /// locked elsewhere.
    fn clear_of_the_locked(&self, stands: &mut [Stand], zones: &[bool]) {
        let locked =
            |s: &Stand| union(s.to.iter().filter(|(i, _)| self.fixed[*i]).map(|(i, _)| self.covers[*i]));
        let mut taken: Vec<(usize, Rect)> = stands
            .iter()
            .enumerate()
            .filter(|(_, s)| s.anchored)
            .filter_map(|(g, s)| Some((g, if s.kept { s.area } else { locked(s)? })))
            .collect();
        for g in 0..stands.len() {
            let stand = &stands[g];
            if !stand.anchored || stand.kept {
                continue;
            }
            let Some(home) = locked(stand) else { continue };
            let own = stand.area;
            if stand.to.iter().all(|(i, _)| self.fixed[*i]) && stand.objects.is_empty() {
                stands[g].area = around(home, zones[g]);
                continue;
            }
            let (w, h) = (own.width, own.height);
            let clear = |r: &Rect| taken.iter().all(|(_, t)| !t.intersects(r));
            let beside = (0..12).flat_map(|k| {
                let off = PART / 2. + f64::from(k) * 160.;
                [
                    (home.x + home.width + off, home.y),
                    (home.x, home.y + home.height + off),
                    (home.x - w - off, home.y),
                    (home.x, home.y - h - off),
                ]
            });
            let spot =
                beside.map(|(x, y)| Rect { x, y, width: w, height: h }).find(clear).unwrap_or_else(|| {
                    let foot = taken.iter().map(|(_, t)| t.y + t.height).fold(f64::NEG_INFINITY, f64::max);
                    Rect { x: home.x, y: foot + PART, width: w, height: h }
                });
            let by = Point { x: shelves::snap(spot.x - own.x), y: shelves::snap(spot.y - own.y) };
            let stand = &mut stands[g];
            shift(stand, by, &self.fixed);
            stand.area = around(union([home, moved(own, by)].into_iter()).unwrap_or(home), false);
            taken.push((g, moved(own, by)));
        }
    }

    /// Finds a place for every group, and a way for every link between two.
    fn place(&self, stands: &mut [Stand], go_on: &impl Fn() -> bool) -> Option<HashMap<usize, Vec<Point>>> {
        let order = self.split.order(self.document);
        let still: Vec<usize> = order.iter().copied().filter(|&g| stands[g].anchored).collect();
        let free: Vec<usize> = order.iter().copied().filter(|&g| !stands[g].anchored).collect();
        // What is locked is one block, on a shelf of its own, that everything else is
        // measured from.
        let held = union(still.iter().map(|&g| stands[g].area));
        let mut blocks: Vec<Block> = Vec::new();
        let mut block_of = vec![0; stands.len()];
        let mut corners: Vec<Point> = Vec::new();
        if let Some(r) = held {
            blocks.push(Block { width: r.width, height: r.height, alone: true });
            corners.push(Point { x: r.x, y: r.y });
        }
        for &g in &free {
            block_of[g] = blocks.len();
            let r = stands[g].area;
            let outside = !self.split.groups[g].has_place() && free.first() == Some(&g) && free.len() > 1;
            let provides = outside && order.last() != Some(&g);
            blocks.push(Block { width: r.width, height: r.height, alone: provides });
            corners.push(Point { x: r.x, y: r.y });
        }

        // How each link gets out of its block.
        let mut obstacles: Vec<Vec<(usize, Rect)>> = vec![Vec::new(); blocks.len()];
        let mut at: Vec<Point> = self.shown.iter().map(|d| Point { x: d.x, y: d.y }).collect();
        for (g, stand) in stands.iter().enumerate() {
            for &(i, to) in &stand.to {
                at[i] = to;
                obstacles[block_of[g]].push((i, self.cover_at(i, to)));
            }
        }
        let fields: Vec<Field> = obstacles
            .into_iter()
            .zip(&blocks)
            .zip(&corners)
            .map(|((held, b), c)| Field::new(held, Rect { x: c.x, y: c.y, width: b.width, height: b.height }))
            .collect();
        let mut leaving: HashMap<usize, usize> = HashMap::new();
        let mut wires: Vec<(End, End)> = Vec::new();
        let mut which: Vec<usize> = Vec::new();
        for (n, l) in self.document.links.iter().enumerate() {
            if n % 256 == 0 && !go_on() {
                return None;
            }
            let (Some(&a), Some(&b)) = (self.index.get(&l.source_id), self.index.get(&l.target_id)) else {
                continue;
            };
            let (Some(ga), Some(gb)) = (self.split.of(&l.source_id), self.split.of(&l.target_id)) else {
                continue;
            };
            if ga == gb || (stands[ga].anchored && stands[gb].anchored) {
                continue;
            }
            let mut end = |i: usize, g: usize| {
                let turn = leaving.entry(i).or_default();
                *turn += 1;
                let d = self.shown[i];
                let c = Point { x: at[i].x + d.width / 2., y: at[i].y + d.height / 2. };
                let block = block_of[g];
                let ((up, shut_up), (down, shut_down)) = fields[block].ways_out(i, c, *turn - 1);
                End { block, up, down, shut: (shut_up, shut_down) }
            };
            wires.push((end(a, ga), end(b, gb)));
            which.push(n);
        }
        let Laid { corners: to, ways } = shelves::lay_out(&blocks, &wires, |link| link, ROOM);
        if !go_on() {
            return None;
        }

        let origin = match held {
            Some(r) => Point { x: r.x - to[0].x, y: r.y - to[0].y },
            None => self.origin(stands, &blocks, &to),
        };
        for &g in &free {
            let (area, to) = (stands[g].area, to[block_of[g]]);
            let by = Point { x: to.x + origin.x - area.x, y: to.y + origin.y - area.y };
            shift(&mut stands[g], by, &self.fixed);
            stands[g].area = moved(area, by);
        }
        let place = |p: Point| Point { x: p.x + origin.x, y: p.y + origin.y };
        Some(which.into_iter().zip(ways).map(|(n, way)| (n, way.into_iter().map(place).collect())).collect())
    }

    /// The top left corner of it all: where the drawing starts now, or under a title and
    /// such that would be in the way.
    fn origin(&self, stands: &[Stand], blocks: &[Block], to: &[Point]) -> Point {
        let now = self.members.iter().zip(stands).zip(&self.objects).filter_map(|((own, stand), objects)| {
            if stand.kept {
                return Some(stand.area);
            }
            let boxes = own.iter().map(|&i| self.covers[i]).chain(objects.iter().map(|o| o.bounds()));
            Some(on_grid(union(boxes)?))
        });
        let now = union(now).unwrap_or_default();
        let mut origin = Point { x: shelves::snap(now.x), y: shelves::snap(now.y) };
        let taken: HashSet<&Id> = stands.iter().flat_map(|s| s.objects.iter().map(|o| &o.0)).collect();
        let whole_area = |origin: Point| {
            let boxes = blocks.iter().zip(to).map(|(b, p)| Rect {
                x: p.x + origin.x,
                y: p.y + origin.y,
                width: b.width,
                height: b.height,
            });
            grown(union(boxes).unwrap_or_default(), 40., 40.)
        };
        let staying = self.document.objects.iter().filter(|o| {
            o.is_on_diagram()
                && !matches!(o.content, ObjectContent::Shape { .. })
                && !taken.contains(&o.id)
                && self.document.layers.get(o.layer_id.as_str()).is_none_or(|l| l.visible)
        });
        let staying: Vec<Rect> = staying.map(|o| o.bounds()).collect();
        while let Some(foot) = staying
            .iter()
            .filter(|r| r.intersects(&whole_area(origin)))
            .map(|r| r.y + r.height)
            .reduce(f64::max)
        {
            let next = whole(foot + PART);
            if next <= origin.y {
                break;
            }
            origin.y = next;
        }
        origin
    }

    /// Bends links that go from one group to another, and takes the bends of the others
    /// along or away.
    fn bend(&self, after: &mut Document, stands: &[Stand], mut ways: HashMap<usize, Vec<Point>>) {
        for (n, l) in self.document.links.iter().enumerate() {
            let (Some(&a), Some(&b)) = (self.index.get(&l.source_id), self.index.get(&l.target_id)) else {
                continue;
            };
            if layer_locked(self.document.layers.get(l.layer_id.as_str())) {
                continue;
            }
            let bends = match ways.remove(&n) {
                Some(way) => Some(way),
                None => self.own_bends(l, a, b, stands),
            };
            if bends != l.waypoints {
                after.links.update(l.id.as_str(), |l| l.waypoints = bends);
            }
        }
    }

    /// The bends of a link whose ends are in one group, or that joins two locked ones.
    fn own_bends(&self, link: &Link, a: usize, b: usize, stands: &[Stand]) -> Option<Vec<Point>> {
        let bends = link.waypoints.as_ref()?;
        let by = |i: usize| {
            let stand = stands.get(self.split.of(&self.shown[i].id)?)?;
            let (_, to) = stand.to.iter().find(|(m, _)| *m == i)?;
            Some((to.x - self.shown[i].x, to.y - self.shown[i].y))
        };
        // Both went the same way, so the bends go along. Else they were for another place.
        let (a, b) = (by(a)?, by(b)?);
        (a == b).then(|| bends.iter().map(|p| Point { x: p.x + a.0, y: p.y + a.1 }).collect())
    }

    /// Draws a zone round each place that should have one, or fits the one it has.
    fn draw_zones(&self, after: &mut Document, stands: &[Stand], zones: &[bool]) {
        let layers = &self.document.layers;
        let layer = layers.iter().find(|l| l.visible && !l.locked).or_else(|| layers.at(0));
        let Some(layer) = layer.map(|l| l.id.clone()) else { return };
        for ((group, stand), zone) in self.split.groups.iter().zip(stands).zip(zones) {
            if !zone || stand.to.is_empty() {
                continue;
            }
            let id = our_zone(&group.key);
            let area = stand.area;
            if let Some(old) = after.objects.get(&id) {
                if self.is_loose(old) && old.bounds() != area {
                    after.objects.update(&id, |o| {
                        (o.x, o.y, o.width, o.height) = (area.x, area.y, area.width, area.height)
                    });
                }
                continue;
            }
            let mut object = CanvasObject::shape(area, ShapeKind::Rect, layer.clone());
            object.id = id.into();
            object.z = Some(-1.);
            if let ObjectContent::Shape { label, stroke, .. } = &mut object.content {
                *label = Some(group.name.clone());
                let place = group.key.strip_prefix("place:").and_then(|id| self.document.locations.get(id));
                *stroke = place.and_then(|l| l.color.clone());
            }
            after.objects.insert(object);
        }
    }
}

/// The room a group takes, with a zone round it or without.
fn around(r: Rect, zone: bool) -> Rect {
    on_grid(if zone { grown(r, PAD, PAD + HEAD) } else { r })
}

fn shift(stand: &mut Stand, by: Point, fixed: &[bool]) {
    for (i, p) in &mut stand.to {
        if !fixed[*i] {
            (p.x, p.y) = (p.x + by.x, p.y + by.y);
        }
    }
    for (_, r) in &mut stand.objects {
        *r = moved(*r, by);
    }
}

/// What stands in a block, to find ways out between it.
struct Field {
    area: Rect,
    things: Vec<(usize, Rect)>,
    columns: Vec<Vec<usize>>,
    rows: Vec<Vec<usize>>,
    /// Where one could go up or down past everything beside it, from left to right.
    edges: Vec<f64>,
}

/// A way to the edge of a block, and whether something is in it.
type WayOut = (Vec<(f64, f64)>, bool);

const CELL: f64 = 128.;
/// How near a link may pass.
const PASS: f64 = 5.;

impl Field {
    fn new(things: Vec<(usize, Rect)>, area: Rect) -> Self {
        let cells = |long: f64| ((long / CELL).ceil().clamp(0., 4096.) as usize) + 1;
        let mut columns = vec![Vec::new(); cells(area.width)];
        let mut rows = vec![Vec::new(); cells(area.height)];
        let last = |v: &Vec<Vec<usize>>| v.len() - 1;
        for (k, (_, r)) in things.iter().enumerate() {
            let cell = |v: f64, last: usize| ((v / CELL).floor().max(0.) as usize).min(last);
            let (c, e) = (last(&columns), last(&rows));
            for column in &mut columns[cell(r.x - area.x, c)..=cell(r.x + r.width - area.x, c)] {
                column.push(k);
            }
            for row in &mut rows[cell(r.y - area.y, e)..=cell(r.y + r.height - area.y, e)] {
                row.push(k);
            }
        }
        let mut edges: Vec<f64> =
            things.iter().flat_map(|(_, r)| [r.x - 14., r.x + r.width + 14.]).map(f64::round).collect();
        edges.extend([area.x + 6., area.x + area.width - 6.]);
        edges.sort_by(f64::total_cmp);
        edges.dedup();
        Self { area, things, columns, rows, edges }
    }

    fn clear(&self, own: usize, r: Rect, upright: bool) -> bool {
        let (cells, at) =
            if upright { (&self.columns, r.x - self.area.x) } else { (&self.rows, r.y - self.area.y) };
        let near = cells.get(((at / CELL).floor().max(0.) as usize).min(cells.len() - 1));
        near.into_iter().flatten().all(|&k| {
            let (i, thing) = &self.things[k];
            *i == own || !grown(*thing, PASS, PASS).intersects(&r)
        })
    }

    fn up_or_down(&self, own: usize, x: f64, from: f64, to: f64) -> bool {
        self.clear(own, Rect { x, y: from.min(to), width: 0., height: (from - to).abs() }, true)
    }

    fn along(&self, own: usize, y: f64, from: f64, to: f64) -> bool {
        self.clear(own, Rect { x: from.min(to), y, width: (from - to).abs(), height: 0. }, false)
    }

    /// From the middle of a device to the top and to the bottom of the block, from its
    /// corner. `turn` keeps several links of one device apart.
    fn ways_out(&self, own: usize, centre: Point, turn: usize) -> (WayOut, WayOut) {
        const TRIES: usize = 40;
        let aside = match turn % 7 {
            0 => 0.,
            n if n % 2 == 1 => n.div_ceil(2) as f64 * 7.,
            n => n.div_ceil(2) as f64 * -7.,
        };
        let x = centre.x + aside;
        let cover = self.things.iter().find(|(i, _)| *i == own).map_or(Rect::default(), |t| t.1);
        let way = |up: bool| -> WayOut {
            let mut shut = false;
            let edge = if up { self.area.y } else { self.area.y + self.area.height };
            let mut points = vec![centre];
            if aside != 0. {
                points.push(Point { x, y: centre.y });
            }
            if !self.up_or_down(own, x, centre.y, edge) {
                let step = 10. + (turn % 4) as f64 * 6.;
                let y = if up { cover.y - step } else { cover.y + cover.height + step };
                let right = self.edges.partition_point(|e| *e < x);
                let after = self.edges[right..].iter().take(TRIES / 2);
                let mut tries: Vec<f64> =
                    self.edges[..right].iter().rev().take(TRIES / 2).chain(after).copied().collect();
                tries.sort_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()));
                let found = tries
                    .into_iter()
                    .find(|&to| self.up_or_down(own, to, y, edge) && self.along(own, y, x, to));
                // With no way at all it goes straight, as links do when drawn by hand.
                match found {
                    Some(to) => points.extend([Point { x, y }, Point { x: to, y }]),
                    None => shut = true,
                }
            }
            let last = points.last().map_or(x, |p| p.x);
            points.push(Point { x: last, y: edge });
            let way = straighten(points).into_iter().map(|p| (p.x - self.area.x, p.y - self.area.y));
            (way.collect(), shut)
        };
        (way(true), way(false))
    }
}
