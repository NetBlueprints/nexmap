//! Draws the cutaway: what stands still is worked out once for a place of the camera, and
//! only what moves is made again.

use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Instant};

use gpui_kit::{
    App, Bounds, ContentMask, FillOptions, FillRule, Font, FontWeight, Hsla, LineCap, LineJoin, Path,
    PathBuilder, PathStyle, Pixels, Point, SharedString, StrokeOptions, TextRun, Window,
    component::ActiveTheme as _, fill, font, point, px, rgb, size,
};
use nexmap_art::{LedKind, Pt, Rgb, Theme, solid::project};
use nexmap_running::{
    batch::{Batch, batches},
    guests,
    net::{Kind, Net},
    page::{Edge, Mood, NOBODY, Part, Shape, Tone, colour, lit, lit_edge, stroke},
    people::person,
    scene::{Cable, Scene, What, cable_at, trench},
    services::{Models, Piece, shelf},
    tale::{ARRIVES, Mishap, Tale},
};

use crate::{
    theme::{MONO, SANS},
    ui::on_one_line,
};

/// Where the drawing is on the screen: pixels to a centimetre, and its corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    pub scale: f32,
    pub at: (f32, f32),
}

impl Eye {
    pub fn place(&self, p: Pt) -> (f32, f32) {
        (p[0] * self.scale + self.at.0, p[1] * self.scale + self.at.1)
    }

    pub fn back(&self, p: (f32, f32)) -> Pt {
        [(p.0 - self.at.0) / self.scale, (p.1 - self.at.1) / self.scale]
    }
}

/// Everything a frame depends on.
pub struct View<'a> {
    pub scene: &'a Scene,
    pub net: &'a Net,
    pub tale: &'a Tale,
    /// Seconds since the tale began, and since the window opened.
    pub clock: f32,
    pub pulse: f32,
    pub still: bool,
    pub eye: Eye,
    /// It is being moved or made larger right now.
    pub moves: bool,
    pub hover: Option<usize>,
    /// The lines round what a press would unplug.
    pub frame: &'a [Vec<Pt>],
}

type Drawn = Vec<(Path, Hsla)>;
/// The camera, the place of the drawing, and whether it is dark and on the move.
type Key = ([u32; 3], (u32, u32), (bool, bool));

/// What is kept from one frame to the next.
#[derive(Default)]
pub struct Kept {
    key: Option<Key>,
    back: Option<(Vec<Batch>, Vec<u32>, Rc<Drawn>)>,
    batches: Vec<Vec<Batch>>,
    drawn: HashMap<usize, (Vec<u32>, Rc<Drawn>)>,
    moving: Moving,
    models: Models,
    /// What is left out on the move: more, the longer the last frame took.
    least: f32,
}

/// Shapes in their groups, which do not depend on the camera.
type Grouped = Rc<(Vec<Shape>, Vec<Batch>)>;

/// What changes now and then: kept as shapes for as long as its state is the same, and as
/// paths for as long as the camera is too.
#[derive(Default)]
struct Moving {
    shapes: HashMap<usize, (Vec<u32>, Grouped)>,
    drawn: HashMap<usize, (Vec<u32>, Rc<Drawn>)>,
}

impl Moving {
    fn get(
        &mut self,
        brush: &Brush,
        place: usize,
        state: Vec<u32>,
        mood: &dyn Fn(u16) -> Mood,
        make: impl FnOnce() -> Vec<Shape>,
    ) -> Rc<Drawn> {
        if let Some((before, made)) = self.drawn.get(&place)
            && *before == state
        {
            return made.clone();
        }
        let grouped = match self.shapes.get(&place) {
            Some((before, grouped)) if *before == state => grouped.clone(),
            _ => {
                let shapes = make();
                let groups = batches(&shapes);
                let grouped = Rc::new((shapes, groups));
                self.shapes.insert(place, (state.clone(), grouped.clone()));
                grouped
            }
        };
        let mut out = Vec::new();
        brush.draw(&grouped.0, &grouped.1, mood, &|owner, _| mood(owner).level, &mut out);
        let made = Rc::new(out);
        self.drawn.insert(place, (state, made.clone()));
        made
    }
}

/// A share as a whole number, fine enough that nobody sees the steps.
fn fine(share: f32, steps: f32) -> u32 {
    (share * steps).round() as i32 as u32
}

/// The place of the hole in the road among what is kept.
const TRENCH: usize = usize::MAX;
const STORM: usize = usize::MAX - 1;

impl Kept {
    /// Forgets a scene that is no longer shown.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

fn hsla(c: Rgb, alpha: f32) -> Hsla {
    Hsla::from(rgb(u32::from(c[0]) << 16 | u32::from(c[1]) << 8 | u32::from(c[2]))).opacity(alpha)
}

struct Brush {
    eye: Eye,
    origin: Point<Pixels>,
    size: (f32, f32),
    theme: Theme,
    line: f32,
    /// How large something has to be to be drawn, in pixels, while the drawing is on the
    /// move and nobody looks at the smallest things.
    moves: Option<f32>,
}

impl Brush {
    /// The points of a shape on the screen, without those that nobody would miss at this
    /// size: a curve needs fewer of them the smaller it is.
    fn seen(&self, points: &[Pt]) -> Vec<(f32, f32)> {
        let far = if self.moves.is_some() { 0.34 } else { 0.16 };
        let mut out: Vec<(f32, f32)> = Vec::with_capacity(points.len());
        for (i, p) in points.iter().enumerate() {
            let here = self.eye.place(*p);
            if let (Some(a), Some(next)) = (out.last(), points.get(i + 1)) {
                let c = self.eye.place(*next);
                let (dx, dy) = (c.0 - a.0, c.1 - a.1);
                let off = ((here.0 - a.0) * dy - (here.1 - a.1) * dx).abs();
                let near = (here.0 - a.0).hypot(here.1 - a.1);
                if near < far || (off < far * dx.hypot(dy) && near < 8.) {
                    continue;
                }
            }
            out.push(here);
        }
        out
    }

