//! What stands beside the drawing: the legend, the key to risks, and the
//! blueprint's sheet and title block.

use nexmap_model::{Document, Link, Point, Rect};
use nexmap_plan::colour::{ColourBy, LinePattern, Tag};

use super::{DiagramOptions, Health, Look, Placed, View, dash};
use crate::{
    draw::{Anchor, Item, Paint, Text},
    fonts::Font,
    logo::{self, Mark},
    names,
};

pub(super) struct Panel {
    pub width: f64,
    pub height: f64,
    pub items: Vec<Item>,
}

const ROW: f64 = 19.;
const COLUMN: f64 = 236.;
const HEAD: f64 = 32.;

struct Row {
    name: String,
    detail: String,
    count: usize,
    swatch: Paint,
}

/// A titled list, in as many columns as fit beside a drawing this tall.
fn panel(title: &str, unit: &str, rows: Vec<Row>, look: &Look, tall: f64) -> Panel {
    let per_column = (((tall - HEAD - 10.) / ROW) as usize).max(12);
    let columns = rows.len().div_ceil(per_column).max(1);
    let width = columns as f64 * COLUMN;
    let height = HEAD + rows.len().min(per_column) as f64 * ROW + 8.;
    let mut items = vec![
        Item::rect(0., 0., width, height, 4., Paint::fill(look.card).edge(look.edge, 1.)),
        Item::line(&[Point { x: 0., y: 24. }, Point { x: width, y: 24. }], Paint::line(look.edge, 1.)),
        Item::Text(Text { colour: look.muted, ..Text::eyebrow(12., 16., 9., title) }),
        Item::Text(Text {
            colour: look.muted,
            anchor: Anchor::End,
            ..Text::eyebrow(COLUMN - 12., 16., 9., unit)
        }),
    ];
    for (i, row) in rows.into_iter().enumerate() {
        let x = 12. + (i / per_column) as f64 * COLUMN;
        let y = HEAD + (i % per_column) as f64 * ROW;
        items.push(Item::rect(x, y + 2., 14., 10., 2.5, row.swatch));
        let count = Text::new(x + COLUMN - 24., y + 11., 10., row.count.to_string())
            .font(Font::Mono)
            .colour(look.muted)
            .anchor(Anchor::End);
        let room = COLUMN - 24. - 24. - count.width() - 10.;
        let name = Text::new(x + 24., y + 11., 11., row.name).colour(look.ink).fit(room);
        let left = room - name.width() - 7.;
        if !row.detail.is_empty() && left > 24. {
            let detail = Text::new(x + 31. + name.width(), y + 11., 10., row.detail).colour(look.muted);
            items.push(Item::Text(detail.fit(left)));
        }
        items.push(Item::Text(name));
        items.push(Item::Text(count));
    }
    Panel { width, height, items }
}

pub(super) fn panels(
    view: View,
    health: Health,
    placed: &[Placed],
    links: &[(&Link, usize, usize)],
    look: &Look,
    tall: f64,
) -> Vec<Panel> {
    let mut out = Vec::new();
    if let Some(view) = view {
        // Counted from what is drawn, which may be only a part of the design.
        let cables = view.by == ColourBy::Cable;
        let count = |key: &str| {
            let has = |t: &Tag| t.marks.iter().any(|m| m.key == key);
            if cables {
                return links.iter().filter(|(l, ..)| view.links.get(&l.id).is_some_and(|t| has(t))).count();
            }
            placed
                .iter()
                .filter(|p| p.tag.as_ref().is_some_and(|t| t.marks.iter().any(|m| m.key == key)))
                .count()
        };
        let mut rows: Vec<Row> = view
            .groups
            .iter()
            .map(|g| {
                let hue = look.hue(g.style);
                let fill = if g.style.line == LinePattern::Solid { 0.85 } else { 0.2 };
                Row {
                    name: names::short(&g.label, 40),
                    detail: names::short(g.detail.as_deref().unwrap_or_default(), 60),
                    count: count(&g.key),
                    swatch: Paint::tint(hue, fill).edge(hue, 1.4).dashed(dash(g.style.line)),
                }
            })
            .filter(|r| r.count > 0)
            .collect();
        let none = if cables { 0 } else { placed.iter().filter(|p| p.tag.is_none()).count() };
        if none > 0 {
            let swatch = Paint::tint(look.muted, 0.06).edge(look.edge, 1.);
            rows.push(Row { name: view.by.none_label().into(), detail: String::new(), count: none, swatch });
        }
        if !rows.is_empty() {
            out.push(panel(view.by.label(), if cables { "Links" } else { "Devices" }, rows, look, tall));
        }
    }
    if let Some(health) = health {
        let is = |ids: &[nexmap_model::Id]| links.iter().filter(|(l, ..)| ids.contains(&l.id)).count();
        let row = |name: &str, count, colour| Row {
            name: name.into(),
            detail: String::new(),
            count,
            swatch: Paint::tint(colour, 0.2).edge(colour, 1.6),
        };
        let rows = vec![
            row("Single point of failure", placed.iter().filter(|p| p.single_point).count(), look.warning),
            row("Link with no backup", is(&health.critical_links), look.warning),
            row("Links that disagree", is(&health.conflicting_links), look.bad),
        ];
        out.push(panel("Risks", "Found", rows, look, tall));
    }
    out
}

