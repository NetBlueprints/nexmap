//! Draws pages of the Sheet on the screen, from the same marks and in the same colours as on
//! paper. Cost follows what the window shows.

use std::{cell::RefCell, collections::HashSet, rc::Rc};

use gpui_kit::{
    App, BorderStyle, Bounds, ContentMask, Corners, Font, FontWeight, Hsla, PathBuilder, Pixels, Point,
    SharedString, TextAlign, TextRun, TransformationMatrix, Window, component::ActiveTheme as _, fill, font,
    outline, point, px, quad, rgb, size,
};
use nexmap_export::{
    draw::Anchor,
    fonts::Font as Face,
    onesheet::{Colours, Facts, Mark, PageOf, Shape, Sheet, State, Stops, Tone, What},
};
use nexmap_model::Rect;

use super::super::plan::Pictures;
use crate::{
    assets::service_paths,
    editor::sprites::{Finish, Sprites},
    theme::{MONO, SANS, Signal},
    ui::on_one_line,
};

/// Between one page and the next, and round them.
pub const BETWEEN: f32 = 26.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    pub scale: f32,
    pub at: (f32, f32),
}

/// Where each page is, one under the other, as high as what is on it.
#[derive(Clone, Debug, Default)]
pub struct Places {
    pub tops: Vec<f32>,
    pub highs: Vec<f32>,
    pub size: (f32, f32),
}

impl Places {
    pub fn of(sheet: &Sheet) -> Self {
        let mut out = Self { size: (sheet.size.0 as f32, 0.), ..Self::default() };
        for page in &sheet.pages {
            // Paper has its size. Here a page ends where nothing more is on it.
            let high = (page.used as f32 + 24. * page.scale as f32).min(sheet.size.1 as f32);
            out.tops.push(out.size.1);
            out.highs.push(high);
            out.size.1 += high + BETWEEN;
        }
        out.size.1 = (out.size.1 - BETWEEN).max(0.);
        out
    }

    /// Something on a page, among all of them.
    pub fn on(&self, page: usize, scale: f64, at: &Rect) -> [f32; 4] {
        let top = self.tops.get(page).copied().unwrap_or(0.);
        let [x, y, w, h] = [at.x, at.y, at.width, at.height].map(|n| (n * scale) as f32);
        [x, y + top, w, h]
    }
}

pub struct Scene<'a> {
    pub facts: &'a Facts,
    pub sheet: &'a Sheet,
    pub places: &'a Places,
    pub eye: Eye,
    pub hover: Option<What>,
    pub chosen: Option<What>,
    pub found: &'a HashSet<usize>,
    pub stops: Option<&'a Stops>,
}

/// The colours for this theme, as the paper has them on such a ground.
pub fn colours(facts: &Facts, cx: &App) -> Colours {
    let page = cx.theme().background.to_rgb();
    let byte = |part: f32| (part * 255.).round() as u8;
    Colours::on(facts, [byte(page.r), byte(page.g), byte(page.b)])
}

fn ink([r, g, b]: [u8; 3]) -> Hsla {
    Hsla::from(rgb(u32::from_be_bytes([0, r, g, b])))
}

struct Pen<'a, 'w> {
    window: &'w mut Window,
    cx: &'w mut App,
    colours: &'a Colours,
    stops: Option<&'a Stops>,
    sprites: &'a mut Sprites,
    pictures: &'a Pictures,
    /// Where the page begins in the window, and how large a unit of it is there.
    origin: Point<Pixels>,
    unit: f32,
}

pub fn paint(
    scene: &Scene,
    (sprites, pictures): (&Rc<RefCell<Sprites>>, &Rc<RefCell<Pictures>>),
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let colours = colours(scene.facts, cx);
    let sprites = &mut *sprites.borrow_mut();
    sprites.begin(if colours.dark { Finish::Dark } else { Finish::Light }, window, cx);
    let pictures = &*pictures.borrow();
    let eye = scene.eye;
    let at =
        |x: f32, y: f32| bounds.origin + point(px(x * eye.scale + eye.at.0), px(y * eye.scale + eye.at.1));
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        window.paint_quad(fill(bounds, cx.theme().muted));
        for (n, page) in scene.sheet.pages.iter().enumerate() {
            let (top, high) = (scene.places.tops[n], scene.places.highs[n]);
            let area = Bounds {
                origin: at(0., top),
                size: size(px(scene.places.size.0 * eye.scale), px(high * eye.scale)),
            };
            if !area.intersects(&bounds) {
                continue;
            }
            let edge = cx.theme().border;
            window.paint_quad(quad(area, px(3.), ink(colours.page), px(1.), edge, BorderStyle::Solid));
            let unit = eye.scale * page.scale as f32;
            let mut pen = Pen {
                window: &mut *window,
                cx: &mut *cx,
                colours: &colours,
                stops: scene.stops,
                sprites: &mut *sprites,
                pictures,
                origin: area.origin,
                unit,
            };
            window_of(page, high / page.scale as f32, &mut pen, bounds);
            rings(scene, n, page, &mut pen);
        }
    });
}

