//! Turns a design into the cutaway: rooms, racks, gear, cables and people, sorted so that
//! drawing them in order is right.

use std::collections::HashMap;

use nexmap_art::{
    Detail, Device as Kind, Look, Pt,
    solid::{V3, project},
};
use nexmap_model::{Document, Id, PortRef};
use nexmap_rack::solid::Room;

use crate::{
    guests,
    net::{Net, Person},
    page::{Edge, Part, Shape, Solid, Tone, ribbon, smooth, stroke, through},
    people::{Figure, person},
    props, rack,
    rack::Stand,
    services::Grid,
};

/// One room, as a stretch of floor against the far wall.
#[derive(Clone, Debug)]
pub struct Plan {
    pub name: String,
    pub lo: Pt,
    pub hi: Pt,
    /// Machines that are here and are not drawn, as there are too many.
    pub more: usize,
    /// Services of machines that are drawn, and have no shelf.
    pub unseen: usize,
}

/// The way a cord or a cable takes through the rooms.
#[derive(Clone, Debug)]
pub struct Run {
    /// Which lead of the net it is.
    pub lead: usize,
    pub from: usize,
    pub to: usize,
    pub look: Cable,
    /// Where it starts and ends when that is not a port of a rack.
    pub points: Vec<V3>,
    /// The port of the rack it starts at.
    pub port: Option<PortRef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cable {
    Power,
    Copper,
    Fibre,
}

/// How a design is set out: what no document says.
#[derive(Clone, Debug, Default)]
pub struct Setting {
    pub rooms: Vec<Plan>,
    /// The house and all of the ground, from the far corner.
    pub house: Pt,
    pub ground: Pt,
    pub racks: Vec<(Id, Stand)>,
    /// Gear that stands on its own: its node, its low corner and how wide it is.
    pub gear: Vec<(usize, V3, f32)>,
    /// Who is here, by their place among the people of the net.
    pub people: Vec<(usize, V3, Figure)>,
    pub runs: Vec<Run>,
    /// The strip on the floor, where somebody can get at it.
    pub strip: Option<(usize, V3, f32)>,
    /// The trench at the edge of the road, from left to right.
    pub trench: (f32, f32),
    pub digger: V3,
    /// Where the line and the power leave the cut face, and where they come up in the house.
    pub entry: (Pt, Pt),
    /// The line from the street, and the cabinet it comes from.
    pub line: Option<(usize, V3)>,
    /// Machines whose services are shown, the middle of the shelf they stand on, and what
    /// stands there.
    pub shelves: Vec<(usize, V3, Vec<Stack>)>,
    /// Light that falls on the floor, and from what.
    pub pools: Vec<(usize, Vec<Pt>)>,
    pub furniture: Vec<Solid>,
    /// Drawn on the walls, behind everything.
    pub hung: Vec<Shape>,
    /// The machine that coffee gets into, where the mug stands, and the front edge of the desk.
    pub coffee: Option<(usize, V3, f32)>,
    /// Where a cleaner stands, who needs the socket of the strip. Without one it is a cat.
    pub cleaner: Option<V3>,
}

impl Setting {
    /// Whether there is so much to draw that it is drawn plainly until one comes closer.
    pub fn is_much(&self) -> bool {
        self.gear.len() > 40
    }
}

/// One thing on a shelf: a service, or several of a kind where there are too many.
#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    pub look: Look,
    pub name: String,
    pub nodes: Vec<usize>,
}

pub const WALL: f32 = 232.;
const STUB: f32 = 46.;
const THICK: f32 = 9.;
/// How high the glass towards a corridor is, and how wide its door.
const GLASS: f32 = 196.;
const DOOR: f32 = 66.;
/// How far the ground lies under the floor of the house, and how deep it is cut.
pub const STEP: f32 = 9.;
pub const DEEP: f32 = 74.;
/// How far down the line from the street lies.
pub const DUCT: f32 = 46.;

/// What takes a place in the order.
#[derive(Clone, Debug)]
pub enum What {
    Still(Solid),
    Person(usize),
    /// The cat, or the cleaner's plug.
    Guest,
    Digger,
    /// The mug on the desk.
    Coffee,
    /// A stretch of a run, from and to its points.
    Cable {
        run: usize,
        from: usize,
        to: usize,
    },
    /// What runs on a machine.
    Shelf(usize),
}

#[derive(Clone, Debug)]
pub struct Item {
    pub what: What,
    /// Where on the floor somebody is.
    sits: Pt,
    pub lo: V3,
    pub hi: V3,
}

/// A name in the room.
#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    pub node: usize,
    pub at: Pt,
}

/// A shelf in its place: the machine, its services, and where they stand.
#[derive(Clone, Debug)]
pub struct Shelf {
    pub node: usize,
    /// The middle of it, and how high it floats.
    pub mid: V3,
    pub under: [V3; 2],
    pub stacks: Vec<Stack>,
}

/// Everything there is to draw.
pub struct Scene {
    /// Ground, floors and walls. Nothing is behind them.
    pub back: Vec<Shape>,
    pub items: Vec<Item>,
    pub runs: Vec<Way>,
    pub setting: Setting,
    pub people: Vec<Person>,
    /// Devices one can point at: the node and its box on the page.
    pub spots: Vec<(usize, [f32; 4])>,
    pub shelves: Vec<Shelf>,
    /// Where the name of each unit goes on its front: low left, low right, high left.
    pub plates: Vec<(usize, [Pt; 3])>,
    /// Where names go, for people and gear.
    pub tags: Vec<Tag>,
    /// The page the whole drawing takes, without the shelves.
    pub bounds: [f32; 4],
}