/// The grid and ruled border of a blueprint.
pub(super) fn sheet(frame: Rect, look: &Look) -> Vec<Item> {
    let mut items = Vec::new();
    let longest = frame.width.max(frame.height);
    // Coarser on a large sheet, so the grid is never more than a few hundred lines.
    let mut step = 16.;
    while longest / step > 240. {
        step *= 5.;
    }
    for (step, opacity) in [(step, 0.06), (step * 5., 0.14)] {
        let mut segs = Vec::new();
        let first = |from: f64| (from / step).ceil() as i64;
        for i in first(frame.x)..=((frame.x + frame.width) / step) as i64 {
            let x = i as f64 * step;
            segs.push(crate::draw::Seg::Move(Point { x, y: frame.y }));
            segs.push(crate::draw::Seg::Line(Point { x, y: frame.y + frame.height }));
        }
        for i in first(frame.y)..=((frame.y + frame.height) / step) as i64 {
            let y = i as f64 * step;
            segs.push(crate::draw::Seg::Move(Point { x: frame.x, y }));
            segs.push(crate::draw::Seg::Line(Point { x: frame.x + frame.width, y }));
        }
        items.push(Item::Path { segs, paint: Paint::line(look.ink, 1.).faded(opacity) });
    }
    let inset = |m: f64, width: f64| {
        Item::rect(
            frame.x + m,
            frame.y + m,
            frame.width - 2. * m,
            frame.height - 2. * m,
            0.,
            Paint::line(look.muted, width),
        )
    };
    items.push(inset(10., 1.4));
    items.push(inset(14., 0.6));
    items
}

pub(super) const TITLE_WIDTH: f64 = 372.;
/// The strip a title block takes at the foot of the sheet.
pub(super) const TITLE_HEIGHT: f64 = 74.;

/// What the logo and the organisation take beside the title block.
pub(super) const OWNER_WIDTH: f64 = 128.;

/// Whose drawing it is.
pub(super) struct Owner {
    mark: Option<Mark>,
    name: String,
}

impl Owner {
    pub fn of(document: &Document, look: &Look) -> Option<Self> {
        let owner = Self { mark: Mark::of(document, look.paper), name: logo::organisation(document) };
        (owner.mark.is_some() || !owner.name.is_empty()).then_some(owner)
    }

    /// The name under the logo, over two lines before it gets smaller, and then over three
    /// before any of it goes. Returns the lines and their size.
    fn under(&self, width: f64) -> (Vec<String>, f64) {
        const LEAST: f64 = 5.;
        let font = Font::MonoMedium;
        for (size, most) in [(7.5, 2), (6.5, 2), (5.8, 2), (LEAST, 3)] {
            let lines = crate::fonts::wrap(font, &self.name, size, width);
            if lines.len() <= most {
                return (lines, size);
            }
        }
        let mut lines = crate::fonts::wrap(font, &self.name, LEAST, width);
        let rest = lines.split_off(2).join(" ");
        // More than fits on the third line, so that it ends with the dots.
        lines.push(crate::fonts::fit(font, &rest, LEAST, width));
        (lines, LEAST)
    }