    fn trace(&self, line: &[(f32, f32)], path: &mut PathBuilder) {
        for (i, (x, y)) in line.iter().enumerate() {
            let at = point(self.origin.x + px(*x), self.origin.y + px(*y));
            if i == 0 { path.move_to(at) } else { path.line_to(at) }
        }
    }

    fn sees(&self, shape: &Shape) -> bool {
        let b = shape.bounds();
        let (lo, hi) = (self.eye.place([b[0], b[1]]), self.eye.place([b[2], b[3]]));
        // What is smaller than a dot would only cost time.
        let shows = (hi.0 - lo.0).max(hi.1 - lo.1) > self.moves.unwrap_or(0.8)
            && (hi.0 - lo.0).min(hi.1 - lo.1) > 0.12;
        shows && hi.0 > -4. && hi.1 > -4. && lo.0 < self.size.0 + 4. && lo.1 < self.size.1 + 4.
    }

    fn filled(&self, shapes: &[&Shape]) -> Option<Path> {
        let mut path =
            PathBuilder::fill().with_style(PathStyle::Fill(FillOptions { fill_rule: FillRule::NonZero }));
        let mut any = false;
        for shape in shapes.iter().filter(|s| s.points.len() > 2 && self.sees(s)) {
            let mut line = self.seen(&shape.points);
            let turns: f32 = (0..line.len())
                .map(|i| {
                    let (a, b) = (line[i], line[(i + 1) % line.len()]);
                    a.0 * b.1 - b.0 * a.1
                })
                .sum();
            // All one way round, so that shapes that overlap do not cancel out.
            if turns <= 0. {
                line.reverse();
            }
            self.trace(&line, &mut path);
            path.close();
            any = true;
        }
        any.then(|| path.build().ok()).flatten()
    }

    fn outlined(&self, shapes: &[&Shape], edge: Edge) -> Option<Path> {
        let width = self.line * if edge == Edge::Hair { 1. } else { 0.85 };
        let options = StrokeOptions {
            line_width: width,
            line_join: LineJoin::Round,
            line_cap: LineCap::Round,
            ..Default::default()
        };
        let mut path = PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(options));
        if edge == Edge::Faint && self.moves.is_some() || edge == Edge::Fine && self.moves > Some(5.) {
            return None;
        }
        let mut any = false;
        for shape in shapes.iter().filter(|s| s.points.len() > 1 && self.sees(s)) {
            self.trace(&self.seen(&shape.points), &mut path);
            path.close();
            any = true;
        }
        any.then(|| path.build().ok()).flatten()
    }

    /// Paints groups, with the mood of whoever they belong to.
    /// `lamp` says how far a light or a picture is there.
    fn draw(
        &self,
        shapes: &[Shape],
        groups: &[Batch],
        mood: &dyn Fn(u16) -> Mood,
        lamp: &dyn Fn(u16, Part) -> f32,
        out: &mut Drawn,
    ) {
        for group in groups {
            let p = &group.paint;
            let own = mood(p.owner);
            let mut alpha = p.opacity;
            let (level, tone) = match p.part {
                Part::Lamp(..) => (lamp(p.owner, p.part), p.tone),
                Part::Picture => {
                    let level = lamp(p.owner, p.part);
                    alpha *= level;
                    (level, p.tone)
                }
                Part::Still => (own.level, p.tone),
            };
            if alpha <= 0.004 {
                continue;
            }
            let these: Vec<&Shape> = group.shapes.iter().filter_map(|i| shapes.get(*i as usize)).collect();
            let mood = Mood { level, ..own };
            let made = if p.edge == Edge::None {
                self.filled(&these).map(|path| (path, hsla(lit(tone, p.shade, mood, self.theme), alpha)))
            } else {
                self.outlined(&these, p.edge)
                    .zip(lit_edge(p.edge, mood, self.theme))
                    .map(|(path, c)| (path, hsla(c, alpha)))
            };
            out.extend(made);
        }
    }

    /// Paints shapes that change from frame to frame.
    fn fresh(&self, shapes: &[Shape], mood: &dyn Fn(u16) -> Mood, out: &mut Drawn) {
        self.draw(shapes, &batches(shapes), mood, &|owner, _| mood(owner).level, out);
    }
}

fn paint_all(drawn: &Drawn, window: &mut Window) {
    for (path, colour) in drawn {
        window.paint_path(path.clone(), *colour);
    }
}

/// A light that flickers with traffic, each in its own time.
fn flicker(owner: u16, place: u16, t: f32) -> f32 {
    let seed = f32::from(owner) * 1.7 + f32::from(place % 7) * 2.3;
    let beat = (t * (1.9 + (seed * 0.37).fract()) + seed).sin() + (t * 3.1 + seed * 2.).sin() * 0.7;
    if beat > -0.15 { 1. } else { 0.25 }
}

