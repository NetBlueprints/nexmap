//! Draws the diagram. Only what the window shows is drawn, and detail that would
//! be too small to see is left out, so cost follows the screen, not the design.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

use gpui_kit::{
    App, BorderStyle, Bounds, Corners, FillOptions, FillRule, FontWeight, Hsla, PathBuilder, PathStyle,
    Pixels, SharedString, TextAlign, TextRun, TransformationMatrix, Window, component::ActiveTheme as _,
    fill, font, outline, point, px, rgb, size,
};
use nexmap_art::{Icon, Look as Art, VIEW, model};
use nexmap_model::{CanvasObject, Document, Id, ObjectContent, Point, Rect};
use nexmap_plan::{
    align::{Axis, Guide},
    blast::Blast,
    colour::{ColourBy, ColourView, LinePattern, Matches, Tag},
    reach::Reach,
};

use super::{
    analysis::RuleMarks,
    ink::Ink,
    moves::Marks,
    notes,
    pictures::{self, Pictures, Shown},
    scene::{LABEL_HEIGHT, LETTER, Node, Plane, Scene, Wire, Zone, along, widen},
    sprites::{Finish, Sprites},
    viewport::Viewport,
};
use crate::{
    helps::{Proposed, Shades, kept},
    settings,
    theme::{MONO, SANS, Signal},
};

/// Names are hidden below this zoom, where they could not be read.
const NAME_SCALE: f64 = 0.4;
const DETAIL_SCALE: f64 = 0.7;
const LABEL_SCALE: f64 = 0.6;
/// Ports are named from this zoom, and sooner on a link that is pointed at.
const PORT_SCALE: f64 = 1.6;

/// A stress test being shown.
#[derive(Clone)]
pub struct Stress {
    pub blast: Rc<Blast>,
    /// How dark each device is, 0 to 1. Those at 0 are left out.
    pub dark: Rc<HashMap<Id, f32>>,
}

/// Something laid over the diagram without changing it.
#[derive(Clone, Default)]
pub struct Overlay {
    pub colour: Option<Arc<ColourView>>,
    /// What the legend picked out. Everything else is dimmed.
    pub picked: Option<Rc<Matches>>,
    pub stress: Option<Stress>,
    pub route: Option<Rc<Reach>>,
    pub marks: Rc<RuleMarks>,
    /// Devices with tasks that are not done.
    pub tasked: Rc<HashSet<Id>>,
    /// Things to ring, with the colour of their status: added, changed.
    pub changed: Option<Rc<HashMap<Id, Hsla>>>,
    /// A change that is proposed: what would be new, and what it would keep going.
    pub proposed: Shades,
}

pub struct Look {
    pub document: Document,
    pub scene: Rc<Scene>,
    pub viewport: Viewport,
    pub selection: HashSet<Id>,
    pub hovered: Option<Id>,
    /// The device the keyboard is on.
    pub cursor: Option<Id>,
    /// A selection box being dragged, on the plane.
    pub marquee: Option<Rect>,
    pub lasso: Vec<Point>,
    /// A link being drawn: from a device to a point on the plane.
    pub connecting: Option<(Id, Point)>,
    /// A zone being drawn, on the flat drawing.
    pub drafting: Option<Rect>,
    pub guides: Vec<Guide>,
    /// Its name is being edited, so it is not drawn.
    pub editing: Option<Id>,
    pub overlay: Overlay,
    pub blueprint: bool,
    /// On their way in, and drawn over this by [`paint_layer`].
    pub hidden: Rc<HashSet<Id>>,
    /// Links on their way from the first device to the second, and how much of them there is.
    pub grows: Option<(Rc<HashSet<Id>>, f32)>,
    /// How much of the drawing is veiled.
    pub veiled: f32,
    pub marks: Marks,
}

impl Look {
    /// How much of a link of the path that is shown has been followed, 0 to 1.
    fn followed(&self, place: usize, links: usize) -> f32 {
        (links as f32 - self.marks.ahead - place as f32).clamp(0., 1.)
    }

    /// How much a device is dimmed, for what it is that the drawing says now.
    fn faint(&self, id: &Id) -> f32 {
        let overlay = &self.overlay;
        if let Some(stress) = &overlay.stress {
            return stress.dark.get(id).copied().unwrap_or(0.) * 0.66;
        }
        if let Some(route) = &overlay.route
            && !route.hops.is_empty()
        {
            return if self.hop(route, id).is_some() { 0. } else { 0.62 };
        }
        if !overlay.proposed.is_empty() {
            let is_lit = |shown: &Proposed| {
                let joined = || shown.links.iter().any(|(a, b)| a == id || b == id);
                shown.saved.contains(id) || shown.about.contains(id) || joined()
            };
            let dim = overlay.proposed.iter().filter(|(shown, _)| !is_lit(shown)).map(|(_, clear)| clear);
            return 0.62 * dim.sum::<f32>().min(1.);
        }
        if let Some(picked) = &overlay.picked {
            return if picked.devices.contains(id) { 0. } else { 0.78 };
        }
        0.
    }

    /// The place of a device on the path, once it has been reached.
    fn hop(&self, route: &Reach, id: &Id) -> Option<usize> {
        let at = route.hops.iter().position(|h| h.device == *id)?;
        (at == 0 || self.followed(at - 1, route.links.len()) >= 1.).then_some(at)
    }
}

/// Part of a drawing by itself, over the rest.
pub struct Part {
    pub only: Rc<HashSet<Id>>,
    /// The size of devices, where 1 is their own.
    pub scale: f32,
}

/// The colours of the page being drawn on.
#[derive(Clone, Copy)]
pub struct Paper {
    pub page: Hsla,
    pub ink: Hsla,
    pub muted: Hsla,
    pub spark: Hsla,
    pub bad: Hsla,
    pub good: Hsla,
    pub warning: Hsla,
    pub dark: bool,
    blueprint: bool,
}

impl Paper {
    pub fn of(blueprint: bool, cx: &App) -> Self {
        let theme = cx.theme();
        let signal = Signal::of(cx);
        if blueprint {
            let hex = |c: u32| Hsla::from(rgb(c));
            return Self {
                page: hex(0x10386e),
                ink: hex(0xf2f7ff),
                muted: hex(0xa9c4e8),
                spark: hex(0xffd166),
                bad: hex(0xff8fa3),
                good: hex(0x7ee2b8),
                warning: hex(0xffc06a),
                dark: true,
                blueprint,
            };
        }
        Self {
            page: theme.background,
            ink: theme.foreground,
            muted: theme.muted_foreground,
            spark: signal.spark,
            bad: signal.bad,
            good: signal.good,
            warning: signal.warning,
            dark: theme.is_dark(),
            blueprint,
        }
    }

    /// A colour from the design, made to show on this paper.
    fn tint(self, ink: Ink) -> Hsla {
        let colour = ink.on(self.dark);
        if self.blueprint { Hsla { l: colour.l.max(0.76), ..colour } } else { colour }
    }

    fn finish(self) -> Finish {
        match (self.blueprint, self.dark) {
            (true, _) => Finish::Blueprint,
            (_, true) => Finish::Dark,
            (_, false) => Finish::Light,
        }
    }
}

struct Pen<'a> {
    bounds: Bounds<Pixels>,
    view: Viewport,
    window: &'a mut Window,
}

#[derive(Clone, Copy)]
enum Dash {
    Solid,
    Dashed,
    Dotted,
}

/// The box that a line straight up or across fills.
fn straight(first: gpui_kit::Point<Pixels>, last: gpui_kit::Point<Pixels>, width: f32) -> Bounds<Pixels> {
    let (dx, dy) = ((last.x - first.x).abs(), (last.y - first.y).abs());
    let (corner, half) = (first.min(&last), px(width / 2.));
    if dx < dy {
        Bounds { origin: point(corner.x - half, corner.y), size: size(px(width), dy) }
    } else {
        Bounds { origin: point(corner.x, corner.y - half), size: size(dx, px(width)) }
    }
}

