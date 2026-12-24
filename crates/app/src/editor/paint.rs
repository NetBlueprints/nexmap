//! Draws the diagram. Only what the window shows is drawn, and detail that would
//! be too small to see is left out, so cost follows the screen, not the design.

use std::collections::{BTreeMap, HashSet};

use gpui_kit::{
    App, BorderStyle, Bounds, Corners, Hsla, PathBuilder, Pixels, SharedString, TextAlign, TextRun, Window,
    component::ActiveTheme as _, fill, font, outline, point, px, size,
};
use nexmap_art::Device as Art;
use nexmap_model::{Device, Document, Id, LineStyle, Point, Rect, Routing};

use super::{sprites::Sprites, viewport::Viewport};
use crate::theme::{SANS, Signal};

/// Names are hidden below this zoom, where they could not be read.
const NAME_SCALE: f64 = 0.45;

pub struct Look {
    pub viewport: Viewport,
    pub selection: HashSet<Id>,
    pub hovered: Option<Id>,
    /// A selection box being dragged, in scene coordinates.
    pub marquee: Option<Rect>,
    /// A link being drawn: from a device to a point in the scene.
    pub connecting: Option<(Id, Point)>,
}

struct Pen<'a> {
    bounds: Bounds<Pixels>,
    view: Viewport,
    window: &'a mut Window,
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

    fn line(&mut self, points: &[Point], width: f32, dashed: bool, colour: Hsla) {
        self.lines(&[points.to_vec()], width, dashed, colour);
    }

    /// Draws lines of one style as a single shape, which costs far less than
    /// drawing each on its own.
    fn lines(&mut self, lines: &[Vec<Point>], width: f32, dashed: bool, colour: Hsla) {
        // Small enough that one shape never holds too many corners to index.
        for some in lines.chunks(2000) {
            let mut path = PathBuilder::stroke(px(width));
            if dashed {
                path = path.dash_array(&[px(6.), px(4.)]);
            }
            for line in some {
                let Some((first, rest)) = line.split_first() else { continue };
                path.move_to(self.point(*first));
                for p in rest {
                    path.line_to(self.point(*p));
                }
            }
            if let Ok(path) = path.build() {
                self.window.paint_path(path, colour);
            }
        }
    }
}

/// How a link is drawn. Links that look the same are drawn together.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Stroke {
    chosen: bool,
    dashed: bool,
    /// Hundredths of a pixel.
    width: u32,
}

pub fn paint(
    document: &Document,
    look: &Look,
    sprites: &mut Sprites,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    sprites.begin(cx.theme().is_dark(), window, cx);
    let theme = cx.theme();
    let (page, ink, muted) = (theme.background, theme.foreground, theme.muted_foreground);
    let spark = Signal::of(cx).spark;
    let visible = look.viewport.visible(bounds.size.width.into(), bounds.size.height.into());
    let shown = |layer: &Id| document.layers.get(layer.as_str()).is_none_or(|l| l.visible);

    window.paint_quad(fill(bounds, page));
    let mut pen = Pen { bounds, view: look.viewport, window };
    grid(&mut pen, muted.opacity(0.22));

    let mut strokes: BTreeMap<Stroke, Vec<Vec<Point>>> = BTreeMap::new();
    for link in document.links.iter().filter(|l| shown(&l.layer_id)) {
        let ends =
            (document.devices.get(link.source_id.as_str()), document.devices.get(link.target_id.as_str()));
        let (Some(from), Some(to)) = ends else { continue };
        if !shown(&from.layer_id) || !shown(&to.layer_id) {
            continue;
        }
        let route = route(link, from, to);
        if !surrounding(&route).is_some_and(|area| area.intersects(&visible)) {
            continue;
        }
        let chosen = look.selection.contains(&link.id);
        let width =
            link.width.unwrap_or(1.5).clamp(0.5, 12.) as f32 * (look.viewport.scale as f32).clamp(0.6, 2.);
        let stroke =
            Stroke { chosen, dashed: link.style == Some(LineStyle::Dashed), width: (width * 100.) as u32 };
        strokes.entry(stroke).or_default().push(route);
    }
    // Selected links sort last, so they are drawn on top.
    for (stroke, lines) in &strokes {
        let colour = if stroke.chosen { spark } else { muted.opacity(0.75) };
        pen.lines(lines, stroke.width as f32 / 100., stroke.dashed, colour);
    }

    if let Some((from, to)) = &look.connecting
        && let Some(device) = document.devices.get(from.as_str())
    {
        pen.line(&[device.bounds().center(), *to], 2., false, spark);
        let tip = pen.point(*to);
        let dot = Bounds::centered_at(tip, size(px(8.), px(8.)));
        pen.window.paint_quad(fill(dot, spark).corner_radii(px(4.)));
    }

    let mut devices: Vec<&Device> = document
        .devices
        .iter()
        .filter(|d| {
            let b = d.bounds();
            // Names hang below the device, so allow for them.
            let area = Rect { x: b.x - 60., width: b.width + 120., height: b.height + 40., ..b };
            shown(&d.layer_id) && area.intersects(&visible)
        })
        .collect();
    devices.sort_by(|a, b| a.z.unwrap_or(0.).total_cmp(&b.z.unwrap_or(0.)));

    for device in devices {
        let chosen = look.selection.contains(&device.id);
        let hovered = look.hovered.as_ref() == Some(&device.id);
        let tile = pen.rect(tile(device));
        if chosen || hovered {
            let (line, wash) = if chosen { (spark, 0.1) } else { (muted.opacity(0.5), 0.) };
            let radius = px(4.);
            pen.window.paint_quad(fill(tile, spark.opacity(wash)).corner_radii(radius));
            pen.window.paint_quad(outline(tile, line, BorderStyle::Solid).corner_radii(radius));
        }
        let kind = Art::from_slug(device.device_type.as_str()).unwrap_or(Art::Generic);
        match sprites.get(kind, tile.size.width.into(), pen.window, cx) {
            Some(image) => {
                let _ = pen.window.paint_image(tile, tile, Corners::default(), image, 0, false);
            }
            None => pen.window.paint_quad(fill(tile.inset(tile.size.width * 0.2), muted)),
        }
        if look.viewport.scale >= NAME_SCALE {
            name(&mut pen, device, tile, ink, page, cx);
        }
    }

    if let Some(area) = look.marquee {
        let area = pen.rect(area);
        pen.window.paint_quad(fill(area, spark.opacity(0.08)));
        pen.window.paint_quad(outline(area, spark, BorderStyle::Solid));
    }
}

