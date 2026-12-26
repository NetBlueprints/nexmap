//! A small solid modeller. It turns boxes, prisms, tubes and balls into flat
//! polygons in an isometric view, sorted so that painting them in order is right.
//!
//! Model space: x runs right and towards the viewer, y runs left and towards the
//! viewer, z is up. A device's front faces +y, which is the lower left on screen.

use crate::model::{Detail, Led, LedKind, Line, Material, Model, Poly, VIEW};
use crate::path::{Pt, bounds, lerp};
use std::f32::consts::{PI, TAU};

/// A point or a direction.
pub type V3 = [f32; 3];

const COS30: f32 = 0.866_025_4;
/// How much longer a radius looks on screen than a unit along x, y or z.
const ROUND: f32 = 1.224_745;
/// Space left around the drawing.
const MARGIN: f32 = 4.;

/// Where a point is on the page.
pub fn project(p: V3) -> Pt {
    [(p[0] - p[1]) * COS30, (p[0] + p[1]) * 0.5 - p[2]]
}

/// How a solid is coloured.
#[derive(Clone, Copy)]
pub enum Skin {
    /// Top, front and side each take their own body material.
    Body,
    /// One material all over, shaded by the direction of each face.
    Of(Material),
}

/// A flat face to draw on: an origin and two directions in model space.
#[derive(Clone, Copy)]
pub struct Face {
    pub o: V3,
    pub u: V3,
    pub v: V3,
}

impl Face {
    pub fn at(&self, p: Pt) -> V3 {
        std::array::from_fn(|i| self.o[i] + self.u[i] * p[0] + self.v[i] * p[1])
    }
}

/// The three visible faces of a box, each measured from its lower left corner.
#[derive(Clone, Copy)]
pub struct Block {
    pub front: Face,
    pub side: Face,
    pub top: Face,
}

/// The way something is drawn out.
#[derive(Clone, Copy)]
pub enum Axis {
    X,
    Y,
    Z,
}

struct Part {
    lo: V3,
    hi: V3,
    polys: Vec<(Poly, Option<(usize, LedKind)>)>,
}

/// Builds one drawing out of solids.
pub struct Builder {
    pub detail: Detail,
    parts: Vec<Part>,
    grouped: bool,
    /// Leaves the near end off extrusions.
    wall_only: bool,
}

/// Brightness of a face pointing along a unit direction, 0 to 1.
fn light(n: V3) -> f32 {
    let x = if n[0] > 0. { 0.2 } else { 0.85 };
    let y = if n[1] > 0. { 0.62 } else { 0.3 };
    n[2] * n[2] + n[1] * n[1] * y + n[0] * n[0] * x
}