impl Pen<'_> {
    fn point(&self, p: Point) -> gpui_kit::Point<Pixels> {
        let p = self.view.to_screen(p);
        point(self.bounds.origin.x + px(p.x as f32), self.bounds.origin.y + px(p.y as f32))
    }

    fn rect(&self, r: Rect) -> Bounds<Pixels> {
        let scaled = |length: f64| px((length * self.view.scale) as f32);
        Bounds { origin: self.point(Point { x: r.x, y: r.y }), size: size(scaled(r.width), scaled(r.height)) }
    }

    fn line(&mut self, points: &[Point], width: f32, dash: Dash, colour: Hsla) {
        self.lines([points], width, dash, colour);
    }

    /// Draws lines of one style as a single shape, which costs far less than
    /// drawing each on its own.
    fn lines<'p>(
        &mut self,
        lines: impl IntoIterator<Item = &'p [Point]>,
        width: f32,
        dash: Dash,
        colour: Hsla,
    ) {
        // Small enough that one shape never holds too many corners to index.
        const MOST: usize = 4000;
        let start = || match dash {
            Dash::Solid => PathBuilder::stroke(px(width)),
            Dash::Dashed => PathBuilder::stroke(px(width)).dash_array(&[px(6.), px(4.)]),
            Dash::Dotted => PathBuilder::stroke(px(width)).dash_array(&[px(width.max(1.5)), px(3.5)]),
        };
        let solid = || {
            // Boxes that cross must add up, not cut holes in each other.
            PathBuilder::fill().with_style(PathStyle::Fill(FillOptions { fill_rule: FillRule::NonZero }))
        };
        // All of one colour, so it makes no difference what is over what. Said once for all
        // of them, that is much quicker than finding it out for each.
        let mut quads: Vec<Bounds<Pixels>> = Vec::new();
        // A box thinner than a dot of the screen is rounded to one or to none, and a link
        // that is not there is a lie. So it gets a whole dot, and less colour instead.
        let dot = 1. / self.window.scale_factor();
        let thick = width.max(dot);
        let thin = colour.opacity((width / dot).clamp(0.35, 1.));
        let mut shapes: Vec<PathBuilder> = Vec::new();
        let (mut path, mut count) = (start(), 0);
        let (mut boxes, mut boxed) = (solid(), 0);
        for line in lines {
            let Some((first, rest)) = line.split_first() else { continue };
            let first = self.point(*first);
            // Straight up or across is just a thin box, which costs next to nothing.
            // Tidy designs are mostly made of these.
            if let ([only], Dash::Solid) = (rest, dash) {
                let last = self.point(*only);
                let (dx, dy) = (f32::from(last.x - first.x).abs(), f32::from(last.y - first.y).abs());
                if dx < 0.05 || dy < 0.05 {
                    let area = straight(first, last, thick);
                    quads.push(area);
                    continue;
                }
            }
            if let ([only], Dash::Solid) = (rest, dash) {
                // A plain box along the line, which is quicker to outline than a stroke.
                let last = self.point(*only);
                let (dx, dy) = (f32::from(last.x - first.x), f32::from(last.y - first.y));
                let half = width / 2. / dx.hypot(dy).max(0.01);
                let side = point(px(-dy * half), px(dx * half));
                boxes.move_to(first + side);
                boxes.line_to(last + side);
                boxes.line_to(last - side);
                boxes.line_to(first - side);
                boxes.close();
                boxed += 4;
                if boxed > MOST {
                    let full = std::mem::replace(&mut boxes, solid());
                    boxed = 0;
                    shapes.push(full);
                }
                continue;
            }
            // From afar, each part of a line that turns square corners is such a box too,
            // a little longer so that the corners are whole.
            let square = |p: &[Point]| p[0].x == p[1].x || p[0].y == p[1].y;
            if width <= 1. && matches!(dash, Dash::Solid) && line.windows(2).all(square) {
                for part in line.windows(2) {
                    let (a, b) = (self.point(part[0]), self.point(part[1]));
                    let (dx, dy) = (f32::from(b.x - a.x), f32::from(b.y - a.y));
                    let half = width / 2. / dx.hypot(dy).max(0.01);
                    let (side, on) =
                        (point(px(-dy * half), px(dx * half)), point(px(dx * half), px(dy * half)));
                    boxes.move_to(a - on + side);
                    boxes.line_to(b + on + side);
                    boxes.line_to(b + on - side);
                    boxes.line_to(a - on - side);
                    boxes.close();
                    boxed += 4;
                }
                if boxed > MOST {
                    let full = std::mem::replace(&mut boxes, solid());
                    boxed = 0;
                    shapes.push(full);
                }
                continue;
            }
            path.move_to(first);
            for p in rest {
                path.line_to(self.point(*p));
            }
            count += line.len();
            if count > MOST {
                let full = std::mem::replace(&mut path, start());
                count = 0;
                shapes.push(full);
            }
        }
        if boxed > 0 {
            shapes.push(boxes);
        }
        if count > 0 {
            shapes.push(path);
        }
        self.window.paint_layer(|window| {
            for area in quads {
                window.paint_quad(fill(area, thin));
            }
            for path in shapes.into_iter().filter_map(|p| p.build().ok()) {
                window.paint_path(path, colour);
            }
        });
    }

    fn shape(&mut self, path: PathBuilder, colour: Hsla) {
        if let Ok(path) = path.build() {
            self.window.paint_path(path, colour);
        }
    }

    fn polygon(&mut self, points: &[Point], colour: Hsla) {
        let mut path = PathBuilder::fill();
        let points: Vec<_> = points.iter().map(|p| self.point(*p)).collect();
        path.add_polygon(&points, true);
        self.shape(path, colour);
    }

    /// Text on one line, on a clear ground. `at` is the middle of its top edge.
    fn text(&mut self, text: SharedString, at: gpui_kit::Point<Pixels>, style: Type, cx: &mut App) {
        if text.is_empty() {
            return;
        }
        let mut face = font(if style.mono { MONO } else { SANS });
        face.weight = style.weight;
        let run = TextRun {
            len: text.len(),
            font: face,
            color: style.colour,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = self.window.text_system().shape_line(text, style.size, &[run], None);
        let height = style.size * 1.4;
        let origin = match style.align {
            TextAlign::Center => point(at.x - line.width / 2., at.y),
            _ => at,
        };
        if let Some(ground) = style.ground {
            let ground_area = Bounds { origin, size: size(line.width, height) }.dilate(px(2.));
            self.window.paint_quad(fill(ground_area, ground).corner_radii(px(2.)));
        }
        // Text that cannot be drawn is not worth failing a frame over.
        let _ = line.paint(origin, height, TextAlign::Left, None, self.window, cx);
    }
}

#[derive(Clone, Copy)]
struct Type {
    size: Pixels,
    colour: Hsla,
    mono: bool,
    weight: FontWeight,
    align: TextAlign,
    ground: Option<Hsla>,
}

/// How a link is drawn. Links that look the same are drawn together, and those
/// that sort last are drawn on top.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Stroke {
    layer: Layer,
    /// Nothing sorts before something, so a wash goes under its lines.
    ink: Option<Ink>,
    pattern: u8,
    /// Hundredths of a pixel.
    width: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Layer {
    Faint,
    Plain,
    Hovered,
    Rerouted,
    Chosen,
    Route,
}

