//! Lays out and draws formatted text: notes on the drawing, and the editor for them.

use std::ops::Range;

use gpui_kit::{
    App, Bounds, FontStyle, FontWeight, Hsla, Pixels, Point, SharedString, StrikethroughStyle, TextAlign,
    TextRun, UnderlineStyle, Window, WrappedLine, font, point, px, size,
};
use nexmap_model::{Align, Mark, ObjectContent};

use super::rich::{Kind, Line, Prose};
use crate::theme::{MONO, SANS};

pub const PADDING: f64 = 10.;
const DEFAULT_SIZE: f64 = 13.;
const LEADING: f64 = 1.45;
/// Between one line of the text and the next, against the text size.
const GAP: f64 = 0.23;
/// How far items of a list stand in, against the text size.
const INDENT: f64 = 1.45;
/// Lines of a note that are drawn. Files are untrusted, and nobody reads a longer
/// note on a diagram.
const MOST_LINES: usize = 200;
const LONGEST: usize = 4000;

/// Against the note's text size.
fn scale(kind: Kind) -> f64 {
    match kind {
        Kind::Heading => 1.25,
        Kind::Code => 0.9,
        _ => 1.,
    }
}

/// Text that is safe to draw, with every letter as long as it was.
fn clean(text: &str) -> impl Iterator<Item = char> {
    text.chars().map(|c| match c {
        '\n' => c,
        // Two bytes, as are the control characters past ASCII.
        c if c.is_control() => {
            if c.len_utf8() == 1 {
                ' '
            } else {
                '\u{a0}'
            }
        }
        c => c,
    })
}

/// A line of formatted text, broken into rows.
pub struct Laid {
    /// The parts between its own line breaks, with the byte each begins at.
    parts: Vec<(usize, WrappedLine)>,
    marker: Option<WrappedLine>,
    indent: Pixels,
    top: Pixels,
    leading: Pixels,
    align: TextAlign,
    room: Pixels,
    pub code: bool,
    pub long: usize,
}

/// One row of text as it is seen.
struct Row<'a> {
    part: &'a WrappedLine,
    /// The bytes of the line it shows.
    bytes: Range<usize>,
    /// Where the part it belongs to begins, in bytes, and the row in it, in pixels.
    from: usize,
    start: Pixels,
    left: Pixels,
    top: Pixels,
}

impl Row<'_> {
    fn x(&self, at: usize) -> Pixels {
        self.left + self.part.unwrapped_layout.x_for_index(at.saturating_sub(self.from)) - self.start
    }
}

impl Laid {
    fn rows(&self) -> Vec<Row<'_>> {
        let mut out = Vec::new();
        let mut top = self.top;
        for (from, part) in &self.parts {
            let layout = &part.unwrapped_layout;
            let ends = part.wrap_boundaries().iter().filter_map(|b| {
                let glyph = layout.runs.get(b.run_ix)?.glyphs.get(b.glyph_ix)?;
                Some((glyph.index, glyph.position.x))
            });
            let (mut first, mut start) = (0, px(0.));
            for (end, x) in ends.chain([(part.len(), layout.width)]) {
                let spare = self.room - (x - start);
                let left = self.indent
                    + match self.align {
                        TextAlign::Left => px(0.),
                        TextAlign::Center => spare / 2.,
                        TextAlign::Right => spare,
                    };
                out.push(Row { part, bytes: from + first..from + end, from: *from, start, left, top });
                (first, start) = (end, x);
                top += self.leading;
            }
        }
        out
    }

    pub fn height(&self) -> Pixels {
        let rows: usize = self.parts.iter().map(|(_, p)| p.wrap_boundaries().len() + 1).sum();
        self.leading * rows.max(1) as f32
    }

    /// Where a byte of the line stands, and how tall the row is.
    pub fn place(&self, at: usize) -> Bounds<Pixels> {
        let rows = self.rows();
        // At a break the byte belongs to the row that begins with it.
        let row = rows.iter().rev().find(|r| r.bytes.contains(&at) || r.bytes.end == at);
        let at = row.map_or(point(self.indent, self.top), |r| point(r.x(at), r.top));
        Bounds { origin: at, size: size(px(0.), self.leading) }
    }

    /// The byte nearest a point, on the row at its height.
    pub fn nearest(&self, at: Point<Pixels>) -> usize {
        let rows = self.rows();
        let row = rows.iter().find(|r| at.y < r.top + self.leading).or(rows.last());
        let Some(row) = row else { return 0 };
        let found = row.from + row.part.unwrapped_layout.closest_index_for_x(at.x - row.left + row.start);
        let last = rows.iter().any(|r| r.from == row.from && r.bytes.start == row.bytes.end);
        // The end of a row that was broken is the start of the next one.
        let end = if last { row.bytes.end.saturating_sub(1) } else { row.bytes.end };
        found.clamp(row.bytes.start, end.max(row.bytes.start))
    }

    /// The boxes behind a range of bytes. `on` adds a little for the line break.
    pub fn boxes(&self, range: &Range<usize>, on: bool) -> Vec<Bounds<Pixels>> {
        let mut out = Vec::new();
        for row in self.rows() {
            let (from, to) = (range.start.max(row.bytes.start), range.end.min(row.bytes.end));
            let breaks = on && row.bytes.end == self.long;
            if from < to || (breaks && from <= row.bytes.end && range.end >= row.bytes.end) {
                let (left, right) = (row.x(from), row.x(to.max(from)));
                let more = if breaks { px(5.) } else { px(0.) };
                out.push(Bounds {
                    origin: point(left, row.top),
                    size: size(right - left + more, self.leading),
                });
            }
        }
        out
    }

    pub fn bounds(&self) -> Bounds<Pixels> {
        Bounds { origin: point(px(0.), self.top), size: size(self.room + self.indent, self.height()) }
    }

    pub fn paint(&self, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let mut at = origin + point(self.indent, self.top);
        if let Some(marker) = &self.marker {
            let _ = marker.paint(point(origin.x, at.y), self.leading, TextAlign::Left, None, window, cx);
        }
        for (_, part) in &self.parts {
            // Text that cannot be drawn is not worth failing a frame over.
            let bounds = Bounds { origin: at, size: size(self.room, self.leading) };
            let _ = part.paint_background(at, self.leading, self.align, Some(bounds), window, cx);
            let _ = part.paint(at, self.leading, self.align, Some(bounds), window, cx);
            at.y += part.size(self.leading).height;
        }
    }
}