fn unit(v: V3) -> V3 {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    v.map(|c| c / len)
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn facing(n: V3) -> f32 {
    n[0] + n[1] + n[2]
}

fn dress(skin: Skin, n: V3) -> (Material, f32) {
    match skin {
        Skin::Of(m) => (m, light(n) - 0.62),
        Skin::Body => {
            let (m, base) = if n[2] >= n[1].abs() && n[2] >= n[0].abs() {
                (Material::BodyTop, 1.)
            } else if n[1] >= n[0] - 0.01 {
                (Material::Body, 0.62)
            } else {
                (Material::BodySide, 0.2)
            };
            (m, light(n) - base)
        }
    }
}

/// A closed profile about the origin, pushed out by `by`.
fn grow(profile: &[Pt], by: f32) -> Vec<Pt> {
    profile
        .iter()
        .map(|p| {
            let k = 1. + by / p[0].hypot(p[1]).max(1e-3);
            [p[0] * k, p[1] * k]
        })
        .collect()
}

/// Points of a circle, counter-clockwise.
pub fn ring(c: Pt, r: f32, n: usize) -> Vec<Pt> {
    arc(c, r, 0., TAU * (n - 1) as f32 / n as f32, n)
}

/// `n` points along an arc, angles in radians.
pub fn arc(c: Pt, r: f32, from: f32, to: f32, n: usize) -> Vec<Pt> {
    (0..n)
        .map(|i| {
            let a = from + (to - from) * i as f32 / (n.max(2) - 1) as f32;
            [c[0] + r * a.cos(), c[1] + r * a.sin()]
        })
        .collect()
}

/// A rectangle with round corners, counter-clockwise.
pub fn round_rect(x: f32, y: f32, w: f32, h: f32, r: f32, n: usize) -> Vec<Pt> {
    let corner = |cx, cy, turn: f32| arc([cx, cy], r, turn * PI / 2., (turn + 1.) * PI / 2., n);
    let mut out = corner(x + w - r, y + h - r, 0.);
    out.extend(corner(x + r, y + h - r, 1.));
    out.extend(corner(x + r, y + r, 2.));
    out.extend(corner(x + w - r, y + r, 3.));
    out
}

fn poly(points: Vec<Pt>, material: Material, shade: f32, line: Line) -> Poly {
    Poly { points, material, shade, opacity: 1., fill: true, line }
}

impl Builder {
    pub fn new(detail: Detail) -> Self {
        Builder { detail, parts: Vec::new(), grouped: false, wall_only: false }
    }

    /// True for medium and high detail.
    pub fn mid(&self) -> bool {
        self.detail >= Detail::Medium
    }

    /// True for high detail only.
    pub fn high(&self) -> bool {
        self.detail == Detail::High
    }

    /// Picks a value for low, medium or high detail.
    pub fn pick<T>(&self, low: T, medium: T, high: T) -> T {
        match self.detail {
            Detail::Low => low,
            Detail::Medium => medium,
            Detail::High => high,
        }
    }

    /// Everything drawn inside is kept in the order given and sorted as one thing.
    pub fn group(&mut self, draw: impl FnOnce(&mut Self)) {
        if self.grouped {
            return draw(self);
        }
        self.parts.push(Part { lo: [f32::MAX; 3], hi: [f32::MIN; 3], polys: Vec::new() });
        self.grouped = true;
        draw(self);
        self.grouped = false;
    }

    fn part(&mut self, lo: V3, hi: V3) {
        if self.grouped {
            if let Some(part) = self.parts.last_mut() {
                for i in 0..3 {
                    part.lo[i] = part.lo[i].min(lo[i]);
                    part.hi[i] = part.hi[i].max(hi[i]);
                }
            }
        } else {
            self.parts.push(Part { lo, hi, polys: Vec::new() });
        }
    }

    fn push(&mut self, poly: Poly) {
        self.push_led(poly, None);
    }

    fn push_led(&mut self, poly: Poly, led: Option<(usize, LedKind)>) {
        if let Some(part) = self.parts.last_mut() {
            part.polys.push((poly, led));
        }
    }

    /// Makes everything drawn by `draw` clear, with the given line for its edges.
    pub fn fade(&mut self, opacity: f32, line: Line, draw: impl FnOnce(&mut Self)) {
        let part = self.parts.len();
        let from = if self.grouped { self.parts.last().map_or(0, |p| p.polys.len()) } else { 0 };
        draw(self);
        let first = if self.grouped { part - 1 } else { part };
        for part in self.parts.iter_mut().skip(first) {
            for (poly, _) in part.polys.iter_mut().skip(from) {
                poly.opacity = opacity;
                poly.line = line;
            }
        }
    }

    // ---- solids -----------------------------------------------------------

    /// A plain box from its low corner and size.
    pub fn cube(&mut self, lo: V3, size: V3, skin: Skin) -> Block {
        self.bevel(lo, size, 0., skin)
    }

    /// A box whose visible top edges are cut away by `c`. Low detail leaves the cut out.
    pub fn bevel(&mut self, lo: V3, size: V3, c: f32, skin: Skin) -> Block {
        let hi: V3 = std::array::from_fn(|i| lo[i] + size[i]);
        self.part(lo, hi);
        let ([x0, y0, z0], [x1, y1, z1]) = (lo, hi);
        let c = if self.mid() { c } else { 0. };
        let mut face = |pts: &[V3], n: V3, line| {
            let (m, s) = dress(skin, unit(n));
            self.push(poly(pts.iter().copied().map(project).collect(), m, s, line));
        };
        let zb = z1 - c;
        face(&[[x0, y1, z0], [x1, y1, z0], [x1, y1, zb], [x0, y1, zb]], [0., 1., 0.], Line::Hair);
        face(&[[x1, y1, z0], [x1, y0, z0], [x1, y0, zb], [x1, y1, zb]], [1., 0., 0.], Line::Hair);
        if c > 0. {
            face(
                &[[x0, y1, zb], [x1, y1, zb], [x1 - c, y1 - c, z1], [x0, y1 - c, z1]],
                [0., 1., 1.],
                Line::Fine,
            );
            face(
                &[[x1, y1, zb], [x1, y0, zb], [x1 - c, y0, z1], [x1 - c, y1 - c, z1]],
                [1., 0., 1.],
                Line::Fine,
            );
        }
        face(
            &[[x0, y1 - c, z1], [x1 - c, y1 - c, z1], [x1 - c, y0, z1], [x0, y0, z1]],
            [0., 0., 1.],
            Line::Hair,
        );
        if c > 0. {
            let outline = [
                [x0, y1, z0],
                [x1, y1, z0],
                [x1, y0, z0],
                [x1, y0, zb],
                [x1 - c, y0, z1],
                [x0, y0, z1],
                [x0, y1 - c, z1],
                [x0, y1, zb],
            ];
            let points = outline.map(project).to_vec();
            self.push(Poly { fill: false, ..poly(points, Material::Body, 0., Line::Hair) });
        }
        block(lo, hi)
    }

    /// Extrudes a profile along an axis. The profile is counter-clockwise in the
    /// other two axes, in x, y, z order. Returns the near end as a face whose
    /// origin is the model origin moved to that end.
    pub fn prism(&mut self, axis: Axis, profile: &[Pt], from: f32, to: f32, skin: Skin) -> Face {
        self.loft(axis, profile, profile, from, to, skin)
    }

    /// Like [`Builder::prism`], with a different profile at each end.
    pub fn loft(&mut self, axis: Axis, back: &[Pt], near: &[Pt], from: f32, to: f32, skin: Skin) -> Face {
        let place = |p: Pt, t: f32| match axis {
            Axis::X => [t, p[0], p[1]],
            Axis::Y => [p[0], t, p[1]],
            Axis::Z => [p[0], p[1], t],
        };
        let all = back.iter().map(|p| place(*p, from)).chain(near.iter().map(|p| place(*p, to)));
        let (lo, hi) = all.fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi): (V3, V3), p| {
            (std::array::from_fn(|i| lo[i].min(p[i])), std::array::from_fn(|i| hi[i].max(p[i])))
        });
        self.part(lo, hi);
        let n = near.len();
        // The wall's outward direction for each profile edge.
        let normals: Vec<V3> = (0..n)
            .map(|i| {
                let (p, q) = (near[i], near[(i + 1) % n]);
                let along = place([q[0] - p[0], q[1] - p[1]], 0.);
                let up: V3 = std::array::from_fn(|k| place(p, to)[k] - place(back[i], from)[k]);
                let n = unit(cross(along, up));
                // Extruding along y turns the hand of the profile around.
                if matches!(axis, Axis::Y) { n.map(|c| -c) } else { n }
            })
            .collect();
        let seen: Vec<bool> = normals.iter().map(|n| facing(*n) > 0.01).collect();
        let mut runs: Vec<Vec<usize>> = Vec::new();
        if seen.iter().all(|s| *s) || !seen.iter().any(|s| *s) {
            if seen[0] {
                runs.push((0..n).collect());
            }
        } else {
            let start = (0..n).find(|i| !seen[*i]).unwrap_or(0);
            for k in 1..=n {
                let i = (start + k) % n;
                let previous = (start + k - 1) % n;
                if seen[i] {
                    if !seen[previous] {
                        runs.push(Vec::new());
                    }
                    if let Some(run) = runs.last_mut() {
                        run.push(i);
                    }
                }
            }
        }
        // Far runs first, so nearer ones cover them.
        let depth =
            |run: &Vec<usize>| run.iter().map(|i| facing(place(near[*i], to))).fold(f32::MAX, f32::min);
        runs.sort_by(|a, b| depth(a).total_cmp(&depth(b)));
        let step = self.pick(0.24, 0.11, 0.05);
        for run in &runs {
            let wall = |from_edge: usize| -> Vec<Pt> {
                let edges = &run[from_edge..];
                let last = (edges[edges.len() - 1] + 1) % n;
                let ends = || edges.iter().copied().chain([last]);
                let mut points: Vec<Pt> = ends().map(|i| project(place(near[i], to))).collect();
                let mut bottom: Vec<Pt> = ends().map(|i| project(place(back[i], from))).collect();
                bottom.reverse();
                points.extend(bottom);
                points
            };
            let mut drawn: Option<V3> = None;
            for (k, &edge) in run.iter().enumerate() {
                let normal = normals[edge];
                let (m, s) = dress(skin, normal);
                let (hard, change) = match drawn {
                    None => (true, true),
                    Some(d) => {
                        let (dm, ds) = dress(skin, d);
                        let before = normals[run[k - 1]];
                        let dot = before[0] * normal[0] + before[1] * normal[1] + before[2] * normal[2];
                        (dot < 0.8, dm != m || (ds - s).abs() > step)
                    }
                };
                if hard || change {
                    // Each band runs to the far end and the next covers it, so no seams show.
                    let line = if hard && k > 0 { Line::Hair } else { Line::None };
                    self.push(poly(wall(k), m, s, line));
                    drawn = Some(normal);
                }
            }
            // A wall that goes all the way round has no ends to outline.
            let outline = if run.len() == n {
                back.iter().map(|p| project(place(*p, from))).collect()
            } else {
                wall(0)
            };
            self.push(Poly { fill: false, ..poly(outline, Material::Body, 0., Line::Hair) });
        }
        let normal = match axis {
            Axis::X => [1., 0., 0.],
            Axis::Y => [0., 1., 0.],
            Axis::Z => [0., 0., 1.],
        };
        let (m, s) = dress(skin, normal);
        if !self.wall_only {
            self.push(poly(near.iter().map(|p| project(place(*p, to))).collect(), m, s, Line::Hair));
        }
        Face { o: place([0., 0.], to), u: unit(place([1., 0.], 0.)), v: unit(place([0., 1.], 0.)) }
    }

    /// An upright cylinder.
    pub fn cylinder(&mut self, base: V3, r: f32, h: f32, skin: Skin) -> Face {
        let n = self.pick(20, 28, 48);
        self.prism(Axis::Z, &ring([base[0], base[1]], r, n), base[2], base[2] + h, skin)
    }

    /// An upright slab with round corners.
    pub fn slab(&mut self, lo: V3, size: V3, r: f32, skin: Skin) -> Block {
        let n = self.pick(3, 5, 9);
        let profile = round_rect(lo[0], lo[1], size[0], size[1], r, n);
        self.prism(Axis::Z, &profile, lo[2], lo[2] + size[2], skin);
        block(lo, std::array::from_fn(|i| lo[i] + size[i]))
    }

    /// A ball.
    pub fn ball(&mut self, c: V3, r: f32, skin: Skin) {
        self.part(c.map(|v| v - r), c.map(|v| v + r));
        let (p, big) = (project(c), r * ROUND);
        let n = self.pick(16, 24, 40);
        let (m, s) = match skin {
            Skin::Of(m) => (m, 0.1),
            Skin::Body => (Material::BodyTop, -0.1),
        };
        self.push(poly(ring(p, big, n), m, s, Line::None));
        // A crescent on the lower right, away from the light.
        for (k, bite) in
            self.pick(vec![0.45], vec![0.5, 0.15], vec![0.65, 0.4, 0.1, -0.25]).into_iter().enumerate()
        {
            let half = n / 2 + 1;
            let mut points = arc(p, big, -0.25 * PI, 0.75 * PI, half);
            points.extend((0..half).map(|i| {
                let a = 0.75 * PI - PI * i as f32 / (half - 1) as f32;
                let (x, y) = ((a + 0.25 * PI).cos() * big, (a + 0.25 * PI).sin() * big * bite);
                let (sin, cos) = (-0.25 * PI).sin_cos();
                [p[0] + x * cos - y * sin, p[1] + x * sin + y * cos]
            }));
            self.push(poly(points, m, s - 0.14 * (k + 1) as f32, Line::None));
        }
        self.push(Poly { fill: false, ..poly(ring(p, big, n), m, s, Line::Hair) });
    }

    /// The upper half of a ball, standing on a flat base.
    pub fn cap(&mut self, c: V3, r: f32, skin: Skin) {
        self.part([c[0] - r, c[1] - r, c[2]], [c[0] + r, c[1] + r, c[2] + r]);
        let (p, big) = (project(c), r * ROUND);
        let n = self.pick(9, 14, 24);
        let (m, s) = match skin {
            Skin::Of(m) => (m, 0.1),
            Skin::Body => (Material::BodyTop, -0.04),
        };
        // Over the top, then back along the near edge of the base.
        let half = |from: f32| -> Vec<Pt> {
            let foot = arc([0., 0.], big, 0., (1. - from) * PI, n);
            let foot = foot.iter().map(|q| [p[0] + q[0], p[1] + q[1] / 3.0_f32.sqrt()]);
            let mut points = arc(p, big, -(1. - from) * PI, 0., n);
            points.extend(foot);
            points
        };
        self.push(poly(half(0.), m, s, Line::None));
        for (k, from) in
            self.pick(vec![0.55], vec![0.45, 0.66], vec![0.4, 0.55, 0.68, 0.8]).into_iter().enumerate()
        {
            self.push(poly(half(from), m, s - 0.13 * (k + 1) as f32, Line::None));
        }
        self.push(Poly { fill: false, ..poly(half(0.), m, s, Line::Hair) });
    }

    /// A round bar or cable through the points, `r` thick each side.
    pub fn tube(&mut self, points: &[V3], r: f32, m: Material) {
        let (lo, hi) = points.iter().fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi): (V3, V3), p| {
            (std::array::from_fn(|i| lo[i].min(p[i] - r)), std::array::from_fn(|i| hi[i].max(p[i] + r)))
        });
        self.part(lo, hi);
        let flat: Vec<Pt> = points.iter().copied().map(project).collect();
        let line = if r < 0.7 { Line::None } else { Line::Hair };
        self.push(poly(ribbon(&flat, r * ROUND), m, 0., line));
        if self.high() && r >= 0.7 {
            let lit: Vec<Pt> = flat.iter().map(|p| [p[0] - r * 0.4, p[1] - r * 0.3]).collect();
            self.push(poly(ribbon(&lit, r * 0.3), m, 0.3, Line::None));
        }
    }

    /// Signal arcs facing the viewer, centred on a point in the model.
    pub fn waves(&mut self, c: V3, radii: &[f32], width: f32, m: Material) {
        let top = radii.iter().copied().fold(0., f32::max);
        self.part([c[0] - 0.1, c[1] - 0.1, c[2]], [c[0], c[1], c[2] + top]);
        let p = project(c);
        for r in radii {
            let n = self.pick(9, 13, 21);
            let mut points = arc(p, r + width / 2., -0.76 * PI, -0.24 * PI, n);
            points.extend(arc(p, r - width / 2., -0.24 * PI, -0.76 * PI, n));
            self.push(poly(points, m, 0., Line::None));
        }
    }

    /// Claims space for a group before anything is drawn in it.
    pub fn part_box(&mut self, lo: V3, hi: V3) {
        self.part(lo, hi);
    }

    /// The near wall and rim of an open bucket. What is inside is drawn first.
    pub fn bucket(&mut self, low: &[Pt], high: &[Pt], from: f32, to: f32, rim: f32) {
        self.wall_only = true;
        self.loft(Axis::Z, low, high, from, to, Skin::Body);
        self.loft(Axis::Z, &grow(high, rim), &grow(high, rim), to - 3., to, Skin::Body);
        self.wall_only = false;
    }

    /// A curved sheet along y: its outer face, then its near edge. The first
    /// `outer` points of the profile are the outside, the rest the inside.
    pub fn shell(&mut self, profile: &[Pt], outer: usize, from: f32, to: f32) {
        self.wall_only = true;
        self.prism(Axis::Y, &profile[..outer.min(profile.len())], from, to, Skin::Body);
        self.wall_only = false;
        let end = Face { o: [0., to, 0.], u: [1., 0., 0.], v: [0., 0., 1.] };
        self.mark(end, profile, Material::Body, 0.2, Line::Hair);
    }

    /// A thin line through space, drawn on top of the last solid.
    pub fn wire(&mut self, points: &[V3], width: f32, m: Material) {
        let flat: Vec<Pt> = points.iter().copied().map(project).collect();
        self.push(poly(ribbon(&flat, width / 2.), m, 0., Line::None));
    }

    // ---- marks on faces ---------------------------------------------------

    /// A polygon lying on a face.
    pub fn mark(&mut self, f: Face, points: &[Pt], m: Material, shade: f32, line: Line) {
        self.push(poly(points.iter().map(|p| project(f.at(*p))).collect(), m, shade, line));
    }

    /// A rectangle on a face: position, then size.
    pub fn rect(&mut self, f: Face, [x, y]: Pt, [w, h]: Pt, m: Material, shade: f32) {
        self.mark(f, &[[x, y], [x + w, y], [x + w, y + h], [x, y + h]], m, shade, Line::None);
    }

    /// A rectangle with a fine outline.
    pub fn panel(&mut self, f: Face, [x, y]: Pt, [w, h]: Pt, m: Material, shade: f32) {
        self.mark(f, &[[x, y], [x + w, y], [x + w, y + h], [x, y + h]], m, shade, Line::Fine);
    }

    /// A disc on a face.
    pub fn disc(&mut self, f: Face, c: Pt, r: f32, m: Material, shade: f32, line: Line) {
        let n = self.pick(14, 20, 36);
        self.mark(f, &ring(c, r, n), m, shade, line);
    }

    /// A drawn line on a face.
    pub fn trace(&mut self, f: Face, points: &[Pt], width: f32, m: Material) {
        self.mark(f, &ribbon(points, width / 2.), m, 0., Line::None);
    }

    /// Slots, side by side.
    pub fn vents(&mut self, f: Face, [x, y]: Pt, [w, h]: Pt, count: usize) {
        let pitch = w / count as f32;
        for i in 0..count {
            self.rect(f, [x + pitch * (i as f32 + 0.25), y], [pitch * 0.5, h], Material::Port, 0.);
        }
    }

    /// A network socket. The dark mouth is always there; the rest comes with detail.
    pub fn port(&mut self, f: Face, [x, y]: Pt, [w, h]: Pt) {
        self.rect(f, [x, y], [w, h], Material::Port, 0.);
        if self.high() {
            self.rect(f, [x + w * 0.15, y + h * 0.7], [w * 0.7, h * 0.12], Material::Metal, 0.);
            self.rect(f, [x + w * 0.3, y], [w * 0.4, h * 0.16], Material::Metal, -0.15);
        }
    }

    /// A rectangular light.
    pub fn led(&mut self, f: Face, [x, y]: Pt, [w, h]: Pt, kind: LedKind) {
        let points = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
        self.light(f, &points, kind);
    }

    /// A round light.
    pub fn lamp(&mut self, f: Face, c: Pt, r: f32, kind: LedKind) {
        let n = self.pick(8, 12, 20);
        self.light(f, &ring(c, r, n), kind);
    }

    fn light(&mut self, f: Face, points: &[Pt], kind: LedKind) {
        let points: Vec<Pt> = points.iter().map(|p| project(f.at(*p))).collect();
        let order = self.parts.iter().flat_map(|p| &p.polys).filter(|(_, led)| led.is_some()).count();
        self.push_led(poly(points, Material::Led, 0., Line::None), Some((order, kind)));
    }

    // ---- result -----------------------------------------------------------

    /// The drawing in its own measure, for a picture that has a place for it.
    pub fn drawn(self) -> Drawn {
        let whole = |pick: fn(f32, f32) -> f32, from: f32, side: fn(&Part) -> V3| -> V3 {
            std::array::from_fn(|i| self.parts.iter().map(|p| side(p)[i]).fold(from, pick))
        };
        let (lo, hi) = (whole(f32::min, f32::MAX, |p| p.lo), whole(f32::max, f32::MIN, |p| p.hi));
        let raw = self.finish();
        Drawn { polys: raw.polys, leds: raw.leds, lo, hi }
    }

    /// Sorts the parts from far to near and flattens them.
    pub fn finish(self) -> Raw {
        let order = sort(&self.parts);
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for part in &self.parts {
            for i in 0..3 {
                lo[i] = lo[i].min(part.lo[i]);
                hi[i] = hi[i].max(part.hi[i]);
            }
        }
        let z = lo[2];
        let foot = [[lo[0], hi[1], z], [hi[0], hi[1], z], [hi[0], lo[1], z], [lo[0], lo[1], z]].map(project);
        let mut slots: Vec<Option<Part>> = self.parts.into_iter().map(Some).collect();
        let mut polys = Vec::new();
        let mut leds = Vec::new();
        for index in order {
            for (poly, led) in slots[index].take().into_iter().flat_map(|p| p.polys) {
                if let Some((order, kind)) = led {
                    leds.push((order, kind, polys.len()));
                }
                polys.push(poly);
            }
        }
        // Keep lights in the order they were made, so an app can run along them.
        leds.sort_by_key(|(order, _, _)| *order);
        let leds = leds.into_iter().map(|(_, kind, poly)| (kind, poly)).collect();
        Raw { polys, leds, foot }
    }
}