pub fn paint(view: &View, kept: &mut Kept, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let theme = if cx.theme().is_dark() { Theme::Dark } else { Theme::Light };
    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let eye = view.eye;
    let line = (0.66 + eye.scale * 0.3).clamp(0.8, 1.7);
    let began = Instant::now();
    let brush = Brush {
        eye,
        origin: bounds.origin,
        size: (w, h),
        theme,
        line,
        moves: view.moves.then_some(kept.least.max(2.)),
    };
    let key = (
        [eye.scale.to_bits(), eye.at.0.to_bits(), eye.at.1.to_bits()],
        (
            f32::from(bounds.origin.x).to_bits() ^ w.to_bits(),
            f32::from(bounds.origin.y).to_bits() ^ h.to_bits(),
        ),
        (theme == Theme::Dark, view.moves),
    );
    if kept.key != Some(key) {
        kept.key = Some(key);
        kept.drawn.clear();
        kept.moving.drawn.clear();
        if let Some((_, state, _)) = &mut kept.back {
            state.clear();
        }
    }
    let scene = view.scene;
    if kept.batches.len() != scene.items.len() {
        kept.batches = scene
            .items
            .iter()
            .map(|item| if let What::Still(solid) = &item.what { batches(&solid.shapes) } else { Vec::new() })
            .collect();
    }
    let level = |node: usize| view.tale.level(node, view.clock);
    // The lights in the house are on the mains.
    let night = 1. - level(0);
    let mood = |owner: u16| {
        if owner == NOBODY {
            Mood { level: 1., night }
        } else {
            Mood { level: level(usize::from(owner)), night: night * 0.45 }
        }
    };
    // A screen shows what somebody does there, so it is empty when that has stopped.
    let watched: Vec<(usize, usize)> = scene.people.iter().filter_map(|p| Some((p.at?, p.node))).collect();
    let picture = |owner: u16| {
        let own = usize::from(owner);
        watched.iter().filter(|w| w.0 == own).fold(level(own), |l, w| l.min(level(w.1)))
    };
    let steady = |owner: u16, _: Part| picture(owner);
    let lamp = |owner: u16, part: Part| match part {
        Part::Picture => picture(owner),
        Part::Lamp(LedKind::Activity, place) if !view.still => {
            level(usize::from(owner)) * flicker(owner, place, view.pulse)
        }
        _ => level(usize::from(owner)),
    };
    // How each group stands now, coarsely, so that it is only made again when that shows.
    let state_of = |groups: &[Batch]| -> Vec<u32> {
        let mut state = vec![(night * 24.) as u32];
        let mut last = None;
        for group in groups {
            if group.paint.owner != NOBODY && last != Some(group.paint.owner) {
                last = Some(group.paint.owner);
                state.push((level(usize::from(group.paint.owner)) * 24.) as u32);
                state.push((picture(group.paint.owner) * 24.) as u32);
            }
            if let Part::Lamp(LedKind::Activity, _) = group.paint.part {
                state.push((lamp(group.paint.owner, group.paint.part) * 24.) as u32);
            }
        }
        state
    };
    let mut layers: Vec<Rc<Drawn>> = Vec::with_capacity(scene.items.len() + 2);
    let back = kept.back.get_or_insert_with(|| (batches(&scene.back), Vec::new(), Rc::default()));
    let state = state_of(&back.0);
    if back.1 != state {
        let mut out = Vec::new();
        brush.draw(&scene.back, &back.0, &mood, &steady, &mut out);
        (back.1, back.2) = (state, Rc::new(out));
    }
    layers.push(back.2.clone());
    let mishap = view.tale.mishap;
    // Since whoever did it came.
    let since = if view.tale.again { 99. } else { view.clock };
    let arrived = |by: f32| (since / by).clamp(0., 1.);
    let ease = |t: f32| 1. - (1. - t).powi(3);
    let mut loose = Vec::new();
    if mishap == Some(Mishap::Digger) {
        let dug = ((since - ARRIVES * 0.55) / (ARRIVES * 0.45)).clamp(0., 1.);
        let state = vec![fine(dug, 60.), fine(night, 24.)];
        layers.push(kept.moving.get(&brush, TRENCH, state, &mood, || trench(&scene.setting, dug)));
    }
    if matches!(mishap, Some(Mishap::Cleaner(_))) && since > ARRIVES * 0.5 {
        brush.fresh(&scene.cleaner_cord(), &|_| Mood::DAY, &mut loose);
    }
    layers.push(Rc::new(loose));
    let sway = |k: usize| if view.still { 0. } else { (view.pulse * 0.8 + k as f32 * 1.7).sin() };
    let mut tags: Vec<Text> = Vec::new();
    let larger = crate::settings::with(cx, |s| s.text.scale());
    // Columns of names there are already, so that no two lie on each other.
    let mut columns: Vec<[f32; 4]> = Vec::new();
    let mut things: Option<Things> = None;
    let crowded = scene.shelves.iter().map(|s| s.stacks.len()).sum::<usize>() > 24;
    for (i, item) in scene.items.iter().enumerate() {
        let mut out = Vec::new();
        match &item.what {
            What::Still(solid) => {
                let groups = kept.batches.get(i).map(Vec::as_slice).unwrap_or_default();
                let state = state_of(groups);
                let known = kept.drawn.get(&i).filter(|(s, _)| *s == state).map(|(_, d)| d.clone());
                let layer = known.unwrap_or_else(|| {
                    brush.draw(&solid.shapes, groups, &mood, &lamp, &mut out);
                    let made = Rc::new(std::mem::take(&mut out));
                    kept.drawn.insert(i, (state, made.clone()));
                    made
                });
                layers.push(layer);
                // The names on the gear, on the first rack that has any.
                if eye.scale > 2.2
                    && kept
                        .batches
                        .get(i)
                        .is_some_and(|g| g.iter().any(|b| matches!(b.paint.tone, Tone::Plate(_))))
                {
                    let mut names = Vec::new();
                    for (node, at) in &scene.plates {
                        if let Some(n) = view.net.nodes.get(*node) {
                            super::signs::plate(&brush_of(&brush), &n.name, *at, level(*node), &mut names);
                        }
                    }
                    layers.push(Rc::new(names));
                }
            }
            What::Person(who) => {
                let Some((own, at, figure)) = scene.setting.people.get(*who) else { continue };
                let Some(own) = scene.people.get(*own) else { continue };
                let lost = 1. - level(own.node);
                // A small sway, in steps too small to see.
                let sway = (sway(*who) * 5.).round() / 5. * 0.6;
                let state = vec![fine(lost, 60.), fine(sway, 100.), fine(night, 24.)];
                let mood = |_| Mood { level: 1., night: night * 0.5 };
                let make = || person(*at, figure, lost, sway).shapes;
                layers.push(kept.moving.get(&brush, i, state, &mood, make));
            }
            What::Guest if matches!(mishap, Some(Mishap::Cat(_))) => {
                let here = ease(((since - 0.35) / (ARRIVES - 0.45)).clamp(0., 1.));
                let (breath, tail) = if view.still {
                    (0., 0.)
                } else {
                    ((view.pulse * 1.55).sin(), (view.pulse * 0.45).sin().powi(5))
                };
                brush.fresh(
                    &scene.guest(here, breath, tail),
                    &|_| Mood { level: 1., night: night * 0.4 },
                    &mut out,
                );
            }
            What::Digger if mishap == Some(Mishap::Digger) => {
                let reach = ease(((since - ARRIVES * 0.5) / (ARRIVES * 0.5)).clamp(0., 1.));
                let far = (1. - ease(arrived(ARRIVES * 0.6))) * 300.;
                let state = vec![fine(reach, 200.), fine(far, 4.), fine(night, 24.)];
                let mood = |_| Mood { level: 1., night: night * 0.4 };
                layers.push(kept.moving.get(&brush, i, state, &mood, || {
                    let mut solid = scene.digger(reach).moved([far, 0., 0.]);
                    solid.shapes.iter_mut().for_each(|s| s.opacity *= (1. - far / 320.).clamp(0., 1.));
                    solid.shapes
                }));
            }
            What::Guest if matches!(mishap, Some(Mishap::Cleaner(_))) => {
                if let Some(at) = scene.setting.cleaner {
                    let here = ease(arrived(ARRIVES * 0.7));
                    let shapes = scene.cleaner(at, here, sway(9));
                    brush.fresh(&shapes, &|_| Mood { level: 1., night: night * 0.4 }, &mut out);
                }
            }
            What::Coffee if matches!(mishap, Some(Mishap::Coffee(_))) => {
                if since > ARRIVES * 0.3
                    && let Some((_, at, edge)) = scene.setting.coffee
                {
                    let spread = ease(((since - ARRIVES * 0.4) / (ARRIVES * 1.6)).clamp(0., 1.));
                    let state = vec![fine(spread, 60.), fine(night, 24.)];
                    let mood = |_| Mood { level: 1., night: night * 0.4 };
                    let make = || guests::coffee(at, edge, spread);
                    layers.push(kept.moving.get(&brush, i, state, &mood, make));
                }
            }
            What::Guest | What::Digger | What::Coffee => {}
            What::Cable { run, from, to } => {
                let Some(way) = scene.runs.get(*run) else { continue };
                let taken =
                    matches!(mishap, Some(Mishap::Cleaner(strip)) if way.from == 0 && way.to == strip);
                let pulled = taken || view.tale.upset.pulled.contains(&way.lead);
                // One that was pulled earlier hangs still by now.
                let is_new = taken || mishap == Some(Mishap::Pulled(way.lead));
                let live = if way.look == Cable::Power {
                    level(way.from)
                } else {
                    level(way.from).min(level(way.to))
                };
                if pulled {
                    let slack = if is_new { ease(arrived(0.7)) } else { 1. };
                    let swing =
                        if view.still || !is_new { 0. } else { (since * 4.2).sin() * (-since * 0.7).exp() };
                    let hang = scene.hanging(*run, slack, swing);
                    // All of it, once, where its first stretch is.
                    if *from == hang.first {
                        brush.fresh(&hang.shapes, &|_| Mood { level: 1., night: 0. }, &mut out);
                    }
                    layers.push(Rc::new(out));
                    continue;
                }
                let Some(points) = way.points.get(*from..=*to) else { continue };
                let state = vec![(live * 24.) as u32, (night * 24.) as u32];
                let mood = |_| Mood { level: 1., night: night * 0.4 };
                layers.push(
                    kept.moving.get(&brush, i, state, &mood, || cable_at(points, way.look, live, eye.scale)),
                );
                if live > 0.5 && !view.still {
                    brush.fresh(&flow(way, *from, *to, view.pulse), &|_| Mood::DAY, &mut out);
                }
            }
            What::Shelf(index) => {
                let Some(own) = scene.shelves.get(*index) else { continue };
                let pieces: Vec<Piece> = own
                    .stacks
                    .iter()
                    .map(|stack| {
                        // Of several, as far as they are still there.
                        let sum: f32 = stack.nodes.iter().map(|n| level(*n)).sum();
                        let owner = stack.nodes.first().copied().unwrap_or_default() as u16;
                        Piece { look: stack.look, level: sum / stack.nodes.len().max(1) as f32, owner }
                    })
                    .collect();
                let host = (own.node as u16, level(own.node));
                let mut state = vec![fine(host.1, 24.), fine(night, 24.)];
                state.extend(pieces.iter().map(|p| fine(p.level, 24.)));
                let models = &mut kept.models;
                let plain = eye.scale < super::outline::PLAIN;
                state.push(u32::from(plain));
                let make = || shelf(models, own.place(), own.under, &pieces, host, plain);
                layers.push(kept.moving.get(&brush, i, state, &mood, make));
                let (corner, grid) = (own.place(), nexmap_running::services::Grid::of(pieces.len()));
                let named: Vec<(String, (f32, f32), f32)> = pieces
                    .iter()
                    .zip(&own.stacks)
                    .enumerate()
                    .map(|(n, (piece, stack))| {
                        let (px, py) = grid.place(n);
                        let mid = project([corner[0] + px, corner[1] + py, corner[2] + 2.6]);
                        (stack.name.clone(), eye.place(mid), piece.level)
                    })
                    .collect();
                if grid.cell * eye.scale > 62. {
                    // Each under its own thing, once there is room for that.
                    let drop = grid.cell * 0.36 * eye.scale;
                    for (name, (x, y), on) in named {
                        tags.push(Text { size: 12.5, ..Text::name(name, (x, y + drop), on, theme) });
                    }
                } else if crowded && view.hover != Some(own.node) {
                    // All the names at once would hide the rooms, so only whose they are.
                    let many = eye.scale < 0.45 * larger || scene.shelves.len() > 6 && eye.scale < 0.9;
                    if let Some(host) = view.net.nodes.get(own.node).filter(|_| !many) {
                        let (w, d) = grid.size();
                        let at = eye.place(project([corner[0] + w, corner[1] + d, corner[2]]));
                        let on = level(own.node);
                        tags.push(Text {
                            rank: 2,
                            ..Text::name(host.name.clone(), (at.0, at.1 + 10.), on, theme)
                        });
                    }
                } else if eye.scale > 0.5 || view.hover == Some(own.node) {
                    // Otherwise beside the shelf, each with a line to its thing.
                    let right = own.mid[0] > scene.setting.house[0] * 0.5;
                    // Whoever has come to the strip is what one looks at then.
                    let aside = matches!(mishap, Some(Mishap::Cat(_) | Mishap::Cleaner(_)));
                    let things = things.get_or_insert_with(|| in_the_way(scene, eye, aside));
                    layers.push(Rc::new(callouts(
                        &brush,
                        named,
                        right,
                        larger,
                        things,
                        &mut columns,
                        &mut tags,
                    )));
                }
            }
        }
        if !out.is_empty() {
            layers.push(Rc::new(out));
        }
        // What a UPS says on its own display is drawn with it.
        if let What::Still(solid) = &item.what {
            for (node, _, _) in &view.tale.batteries {
                let left = view.tale.left(*node, view.clock).filter(|m| view.clock > 0.4 && m.is_finite());
                let Some(minutes) = left else {
                    continue;
                };
                let mut display = Vec::new();
                let pen = brush_of(&brush);
                if let Some(at) =
                    super::signs::display(&pen, solid, *node as u16, minutes, level(*node), &mut display)
                {
                    layers.push(Rc::new(display));
                    // On a small one nobody could read it from here.
                    if at.1 * eye.scale < 13. {
                        let (x, y) = eye.place(at.0);
                        tags.push(Text {
                            dot: Some(pen.ink(Tone::Warning)),
                            ..Text::name(
                                format!("{} min", nexmap_running::lasts::whole(minutes)),
                                (x - 6., y - 34.),
                                1.,
                                theme,
                            )
                        });
                    }
                }
            }
        }
    }
    if mishap == Some(Mishap::Storm)
        && let Some((_, at)) = scene.setting.line
    {
        let here = ease(arrived(ARRIVES * 0.6));
        // One stroke, that stays to be seen, and a second look at it as it comes.
        let struck = if since < ARRIVES * 0.75 {
            0.
        } else if (0.1..0.18).contains(&(since - ARRIVES)) {
            0.25
        } else {
            1.
        };
        let fall = if view.still { 0.3 } else { (view.pulse * 1.3).fract() };
        let state = vec![fine(here, 60.), fine(struck, 8.), fine(fall, 40.)];
        let to = [at[0] + 22., at[1] + 20., 34.];
        layers.push(
            kept.moving.get(&brush, STORM, state, &|_| Mood::DAY, || guests::storm(to, here, struck, fall)),
        );
    }
    for tag in &scene.tags {
        let Some(node) = view.net.nodes.get(tag.node) else { continue };
        if matches!(node.kind, Kind::Person(_)) {
            let on = level(tag.node);
            let (x, y) = eye.place(tag.at);
            tags.push(Text { rank: 0, ..Text::name(node.name.clone(), (x, y - 7.), on, theme) });
        }
    }
    // Which rooms these are comes first. What more there is, for whoever comes closer.
    for room in scene.setting.rooms.iter().filter(|r| !r.name.is_empty()) {
        let (x, y) = eye.place(nexmap_running::layout::door(room, scene.setting.house));
        let count = |n: usize, one: &str| match n {
            0 => None,
            1 => Some(format!("1 more {one}")),
            n => Some(format!("{n} more {one}s")),
        };
        let more: Vec<String> =
            count(room.more, "machine").into_iter().chain(count(room.unseen, "service")).collect();
        let more = match (more.is_empty(), eye.scale > 0.95) {
            (true, _) => String::new(),
            (_, true) => format!("  and {}", more.join(", ")),
            (_, false) => more.first().map(|m| format!("  and {m}")).unwrap_or_default(),
        };
        let muted = hsla(colour(Tone::Muted, 0., theme), 1.);
        let text = Text::name(format!("{}{more}", room.name), (x, y + 9.), 1., theme);
        let left = room.hi[1] >= scene.setting.house[1];
        tags.push(Text { left, colour: muted, rank: 1, size: 12., ..text });
    }
    for line in view.frame.iter().filter(|line| line.len() > 2) {
        let ring: Vec<Pt> = line.iter().chain(line.first()).copied().collect();
        let mut out = Vec::new();
        let ring = Shape::new(stroke(&ring, |_| 1.5 / eye.scale), Tone::Live);
        brush.fresh(&[ring], &|_| Mood::DAY, &mut out);
        layers.push(Rc::new(out));
    }
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        window.paint_layer(|window| layers.iter().for_each(|layer| paint_all(layer, window)));
        window.paint_layer(|window| {
            tags.iter_mut().for_each(|t| t.size *= larger);
            for tag in apart(tags) {
                tag.paint(bounds, window, cx);
            }
        });
    });
    if view.moves {
        // All of it, with what the screen takes to be told of so many shapes.
        let took = began.elapsed().as_secs_f32() * 1000.;
        kept.least = match took {
            t if t > 5.4 => kept.least.max(2.) * 1.25,
            t if t < 3.6 => kept.least * 0.93,
            _ => kept.least,
        }
        .clamp(2., 18.);
    }
}