pub fn paint(
    look: &Look,
    sprites: &mut Sprites,
    pictures: &Rc<RefCell<Pictures>>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let paper = Paper::of(look.blueprint, cx);
    sprites.begin(paper.finish(), window, cx);
    let scene = &*look.scene;
    let zoom = look.viewport.scale;
    let visible = look.viewport.visible(bounds.size.width.into(), bounds.size.height.into());

    window.paint_quad(fill(bounds, paper.page));
    let mut pen = Pen { bounds, view: look.viewport, window };
    if paper.blueprint {
        ruled(&mut pen, paper);
    } else {
        let strength = settings::with(cx, |s| s.grid.strength());
        if strength > 0. {
            grid(&mut pen, scene.plane, paper.muted.opacity(strength));
        }
    }

    for card in scene.cards.iter().filter(|c| c.picture && c.area.intersects(&visible)) {
        let area = pen.rect(card.area);
        let object = look.document.objects.get(card.id.as_str());
        if let Some(ObjectContent::Image { href, opacity }) = object.map(|o| &o.content) {
            match pictures::show(pictures, &look.document, &card.id, href, pen.window, cx) {
                Shown::Picture(image) => {
                    let _ = pen.window.paint_image(area, area, Corners::default(), image, 0, false);
                    let veil = 1. - opacity.unwrap_or(1.).clamp(0., 1.) as f32;
                    pen.window.paint_quad(fill(area, paper.page.opacity(veil)));
                }
                shown => {
                    pen.window.paint_quad(outline(area, paper.muted.opacity(0.5), BorderStyle::Dashed));
                    if matches!(shown, Shown::Refused(_)) {
                        not_shown(&mut pen, area, paper, cx);
                    }
                }
            }
        }
        if look.selection.contains(&card.id) {
            pen.window.paint_quad(outline(area, paper.spark, BorderStyle::Solid));
        }
        // Always there, because a locked picture is drawn over and a loose one moves.
        let on_locked = |o: &CanvasObject| {
            o.locked == Some(true) || look.document.layers.get(o.layer_id.as_str()).is_some_and(|l| l.locked)
        };
        if object.is_some_and(on_locked) {
            padlock(&mut pen, area.inset(px(6.)), px(16.), paper.muted, cx);
        }
    }
    let here = |id: &Id| !look.hidden.contains(id);
    for zone in scene.zones.iter().filter(|z| widen(z.area, 4.).intersects(&visible) && here(&z.id)) {
        paint_zone(&mut pen, zone, look, paper, cx);
    }

    let faint = |id: &Id| look.faint(id);

    paint_wires(&mut pen, look, None, &visible, paper, cx);

    for (shown, clear) in &look.overlay.proposed {
        paint_proposed(&mut pen, shown, *clear, scene, sprites, paper, cx);
    }

    if let Some((from, to)) = &look.connecting
        && let Some(node) = scene.node(from)
    {
        pen.line(&[node.tile.center(), *to], 2., Dash::Solid, paper.spark);
        let dot = Bounds::centered_at(pen.point(*to), size(px(8.), px(8.)));
        pen.window.paint_quad(fill(dot, paper.spark).corner_radii(px(4.)));
    }

    let named = zoom >= NAME_SCALE;
    let on_screen = |n: &&Node| if named { n.covers() } else { n.tile }.intersects(&visible);
    // From afar, with nothing to say about most devices, their models are drawn in one go.
    let plain = look.overlay.colour.is_none()
        && look.overlay.picked.is_none()
        && look.overlay.stress.is_none()
        && look.overlay.proposed.is_empty()
        && look.overlay.route.is_none();
    let marked = |n: &Node| {
        look.selection.contains(&n.id)
            || look.hovered.as_ref() == Some(&n.id)
            || look.cursor.as_ref() == Some(&n.id)
            || look.overlay.changed.as_ref().is_some_and(|c| c.contains_key(&n.id))
    };
    let together = plain && zoom < FAR;
    if together {
        let places: Vec<(Art, Bounds<Pixels>)> = scene
            .nodes
            .iter()
            .filter(on_screen)
            .filter(|n| !marked(n) && here(&n.id))
            .map(|n| (n.art, pen.rect(n.tile)))
            .collect();
        let window = &mut *pen.window;
        window.paint_layer(|window| {
            for (art, area) in places {
                match sprites.get(art, area.size.width.into(), window, cx) {
                    Some(image) => {
                        let _ = window.paint_image(area, area, Corners::default(), image, 0, false);
                    }
                    None => window.paint_quad(fill(area.inset(area.size.width * 0.2), paper.muted)),
                }
            }
        });
    }
    for node in scene.nodes.iter().filter(on_screen).filter(|n| (!together || marked(n)) && here(&n.id)) {
        paint_node(&mut pen, node, 1., look, sprites, paper, cx);
    }
    if named && look.overlay.stress.is_none() {
        rule_marks(&mut pen, look, &visible, paper, &faint);
        task_marks(&mut pen, look, &visible, paper, &faint);
    }

    for card in scene.cards.iter().filter(|c| !c.picture) {
        if let Some(object) = look.document.objects.get(card.id.as_str())
            && (card.points_at.is_some() || card.area.intersects(&visible))
            && here(&card.id)
        {
            let chosen = look.selection.contains(&card.id);
            paint_note(
                &mut pen,
                card,
                &object.content,
                chosen,
                look.editing.as_ref() == Some(&card.id),
                paper,
                cx,
            );
        }
    }

    if let Some(ring) = look.marks.ring.filter(|_| look.cursor.is_some() && scene.plane == Plane::Flat) {
        let ring = pen.rect(ring);
        keyboard_ring(&mut pen, ring, paper);
    }
    if let Some((id, clear, left)) = &look.marks.joins
        && let Some(node) = scene.node(id)
    {
        // Says which device the link will hold on to when the button is let go.
        let area = pen.rect(node.tile).dilate(px(3. + 8. * left));
        let line = paper.spark.opacity(*clear);
        pen.window.paint_quad(fill(area, line.opacity(0.1)).corner_radii(px(7.)));
        pen.window
            .paint_quad(outline(area, line, BorderStyle::Solid).corner_radii(px(7.)).border_widths(px(2.)));
    }
    if paper.blueprint {
        sheet(&mut pen, look, paper, cx);
    }
    if look.veiled > 0. {
        pen.window.paint_layer(|window| window.paint_quad(fill(bounds, paper.page.opacity(look.veiled))));
    }
    for guide in &look.guides {
        paint_guide(&mut pen, scene.plane, guide, paper.spark);
    }
    if let Some(area) = look.drafting {
        let corners = scene.plane.corners(area);
        pen.polygon(&corners, paper.spark.opacity(0.08));
        pen.line(
            &[corners[0], corners[1], corners[2], corners[3], corners[0]],
            1.,
            Dash::Dashed,
            paper.spark,
        );
    }
    if let Some(area) = look.marquee {
        let area = pen.rect(area);
        pen.window.paint_quad(fill(area, paper.spark.opacity(0.08)));
        pen.window.paint_quad(outline(area, paper.spark, BorderStyle::Solid));
    }
    if look.lasso.len() > 2 {
        pen.polygon(&look.lasso, paper.spark.opacity(0.08));
        pen.line(&look.lasso, 1.5, Dash::Dashed, paper.spark);
    }
}

/// Draws a few things of a design by themselves, as they come or go. The element around it
/// says how clearly.
pub fn paint_layer(
    look: &Look,
    part: &Part,
    sprites: &mut Sprites,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let paper = Paper::of(look.blueprint, cx);
    let scene = &*look.scene;
    let visible = look.viewport.visible(bounds.size.width.into(), bounds.size.height.into());
    let mut pen = Pen { bounds, view: look.viewport, window };
    for zone in scene.zones.iter().filter(|z| part.only.contains(&z.id)) {
        paint_zone(&mut pen, zone, look, paper, cx);
    }
    paint_wires(&mut pen, look, Some(part), &visible, paper, cx);
    // The devices at the other ends too, or the links would lie over them until all is there.
    let ends: HashSet<usize> =
        scene.wires.iter().filter(|w| part.only.contains(&w.id)).flat_map(|w| [w.from, w.to]).collect();
    for (i, node) in scene.nodes.iter().enumerate().filter(|(_, n)| n.covers().intersects(&visible)) {
        let own = part.only.contains(&node.id);
        if own || ends.contains(&i) {
            paint_node(&mut pen, node, if own { part.scale } else { 1. }, look, sprites, paper, cx);
        }
    }
    for card in scene.cards.iter().filter(|c| part.only.contains(&c.id)) {
        if let Some(object) = look.document.objects.get(card.id.as_str()) {
            let (chosen, editing) =
                (look.selection.contains(&card.id), look.editing.as_ref() == Some(&card.id));
            paint_note(&mut pen, card, &object.content, chosen, editing, paper, cx);
        }
    }
}