/// The square a device's model is drawn in.
fn tile(device: &Device) -> Rect {
    let body = device.bounds();
    let side = body.width.max(body.height) * 1.2 * device.icon_scale.unwrap_or(1.).clamp(0.25, 4.);
    let centre = body.center();
    Rect { x: centre.x - side / 2., y: centre.y - side / 2., width: side, height: side }
}

/// A dot grid whose spacing steps up as you zoom out, so dots never crowd.
fn grid(pen: &mut Pen, colour: Hsla) {
    let mut step = 22.;
    while step * pen.view.scale < 16. {
        step *= 4.;
    }
    let (width, height) = (f64::from(pen.bounds.size.width), f64::from(pen.bounds.size.height));
    let gap = step * pen.view.scale;
    let start = |offset: f64| offset.rem_euclid(gap);
    let mut y = start(pen.view.offset.y);
    while y < height {
        let mut x = start(pen.view.offset.x);
        while x < width {
            let at = point(pen.bounds.origin.x + px(x as f32), pen.bounds.origin.y + px(y as f32));
            pen.window.paint_quad(fill(Bounds { origin: at, size: size(px(1.), px(1.)) }, colour));
            x += gap;
        }
        y += gap;
    }
}

fn name(pen: &mut Pen, device: &Device, tile: Bounds<Pixels>, colour: Hsla, page: Hsla, cx: &mut App) {
    const LONGEST: usize = 28;
    let mut text: String =
        device.name.chars().map(|c| if c.is_control() { ' ' } else { c }).take(LONGEST).collect();
    if device.name.chars().nth(LONGEST).is_some() {
        text.push('…');
    }
    if text.is_empty() {
        return;
    }
    let run = TextRun {
        len: text.len(),
        font: font(SANS),
        color: colour,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let height = px((12. * pen.view.scale).clamp(9., 20.) as f32);
    let line = pen.window.text_system().shape_line(SharedString::from(text), height, &[run], None);
    let origin = point(tile.center().x - line.width / 2., tile.bottom());
    // Links run behind the name, so give it a clear ground.
    let ground = Bounds { origin, size: size(line.width, height * 1.4) }.dilate(px(2.));
    pen.window.paint_quad(fill(ground, page.opacity(0.88)).corner_radii(px(2.)));
    // A name that cannot be drawn is not worth failing a frame over.
    let _ = line.paint(origin, height * 1.4, TextAlign::Left, None, pen.window, cx);
}

/// The points a link passes through, from edge to edge of its devices.
fn route(link: &nexmap_model::Link, from: &Device, to: &Device) -> Vec<Point> {
    let (a, b) = (from.bounds().center(), to.bounds().center());
    let mut points = vec![a];
    if let Some(bends) = link.waypoints.as_ref().filter(|w| !w.is_empty()) {
        points.extend(bends);
    } else if link.routing == Some(Routing::Orthogonal) {
        let middle = (a.y + b.y) / 2.;
        points.extend([Point { x: a.x, y: middle }, Point { x: b.x, y: middle }]);
    }
    points.push(b);
    points
}

fn surrounding(points: &[Point]) -> Option<Rect> {
    points.iter().map(|p| Rect { x: p.x, y: p.y, width: 0., height: 0. }).reduce(|a, b| a.union(&b))
}
