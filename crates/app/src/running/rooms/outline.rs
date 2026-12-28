//! What is under a point of the rooms: whatever is drawn there last, by its own outline.

use std::rc::Rc;

use nexmap_art::{Pt, solid::project};
use nexmap_running::{
    page::{NOBODY, Shape, Tone},
    people::person,
    scene::{Scene, What, cable_at},
    services::{Models, Piece, shelf},
};

/// Below this size what runs on a machine is drawn plainly.
pub const PLAIN: f32 = 0.75;
/// What is clearer than this is looked through.
const CLEAR: f32 = 0.5;

/// What something belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Under {
    Node(usize),
    Lead(usize),
    /// A wall or a table: nothing that has a name.
    Other,
}

/// The outlines of a scene as it is drawn at this size.
pub struct Outlines {
    pub scene: Rc<Scene>,
    pub plain: bool,
    /// By the items of the scene: what only the drawing makes, and a box round all of it.
    made: Vec<Vec<Shape>>,
    boxes: Vec<[f32; 4]>,
}

/// A cable that was pulled hangs somewhere else than it ran: its lead, and what is drawn of it.
pub struct Loose {
    pub lead: usize,
    pub shapes: Vec<Shape>,
}

fn contains(shape: &Shape, p: Pt) -> bool {
    let mut turns = 0;
    let points = &shape.points;
    for (i, a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        let side = (b[0] - a[0]) * (p[1] - a[1]) - (p[0] - a[0]) * (b[1] - a[1]);
        if a[1] <= p[1] {
            turns += i32::from(b[1] > p[1] && side > 0.);
        } else {
            turns -= i32::from(b[1] <= p[1] && side < 0.);
        }
    }
    turns != 0
}

/// Whether one does not see through it.
fn covers(shape: &Shape, p: Pt) -> bool {
    shape.fill && shape.opacity >= CLEAR && contains(shape, p)
}

fn around(shapes: &[Shape]) -> [f32; 4] {
    shapes.iter().map(Shape::bounds).fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |a, b| {
        [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
    })
}

fn is_in(b: &[f32; 4], p: Pt) -> bool {
    p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3]
}

impl Outlines {
    pub fn new(scene: &Rc<Scene>, plain: bool) -> Self {
        let mut models = Models::default();
        let made: Vec<Vec<Shape>> = scene
            .items
            .iter()
            .map(|item| match &item.what {
                What::Person(who) => match scene.setting.people.get(*who) {
                    Some((_, at, figure)) => person(*at, figure, 0., 0.).shapes,
                    None => Vec::new(),
                },
                What::Shelf(index) => match scene.shelves.get(*index) {
                    Some(own) => {
                        let node = own.node as u16;
                        let pieces: Vec<Piece> = own
                            .stacks
                            .iter()
                            .map(|s| Piece { look: s.look, level: 1., owner: node })
                            .collect();
                        let mut shapes =
                            shelf(&mut models, own.place(), own.under, &pieces, (node, 1.), plain);
                        // The dotted lines down to its machine only cross what is there.
                        shapes.retain(|s| s.tone != Tone::Muted);
                        shapes
                    }
                    None => Vec::new(),
                },
                _ => Vec::new(),
            })
            .collect();
        let boxes = scene
            .items
            .iter()
            .zip(&made)
            .map(|(item, made)| match &item.what {
                What::Still(solid) => around(&solid.shapes),
                What::Cable { run, from, to } => {
                    let points = scene.runs.get(*run).and_then(|w| w.points.get(*from..=*to));
                    let mut line = Shape::new(Vec::new(), Tone::Ink);
                    line.points = points.unwrap_or_default().iter().map(|p| project(*p)).collect();
                    let b = line.bounds();
                    [b[0] - 6., b[1] - 6., b[2] + 6., b[3] + 6.]
                }
                _ => around(made),
            })
            .collect();
        Self { scene: scene.clone(), plain, made, boxes }
    }