/// Sets lines in type, one under another. Returns them with their whole height.
pub fn lay_out(
    prose: &Prose,
    text_size: Pixels,
    room: Pixels,
    (ink, muted): (Hsla, Hsla),
    window: &Window,
) -> (Vec<Laid>, Pixels) {
    let mut top = px(0.);
    let mut out = Vec::with_capacity(prose.lines().len());
    for (i, line) in prose.lines().iter().enumerate() {
        let size = text_size * scale(line.kind) as f32;
        let indent = match line.kind {
            Kind::Bullet | Kind::Number => text_size * INDENT as f32,
            _ => px(0.),
        };
        let (text, runs) = runs(line, ink, muted);
        let room = (room - indent).max(px(1.));
        let shape = |text: SharedString, runs: &[TextRun], room: Option<Pixels>| {
            window.text_system().shape_text(text, size, runs, room, None).unwrap_or_default()
        };
        let marker = match line.kind {
            Kind::Bullet => Some("•".to_owned()),
            Kind::Number => Some(format!("{}.", prose.number(i))),
            _ => None,
        };
        let marker = marker.and_then(|m| {
            let run = run(m.len(), FontWeight::NORMAL, false, ink);
            shape(m.into(), &[run], None).into_iter().next()
        });
        let long = text.len();
        let mut from = 0;
        let parts = shape(text.into(), &runs, Some(room))
            .into_iter()
            .map(|part| {
                let here = from;
                from += part.len() + 1;
                (here, part)
            })
            .collect();
        let laid = Laid {
            parts,
            marker,
            indent,
            top,
            leading: size * LEADING as f32,
            align: match line.align {
                Some(Align::Center) => TextAlign::Center,
                Some(Align::Right) => TextAlign::Right,
                _ => TextAlign::Left,
            },
            room,
            code: line.kind == Kind::Code,
            long,
        };
        top += laid.height() + text_size * GAP as f32;
        out.push(laid);
    }
    (out, top)
}

fn run(len: usize, weight: FontWeight, mono: bool, color: Hsla) -> TextRun {
    let mut font = font(if mono { MONO } else { SANS });
    font.weight = weight;
    TextRun { len, font, color, background_color: None, underline: None, strikethrough: None }
}