/// A run with its real ends.
#[derive(Clone, Debug)]
pub struct Way {
    pub points: Vec<V3>,
    pub look: Cable,
    /// The lead it is, for pulling it, and what it is between.
    pub lead: usize,
    pub from: usize,
    pub to: usize,
}

fn boxed(points: &[V3], by: f32) -> (V3, V3) {
    points.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), p| {
        (std::array::from_fn(|i| lo[i].min(p[i] - by)), std::array::from_fn(|i| hi[i].max(p[i] + by)))
    })
}

/// What a box in the room takes on the page.
pub fn hull(lo: V3, hi: V3) -> [f32; 4] {
    let corners = (0..8).map(|i| {
        project([
            if i & 1 == 0 { lo[0] } else { hi[0] },
            if i & 2 == 0 { lo[1] } else { hi[1] },
            if i & 4 == 0 { lo[2] } else { hi[2] },
        ])
    });
    corners.fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, p| {
        [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]
    })
}

/// Rounds the corners of a run, as a cable does.
fn eased(points: &[V3], bend: f32) -> Vec<V3> {
    let mut out: Vec<V3> = Vec::new();
    for i in 0..points.len() {
        let p = points[i];
        if i == 0 || i + 1 == points.len() {
            out.push(p);
            continue;
        }
        let towards = |q: V3| -> V3 {
            let d: V3 = std::array::from_fn(|k| q[k] - p[k]);
            let long = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-3);
            let t = (bend / long).min(0.48);
            std::array::from_fn(|k| p[k] + d[k] * t)
        };
        let (a, b) = (towards(points[i - 1]), towards(points[i + 1]));
        for s in 0..=5 {
            let t = s as f32 / 5.;
            let k = [(1. - t) * (1. - t), 2. * t * (1. - t), t * t];
            out.push(std::array::from_fn(|n| k[0] * a[n] + k[1] * p[n] + k[2] * b[n]));
        }
    }
    out
}

