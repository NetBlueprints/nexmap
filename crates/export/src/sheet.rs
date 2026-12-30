//! Pages of a printed document: a heading and page number on each, text that
//! flows, and tables that carry their column titles over.

use nexmap_art::Rgb;
use nexmap_model::{Document, Point, Rect};

use crate::{
    colour::{BODY, EDGE, INK, MUTED, RULE, WASH},
    draw::{Affine, Anchor, Drawing, Item, Paint, Text, Unit},
    fonts::{self, Font},
    logo::{self, Mark},
    names,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Paper {
    #[default]
    A4,
    A3,
    Letter,
}

impl Paper {
    pub fn name(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::A3 => "A3",
            Self::Letter => "Letter",
        }
    }
}

/// A page's paper and which way it is turned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub paper: Paper,
    pub landscape: bool,
}

impl Page {
    /// Width and height in points.
    pub fn size(self) -> (f64, f64) {
        let (short, long) = match self.paper {
            Paper::A4 => (595.28, 841.89),
            Paper::A3 => (841.89, 1190.55),
            Paper::Letter => (612., 792.),
        };
        if self.landscape { (long, short) } else { (short, long) }
    }

    /// The part left for content on a page with a heading and page number.
    pub(crate) fn body(self) -> Rect {
        let (width, height) = self.size();
        Rect { x: MARGIN, y: TOP, width: width - 2. * MARGIN, height: height - TOP - BOTTOM }
    }
}

pub(crate) const MARGIN: f64 = 32.;
const TOP: f64 = 66.;
const BOTTOM: f64 = 44.;

/// An empty page in points.
pub(crate) fn blank(page: Page) -> Drawing {
    let (width, height) = page.size();
    let view = Rect { x: 0., y: 0., width, height };
    Drawing { unit: Unit::Point, view, ground: Some(crate::colour::WHITE), ..Drawing::default() }
}

/// What every page of a document says of the project.
#[derive(Clone, Debug, Default)]
pub(crate) struct Head {
    pub project: String,
    pub mark: Option<Mark>,
    /// Empty when it is not said.
    pub organisation: String,
}

impl Head {
    pub fn of(document: &Document) -> Self {
        Self {
            project: document.project.name.clone(),
            mark: Mark::of(document, None),
            organisation: logo::organisation(document),
        }
    }
}

/// The most of a page's head that a logo takes.
const MARK: (f64, f64) = (126., 27.);

/// Draws the heading of a page.
pub(crate) fn heading(drawing: &mut Drawing, title: &str, head: &Head) {
    let width = drawing.view.width;
    let mut end = width - MARGIN;
    if let Some(mark) = &head.mark {
        let room = Rect { x: end - MARK.0, y: 17., width: MARK.0, height: MARK.1 };
        drawing.items.extend(mark.draw(room, Anchor::End));
        end -= mark.fit(MARK.0, MARK.1).0 + 12.;
    }
    let right =
        Text { anchor: Anchor::End, ..Text::eyebrow(end, 40., 7.5, &names::short(&head.project, 60)) };
    let room = end - MARGIN - right.width() - 20.;
    drawing.text(Text::new(MARGIN, 41., 15., names::short(title, 200)).font(Font::SansSemi).fit(room));
    drawing.text(right);
    drawing.push(rule(MARGIN, 50., width - 2. * MARGIN, EDGE));
}

/// When something was made, and by whom.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stamp {
    /// `YYYY-MM-DD`.
    pub date: String,
    /// Empty when nobody is to be named.
    pub author: String,
}

impl Stamp {
    /// The day, and the names there are: "2026-03-14 · Robin · Kestrel Harbour Works".
    fn foot(&self, organisation: &str) -> String {
        let said = [names::short(&self.date, 10), names::short(&self.author, 80), organisation.to_owned()];
        said.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
    }
}

impl<T: AsRef<str> + ?Sized> From<&T> for Stamp {
    /// A date, with nobody named.
    fn from(date: &T) -> Self {
        Self { date: date.as_ref().to_owned(), author: String::new() }
    }
}

/// Numbers the pages, once it is known how many there are. The first `bare` pages
/// count but show no number.
pub(crate) fn number(pages: &mut [Drawing], stamp: &Stamp, head: &Head, bare: usize) {
    let count = pages.len();
    for (i, page) in pages.iter_mut().enumerate().skip(bare) {
        let Rect { width, height, .. } = page.view;
        let small = |x, text: String| Text::new(x, height - 24., 7.5, text).font(Font::Mono).colour(MUTED);
        page.push(rule(MARGIN, height - 35., width - 2. * MARGIN, RULE));
        page.text(small(MARGIN, format!("NexMap · {}", stamp.foot(&head.organisation))));
        page.text(small(width - MARGIN, format!("Page {} of {count}", i + 1)).anchor(Anchor::End));
    }
}