fn runs(line: &Line, ink: Hsla, muted: Hsla) -> (String, Vec<TextRun>) {
    let mut text = String::new();
    let mut runs = Vec::new();
    for span in &line.spans {
        let from = text.len();
        text.extend(clean(&span.text));
        let has = |mark: &str| span.marks.iter().any(|m| m.as_str() == mark);
        let bold = has("bold") || line.kind == Kind::Heading;
        let weight = if bold { FontWeight::SEMIBOLD } else { FontWeight::NORMAL };
        let colour = if line.kind == Kind::Subheading { muted } else { ink };
        let code = span.marks.contains(&Mark::Code);
        let mut run = run(text.len() - from, weight, code || line.kind == Kind::Code, colour);
        if has("italic") {
            run.font.style = FontStyle::Italic;
        }
        if code {
            run.background_color = Some(muted.opacity(0.14));
        }
        if has("underline") {
            run.underline = Some(UnderlineStyle { thickness: px(1.), color: None, wavy: false });
        }
        if has("strike") {
            run.strikethrough = Some(StrikethroughStyle { thickness: px(1.), color: None });
        }
        runs.push(run);
    }
    (text, runs)
}

/// The text of a note, no longer than is worth drawing.
fn shown(content: &ObjectContent) -> Option<(Prose, f64)> {
    let ObjectContent::Text { blocks, font_size, .. } = content else { return None };
    let mut prose = Prose::read(blocks);
    prose.shorten(MOST_LINES, LONGEST);
    Some((prose, text_size(*font_size)))
}

/// The first lines of a note that say something, without their formatting.
pub fn plain_lines(content: &ObjectContent, most: usize) -> Vec<String> {
    let Some((prose, _)) = shown(content) else { return Vec::new() };
    let mut out = Vec::new();
    for (i, line) in prose.lines().iter().enumerate() {
        let marker = match line.kind {
            Kind::Bullet => "\u{2022} ".to_owned(),
            Kind::Number => format!("{}. ", prose.number(i)),
            _ => String::new(),
        };
        let text: String = clean(&line.text()).collect();
        let words = text.lines().map(str::trim).filter(|l| !l.is_empty());
        out.extend(words.map(|l| format!("{marker}{l}")).take(most - out.len()));
        if out.len() >= most {
            break;
        }
    }
    out
}

/// Roughly how tall a note needs to be for its text. Close enough to size its box
/// without shaping any text.
pub fn height(content: &ObjectContent, width: f64) -> f64 {
    let Some((prose, size)) = shown(content) else { return 0. };
    let lines: f64 = prose
        .lines()
        .iter()
        .map(|line| {
            let indent = if matches!(line.kind, Kind::Bullet | Kind::Number) { size * INDENT } else { 0. };
            let room = (width - 2. * PADDING - indent).max(20.);
            let letter = size * scale(line.kind) * if line.kind == Kind::Code { 0.6 } else { 0.51 };
            let wrapped: f64 = line
                .text()
                .split('\n')
                .map(|l| (l.chars().count() as f64 * letter / room).ceil().max(1.))
                .sum();
            wrapped * size * scale(line.kind) * LEADING + size * GAP
        })
        .sum();
    lines + 2. * PADDING
}

pub fn text_size(size: Option<f64>) -> f64 {
    size.unwrap_or(DEFAULT_SIZE).clamp(8., 96.)
}

/// Draws a note's text inside its box.
#[allow(clippy::too_many_arguments)]
pub fn paint(
    content: &ObjectContent,
    area: Bounds<Pixels>,
    zoom: f64,
    ink: Hsla,
    muted: Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    let Some((prose, size)) = shown(content) else { return };
    let pad = px((PADDING * zoom) as f32);
    let at = point(area.left() + pad, area.top() + pad);
    let room = area.size.width - pad * 2.;
    let (laid, _) = lay_out(&prose, px((size * zoom) as f32), room, (ink, muted), window);
    for line in laid.iter().take_while(|l| at.y + l.top < area.bottom()) {
        line.paint(at, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use nexmap_model::{Block, Span};

    use super::{ObjectContent, clean, height};

    #[test]
    fn a_narrow_note_is_taller() {
        let words = Span { text: "Out of support in March, so order the new switch.".into(), marks: vec![] };
        let content = ObjectContent::Text {
            blocks: vec![Block::Bullets { items: vec![vec![words.clone()], vec![words]], align: None }],
            font_size: None,
            color: None,
            anchor: None,
            leader: None,
            rack_scope: None,
            role: None,
        };
        assert!(height(&content, 120.) > height(&content, 400.));
    }

    #[test]
    fn cleaned_text_is_as_long_as_it_was() {
        let text = "a\tb\u{85}c\u{0}€\nd";
        assert_eq!(clean(text).collect::<String>().len(), text.len());
        assert!(!clean(text).any(|c| c.is_control() && c != '\n'));
    }
}