impl Scene {
    /// Builds the drawing. `fine` adds what only shows close up.
    pub fn new(document: &Document, net: &Net, room: &Room, setting: Setting, fine: bool) -> Self {
        let owner = |id: &Id| net.of(id).and_then(|n| u16::try_from(n).ok()).unwrap_or(u16::MAX);
        let mut items: Vec<Item> = Vec::new();
        let mut spots = Vec::new();
        let mut boxes: HashMap<usize, (V3, V3)> = HashMap::new();
        let mut tags = Vec::new();
        let mut plates = Vec::new();
        let still = |items: &mut Vec<Item>, solid: Solid| {
            let (lo, hi) = (solid.lo, solid.hi);
            items.push(Item { what: What::Still(solid), sits: [0.; 2], lo, hi });
        };
        // Racks, with their real ports.
        let mut ports: HashMap<PortRef, V3> = HashMap::new();
        for (id, stand) in &setting.racks {
            let Some(index) = room.racks.iter().position(|r| r.id == *id) else { continue };
            if let Some(placed) = rack::rack(document, room, index, *stand, fine, &owner) {
                ports.extend(placed.ports);
                plates.extend(placed.plates.into_iter().filter_map(|(id, at)| Some((net.of(&id)?, at))));
                for (id, lo, hi) in placed.units {
                    if let Some(node) = net.of(&id) {
                        boxes.insert(node, (lo, [hi[0], hi[1] + 1., hi[2]]));
                        spots.push((node, hull(lo, hi)));
                    }
                }
                still(&mut items, placed.solid);
            }
        }
        // Where there is much, it is small, and nobody misses its screws.
        let detail = if setting.is_much() && !fine { Detail::Low } else { Detail::High };
        for (node, at, wide) in &setting.gear {
            let node = *node;
            let device = net.nodes.get(node).and_then(|n| document.devices.get(n.device.as_ref()?.as_str()));
            let Some(device) = device else { continue };
            let solid = if nexmap_rack::gear::is_pdu(device) {
                props::strip(*at, *wide)
            } else {
                props::device_at(look_of(device), *at, *wide, detail)
            };
            let solid = solid.owned(owner(&device.id));
            spots.push((node, hull(solid.lo, solid.hi)));
            boxes.insert(node, (solid.lo, solid.hi));
            still(&mut items, solid);
        }
        for solid in &setting.furniture {
            still(&mut items, solid.clone());
        }
        partitions(&setting, &mut items, &still);
        for (i, (who, at, figure)) in setting.people.iter().enumerate() {
            let Some(who) = net.people.get(*who) else { continue };
            let solid = person(*at, figure, 0., 0.);
            let ahead = 26.;
            let (mut lo, mut hi) = (solid.lo, solid.hi);
            match figure.facing {
                crate::people::Facing::Right => hi[0] += ahead,
                crate::people::Facing::Left => hi[1] += ahead,
                crate::people::Facing::Away => lo[1] -= ahead,
            }
            let head = project([at[0], at[1], hi[2]]);
            {
                let node = who.node;
                let above = if figure.hair == crate::people::Hair::Bun { 14. } else { 5. };
                tags.push(Tag { node, at: [head[0], head[1] - above] });
                spots.push((node, [head[0] - 24., head[1], head[0] + 24., head[1] + 120.]));
            }
            items.push(Item { what: What::Person(i), sits: [at[0], at[1]], lo, hi });
        }
        // Cords and cables, a stretch at a time, so that each passes what it passes.
        let mut runs = Vec::new();
        for run in &setting.runs {
            let mut points = run.points.clone();
            if let Some(port) = &run.port {
                let Some(at) = ports.get(port).copied() else { continue };
                // Out of the port first, then to where the way begins.
                let out = [at[0], at[1] + 7., at[2]];
                let mut whole = vec![at, out];
                if let Some(first) = points.first() {
                    // Along the front, and straight down or up at the side of the rack.
                    whole.push([first[0], out[1], at[2]]);
                    whole.push([first[0], out[1], first[2]]);
                }
                whole.append(&mut points);
                points = whole;
            }
            let points = eased(&points, if run.look == Cable::Power { 7. } else { 9. });
            let index = runs.len();
            let mut start = 0;
            while start + 1 < points.len() {
                // Straight stretches are cut too, or one long box would be before and behind.
                let mut end = start + 1;
                let first = points[start];
                while end + 1 < points.len() {
                    let next = points[end + 1];
                    if (0..3).any(|k| (next[k] - first[k]).abs() > 40.) {
                        break;
                    }
                    end += 1;
                }
                let (lo, hi) = boxed(&points[start..=end], 0.6);
                items.push(Item {
                    what: What::Cable { run: index, from: start, to: end },
                    sits: [0.; 2],
                    lo,
                    hi,
                });
                start = end;
            }
            runs.push(Way { points, look: run.look, lead: run.lead, from: run.from, to: run.to });
        }
        if let Some((_, at, long)) = setting.strip {
            let (lo, hi) = match setting.cleaner {
                Some(c) => ([c[0] - 40., c[1] - 24., 0.], [c[0] + 24., c[1] + 70., 165.]),
                None => {
                    ([at[0] - 1., at[1] + 14.2, at[2] + 0.5], [at[0] + long + 16., at[1] + 30., at[2] + 40.])
                }
            };
            items.push(Item { what: What::Guest, sits: [0.; 2], lo, hi });
        }
        let d = setting.digger;
        items.push(Item {
            what: What::Digger,
            sits: [0.; 2],
            lo: [d[0] - 170., d[1] - 42., d[2]],
            hi: [d[0] + 70., d[1] + 44., d[2] + 120.],
        });
        if let Some((_, mug, edge)) = setting.coffee {
            items.push(Item {
                what: What::Coffee,
                sits: [0.; 2],
                lo: [mug[0], mug[1] - 8., mug[2] + 0.2],
                hi: [mug[0] + 38., edge, mug[2] + 20.],
            });
        }
        let mut shelves = Vec::new();
        for (node, at, stacks) in &setting.shelves {
            let Some((lo, hi)) = boxes.get(node).copied().filter(|_| !stacks.is_empty()) else { continue };
            let (w, d) = Grid::of(stacks.len()).size();
            let shelf = Shelf { node: *node, mid: *at, under: [lo, hi], stacks: stacks.clone() };
            let corner = shelf.place();
            let i = shelves.len();
            // Whoever points at a shelf means the machine it belongs to.
            spots.push((*node, hull(corner, [corner[0] + w, corner[1] + d, corner[2] + 16.])));
            items.push(Item {
                what: What::Shelf(i),
                sits: [0.; 2],
                lo: corner,
                hi: [corner[0] + w, corner[1] + d, corner[2] + 40.],
            });
            shelves.push(shelf);
        }
        let items = sorted(items);
        let mut back = ground(&setting);
        let line = setting.line.and_then(|l| u16::try_from(l.0).ok());
        back.extend(buried(&setting, line.unwrap_or(u16::MAX), 0));
        for (node, points) in &setting.pools {
            if let Ok(node) = u16::try_from(*node) {
                // Softer towards the rim.
                let c = points.iter().fold([0.; 2], |c, p| [c[0] + p[0], c[1] + p[1]]);
                let c = c.map(|v| v / points.len().max(1) as f32);
                for k in [1., 0.82, 0.62] {
                    let ring: Vec<Pt> =
                        points.iter().map(|p| [0, 1].map(|i| c[i] + (p[i] - c[i]) * k)).collect();
                    let mut pool =
                        props::flat(&smooth(&ring), 0.2, Tone::Glow, 0.).clear(0.035).part(Part::Picture);
                    pool.owner = node;
                    back.push(pool);
                }
            }
        }
        let bounds = back.iter().map(Shape::bounds).fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |a, b| {
            [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
        });
        Self { back, items, runs, setting, people: net.people.clone(), spots, shelves, plates, tags, bounds }
    }

    /// The guest on the strip, `here` from 0, not yet, to 1.
    pub fn guest(&self, here: f32, breath: f32, tail: f32) -> Vec<Shape> {
        let Some((_, at, _)) = self.setting.strip else { return Vec::new() };
        let origin = project(at);
        const SIZE: f32 = 0.78;
        let hop = (1. - here) * (1. - here) * 40.;
        guests::cat(breath, tail)
            .into_iter()
            .map(|mut s| {
                s.points.iter_mut().for_each(|p| {
                    *p = [p[0] * SIZE + origin[0] - 25., p[1] * SIZE + origin[1] - 55. - hop];
                });
                s.opacity *= here;
                s
            })
            .collect()
    }