/// A device with its ring, its name and its signs.
fn paint_node(
    pen: &mut Pen,
    node: &Node,
    scale: f32,
    look: &Look,
    sprites: &mut Sprites,
    paper: Paper,
    cx: &mut App,
) {
    let area = pen.rect(node.tile);
    let chosen = look.selection.contains(&node.id);
    let tag = look.overlay.colour.as_ref().and_then(|c| c.devices.get(&node.id));
    if let Some(tag) = tag {
        plate(pen, tag, area, paper);
    }
    let kept = kept(&look.overlay.proposed, &node.id);
    if kept > 0. {
        let around = area.dilate(px(3.));
        pen.window.paint_quad(fill(around, paper.good.opacity(0.14 * kept)).corner_radii(px(5.)));
        pen.window
            .paint_quad(outline(around, paper.good.opacity(kept), BorderStyle::Solid).corner_radii(px(5.)));
    }
    ring(pen, node, look, paper);
    let model = area.inset(area.size.width * ((1. - scale) / 2.));
    // The picture for its full size, so that nothing has to be drawn on the way there.
    match sprites.get(node.art, area.size.width.into(), pen.window, cx) {
        Some(image) => {
            let _ = pen.window.paint_image(model, model, Corners::default(), image, 0, false);
        }
        None => pen.window.paint_quad(fill(model.inset(area.size.width * 0.2), paper.muted)),
    }
    let veil = look.faint(&node.id);
    if veil > 0. {
        pen.window.paint_quad(fill(area.dilate(px(1.)), paper.page.opacity(veil)));
    }
    if pen.view.scale >= NAME_SCALE {
        words(pen, node, area, tag, look, paper, 1. - veil * 0.7, cx);
    }
    marks(pen, node, area, chosen, look, paper, cx);
}

/// What a proposed change would add, in dashes: it is not there yet. The devices are drawn over
/// the ends of its links.
fn paint_proposed(
    pen: &mut Pen,
    shown: &Proposed,
    clear: f32,
    scene: &Scene,
    sprites: &mut Sprites,
    paper: Paper,
    cx: &mut App,
) {
    let new = shown.device.as_ref().and_then(|device| scene.ghost(device));
    let middle = |id: &Id| {
        let node = new.as_ref().filter(|node| node.id == *id).or_else(|| scene.node(id));
        node.map(|node| node.tile.center())
    };
    let ends = shown.links.iter().filter_map(|(a, b)| Some([middle(a)?, middle(b)?]));
    for line in ends {
        // Clear of the links that are there and run the same way.
        pen.line(&line, 7., Dash::Solid, paper.page.opacity(0.8 * clear));
        pen.line(&line, 2.5, Dash::Dashed, paper.spark.opacity(clear));
    }
    let Some(node) = new else { return };
    let area = pen.rect(node.tile);
    pen.window.paint_quad(fill(area.dilate(px(3.)), paper.page.opacity(clear)).corner_radii(px(5.)));
    if let Some(image) = sprites.get(node.art, area.size.width.into(), pen.window, cx) {
        let _ = pen.window.paint_image(area, area, Corners::default(), image, 0, false);
    }
    // Half there, and less while it comes or goes.
    pen.window
        .paint_quad(fill(area.dilate(px(3.)), paper.page.opacity(1. - 0.65 * clear)).corner_radii(px(5.)));
    pen.window.paint_quad(
        outline(area.dilate(px(3.)), paper.spark.opacity(clear), BorderStyle::Dashed)
            .border_widths(px(1.5))
            .corner_radii(px(5.)),
    );
    if pen.view.scale >= NAME_SCALE {
        let size = px((12. * pen.view.scale).clamp(9., 24.) as f32);
        let style = Type {
            size,
            colour: paper.spark.opacity(clear),
            mono: false,
            weight: FontWeight::MEDIUM,
            align: TextAlign::Center,
            ground: Some(paper.page.opacity(0.88 * clear)),
        };
        pen.text(node.name.clone(), point(area.center().x, area.bottom() + px(5.)), style, cx);
    }
}

/// The first part of a path, as long as this share of it.
pub fn first_part(path: &[Point], share: f64) -> Vec<Point> {
    let length = |p: &[Point]| (p[0].x - p[1].x).hypot(p[0].y - p[1].y);
    let mut left = path.windows(2).map(length).sum::<f64>() * share.clamp(0., 1.);
    let mut out: Vec<Point> = path.first().copied().into_iter().collect();
    for leg in path.windows(2) {
        let long = length(leg);
        if left < long {
            let t = left / long;
            out.push(Point {
                x: leg[0].x + (leg[1].x - leg[0].x) * t,
                y: leg[0].y + (leg[1].y - leg[0].y) * t,
            });
            break;
        }
        out.push(leg[1]);
        left -= long;
    }
    out
}

