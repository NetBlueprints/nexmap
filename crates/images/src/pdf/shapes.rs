//! Takes the shapes out of a page, and writes them down as an SVG with nothing in it but shapes.
//!
//! Everything arrives here in hundredths of a millimetre, from the upper left corner of the paper,
//! and is written in whole ones: a hundredth is finer than any plotter. What an SVG cannot say as
//! plain shapes, such as a mask or a mesh of colours, is not left out or made up. It ends the
//! drawing, with a reason, and the page is kept as pixels.

use std::{collections::HashMap, fmt::Write as _, io::Cursor};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use hayro::{
    hayro_interpret::{
        BlendMode, CacheKey as _, ClipPath, Device, DrawMode, DrawProps, FillRule, Image, ImageData,
        ImageDrawProps, LumaData, Paint, SoftMask, StrokeProps,
        encode::EncodedShadingType,
        font::{Glyph, GlyphRun},
        gradient::SvgGradientKind,
        hayro_cmap::BfString,
        pattern::{Pattern, ShadingPattern, TilingPattern},
        util::TransformExt as _,
    },
    hayro_syntax::page::Page,
    kurbo::{Affine, BezPath, Cap, Join, PathEl, Point, Rect, Shape as _, Vec2},
};
use image::{ImageFormat, RgbaImage};

use super::{MOST_KEPT, scale::Line};

/// To a millimetre.
pub(super) const UNITS: f64 = 100.;
/// Corners and curves in one drawing.
const MOST_POINTS: usize = 600_000;
/// Pixels in all the small pictures of a drawing, such as the logo of the architect.
const MOST_PIXELS: u64 = 2_000_000;
/// The part of the page a picture may cover and still be a detail of it.
const LARGE: f64 = 0.4;
/// Text that is looked through for a scale.
const MOST_LINES: usize = 50_000;
/// Farther out than this nothing is drawn.
const FARTHEST: f64 = 1e8;
/// How far a sharp corner may reach, unless it says otherwise. This is what PDF has.
const CORNER: f64 = 10.;
/// Corners in one path, before the next begins.
const LONG: usize = 20_000;

/// Why a page is not kept as shapes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Why {
    /// A scan, or another large picture.
    Picture,
    /// More than can be drawn again each time.
    Detailed,
    /// Masks, meshes of colour and the like.
    Effects,
}

pub(super) struct Found {
    /// `None` for a page with nothing on it.
    pub shapes: Result<Option<String>, Why>,
    pub lines: Vec<Line>,
    /// The most pixels to a millimetre that a large picture on the page has.
    pub finest: Option<f64>,
    /// Corners seen, up to where it was given up.
    pub points: usize,
}

/// From points of the PDF to our units, and the size of the paper in millimetres.
pub(super) fn paper(page: &Page<'_>) -> (f64, (f64, f64)) {
    let unit = page.raw().get::<f32>(b"UserUnit").map_or(1., f64::from);
    let unit = if unit.is_finite() && unit > 0. { unit } else { 1. };
    let mm = unit * 25.4 / 72.;
    let (width, height) = page.render_dimensions();
    (mm, (f64::from(width) * mm, f64::from(height) * mm))
}

/// How a page lies on the paper, in our units.
pub(super) fn placed(page: &Page<'_>) -> Affine {
    Affine::scale(paper(page).0 * UNITS) * page.initial_transform(true).to_kurbo()
}

struct Clip {
    area: Rect,
    /// Not a plain rectangle.
    path: Option<(BezPath, FillRule)>,
}

/// Shapes that look the same and are written as one.
#[derive(Default)]
struct Run {
    look: String,
    path: String,
    points: usize,
    /// For areas, which may not lie over each other in one path.
    over: Option<Rect>,
    /// Another may join it.
    open: bool,
}

pub(super) struct Shapes {
    page: Rect,
    defs: String,
    out: String,
    run: Run,
    clips: Vec<Clip>,
    /// Those written down, by their text and the one they are inside of.
    known: HashMap<(String, usize), usize>,
    patterns: HashMap<u128, usize>,
    /// Runs of colour, by their text.
    runs: HashMap<String, usize>,
    /// The one that is open in `out`, or zero.
    inside: usize,
    /// Whether each group was written.
    groups: Vec<bool>,
    ended: Option<Why>,
    points: usize,
    pixels: u64,
    finest: Option<f64>,
    thinnest: f64,
    lines: Vec<Line>,
    /// Where the last letter ended, and its direction and size.
    last: Option<(Point, Vec2, f64)>,
    in_pattern: bool,
}

