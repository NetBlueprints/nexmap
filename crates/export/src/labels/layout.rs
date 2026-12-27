//! Sets labels out in millimetres: what goes where on one label, and which label
//! lands where on which page.

use std::f64::consts::PI;

use nexmap_art::Rgb;
use nexmap_model::{Point, Rect};
use qrcode::{Color, EcLevel, QrCode, Version};

use super::{Label, LabelLine, Stock, millimetres};
use crate::{
    colour::BLACK,
    draw::{Affine, Anchor, Drawing, Item, Paint, Seg, Text},
    fonts::{self, Font},
    logo::Mark,
};

/// 5 pt: the smallest type that can be read on a label.
const MIN_TEXT: f64 = 1.76;
const MAX_BODY: f64 = 3.9;
const HEAD: f64 = 1.3;
const LINE: f64 = 1.2;
/// Height of capitals over font size, to centre a line by eye.
const CAP: f64 = 0.71;
/// The smallest dot of a code that phones read from a laser or 180 dpi print.
const MIN_MODULE: f64 = 0.25;
/// Sizes to try, largest first: a code gives up size before text is cut short.
const MODULES: [f64; 4] = [0.5, 0.42, 0.35, 0.3];
/// Blank modules a scanner needs on every side.
const QUIET: f64 = 4.;
/// A denser code would not scan at the size of a label.
const MOST_VERSION: i16 = 10;
const SWATCH: f64 = 1.6;
/// Lower than this nobody can tell what a logo is.
const LEAST_LOGO: f64 = 2.2;
/// Printers drift, so nothing is set right at the cut edge.
const PAD: f64 = 1.6;