/// A finished build in its own measure, seen from the usual corner: see [`project`].
#[derive(Clone, Debug)]
pub struct Drawn {
    pub polys: Vec<Poly>,
    /// Each light, and its place among the polygons.
    pub leds: Vec<(LedKind, usize)>,
    /// The box round it.
    pub lo: V3,
    pub hi: V3,
}

/// A finished build that has not been scaled to the view yet.
pub struct Raw {
    polys: Vec<Poly>,
    leds: Vec<(LedKind, usize)>,
    foot: [Pt; 4],
}

/// The scale and shift that fit a drawing in the view.
#[derive(Clone, Copy)]
pub struct Fit {
    scale: f32,
    shift: Pt,
}

impl Raw {
    pub fn fit(&self) -> Fit {
        let points = self.polys.iter().flat_map(|p| p.points.iter().copied());
        let (lo, hi) = bounds(points).unwrap_or(([0.; 2], [1.; 2]));
        let size = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-3);
        let scale = (VIEW - 2. * MARGIN) / size;
        let mid = lerp(lo, hi, 0.5);
        Fit { scale, shift: [VIEW / 2. - mid[0] * scale, VIEW / 2. - mid[1] * scale] }
    }

    pub fn place(self, fit: Fit) -> Model {
        // A detail level may poke out by a hair where a curve has fewer points.
        let put = |p: Pt| [0, 1].map(|i| (p[i] * fit.scale + fit.shift[i]).clamp(0., VIEW));
        let polys: Vec<Poly> = self
            .polys
            .into_iter()
            .map(|p| Poly { points: p.points.into_iter().map(put).collect(), ..p })
            .collect();
        let leds = self
            .leds
            .into_iter()
            .filter_map(|(kind, index)| {
                let (lo, hi) = bounds(polys.get(index)?.points.iter().copied())?;
                let radius = (hi[0] - lo[0]).min(hi[1] - lo[1]) / 2.;
                Some(Led { center: lerp(lo, hi, 0.5), radius, kind, poly: index })
            })
            .collect();
        let foot = self.foot.map(|p| [0, 1].map(|i| p[i] * fit.scale + fit.shift[i]));
        Model { polys, leds, foot }
    }
}