pub(crate) fn rule(x: f64, y: f64, width: f64, colour: Rgb) -> Item {
    Item::line(&[Point { x, y }, Point { x: x + width, y }], Paint::line(colour, 0.6))
}

/// A column of a table.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Column {
    pub title: String,
    pub font: Font,
}

impl Column {
    pub fn text(title: &str) -> Self {
        Self { title: title.into(), font: Font::Sans }
    }

    /// For names, numbers and addresses.
    pub fn mono(title: &str) -> Self {
        Self { title: title.into(), font: Font::Mono }
    }
}

/// One cell. A colour is shown as a swatch before the text.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Cell {
    pub text: String,
    pub swatch: Option<Rgb>,
}

impl From<String> for Cell {
    fn from(text: String) -> Self {
        Self { text, swatch: None }
    }
}

const CELL: f64 = 8.;
const LINE: f64 = 10.5;
const GAP: f64 = 9.;
const SWATCH: f64 = 13.;
/// Text of one cell that is worth printing.
const LONGEST_CELL: usize = 400;

/// Content flowing down page after page.
pub(crate) struct Flow {
    pub pages: Vec<Drawing>,
    page: Page,
    title: String,
    head: Head,
    y: f64,
}

impl Flow {
    pub fn new(page: Page, title: &str, head: &Head) -> Self {
        let mut flow = Self { pages: Vec::new(), page, title: title.into(), head: head.clone(), y: 0. };
        flow.turn();
        flow
    }

    fn turn(&mut self) {
        let mut drawing = blank(self.page);
        let title =
            if self.pages.is_empty() { self.title.clone() } else { format!("{} (continued)", self.title) };
        heading(&mut drawing, &title, &self.head);
        self.pages.push(drawing);
        self.y = self.page.body().y;
    }

    fn bottom(&self) -> f64 {
        let body = self.page.body();
        body.y + body.height
    }

    fn push(&mut self, item: Item) {
        if let Some(page) = self.pages.last_mut() {
            page.push(item);
        }
    }

    /// Starts a new page unless `height` still fits on this one.
    fn need(&mut self, height: f64) {
        if self.y + height > self.bottom() && self.y > self.page.body().y {
            self.turn();
        }
    }

    pub fn space(&mut self, height: f64) {
        self.y += height;
    }

    /// Places a drawing across the page, no higher than `most`, with what follows under it.
    pub fn drawing(&mut self, drawing: Drawing, most: f64) {
        let body = self.page.body();
        let (width, height) = (drawing.view.width.max(1.), drawing.view.height.max(1.));
        let k = (body.width / width).min(most / height).min(0.75);
        self.need(height * k);
        let at = Affine::place(body.x + (body.width - width * k) / 2., self.y, k);
        self.push(Item::placed(at, None, drawing.items));
        self.y += height * k;
    }

    /// Text over as many lines as it takes, `indent` from the margin.
    pub fn paragraph(&mut self, text: &str, size: f64, font: Font, colour: Rgb, indent: f64) {
        let body = self.page.body();
        for line in fonts::wrap(font, &names::line(text, 4000), size, body.width - indent) {
            self.need(size * 1.4);
            self.y += size * 1.4;
            self.push(Item::Text(
                Text::new(body.x + indent, self.y - size * 0.35, size, line).font(font).colour(colour),
            ));
        }
    }

    /// A small heading over a table, with a line of explanation.
    pub fn section(&mut self, title: &str, intro: &str) {
        self.need(80.);
        self.space(6.);
        self.paragraph(title, 11., Font::SansSemi, INK, 0.);
        if !intro.is_empty() {
            self.paragraph(intro, 8.5, Font::Sans, MUTED, 0.);
        }
        self.space(6.);
    }