impl Shapes {
    pub fn new((width, height): (f64, f64)) -> Self {
        Self {
            page: Rect::new(0., 0., width * UNITS, height * UNITS),
            defs: String::new(),
            out: String::new(),
            run: Run::default(),
            clips: Vec::new(),
            known: HashMap::new(),
            patterns: HashMap::new(),
            runs: HashMap::new(),
            inside: 0,
            groups: Vec::new(),
            ended: None,
            points: 0,
            pixels: 0,
            finest: None,
            // Any thinner is a grey haze when the whole sheet is on the screen.
            thinnest: (width.max(height) * UNITS / 8000.).max(5.),
            lines: Vec::new(),
            last: None,
            in_pattern: false,
        }
    }

    pub fn finish(mut self) -> Found {
        self.leave();
        let (width, height) = (self.page.x1.round(), self.page.y1.round());
        let shapes = match self.ended {
            Some(why) => Err(why),
            None if self.out.is_empty() => Ok(None),
            None => {
                let defs =
                    if self.defs.is_empty() { self.defs } else { format!("<defs>{}</defs>", self.defs) };
                Ok(Some(format!(
                    r##"<svg xmlns="http://www.w3.org/2000/svg" width="{}mm" height="{}mm" viewBox="0 0 {width} {height}">{defs}<path fill="#fff" d="M0 0h{width}v{height}h-{width}z"/><g fill="none" stroke-miterlimit="{CORNER}">{}</g></svg>"##,
                    width / UNITS,
                    height / UNITS,
                    self.out
                )))
            }
        };
        Found { shapes, lines: self.lines, finest: self.finest, points: self.points }
    }

    fn end(&mut self, why: Why) {
        self.ended.get_or_insert(why);
        self.out = String::new();
        self.defs = String::new();
        self.run = Run::default();
    }

    /// Writes down what has been gathered.
    fn flush(&mut self) {
        let run = std::mem::take(&mut self.run);
        if !run.path.is_empty() {
            let _ = write!(self.out, "<path {} d=\"{}\"/>", run.look, run.path);
        }
        if self.out.len() + self.defs.len() > MOST_KEPT {
            self.end(Why::Detailed);
        }
    }

    /// The same, and closes the clip that is open.
    fn leave(&mut self) {
        self.flush();
        if self.inside != 0 && self.ended.is_none() {
            self.out.push_str("</g>");
        }
        self.inside = 0;
    }

    /// Makes ready for something in this area: `false` if none of it is seen.
    fn enter(&mut self, area: Rect) -> bool {
        let sane = |n: f64| n.is_finite() && n.abs() < FARTHEST;
        if self.ended.is_some() || ![area.x0, area.y0, area.x1, area.y1].into_iter().all(sane) {
            return false;
        }
        // Lines have no area of their own, and still touch.
        let apart = |a: Rect, b: Rect| a.x1 < b.x0 || a.x0 > b.x1 || a.y1 < b.y0 || a.y0 > b.y1;
        if !self.in_pattern && apart(area, self.page) {
            return false;
        }
        let mut chain = 0;
        for at in 0..self.clips.len() {
            let clip = &self.clips[at];
            if apart(area, clip.area) {
                return false;
            }
            let within = clip.area.inflate(1., 1.).contains_rect(area);
            if clip.path.is_none() && within {
                continue;
            }
            let (text, rule) = match &clip.path {
                Some((path, rule)) => (written(path).0, *rule),
                None => (written(&clip.area.to_path(0.1)).0, FillRule::NonZero),
            };
            let rule = if rule == FillRule::EvenOdd { " clip-rule=\"evenodd\"" } else { "" };
            let text = format!("<path{rule} d=\"{text}\"/>");
            let id = self.known.len() + 1;
            chain = match self.known.entry((text, chain)) {
                std::collections::hash_map::Entry::Occupied(known) => *known.get(),
                std::collections::hash_map::Entry::Vacant(new) => {
                    let (text, outer) = new.key();
                    let _ = write!(self.defs, "<clipPath id=\"c{id}\"");
                    if *outer != 0 {
                        let _ = write!(self.defs, " clip-path=\"url(#c{outer})\"");
                    }
                    let _ = write!(self.defs, ">{text}</clipPath>");
                    *new.insert(id)
                }
            };
        }
        if chain != self.inside {
            self.leave();
            if self.ended.is_some() {
                return false;
            }
            if chain != 0 {
                let _ = write!(self.out, "<g clip-path=\"url(#c{chain})\">");
            }
            self.inside = chain;
        }
        true
    }