/// Draws the links: those that are not hidden, or, for a part, only its own.
fn paint_wires(pen: &mut Pen, look: &Look, part: Option<&Part>, visible: &Rect, paper: Paper, cx: &mut App) {
    let (scene, overlay) = (&*look.scene, &look.overlay);
    let zoom = look.viewport.scale;
    let thick = (zoom as f32).clamp(0.6, 2.);
    let route: HashMap<&Id, usize> =
        overlay.route.iter().flat_map(|r| &r.links).enumerate().map(|(i, id)| (id, i)).collect();
    let layer = |wire: &Wire| {
        if look.selection.contains(&wire.id) {
            return Layer::Chosen;
        }
        if !route.is_empty() {
            let followed = route.get(&wire.id).is_some_and(|at| look.followed(*at, route.len()) >= 1.);
            return if followed { Layer::Route } else { Layer::Faint };
        }
        if let Some(stress) = &overlay.stress {
            return match () {
                () if stress.blast.dead_links.contains(&wire.id) => Layer::Faint,
                () if stress.blast.rerouted.contains(&wire.id) => Layer::Rerouted,
                () => Layer::Plain,
            };
        }
        if overlay.picked.as_ref().is_some_and(|p| !p.links.contains(&wire.id)) {
            return Layer::Faint;
        }
        if look.hovered.as_ref() == Some(&wire.id) { Layer::Hovered } else { Layer::Plain }
    };

    let here = |id: &Id| part.map_or_else(|| !look.hidden.contains(id), |part| part.only.contains(id));
    let drawn = || scene.wires.iter().enumerate().filter(|(_, w)| w.area.intersects(visible) && here(&w.id));
    if let Some((ids, share)) = &look.grows {
        // Its colours and names come with the whole of it.
        for wire in scene.wires.iter().filter(|w| ids.contains(&w.id)) {
            let ink = if look.selection.contains(&wire.id) { paper.spark } else { paper.muted };
            let ink = wire.ink.map_or(ink, |own| paper.tint(own));
            let path = first_part(&wire.path, (*share).into());
            pen.line(&path, wire.width as f32 * thick + 0.6, Dash::Solid, ink);
        }
    }
    let mut strokes: BTreeMap<Stroke, Vec<&[Point]>> = BTreeMap::new();
    let mut heads = Vec::new();
    for (_, wire) in drawn() {
        let layer = layer(wire);
        let width = (wire.width as f32 * thick * 100.) as u32;
        let tag = overlay.colour.as_ref().map(|c| c.links.get(&wire.id));
        let coloured = !matches!(layer, Layer::Chosen | Layer::Route | Layer::Rerouted);
        let own = if coloured { wire.ink } else { None };
        let (ink, pattern) = match tag {
            // While a view is on, it replaces the colours people chose.
            Some(tag) => match tag.and_then(|t| t.marks.first()).filter(|_| coloured) {
                Some(mark) => (Some(Ink::from(mark.style)), pattern(mark.style.line)),
                None => (None, u8::from(wire.dashed)),
            },
            None => (own, u8::from(wire.dashed)),
        };
        let extra = match layer {
            Layer::Route | Layer::Rerouted => 120,
            Layer::Chosen | Layer::Hovered => 60,
            _ if ink.is_some() && tag.is_some() => 80,
            _ => 0,
        };
        let stroke = Stroke { layer, ink, pattern, width: width + extra };
        if wire.strands.is_empty() || tag.is_some() {
            strokes.entry(stroke).or_default().push(&wire.path);
        } else {
            // A selected bundle keeps its colours, over a band that shows it is selected.
            if !coloured {
                let band = (wire.strands.len() as f64 * 5. * zoom * 100.) as u32 + 600;
                let band = Stroke { ink: None, pattern: BAND, width: band, ..stroke };
                strokes.entry(band).or_default().push(&wire.path);
            }
            for strand in &wire.strands {
                let ink = Some(strand.ink);
                strokes.entry(Stroke { ink, ..stroke }).or_default().push(&strand.path);
            }
        }
        if zoom > 0.3 {
            heads.extend(wire.heads.iter().map(|h| (*h, stroke)));
        }
    }
    let colour = |s: &Stroke| {
        if s.pattern == BAND {
            return paper.spark.opacity(0.22);
        }
        if let (Layer::Chosen | Layer::Route, Some(ink)) = (s.layer, s.ink) {
            return paper.tint(ink);
        }
        let base = match s.layer {
            Layer::Chosen | Layer::Route => return paper.spark,
            Layer::Rerouted => return paper.good,
            Layer::Hovered => paper.ink,
            _ => paper.muted.opacity(0.75),
        };
        let colour = s.ink.map_or(base, |ink| paper.tint(ink));
        if s.layer == Layer::Faint { colour.opacity(0.22) } else { colour }
    };
    for (stroke, lines) in &strokes {
        let dash = match stroke.pattern {
            1 => Dash::Dashed,
            2 => Dash::Dotted,
            _ => Dash::Solid,
        };
        pen.lines(lines.iter().copied(), stroke.width as f32 / 100., dash, colour(stroke));
    }
    for ((tip, behind), stroke) in heads {
        arrow(pen, tip, behind, stroke.width as f32 / 100., colour(&stroke));
    }
    if look.marks.ahead > 0.
        && let Some(path) = &overlay.route
    {
        // The link that is being followed now, from the device it was reached from.
        for (_, wire) in drawn() {
            let Some(at) = route.get(&wire.id).copied() else { continue };
            let share = look.followed(at, route.len());
            if share > 0. && share < 1. {
                let mut line = wire.path.clone();
                if path.hops.get(at).is_some_and(|h| scene.nodes[wire.from].id != h.device) {
                    line.reverse();
                }
                let line = first_part(&line, share.into());
                pen.line(&line, wire.width as f32 * thick + 1.2, Dash::Solid, paper.spark);
            }
        }
    }

    if zoom < LABEL_SCALE {
        return;
    }
    let (link_names, ports) = settings::with(cx, |s| (s.show_link_names, s.show_ports));
    let labels = scene.labels();
    let size = px((10.5 * zoom).clamp(8., 16.) as f32);
    let (thin, clear) = (paper.muted, paper.page.opacity(0.92));
    for (i, wire) in drawn() {
        let layer = layer(wire);
        // What is dimmed says nothing, so that what is picked out can be read.
        if layer == Layer::Faint {
            continue;
        }
        let strong = matches!(layer, Layer::Chosen | Layer::Hovered | Layer::Route);
        let style = Type {
            size,
            colour: if strong { paper.ink } else { thin },
            mono: true,
            weight: FontWeight::NORMAL,
            align: TextAlign::Center,
            ground: Some(clear),
        };
        let room = labels.get(i).copied().flatten();
        let place = room.filter(|_| link_names).or_else(|| strong.then(|| along(&wire.path, 0.5)));
        if let (Some(label), Some(at)) = (&wire.label, place) {
            let area = Rect {
                x: at.x - label.chars().count() as f64 * LETTER / 2.,
                y: at.y - LABEL_HEIGHT / 2.,
                width: 0.,
                height: LABEL_HEIGHT,
            };
            let mut middle = pen.point(at);
            middle.y = pen.rect(area).origin.y;
            pen.text(label.clone(), middle, style, cx);
        }
        // The kind of cable in words, so that it is told without the colour.
        let cable = overlay.colour.as_ref().filter(|c| c.by == ColourBy::Cable);
        if let Some(mark) = cable.and_then(|c| c.links.get(&wire.id)?.marks.first()) {
            // Off the middle where the link's own label is.
            let t = if wire.label.is_some() && place.is_some() { 0.3 } else { 0.5 };
            let mut at = pen.point(along(&wire.path, t));
            at.y -= size * 0.7;
            let ink = if strong { paper.ink } else { paper.tint(Ink::from(mark.style)) };
            pen.text(mark.text.clone().into(), at, Type { colour: ink, ..style }, cx);
        }
        if overlay.colour.is_none() {
            let half = wire.strands.len().div_ceil(2).max(1) as f64;
            for (n, strand) in wire.strands.iter().enumerate() {
                // Spread along the line, leaving the middle for the link's own label.
                let step = (n / 2) as f64 / half * 0.2;
                let t = if n % 2 == 0 { 0.36 - step } else { 0.64 + step };
                let mut at = pen.point(along(&strand.path, t));
                at.y -= size * 0.7;
                pen.text(strand.label.clone(), at, Type { colour: paper.tint(strand.ink), ..style }, cx);
            }
        }
        if !strong && (zoom < PORT_SCALE || !ports) {
            continue;
        }
        let length: f64 = wire.path.windows(2).map(|p| (p[0].x - p[1].x).hypot(p[0].y - p[1].y)).sum();
        // Port names need room between the two devices.
        let named_strands = overlay.colour.is_none() && !wire.strands.is_empty();
        if length < if named_strands { 460. } else { 190. } {
            continue;
        }
        let near = (scene.nodes[wire.from].tile.width * 0.5 + 30.) / length;
        for (port, t) in wire.ports.iter().zip([near, 1. - near]) {
            if let Some(port) = port {
                let mut at = pen.point(along(&wire.path, t.clamp(0., 1.)));
                at.y -= size * 0.7;
                pen.text(port.clone(), at, Type { size: size * 0.92, ..style }, cx);
            }
        }
    }
}

/// Below this, a device is a few pixels large.
const FAR: f64 = 0.12;

/// The wide wash under a selected bundle of VLAN lines.
const BAND: u8 = 9;

fn pattern(line: LinePattern) -> u8 {
    match line {
        LinePattern::Solid => 0,
        LinePattern::Dashed => 1,
        LinePattern::Dotted => 2,
    }
}

fn arrow(pen: &mut Pen, tip: Point, behind: Point, width: f32, colour: Hsla) {
    let (tip, behind) = (pen.point(tip), pen.point(behind));
    let (dx, dy) = (f32::from(tip.x - behind.x), f32::from(tip.y - behind.y));
    let length = dx.hypot(dy);
    if length < 1. {
        return;
    }
    let (dx, dy, long) = (dx / length, dy / length, 5. + width * 2.6);
    let back = point(tip.x - px(dx * long), tip.y - px(dy * long));
    let half = long * 0.45;
    let mut path = PathBuilder::fill();
    path.move_to(tip);
    path.line_to(point(back.x - px(dy * half), back.y + px(dx * half)));
    path.line_to(point(back.x + px(dy * half), back.y - px(dx * half)));
    path.close();
    pen.shape(path, colour);
}

/// The tinted plate behind a device in a coloured view, with a stripe a group.
fn plate(pen: &mut Pen, tag: &Tag, area: Bounds<Pixels>, paper: Paper) {
    let Some(first) = tag.marks.first() else { return };
    let ink = |style: nexmap_plan::colour::GroupStyle| paper.tint(style.into());
    let area = area.dilate(px(2.));
    pen.window.paint_quad(fill(area, ink(first.style).opacity(0.14)).corner_radii(px(4.)));
    let style = if first.style.line == LinePattern::Solid { BorderStyle::Solid } else { BorderStyle::Dashed };
    pen.window.paint_quad(outline(area, ink(first.style).opacity(0.75), style).corner_radii(px(4.)));
    if tag.marks.len() > 1 {
        let wide = area.size.width / tag.marks.len() as f32;
        for (i, mark) in tag.marks.iter().enumerate() {
            let stripe = Bounds {
                origin: point(area.left() + wide * i as f32, area.bottom() - px(3.)),
                size: size(wide, px(3.)),
            };
            pen.window.paint_quad(fill(stripe, ink(mark.style)));
        }
    }
}