    /// The cleaner, and the cord from the socket that was wanted.
    pub fn cleaner(&self, at: V3, here: f32, sway: f32) -> Vec<Shape> {
        let figure = crate::people::Figure {
            facing: crate::people::Facing::Left,
            hair: crate::people::Hair::Curls,
            doing: crate::people::Doing::Pushing,
            seated: false,
            seat: 0.,
            clothes: (0.62, 0.26),
        };
        let mut shapes = guests::vacuum([at[0] - 13., at[1] + 44., at[2]]).shapes;
        shapes.splice(0..0, person(at, &figure, 0., sway).shapes);
        shapes.iter_mut().for_each(|s| s.opacity *= here);
        shapes
    }

    /// The cord of the vacuum cleaner, in the socket the strip was in. It lies along the wall,
    /// so everything else in the room is drawn over it.
    pub fn cleaner_cord(&self) -> Vec<Shape> {
        let own = |w: &&Way| w.from == 0 && Some(w.to) == self.setting.strip.map(|s| s.0);
        let (Some(at), Some(way)) = (self.setting.cleaner, self.runs.iter().find(own)) else {
            return Vec::new();
        };
        let Some(&from) = way.points.first() else { return Vec::new() };
        let cord = [
            from,
            [from[0], from[1] + 7., from[2] - 8.],
            [from[0], 14., 2.],
            [from[0] - 4., 120., 2.],
            [at[0] - 26., 190., 2.],
            [at[0] - 13., at[1] + 40., 6.],
        ];
        cable(&eased(&cord, 14.), Cable::Power, 1.)
    }

    pub fn digger(&self, here: f32) -> Solid {
        let d = self.setting.digger;
        guests::digger(d, here)
    }

    /// A run whose far end is out: it hangs from where it is still in. `slack` goes from 0
    /// to 1 as it falls, and `swing` from -1 to 1.
    pub fn hanging(&self, run: usize, slack: f32, swing: f32) -> Hanging {
        let none = Hanging { first: 0, shapes: Vec::new() };
        let Some(way) = self.runs.get(run) else { return none };
        // A cord comes out of its socket. A cable stays in the rack and comes out over there.
        let cord = way.look == Cable::Power;
        let points: Vec<V3> =
            if cord { way.points.iter().rev().copied().collect() } else { way.points.clone() };
        let long: f32 =
            points.windows(2).map(|p| (0..3).map(|k| (p[1][k] - p[0][k]).powi(2)).sum::<f32>().sqrt()).sum();
        // As far as it is held: up to where it first goes down, or up from the floor.
        let keep = points
            .windows(2)
            .position(
                |p| if cord { p[1][2] - p[0][2] > 1.5 && p[0][2] < 12. } else { p[0][2] - p[1][2] > 1. },
            )
            .unwrap_or(points.len() / 2)
            .max(1);
        let mut line: Vec<V3> = points.get(..=keep).unwrap_or(&points).to_vec();
        let Some(&from) = line.last() else { return none };
        let held: f32 =
            line.windows(2).map(|p| (0..3).map(|k| (p[1][k] - p[0][k]).powi(2)).sum::<f32>().sqrt()).sum();
        let rest = (long - held).clamp(20., 96.);
        if from[2] > 24. {
            // It falls free, and turns up a little at the end, as a cable that was coiled does.
            let drop = (from[2] - 10.).min(rest) * (0.35 + 0.65 * slack);
            for i in 1..=14 {
                let t = i as f32 / 14.;
                let sway = swing * 9. * t * t;
                let curl = (t * 3.).sin() * 5. * slack;
                line.push([from[0] + sway + curl, from[1] + 2. + t * 5., from[2] - drop * t]);
            }
        } else {
            for i in 1..=12 {
                let t = i as f32 / 12.;
                line.push([
                    from[0] + t * 20. * slack,
                    from[1] + (t * 4.2).sin() * 12. + t * 14. * slack,
                    from[2].max(1.5),
                ]);
            }
        }
        let flat = through(&line.iter().map(|p| project(*p)).collect::<Vec<_>>());
        let wide = if cord { 3.6 } else { 2.8 };
        let mut shapes =
            vec![Shape::new(crate::page::limb(&flat, |_| wide), Tone::Cloth).shade(0.8).edge(Edge::Hair)];
        // The plug, still pointing the way it went in.
        if let [.., before, end] = line.as_slice() {
            let (a, b) = (project(*before), project(*end));
            let turn = (b[1] - a[1]).atan2(b[0] - a[0]);
            let put = |x: f32, y: f32| {
                [b[0] + x * turn.cos() - y * turn.sin(), b[1] + x * turn.sin() + y * turn.cos()]
            };
            let body = |points: &[Pt]| points.iter().map(|p| put(p[0], p[1])).collect::<Vec<_>>();
            if cord {
                shapes.push(
                    Shape::new(stroke(&[put(9., -2.4), put(14.5, -2.4)], |_| 1.5), Tone::Skin).shade(0.9),
                );
                shapes.push(
                    Shape::new(stroke(&[put(9., 2.4), put(14.5, 2.4)], |_| 1.5), Tone::Skin).shade(0.9),
                );
                let grip = [
                    [-3., -2.],
                    [2., -5.2],
                    [8.5, -5.8],
                    [10., -4.],
                    [10., 4.],
                    [8.5, 5.8],
                    [2., 5.2],
                    [-3., 2.],
                ];
                shapes.push(Shape::new(smooth(&body(&grip)), Tone::Cloth).shade(0.9).edge(Edge::Hair));
            } else {
                shapes.push(
                    Shape::new(body(&[[-1., -2.6], [9., -2.6], [9., 2.6], [-1., 2.6]]), Tone::Skin)
                        .shade(0.75)
                        .edge(Edge::Hair),
                );
                shapes.push(
                    Shape::new(body(&[[1., -2.6], [7., -4.2], [6., -2.6]]), Tone::Skin)
                        .shade(0.4)
                        .edge(Edge::Fine),
                );
            }
        }
        // Where its first stretch is in the order, from the end that still holds.
        let first = if cord {
            let last = self.items.iter().filter_map(|i| match i.what {
                What::Cable { run: r, from, .. } if r == run => Some(from),
                _ => None,
            });
            last.max().unwrap_or(0)
        } else {
            0
        };
        Hanging { first, shapes }
    }
}