    /// A ruled table. Columns share the width by what is in them.
    pub fn table(&mut self, columns: &[Column], rows: &[Vec<Cell>]) {
        // A column nobody filled in says nothing.
        let keep: Vec<usize> = (0..columns.len())
            .filter(|i| *i == 0 || rows.iter().any(|r| r.get(*i).is_some_and(|c| !c.text.is_empty())))
            .collect();
        let columns: Vec<&Column> = keep.iter().filter_map(|i| columns.get(*i)).collect();
        let body = self.page.body();
        let cell =
            |row: &[Cell], i: usize| keep.get(i).and_then(|n| row.get(*n)).cloned().unwrap_or_default();
        let head = |title: &str| Text::eyebrow(0., 0., 6.8, title);
        let lead = |c: &Cell| if c.swatch.is_some() { SWATCH } else { 0. };
        // What each column would like, and the least it can do with.
        let mut wants: Vec<(f64, f64)> =
            columns.iter().map(|c| (head(&c.title).width(), head(&c.title).width())).collect();
        for row in rows.iter().take(2000) {
            for (i, (column, want)) in columns.iter().zip(&mut wants).enumerate() {
                let c = cell(row, i);
                let text = names::line(&c.text, LONGEST_CELL);
                want.0 = want.0.max(fonts::width(column.font, &text, CELL) + lead(&c));
                let word = text.split(' ').map(|w| fonts::width(column.font, w, CELL)).fold(0., f64::max);
                want.1 = want.1.max((word + lead(&c)).min(110.));
            }
        }
        let room = body.width - GAP * (columns.len() as f64 - 1.).max(0.) - 8.;
        let (most, least) = wants.iter().fold((0., 0.), |a, w| (a.0 + w.0.max(w.1), a.1 + w.1));
        let widths: Vec<f64> = if most <= room {
            wants.iter().map(|w| w.0.max(w.1)).collect()
        } else if least < room {
            let share = (room - least) / (most - least);
            wants.iter().map(|w| w.1 + (w.0.max(w.1) - w.1) * share).collect()
        } else {
            wants.iter().map(|w| w.1 * room / least).collect()
        };
        let lefts: Vec<f64> = widths
            .iter()
            .scan(body.x + 4., |x, w| {
                let left = *x;
                *x += w + GAP;
                Some(left)
            })
            .collect();

        let titles = |flow: &mut Self| {
            let y = flow.y;
            flow.push(Item::rect(body.x, y, body.width, 15., 0., Paint::fill(WASH)));
            for ((column, x), width) in columns.iter().zip(&lefts).zip(&widths) {
                let title = head(&column.title);
                let title = Text { at: Point { x: *x, y: y + 10. }, ..title }.fit(width + GAP);
                flow.push(Item::Text(title));
            }
            flow.push(rule(body.x, y + 15., body.width, EDGE));
            flow.y += 15.;
        };
        self.need(15. + LINE * 3.);
        titles(self);
        let tallest = ((body.height - 40.) / LINE) as usize;
        for row in rows {
            let cells: Vec<(Vec<String>, Option<Rgb>)> = columns
                .iter()
                .zip(&widths)
                .enumerate()
                .map(|(i, (column, width))| {
                    let c = cell(row, i);
                    let text = names::line(&c.text, LONGEST_CELL);
                    let mut lines = fonts::wrap(column.font, &text, CELL, width - lead(&c) + 0.01);
                    lines.truncate(tallest);
                    (lines, c.swatch)
                })
                .collect();
            let height = cells.iter().map(|c| c.0.len()).max().unwrap_or(1) as f64 * LINE + 5.;
            if self.y + height > self.bottom() {
                self.turn();
                titles(self);
            }
            let y = self.y;
            for (((lines, swatch), column), x) in cells.into_iter().zip(&columns).zip(&lefts) {
                let mut x = *x;
                if let Some(colour) = swatch {
                    let edge = crate::colour::mix(colour, crate::colour::BLACK, 0.4);
                    self.push(Item::rect(x, y + 4., 9., 7., 1.5, Paint::fill(colour).edge(edge, 0.5)));
                    x += SWATCH;
                }
                for (n, line) in lines.into_iter().enumerate() {
                    let at = Point { x, y: y + 10.5 + n as f64 * LINE };
                    let text = Text::new(at.x, at.y, CELL, line).font(column.font).colour(BODY);
                    self.push(Item::Text(text));
                }
            }
            self.y += height;
            self.push(rule(body.x, self.y, body.width, RULE));
        }
        self.space(10.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_table_keeps_inside_the_page_and_repeats_its_titles() {
        let mut flow = Flow::new(Page::default(), "Cables", &Head::default());
        let rows: Vec<Vec<Cell>> = (0..200)
            .map(|i| {
                vec![
                    format!("sw-{i}").into(),
                    "W".repeat(60).into(),
                    "plain words here ".repeat(i % 9).into(),
                ]
            })
            .collect();
        flow.table(&[Column::mono("Name"), Column::mono("Wide"), Column::text("Words")], &rows);
        assert!(flow.pages.len() > 3);
        for page in &flow.pages {
            let mut titles = 0;
            page.each_text(&mut |t| {
                titles += usize::from(t.text == "WIDE");
                assert!(
                    t.at.x >= MARGIN - 0.1 && t.at.x + t.width() <= page.view.width - MARGIN + 0.5
                        || t.anchor == Anchor::End,
                    "{t:?}"
                );
                assert!(t.at.y < page.view.height - 30.);
            });
            assert_eq!(titles, 1);
        }
        let mut names = 0;
        flow.pages.iter().for_each(|p| p.each_text(&mut |t| names += usize::from(t.text.starts_with("sw-"))));
        assert_eq!(names, 200);
    }

    #[test]
    fn a_column_nobody_filled_in_is_left_out() {
        let mut flow = Flow::new(Page::default(), "T", &Head::default());
        flow.table(
            &[Column::text("A"), Column::text("Empty")],
            &[vec![Cell::from("x".to_owned()), Cell::default()]],
        );
        flow.pages[0].each_text(&mut |t| assert_ne!(t.text, "EMPTY"));
    }
}