/// The outline of a device that is selected, pointed at or under the keyboard.
fn ring(pen: &mut Pen, node: &Node, look: &Look, paper: Paper) {
    let chosen = look.selection.contains(&node.id);
    let cursor = look.cursor.as_ref() == Some(&node.id);
    let hovered = look.hovered.as_ref() == Some(&node.id);
    let changed = look.overlay.changed.as_ref().and_then(|c| c.get(&node.id)).copied();
    if !(chosen || hovered || cursor || changed.is_some()) {
        return;
    }
    let clear = match &look.marks.fresh {
        Some((ids, clear)) if chosen && ids.contains(&node.id) => *clear,
        _ => 1.,
    };
    let (line, wash) = match (chosen, changed) {
        (true, _) => (paper.spark.opacity(clear), 0.1),
        (_, Some(colour)) => (colour, 0.08),
        _ => (paper.muted.opacity(0.5), 0.),
    };
    if look.scene.plane == Plane::Iso {
        // On the floor, the ring lies flat under the device.
        let foot = model(node.art, nexmap_art::Detail::Low).foot;
        let unit = node.tile.width / f64::from(VIEW);
        let corners = foot.map(|[x, y]| Point {
            x: node.tile.x + f64::from(x) * unit,
            y: node.tile.y + f64::from(y) * unit,
        });
        pen.polygon(&corners, line.opacity(wash));
        let closed = [corners[0], corners[1], corners[2], corners[3], corners[0]];
        pen.line(&closed, if chosen { 2. } else { 1.25 }, Dash::Solid, line);
        return;
    }
    let area = pen.rect(node.tile);
    // One box, as there can be thousands of them.
    pen.window.paint_quad(
        fill(area, line.opacity(wash)).corner_radii(px(4.)).border_widths(px(1.)).border_color(line),
    );
    if cursor && !chosen && look.marks.ring.is_none() {
        keyboard_ring(pen, area, paper);
    }
}

fn keyboard_ring(pen: &mut Pen, area: Bounds<Pixels>, paper: Paper) {
    pen.window
        .paint_quad(outline(area.dilate(px(3.)), paper.spark, BorderStyle::Dashed).corner_radii(px(6.)));
}

/// Says in the place of a picture that it is there and cannot be shown.
fn not_shown(pen: &mut Pen, area: Bounds<Pixels>, paper: Paper, cx: &mut App) {
    let (big, small) = (px(12.), px(11.));
    // From afar the outline has to do.
    if area.size.width < px(250.) || area.size.height < px(60.) {
        return;
    }
    let style = Type {
        size: big,
        colour: paper.muted,
        mono: false,
        weight: FontWeight::MEDIUM,
        align: TextAlign::Center,
        ground: None,
    };
    let at = point(area.center().x, area.center().y - px(17.));
    pen.text("This picture cannot be shown".into(), at, style, cx);
    let style = Type { size: small, weight: FontWeight::NORMAL, ..style };
    pen.text("It stays in the project as it is.".into(), at + point(px(0.), px(18.)), style, cx);
}

#[allow(clippy::too_many_arguments)]
fn words(
    pen: &mut Pen,
    node: &Node,
    area: Bounds<Pixels>,
    tag: Option<&Arc<Tag>>,
    look: &Look,
    paper: Paper,
    strength: f32,
    cx: &mut App,
) {
    let zoom = pen.view.scale;
    let (scale, addresses) = settings::with(cx, |s| (s.name_size.scale(), s.show_addresses));
    let height = px((12. * scale * zoom).clamp(9., 24.) as f32);
    let mut at = point(area.center().x, area.bottom() + px(3.));
    if node.raised > 0. {
        // Above the device, on a line down to it.
        let foot = area.top() + area.size.height * 0.12;
        let lines = if tag.is_some() || (zoom >= DETAIL_SCALE && addresses && node.detail.is_some()) {
            2.7
        } else {
            1.5
        };
        at.y = area.top() - px((node.raised * zoom) as f32) - height * lines;
        let stem = Bounds {
            origin: point(at.x, at.y + height * lines),
            size: size(px(1.), foot - at.y - height * lines),
        };
        pen.window.paint_quad(fill(stem, paper.muted.opacity(0.55 * strength)));
    }
    // Links run behind the name, so give it a clear ground.
    let style = Type {
        size: height,
        colour: paper.ink.opacity(strength),
        mono: false,
        weight: FontWeight::NORMAL,
        align: TextAlign::Center,
        ground: Some(paper.page.opacity(0.88)),
    };
    if look.editing.as_ref() != Some(&node.id) {
        pen.text(node.name.clone(), at, style, cx);
    }
    at.y += height * 1.4;
    let small = Type { size: height * 0.84, mono: true, ..style };
    // In a coloured view, the group is what matters. Its text means it never
    // depends on the colour alone.
    if let Some(tag) = tag {
        let text = match tag.marks.as_slice() {
            [a] => a.text.clone(),
            [a, b] => format!("{}, {}", a.text, b.text),
            [a, rest @ ..] => format!("{} +{}", a.text, rest.len()),
            [] => return,
        };
        let ink = tag.marks.first().map_or(Ink::Hue(0), |m| m.style.into());
        pen.text(text.into(), at, Type { colour: paper.tint(ink), ..small }, cx);
    } else if zoom >= DETAIL_SCALE
        && addresses
        && let Some(detail) = &node.detail
    {
        pen.text(detail.clone(), at, Type { colour: paper.muted.opacity(strength), ..small }, cx);
    }
}

/// The sign for something locked in place, at its top right corner.
fn padlock(pen: &mut Pen, area: Bounds<Pixels>, side: Pixels, colour: Hsla, cx: &mut App) {
    let at = Bounds { origin: point(area.right() - side, area.top()), size: size(side, side) };
    let path = format!("signal/{}.svg", Icon::Lock.slug());
    let _ = pen.window.paint_svg(at, path.into(), None, TransformationMatrix::unit(), colour, cx);
}

/// Small signs on a device: its lock, its place on a path, and whether it is down.
fn marks(
    pen: &mut Pen,
    node: &Node,
    area: Bounds<Pixels>,
    chosen: bool,
    look: &Look,
    paper: Paper,
    cx: &mut App,
) {
    let zoom = pen.view.scale;
    if node.locked && (chosen || zoom > 0.6) {
        let side = px((13. * zoom).clamp(10., 18.) as f32);
        padlock(pen, area, side, paper.muted, cx);
    }
    if let Some(stress) = &look.overlay.stress {
        let failed = stress.blast.failed.contains(&node.id);
        if failed || stress.blast.isolated.contains(&node.id) {
            let style = if failed { BorderStyle::Solid } else { BorderStyle::Dashed };
            let dark = stress.dark.get(&node.id).copied().unwrap_or(0.);
            let colour = paper.bad.opacity(dark);
            pen.window.paint_quad(fill(area, colour.opacity(0.1 * dark)).corner_radii(px(4.)));
            pen.window.paint_quad(outline(area, colour, style).corner_radii(px(4.)));
        }
        if failed {
            let c = area.center();
            let r = area.size.width * 0.16;
            let mut path = PathBuilder::stroke(px((2.5 * zoom).clamp(1.5, 4.) as f32));
            path.move_to(point(c.x - r, c.y - r));
            path.line_to(point(c.x + r, c.y + r));
            path.move_to(point(c.x + r, c.y - r));
            path.line_to(point(c.x - r, c.y + r));
            pen.shape(path, paper.bad);
        }
    }
    if let Some(route) = &look.overlay.route
        && let Some(hop) = look.hop(route, &node.id)
    {
        let side = px(18.);
        let badge =
            Bounds { origin: point(area.left() - px(5.), area.top() - px(5.)), size: size(side, side) };
        pen.window.paint_quad(fill(badge, paper.spark).corner_radii(px(9.)));
        let style = Type {
            size: px(10.5),
            colour: if paper.dark { gpui_kit::black() } else { gpui_kit::white() },
            mono: true,
            weight: FontWeight::SEMIBOLD,
            align: TextAlign::Center,
            ground: None,
        };
        let at = point(badge.center().x, badge.top() + px(2.));
        pen.text((hop + 1).to_string().into(), at, style, cx);
    }
}