/// Those that do not lie on another that matters more.
fn apart(mut tags: Vec<Text>) -> Vec<Text> {
    tags.sort_by_key(|t| t.rank);
    let mut boxes: Vec<[f32; 4]> = Vec::new();
    tags.retain(|tag| {
        let wide = tag.text.chars().count() as f32 * tag.size * 0.54;
        let left = match (tag.left, tag.ends) {
            (true, _) => tag.at.0,
            (_, true) => tag.at.0 - wide,
            _ => tag.at.0 - wide / 2.,
        };
        let own = [left, tag.at.1 - 5., left + wide, tag.at.1 + 5.];
        let free = !boxes.iter().any(|b| own[0] < b[2] && own[2] > b[0] && own[1] < b[3] && own[3] > b[1]);
        if free {
            boxes.push(own);
        }
        free
    });
    tags
}

/// Small lights that run along a cable, the way the power or the line goes.
fn flow(way: &nexmap_running::scene::Way, from: usize, to: usize, t: f32) -> Vec<Shape> {
    const GAP: f32 = 64.;
    let mut out = Vec::new();
    let mut run = 0.;
    let power = way.look == Cable::Power;
    let (speed, size) = if power { (46., 1.) } else { (90., 0.66) };
    for (i, pair) in way.points.windows(2).enumerate() {
        let long = (0..3).map(|k| (pair[1][k] - pair[0][k]).powi(2)).sum::<f32>().sqrt();
        if i >= from && i < to {
            let mut at = (t * speed - run).rem_euclid(GAP);
            while at < long {
                let end = (at + 5. * size).min(long);
                let on = |d: f32| {
                    project(std::array::from_fn(|k| pair[0][k] + (pair[1][k] - pair[0][k]) * d / long))
                };
                if end - at > 0.4 {
                    out.push(Shape::new(stroke(&[on(at), on(end)], |_| 1.7 * size), Tone::Glow));
                }
                at += GAP;
            }
        }
        run += long;
    }
    out
}