/// A cable that hangs, and the stretch of it that keeps its place in the order.
pub struct Hanging {
    pub first: usize,
    pub shapes: Vec<Shape>,
}

impl Shelf {
    /// Its corner.
    pub fn place(&self) -> V3 {
        let (w, d) = Grid::of(self.stacks.len()).size();
        [self.mid[0] - w / 2., self.mid[1] - d / 2., self.mid[2]]
    }
}

pub fn look_of(device: &nexmap_model::Device) -> Look {
    let kind = Kind::from_slug(device.device_type.as_str()).unwrap_or(Kind::Generic);
    Look::named(kind, device.drawn_look())
}

/// The low walls between rooms, and the ends of the far ones.
fn partitions(setting: &Setting, items: &mut Vec<Item>, still: &dyn Fn(&mut Vec<Item>, Solid)) {
    let wall = |lo: V3, hi: V3| {
        let mut wall = props::slab(lo, hi, Tone::Wall);
        if let Some(top) = wall.shapes.last_mut() {
            (top.tone, top.shade) = (Tone::Cut, 0.);
        }
        wall
    };
    let half = THICK / 2.;
    for room in &setting.rooms {
        let ([x, y], [x1, y1]) = (room.lo, room.hi);
        let behind = y > 0.;
        if x > 0. {
            // From the far wall it steps down, so that the next room stays in sight.
            if !behind {
                still(items, wall([x - half, 0., 0.], [x + half, 5., WALL]));
            }
            let from = if behind { y + half } else { 5. };
            still(items, wall([x - half, from, 0.], [x + half, y1, STUB]));
        }
        // To the corridor it is low, with glass on it, and open at the end.
        if behind && !room.name.is_empty() {
            let end = x1 - DOOR;
            still(items, wall([x, y - half, 0.], [end, y + half - 0.5, STUB]));
            let pane = [[x, y, STUB], [end, y, STUB], [end, y, GLASS], [x, y, GLASS]].map(project).to_vec();
            let shapes = vec![
                Shape::new(pane.clone(), Tone::Page).clear(0.16),
                Shape::new(pane, Tone::Ink).hollow().edge(Edge::Fine).clear(0.55),
            ];
            still(items, Solid { shapes, lo: [x, y - 0.4, STUB], hi: [end, y, GLASS] });
        }
    }
}