fn block(lo: V3, hi: V3) -> Block {
    let (x, y, z) = ([1., 0., 0.], [0., -1., 0.], [0., 0., 1.]);
    Block {
        front: Face { o: [lo[0], hi[1], lo[2]], u: x, v: z },
        side: Face { o: [hi[0], hi[1], lo[2]], u: y, v: z },
        top: Face { o: [lo[0], hi[1], hi[2]], u: x, v: y },
    }
}

/// A line given width `half` on each side, mitred at the corners.
fn ribbon(points: &[Pt], half: f32) -> Vec<Pt> {
    let normal = |a: Pt, b: Pt| {
        let (x, y) = (b[0] - a[0], b[1] - a[1]);
        let len = x.hypot(y).max(1e-6);
        [-y / len, x / len]
    };
    let last = points.len().saturating_sub(1);
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for (i, p) in points.iter().enumerate() {
        let before = normal(points[i.max(1) - 1], points[i.max(1).min(last)]);
        let after = normal(points[i.min(last.max(1) - 1)], points[(i.min(last.max(1) - 1)) + 1]);
        let (x, y) = (before[0] + after[0], before[1] + after[1]);
        // Miter length, held back on very sharp turns.
        let k = 2. / (x * x + y * y).max(0.6);
        left.push([p[0] + x * k * half, p[1] + y * k * half]);
        right.push([p[0] - x * k * half, p[1] - y * k * half]);
    }
    right.reverse();
    left.extend(right);
    left
}

