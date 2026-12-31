//! What a page of the Sheet is made of: marks that say what they are for and whose they are,
//! and no colours. So the same page can be drawn in the light and in the dark, on the screen
//! and on paper, and with what stops marked, without being laid out again.

use nexmap_art::Look;
use nexmap_model::{Id, Point, Rect};

use crate::{draw::Anchor, fonts::Font, names};

use super::words;

/// What a colour is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tone {
    Page,
    Card,
    /// A little apart from the card.
    Wash,
    Ink,
    Muted,
    Edge,
    /// A cable of which nobody has said what goes over it.
    Cable,
    Bad,
    /// The colour of the app.
    Spark,
    /// The colour of a network, by its place in [`super::read::Facts::nets`].
    Net(usize),
}

/// What happens to a mark when what it belongs to stops.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Part {
    #[default]
    Plain,
    /// The name: it is struck through.
    Name,
    /// The frame.
    Frame,
}

#[derive(Clone, Debug)]
pub enum Shape {
    Rect {
        rect: Rect,
        radius: f64,
        fill: Option<Tone>,
        edge: Option<(Tone, f64)>,
        dashed: bool,
    },
    Line {
        from: Point,
        to: Point,
        width: f64,
        tone: Tone,
        dashed: bool,
    },
    Dot {
        at: Point,
        r: f64,
        tone: Tone,
    },
    /// One line of text. `at.y` is the baseline.
    Text {
        at: Point,
        size: f64,
        font: Font,
        anchor: Anchor,
        tone: Tone,
        tracking: f64,
        text: String,
    },
    /// A device as it is drawn everywhere.
    Model {
        look: Look,
        at: Point,
        side: f64,
    },
    /// The symbol of a service, or the picture somebody gave it.
    Symbol {
        slug: &'static str,
        group: &'static str,
        picture: Option<Id>,
        at: Point,
        side: f64,
    },
}

impl Shape {
    /// How far down it reaches.
    pub fn bottom(&self) -> f64 {
        match self {
            Self::Rect { rect, .. } => rect.y + rect.height,
            Self::Line { from, to, .. } => from.y.max(to.y),
            Self::Dot { at, r, .. } => at.y + r,
            Self::Text { at, .. } => at.y + 3.,
            Self::Model { at, side, .. } | Self::Symbol { at, side, .. } => at.y + side,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Mark {
    pub shape: Shape,
    /// The thing it belongs to, by its place in the design.
    pub owner: Option<usize>,
    pub part: Part,
}

/// What can be pointed at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum What {
    Thing(usize),
    /// Things that are counted together, by their place in [`super::Sheet::groups`].
    Group(usize),
    Page(usize),
    /// What to do when something goes wrong, which is written in the notes of this thing.
    Help(usize),
}

#[derive(Clone, Debug)]
pub struct Spot {
    pub at: Rect,
    pub what: What,
    /// It asks at once what stops without it.
    pub asks: bool,
    /// What it says, for a screen reader.
    pub words: String,
}

/// A part of a page, from its own corner.
#[derive(Clone, Debug, Default)]
pub struct Block {
    pub marks: Vec<Mark>,
    pub spots: Vec<Spot>,
    pub w: f64,
    pub h: f64,
}

pub fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn moved(p: Point, x: f64, y: f64) -> Point {
    Point { x: p.x + x, y: p.y + y }
}

/// How words look.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub size: f64,
    pub font: Font,
    pub tone: Tone,
    pub part: Part,
}

const fn style(size: f64, font: Font, tone: Tone) -> Style {
    Style { size, font, tone, part: Part::Plain }
}

pub const BIG: Style = Style { part: Part::Name, ..style(16., Font::SansSemi, Tone::Ink) };
pub const NAME: Style = Style { part: Part::Name, ..style(12., Font::SansSemi, Tone::Ink) };
pub const BODY: Style = style(10., Font::Sans, Tone::Ink);
pub const QUIET: Style = style(10., Font::Sans, Tone::Muted);
pub const CODE: Style = style(10., Font::Mono, Tone::Ink);
pub const DIM: Style = style(10., Font::Mono, Tone::Muted);
/// The least there is: six points on A3.
pub const SMALL: Style = style(8.6, Font::MonoMedium, Tone::Muted);
pub const EYEBROW: Style = style(9.6, Font::MonoMedium, Tone::Muted);

impl Style {
    pub fn tone(self, tone: Tone) -> Self {
        Self { tone, ..self }
    }

    /// From one line to the next.
    pub fn step(&self) -> f64 {
        if self.size > 11. { self.size * 1.125 } else { self.size * 1.25 }
    }

    pub fn width(&self, text: &str) -> f64 {
        words::width(self.font, text, self.size)
    }
}

impl Block {
    pub fn sized(w: f64, h: f64) -> Self {
        Self { w, h, ..Self::default() }
    }

    pub fn mark(&mut self, shape: Shape, owner: Option<usize>) {
        self.marks.push(Mark { shape, owner, part: Part::Plain });
    }

    pub fn put(&mut self, other: Block, x: f64, y: f64) {
        self.marks.extend(other.marks.into_iter().map(|mut m| {
            match &mut m.shape {
                Shape::Rect { rect, .. } => (rect.x, rect.y) = (rect.x + x, rect.y + y),
                Shape::Line { from, to, .. } => (*from, *to) = (moved(*from, x, y), moved(*to, x, y)),
                Shape::Dot { at, .. }
                | Shape::Text { at, .. }
                | Shape::Model { at, .. }
                | Shape::Symbol { at, .. } => *at = moved(*at, x, y),
            }
            m
        }));
        self.spots.extend(other.spots.into_iter().map(|mut s| {
            (s.at.x, s.at.y) = (s.at.x + x, s.at.y + y);
            s
        }));
    }