    /// What is drawn at a point, by what is in front.
    pub fn at(&self, p: Pt, scale: f32, loose: Option<&Loose>) -> Option<Under> {
        // It hangs in front of the wall that its cable ran along.
        if let Some(loose) = loose.filter(|l| l.shapes.iter().any(|s| contains(s, p))) {
            return Some(Under::Lead(loose.lead));
        }
        let places = (0..self.scene.items.len()).rev().filter(|i| is_in(&self.boxes[*i], p));
        places.into_iter().find_map(|i| match &self.scene.items[i].what {
            What::Still(solid) => {
                // The thin cords in a rack belong to no one thing, so one means what they cross.
                let is_cord = |s: &Shape| s.owner == NOBODY && matches!(s.tone, Tone::Own(_));
                let top = solid.shapes.iter().rev().find(|s| !is_cord(s) && covers(s, p))?;
                Some(if top.owner == NOBODY { Under::Other } else { Under::Node(usize::from(top.owner)) })
            }
            What::Person(who) => {
                let own = self.scene.people.get(self.scene.setting.people.get(*who)?.0)?;
                self.made[i].iter().any(|s| covers(s, p)).then_some(Under::Node(own.node))
            }
            What::Shelf(index) => {
                let own = self.scene.shelves.get(*index)?;
                self.made[i].iter().any(|s| covers(s, p)).then_some(Under::Node(own.node))
            }
            What::Cable { run, from, to } => {
                let way = self.scene.runs.get(*run)?;
                if loose.is_some_and(|l| l.lead == way.lead) {
                    return None;
                }
                let drawn = cable_at(way.points.get(*from..=*to)?, way.look, 1., scale);
                drawn.iter().any(|s| contains(s, p)).then_some(Under::Lead(way.lead))
            }
            What::Guest | What::Digger | What::Coffee => None,
        })
    }

    /// What is meant at a point: what is drawn there, or else a cable that is seen close by, as
    /// nobody hits a line that thin.
    pub fn meant(&self, p: Pt, scale: f32, near: f32, loose: Option<&Loose>) -> Option<Under> {
        let here = self.at(p, scale, loose);
        if !matches!(here, None | Some(Under::Other)) {
            return here;
        }
        let mut close: Vec<(f32, usize, Pt)> = Vec::new();
        for (i, item) in self.scene.items.iter().enumerate() {
            let What::Cable { run, from, to } = &item.what else { continue };
            let b = self.boxes[i];
            if !is_in(&[b[0] - near, b[1] - near, b[2] + near, b[3] + near], p) {
                continue;
            }
            let Some(way) = self.scene.runs.get(*run) else { continue };
            for pair in way.points.get(*from..=*to).unwrap_or_default().windows(2) {
                let (a, b) = (project(pair[0]), project(pair[1]));
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let t = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy).max(1e-4);
                let on = [a[0] + dx * t.clamp(0., 1.), a[1] + dy * t.clamp(0., 1.)];
                let far = (p[0] - on[0]).hypot(p[1] - on[1]);
                if far < near {
                    close.push((far, way.lead, on));
                }
            }
        }
        close.sort_by(|a, b| a.0.total_cmp(&b.0));
        let seen = close.into_iter().map(|(_, lead, on)| (Under::Lead(lead), on));
        seen.into_iter().find(|(lead, on)| self.at(*on, scale, loose) == Some(*lead)).map(|s| s.0).or(here)
    }

    /// The outlines round a machine and round what runs on it, `by` clear of them.
    pub fn round(&self, node: usize, by: f32) -> Vec<Vec<Pt>> {
        let of = |i: usize| -> Vec<Pt> {
            let own = |s: &&Shape| s.fill && s.opacity >= CLEAR;
            match &self.scene.items[i].what {
                What::Still(solid) => {
                    let shapes = solid.shapes.iter().filter(own).filter(|s| usize::from(s.owner) == node);
                    shapes.flat_map(|s| s.points.iter().copied()).collect()
                }
                What::Shelf(index) if self.scene.shelves.get(*index).is_some_and(|s| s.node == node) => {
                    self.made[i].iter().filter(own).flat_map(|s| s.points.iter().copied()).collect()
                }
                _ => Vec::new(),
            }
        };
        let all = (0..self.scene.items.len()).map(of).filter(|points| points.len() > 2);
        all.map(|points| hull(&points, by)).collect()
    }
}

/// The tightest line round points, so far from them, that has no dents.
fn hull(points: &[Pt], by: f32) -> Vec<Pt> {
    let slant = by * std::f32::consts::FRAC_1_SQRT_2;
    let sides = [
        [by, 0.],
        [slant, slant],
        [0., by],
        [-slant, slant],
        [-by, 0.],
        [-slant, -slant],
        [0., -by],
        [slant, -slant],
    ];
    let mut all: Vec<Pt> =
        points.iter().flat_map(|p| sides.map(|side| [p[0] + side[0], p[1] + side[1]])).collect();
    all.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    let turn = |o: Pt, a: Pt, b: Pt| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let half = |points: &mut dyn Iterator<Item = Pt>| {
        let mut out: Vec<Pt> = Vec::new();
        for p in points {
            while out.len() > 1 && turn(out[out.len() - 2], out[out.len() - 1], p) <= 0. {
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        out
    };
    let mut out = half(&mut all.iter().copied());
    out.extend(half(&mut all.iter().rev().copied()));
    out
}