/// Orders parts far to near by comparing their boxes, which is exact for solids
/// that do not cut into each other.
fn sort(parts: &[Part]) -> Vec<usize> {
    const TOUCH: f32 = 1e-3;
    let overlaps = |a: &Part, b: &Part| {
        // Two boxes overlap on screen when they do along each of the three view edges.
        [(0, 1), (0, 2), (1, 2)].iter().all(|&(i, j)| {
            a.lo[i] - a.hi[j] < b.hi[i] - b.lo[j] - TOUCH && b.lo[i] - b.hi[j] < a.hi[i] - a.lo[j] - TOUCH
        })
    };
    let behind = |a: &Part, b: &Part| (0..3).any(|i| a.hi[i] <= b.lo[i] + TOUCH);
    let n = parts.len();
    let mut waits: Vec<Vec<usize>> = vec![Vec::new(); n];
    for i in 0..n {
        for j in i + 1..n {
            let (a, b) = (&parts[i], &parts[j]);
            if overlaps(a, b) {
                // Where the boxes do not settle it, the order they were made in does.
                if behind(b, a) && !behind(a, b) { waits[i].push(j) } else { waits[j].push(i) }
            }
        }
    }
    let mut done = vec![false; n];
    let mut order = Vec::with_capacity(n);
    while order.len() < n {
        let ready = (0..n).find(|i| !done[*i] && waits[*i].iter().all(|j| done[*j]));
        // A loop cannot be sorted; take the first so that drawing still ends.
        let Some(next) = ready.or_else(|| done.iter().position(|d| !d)) else { break };
        done[next] = true;
        order.push(next);
    }
    order
}

/// A smooth curve through space, for cables.
pub fn curve(a: V3, b: V3, c: V3, d: V3, n: usize) -> Vec<V3> {
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let s = 1. - t;
            let k = [s * s * s, 3. * s * s * t, 3. * s * t * t, t * t * t];
            std::array::from_fn(|i| k[0] * a[i] + k[1] * b[i] + k[2] * c[i] + k[3] * d[i])
        })
        .collect()
}