/// What names had better not cover: each thing with its box in the window and how much it
/// matters, and the box of the whole drawing.
struct Things {
    boxes: Vec<([f32; 4], f32)>,
    page: [f32; 4],
}

fn in_the_way(scene: &Scene, eye: Eye, guest: bool) -> Things {
    let placed = |[a, b, c, d]: [f32; 4]| {
        let ((x, y), (right, foot)) = (eye.place([a, b]), eye.place([c, d]));
        [x, y, right, foot]
    };
    let boxes = scene.items.iter().filter_map(|item| {
        let matters = match &item.what {
            What::Still(solid) if solid.shapes.iter().any(|s| s.owner != NOBODY) => 1.,
            What::Still(_) => 0.5,
            What::Person(_) | What::Shelf(_) => 1.,
            What::Guest if guest => 1.,
            _ => return None,
        };
        Some((placed(nexmap_running::scene::hull(item.lo, item.hi)), matters))
    });
    Things { boxes: boxes.collect(), page: placed(scene.bounds) }
}

/// How much two boxes have in common.
fn common(a: [f32; 4], b: [f32; 4]) -> f32 {
    (a[2].min(b[2]) - a[0].max(b[0])).max(0.) * (a[3].min(b[3]) - a[1].max(b[1])).max(0.)
}