/// Every mark of a page that is in the window.
fn window_of(page: &PageOf, high: f32, pen: &mut Pen, bounds: Bounds<Pixels>) {
    let back = |p: Pixels, from: Pixels| f64::from(f32::from(p - from) / pen.unit);
    let (top, bottom) = (back(bounds.top(), pen.origin.y) - 4., back(bounds.bottom(), pen.origin.y) + 4.);
    let (left, right) = (back(bounds.left(), pen.origin.x) - 4., back(bounds.right(), pen.origin.x) + 4.);
    for mark in &page.marks {
        let (x, y, w, h) = match &mark.shape {
            Shape::Rect { rect, .. } => (rect.x, rect.y, rect.width, rect.height),
            Shape::Line { from, to, .. } => {
                (from.x.min(to.x), from.y.min(to.y), (from.x - to.x).abs(), (from.y - to.y).abs())
            }
            Shape::Dot { at, r, .. } => (at.x - r, at.y - r, r * 2., r * 2.),
            // How long words are does not have to be known: they are never longer than this.
            Shape::Text { at, size, text, .. } => {
                let long = size * text.chars().count() as f64;
                (at.x - long, at.y - size, long * 2., size * 1.4)
            }
            Shape::Model { at, side, .. } | Shape::Symbol { at, side, .. } => (at.x, at.y, *side, *side),
        };
        // The line at the foot is for paper.
        if y > bottom || y + h < top || x > right || x + w < left || y > f64::from(high) {
            continue;
        }
        pen.mark(mark);
    }
}

impl Pen<'_, '_> {
    fn at(&self, x: f64, y: f64) -> Point<Pixels> {
        self.origin + point(px(x as f32 * self.unit), px(y as f32 * self.unit))
    }

    fn area(&self, r: &Rect) -> Bounds<Pixels> {
        let [w, h] = [r.width, r.height].map(|n| px(n as f32 * self.unit));
        Bounds { origin: self.at(r.x, r.y), size: size(w, h) }
    }

    /// Lines keep to whole pixels, so that a drawing full of them is not a blur.
    fn sharp(&self, area: Bounds<Pixels>) -> Bounds<Pixels> {
        let scale = self.window.scale_factor();
        let whole = |p: Pixels| px((f32::from(p) * scale).round() / scale);
        let (a, b) = (area.origin, area.bottom_right());
        Bounds::from_corners(point(whole(a.x), whole(a.y)), point(whole(b.x), whole(b.y)))
    }

