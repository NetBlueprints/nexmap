//! Pictures, zones and notes.

use std::collections::HashMap;

use nexmap_art::Rgb;
use nexmap_model::{
    Align, Anchor as Target, Block, CanvasObject, Dash, Document, Mark, ObjectContent, Point, Projection,
    Rect, ShapeKind, Span,
};
use nexmap_plan::sites::is_site_zone;

use super::{DiagramOptions, Floor, Look, Placed, floor_shape, in_scope, on_view};
use crate::{
    colour::{self, WHITE, lightness, mix},
    draw::{Affine, Anchor, Item, Paint, Text},
    fonts::{self, Font},
    names,
};

/// Rows of one note, and characters of one row, that are drawn.
const MOST_ROWS: usize = 400;
const LONGEST_ROW: usize = 2000;

/// A piece of a row in one style.
#[derive(Clone, Debug, PartialEq)]
struct Run {
    text: String,
    font: Font,
    italic: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    runs: Vec<Run>,
    size: f64,
    muted: bool,
    align: Option<Align>,
    /// Set for a list item: later lines start under its first word.
    indent: f64,
}

impl Row {
    fn width(&self) -> f64 {
        self.runs.iter().map(|r| fonts::width(r.font, &r.text, self.size)).sum()
    }
}

pub(crate) fn font_size(size: Option<f64>) -> f64 {
    size.filter(|s| s.is_finite()).unwrap_or(14.).clamp(1., 400.)
}

fn runs(spans: &[Span], base: Font) -> Vec<Run> {
    spans
        .iter()
        .map(|span| {
            let has = |mark| span.marks.contains(&mark);
            let font = match (has(Mark::Code), has(Mark::Bold) || base == Font::SansSemi) {
                (true, true) => Font::MonoSemi,
                (true, false) => Font::Mono,
                (false, true) => Font::SansSemi,
                (false, false) => base,
            };
            // Keeps the spaces at the ends: they are what separates two spans.
            let mut text = names::line(&span.text, LONGEST_ROW);
            if span.text.starts_with(char::is_whitespace) {
                text.insert(0, ' ');
            }
            if !text.trim().is_empty() && span.text.ends_with(char::is_whitespace) {
                text.push(' ');
            }
            Run { text, font, italic: has(Mark::Italic) }
        })
        .filter(|r| !r.text.is_empty())
        .collect()
}

/// Breaks a row where it would run past `room`.
fn wrap(row: Row, room: f64, out: &mut Vec<Row>) {
    if row.width() <= room {
        out.push(Row { indent: 0., ..row });
        return;
    }
    let hang = row.indent;
    let row = Row { indent: 0., ..row };
    let mut line = Row { runs: Vec::new(), ..row.clone() };
    let mut used = 0.;
    for run in &row.runs {
        // Each word keeps the space before it, which is dropped at a line's start.
        let mut words: Vec<String> = Vec::new();
        for c in run.text.chars() {
            match words.last_mut() {
                Some(word) if c != ' ' || word.trim().is_empty() => word.push(c),
                _ => words.push(c.to_string()),
            }
        }
        for word in words {
            let wide = fonts::width(run.font, &word, row.size);
            if used > 0. && used + wide + line.indent > room && !word.trim().is_empty() {
                out.push(std::mem::replace(&mut line, Row { runs: Vec::new(), indent: hang, ..row.clone() }));
                used = 0.;
            }
            let word = if used == 0. { word.trim_start().to_owned() } else { word };
            if word.is_empty() {
                continue;
            }
            used += fonts::width(run.font, &word, row.size);
            match line.runs.last_mut() {
                Some(last) if last.font == run.font && last.italic == run.italic => last.text.push_str(&word),
                _ => line.runs.push(Run { text: word, ..run.clone() }),
            }
        }
    }
    if !line.runs.is_empty() {
        out.push(line);
    }
}

