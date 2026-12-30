//! A drawing as plain shapes. Every picture is built once as a [`Drawing`], and
//! SVG, PNG, JPG and PDF are all written from it, so they cannot disagree.

use std::{borrow::Cow, collections::BTreeMap, rc::Rc};

use nexmap_art::Rgb;
use nexmap_model::{Point, Rect};

use crate::{
    bare::without_addresses,
    fonts::{self, Font},
};

/// Turns and moves points: `x' = a·x + c·y + e`, `y' = b·x + d·y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine(pub [f64; 6]);

impl Affine {
    pub const NONE: Self = Self([1., 0., 0., 1., 0., 0.]);

    pub fn shift(x: f64, y: f64) -> Self {
        Self([1., 0., 0., 1., x, y])
    }

    /// Scales, then moves.
    pub fn place(x: f64, y: f64, scale: f64) -> Self {
        Self([scale, 0., 0., scale, x, y])
    }

    /// This, applied to what another gives.
    pub(crate) fn after(&self, first: Self) -> Self {
        let ([a, b, c, d, e, f], [g, h, i, j, k, l]) = (self.0, first.0);
        Self([
            a * g + c * h,
            b * g + d * h,
            a * i + c * j,
            b * i + d * j,
            a * k + c * l + e,
            b * k + d * l + f,
        ])
    }

    /// What undoes this. `None` when it flattens everything.
    pub(crate) fn back(&self) -> Option<Self> {
        let [a, b, c, d, e, f] = self.0;
        let area = a * d - b * c;
        let undone = Self([d, -b, -c, a, c * f - d * e, b * e - a * f].map(|n| n / area));
        (area.is_normal() && undone.0.iter().all(|n| n.is_finite())).then_some(undone)
    }

    pub fn apply(&self, p: Point) -> Point {
        let [a, b, c, d, e, f] = self.0;
        Point { x: a * p.x + c * p.y + e, y: b * p.x + d * p.y + f }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub colour: Rgb,
    pub width: f64,
    pub opacity: f64,
    /// Lengths of dash and gap. Empty for a solid line.
    pub dash: Vec<f64>,
    pub round: bool,
}

/// How a shape is filled and outlined.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Paint {
    pub fill: Option<(Rgb, f64)>,
    pub stroke: Option<Stroke>,
}

impl Paint {
    pub fn fill(colour: Rgb) -> Self {
        Self::tint(colour, 1.)
    }

    pub fn tint(colour: Rgb, opacity: f64) -> Self {
        Self { fill: Some((colour, opacity)), stroke: None }
    }

    pub fn line(colour: Rgb, width: f64) -> Self {
        Self::default().edge(colour, width)
    }

    pub fn edge(mut self, colour: Rgb, width: f64) -> Self {
        self.stroke = Some(Stroke { colour, width, opacity: 1., dash: Vec::new(), round: true });
        self
    }

    pub fn dashed(mut self, dash: &[f64]) -> Self {
        if let Some(stroke) = &mut self.stroke {
            stroke.dash = dash.to_vec();
            stroke.round = false;
        }
        self
    }

    pub fn faded(mut self, opacity: f64) -> Self {
        if let Some(stroke) = &mut self.stroke {
            stroke.opacity = opacity;
        }
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Move(Point),
    Line(Point),
    Cubic(Point, Point, Point),
    Close,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Anchor {
    #[default]
    Start,
    Middle,
    End,
}

/// One line of text. `y` is the baseline.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub at: Point,
    pub size: f64,
    pub font: Font,
    pub anchor: Anchor,
    pub colour: Rgb,
    /// An outline behind the letters, to keep them clear of what they cross.
    pub halo: Option<(Rgb, f64)>,
    /// Space added after each letter.
    pub tracking: f64,
    pub italic: bool,
    /// Another typeface, by its name, for letters that its own does not have.
    pub(crate) family: Option<std::sync::Arc<str>>,
    pub text: String,
}

impl Text {
    pub fn new(x: f64, y: f64, size: f64, text: impl Into<String>) -> Self {
        Self {
            at: Point { x, y },
            size,
            font: Font::Sans,
            anchor: Anchor::Start,
            colour: crate::colour::INK,
            halo: None,
            tracking: 0.,
            italic: false,
            family: None,
            text: text.into(),
        }
    }