    fn mark(&mut self, mark: &Mark) {
        let shown = |tone: Tone, pen: &Self| {
            let (colour, struck, clear) = pen.colours.shown(mark, tone, pen.stops);
            (ink(colour).opacity(clear as f32), struck)
        };
        match &mark.shape {
            Shape::Rect { rect, radius, fill: ground, edge, dashed } => {
                let area = self.sharp(self.area(rect));
                let ground = ground.map_or(gpui_kit::transparent_black(), |t| ink(self.colours.of(t)));
                let radius = px(*radius as f32 * self.unit);
                let (line, wide) = match edge {
                    Some((tone, wide)) => (shown(*tone, self).0, (*wide as f32 * self.unit).max(0.8)),
                    None => (gpui_kit::transparent_black(), 0.),
                };
                let style = if *dashed { BorderStyle::Dashed } else { BorderStyle::Solid };
                self.window.paint_quad(quad(area, radius, ground, px(wide), line, style));
            }
            Shape::Line { from, to, width, tone, dashed } => {
                let wide = (*width as f32 * self.unit).max(0.6);
                let colour = shown(*tone, self).0;
                if !dashed && from.y == to.y {
                    let a = self.at(from.x, from.y);
                    let long = px((to.x - from.x) as f32 * self.unit);
                    let area = Bounds { origin: a, size: size(long, px(wide.max(1.))) };
                    self.window.paint_quad(fill(self.sharp(area), colour));
                    return;
                }
                let path = PathBuilder::stroke(px(wide));
                let step = [px(4. * self.unit), px(3. * self.unit)];
                let mut path = if *dashed { path.dash_array(&step) } else { path };
                path.move_to(self.at(from.x, from.y));
                path.line_to(self.at(to.x, to.y));
                if let Ok(path) = path.build() {
                    self.window.paint_path(path, colour);
                }
            }
            Shape::Dot { at, r, tone } => {
                let r = px((*r as f32 * self.unit).max(1.));
                let area = Bounds { origin: self.at(at.x, at.y) - point(r, r), size: size(r * 2., r * 2.) };
                let colour = shown(*tone, self).0;
                self.window.paint_quad(fill(area, colour).corner_radii(r));
            }
            Shape::Text { at, size, font, anchor, tone, tracking, text } => {
                let (colour, struck) = shown(*tone, self);
                self.words((at.x, at.y), *size, *font, *anchor, (colour, struck), *tracking, text);
            }
            Shape::Model { look, at, side } => {
                let area = self.area(&Rect { x: at.x, y: at.y, width: *side, height: *side });
                if let Some(image) = self.sprites.get(*look, area.size.width.into(), self.window, self.cx) {
                    let _ = self.window.paint_image(area, area, Corners::default(), image, 0, false);
                }
                if let Some(owner) = mark.owner
                    && let Some(stops) = self.stops
                    && matches!(stops.state(owner), State::Off | State::Broken)
                {
                    let veil = ink(self.colours.card).opacity(0.55);
                    self.window.paint_quad(fill(area, veil));
                }
            }
            Shape::Symbol { slug, group, picture, at, side } => {
                let area = self.area(&Rect { x: at.x, y: at.y, width: *side, height: *side });
                let colour = shown(Tone::Ink, self).0;
                let on = colour == ink(self.colours.ink);
                let node = if on { ink(self.colours.spark) } else { colour };
                let wide = f32::from(area.size.width);
                let own = picture.as_ref().and_then(|p| self.pictures.get(p, wide, self.window, self.cx));
                if let Some(own) = own {
                    own.paint(area, 1., node, !on, self.window, self.cx);
                    return;
                }
                let paths = service_paths(slug, group);
                for (path, colour) in paths.into_iter().zip([colour, node]) {
                    let unit = TransformationMatrix::unit();
                    let _ = self.window.paint_svg(area, path, None, unit, colour, self.cx);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn words(
        &mut self,
        (x, y): (f64, f64),
        size: f64,
        face: Face,
        anchor: Anchor,
        (colour, struck): (Hsla, bool),
        tracking: f64,
        text: &str,
    ) {
        // In steps too small to see, so that words are not shaped anew in every frame of a zoom.
        let shown = (size as f32 * self.unit * 4.).round() / 4.;
        if shown < 2.6 {
            return;
        }
        let run = |len: usize| TextRun {
            len,
            font: Font {
                weight: FontWeight(f32::from(face.weight())),
                ..font(SharedString::new_static(match face {
                    Face::Sans | Face::SansSemi => SANS,
                    _ => MONO,
                }))
            },
            color: colour,
            background_color: None,
            underline: None,
            strikethrough: struck.then(|| gpui_kit::StrikethroughStyle {
                thickness: px((1.1 * self.unit).max(1.)),
                color: Some(colour),
            }),
        };
        let shape = |text: String, window: &Window| {
            let text = on_one_line(text);
            let runs = [run(text.len())];
            window.text_system().shape_line(text, px(shown), &runs, None)
        };
        let high = px(shown * 1.3);
        // The baseline is where the letters stand, which is lower than the middle of the line.
        let up = px(shown * 0.98);
        if tracking > 0. {
            let mut at = self.at(x, y) - point(px(0.), up);
            for c in text.chars() {
                let line = shape(c.to_string(), self.window);
                let wide = line.width;
                let _ = line.paint(at, high, TextAlign::Left, None, self.window, self.cx);
                at.x += wide + px(tracking as f32 * self.unit);
            }
            return;
        }
        let line = shape(text.to_owned(), self.window);
        let wide = line.width;
        let at = self.at(x, y) - point(px(0.), up);
        let at = match anchor {
            Anchor::Start => at,
            Anchor::Middle => at - point(wide / 2., px(0.)),
            Anchor::End => at - point(wide, px(0.)),
        };
        // A word that cannot be drawn is not worth failing a frame over.
        let _ = line.paint(at, high, TextAlign::Left, None, self.window, self.cx);
    }
}

/// What the pointer is on, what is chosen, and what a search found.
fn rings(scene: &Scene, page: usize, of: &PageOf, pen: &mut Pen) {
    let signal = Signal::of(pen.cx);
    let _ = page;
    for spot in &of.spots {
        let found = matches!(spot.what, What::Thing(t) if scene.found.contains(&t));
        let chosen = scene.chosen == Some(spot.what);
        let hover = scene.hover == Some(spot.what);
        if !(found || chosen || hover) {
            continue;
        }
        let area = pen.area(&spot.at).dilate(px(2.));
        if chosen || found {
            let colour = signal.spark;
            let ground = colour.opacity(if chosen { 0.08 } else { 0.05 });
            pen.window.paint_quad(quad(area, px(5.), ground, px(1.2), colour, BorderStyle::Solid));
        } else {
            let colour = pen.cx.theme().foreground.opacity(0.28);
            pen.window.paint_quad(outline(area, colour, BorderStyle::Solid).corner_radii(px(5.)));
        }
    }
}