/// A note's text as rows, broken to fit its width.
pub(crate) fn rows(blocks: &[Block], size: f64, width: f64) -> Vec<Row> {
    let room = width.max(size * 6.) - 6.;
    let mut out = Vec::new();
    for block in blocks {
        if out.len() >= MOST_ROWS {
            break;
        }
        let row = |spans: &[Span], font, size: f64, muted, align: &Option<Align>| Row {
            runs: runs(spans, font),
            size,
            muted,
            align: align.clone(),
            indent: 0.,
        };
        let mut add = |row: Row| {
            if !row.runs.is_empty() {
                wrap(row, room, &mut out);
            }
        };
        match block {
            Block::Heading { spans, align } => {
                add(row(spans, Font::SansSemi, (size * 1.3).round(), false, align));
            }
            Block::Subheading { spans, align } => add(row(spans, Font::Sans, size * 0.95, true, align)),
            Block::Paragraph { spans, align } => add(row(spans, Font::Sans, size, false, align)),
            Block::Bullets { items, align } | Block::Numbers { items, align } => {
                for (i, item) in items.iter().take(MOST_ROWS).enumerate() {
                    let marker = if matches!(block, Block::Bullets { .. }) {
                        "• ".into()
                    } else {
                        format!("{}. ", i + 1)
                    };
                    let mut row = row(item, Font::Sans, size, false, align);
                    row.indent = fonts::width(Font::Sans, &marker, size);
                    row.runs.insert(0, Run { text: marker, font: Font::Sans, italic: false });
                    add(row);
                }
            }
            Block::Code { text } => {
                for line in text.lines().take(MOST_ROWS) {
                    let text: String = line.chars().filter(|c| !c.is_control()).take(LONGEST_ROW).collect();
                    let runs = vec![Run { text, font: Font::Mono, italic: false }];
                    out.push(Row { runs, size, muted: false, align: None, indent: 0. });
                }
            }
        }
    }
    out.truncate(MOST_ROWS);
    out
}

const LEADING: f64 = 1.32;

/// The rows drawn from a corner down, each run placed by its measured width.
pub(crate) fn text(rows: &[Row], at: Point, width: f64, ink: Rgb, muted: Rgb) -> (Vec<Item>, f64) {
    let mut items = Vec::new();
    let mut y = at.y;
    for row in rows {
        let wide = row.width();
        let mut x = match row.align {
            Some(Align::Center) => at.x + (width - wide) / 2.,
            Some(Align::Right) => at.x + width - 4. - wide,
            _ => at.x + 4. + row.indent,
        };
        for run in &row.runs {
            let mut text = Text::new(x, y + row.size, row.size, run.text.clone())
                .font(run.font)
                .colour(if row.muted { muted } else { ink });
            text.italic = run.italic;
            x += text.width();
            items.push(Item::Text(text));
        }
        y += row.size * LEADING;
    }
    (items, y - at.y)
}

pub(crate) fn dashes(dash: &Dash, width: f64) -> Vec<f64> {
    match dash {
        Dash::Dashed => vec![width * 4., width * 3.],
        Dash::Solid => Vec::new(),
        _ => vec![width.max(0.5), width * 2.5],
    }
}

/// Where the line from the middle of `r` towards `to` leaves the box.
fn edge(r: Rect, to: Point) -> Point {
    let c = r.center();
    let (dx, dy) = (to.x - c.x, to.y - c.y);
    let share = |half: f64, d: f64| if d == 0. { f64::INFINITY } else { half / d.abs() };
    let t = share(r.width / 2., dx).min(share(r.height / 2., dy));
    if t.is_finite() { Point { x: c.x + dx * t, y: c.y + dy * t } } else { c }
}

/// The line between two boxes, from edge to edge. `None` when one is inside the
/// other's middle.
pub(crate) fn leader(from: Rect, to: Rect) -> Option<[Point; 2]> {
    let (a, b) = (from.center(), to.center());
    (a != b).then(|| [edge(from, b), edge(to, a)])
}

/// Objects by how high they lie.
pub(super) struct Layers {
    pub under: Vec<Item>,
    /// Zone names, over the links so that a crossing line does not strike them out.
    pub names: Vec<Item>,
    pub over: Vec<Item>,
    /// Pictures that cannot be drawn.
    pub left_out: usize,
}