/// The ground with what lies in it, the floors and the far walls.
fn ground(setting: &Setting) -> Vec<Shape> {
    let ([hx, hy], [gx, gy]) = (setting.house, setting.ground);
    let low = -STEP;
    let mut out = Vec::new();
    let at = |x: f32, y: f32, z: f32| project([x, y, z]);
    let side = |a: [f32; 3], b: [f32; 3]| {
        vec![project(a), project([b[0], b[1], a[2]]), project(b), project([a[0], a[1], b[2]])]
    };
    let edge = -THICK;
    // The cut faces of the ground, with its layers.
    let front = |z0: f32, z1: f32| side([edge, gy, z0], [gx, gy, z1]);
    let right = |z0: f32, z1: f32| side([gx, gy, z0], [gx, edge, z1]);
    let layers = [(low - 7., low, 0.95), (low - 24., low - 7., 0.62), (-DEEP, low - 24., 0.36)];
    for (z0, z1, light) in layers {
        out.push(Shape::new(front(z0, z1), Tone::Earth).shade(light));
        out.push(Shape::new(right(z0, z1), Tone::Earth).shade(light - 0.3));
    }
    for i in 0..46 {
        // Stones, scattered but always the same.
        let k = (i * 617 + 131) % 1000;
        let (x, z) = (edge + (gx - edge) * k as f32 / 1000., -30. - ((i * 29) % 44) as f32);
        let r = 1.4 + (i % 4) as f32 * 0.8;
        if (z + DUCT).abs() > 8. {
            let ring: Vec<Pt> = (0..7)
                .map(|n| {
                    let a = n as f32 * 0.9;
                    at(x + a.cos() * r * 1.5, gy, z + a.sin() * r)
                })
                .collect();
            out.push(Shape::new(smooth(&ring), Tone::Earth).shade(0.82));
        }
    }
    for (z0, z1) in [(low - 7., low - 7.), (low - 24., low - 24.)] {
        out.push(
            Shape::new(vec![at(edge, gy, z0), at(gx, gy, z1), at(gx, edge, z1), at(gx, gy, z1)], Tone::Earth)
                .hollow()
                .edge(Edge::Faint),
        );
    }
    // The top: garden, kerb, road.
    let pane = |x0: f32, y0: f32, x1: f32, y1: f32, z: f32| {
        vec![at(x0, y0, z), at(x1, y0, z), at(x1, y1, z), at(x0, y1, z)]
    };
    let road = gy - 104.;
    out.push(Shape::new(pane(edge, edge, gx, road - 34., low), Tone::Grass).shade(0.6));
    out.push(Shape::new(pane(edge, road - 34., gx, road, low), Tone::Floor).shade(0.35).edge(Edge::Faint));
    let mut x = edge + 40.;
    while x < gx {
        out.push(
            Shape::new(stroke(&[at(x, road - 33., low), at(x, road - 1., low)], |_| 0.7), Tone::Floor)
                .shade(0.05),
        );
        x += 40.;
    }
    out.push(Shape::new(pane(edge, road, gx, gy, low), Tone::Road).shade(0.55).edge(Edge::Faint));
    out.push(Shape::new(pane(edge, road, gx, road + 5., low), Tone::Floor).shade(0.8).edge(Edge::Fine));
    let mut x = edge + 20.;
    while x < gx - 30. {
        out.push(Shape::new(pane(x, road + 54., x + 34., road + 58., low), Tone::Floor).shade(1.));
        x += 78.;
    }
    for face in [front(-DEEP, low), right(-DEEP, low)] {
        out.push(Shape::new(face, Tone::Earth).hollow().edge(Edge::Fine));
    }
    // The plinth and the floors.
    let base =
        [side([edge, hy, low], [hx + THICK, hy, 0.]), side([hx + THICK, hy, low], [hx + THICK, edge, 0.])];
    for (face, light) in base.into_iter().zip([0.5, 0.15]) {
        out.push(Shape::new(face, Tone::Wall).shade(light).edge(Edge::Fine));
    }
    for room in &setting.rooms {
        out.push(
            Shape::new(pane(room.lo[0], room.lo[1], room.hi[0], room.hi[1], 0.), Tone::Floor)
                .shade(0.78)
                .edge(Edge::Faint),
        );
        let mut y = room.lo[1] + 24.;
        while y < room.hi[1] {
            let line = [at(room.lo[0], y, 0.), at(room.hi[0], y, 0.)];
            out.push(Shape::new(stroke(&line, |_| 0.55), Tone::Floor).shade(0.52));
            y += 24.;
        }
    }
    // The far walls, cut along the top.
    out.push(Shape::new(side([0., 0., 0.], [hx, 0., WALL]), Tone::Wall).shade(0.62).edge(Edge::Fine));
    out.push(Shape::new(side([0., hy, 0.], [0., 0., WALL]), Tone::Wall).shade(0.3).edge(Edge::Fine));
    let rim = vec![
        at(edge, hy, WALL),
        at(0., hy, WALL),
        at(0., 0., WALL),
        at(hx, 0., WALL),
        at(hx, edge, WALL),
        at(edge, edge, WALL),
    ];
    out.push(Shape::new(rim, Tone::Cut).edge(Edge::Fine));
    out.push(Shape::new(side([edge, hy, 0.], [0., hy, WALL]), Tone::Cut).edge(Edge::Fine));
    out.push(Shape::new(side([hx, 0., 0.], [hx, edge, WALL]), Tone::Cut).edge(Edge::Fine));
    // The skirting.
    out.push(Shape::new(side([0., 0., 0.], [hx, 0., 8.]), Tone::Wall).shade(0.86).edge(Edge::Faint));
    out.push(Shape::new(side([0., hy, 0.], [0., 0., 8.]), Tone::Wall).shade(0.5).edge(Edge::Faint));
    out.extend(setting.hung.iter().cloned());
    out
}

/// What lies in the ground: the line and the power from the street. They follow the cut
/// face to `turn`, and go on unseen to the house, drawn as hidden lines are.
pub fn buried(setting: &Setting, line: u16, mains: u16) -> Vec<Shape> {
    let gy = setting.ground[1];
    let mut out = Vec::new();
    let low = -STEP + 0.1;
    let both = [(-DUCT, line, 2.2, setting.entry.0), (-DUCT - 17., mains, 3.4, setting.entry.1)];
    // Without a line there is only the power.
    for (z, owner, wide, end) in both.into_iter().skip(usize::from(setting.line.is_none())) {
        let at = |x: f32, dz: f32| project([x, gy, z + dz]);
        let (a, b) = (-THICK, end[0]);
        let pipe = |half: f32| vec![at(a, -half), at(b, -half), at(b, half), at(a, half)];
        out.push(Shape::new(pipe(wide + 2.2), Tone::Floor).shade(0.9).edge(Edge::Fine));
        out.push(Shape::new(pipe(wide + 0.6), Tone::Page));
        let mut core = Shape::new(pipe(wide * 0.5), Tone::Live);
        core.owner = owner;
        out.push(core);
        let ring = nexmap_art::solid::ring([b, z], wide + 2.2, 20);
        out.push(
            Shape::new(ring.iter().map(|p| project([p[0], gy, p[1]])).collect(), Tone::Floor)
                .shade(0.9)
                .edge(Edge::Fine),
        );
        let mut core = Shape::new(
            nexmap_art::solid::ring([b, z], wide * 0.8, 16)
                .iter()
                .map(|p| project([p[0], gy, p[1]]))
                .collect(),
            Tone::Live,
        );
        core.owner = owner;
        out.push(core);
        // Up on the ground, and dashed from there.
        let mut dash = |from: V3, to: V3| {
            let long = (0..3).map(|k| (to[k] - from[k]).powi(2)).sum::<f32>().sqrt();
            let mut d = 0.;
            while d < long {
                let part = |t: f32| -> V3 {
                    std::array::from_fn(|k| from[k] + (to[k] - from[k]) * (t / long).min(1.))
                };
                let mut s =
                    Shape::new(stroke(&[project(part(d)), project(part(d + 6.))], |_| 1.5), Tone::Live)
                        .clear(0.8);
                s.owner = owner;
                out.push(s);
                d += 12.;
            }
        };
        dash([b, gy, z + wide + 5.], [b, gy, low]);
        dash([b, gy, low], [b, setting.house[1], low]);
        dash([b, setting.house[1], 0.1], [end[0], end[1], 0.1]);
    }
    out
}