    fn put(&mut self, look: String, path: &BezPath, area: Rect, joins: bool, is_area: bool) {
        if !self.enter(area) {
            return;
        }
        let (text, points) = written(path);
        self.points += points;
        if self.points > MOST_POINTS {
            return self.end(Why::Detailed);
        }
        let apart = |a: Rect, b: Rect| a.x1 <= b.x0 || a.x0 >= b.x1 || a.y1 <= b.y0 || a.y0 >= b.y1;
        let fits = joins
            && self.run.open
            && self.run.look == look
            && self.run.points < LONG
            && (!is_area || self.run.over.is_none_or(|over| apart(over, area)));
        if !fits {
            self.flush();
            if self.ended.is_some() {
                return;
            }
            self.run = Run { look, open: joins, ..Run::default() };
        }
        self.run.path.push_str(&text);
        self.run.points += points;
        self.run.over = Some(self.run.over.map_or(area, |over| over.union(area)));
    }

    /// What to paint with, as an attribute, and whether it covers what is under it.
    fn paint(&mut self, name: &str, paint: &Paint<'_>, area: Rect) -> Option<(String, bool)> {
        match paint {
            Paint::Color(colour) => {
                let [r, g, b, a] = colour.to_rgba().to_rgba8();
                if a == 0 {
                    return None;
                }
                let mut look = format!("{name}=\"#{r:02x}{g:02x}{b:02x}\"");
                if a < 255 {
                    let _ = write!(look, " {name}-opacity=\"{:.3}\"", f64::from(a) / 255.);
                }
                Some((look, a == 255))
            }
            Paint::Pattern(pattern) => match &**pattern {
                Pattern::Tiling(tiling) => {
                    let id = self.pattern(tiling, area)?;
                    Some((format!("{name}=\"url(#p{id})\""), false))
                }
                Pattern::Shading(shading) => {
                    let id = self.colours(shading);
                    if id.is_none() {
                        self.end(Why::Effects);
                    }
                    Some((format!("{name}=\"url(#g{})\"", id?), false))
                }
            },
        }
    }

    /// A run of colours along a line or out from a point. Others are not for an SVG.
    fn colours(&mut self, shading: &ShadingPattern) -> Option<usize> {
        // Numbered each on its own, so one in a hatch could have the name of another.
        if self.in_pattern || self.ended.is_some() || shading.transfer_function.is_some() {
            return None;
        }
        let encoded = shading.encode();
        let EncodedShadingType::RadialAxial(run) = &encoded.shading_type else { return None };
        let run = run.as_svg_gradient(&encoded, 0.01)?;
        let (kind, mut text) = match run.kind {
            SvgGradientKind::Linear { start, end } => {
                let line = format!(
                    "x1=\"{:.5}\" y1=\"{:.5}\" x2=\"{:.5}\" y2=\"{:.5}\"",
                    start.x, start.y, end.x, end.y
                );
                ("linear", line)
            }
            SvgGradientKind::Radial { start_center, start_radius, end_center, end_radius } => {
                // Between two circles that do not lie in each other it has the form of a cone.
                if start_radius > 0.001 * end_radius
                    || start_center.distance(end_center) > 0.99 * f64::from(end_radius)
                {
                    return None;
                }
                let circle = format!(
                    "fx=\"{:.5}\" fy=\"{:.5}\" cx=\"{:.5}\" cy=\"{:.5}\" r=\"{end_radius:.5}\"",
                    start_center.x, start_center.y, end_center.x, end_center.y
                );
                ("radial", circle)
            }
        };
        let at = run.transform.as_coeffs();
        if !at.iter().all(|n| n.is_finite() && n.abs() < FARTHEST) {
            return None;
        }
        let [a, b, c, d, e, f] = at;
        let _ = write!(
            text,
            " gradientUnits=\"userSpaceOnUse\" gradientTransform=\"matrix({a:.5} {b:.5} {c:.5} {d:.5} {e:.2} {f:.2})\">"
        );
        for stop in &run.stops {
            let [r, g, b, a] = stop.color.map(|part| (part.clamp(0., 1.) * 255.).round() as u8);
            let _ = write!(text, "<stop offset=\"{:.5}\" stop-color=\"#{r:02x}{g:02x}{b:02x}\"", stop.offset);
            if a < 255 {
                let _ = write!(text, " stop-opacity=\"{:.3}\"", f64::from(a) / 255.);
            }
            text.push_str("/>");
        }
        let text = format!("<{kind}Gradient id=\"g#\" {text}</{kind}Gradient>");
        let id = self.runs.len() + 1;
        if let Some(known) = self.runs.get(&text) {
            return Some(*known);
        }
        self.defs.push_str(&text.replacen('#', &id.to_string(), 1));
        self.runs.insert(text, id);
        Some(id)
    }