impl Things {
    /// How far a column of names moves from where it would stand, so that it covers little and
    /// is still near what it names. The same for the same drawing, wherever that is moved to.
    fn aside(
        &self,
        column: [f32; 4],
        outward: f32,
        row: f32,
        taken: &[[f32; 4]],
        ends: &[(f32, f32)],
    ) -> (f32, f32) {
        // What a line crosses is only a little in the way, but there are many lines.
        let crossed = |from: (f32, f32), to: (f32, f32)| -> f32 {
            const STEPS: usize = 8;
            let long = (to.0 - from.0).hypot(to.1 - from.1);
            let on = |i: usize| {
                let t = (i as f32 + 0.5) / STEPS as f32;
                (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
            };
            let hit = |p: (f32, f32)| {
                let over = |b: &[f32; 4]| p.0 > b[0] && p.0 < b[2] && p.1 > b[1] && p.1 < b[3];
                self.boxes.iter().filter(|(b, _)| over(b)).map(|b| b.1).fold(0., f32::max)
            };
            (0..STEPS).map(|i| hit(on(i))).sum::<f32>() * long / STEPS as f32
        };
        let mut best = (f32::MAX, (0., 0.));
        for i in 0..14 {
            for k in -12_i16..=12 {
                let by = (outward * i as f32 * 24., f32::from(k) * row);
                let own = [column[0] + by.0, column[1] + by.1, column[2] + by.0, column[3] + by.1];
                let area = (own[2] - own[0]) * (own[3] - own[1]);
                let covered: f32 = self.boxes.iter().map(|(b, matters)| common(own, *b) * matters).sum();
                let names: f32 = taken.iter().map(|b| common(own, *b)).sum();
                let outside = area - common(own, self.page);
                let far = by.0.hypot(by.1) * (own[3] - own[1]).max(60.) * 0.12;
                let cost = covered + names * 20. + outside * 3. + far;
                if cost >= best.0 {
                    continue;
                }
                let near = if outward > 0. { own[0] } else { own[2] };
                let lines: f32 = [0, ends.len() / 2, ends.len().saturating_sub(1)]
                    .iter()
                    .filter_map(|n| Some((*n, *ends.get(*n)?)))
                    .map(|(n, end)| crossed(end, (near, own[1] + (n as f32 + 0.5) * row)))
                    .sum::<f32>()
                    / 3.
                    * ends.len() as f32;
                let cost = cost + lines * 6.;
                if cost < best.0 {
                    best = (cost, by);
                }
            }
        }
        best.1
    }
}

/// Names in a column beside a shelf, as on a drawing of parts: each with a line to its thing.
/// More than ten go on both sides.
fn callouts(
    brush: &Brush,
    mut named: Vec<(String, (f32, f32), f32)>,
    right: bool,
    larger: f32,
    things: &Things,
    columns: &mut Vec<[f32; 4]>,
    tags: &mut Vec<Text>,
) -> Drawn {
    let mut out = Drawn::new();
    let edge = |all: &[(String, (f32, f32), f32)], by: fn(f32, f32) -> f32, start: f32| {
        all.iter().fold(start, |e, n| by(e, n.1.0))
    };
    let (low, high) = (edge(&named, f32::min, f32::MAX), edge(&named, f32::max, f32::MIN));
    let top = named.iter().fold(f32::MAX, |e, n| e.min(n.1.1));
    let foot = named.iter().fold(f32::MIN, |e, n| e.max(n.1.1));
    named.sort_by(|a, b| a.1.0.total_cmp(&b.1.0));
    let split = if named.len() > 10 {
        named.len() / 2
    } else if right {
        0
    } else {
        named.len()
    };
    let rest = named.split_off(split);
    let muted = hsla(colour(Tone::Muted, 0., brush.theme), 0.75);
    for (mut side, right) in [(named, false), (rest, true)] {
        // From the top down, so that no two lines cross.
        side.sort_by(|a, b| a.1.1.total_cmp(&b.1.1));
        let row: f32 = 16. * larger;
        let tall = side.len().saturating_sub(1) as f32 * row;
        if side.is_empty() {
            continue;
        }
        let first = (top + foot - tall) / 2.;
        let x = if right { high + 40. } else { low - 40. };
        let letters = side.iter().map(|s| s.0.chars().count()).max().unwrap_or(0) as f32;
        let wide = letters * 6.2 * larger + 24.;
        let (a, b) = if right { (x, x + wide) } else { (x - wide, x) };
        let column = [a, first - row / 2., b, first + tall + row / 2.];
        let ends: Vec<(f32, f32)> = side.iter().map(|s| s.1).collect();
        let by = things.aside(column, if right { 1. } else { -1. }, row, columns, &ends);
        let (x, first) = (x + by.0, first + by.1);
        columns.push([column[0] + by.0, column[1] + by.1, column[2] + by.0, column[3] + by.1]);
        for (i, (name, at, on)) in side.into_iter().enumerate() {
            let y = first + i as f32 * row;
            let knee = if right { x - 9. } else { x + 9. };
            let mut path = PathBuilder::stroke(px(1.));
            let point = |x: f32, y: f32| brush.origin + point(px(x), px(y));
            path.move_to(point(x, y));
            path.line_to(point(knee, y));
            path.line_to(point(at.0, at.1));
            out.extend(path.build().ok().map(|path| (path, muted)));
            let text = Text {
                size: 11.,
                left: right,
                ..Text::name(name, (if right { x + 6. } else { x }, y), on, brush.theme)
            };
            let ground = Some(hsla(brush.theme.page(), 0.84));
            tags.push(Text { ends: !right, ground, ..text });
        }
    }
    out
}

/// What the signs need of the brush.
pub struct Pen<'a> {
    brush: &'a Brush,
    pub theme: Theme,
}