/// The hole in the road, `dug` from 0 to 1, with the line torn in it.
pub fn trench(setting: &Setting, dug: f32) -> Vec<Shape> {
    if dug <= 0.01 {
        return Vec::new();
    }
    let ((a, b), gy) = (setting.trench, setting.ground[1]);
    let (top, floor, back) = (-STEP, -STEP - (DUCT + 14. - STEP) * dug, gy - 96.);
    let at = |x: f32, y: f32, z: f32| project([x, y, z]);
    let earth = |points: Vec<Pt>, light: f32| Shape::new(points, Tone::Earth).shade(light);
    // The road on the right hides what is under it.
    let d = (top - floor).min(b - a);
    let mut out = vec![
        earth(
            vec![
                at(a, gy, floor),
                at(b, gy, floor),
                at(b, gy, top),
                at(b, back, top),
                at(a, back, top),
                at(a, gy, top),
            ],
            0.,
        ),
        earth(vec![at(a, back, floor), at(b - d, back, floor), at(b, back, top), at(a, back, top)], 0.22)
            .edge(Edge::Fine),
        earth(vec![at(a, gy, floor), at(a, back, floor), at(a, back, top), at(a, gy, top)], 0.05)
            .edge(Edge::Fine),
        earth(
            vec![
                at(a, gy, floor),
                at(b, gy, floor),
                at(b, gy - d, floor),
                at(b - d, gy - d, floor),
                at(b - d, back, floor),
                at(a, back, floor),
            ],
            0.5,
        )
        .edge(Edge::Fine),
    ];
    // The rim, a little broken.
    let rim = [
        [a - 3., back - 2.],
        [a + 22., back - 5.],
        [a + 48., back - 1.5],
        [b - 24., back - 5.],
        [b + 4., back - 2.],
        [b + 1.5, back + 24.],
        [b + 4.5, gy - 16.],
        [b + 1., gy],
        [b, gy],
        [b, back],
        [a, back],
        [a, gy],
        [a - 2., gy],
        [a - 4., gy - 20.],
        [a - 1.5, back + 20.],
    ];
    out.push(props::flat(&rim, top, Tone::Earth, 0.9).edge(Edge::Fine));
    if dug > 0.8 {
        // The two ends of the line, bent the way the bucket went.
        for (x, way) in [(a, 1.), (b, -1.)] {
            let points = [
                at(x, gy - 8., -DUCT),
                at(x + way * 12., gy - 9., -DUCT + 1.),
                at(x + way * 20., gy - 12., -DUCT + 7.),
                at(x + way * 24., gy - 14., -DUCT + 15.),
            ];
            let line = through(&points);
            let (tip, before) = (line[line.len() - 1], line[line.len() - 4]);
            let turn = (tip[1] - before[1]).atan2(tip[0] - before[0]);
            // The fibres come first, so that they come out of their jacket.
            for (spread, long) in [(-0.62, 9.), (-0.26, 12.), (0.06, 10.5), (0.4, 11.5), (0.72, 8.)] {
                let on = |t: f32| {
                    [
                        tip[0] + (turn + spread * t).cos() * long * t,
                        tip[1] + (turn + spread * t).sin() * long * t,
                    ]
                };
                out.push(Shape::new(stroke(&[on(0.), on(0.5), on(1.)], |_| 0.9), Tone::Muted));
                out.push(Shape::new(nexmap_art::solid::ring(on(1.), 0.8, 9), Tone::Bad));
            }
            out.push(Shape::new(stroke(&line, |_| 6.4), Tone::Hair).shade(0.75).edge(Edge::Hair));
            let light: Vec<Pt> = line.iter().map(|p| [p[0] - 0.8, p[1] - 1.]).collect();
            out.push(Shape::new(stroke(&light, |_| 1.1), Tone::Muted).clear(0.5));
        }
    }
    // What came out of it lies beside.
    let heap = |x: f32, y: f32, r: f32, h: f32, light: f32| {
        let c = at(x, y, top);
        let points = [
            [-r, 1.],
            [-r * 0.62, -h * 0.55],
            [-r * 0.1, -h],
            [r * 0.4, -h * 0.72],
            [r, 2.],
            [r * 0.3, r * 0.34],
            [-r * 0.5, r * 0.3],
        ];
        Shape::new(smooth(&points.map(|p: Pt| [c[0] + p[0] * dug, c[1] + p[1] * dug])), Tone::Earth)
            .shade(light)
            .edge(Edge::Fine)
    };
    out.push(heap(a - 34., back + 14., 30., 24., 0.55));
    out.push(heap(a - 48., back + 34., 20., 13., 0.75));
    out
}