    /// A hatch is written once and repeated by whoever draws it.
    fn pattern(&mut self, tiling: &TilingPattern<'_>, area: Rect) -> Option<usize> {
        if self.ended.is_some() {
            return None;
        }
        let key = tiling.cache_key();
        if let Some(id) = self.patterns.get(&key) {
            return Some(*id);
        }
        let step = (f64::from(tiling.x_step).abs(), f64::from(tiling.y_step).abs());
        let one = tiling.matrix.determinant().abs().sqrt();
        // One that reaches over the next would be cut, and one inside another drawn many times.
        let whole = tiling.bbox.width() <= step.0 * 1.01 && tiling.bbox.height() <= step.1 * 1.01;
        let size = (step.0 * one, step.1 * one);
        let sane = |n: f64| (1. ..1e6).contains(&n);
        if !whole || self.in_pattern || !sane(size.0) || !sane(size.1) {
            self.end(Why::Effects);
            return None;
        }
        let mut inner = Self::new((1., 1.));
        (inner.in_pattern, inner.page) = (true, self.page);
        inner.thinnest = self.thinnest;
        inner.points = self.points;
        inner.pixels = self.pixels;
        // Counted on, so that no name is used twice.
        std::mem::swap(&mut inner.known, &mut self.known);
        // What is inside a pattern is counted from its corner, wherever that is said to be.
        let corner = Vec2::new(tiling.bbox.x0, tiling.bbox.y0);
        tiling.interpret(&mut inner, Affine::scale(one) * Affine::translate(-corner));
        inner.leave();
        std::mem::swap(&mut inner.known, &mut self.known);
        (self.points, self.pixels) = (inner.points, inner.pixels);
        if let Some(why) = inner.ended {
            self.end(why);
            return None;
        }
        self.defs.push_str(&inner.defs);
        let id = self.patterns.len() + 1;
        // It begins where it is first seen. Counted from far away, the steps do not add up.
        let seen = tiling.matrix.inverse().transform_rect_bbox(area.intersect(self.page));
        let skip = |at: f64, from: f64, step: f64| ((at - from) / step).floor() * step;
        let skip = (skip(seen.x0, tiling.bbox.x0, step.0), skip(seen.y0, tiling.bbox.y0, step.1));
        let skip = if skip.0.is_finite() && skip.1.is_finite() { skip } else { (0., 0.) };
        let at = tiling.matrix * Affine::translate(corner + Vec2::from(skip)) * Affine::scale(1. / one);
        let [a, b, c, d, e, f] = at.as_coeffs();
        let _ = write!(
            self.defs,
            "<pattern id=\"p{id}\" patternUnits=\"userSpaceOnUse\" width=\"{:.3}\" height=\"{:.3}\" fill=\"none\" stroke-miterlimit=\"{CORNER}\" patternTransform=\"matrix({a:.6} {b:.6} {c:.6} {d:.6} {e:.2} {f:.2})\">",
            size.0, size.1
        );
        if tiling.opacity < 1. {
            let _ = write!(self.defs, "<g opacity=\"{:.3}\">{}</g>", tiling.opacity, inner.out);
        } else {
            self.defs.push_str(&inner.out);
        }
        self.defs.push_str("</pattern>");
        self.patterns.insert(key, id);
        Some(id)
    }

    fn fill(&mut self, path: &BezPath, paint: &Paint<'_>, rule: FillRule) {
        let area = path.bounding_box();
        let Some((mut look, covers)) = self.paint("fill", paint, area) else { return };
        if rule == FillRule::EvenOdd {
            look.push_str(" fill-rule=\"evenodd\"");
        }
        self.put(look, path, area, covers, true);
    }