fn brush_of(brush: &Brush) -> Pen<'_> {
    Pen { brush, theme: brush.theme }
}

impl Pen<'_> {
    pub fn shapes(&self, shapes: &[Shape], out: &mut Drawn) {
        self.brush.fresh(shapes, &|_| Mood::DAY, out);
    }

    pub fn ink(&self, tone: Tone) -> Hsla {
        hsla(colour(tone, 0.5, self.theme), 1.)
    }
}

/// Words that face us, over the drawing.
pub struct Text {
    pub text: String,
    /// The middle, or the left when `left` is set.
    pub at: (f32, f32),
    pub size: f32,
    pub colour: Hsla,
    pub ground: Option<Hsla>,
    pub mono: bool,
    pub left: bool,
    /// It ends there instead.
    pub ends: bool,
    pub dot: Option<Hsla>,
    /// Where two lie on each other, the one with the lower number stays.
    pub rank: u8,
}

impl Text {
    fn name(text: String, at: (f32, f32), on: f32, theme: Theme) -> Self {
        let ink = hsla(colour(Tone::Ink, 0., theme), 1.);
        let bad = hsla(colour(Tone::Bad, 0., theme), 1. - on);
        Self {
            text,
            at,
            size: 11.,
            colour: ink.opacity(0.88),
            ground: Some(hsla(theme.page(), 0.6)),
            mono: false,
            left: false,
            ends: false,
            dot: (on < 0.9).then_some(bad),
            rank: 1,
        }
    }