/// Far to near. Exact for boxes that do not cut into each other.
fn sorted(items: Vec<Item>) -> Vec<Item> {
    const TOUCH: f32 = 1e-3;
    let n = items.len();
    let overlaps = |a: &Item, b: &Item| {
        [(0, 1), (0, 2), (1, 2)].iter().all(|&(i, j)| {
            a.lo[i] - a.hi[j] < b.hi[i] - b.lo[j] - TOUCH && b.lo[i] - b.hi[j] < a.hi[i] - a.lo[j] - TOUCH
        })
    };
    let behind = |a: &Item, b: &Item| (0..3).any(|i| a.hi[i] <= b.lo[i] + TOUCH);
    // How sure it is, by how far apart they are: a box that stands clear settles it.
    let mut after: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut waits = vec![0usize; n];
    for i in 0..n {
        for j in i + 1..n {
            let (a, b) = (&items[i], &items[j]);
            if !overlaps(a, b) {
                continue;
            }
            let near = |x: &Item| x.hi[0] + x.hi[1] + x.hi[2] + x.lo[0] + x.lo[1] + x.lo[2];
            // Whoever sits on something is in front of it, though the boxes meet.
            let holds = |seat: &Item, who: &Item| {
                matches!((&seat.what, &who.what), (What::Still(_), What::Person(_)))
                    && (0..2).all(|i| {
                        // A person reaches forward, so the middle is that of the narrower side.
                        let at = if i == 0 { who.sits[0] } else { who.sits[1] };
                        seat.lo[i] < at && at < seat.hi[i]
                    })
            };
            let first = match (behind(a, b), behind(b, a)) {
                _ if holds(a, b) => true,
                _ if holds(b, a) => false,
                (true, false) => true,
                (false, true) => false,
                _ => near(a) <= near(b),
            };
            let (first, second) = if first { (i, j) } else { (j, i) };
            after[first].push(second);
            waits[second] += 1;
        }
    }
    let mut order = Vec::with_capacity(n);
    let mut done = vec![false; n];
    while order.len() < n {
        let ready = (0..n).find(|i| !done[*i] && waits[*i] == 0);
        // A ring cannot be sorted, so the farthest goes first.
        let Some(next) = ready.or_else(|| {
            let far = |i: &usize| items[*i].lo.iter().sum::<f32>();
            (0..n).filter(|i| !done[*i]).min_by(|a, b| far(a).total_cmp(&far(b)))
        }) else {
            break;
        };
        done[next] = true;
        for other in std::mem::take(&mut after[next]) {
            waits[other] = waits[other].saturating_sub(1);
        }
        order.push(next);
    }
    let mut slots: Vec<Option<Item>> = items.into_iter().map(Some).collect();
    order.into_iter().filter_map(|i| slots[i].take()).collect()
}

/// A stretch of cable as it is seen from the door.
pub fn cable(points: &[V3], look: Cable, live: f32) -> Vec<Shape> {
    cable_at(points, look, live, 1.)
}

/// A stretch of cable as shapes: a dark edge and its own colour, a little light on top. From
/// the door it is drawn thicker than it is, or nobody would see it. `near` is how much larger
/// than that it is now shown, and the closer, the more it has its real thickness.
pub fn cable_at(points: &[V3], look: Cable, live: f32, near: f32) -> Vec<Shape> {
    let line: Vec<Pt> = points.iter().map(|p| project(*p)).collect();
    let line = if line.len() == 2 { line } else { through(&line) };
    let wide = match look {
        Cable::Power => 3.4,
        Cable::Copper => 2.,
        Cable::Fibre => 2.,
    };
    let real = if look == Cable::Power { 1.5 } else { 0.62 };
    let close = ((near - 1.4) / 2.2).clamp(0., 1.);
    let wide = wide + (real - wide) * close;
    let rim = 0.9 - 0.62 * close;
    let mut out = vec![Shape::new(ribbon(&line, |_| wide + rim), Tone::Page).clear(0.6)];
    // Flat ends, so that stretches meet without a seam.
    out.push(Shape::new(ribbon(&line, |_| wide), Tone::Cloth).shade(0.55));
    if live > 0.01 {
        let tone = match look {
            Cable::Copper => Tone::Muted,
            _ => Tone::Live,
        };
        out.push(Shape::new(stroke(&line, |_| wide * 0.72), tone).clear(live));
    }
    if close > 0.5 {
        // Round, now that one can see it: light along its upper side.
        let up: Vec<Pt> = line.iter().map(|p| [p[0] - wide * 0.12, p[1] - wide * 0.2]).collect();
        out.push(Shape::new(ribbon(&up, |_| wide * 0.18), Tone::Page).clear(0.));
        out.push(Shape::new(ribbon(&up, |_| wide * 0.18), Tone::Own([255; 3])).clear(0.4 * live));
    }
    out
}

/// Part of a screen, for light that falls from it.
pub fn pool(points: &[Pt], strength: f32, owner: u16) -> Shape {
    let mut shape = props::flat(points, 0.2, Tone::Glow, 0.).clear(strength).part(Part::Picture);
    shape.owner = owner;
    shape
}

#[cfg(test)]
mod tests {
    use nexmap_model::{Device, DeviceType, Id, Mount};

    use super::look_of;

    /// Files keep a strip on the rail of a rack as a UPS, and many say nothing of its look.
    #[test]
    fn a_strip_on_a_rail_has_the_picture_of_a_strip() {
        let ups = |mount, look: Option<&str>| {
            let mut own = Device::new(DeviceType::Ups, 0., 0., Id::from("layer"));
            (own.mount, own.look) = (mount, look.map(Into::into));
            look_of(&own)
        };
        let strip = ups(None, Some("strip"));
        assert_eq!(ups(Some(Mount::Rail), None), strip);
        assert_ne!(ups(None, None), strip);
        assert_eq!(ups(Some(Mount::Rail), Some("transfer")), ups(None, Some("transfer")));
    }
}