    fn stroke(&mut self, path: &BezPath, paint: &Paint<'_>, stroke: &StrokeProps, scale: f64) {
        let area = path.bounding_box();
        let Some((look, covers)) = self.paint("stroke", paint, area) else { return };
        let width = (f64::from(stroke.line_width) * scale).max(self.thinnest);
        let mut look = format!("{look} stroke-width=\"{}\"", short(width));
        match stroke.line_cap {
            Cap::Butt => {}
            Cap::Round => look.push_str(" stroke-linecap=\"round\""),
            Cap::Square => look.push_str(" stroke-linecap=\"square\""),
        }
        let corner = f64::from(stroke.miter_limit).max(1.);
        match stroke.line_join {
            Join::Round => look.push_str(" stroke-linejoin=\"round\""),
            Join::Bevel => look.push_str(" stroke-linejoin=\"bevel\""),
            Join::Miter if corner != CORNER => {
                let _ = write!(look, " stroke-miterlimit=\"{}\"", short(corner));
            }
            Join::Miter => {}
        }
        let dashes: Vec<f64> = stroke.dash_array.iter().map(|dash| f64::from(*dash).abs() * scale).collect();
        // Finer than this it looks like a line, and would take for ever.
        if dashes.iter().sum::<f64>() >= 10. {
            let dashes: Vec<String> = dashes.into_iter().map(short).collect();
            let _ = write!(look, " stroke-dasharray=\"{}\"", dashes.join(" "));
            let from = f64::from(stroke.dash_offset) * scale;
            if from != 0. {
                let _ = write!(look, " stroke-dashoffset=\"{}\"", short(from));
            }
        }
        let area = area.inflate(width, width);
        self.put(look, path, area, covers, false);
    }

    fn draw(&mut self, path: &BezPath, at: Affine, paint: &Paint<'_>, mode: &DrawMode) {
        if self.ended.is_some() {
            return;
        }
        let path = at * path;
        let scale = at.determinant().abs().sqrt();
        // A run of colours may end at an edge of its own.
        let edge = match paint {
            Paint::Pattern(pattern) => match &**pattern {
                Pattern::Shading(shading) => shading.shading.clip_path.clone(),
                Pattern::Tiling(_) => None,
            },
            Paint::Color(_) => None,
        };
        let edges = usize::from(edge.is_some());
        let clip = |path: BezPath| Clip { area: path.bounding_box(), path: Some((path, FillRule::NonZero)) };
        self.clips.extend(edge.map(clip));
        match mode {
            DrawMode::Fill(rule) => self.fill(&path, paint, *rule),
            DrawMode::Stroke(stroke) => self.stroke(&path, paint, stroke, scale),
            DrawMode::FillAndStroke(rule, stroke) => {
                self.fill(&path, paint, *rule);
                self.stroke(&path, paint, stroke, scale);
            }
            DrawMode::Invisible => {}
        }
        self.clips.truncate(self.clips.len() - edges);
    }

    fn plain(&mut self, mask: Option<&SoftMask<'_>>, blend: BlendMode) {
        if mask.is_some() || blend != BlendMode::Normal {
            self.end(Why::Effects);
        }
    }

    /// Puts letters together to lines, as far as a scale needs it.
    fn letter(&mut self, glyph: &Glyph<'_>, at: Affine) {
        let text = match glyph.as_unicode() {
            Some(BfString::Char(c)) => c.to_string(),
            Some(BfString::String(text)) => text,
            None => return,
        };
        // Letters are a thousand high.
        let [a, b, c, d, x, y] = at.as_coeffs();
        let (along, size) = (Vec2::new(a, b) * 1000., Vec2::new(c, d).hypot() * 1000.);
        let begin = Point::new(x, y);
        if !(begin.is_finite() && along.is_finite() && size.is_finite() && size > 0. && along.hypot() > 0.) {
            return;
        }
        let way = along / along.hypot();
        let gap = self.last.and_then(|(end, before, last)| {
            let off = begin - end;
            let gap = off.dot(way) / size;
            let near = off.cross(way).abs() < 0.3 * size && (-0.4..2.5).contains(&gap);
            (near && before.dot(way) > 0.99 && (last / size - 1.).abs() < 0.2).then_some(gap)
        });
        let more = self.lines.len() < MOST_LINES;
        match (gap, self.lines.last_mut()) {
            (Some(gap), Some(line)) if line.text.len() < 2000 => {
                if gap > 0.2 && !line.text.ends_with(' ') && text != " " {
                    line.text.push(' ');
                }
                line.text.push_str(&text);
            }
            _ if more => {
                self.lines.push(Line { text, at: (begin.x, begin.y), size });
            }
            _ => return,
        }
        let wide = match glyph {
            Glyph::Outline(outline) => outline.advance_width(),
            Glyph::Type3(drawn) => drawn.advance_width(),
        };
        self.last = Some((begin + along * f64::from(wide.unwrap_or(500.)) / 1000., way, size));
    }