/// Marks the devices that break a rule with a diamond, and those a rule could not
/// lose with a small column. They differ in shape and corner as well as colour, so a
/// device can carry both.
fn rule_marks(pen: &mut Pen, look: &Look, visible: &Rect, paper: Paper, faint: &dyn Fn(&Id) -> f32) {
    let marks = &look.overlay.marks;
    if marks.broken.is_empty() && marks.holds.is_empty() {
        return;
    }
    let unit = px((1.15 * pen.view.scale).clamp(0.8, 1.5) as f32);
    let on_path = |id: &Id| look.overlay.route.iter().any(|r| r.hops.iter().any(|h| h.device == *id));
    // Each kind is drawn as one shape, however many devices carry it.
    let (mut edge, mut diamonds, mut bars) =
        (PathBuilder::fill(), PathBuilder::fill(), PathBuilder::stroke(unit * 1.6));
    let mut columns = PathBuilder::stroke(unit * 1.2);
    let (mut broken, mut held) = (false, false);
    for node in look
        .scene
        .nodes
        .iter()
        .filter(|n| n.tile.intersects(visible) && faint(&n.id) < 0.5 && !look.hidden.contains(&n.id))
    {
        let area = pen.rect(node.tile);
        if marks.broken.contains(&node.id) && !on_path(&node.id) {
            broken = true;
            let c = point(area.left() + unit * 7., area.top() + unit * 7.);
            for (path, r) in [(&mut edge, unit * 9.), (&mut diamonds, unit * 7.)] {
                path.move_to(point(c.x, c.y - r));
                path.line_to(point(c.x + r, c.y));
                path.line_to(point(c.x, c.y + r));
                path.line_to(point(c.x - r, c.y));
                path.close();
            }
            bars.move_to(point(c.x - unit * 2.8, c.y));
            bars.line_to(point(c.x + unit * 2.8, c.y));
        }
        if let Some(support) = marks.holds.get(&node.id) {
            held = true;
            let side = unit * 12.;
            let at = point(area.left() + unit, area.bottom() - side - unit);
            let badge = Bounds { origin: at, size: size(side, side) };
            if support.enforced {
                let ring = badge.dilate(unit * 2.5);
                pen.window.paint_quad(fill(ring, paper.page).corner_radii(unit * 4.));
                pen.window.paint_quad(outline(ring, paper.ink, BorderStyle::Solid).corner_radii(unit * 4.));
            }
            pen.window.paint_quad(fill(badge.dilate(px(1.)), paper.page).corner_radii(unit * 3.));
            pen.window.paint_quad(fill(badge, paper.ink).corner_radii(unit * 2.5));
            let c = badge.center();
            for y in [-3.2, 3.2] {
                columns.move_to(point(c.x - unit * 3.2, c.y + unit * y));
                columns.line_to(point(c.x + unit * 3.2, c.y + unit * y));
            }
            columns.move_to(point(c.x, c.y - unit * 3.2));
            columns.line_to(point(c.x, c.y + unit * 3.2));
        }
    }
    if held {
        pen.shape(columns, paper.page);
    }
    if broken {
        pen.shape(edge, paper.page);
        pen.shape(diamonds, paper.warning);
        pen.shape(bars, paper.page);
    }
}

/// A dot in the lower right corner of the devices that have tasks. It is round, where the
/// signs of the rules have corners.
fn task_marks(pen: &mut Pen, look: &Look, visible: &Rect, paper: Paper, faint: &dyn Fn(&Id) -> f32) {
    let tasked = &look.overlay.tasked;
    // From so far away they would only be noise.
    let on_the_way = &look.marks.dots;
    if tasked.is_empty() && on_the_way.is_empty() || pen.view.scale < 0.2 {
        return;
    }
    let unit = px((1.15 * pen.view.scale).clamp(0.8, 1.5) as f32);
    let marked = look.scene.nodes.iter().filter_map(|n| {
        let clear = on_the_way.iter().find(|(id, _)| *id == n.id).map(|(_, clear)| *clear);
        let clear = clear.or_else(|| tasked.contains(&n.id).then_some(1.))?;
        (!look.hidden.contains(&n.id)).then_some((n, clear))
    });
    for (node, clear) in marked.filter(|(n, _)| n.tile.intersects(visible) && faint(&n.id) < 0.5) {
        let area = pen.rect(node.tile);
        let c = point(area.right() - unit * 5., area.bottom() - unit * 5.);
        for (r, colour) in [(unit * 6., paper.page), (unit * 4.2, paper.spark)] {
            let dot = Bounds { origin: point(c.x - r, c.y - r), size: size(r * 2., r * 2.) };
            pen.window.paint_quad(fill(dot, colour.opacity(clear)).corner_radii(r));
        }
    }
}

fn paint_zone(pen: &mut Pen, zone: &Zone, look: &Look, paper: Paper, cx: &mut App) {
    let chosen = look.selection.contains(&zone.id);
    let hovered = look.hovered.as_ref() == Some(&zone.id);
    let tint = zone.stroke.or(zone.fill).map_or(paper.muted, |ink| paper.tint(ink));
    let fill_colour = zone.fill.map_or(tint.opacity(0.05), |ink| paper.tint(ink));
    let line = if chosen { paper.spark } else { tint.opacity(if hovered { 0.9 } else { 0.55 }) };
    let points: Vec<Point> = if zone.ellipse {
        let [a, b, _, d] = zone.corners;
        let half = |p: Point, q: Point| Point { x: (q.x - p.x) / 2., y: (q.y - p.y) / 2. };
        let (u, v) = (half(a, b), half(a, d));
        let centre = zone.area.center();
        (0..=48)
            .map(|i| {
                let (sin, cos) = (f64::from(i) / 48. * std::f64::consts::TAU).sin_cos();
                Point { x: centre.x + u.x * cos + v.x * sin, y: centre.y + u.y * cos + v.y * sin }
            })
            .collect()
    } else {
        let c = zone.corners;
        vec![c[0], c[1], c[2], c[3], c[0]]
    };
    pen.polygon(&points, fill_colour.opacity(fill_colour.a.min(0.35)));
    let site = nexmap_plan::sites::is_site_zone(&zone.id);
    if site && pen.view.scale < 0.12 && !chosen {
        // From so far dashes are only noise, and dozens of sites have thousands of them.
        pen.line(&points, 1., Dash::Solid, line);
    } else {
        pen.line(&points, if chosen { 1.75 } else { 1.25 }, Dash::Dashed, line);
    }
    // The name of a site is worth reading from afar, when there is room for it.
    let scale = pen.view.scale;
    let far = nexmap_plan::sites::is_site_zone(&zone.id)
        && zone.area.width * scale > zone.label.chars().count() as f64 * 6. + 12.;
    if (scale >= 0.3 || far) && look.editing.as_ref() != Some(&zone.id) {
        let size = px((11.5 * pen.view.scale).clamp(9., 20.) as f32);
        let style = Type {
            size,
            colour: if chosen { paper.spark } else { tint },
            mono: true,
            weight: FontWeight::MEDIUM,
            align: TextAlign::Left,
            ground: None,
        };
        let mut at = pen.rect(zone.label_area()).origin;
        if scale < 0.3 {
            // Inside there would only be room for it on top of the devices.
            at = pen.rect(zone.area).origin - point(px(0.), px(13.));
        }
        pen.text(zone.label.clone(), at, style, cx);
    }
}