    fn draw(&self, room: Rect, look: &Look) -> Vec<Item> {
        let (under, size) = match self.mark {
            Some(_) if !self.name.is_empty() => self.under(room.width - 16.),
            _ => (Vec::new(), 0.),
        };
        let step = size * 1.25;
        let inside = Rect {
            x: room.x + 12.,
            y: room.y + 10.,
            width: room.width - 24.,
            height: room.height - if under.is_empty() { 20. } else { 23. + step * under.len() as f64 },
        };
        let mut items = self.mark.as_ref().map(|m| m.draw(inside, Anchor::Middle)).unwrap_or_default();
        let middle = room.x + room.width / 2.;
        let line = |y: f64, size: f64, text: String| {
            let text = Text::new(middle, y, size, text).font(Font::MonoMedium).colour(look.ink);
            Item::Text(text.anchor(Anchor::Middle).fit(room.width - 16.))
        };
        if self.name.is_empty() {
            // The picture says it all.
        } else if self.mark.is_some() {
            let last = room.y + room.height - 9.;
            let count = under.len();
            let at = |i: usize| last - (count - 1 - i) as f64 * step;
            items.extend(under.into_iter().enumerate().map(|(i, l)| line(at(i), size, l)));
        } else {
            let lines = crate::fonts::wrap(Font::MonoMedium, &self.name, 11., room.width - 16.);
            let count = lines.len().min(4);
            let top = room.y + room.height / 2. - count as f64 * 7. + 11.;
            items.extend(
                lines.into_iter().take(4).enumerate().map(|(i, l)| line(top + i as f64 * 14., 11., l)),
            );
        }
        items
    }
}

/// What the drawing is, how much it shows and when it was made.
pub(super) fn title_block(
    document: &Document,
    options: &DiagramOptions,
    frame: Rect,
    (devices, links): (usize, usize),
    owner: Option<&Owner>,
    look: &Look,
) -> Vec<Item> {
    const HEIGHT: f64 = 82.;
    let x = frame.x + frame.width - 14. - TITLE_WIDTH;
    let y = frame.y + frame.height - 14. - HEIGHT;
    let rule = |a: (f64, f64), b: (f64, f64)| {
        Item::line(&[Point { x: a.0, y: a.1 }, Point { x: b.0, y: b.1 }], Paint::line(look.muted, 0.75))
    };
    let middle = y + 46.;
    let mut items = vec![
        Item::rect(x, y, TITLE_WIDTH, HEIGHT, 0., Paint::fill(look.card).edge(look.ink, 1.2)),
        rule((x, middle), (x + TITLE_WIDTH, middle)),
    ];
    let mut cell = |x: f64, y: f64, label: &str, value: String, size: f64, room: f64| {
        items.push(Item::Text(Text { colour: look.muted, ..Text::eyebrow(x + 10., y + 13., 7.5, label) }));
        let value = Text::new(x + 10., y + 17. + size, size, value).font(Font::MonoSemi).colour(look.ink);
        items.push(Item::Text(value.fit(room - 20.)));
    };
    let name = names::short(&document.project.name, 80);
    let name = match (name.is_empty(), options.labels) {
        (false, _) => name,
        (true, true) => "Untitled".to_owned(),
        (true, false) => "Without names".to_owned(),
    };
    let author = names::short(&options.author, 80);
    let signed = if author.is_empty() { 0. } else { 132. };
    cell(x, y, "Network diagram", name, 15., TITLE_WIDTH - signed);
    if !author.is_empty() {
        cell(x + TITLE_WIDTH - signed, y, "Drawn by", author, 11., signed);
    }
    let date = names::short(&options.date, 10);
    let cells = [
        ("Date", if date.is_empty() { "–".to_owned() } else { date }),
        ("Scale", "Not to scale".into()),
        ("Devices", devices.to_string()),
        ("Links", links.to_string()),
    ];
    let widths = [100., 118., 78., 76.];
    let mut left = x;
    for ((label, value), width) in cells.into_iter().zip(widths) {
        cell(left, middle, label, value, 11., width);
        left += width;
    }
    left = x;
    for width in &widths[..3] {
        left += width;
        items.push(rule((left, middle), (left, y + HEIGHT)));
    }
    if signed > 0. {
        let line = x + TITLE_WIDTH - signed;
        items.push(rule((line, y), (line, middle)));
    }
    let brand = Text {
        colour: look.muted,
        anchor: Anchor::End,
        ..Text::eyebrow(x + TITLE_WIDTH - 10., y + 13., 7.5, "NexMap")
    };
    items.push(Item::Text(brand));
    if let Some(owner) = owner {
        let room = Rect { x: x - OWNER_WIDTH, y, width: OWNER_WIDTH, height: HEIGHT };
        items.push(Item::Rect { rect: room, radius: 0., paint: Paint::fill(look.card).edge(look.ink, 1.2) });
        items.extend(owner.draw(room, look));
    }
    items
}