/// Stands in the place of a picture that cannot be drawn, so that nobody misses it unawares.
fn gap(r: Rect, floor: Floor, look: &Look) -> Item {
    let paint = Paint::line(look.muted, 1.).dashed(&[4., 4.]);
    let mut items = vec![floor_shape(&ShapeKind::Rect, r, floor, paint)];
    let words =
        Text::new(0., 0., 12., "This picture cannot be shown").colour(look.muted).anchor(Anchor::Middle);
    if r.width > words.width() + 20. && r.height > 30. {
        let middle = floor.at(r.center());
        items.push(Item::Text(Text { at: Point { y: middle.y + 4., ..middle }, ..words }));
    }
    Item::group(None, items)
}

pub(super) fn draw(
    document: &Document,
    options: &DiagramOptions,
    look: &Look,
    floor: Floor,
    placed: &[Placed],
    by_id: &HashMap<&str, usize>,
) -> Layers {
    let mut objects: Vec<&CanvasObject> = document
        .objects
        .iter()
        .filter(|o| on_view(document, &o.layer_id) && in_scope(&options.scope, &o.id))
        .collect();
    objects.sort_by(|a, b| a.z.unwrap_or(0.).total_cmp(&b.z.unwrap_or(0.)));
    let (mut pictures, mut zones, mut titles, mut notes) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut left_out = 0;
    for object in objects {
        let r = object.bounds();
        let id = Some(object.id.as_str().to_owned());
        match &object.content {
            ObjectContent::Image { href: own, opacity } => {
                if !nexmap_model::is_embedded_image(own) {
                    continue;
                }
                let href = crate::pictures::checked(own).and_then(|as_it_is| match options.labels {
                    true => Some(as_it_is),
                    false => crate::pictures::plain_alone(&as_it_is),
                });
                let Some(href) = href else {
                    left_out += 1;
                    pictures.push(gap(r, floor, look));
                    continue;
                };
                let (o, x, y) = (
                    floor.at(Point { x: r.x, y: r.y }),
                    floor.at(Point { x: r.x + r.width, y: r.y }),
                    floor.at(Point { x: r.x, y: r.y + r.height }),
                );
                pictures.push(Item::Image {
                    at: Affine([x.x - o.x, x.y - o.y, y.x - o.x, y.y - o.y, o.x, o.y]),
                    href,
                    opacity: opacity.filter(|o| o.is_finite()).unwrap_or(1.).clamp(0., 1.),
                });
            }
            ObjectContent::Shape { shape, label, fill, stroke } => {
                let mut items = Vec::new();
                let own = fill.as_deref().and_then(colour::parse).map(|fill| match look.paper {
                    // A pale zone would glare on a dark ground, so only its hue is kept.
                    Some(paper) if lightness(paper) < 0.5 && lightness(fill) >= 0.5 => mix(paper, fill, 0.12),
                    _ => fill,
                });
                let paint = if options.projection == Projection::Blueprint {
                    // An area on a sheet is outlined: a fill would hide the paper.
                    Paint::tint(look.ink, 0.04).edge(look.muted, 1.1).dashed(&[7., 4.])
                } else {
                    // A wash of colour stays one, or a zone would hide what is under it.
                    let solid = fill.as_deref().map_or(1., colour::solidity);
                    let base = own.map_or(Paint::tint(look.muted, 0.07), |own| Paint::tint(own, solid));
                    base.edge(colour::or(stroke.as_deref(), look.edge), 1.2)
                };
                items.push(floor_shape(shape, r, floor, paint));
                // One round a place says its name, which a page has only for whoever clicks.
                let unsaid = !options.labels && options.names_on_click && is_site_zone(&object.id);
                if let Some(label) = names::filled(label.as_deref()).filter(|_| !unsaid) {
                    // What the letters really stand on. In 3D the name is above the zone, on
                    // the paper, and elsewhere a pale fill lets the paper through.
                    let paper = look.paper.unwrap_or(WHITE);
                    let ground = match own.filter(|_| !look.blueprint && floor == Floor::Flat) {
                        Some(own) => mix(paper, own, fill.as_deref().map_or(1., colour::solidity)),
                        None => paper,
                    };
                    let hue = colour::or(stroke.as_deref(), own.unwrap_or(look.muted));
                    let ink = if look.blueprint { look.muted } else { colour::readable(hue, ground) };
                    let at = floor.at(Point { x: r.x, y: r.y });
                    let (x, y) =
                        if floor == Floor::Flat { (at.x + 12., at.y + 19.) } else { (at.x, at.y - 8.) };
                    let mut text = Text { colour: ink, ..Text::eyebrow(x, y, 10., &names::short(label, 60)) };
                    if floor == Floor::Iso {
                        text = text.anchor(Anchor::Middle);
                    }
                    // Without paper nobody knows what is behind, so a pale zone alone gets none.
                    if look.paper.is_some() || ground != paper {
                        text = text.halo(ground, 3.5);
                    }
                    titles.push(Item::Text(text));
                }
                zones.push(Item::group(id, items));
            }
            ObjectContent::Text {
                blocks, font_size: size, color, anchor, leader: line, rack_scope, ..
            } => {
                // Notes on a rack are drawn with the rack.
                if rack_scope.is_some() {
                    continue;
                }
                let rows = rows(blocks, font_size(*size), r.width);
                if rows.is_empty() {
                    continue;
                }
                let ink = if look.blueprint { look.ink } else { colour::or(color.as_deref(), look.ink) };
                let at = floor.at(Point { x: r.x, y: r.y });
                let (text, height) = text(&rows, at, r.width, ink, look.muted);
                let own = Rect { x: at.x, y: at.y, width: r.width.max(20.), height };
                let target = match anchor {
                    Some(Target::Device { id }) => by_id.get(id.as_str()).map(|i| placed[*i].bounds),
                    Some(Target::Point { x, y }) => {
                        let p = floor.at(Point { x: *x, y: *y });
                        Some(Rect { x: p.x, y: p.y, width: 0., height: 0. })
                    }
                    None => None,
                };
                let mut items = Vec::new();
                if let Some(points) = target.and_then(|t| leader(own, t)) {
                    let (colour, width, dash) = match line {
                        Some(l) => {
                            (colour::or(Some(&l.color), look.spark), l.width, dashes(&l.dash, l.width))
                        }
                        None => (look.spark, 1.5, dashes(&Dash::Dotted, 1.5)),
                    };
                    let colour = if look.blueprint { look.muted } else { colour };
                    let width = if width.is_finite() { width.clamp(0.25, 20.) } else { 1.5 };
                    let paint = Paint::line(colour, width);
                    items
                        .push(Item::line(&points, if dash.is_empty() { paint } else { paint.dashed(&dash) }));
                    items.push(Item::dot(points[1], 2.4, Paint::fill(colour)));
                }
                items.extend(text);
                notes.push(Item::group(id, items));
            }
            ObjectContent::Unknown { .. } => {}
        }
    }
    pictures.extend(zones);
    Layers { under: pictures, names: titles, over: notes, left_out }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(text: &str, marks: &[Mark]) -> Span {
        Span { text: text.into(), marks: marks.to_vec() }
    }

    #[test]
    fn a_note_wraps_without_losing_words_or_styles() {
        let blocks = [
            Block::Heading { spans: vec![span("Cut over", &[])], align: None },
            Block::Paragraph {
                spans: vec![
                    span("Move the ", &[]),
                    span("uplinks", &[Mark::Bold]),
                    span(" on Friday night after ten", &[]),
                ],
                align: Some(Align::Center),
            },
            Block::Bullets {
                items: vec![vec![span("one", &[])], vec![span("two", &[Mark::Code])]],
                align: None,
            },
            Block::Paragraph { spans: vec![], align: None },
            Block::Code { text: "show run\n  | inc bgp".into() },
        ];
        let rows = rows(&blocks, 14., 120.);
        let text: Vec<String> =
            rows.iter().map(|r| r.runs.iter().map(|r| r.text.as_str()).collect()).collect();
        assert_eq!(
            text,
            [
                "Cut over",
                "Move the ",
                "uplinks on Friday",
                "night after ten",
                "• one",
                "• two",
                "show run",
                "  | inc bgp"
            ]
        );
        assert_eq!(rows[2].runs[0].font, Font::SansSemi);
        assert!(rows.iter().take(6).all(|r| r.width() <= 120.));
    }

    #[test]
    fn a_leader_runs_from_edge_to_edge() {
        let r = |x: f64| Rect { x, y: 0., width: 10., height: 10. };
        assert_eq!(leader(r(0.), r(100.)), Some([Point { x: 10., y: 5. }, Point { x: 100., y: 5. }]));
        assert_eq!(leader(r(0.), r(0.)), None);
    }
}