fn paint_note(
    pen: &mut Pen,
    card: &super::scene::Card,
    content: &ObjectContent,
    chosen: bool,
    editing: bool,
    paper: Paper,
    cx: &mut App,
) {
    let ObjectContent::Text { color, leader, .. } = content else { return };
    let ink = color.as_deref().and_then(Ink::parse).map(|ink| paper.tint(ink));
    let area = pen.rect(card.area);
    if let Some(to) = card.points_at {
        let from = nearest_edge(card.area, to);
        let line = leader.as_ref().and_then(|l| Ink::parse(&l.color)).map(|i| paper.tint(i));
        let dash = match leader.as_ref().map(|l| &l.dash) {
            Some(nexmap_model::Dash::Solid) => Dash::Solid,
            Some(nexmap_model::Dash::Dotted) => Dash::Dotted,
            _ => Dash::Dashed,
        };
        let colour = line.or(ink).unwrap_or(paper.muted);
        let width = leader.as_ref().map_or(1.25, |l| l.width.clamp(0.5, 8.) as f32);
        pen.line(&[from, to], width, dash, colour);
        let dot = Bounds::centered_at(pen.point(from), size(px(7.), px(7.)));
        pen.window.paint_quad(fill(dot, colour).corner_radii(px(4.)));
    }
    pen.window.paint_quad(fill(area, paper.page).corner_radii(px(4.)));
    let line = if chosen { paper.spark } else { ink.unwrap_or(paper.muted).opacity(0.45) };
    pen.window.paint_quad(outline(area, line, BorderStyle::Solid).corner_radii(px(4.)));
    if pen.view.scale > 0.28 && !editing {
        let zoom = pen.view.scale;
        let mask = gpui_kit::ContentMask { bounds: area };
        pen.window.with_content_mask(Some(mask), |window| {
            notes::paint(content, area, zoom, ink.unwrap_or(paper.ink), paper.muted, window, cx);
        });
    }
}

fn nearest_edge(area: Rect, to: Point) -> Point {
    let c = area.center();
    let (dx, dy) = (to.x - c.x, to.y - c.y);
    let reach = |d: f64, half: f64| if d.abs() < 1e-9 { f64::INFINITY } else { half / d.abs() };
    let t = reach(dx, area.width / 2.).min(reach(dy, area.height / 2.)).min(1.);
    Point { x: c.x + dx * t, y: c.y + dy * t }
}

fn paint_guide(pen: &mut Pen, plane: Plane, guide: &Guide, colour: Hsla) {
    let (Guide::Line { axis, at, start, end } | Guide::Gap { axis, at, start, end }) = *guide;
    let gap = matches!(guide, Guide::Gap { .. });
    // A line runs across its axis, a gap along it.
    let ends = match (axis, gap) {
        (Axis::X, false) | (Axis::Y, true) => [Point { x: at, y: start }, Point { x: at, y: end }],
        (Axis::Y, false) | (Axis::X, true) => [Point { x: start, y: at }, Point { x: end, y: at }],
    };
    let ends = ends.map(|p| plane.project(p));
    pen.line(&ends, 1., Dash::Solid, colour);
    if gap {
        for p in ends {
            let dot = Bounds::centered_at(pen.point(p), size(px(5.), px(5.)));
            pen.window.paint_quad(fill(dot, colour).corner_radii(px(3.)));
        }
    }
}

/// A dot grid whose spacing steps up as you zoom out, so dots never crowd.
fn grid(pen: &mut Pen, plane: Plane, colour: Hsla) {
    let mut step = 22.;
    while step * pen.view.scale < 16. {
        step *= 4.;
    }
    let (width, height) = (f64::from(pen.bounds.size.width), f64::from(pen.bounds.size.height));
    let gap = step * pen.view.scale;
    let start = |offset: f64, gap: f64| offset.rem_euclid(gap);
    let dot = |pen: &mut Pen, x: f64, y: f64| {
        let at = point(pen.bounds.origin.x + px(x as f32), pen.bounds.origin.y + px(y as f32));
        pen.window.paint_quad(fill(Bounds { origin: at, size: size(px(1.), px(1.)) }, colour));
    };
    // On the floor, dots fall on rows half as far apart, with every other row moved over.
    let (across, down) = match plane {
        Plane::Flat => (gap, gap),
        Plane::Iso => (gap * 0.866 * 2., gap * 0.5),
    };
    let mut y = start(pen.view.offset.y, down);
    while y < height {
        let row = ((y - pen.view.offset.y) / down).round() as i64;
        let shift = if plane == Plane::Iso && row.rem_euclid(2) == 1 { across / 2. } else { 0. };
        let mut x = start(pen.view.offset.x + shift, across);
        while x < width {
            dot(pen, x, y);
            x += across;
        }
        y += down;
    }
}

/// Drafting paper: fine squares with a heavier line every five.
fn ruled(pen: &mut Pen, paper: Paper) {
    let mut step = 22.;
    while step * pen.view.scale < 12. {
        step *= 5.;
    }
    let gap = step * pen.view.scale;
    let (origin, area) = (pen.bounds.origin, pen.bounds.size);
    for (offset, length, upright) in
        [(pen.view.offset.x, f64::from(area.width), true), (pen.view.offset.y, f64::from(area.height), false)]
    {
        let mut at = offset.rem_euclid(gap);
        while at < length {
            let heavy = ((at - offset) / gap).round() as i64 % 5 == 0;
            let colour = paper.muted.opacity(if heavy { 0.2 } else { 0.08 });
            let at_px = px(at as f32);
            let line = if upright {
                Bounds { origin: point(origin.x + at_px, origin.y), size: size(px(1.), area.height) }
            } else {
                Bounds { origin: point(origin.x, origin.y + at_px), size: size(area.width, px(1.)) }
            };
            pen.window.paint_quad(fill(line, colour));
            at += gap;
        }
    }
}

/// The title block's width and height.
const SHEET_BLOCK: Rect = Rect { x: 0., y: 0., width: 250., height: 74. };

/// The sheet of paper a design is drawn on: its area with a margin and a title block.
pub fn sheet_around(content: Rect) -> Rect {
    let mut frame = widen(content, 56.);
    frame.width = frame.width.max(SHEET_BLOCK.width + 40.);
    frame.height += SHEET_BLOCK.height;
    frame
}

/// The frame of a drawing sheet around the design, with its title block.
fn sheet(pen: &mut Pen, look: &Look, paper: Paper, cx: &mut App) {
    let Some(content) = look.scene.bounds else { return };
    let frame = sheet_around(content);
    let block = SHEET_BLOCK;
    let line = paper.muted.opacity(0.8);
    for (by, width) in [(0., 1.5), (6., 0.75)] {
        let r = widen(frame, by);
        let (right, bottom) = (r.x + r.width, r.y + r.height);
        let corners = [(r.x, r.y), (right, r.y), (right, bottom), (r.x, bottom), (r.x, r.y)];
        pen.line(&corners.map(|(x, y)| Point { x, y }), width, Dash::Solid, line);
    }
    let (x, y) = (frame.x + frame.width - block.width, frame.y + frame.height - block.height);
    let rule = |pen: &mut Pen, a: (f64, f64), b: (f64, f64)| {
        pen.line(&[Point { x: a.0, y: a.1 }, Point { x: b.0, y: b.1 }], 1., Dash::Solid, line);
    };
    let (right, bottom) = (x + block.width, y + block.height);
    rule(pen, (x, y), (right, y));
    rule(pen, (x, y), (x, bottom));
    rule(pen, (x, y + 44.), (right, y + 44.));
    rule(pen, (x + 125., y + 44.), (x + 125., bottom));
    if pen.view.scale < 0.35 {
        return;
    }
    let zoom = pen.view.scale;
    let style = |size: f64, colour: Hsla, mono: bool| Type {
        size: px((size * zoom) as f32),
        colour,
        mono,
        weight: if mono { FontWeight::NORMAL } else { FontWeight::SEMIBOLD },
        align: TextAlign::Left,
        ground: None,
    };
    let project = &look.document.project;
    let mut write = |text: String, x: f64, y: f64, style: Type| {
        let at = pen.point(Point { x, y });
        pen.text(text.into(), at, style, cx);
    };
    write("DRAWING".into(), x + 10., y + 6., style(7.5, paper.muted, true));
    write(super::scene::one_line(&project.name, 28), x + 10., y + 17., style(15., paper.ink, false));
    write(
        format!("{} DEVICES", look.document.devices.len()),
        x + 10.,
        y + 53.,
        style(8.5, paper.muted, true),
    );
    let date = nexmap_model::local_day(&project.updated_at);
    write(format!("DATE {date}"), x + 135., y + 53., style(8.5, paper.muted, true));
}