    fn picture(&mut self, picture: &RgbaImage, at: Affine) {
        let (width, height) = picture.dimensions();
        let area = at.transform_rect_bbox(Rect::new(0., 0., width.into(), height.into()));
        self.flush();
        if !self.enter(area) {
            return;
        }
        let mut png = Vec::new();
        if picture.write_to(&mut Cursor::new(&mut png), ImageFormat::Png).is_err() {
            return self.end(Why::Picture);
        }
        let [a, b, c, d, e, f] = at.as_coeffs();
        // One pixel of half a millimetre is meant to be seen as a square.
        let looks = if a.hypot(b) > UNITS / 2. { " image-rendering=\"optimizeSpeed\"" } else { "" };
        let _ = write!(
            self.out,
            "<image{looks} width=\"{width}\" height=\"{height}\" transform=\"matrix({a:.5} {b:.5} {c:.5} {d:.5} {e:.2} {f:.2})\" href=\"data:image/png;base64,{}\"/>",
            STANDARD.encode(png)
        );
    }
}

impl<'a> Device<'a> for Shapes {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, mode: &DrawMode) {
        self.plain(props.soft_mask.as_ref(), props.blend_mode);
        self.draw(path, props.transform, &props.paint, mode);
    }

    fn push_clip_path(&mut self, clip: &ClipPath) {
        self.clips.push(Clip { area: clip.path.bounding_box(), path: Some((clip.path.clone(), clip.fill)) });
    }

    fn push_clip_rect(&mut self, area: &Rect) {
        self.clips.push(Clip { area: area.abs(), path: None });
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn push_transparency_group(
        &mut self,
        opacity: f32,
        mask: Option<SoftMask<'a>>,
        blend: BlendMode,
        _: bool,
        _: bool,
    ) {
        self.plain(mask.as_ref(), blend);
        let clear = opacity < 0.999 && self.ended.is_none();
        if clear {
            self.leave();
            let _ = write!(self.out, "<g opacity=\"{:.3}\">", opacity.max(0.));
        }
        self.groups.push(clear);
    }

    fn pop_transparency_group(&mut self) {
        if self.groups.pop() == Some(true) && self.ended.is_none() {
            self.leave();
            self.out.push_str("</g>");
        }
    }

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        self.plain(props.soft_mask.as_ref(), props.blend_mode);
        for glyph in run.glyphs() {
            let at = props.transform * glyph.transform();
            if !self.in_pattern {
                self.letter(glyph, at);
            }
            if self.ended.is_some() || matches!(mode, DrawMode::Invisible) {
                continue;
            }
            match &**glyph {
                Glyph::Outline(outline) => {
                    // The line round a letter is as wide as the text says, and not as its outline.
                    let path = glyph.transform() * outline.outline();
                    self.draw(&path, props.transform, &props.paint, mode);
                }
                Glyph::Type3(drawn) => {
                    drawn.interpret(self, props.transform, glyph.transform(), &props.paint);
                }
            }
        }
    }

    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        self.plain(props.soft_mask.as_ref(), props.blend_mode);
        let (width, height) = (f64::from(image.width()), f64::from(image.height()));
        let at = props.transform;
        let part = width * height * at.determinant().abs() / self.page.area();
        if part > LARGE / 2. {
            let [a, b, ..] = at.as_coeffs();
            let fine = UNITS / a.hypot(b);
            if fine.is_finite() {
                self.finest = Some(self.finest.map_or(fine, |finest| finest.max(fine)));
            }
        }
        if self.ended.is_some() {
            return;
        }
        self.pixels = self.pixels.saturating_add((width * height) as u64);
        // Whole sheets are also cut into strips.
        if part > LARGE || self.pixels > MOST_PIXELS {
            return self.end(Why::Picture);
        }
        let mut made = None;
        match &image {
            Image::Stencil(stencil) => stencil.with_stencil(
                |mask, paint| {
                    if let Paint::Color(colour) = paint {
                        let [r, g, b, a] = colour.to_rgba().to_rgba8();
                        let one = |cover: &u8| [r, g, b, (u16::from(*cover) * u16::from(a) / 255) as u8];
                        let rgba = mask.data.iter().flat_map(one).collect();
                        made = RgbaImage::from_raw(mask.width, mask.height, rgba)
                            .map(|made| (made, mask.scale_factors));
                    }
                },
                None,
            ),
            Image::Raster(raster) => raster.with_rgba(
                |data, alpha| {
                    let scale = data.scale_factors();
                    made = coloured(data, alpha).map(|made| (made, scale));
                },
                None,
            ),
        }
        match made {
            Some((made, (x, y))) => {
                self.picture(&made, at * Affine::scale_non_uniform(f64::from(x), f64::from(y)));
            }
            // It may be damaged, or of a kind that is not read. Seen as pixels it is left out too.
            None => self.end(Why::Effects),
        }
    }
}