    fn paint(self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let text = on_one_line(self.text);
        let run = TextRun {
            len: text.len(),
            font: Font {
                weight: FontWeight::MEDIUM,
                ..font(SharedString::new_static(if self.mono { MONO } else { SANS }))
            },
            color: self.colour,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window.text_system().shape_line(text, px(self.size), &[run], None);
        let height = px(self.size * 1.35);
        let dot = if self.dot.is_some() { px(9.) } else { px(0.) };
        let wide = line.width + dot;
        let left = if self.left {
            px(self.at.0)
        } else if self.ends {
            px(self.at.0) - wide - px(6.)
        } else {
            px(self.at.0) - wide / 2.
        };
        // A name at the edge stays whole, as long as what it names is in sight.
        let most = bounds.size.width - wide - px(8.);
        let left = if (px(0.)..bounds.size.width).contains(&px(self.at.0)) && most > px(8.) {
            left.clamp(px(8.), most)
        } else {
            left
        };
        let at = bounds.origin + point(left, px(self.at.1) - height / 2.);
        if let Some(ground) = self.ground {
            let area =
                Bounds { origin: at - point(px(5.), px(1.5)), size: size(wide + px(10.), height + px(3.)) };
            window.paint_quad(fill(area, ground).corner_radii(px(4.)));
        }
        if let Some(colour) = self.dot {
            let spot =
                Bounds { origin: at + point(px(0.), height / 2. - px(2.5)), size: size(px(5.), px(5.)) };
            window.paint_quad(fill(spot, colour).corner_radii(px(2.5)));
        }
        // A word that cannot be drawn is not worth failing a frame over.
        let _ = line.paint(at + point(dot, px(0.)), height, gpui_kit::TextAlign::Left, None, window, cx);
    }
}

/// Small pictures by which one, where, how large and on which page.
type Small = HashMap<(usize, [u32; 4], bool), Rc<Drawn>>;

thread_local! {
    static SMALL: RefCell<Small> = RefCell::default();
}

/// A drawing on its own, as large as fits. It is made once for each place.
pub fn vignette(
    which: usize,
    shapes: impl FnOnce() -> Vec<Shape>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let theme = if cx.theme().is_dark() { Theme::Dark } else { Theme::Light };
    let place = [bounds.origin.x, bounds.origin.y, bounds.size.width, bounds.size.height];
    let key = (which, place.map(|p| f32::from(p).to_bits()), theme == Theme::Dark);
    let known = SMALL.with_borrow(|all| all.get(&key).cloned());
    let drawn = known.unwrap_or_else(|| {
        let shapes = shapes();
        let all = shapes.iter().map(Shape::bounds).fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |a, b| {
            [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
        });
        let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        let scale = ((w - 24.) / (all[2] - all[0])).min((h - 14.) / (all[3] - all[1])).clamp(0.01, 4.);
        let at = (w / 2. - (all[0] + all[2]) / 2. * scale, h / 2. - (all[1] + all[3]) / 2. * scale);
        let brush = Brush {
            eye: Eye { scale, at },
            origin: bounds.origin,
            size: (w, h),
            theme,
            line: 0.8,
            moves: None,
        };
        let mut out = Vec::new();
        brush.fresh(&shapes, &|owner| Mood { level: f32::from(u8::from(owner != 0)), night: 0. }, &mut out);
        let made = Rc::new(out);
        SMALL.with_borrow_mut(|all| {
            // A window that is being resized would leave one behind at every size.
            if all.len() > 24 {
                all.clear();
            }
            all.insert(key, made.clone());
        });
        made
    });
    window.paint_layer(|window| paint_all(&drawn, window));
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Hsla, TestAppContext, component::ThemeMode, rgb};
    use nexmap_rack::faceplate::Material;
    use nexmap_running::page::plate;

    /// Names are to help with what is there, and not to hide it.
    #[test]
    fn names_go_where_they_cover_least() {
        let page = [0., 0., 1000., 800.];
        let own = [440., 300., 520., 500.];
        let clear = super::Things { boxes: vec![([100., 100., 200., 200.], 1.)], page };
        assert_eq!(clear.aside(own, 1., 16., &[], &[(400., 400.)]), (0., 0.), "nothing is in the way");
        let cupboard = [430., 250., 560., 520.];
        let full = super::Things { boxes: vec![(cupboard, 1.)], page };
        let moved = |taken: &[[f32; 4]]| {
            let by = full.aside(own, 1., 16., taken, &[(400., 400.)]);
            [own[0] + by.0, own[1] + by.1, own[2] + by.0, own[3] + by.1]
        };
        let first = moved(&[]);
        assert!(super::common(first, cupboard) < 1. && super::common(first, page) > 15_900., "{first:?}");
        assert!(super::common(moved(&[first]), first) < 1., "nor on names that are there already");
    }

    /// The racks here and in the rack designer are the same racks.
    #[gpui_kit::test]
    fn faceplates_have_the_colours_of_the_rack_designer(cx: &mut TestAppContext) {
        use Material::*;
        let all = [
            Plate, Steel, BackPlate, Ear, Screw, Recess, Vent, Fan, FanHub, DriveBay, Latch, Module, Handle,
            Screen, ScreenInk, Button, Accent, Bristle, Plastic, Jack, Cage, Coupler, Outlet, Contact,
            PortBlock,
        ];
        for (mode, dark) in [(ThemeMode::Dark, true), (ThemeMode::Light, false)] {
            cx.update(|cx| {
                gpui_kit::init(cx);
                crate::theme::init(mode, cx);
                let theirs = crate::rack::material_colours(&all, cx);
                for (material, colour) in all.iter().zip(theirs) {
                    let [r, g, b] = plate(*material, dark).map(u32::from);
                    assert_eq!(colour, Hsla::from(rgb(r << 16 | g << 8 | b)), "{material:?}, dark: {dark}");
                }
            });
        }
    }
}