/// How a label goes on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    #[default]
    Flat,
    /// Folded round a cable, with the text on both faces.
    Flag,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum TapeLength {
    /// Cuts each label to its text.
    #[default]
    Auto,
    Millimetres(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct JobOptions {
    pub stock: Stock,
    pub style: Style,
    /// Outside diameter of the cable a flag folds round, in millimetres.
    pub cable: f64,
    /// How many of each.
    pub copies: usize,
    /// The first free label on a part-used sheet, from 1.
    pub start: usize,
    pub tape_length: TapeLength,
    /// Moves everything on a sheet, for a printer that feeds off centre.
    pub nudge: (f64, f64),
    /// The project's logo, small, on every label that has room for it.
    pub logo: Option<Mark>,
}

impl JobOptions {
    pub fn new(stock: Stock) -> Self {
        Self {
            stock,
            style: Style::Flat,
            cable: 6.,
            copies: 1,
            start: 1,
            tape_length: TapeLength::Auto,
            nudge: (0., 0.),
            logo: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Shape {
    Text {
        x: f64,
        y: f64,
        size: f64,
        bold: bool,
        text: String,
    },
    Swatch {
        x: f64,
        y: f64,
        h: f64,
        colour: Rgb,
    },
    Qr {
        x: f64,
        y: f64,
        size: f64,
        text: String,
    },
    /// At the right of its room, and half way down.
    Logo {
        x: f64,
        y: f64,
        room: (f64, f64),
        mark: Mark,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Face {
    shapes: Vec<Shape>,
    /// Something was cut short or left off.
    cut: bool,
    /// A code was asked for but would be too fine to scan.
    no_code: bool,
    /// The logo was asked for but would leave too little for the text.
    no_logo: bool,
}

fn font(bold: bool) -> Font {
    if bold { Font::SansSemi } else { Font::Sans }
}

fn width(line: &LabelLine, size: f64, bold: bool) -> f64 {
    fonts::width(font(bold), &line.whole(), size)
}

/// Shortens a line to fit: the middle gives way, never the port behind it.
fn fit_line(line: &LabelLine, size: f64, bold: bool, room: f64) -> (String, bool) {
    if width(line, size, bold) <= room {
        return (line.whole(), false);
    }
    let measure = |t: &str| fonts::width(font(bold), t, size);
    let left = room - measure(&line.lead) - measure(&line.tail);
    let middle =
        if line.text.is_empty() { String::new() } else { fonts::fit(font(bold), &line.text, size, left) };
    if !middle.is_empty() {
        return (format!("{}{middle}{}", line.lead, line.tail), true);
    }
    // Alone, the port still says where the plug goes.
    let tail = line.tail.trim();
    if !tail.is_empty() && measure(tail) <= room {
        return (tail.to_owned(), true);
    }
    let whole = line.whole();
    (fonts::fit(font(bold), if tail.is_empty() { &whole } else { tail }, size, room), true)
}

/// Encodes with correction that survives a scratch, or a little less when that
/// makes the difference between fitting and not.
fn encode(text: &str) -> Option<QrCode> {
    if text.is_empty() {
        return None;
    }
    [EcLevel::M, EcLevel::L].into_iter().find_map(|level| {
        let code = QrCode::with_error_correction_level(text, level).ok()?;
        matches!(code.version(), Version::Normal(v) if v <= MOST_VERSION).then_some(code)
    })
}

/// The room a logo gets on a face this large, and how much of its width it takes. `None`
/// where too little would be left for the text, or for the logo.
fn logo_room(mark: &Mark, w: f64, h: f64) -> Option<((f64, f64), f64)> {
    let room = ((w * 0.26).min(24.), (h * 0.62).min(11.));
    let size = mark.fit(room.0, room.1);
    (w - room.0 >= 22. && size.0 >= 4. && size.1 >= LEAST_LOGO).then_some((room, size.0))
}

/// How large a wide logo could be on a face this large, the largest first. In its usual share it
/// would be too low to read, and there is often more room beside the shorter lines.
fn wide_sizes(mark: &Mark, w: f64, h: f64) -> impl Iterator<Item = (f64, f64)> {
    let most = (w * 0.5).min(24.);
    let sizes = [3.4, 3., 2.6, LEAST_LOGO].map(|tall| (mark.fit(f64::INFINITY, tall).0, tall));
    sizes.into_iter().filter(move |(wide, tall)| *wide <= most && *tall <= h * 0.62)
}

/// Where a wide logo stands at the right of a face.
#[derive(Clone, Copy, Debug, PartialEq)]
enum At {
    Middle,
    Top,
    Bottom,
}

/// How a logo stands on all labels of a job that have no room for it in its usual share.
#[derive(Clone, Copy, Debug)]
struct Wide {
    size: (f64, f64),
    /// Tried in turn: where most labels have room comes first.
    places: [At; 3],
}

/// The top left corner of a logo of this size on a face whose text is set, if it is free there.
fn free(face: &Face, (w, h): (f64, f64), edge: f64, (wide, tall): (f64, f64), at: At) -> Option<(f64, f64)> {
    const GAP: f64 = 1.2;
    let pad = edge.max(PAD.min(h * 0.1));
    let x = w - PAD.min(w * 0.08) - wide;
    let y = match at {
        At::Middle => (h - tall) / 2.,
        At::Top => pad,
        At::Bottom => h - pad - tall,
    };
    let clear = |shape: &Shape| {
        let (right, top, bottom) = match shape {
            Shape::Text { x, y, size, bold, text } => {
                (x + fonts::width(font(*bold), text, *size), y - size * 0.8, y + size * 0.25)
            }
            Shape::Swatch { x, y, h, .. } => (x + SWATCH, *y, y + h),
            Shape::Qr { x, y, size, .. } => (x + size, *y, y + size),
            Shape::Logo { x, y, room, .. } => (x + room.0, *y, y + room.1),
        };
        right + GAP <= x || bottom + GAP / 2. <= y || top - GAP / 2. >= y + tall
    };
    face.shapes.iter().all(clear).then_some((x, y))
}

/// Sets a label beside the logo, where there is one and it has room. `wide` is for a logo that has
/// none in its usual share: it goes where the label is empty, and the text stays as it is.
fn face(
    label: &Label,
    code: Option<usize>,
    (w, h): (f64, f64),
    edge: f64,
    logo: Option<&Mark>,
    wide: Option<Wide>,
) -> Face {
    let Some(mark) = logo else { return face_alone(label, code, w, h, edge) };
    let Some((room, width)) = logo_room(mark, w, h) else {
        let mut out = face_alone(label, code, w, h, edge);
        let place = wide.and_then(|wide| {
            let at = wide.places.into_iter().find_map(|at| free(&out, (w, h), edge, wide.size, at))?;
            Some((at, wide.size))
        });
        match place {
            Some(((x, y), room)) => out.shapes.push(Shape::Logo { x, y, room, mark: mark.clone() }),
            None => out.no_logo = true,
        }
        return out;
    };
    let pad = PAD.min(w * 0.08);
    let taken = width + pad;
    let mut out = face_alone(label, code, w - taken, h, edge);
    let (x, y) = (w - pad - room.0, (h - room.1) / 2.);
    out.shapes.push(Shape::Logo { x, y, room, mark: mark.clone() });
    out
}

/// The largest size at which a wide logo still stands on as many labels as at the smallest, so
/// that it is of one size on all of them, and as often as can be in one place.
fn wide_logo(mark: &Mark, faces: &[(&Label, Option<usize>, f64, f64)], h: f64, edge: f64) -> Option<Wide> {
    let without = faces.iter().filter(|(.., own)| *own >= 5. && logo_room(mark, *own, h).is_none());
    let set: Vec<(Face, f64)> =
        without.map(|(label, code, _, own)| (face_alone(label, *code, *own, h, edge), *own)).collect();
    let widest = set.iter().map(|(_, own)| *own).fold(0., f64::max);
    let mut best: Option<(usize, Wide)> = None;
    for size in wide_sizes(mark, widest, h) {
        let mut all = 0;
        let mut each = [(At::Middle, 0), (At::Top, 0), (At::Bottom, 0)];
        for (face, own) in &set {
            let mut any = false;
            for (at, count) in &mut each {
                let is_free = free(face, (*own, h), edge, size, *at).is_some();
                *count += usize::from(is_free);
                any |= is_free;
            }
            all += usize::from(any);
        }
        // The first of equals stays, which is the middle, and the larger size.
        each.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        if all > best.as_ref().map_or(0, |(most, _)| *most) {
            best = Some((all, Wide { size, places: each.map(|(at, _)| at) }));
        }
    }
    best.map(|(_, wide)| wide)
}

/// Sets a label on a face, its top left corner at 0, 0.
fn face_alone(label: &Label, code: Option<usize>, w: f64, h: f64, edge: f64) -> Face {
    let mut out = face_at(label, code, w, h, edge, MODULES[0]);
    if code.is_some() && !out.no_code {
        for most in MODULES.into_iter().skip(1) {
            if !out.cut {
                break;
            }
            out = face_at(label, code, w, h, edge, most);
        }
    }
    out
}

fn module(code: Option<usize>, w: f64, h: f64, edge: f64, has_text: bool, most: f64) -> f64 {
    let Some(modules) = code.map(|m| m as f64) else { return 0. };
    // The blank margin may use the label's own edge.
    let across = h.min((w - edge) * if has_text { 0.5 } else { 1. });
    let size = most.min(across / (modules + 2. * QUIET)).min((h - 2. * edge) / modules);
    if size < MIN_MODULE - 1e-9 { 0. } else { size }
}

fn face_at(label: &Label, code: Option<usize>, w: f64, h: f64, edge: f64, most: f64) -> Face {
    let pad_y = edge.max(PAD.min(h * 0.1));
    let pad_x = PAD.min(w * 0.08);
    let mut out = Face::default();
    let (mut left, mut right) = (pad_x, w - pad_x);
    if let Some(colour) = label.colour {
        out.shapes.push(Shape::Swatch { x: left, y: pad_y, h: h - 2. * pad_y, colour });
        left += SWATCH + 1.2;
    }
    let module = module(code, w, h, edge, !label.lines.is_empty(), most);
    if let (Some(modules), Some(text), true) = (code, &label.qr, module > 0.) {
        let size = modules as f64 * module;
        let x = if label.lines.is_empty() {
            (left + right - size) / 2.
        } else {
            w - pad_x.max(QUIET * module) - size
        };
        out.shapes.push(Shape::Qr { x, y: (h - size) / 2., size, text: text.clone() });
        right = x - QUIET * module;
    }
    out.no_code = label.qr.is_some() && module == 0.;

    let (room, tall) = (right - left, h - 2. * pad_y);
    let mut lines: Vec<&LabelLine> = label.lines.iter().collect();
    let units =
        |lines: &[&LabelLine]| lines.iter().map(|l| if l.head { HEAD } else { 1. } * LINE).sum::<f64>();
    while lines.len() > 1 && tall / units(&lines) < MIN_TEXT {
        lines.pop();
        out.cut = true;
    }
    if lines.is_empty() || room < 2. {
        out.cut |= !lines.is_empty();
        return out;
    }
    // As large as the height allows, eased down together for long lines so that
    // the sizes stay even.
    let largest = MAX_BODY.min(tall / units(&lines));
    let wanted = |l: &LabelLine| room / width(l, 1., l.head).max(0.01);
    let narrowest = lines.iter().filter(|l| !l.head).map(|l| wanted(l)).fold(f64::INFINITY, f64::min);
    let has_body = narrowest.is_finite();
    let body = if has_body { largest.min(narrowest.max(largest * 0.75)) } else { largest * 0.75 };
    let set: Vec<(String, f64, bool)> = lines
        .iter()
        .map(|l| {
            let ideal = if l.head { largest * HEAD } else { body };
            // A heading is cut short sooner than set smaller than what is under it.
            let least = if l.head && has_body { MIN_TEXT.max(body.min(narrowest)) } else { MIN_TEXT };
            let size = ideal.min(least.max(wanted(l)));
            let (text, cut) = fit_line(l, size, l.head, room);
            out.cut |= cut;
            (text, size, l.head)
        })
        .collect();
    let mut y = (h - set.iter().map(|l| l.1 * LINE).sum::<f64>()) / 2.;
    for (text, size, bold) in set {
        if !text.is_empty() {
            out.shapes.push(Shape::Text { x: left, y: y + (LINE + CAP) * size / 2., size, bold, text });
        }
        y += size * LINE;
    }
    out
}

/// The length of tape a label's text wants at the size its width allows.
fn tape_length(label: &Label, code: Option<usize>, h: f64, edge: f64) -> f64 {
    let pad_y = edge.max(PAD.min(h * 0.1));
    let mut lines: Vec<&LabelLine> = label.lines.iter().collect();
    let units =
        |lines: &[&LabelLine]| lines.iter().map(|l| if l.head { HEAD } else { 1. } * LINE).sum::<f64>();
    while lines.len() > 1 && (h - 2. * pad_y) / units(&lines) < MIN_TEXT {
        lines.pop();
    }
    let size = if lines.is_empty() { 0. } else { MAX_BODY.min((h - 2. * pad_y) / units(&lines)) };
    let text =
        lines.iter().map(|l| width(l, size * if l.head { HEAD } else { 1. }, l.head)).fold(0., f64::max);
    let swatch = if label.colour.is_some() { SWATCH + 1.2 } else { 0. };
    // As if the label were very long, since the length is what is being decided.
    let module = module(code, 1000., h, edge, !lines.is_empty(), MODULES[0]);
    let modules = code.unwrap_or(0) as f64;
    let qr = if module > 0. { modules * module + QUIET * module + PAD.max(QUIET * module) - PAD } else { 0. };
    let need = 2. * PAD + swatch + text + qr + 0.2;
    // A code gets at most half the face, so short text still needs room for it.
    let half =
        if module > 0. && !lines.is_empty() { (modules + 2. * QUIET) * module * 2. + edge } else { 0. };
    need.max(half).ceil()
}

const SHORTEST_TAPE: f64 = 12.;
const LONGEST_TAPE: f64 = 120.;

struct Laid {
    width: f64,
    shapes: Vec<Shape>,
}

/// Labels laid out and ready to print. Pages are drawn when asked for, as a large
/// project runs to hundreds.
pub struct Job {
    /// Labels printed, copies included.
    pub total: usize,
    pub pages: usize,
    pub per_page: usize,
    /// The first label still free on the last sheet, unless it is full.
    pub next_free: Option<usize>,
    /// Different labels with something cut short or left off.
    pub cut: usize,
    /// Different labels too small for the code they should have.
    pub without_code: usize,
    /// Different labels too small for the logo they should have.
    pub without_logo: usize,
    laid: Vec<Laid>,
    options: JobOptions,
    height: f64,
    copies: usize,
    first: usize,
}

impl Job {
    pub fn new(labels: &[Label], options: JobOptions) -> Self {
        let within =
            |n: f64, low: f64, high: f64, or: f64| if n.is_finite() { n.clamp(low, high) } else { or };
        let copies = options.copies.clamp(1, 100);
        let flag = options.style == Style::Flag;
        let wrap = if flag { PI * within(options.cable, 1., 40., 6.) } else { 0. };
        let (height, edge) = match options.stock {
            Stock::Sheet(s) => (s.height, 0.),
            Stock::Tape(t) => (t.width, t.edge),
        };
        let (mut cut, mut without_code, mut without_logo) = (0, 0, 0);
        let logo = options.logo.as_ref();
        let faces: Vec<(&Label, Option<usize>, f64, f64)> = labels
            .iter()
            .map(|label| {
                let code = label.qr.as_deref().and_then(encode).map(|c| c.width());
                let width = match (options.stock, options.tape_length) {
                    (Stock::Sheet(s), _) => s.width,
                    (_, TapeLength::Auto) => {
                        let mut face = tape_length(label, code, height, edge);
                        if let Some(mark) = logo {
                            // It takes a share of the length, so the rest has to be long enough.
                            face = (face / 0.74 + PAD).max(24.);
                            if logo_room(mark, face, height).is_none() {
                                face = tape_length(label, code, height, edge);
                                if let Some((wide, _)) = wide_sizes(mark, 48., height).next() {
                                    face = (face + wide + PAD).max(wide * 2.);
                                }
                            }
                        }
                        let face = face.clamp(SHORTEST_TAPE, LONGEST_TAPE);
                        if flag { (face * 2. + wrap).ceil() } else { face }
                    }
                    (_, TapeLength::Millimetres(n)) => within(n, 8., 500., 60.),
                };
                let own = if flag { ((width - wrap) / 2.).max(0.) } else { width };
                (label, code, width, own)
            })
            .collect();
        let wide = logo.and_then(|mark| wide_logo(mark, &faces, height, edge));
        let laid: Vec<Laid> = faces
            .into_iter()
            .map(|(label, code, width, own)| {
                let face = if own < 5. {
                    Face { cut: true, no_code: label.qr.is_some(), ..Face::default() }
                } else {
                    face(label, code, (own, height), edge, logo, wide)
                };
                cut += usize::from(face.cut);
                without_code += usize::from(face.no_code);
                without_logo += usize::from(face.no_logo);
                let mut shapes = face.shapes;
                if flag {
                    let by = own + wrap;
                    let far: Vec<Shape> = shapes.iter().cloned().map(|s| s.shifted(by)).collect();
                    shapes.extend(far);
                }
                Laid { width, shapes }
            })
            .collect();
        let total = laid.len() * copies;
        let (per_page, first) = match options.stock {
            Stock::Sheet(s) => (s.columns * s.rows, options.start.clamp(1, s.columns * s.rows) - 1),
            Stock::Tape(_) => (1, 0),
        };
        let used = (first + total) % per_page;
        Self {
            total,
            pages: if total == 0 { 0 } else { (first + total).div_ceil(per_page) },
            per_page,
            next_free: (total > 0 && used > 0).then_some(used + 1),
            cut,
            without_code,
            without_logo,
            laid,
            options,
            height,
            copies,
            first,
        }
    }

    /// Labels that did not come out whole, in words.
    pub fn notes(&self) -> Vec<String> {
        let mut out = Vec::new();
        let count = |n| crate::names::plural_as(n, "label has", "labels have");
        if self.cut > 0 {
            out.push(format!(
                "{} text cut short. Print fewer fields, or use larger labels.",
                count(self.cut)
            ));
        }
        if self.without_code > 0 {
            out.push(format!("{} no QR code, as it would be too fine to scan.", count(self.without_code)));
        }
        if self.without_logo > 0 {
            out.push(format!("{} no logo, as there is no room for it.", count(self.without_logo)));
        }
        out
    }

    /// One page, from 0, in millimetres.
    pub fn page(&self, page: usize) -> Drawing {
        let at = |n: usize| self.laid.get(n / self.copies);
        match self.options.stock {
            Stock::Tape(_) => {
                let Some(label) = at(page) else { return millimetres(SHORTEST_TAPE, self.height) };
                let mut drawing = millimetres(label.width, self.height);
                drawing.items = draw(&label.shapes);
                drawing
            }
            Stock::Sheet(sheet) => {
                let (width, height) = sheet.page.millimetres();
                let mut drawing = millimetres(width, height);
                let nudge = |n: f64| if n.is_finite() { n.clamp(-20., 20.) } else { 0. };
                for slot in 0..self.per_page {
                    let Some(n) = (page * self.per_page + slot).checked_sub(self.first) else { continue };
                    let Some(label) = at(n) else { break };
                    let x = sheet.left
                        + (slot % sheet.columns) as f64 * sheet.pitch_x
                        + nudge(self.options.nudge.0);
                    let y = sheet.top
                        + (slot / sheet.columns) as f64 * sheet.pitch_y
                        + nudge(self.options.nudge.1);
                    drawing.push(Item::placed(Affine::shift(x, y), None, draw(&label.shapes)));
                }
                drawing
            }
        }
    }
}

impl Shape {
    fn shifted(mut self, by: f64) -> Self {
        match &mut self {
            Self::Text { x, .. } | Self::Swatch { x, .. } | Self::Qr { x, .. } | Self::Logo { x, .. } => {
                *x += by
            }
        }
        self
    }
}

fn draw(shapes: &[Shape]) -> Vec<Item> {
    let mut items = Vec::new();
    for shape in shapes {
        match shape {
            Shape::Swatch { x, y, h, colour } => {
                // A hairline, so that a white cable's swatch shows on white stock.
                let paint = Paint::fill(*colour).edge([0x8a; 3], 0.1);
                items.push(Item::rect(*x, *y, SWATCH, *h, 0., paint));
            }
            Shape::Text { x, y, size, bold, text } => {
                items
                    .push(Item::Text(Text::new(*x, *y, *size, text.clone()).font(font(*bold)).colour(BLACK)));
            }
            Shape::Logo { x, y, room, mark } => {
                let room = Rect { x: *x, y: *y, width: room.0, height: room.1 };
                items.extend(mark.draw(room, Anchor::End));
            }
            Shape::Qr { x, y, size, text } => {
                let Some(code) = encode(text) else { continue };
                let modules = code.width();
                let m = size / modules as f64;
                let colours = code.to_colors();
                // One path, filled once: separate squares can show seams.
                let mut segs = Vec::new();
                for (row, cells) in colours.chunks(modules).enumerate() {
                    let mut from = None;
                    for column in 0..=modules {
                        let dark = cells.get(column) == Some(&Color::Dark);
                        match (dark, from) {
                            (true, None) => from = Some(column),
                            (false, Some(start)) => {
                                let at =
                                    |c: usize, r: usize| Point { x: x + c as f64 * m, y: y + r as f64 * m };
                                segs.extend([
                                    Seg::Move(at(start, row)),
                                    Seg::Line(at(column, row)),
                                    Seg::Line(at(column, row + 1)),
                                    Seg::Line(at(start, row + 1)),
                                    Seg::Close,
                                ]);
                                from = None;
                            }
                            _ => {}
                        }
                    }
                }
                items.push(Item::Path { segs, paint: Paint::fill(BLACK) });
            }
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::labels::{sheets, tapes};

    fn line(lead: &str, text: &str, tail: &str) -> LabelLine {
        LabelLine { lead: lead.into(), text: text.into(), tail: tail.into(), head: false }
    }

    fn label() -> Label {
        let head = LabelLine { head: true, ..line("", "UPLINK-1", "") };
        Label {
            lines: vec![
                head,
                line("", "core-sw-01", "  Gi1/0/13"),
                line("To ", "PP01", "  24"),
                line("", "Blue  10 ft", ""),
            ],
            colour: Some([0x25, 0x63, 0xeb]),
            qr: None,
        }
    }

    fn code(text: &str) -> Option<usize> {
        encode(text).map(|c| c.width())
    }

    fn sheet_job(labels: &[Label], id: usize, edit: impl FnOnce(&mut JobOptions)) -> Job {
        let mut options = JobOptions::new(Stock::Sheet(sheets()[id]));
        edit(&mut options);
        Job::new(labels, options)
    }

    #[test]
    fn everything_stays_on_the_label_on_every_stock() {
        let long = Label {
            lines: vec![
                LabelLine {
                    head: true,
                    ..line("", "A very long cable label that nobody should ever have typed", "")
                },
                line("", "distribution-switch-building-nine-floor-two", "  TenGigabitEthernet1/0/48"),
                line("To ", &"W".repeat(200), ""),
                line("", "a", ""),
                line("", "b", ""),
            ],
            qr: Some("HQ/28/RK001/SW01/Gi1/0/13".into()),
            ..label()
        };
        let short = Label { qr: Some("SW01".into()), ..label() };
        let sheets = sheets().iter().map(|s| (s.width, s.height, 0.));
        let tapes = tapes().iter().map(|t| (60., t.width, t.edge));
        for (w, h, edge) in sheets.chain(tapes).chain([(8., 5., 0.), (210., 290., 0.)]) {
            for l in [&long, &label(), &short] {
                for s in face_alone(l, l.qr.as_deref().and_then(code), w, h, edge).shapes {
                    let (right, top, bottom) = match &s {
                        Shape::Text { x, y, size, bold, text } => {
                            assert!(*size >= MIN_TEXT * 0.5, "{w}×{h}");
                            (x + fonts::width(font(*bold), text, *size), y - size * 0.8, y + size * 0.25)
                        }
                        Shape::Swatch { x, y, h, .. } => (x + SWATCH, *y, y + h),
                        Shape::Qr { x, y, size, .. } => (x + size, *y, y + size),
                        Shape::Logo { x, y, room, .. } => (x + room.0, *y, y + room.1),
                    };
                    assert!(right <= w + 0.01 && top >= -0.01 && bottom <= h + 0.01, "{w}×{h} {s:?}");
                }
            }
        }
    }

    #[test]
    fn a_wide_logo_stands_beside_short_text_and_takes_nothing_from_it() {
        let of_shape = |size| Mark::plain("data:image/png;base64,", size);
        let logos = |job: &Job| -> Vec<(f64, f64)> {
            let shapes = job.laid.iter().flat_map(|laid| &laid.shapes);
            let fits = shapes.filter_map(|s| {
                if let Shape::Logo { room, mark, .. } = s { Some(mark.fit(room.0, room.1)) } else { None }
            });
            fits.collect()
        };
        let short = |name: &str| Label { lines: vec![line("", name, ""), line("U", "28", "")], ..label() };
        let names = ["FW-1", "CORE-1", "ACC-1", "SRV-1"].map(short);
        let sheet = |labels: &[Label], logo: Option<Mark>| sheet_job(labels, 0, |o| o.logo = logo);
        let words = |job: &Job| -> Vec<(String, f64)> {
            let shapes = job.laid.iter().flat_map(|laid| &laid.shapes);
            let words = shapes.filter_map(|s| {
                if let Shape::Text { text, size, .. } = s { Some((text.clone(), *size)) } else { None }
            });
            words.collect()
        };
        for aspect in [2., 3.5, 5., 6.] {
            let job = sheet(&names, Some(of_shape((100. * aspect, 100.))));
            assert!(job.without_logo == 0, "{aspect}: {:?}", job.notes());
            let all = logos(&job);
            assert!(all.len() == 4 && all.iter().all(|one| *one == all[0]), "one size: {all:?}");
            assert!(all[0].1 >= LEAST_LOGO - 1e-9 && all[0].0 <= 19.1, "{aspect}: {all:?}");
        }
        assert_eq!(words(&sheet(&names, Some(of_shape((600., 100.))))), words(&sheet(&names, None)));
        // One that is full of text keeps that, and the others have the logo all the same.
        let full = Label { lines: vec![line("", &"W".repeat(40), ""); 9], ..label() };
        let coded = Label { qr: Some("HQ/28/SW01".into()), ..names[0].clone() };
        let mixed = [names[0].clone(), full, label(), coded];
        let job = sheet(&mixed, Some(of_shape((600., 100.))));
        assert!(job.without_logo == 1 && logos(&job).len() == 3, "{:?}", job.notes());
        assert_eq!(words(&job), words(&sheet(&mixed, None)));
        for laid in &job.laid {
            let Some((logo, others)) = laid.shapes.split_last() else { continue };
            let Shape::Logo { x, y, room, .. } = logo else { continue };
            assert!(*x >= 0. && x + room.0 <= laid.width && *y >= 0. && y + room.1 <= 21.2);
            for other in others {
                if let Shape::Qr { x: left, y: top, size, .. } = other {
                    assert!(left + size < *x || top + size < *y || y + room.1 < *top, "over the code");
                }
            }
        }
        // A line is no logo.
        assert_eq!(sheet(&names, Some(of_shape((3000., 100.)))).without_logo, 4);
        // A tape grows by what it takes.
        for tape in tapes().iter().filter(|tape| tape.width >= 9.) {
            let with = |logo| Job::new(&names, JobOptions { logo, ..JobOptions::new(Stock::Tape(*tape)) });
            let (plain, job) = (with(None), with(Some(of_shape((600., 100.)))));
            assert!(job.without_logo == 0 && words(&job) == words(&plain), "{}", tape.id);
        }
    }

    #[test]
    fn a_long_name_gives_way_and_the_port_stays() {
        let l = line("To ", "distribution-switch-09", "  Gi1/0/13");
        let (text, cut) = fit_line(&l, 2., false, 25.);
        assert!(cut && text.starts_with("To dist") && text.ends_with("…  Gi1/0/13"), "{text}");
        assert!(fonts::width(Font::Sans, &text, 2.) <= 25.);
        assert_eq!(fit_line(&l, 2., false, 10.).0, "Gi1/0/13");
    }

    #[test]
    fn the_least_important_lines_go_first() {
        let l = Label { colour: None, ..label() };
        let f = face_alone(&l, None, 38., 6., 0.);
        assert!(f.cut && f.shapes.len() < 4);
        assert!(matches!(&f.shapes[0], Shape::Text { text, .. } if text == "UPLINK-1"));
    }

    #[test]
    fn a_code_is_drawn_only_when_it_can_be_scanned() {
        let text = "HQ/28/RK001/SW01/Gi1/0/13";
        let l = Label { qr: Some(text.into()), ..label() };
        let f = face_alone(&l, code(text), 63.5, 38.1, 0.);
        let (at, size) = f
            .shapes
            .iter()
            .find_map(|s| if let Shape::Qr { x, size, .. } = s { Some((*x, *size)) } else { None })
            .unwrap();
        assert!(size / code(text).unwrap() as f64 >= MIN_MODULE);
        for s in &f.shapes {
            if let Shape::Text { x, size, bold, text, .. } = s {
                assert!(x + fonts::width(font(*bold), text, *size) <= at - QUIET * MIN_MODULE);
            }
        }
        let long = "x".repeat(150);
        let l = Label { qr: Some(long.clone()), ..label() };
        assert!(face_alone(&l, code(&long), 25.4, 10., 0.).no_code);
        assert_eq!(code(&"x".repeat(5000)), None);
    }

    #[test]
    fn a_part_used_sheet_is_filled_from_the_chosen_label() {
        let many = vec![label(); 70];
        let job = sheet_job(&many, 0, |o| o.start = 11);
        assert_eq!((job.total, job.pages, job.per_page, job.next_free), (70, 2, 65, Some(16)));
        let first = job.page(0);
        assert_eq!((first.items.len(), job.page(1).items.len()), (55, 15));
        let Item::Group(group) = &first.items[0] else { panic!("a label is a group") };
        assert!(
            (group.transform.0[4] - 4.75).abs() < 1e-9 && (group.transform.0[5] - (10.7 + 42.4)).abs() < 1e-9
        );
        assert_eq!(sheet_job(&many[..65], 0, |_| {}).next_free, None);
        assert_eq!(sheet_job(&[], 0, |o| o.start = 5).pages, 0);
    }

    #[test]
    fn a_flag_repeats_its_text_beside_a_blank_strip() {
        let job = sheet_job(&[label()], 1, |o| o.style = Style::Flag);
        let texts: Vec<f64> = job.laid[0]
            .shapes
            .iter()
            .filter_map(|s| if let Shape::Text { x, .. } = s { Some(*x) } else { None })
            .collect();
        assert_eq!(texts.len(), 8);
        let half = (63.5 - PI * 6.) / 2.;
        assert!(texts[..4].iter().all(|x| *x < half) && texts[4..].iter().all(|x| *x > half + PI * 6.));
    }

    #[test]
    fn tape_is_cut_to_its_text_or_to_a_length() {
        let short = Label { lines: vec![line("", "B", "")], ..Label::default() };
        for tape in tapes() {
            let job = Job::new(&[label(), short.clone()], JobOptions::new(Stock::Tape(*tape)));
            assert_eq!(job.pages, 2);
            let (a, b) = (job.page(0).view, job.page(1).view);
            assert!(a.height == tape.width && a.width > b.width);
            assert!(job.cut == 0 || tape.width < 12., "{}", tape.id);
        }
        let options = JobOptions {
            tape_length: TapeLength::Millimetres(70.),
            ..JobOptions::new(Stock::Tape(tapes()[1]))
        };
        assert_eq!(Job::new(&[label()], options).page(0).view.width, 70.);
    }

    #[test]
    fn ten_thousand_labels_are_planned_quickly() {
        let labels: Vec<Label> = (0..10_000)
            .map(|i| Label { qr: Some(format!("HQ/28/RK001/SW{i}/Gi1/0/13")), ..label() })
            .collect();
        let job = sheet_job(&labels, 0, |o| o.copies = 2);
        assert_eq!(job.total, 20_000);
        assert!(!job.page(job.pages - 1).items.is_empty());
    }
}