    pub fn spot(&mut self, at: Rect, what: What, words: impl Into<String>) {
        self.spots.push(Spot { at, what, asks: false, words: words.into() });
    }

    /// A line of text in so much room. Returns how much of it was used.
    pub fn text(&mut self, x: f64, y: f64, text: &str, room: f64, s: Style, owner: Option<usize>) -> f64 {
        self.write((x, y), text, room, s, owner, Anchor::Start)
    }

    /// The same, with its end at `x`.
    pub fn text_end(&mut self, x: f64, y: f64, text: &str, room: f64, s: Style, owner: Option<usize>) -> f64 {
        self.write((x, y), text, room, s, owner, Anchor::End)
    }

    pub fn text_mid(&mut self, x: f64, y: f64, text: &str, room: f64, s: Style, owner: Option<usize>) -> f64 {
        self.write((x, y), text, room, s, owner, Anchor::Middle)
    }

    fn write(
        &mut self,
        (x, y): (f64, f64),
        text: &str,
        room: f64,
        s: Style,
        owner: Option<usize>,
        anchor: Anchor,
    ) -> f64 {
        if room < 4. || text.trim().is_empty() {
            return 0.;
        }
        let text = words::in_order(words::fit(s.font, text, s.size, room));
        let wide = s.width(&text);
        let shape = Shape::Text {
            at: pt(x, y),
            size: s.size,
            font: s.font,
            anchor,
            tone: s.tone,
            tracking: 0.,
            text,
        };
        self.marks.push(Mark { shape, owner, part: s.part });
        wide
    }

    /// Words over a few lines, the last with dots when there is more. Returns how high they are.
    pub fn lines(
        &mut self,
        (x, y): (f64, f64),
        text: &str,
        room: f64,
        most: usize,
        s: Style,
        owner: Option<usize>,
    ) -> f64 {
        let lines = broken(text, room, most, s);
        for (n, line) in lines.iter().enumerate() {
            self.text(x, y + n as f64 * s.step(), line, room, s, owner);
        }
        lines.len() as f64 * s.step()
    }

    /// Small spaced capitals that name a part.
    pub fn eyebrow(&mut self, x: f64, y: f64, text: &str, room: f64) -> f64 {
        let text = names::short(text, 90).to_uppercase();
        // Letters that are joined to each other are not spaced.
        let track = if text.chars().all(|c| EYEBROW.font.glyph(c).is_some()) { 0.6 } else { 0. };
        let mut size = room;
        let mut text = text;
        // The spaces between the letters take room as well.
        let need = |t: &str| EYEBROW.width(t) + track * t.chars().count() as f64;
        while need(&text) > room && size > 10. {
            size -= 6.;
            text = words::fit(EYEBROW.font, &text, EYEBROW.size, size);
        }
        let wide = need(&text);
        let shape = Shape::Text {
            at: pt(x, y),
            size: EYEBROW.size,
            font: EYEBROW.font,
            anchor: Anchor::Start,
            tone: EYEBROW.tone,
            tracking: track,
            text,
        };
        self.mark(shape, None);
        wide
    }

    pub fn rule(&mut self, x: f64, y: f64, w: f64) {
        self.line(pt(x, y), pt(x + w, y), 0.8, Tone::Edge, false, None);
    }

    pub fn line(
        &mut self,
        from: Point,
        to: Point,
        width: f64,
        tone: Tone,
        dashed: bool,
        owner: Option<usize>,
    ) {
        self.mark(Shape::Line { from, to, width, tone, dashed }, owner);
    }

    pub fn fill(&mut self, rect: Rect, radius: f64, tone: Tone, owner: Option<usize>) {
        self.mark(Shape::Rect { rect, radius, fill: Some(tone), edge: None, dashed: false }, owner);
    }

    /// The frame of a thing.
    pub fn card(&mut self, rect: Rect, owner: Option<usize>) {
        let shape = Shape::Rect {
            rect,
            radius: 6.,
            fill: Some(Tone::Card),
            edge: Some((Tone::Edge, 1.)),
            dashed: false,
        };
        self.marks.push(Mark { shape, owner, part: Part::Frame });
    }

    /// The dashed frame of a place, with its name in it.
    pub fn place(&mut self, rect: Rect, name: &str) {
        let shape = Shape::Rect { rect, radius: 8., fill: None, edge: Some((Tone::Edge, 1.4)), dashed: true };
        self.mark(shape, None);
        let wide = {
            let mut probe = Block::default();
            probe.eyebrow(0., 0., name, rect.width - 60.)
        };
        self.fill(
            Rect { x: rect.x + 12., y: rect.y - 6., width: wide + 12., height: 12. },
            0.,
            Tone::Page,
            None,
        );
        self.eyebrow(rect.x + 18., rect.y + 3.4, name, rect.width - 60.);
    }
}

pub fn broken(text: &str, room: f64, most: usize, s: Style) -> Vec<String> {
    if text.trim().is_empty() || room < 8. || most == 0 {
        return Vec::new();
    }
    let mut lines = words::wrap(s.font, text, s.size, room);
    if lines.len() > most {
        let rest = lines[most - 1..].join(" ");
        lines.truncate(most - 1);
        lines.push(words::fit(s.font, &rest, s.size, room));
    }
    lines
}

pub fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect { x, y, width, height }
}