    /// Small spaced capitals in mono: the voice that names every section.
    pub fn eyebrow(x: f64, y: f64, size: f64, text: &str) -> Self {
        Self {
            font: Font::MonoMedium,
            colour: crate::colour::MUTED,
            tracking: size * 0.09,
            ..Self::new(x, y, size, text.to_uppercase())
        }
    }

    pub fn font(self, font: Font) -> Self {
        Self { font, ..self }
    }

    pub fn colour(self, colour: Rgb) -> Self {
        Self { colour, ..self }
    }

    pub fn anchor(self, anchor: Anchor) -> Self {
        Self { anchor, ..self }
    }

    pub fn halo(self, colour: Rgb, width: f64) -> Self {
        Self { halo: Some((colour, width)), ..self }
    }

    pub fn width(&self) -> f64 {
        fonts::width(self.font, &self.text, self.size) + self.tracking * self.text.chars().count() as f64
    }

    /// Cuts the text short with an ellipsis to fit a width.
    pub fn fit(mut self, width: f64) -> Self {
        self.text = fonts::fit(self.font, &self.text, self.size, width);
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// What it stands for in the design, for the viewer. Untrusted text.
    pub id: Option<String>,
    pub transform: Affine,
    pub clip: Option<Rect>,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Path {
        segs: Vec<Seg>,
        paint: Paint,
    },
    Rect {
        rect: Rect,
        radius: f64,
        paint: Paint,
    },
    Ellipse {
        centre: Point,
        radii: Point,
        paint: Paint,
    },
    Text(Text),
    /// An embedded picture filling the unit square, placed by `at`.
    Image {
        at: Affine,
        href: Rc<str>,
        opacity: f64,
    },
    /// A shared picture from [`Drawing::symbols`].
    Use {
        symbol: &'static str,
        x: f64,
        y: f64,
        scale: f64,
    },
    Group(Group),
}

impl Item {
    pub fn rect(x: f64, y: f64, width: f64, height: f64, radius: f64, paint: Paint) -> Self {
        Self::Rect { rect: Rect { x, y, width, height }, radius, paint }
    }

    pub fn line(points: &[Point], paint: Paint) -> Self {
        Self::Path { segs: polyline(points, false), paint }
    }

    pub fn polygon(points: &[Point], paint: Paint) -> Self {
        Self::Path { segs: polyline(points, true), paint }
    }

    pub fn dot(centre: Point, r: f64, paint: Paint) -> Self {
        Self::Ellipse { centre, radii: Point { x: r, y: r }, paint }
    }

    pub fn group(id: Option<String>, items: Vec<Item>) -> Self {
        Self::Group(Group { id, transform: Affine::NONE, clip: None, items })
    }

    pub fn placed(transform: Affine, clip: Option<Rect>, items: Vec<Item>) -> Self {
        Self::Group(Group { id: None, transform, clip, items })
    }