fn coloured(data: ImageData, alpha: Option<LumaData>) -> Option<RgbaImage> {
    let (width, height) = (data.width(), data.height());
    let mut made = match data {
        ImageData::Rgb(rgb) => image::DynamicImage::from(image::RgbImage::from_raw(width, height, rgb.data)?),
        ImageData::Luma(luma) => {
            image::DynamicImage::from(image::GrayImage::from_raw(width, height, luma.data)?)
        }
    }
    .into_rgba8();
    if let Some(alpha) = alpha {
        let alpha = image::GrayImage::from_raw(alpha.width, alpha.height, alpha.data)?;
        if alpha.width() == 0 || alpha.height() == 0 {
            return None;
        }
        let along = |at: u32, of: u32, there: u32| (u64::from(at) * u64::from(there) / u64::from(of)) as u32;
        for (x, y, pixel) in made.enumerate_pixels_mut() {
            pixel.0[3] =
                alpha.get_pixel(along(x, width, alpha.width()), along(y, height, alpha.height())).0[0];
        }
    }
    Some(made)
}

/// With no more figures than it needs.
fn short(n: f64) -> String {
    let mut text = format!("{n:.1}");
    if text.ends_with(".0") {
        text.truncate(text.len() - 2);
    }
    text
}

/// A path in whole units, each step counted from the one before, and how many steps it has.
fn written(path: &BezPath) -> (String, usize) {
    let mut out = String::new();
    let mut now = (0i64, 0i64);
    let mut start = now;
    let mut points = 0;
    let round = |p: Point| {
        let side = |n: f64| if n.is_finite() { n.clamp(-FARTHEST, FARTHEST).round() as i64 } else { 0 };
        (side(p.x), side(p.y))
    };
    let step = |out: &mut String, letter: char, now: &(i64, i64), to: &[(i64, i64)]| {
        out.push(letter);
        for (at, (x, y)) in to.iter().enumerate() {
            let (x, y) = (x - now.0, y - now.1);
            if at > 0 && x >= 0 {
                out.push(' ');
            }
            let _ = write!(out, "{x}");
            if y >= 0 {
                out.push(' ');
            }
            let _ = write!(out, "{y}");
        }
    };
    for piece in path.elements() {
        points += 1;
        let to = match *piece {
            PathEl::MoveTo(p) => {
                now = round(p);
                start = now;
                step(&mut out, 'M', &(0, 0), &[now]);
                continue;
            }
            PathEl::ClosePath => {
                out.push('z');
                now = start;
                continue;
            }
            PathEl::LineTo(p) => {
                let to = round(p);
                step(&mut out, 'l', &now, &[to]);
                to
            }
            PathEl::QuadTo(a, p) => {
                let to = round(p);
                step(&mut out, 'q', &now, &[round(a), to]);
                to
            }
            PathEl::CurveTo(a, b, p) => {
                let to = round(p);
                step(&mut out, 'c', &now, &[round(a), round(b), to]);
                to
            }
        };
        now = to;
    }
    (out, points)
}