    /// Roughly where it is, erring on the large side.
    pub fn bounds(&self) -> Option<Rect> {
        let around = |points: &mut dyn Iterator<Item = Point>, room: f64| {
            points
                .map(|p| Rect { x: p.x - room, y: p.y - room, width: 2. * room, height: 2. * room })
                .reduce(|a, b| a.union(&b))
        };
        let room = |paint: &Paint| paint.stroke.as_ref().map_or(0., |s| s.width);
        match self {
            Self::Path { segs, paint } => around(
                &mut segs.iter().flat_map(|s| match *s {
                    Seg::Move(p) | Seg::Line(p) => vec![p],
                    Seg::Cubic(a, b, c) => vec![a, b, c],
                    Seg::Close => vec![],
                }),
                room(paint),
            ),
            Self::Rect { rect, paint, .. } => around(&mut corners(*rect).into_iter(), room(paint)),
            Self::Ellipse { centre: c, radii: r, paint } => {
                let rect = Rect { x: c.x - r.x, y: c.y - r.y, width: 2. * r.x, height: 2. * r.y };
                around(&mut corners(rect).into_iter(), room(paint))
            }
            Self::Text(t) => {
                let width = t.width();
                let x = match t.anchor {
                    Anchor::Start => t.at.x,
                    Anchor::Middle => t.at.x - width / 2.,
                    Anchor::End => t.at.x - width,
                };
                Some(Rect { x, y: t.at.y - t.size, width, height: t.size * 1.3 })
            }
            Self::Image { at, .. } => {
                let unit = Rect { x: 0., y: 0., width: 1., height: 1. };
                around(&mut corners(unit).into_iter().map(|p| at.apply(p)), 0.)
            }
            Self::Use { x, y, scale, .. } => {
                let side = scale * f64::from(nexmap_art::VIEW);
                Some(Rect { x: *x, y: *y, width: side, height: side })
            }
            Self::Group(g) => {
                let inside = match g.clip {
                    Some(clip) => Some(clip),
                    None => g.items.iter().filter_map(Item::bounds).reduce(|a, b| a.union(&b)),
                }?;
                around(&mut corners(inside).into_iter().map(|p| g.transform.apply(p)), 0.)
            }
        }
    }
}

pub(crate) fn corners(r: Rect) -> [Point; 4] {
    let (right, bottom) = (r.x + r.width, r.y + r.height);
    [(r.x, r.y), (right, r.y), (right, bottom), (r.x, bottom)].map(|(x, y)| Point { x, y })
}

fn polyline(points: &[Point], closed: bool) -> Vec<Seg> {
    let mut segs: Vec<Seg> = points.iter().copied().map(Seg::Line).collect();
    if let (Some(first), Some(point)) = (segs.first_mut(), points.first()) {
        *first = Seg::Move(*point);
        if closed {
            segs.push(Seg::Close);
        }
    }
    segs
}

/// The unit a drawing's numbers are in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unit {
    #[default]
    Pixel,
    Point,
    Millimetre,
}

impl Unit {
    pub(crate) fn suffix(self) -> &'static str {
        match self {
            Self::Pixel => "",
            Self::Point => "pt",
            Self::Millimetre => "mm",
        }
    }

    /// PDF points in one of these. A pixel is 1/96 inch, as on the web.
    pub(crate) fn points(self) -> f64 {
        match self {
            Self::Pixel => 0.75,
            Self::Point => 1.,
            Self::Millimetre => 72. / 25.4,
        }
    }
}

/// A picture, or one page of a document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    /// Untrusted text.
    pub title: String,
    pub unit: Unit,
    pub view: Rect,
    /// `None` for a transparent ground.
    pub ground: Option<Rgb>,
    /// Pictures used many times, such as device models, in a
    /// [`nexmap_art::VIEW`] square.
    pub symbols: BTreeMap<&'static str, Rc<Vec<Item>>>,
    pub items: Vec<Item>,
}

impl Drawing {
    pub fn push(&mut self, item: Item) {
        self.items.push(item);
    }

    pub fn text(&mut self, text: Text) {
        self.items.push(Item::Text(text));
    }

    /// Changes every text. Symbols have none.
    pub(crate) fn change_texts(&mut self, change: &mut dyn FnMut(&mut Text)) {
        fn walk(items: &mut [Item], change: &mut dyn FnMut(&mut Text)) {
            for item in items {
                match item {
                    Item::Text(text) => change(text),
                    Item::Group(group) => walk(&mut group.items, change),
                    _ => {}
                }
            }
        }
        walk(&mut self.items, change);
    }

    /// Leaves out the addresses in every text, also those that somebody wrote in a name or a role.
    pub(crate) fn hide_addresses(&mut self) {
        self.change_texts(&mut |t| {
            if let Cow::Owned(text) = without_addresses(&t.text) {
                t.text = text;
            }
        });
    }

    /// Calls `visit` with every text, those in groups and symbols included.
    pub(crate) fn each_text<'a>(&'a self, visit: &mut dyn FnMut(&'a Text)) {
        fn walk<'a>(items: &'a [Item], visit: &mut dyn FnMut(&'a Text)) {
            for item in items {
                match item {
                    Item::Text(text) => visit(text),
                    Item::Group(group) => walk(&group.items, visit),
                    _ => {}
                }
            }
        }
        walk(&self.items, visit);
        self.symbols.values().for_each(|s| walk(s, visit));
    }
}
