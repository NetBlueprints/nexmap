//! A floor on paper: where things stand, with a scale bar, a legend of the kinds of things that
//! are on it, the floor's name and the day.
//!
//! A picture under a floor is drawn as far as the sheet goes, and no further. Whatever is beside
//! it would still be in the file, so cut it with `nexmap_ground::part` before a design comes here.

use std::{
    borrow::Cow,
    collections::{BTreeMap, HashSet},
    rc::Rc,
};

use nexmap_art::{Detail, Device as Art, Look, Rgb, Seen, Theme};
use nexmap_engine::LengthUnit;
use nexmap_ground::{
    lay::{self, Crowd, Drawn, Front, Laid, Words},
    plans,
    sheet::Sheet,
    units,
};
use nexmap_model::{Device, Document, FloorPlan, Id, Point, Rect, SpotKind, SpotThing};
use nexmap_plan::{nameless::Nameless, text::type_label};

use crate::{
    Export, ExportError, Stamp,
    colour::{EDGE, INK, MUTED, SPARK, WHITE, mix},
    draw::{Affine, Anchor, Drawing, Item, Paint, Text},
    fonts::{self, Font},
    logo, names,
    pages::PageInfo,
    pdf, pictures, progress, raster,
    services::{model_items, poly_items},
    sheet::{self, Head, Page, Paper},
    svg::{self, Fonts},
};

#[derive(Clone, Debug, PartialEq)]
pub struct FloorOptions {
    /// The one that is wanted. `None` is all of them in a PDF, and the first as a picture.
    pub floor: Option<Id>,
    /// Without them each thing says only what kind it is, and no room and no floor has a name.
    pub names: bool,
    /// The page or the drawing that lies under a floor.
    pub picture: bool,
    pub paper: Paper,
    pub unit: LengthUnit,
    /// `YYYY-MM-DD`.
    pub date: String,
    /// Who made it. Empty when nobody is to be named.
    pub author: String,
}

impl Default for FloorOptions {
    fn default() -> Self {
        Self {
            floor: None,
            names: true,
            picture: true,
            paper: Paper::A4,
            unit: LengthUnit::default(),
            date: names::today(),
            author: String::new(),
        }
    }
}

/// How long the longer side of a floor is made, one after the other, until all of it can be read.
const SIDES: [f64; 5] = [1200., 1500., 1900., 2400., 3000.];
/// The same on paper: points to a unit of the drawing. Names are 11 units high.
const POINTS: [f64; 5] = [0.75, 0.7, 0.65, 0.6, 0.55];
/// The least width there is, for the legend's sake.
const LEAST: f64 = 720.;
const PADDING: f64 = 28.;
/// Between a floor and what is under it.
const GAP: f64 = 18.;
/// Said under the bar when the picture of a plan is on the paper.
const FOREIGN: [&str; 2] = ["Measure with this bar. A scale written", "on the plan is for its own paper."];
/// The part of the foot that says how large everything is.
const RULER: f64 = 230.;
const COLUMN: f64 = 178.;
const ROW: f64 = 27.;
/// Over the walls of a room, and what is written.
const WALL: f64 = 0.74;

fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn font(words: Words) -> (Font, f64) {
    match words {
        Words::Room => (Font::SansSemi, 12.5),
        Words::Extent => (Font::Mono, 10.5),
        Words::Thing => (Font::Sans, 11.),
        Words::Count => (Font::SansSemi, 11.5),
    }
}

/// What the foot of a floor explains.
struct Kind {
    label: String,
    /// `None` for a rack.
    look: Option<Look>,
    count: usize,
}

fn look(device: &Device) -> Look {
    let art = Art::from_slug(device.device_type.as_str()).unwrap_or(Art::Generic);
    Look::named(art, device.look.as_deref())
}

/// Every kind of thing that stands on a floor, the most frequent first.
fn kinds(document: &Document, sheet: &Sheet) -> Vec<Kind> {
    let mut all: BTreeMap<String, Kind> = BTreeMap::new();
    for spot in &sheet.spots {
        let (label, look) = match spot.what.kind {
            SpotKind::Device => {
                let Some(device) = document.devices.get(spot.what.id.as_str()) else { continue };
                (names::short(type_label(&device.device_type), 40), Some(look(device)))
            }
            SpotKind::Rack => ("Rack".to_owned(), None),
            SpotKind::Other(_) => continue,
        };
        all.entry(label.clone()).or_insert(Kind { label, look, count: 0 }).count += 1;
    }
    let mut all: Vec<Kind> = all.into_values().collect();
    all.sort_by_key(|k| std::cmp::Reverse(k.count));
    all
}

/// What there was no room for at a size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Lost {
    unnamed: usize,
    /// Drawn as a dot, or only counted.
    small: usize,
}

struct Made {
    drawing: Drawing,
    lost: Lost,
}

struct Pen<'a> {
    document: &'a Document,
    plan: &'a FloorPlan,
    options: &'a FloorOptions,
    /// Where the corner of the sheet is, and how large a unit of it.
    zero: (f64, f64),
    scale: f64,
    pictured: bool,
    items: Vec<Item>,
    models: BTreeMap<&'static str, Look>,
}

impl Pen<'_> {
    fn at(&self, p: Point) -> Point {
        pt(self.zero.0 + p.x * self.scale, self.zero.1 + p.y * self.scale)
    }

    fn text(&mut self, text: Text) {
        self.items.push(Item::Text(text));
    }

    /// Words in the area that was found for them, on ground of their own where something is under
    /// them.
    fn words(&mut self, words: Words, text: &str, area: lay::Area, colour: Rgb, plate: bool) -> f64 {
        let (x, y) = (self.zero.0 + area[0], self.zero.1 + area[1]);
        if plate {
            // Nothing shines through, or what the plan says there is read with it.
            let paint = Paint::fill(WHITE);
            self.items.push(Item::rect(x - 2.5, y - 1.5, area[2] + 5., area[3] + 3., 3., paint));
        }
        let (font, size) = font(words);
        let text = Text::new(x, y + words.height() / 2. + size * 0.36, size, text).font(font).colour(colour);
        let wide = text.width();
        self.text(text);
        wide
    }

    fn model(&mut self, look: Look, x: f64, y: f64, side: f64) {
        self.models.insert(look.name(), look);
        let scale = side / f64::from(nexmap_art::VIEW);
        self.items.push(Item::Use { symbol: look.name(), x, y, scale });
    }

    /// The sheet, with the part of its picture that lies on it.
    fn ground(&mut self) {
        let (w, h) = (self.plan.width * self.scale, self.plan.height * self.scale);
        let (x, y) = self.zero;
        self.items.push(Item::rect(x, y, w, h, 2., Paint::fill(WHITE)));
        self.pictured = self.under();
        self.items.push(Item::rect(x, y, w, h, 2., Paint::line(EDGE, 1.)));
    }

    fn under(&mut self) -> bool {
        let Some(lies) = self.plan.picture.as_ref().filter(|_| self.options.picture) else { return false };
        let Some(picture) = self.document.picture_or_drawing(&lies.picture_id) else { return false };
        let Some(href) = pictures::checked(&picture.href) else { return false };
        let (wide, high) = (f64::from(picture.width), f64::from(picture.height));
        let [zero, right, down] = [(0., 0.), (wide, 0.), (0., high)].map(|(x, y)| {
            let p = lies.onto_plan(pt(x, y));
            (p.x * self.scale, p.y * self.scale)
        });
        let at =
            Affine([right.0 - zero.0, right.1 - zero.1, down.0 - zero.0, down.1 - zero.1, zero.0, zero.1]);
        if at.0.iter().any(|n| !n.is_finite()) {
            return false;
        }
        let image = Item::Image { at, href, opacity: plans::strength(lies) };
        let sheet =
            Rect { x: 0., y: 0., width: self.plan.width * self.scale, height: self.plan.height * self.scale };
        self.items.push(Item::placed(Affine::shift(self.zero.0, self.zero.1), Some(sheet), vec![image]));
        true
    }

    fn rooms(&mut self, sheet: &Sheet) {
        let metres = self.plan.metres_per_unit.filter(|m| *m > 0.);
        // As thick as a wall is, while that does not hide the room.
        let thick = metres.map_or(2., |m| 0.12 / m * self.scale).clamp(1.5, 6.);
        let wall = mix(WHITE, INK, WALL);
        let corners: Vec<Vec<Point>> =
            sheet.rooms.iter().map(|r| r.outline.corners.iter().map(|p| self.at(*p)).collect()).collect();
        for room in &corners {
            self.items.push(Item::polygon(room, Paint::tint(INK, 0.035)));
        }
        for room in &corners {
            self.items.push(Item::polygon(room, Paint::line(wall, thick)));
        }
    }

    fn rack(&mut self, at: Point, (wide, deep): (f64, f64), front: f64) {
        let (fx, fy) = lay::way(front);
        let corner = |a: f64, b: f64| {
            let (a, b) = (a * wide / 2., b * deep / 2.);
            pt(at.x + a * fy + b * fx, at.y - a * fx + b * fy)
        };
        let wall = mix(WHITE, INK, WALL);
        let body = [corner(-1., -1.), corner(1., -1.), corner(1., 1.), corner(-1., 1.)];
        self.items.push(Item::polygon(&body, Paint::fill(mix(WHITE, INK, 0.1)).edge(wall, 1.)));
        if wide.min(deep) >= 18. {
            for side in [-0.72, 0.72] {
                let rail = [corner(side, -0.86), corner(side, 0.8)];
                self.items.push(Item::line(&rail, Paint::line(mix(WHITE, INK, 0.3), 1.)));
            }
        }
        let thick = (wide.min(deep) * 0.12).clamp(2.5, 6.);
        self.items.push(Item::line(&[corner(-0.94, 0.96), corner(0.94, 0.96)], Paint::line(wall, thick)));
    }

    fn thing(&mut self, what: &SpotThing, turn: Option<f64>, drawn: Drawn, at: Point) {
        match drawn {
            Drawn::Counted => {}
            Drawn::Dot => {
                self.items.push(Item::dot(at, 4.5, Paint::fill(WHITE)));
                self.items.push(Item::dot(at, 3.5, Paint::fill(mix(WHITE, INK, 0.6))));
            }
            Drawn::Rack(wide, deep) => self.rack(at, (wide, deep), turn.unwrap_or(0.)),
            Drawn::Picture(side) => {
                let Some(device) = self.document.devices.get(what.id.as_str()) else { return };
                let front = turn.and_then(|turn| lay::front(device, turn, side));
                let mut from = Seen::default();
                if let Some((front, turn)) = front.zip(turn) {
                    self.front(front, turn, at);
                    let (x, y) = lay::way(turn);
                    from = Seen::looking(x, y);
                }
                let (x, y, look) = (at.x - side / 2., at.y - side / 2., look(device));
                if from == Seen::default() {
                    self.model(look, x, y, side);
                } else {
                    let own = nexmap_art::seen(look, from, Detail::High);
                    let scale = side / f64::from(nexmap_art::VIEW);
                    let items = poly_items(&own.polys, Theme::Light);
                    self.items.push(Item::placed(Affine::place(x, y, scale), None, items));
                }
            }
        }
    }

    /// Which way a front looks: before a camera, and along the face of a screen.
    fn front(&mut self, front: Front, turn: f64, at: Point) {
        let (x, y) = lay::way(turn);
        let to = |ahead: f64, aside: f64| pt(at.x + x * ahead + y * aside, at.y + y * ahead - x * aside);
        match front {
            Front::Cone { eye, far } => {
                let eye = |p: Point| pt(p.x + eye.0, p.y + eye.1);
                let round = (-4..=4).map(|i| {
                    let (aside, ahead) = (f64::from(i) * (lay::OPENS / 4.).to_radians()).sin_cos();
                    eye(to(ahead * far, aside * far))
                });
                let cone: Vec<Point> = std::iter::once(eye(at)).chain(round).collect();
                self.items.push(Item::polygon(&cone, Paint::tint(SPARK, 0.2)));
            }
            Front::Face { ahead, aside } => {
                let face = [to(ahead, -aside), to(ahead, aside)];
                self.items.push(Item::line(&face, Paint::line(mix(WHITE, INK, WALL), 3.)));
            }
        }
    }

    fn names(&mut self, laid: &Laid) {
        for name in &laid.rooms {
            if !self.options.names {
                // Only how large it is.
                let [x, y, ..] = name.area;
                let wide = fonts::width(font(Words::Extent).0, &name.after, font(Words::Extent).1);
                if !name.after.is_empty() {
                    let area = [x, y + 1., wide, Words::Extent.height()];
                    self.words(Words::Extent, &name.after, area, MUTED, self.pictured);
                }
                continue;
            }
            let wide = self.words(Words::Room, &name.text, name.area, INK, self.pictured);
            if !name.after.is_empty() {
                let [x, y, w, _] = name.area;
                let area = [x + wide + 7., y + 1., w, Words::Extent.height()];
                self.words(Words::Extent, &name.after, area, MUTED, false);
            }
        }
        for group in &laid.groups {
            let [x, y, w, h] = group.area;
            let paint = Paint::fill(WHITE).edge(mix(WHITE, INK, 0.4), 1.);
            self.items.push(Item::rect(self.zero.0 + x, self.zero.1 + y, w, h, 4., paint));
            let (font, size) = font(Words::Count);
            let middle = pt(self.zero.0 + x + w / 2., self.zero.1 + y + h / 2. + size * 0.36);
            let text = Text::new(middle.x, middle.y, size, group.text.clone());
            self.text(text.font(font).anchor(Anchor::Middle));
        }
        for name in &laid.names {
            let plate = self.pictured || name.over;
            self.words(Words::Thing, &name.text, name.area, mix(WHITE, INK, 0.86), plate);
        }
    }

    /// How large everything is, and where north is.
    fn ruler(&mut self, x: f64, y: f64) {
        if self.pictured {
            // A plan often names its scale, which only holds on paper of its own size.
            for (n, words) in FOREIGN.into_iter().enumerate() {
                let y = y + 40. + 12. * n as f64;
                self.text(Text::new(x, y, 9.5, words).colour(MUTED));
            }
        }
        let small = |x: f64, text: String| Text::new(x, y + 25., 10.5, text).font(Font::Mono).colour(MUTED);
        let mut end = x;
        match bar(self.plan, self.scale, self.options.unit) {
            None => self.text(small(x, "Not to scale".into())),
            Some((long, words)) => {
                let ink = mix(WHITE, INK, 0.8);
                let half = long / 2.;
                self.items.push(Item::rect(x, y + 6., half, 5., 0., Paint::fill(ink)));
                self.items.push(Item::rect(x, y + 6., long, 5., 0., Paint::line(ink, 1.)));
                self.text(small(x, "0".into()));
                self.text(small(x + long, words).anchor(Anchor::Middle));
                end += long;
            }
        }
        if let Some(north) = self.plan.north.filter(|n| n.is_finite()) {
            let (sin, cos) = north.to_radians().sin_cos();
            let middle = pt(end + 52., y + 13.);
            // Up the sheet is no turn at all.
            let to = |ahead: f64, aside: f64| {
                pt(middle.x + sin * ahead + cos * aside, middle.y - cos * ahead + sin * aside)
            };
            let ink = mix(WHITE, INK, 0.8);
            let arrow = [to(12., 0.), to(-8., 5.5), to(-4., 0.), to(-8., -5.5)];
            self.items.push(Item::polygon(&arrow, Paint::fill(ink)));
            self.text(Text::new(middle.x + 16., y + 17., 11., "N").font(Font::SansSemi).colour(MUTED));
        }
    }

    fn legend(&mut self, kinds: &[Kind], small: usize, x: f64, y: f64, columns: usize) {
        let place = |n: usize| (x + (n % columns) as f64 * COLUMN, y + (n / columns) as f64 * ROW);
        let line = |x: f64, y: f64, label: &str, count: &str| {
            let count = Text::new(0., y + 15., 10.5, count).font(Font::Mono).colour(MUTED);
            let room = COLUMN - 30. - 14. - count.width() - 8.;
            let label = Text::new(x + 30., y + 15., 11.5, label).fit(room);
            let after = x + 30. + label.width() + 8.;
            [label, Text { at: pt(after, y + 15.), ..count }]
        };
        for (n, kind) in kinds.iter().enumerate() {
            let (x, y) = place(n);
            match kind.look {
                Some(look) => self.model(look, x, y, 22.),
                None => self.rack(pt(x + 11., y + 11.), (13., 20.), 0.),
            }
            line(x, y, &kind.label, &kind.count.to_string()).into_iter().for_each(|t| self.text(t));
        }
        if small > 0 {
            let (x, y) = place(kinds.len());
            self.items.push(Item::dot(pt(x + 11., y + 11.), 3.5, Paint::fill(mix(WHITE, INK, 0.6))));
            line(x, y, "Too close to draw", &small.to_string()).into_iter().for_each(|t| self.text(t));
        }
    }
}

/// How long the bar is, and what that is in the units people use.
fn bar(plan: &FloorPlan, scale: f64, unit: LengthUnit) -> Option<(f64, String)> {
    const MOST: f64 = 130.;
    let metres = plan.metres_per_unit.filter(|m| *m > 0.)?;
    let one = if unit == LengthUnit::Feet { 0.3048 } else { 1. } / metres * scale;
    let most = MOST / one;
    let ten = 10f64.powf(most.log10().floor());
    let long = [5., 2., 1.].map(|n| n * ten).into_iter().find(|n| *n <= most * (1. + 1e-9))?;
    let wide = long * one;
    let suffix = if unit == LengthUnit::Feet { "ft" } else { "m" };
    // Two or five of a tenth, without the dust of counting in twos.
    let long = (long * 1e6).round() / 1e6;
    (wide.is_finite() && wide > 1. && long > 0.).then(|| (wide, format!("{long} {suffix}")))
}

/// How large a floor may come out.
#[derive(Clone, Copy)]
enum Room {
    /// Its longer side, and as much under it as it takes.
    Side(f64),
    /// All of it in so much.
    Within(f64, f64),
}

/// The copy without names that every other drawing is made from, and the floor that is wanted in it.
/// "Switch 3" would look like the real name of a thing, so here each has none and says its kind.
fn nameless(document: &Document, options: &FloorOptions) -> (Document, FloorOptions) {
    let bare = Nameless::with_floors(document);
    let floor = options.floor.as_ref().and_then(|id| bare.id(id));
    let options = FloorOptions { floor, author: String::new(), ..options.clone() };
    let mut out = bare.document;
    let ids: Vec<Id> = out.devices.ids().cloned().collect();
    for id in &ids {
        out.devices.update(id.as_str(), |d| d.name.clear());
    }
    let ids: Vec<Id> = out.racks.ids().cloned().collect();
    for id in &ids {
        out.racks.update(id.as_str(), |r| r.name.clear());
    }
    let ids: Vec<Id> = out.locations.ids().cloned().collect();
    for id in &ids {
        out.locations.update(id.as_str(), |l| l.name.clear());
    }
    (out, options)
}

/// How high the foot is at least, for the bar and what is under it.
fn least(pictured: bool) -> f64 {
    if pictured { 56. } else { 34. }
}

/// Whether the picture of a plan is on the paper.
fn has_picture(plan: &FloorPlan, options: &FloorOptions) -> bool {
    options.picture && plan.picture.is_some()
}

fn columns(wide: f64) -> usize {
    (((wide - RULER) / COLUMN).floor() as usize).max(1)
}

/// How wide the drawing is, and how large a unit of the floor. Both follow from how many kinds
/// the foot has to explain.
fn measures(all: Rect, kinds: usize, pictured: bool, room: Room) -> (f64, f64) {
    let (pw, ph) = (all.width.max(1e-6), all.height.max(1e-6));
    // One more line may be needed for what is only a dot.
    let foot = |wide: f64| ((kinds + 1).div_ceil(columns(wide)) as f64 * ROW).max(least(pictured));
    match room {
        Room::Side(side) => {
            let scale = side / pw.max(ph);
            ((pw * scale).max(LEAST), scale)
        }
        Room::Within(w, h) => (w, (w / pw).min((h - foot(w) - GAP).max(40.) / ph)),
    }
}

fn draw_in(
    document: &Document,
    plan: &FloorPlan,
    options: &FloorOptions,
    crowd: &Crowd,
    room: Room,
) -> Option<Made> {
    progress::check();
    let sheet = Sheet::new(document, &plan.id)?;
    let kinds = kinds(document, &sheet);
    // Rooms may reach over the edge.
    let all = plans::bounds(document, plan);
    let (wide, scale) = measures(all, kinds.len(), has_picture(plan, options), room);
    let measure = |text: &str, words: Words| {
        let (font, size) = font(words);
        fonts::width(font, text, size)
    };
    let metres = plan.metres_per_unit.filter(|m| *m > 0.);
    let extent = |room: &nexmap_model::RoomOutline| {
        metres.map_or_else(String::new, |m| units::show_area(room.area() * m * m, options.unit))
    };
    let chosen = HashSet::new();
    let laid = lay::lay(
        document,
        &sheet,
        crowd,
        &lay::View { scale, chosen: &chosen, extent: &extent, measure: &measure },
    );

    let left = (wide - all.width * scale) / 2.;
    let mut pen = Pen {
        document,
        plan,
        options,
        zero: (left - all.x * scale, -all.y * scale),
        scale,
        pictured: false,
        items: Vec::new(),
        models: BTreeMap::new(),
    };
    pen.ground();
    pen.rooms(&sheet);
    for (spot, drawn) in sheet.spots.iter().zip(&laid.things) {
        let at = pen.at(spot.at());
        pen.thing(&spot.what, spot.turn, *drawn, at);
    }
    pen.names(&laid);
    let named: HashSet<usize> =
        laid.names.iter().flat_map(|n| std::iter::once(n.of).chain(n.with.iter().copied())).collect();
    let small = laid.things.iter().filter(|d| matches!(d, Drawn::Dot | Drawn::Counted)).count();
    let lost = Lost { unnamed: sheet.spots.len().saturating_sub(named.len()), small };
    let under = all.height * scale + GAP;
    pen.ruler(0., under);
    let columns = columns(wide);
    pen.legend(&kinds, small, if wide > RULER + COLUMN { RULER } else { 0. }, under, columns);
    let rows = (kinds.len() + usize::from(small > 0)).div_ceil(columns) as f64;
    let high = under + (rows * ROW).max(least(has_picture(plan, options)));
    let symbols = pen.models.iter().map(|(name, look)| (*name, Rc::new(model_items(*look, Theme::Light))));
    let drawing = Drawing {
        view: Rect { x: 0., y: 0., width: wide, height: high },
        ground: Some(WHITE),
        symbols: symbols.collect(),
        items: pen.items,
        ..Drawing::default()
    };
    Some(Made { drawing, lost })
}

/// The first of some sizes at which all of it can be read, or else the last.
fn best(
    document: &Document,
    plan: &FloorPlan,
    options: &FloorOptions,
    rooms: impl IntoIterator<Item = Room>,
) -> Option<Made> {
    let crowd = Crowd::new(document, &Sheet::new(document, &plan.id)?);
    let mut last = None;
    for room in rooms {
        let made = draw_in(document, plan, options, &crowd, room)?;
        if made.lost == Lost::default() {
            return Some(made);
        }
        last = Some(made);
    }
    last
}

/// The design as these options show it, and the options for that.
fn seen<'a>(document: &'a Document, options: &'a FloorOptions) -> (Cow<'a, Document>, Cow<'a, FloorOptions>) {
    if options.names {
        return (Cow::Borrowed(document), Cow::Borrowed(options));
    }
    let (document, options) = nameless(document, options);
    (Cow::Owned(document), Cow::Owned(options))
}

/// The floors that are in the file, for `paper` or as one picture.
fn wanted<'a>(document: &'a Document, options: &FloorOptions, paper: bool) -> Vec<&'a FloorPlan> {
    let all = plans::in_order(document);
    let one = options.floor.as_ref().and_then(|id| all.iter().find(|p| p.id == *id)).copied();
    match one {
        Some(plan) => vec![plan],
        None if paper => all,
        None => all.into_iter().take(1).collect(),
    }
}

/// The names of the floors that are not in the file.
pub fn left_out(document: &Document, options: &FloorOptions, paper: bool) -> Vec<String> {
    let inside: Vec<&Id> = wanted(document, options, paper).into_iter().map(|p| &p.id).collect();
    let rest = plans::in_order(document).into_iter().filter(|p| !inside.contains(&&p.id));
    rest.map(|p| plans::told_apart(document, p)).collect()
}

/// "2 floors are not in it: Floor 1, Floor 2."
pub fn say_left_out(floors: &[String]) -> Option<String> {
    let shown: Vec<String> = floors.iter().map(|f| names::short(f, 60)).collect();
    match shown.len() {
        0 => None,
        1 => Some(format!("One floor is not in it: {}.", shown[0])),
        n => Some(format!("{n} floors are not in it: {}.", names::few(&shown, 4))),
    }
}

/// What a floor is called on paper. Without names it only has a number.
fn title(document: &Document, plan: &FloorPlan, options: &FloorOptions) -> String {
    if options.names {
        return plans::floor(document, plan)
            .map_or_else(|| plans::name(document, plan), |floor| plans::label(document, &floor.id));
    }
    let all = plans::in_order(document);
    match all.iter().position(|p| p.id == plan.id) {
        Some(n) if all.len() > 1 => format!("Floor plan {}", n + 1),
        _ => "Floor plan".into(),
    }
}

fn stem(document: &Document, floors: &[&FloorPlan], options: &FloorOptions) -> String {
    match (floors, options.names) {
        ([one], true) => format!("{} {}", document.project.name, plans::told_apart(document, one)),
        ([one], false) => title(document, one, options),
        (_, true) => format!("{} floor plans", document.project.name),
        (_, false) => "Floor plans".into(),
    }
}

/// What to tell the person about names and things there was no room for.
fn say_lost(floor: &str, lost: Lost, paper: Option<Paper>) -> Option<String> {
    let what = match (lost.small, lost.unnamed) {
        (0, 0) => return None,
        (0, n) => names::plural_as(n, "thing has no name", "things have no names"),
        (n, _) => names::plural_as(n, "thing is only a dot", "things are only dots"),
    };
    let more = match paper {
        Some(Paper::A3) | None => "They stand too close together.",
        Some(_) => "They stand too close together for this paper. A3 has room for more.",
    };
    Some(format!("On {}, {what}. {more}", names::short(floor, 60)))
}

/// One floor as a picture: its name over it, and what explains it under it.
fn picture(document: &Document, options: &FloorOptions) -> Option<(Drawing, Vec<String>)> {
    let (own, options) = seen(document, options);
    let options = &*options;
    let plan = *wanted(&own, options, false).first()?;
    let made = best(&own, plan, options, SIDES.map(Room::Side))?;
    let name = title(&own, plan, options);
    let Made { mut drawing, lost } = made;
    let head = 46.;
    let Rect { width, height, .. } = drawing.view;
    let date = Text::new(width, -head + 20., 11., names::short(&options.date, 10)).font(Font::Mono);
    let date = date.colour(MUTED).anchor(Anchor::End);
    let room = width - date.width() - 24.;
    drawing.text(Text::new(0., -head + 20., 20., names::short(&name, 200)).font(Font::SansSemi).fit(room));
    drawing.text(date);
    drawing.view = Rect {
        x: -PADDING,
        y: -head - PADDING,
        width: width + 2. * PADDING,
        height: height + head + 2. * PADDING,
    };
    drawing.title = name.clone();
    if options.names {
        logo::sign(&mut drawing, document);
    }
    let mut notes: Vec<String> =
        say_left_out(&left_out(&own, options, false)).filter(|_| options.names).into_iter().collect();
    notes.extend(say_lost(&name, lost, None));
    Some((drawing, notes))
}

/// One floor as one drawing.
pub fn draw(document: &Document, options: &FloorOptions) -> Drawing {
    picture(document, options).map(|(drawing, _)| drawing).unwrap_or_default()
}

/// The page of one floor, how large the names on it print, and what there was no room for.
fn page(document: &Document, plan: &FloorPlan, options: &FloorOptions, head: &Head) -> Option<OnPage> {
    let sides = [true, false].map(|landscape| Page { paper: options.paper, landscape });
    let within = |page: Page, k: f64| Room::Within(page.body().width / k, page.body().height / k);
    let on = Sheet::new(document, &plan.id)?;
    let (all, kinds) = (plans::bounds(document, plan), kinds(document, &on).len());
    // Whichever way round it is larger.
    let size = |page: Page| measures(all, kinds, has_picture(plan, options), within(page, POINTS[0])).1;
    let page = if size(sides[1]) > size(sides[0]) * 1.02 { sides[1] } else { sides[0] };
    let made = best(document, plan, options, POINTS.map(|k| within(page, k)))?;
    let title = title(document, plan, options);
    let (body, view) = (page.body(), made.drawing.view);
    let k = (body.width / view.width).min(body.height / view.height);
    let mut drawing = sheet::blank(page);
    sheet::heading(&mut drawing, &title, head);
    drawing.symbols = made.drawing.symbols;
    drawing.push(Item::placed(Affine::place(body.x, body.y, k), None, made.drawing.items));
    let note = say_lost(&title, made.lost, Some(options.paper));
    Some((drawing, PageInfo { title, points: Some(k * font(Words::Thing).1) }, note))
}

type OnPage = (Drawing, PageInfo, Option<String>);

fn head_of(document: &Document, options: &FloorOptions) -> Head {
    if options.names { Head::of(document) } else { Head::default() }
}

fn stamp(options: &FloorOptions) -> Stamp {
    let author = if options.names { options.author.clone() } else { String::new() };
    Stamp { date: options.date.clone(), author }
}

fn pages(document: &Document, options: &FloorOptions) -> (Vec<Drawing>, Vec<String>) {
    let (own, options) = seen(document, options);
    let options = &*options;
    let head = head_of(document, options);
    let mut notes: Vec<String> =
        say_left_out(&left_out(&own, options, true)).filter(|_| options.names).into_iter().collect();
    let mut out = Vec::new();
    for plan in wanted(&own, options, true) {
        let Some((drawing, _, note)) = page(&own, plan, options, &head) else { continue };
        out.push(drawing);
        notes.extend(note);
    }
    sheet::number(&mut out, &stamp(options), &head, 0);
    (out, notes)
}

fn named(document: &Document, options: &FloorOptions, paper: bool) -> String {
    stem(document, &wanted(document, options, paper), options)
}

pub fn svg(document: &Document, options: &FloorOptions) -> Result<Export, ExportError> {
    let (drawing, notes) = picture(document, options).ok_or(ExportError::Drawing)?;
    Ok(Export {
        file_name: names::file_name(&named(document, options, false), "svg"),
        media_type: "image/svg+xml",
        bytes: svg::write(&drawing, Fonts::Embedded).into_bytes(),
        notes,
    })
}

/// One floor as a PNG, `scale` pixels to a unit of the drawing.
pub fn png(document: &Document, options: &FloorOptions, scale: f64) -> Result<Export, ExportError> {
    let (drawing, mut notes) = picture(document, options).ok_or(ExportError::Drawing)?;
    let (bytes, plan) = raster::png(&drawing, scale)?;
    notes.extend(plan.note(scale));
    Ok(Export {
        file_name: names::file_name(&named(document, options, false), "png"),
        media_type: "image/png",
        bytes,
        notes,
    })
}

/// A page for each floor.
pub fn pdf(document: &Document, options: &FloorOptions) -> Export {
    let title = named(document, options, true);
    let (pages, notes) = pages(document, options);
    Export {
        file_name: names::file_name(&title, "pdf"),
        media_type: "application/pdf",
        bytes: pdf::write(&pages, &pdf::Meta { title: &title, true_size: false }),
        notes,
    }
}

/// One page of the PDF before it is made.
pub struct Preview {
    pub png: Vec<u8>,
    /// Width to height.
    pub ratio: f64,
    /// Every page. How large names print is only known of the one that is shown.
    pub pages: Vec<PageInfo>,
    pub at: usize,
    pub notes: Vec<String>,
}

/// The floors that a file would have in it, for `paper` or as one picture.
pub fn inside(document: &Document, options: &FloorOptions, paper: bool) -> Vec<Id> {
    wanted(document, options, paper).into_iter().map(|p| p.id.clone()).collect()
}

/// A page of the PDF with `pixels` along its longer side.
pub fn preview(
    document: &Document,
    options: &FloorOptions,
    at: usize,
    pixels: f64,
) -> Result<Preview, ExportError> {
    let (own, options) = seen(document, options);
    let options = &*options;
    let head = head_of(document, options);
    let floors = wanted(&own, options, true);
    let at = at.min(floors.len().saturating_sub(1));
    let plan = floors.get(at).ok_or(ExportError::Drawing)?;
    let (drawing, info, note) = page(&own, plan, options, &head).ok_or(ExportError::Drawing)?;
    let mut infos: Vec<PageInfo> =
        floors.iter().map(|p| PageInfo { title: title(&own, p, options), points: None }).collect();
    infos[at] = info;
    // As many as there will be, so that its number is right.
    let mut all = vec![sheet::blank(Page::default()); floors.len()];
    all[at] = drawing;
    sheet::number(&mut all, &stamp(options), &head, 0);
    let page = all.swap_remove(at);
    let (width, height) = (page.view.width, page.view.height);
    let (png, _) = raster::png(&page, pixels / width.max(height).max(1.))?;
    Ok(Preview { png, ratio: width / height, pages: infos, at, notes: note.into_iter().collect() })
}

#[cfg(test)]
mod tests {
    use nexmap_ground::samples;

    use super::*;

    fn words(drawing: &Drawing) -> Vec<String> {
        let mut all = Vec::new();
        drawing.each_text(&mut |text| all.push(text.text.clone()));
        all
    }

    fn has(all: &[String], text: &str) -> bool {
        all.iter().any(|t| t == text)
    }

    /// The office with a second floor that has nothing on it.
    fn two() -> Document {
        let mut doc = samples::office();
        plans::add(&mut doc, Some(&"upper".into()), plans::Start::Sized { width: 10., height: 6. }).unwrap();
        doc
    }

    #[test]
    fn a_floor_says_what_it_is_how_large_and_what_is_on_it() {
        let doc = samples::office();
        let options = FloorOptions { date: "2026-03-14".into(), ..Default::default() };
        let (drawing, notes) = picture(&doc, &options).unwrap();
        let all = words(&drawing);
        for text in ["Ground floor (Harbour, North wing)", "2026-03-14", "Reception", "Printer", "0", "N"] {
            assert!(has(&all, text), "{text}: {all:?}");
        }
        assert!(all.iter().any(|t| t == "2 m"), "{all:?}");
        // Each kind once, with how many there are.
        assert_eq!(all.iter().filter(|t| *t == "AP").count(), 1, "{all:?}");
        assert!(notes.is_empty(), "{notes:?}");
        // Nothing stands outside the drawing.
        let v = drawing.view;
        for item in &drawing.items {
            let b = item.bounds().unwrap();
            assert!(b.x >= v.x && b.y >= v.y, "{b:?} in {v:?}");
            assert!(b.x + b.width <= v.x + v.width && b.y + b.height <= v.y + v.height, "{b:?} in {v:?}");
        }
        let feet = picture(&doc, &FloorOptions { unit: LengthUnit::Feet, ..options }).unwrap().0;
        assert!(words(&feet).iter().any(|t| t.ends_with(" ft")));
    }

    /// A plan often says what scale it has, and that holds for its own paper only.
    #[test]
    fn a_plan_that_may_name_a_scale_is_measured_with_the_bar() {
        let doc = samples::drawn();
        let said = |options: &FloorOptions| {
            let drawing = draw(&doc, options);
            let v = drawing.view;
            let low = drawing.items.iter().filter_map(Item::bounds).map(|b| b.y + b.height);
            assert!(low.fold(0., f64::max) <= v.y + v.height, "all of it is on the paper");
            let all = words(&drawing);
            assert!(!all.iter().any(|t| t.contains("1:")), "no scale of our own: {all:?}");
            FOREIGN.iter().all(|line| has(&all, line))
        };
        assert!(said(&FloorOptions::default()));
        assert!(!said(&FloorOptions { picture: false, ..Default::default() }));
    }

    #[test]
    fn a_floor_without_a_scale_says_so() {
        let mut doc = samples::office();
        plans::clear_scale(&mut doc, &"plan".into()).unwrap();
        let all = words(&draw(&doc, &FloorOptions::default()));
        assert!(has(&all, "Not to scale") && !all.iter().any(|t| t.contains("m\u{b2}")), "{all:?}");
    }

    #[test]
    fn paper_has_a_page_for_each_floor_and_a_picture_has_one() {
        let doc = two();
        let options = FloorOptions::default();
        assert!(left_out(&doc, &options, true).is_empty());
        assert_eq!(left_out(&doc, &options, false), ["First floor"]);
        let (made, notes) = pages(&doc, &options);
        assert_eq!((made.len(), notes.len()), (2, 0));
        assert_eq!(pdf(&doc, &options).file_name, "Harbour office floor plans.pdf");
        let one = FloorOptions { floor: Some("plan".into()), ..options.clone() };
        let made = pdf(&doc, &one);
        assert_eq!(made.file_name, "Harbour office Ground floor.pdf");
        assert_eq!(made.notes, ["One floor is not in it: First floor."]);
        let made = png(&doc, &options, 1.).unwrap();
        assert_eq!(made.notes, ["One floor is not in it: First floor."]);
        assert!(made.bytes.starts_with(b"\x89PNG"));
        // One that is gone in the meantime is as if none had been chosen.
        let gone = FloorOptions { floor: Some("gone".into()), ..options };
        assert_eq!(pages(&doc, &gone).0.len(), 2);
    }

    #[test]
    fn a_page_is_shown_as_it_will_be() {
        let doc = two();
        let shown = preview(&doc, &FloorOptions::default(), 1, 400.).unwrap();
        let titles: Vec<&str> = shown.pages.iter().map(|p| p.title.as_str()).collect();
        assert_eq!(titles, ["Ground floor (Harbour, North wing)", "First floor (Harbour, North wing)"]);
        assert_eq!(shown.at, 1);
        assert!(shown.pages[1].points.is_some_and(|p| p > 5.) && !shown.pages[1].is_too_small());
        assert_eq!(preview(&doc, &FloorOptions::default(), 9, 400.).unwrap().at, 1);
        assert!(preview(&Document::new("Empty"), &FloorOptions::default(), 0, 400.).is_err());
    }

    #[test]
    fn without_names_nothing_says_whose_it_is() {
        let doc = two();
        let options = FloorOptions { names: false, author: "Robin".into(), ..Default::default() };
        let (all, _) = pages(&doc, &options);
        let (one, _) = picture(&doc, &options).unwrap();
        let said: Vec<String> =
            all.iter().chain([&one]).flat_map(|d| words(d).into_iter().chain([d.title.clone()])).collect();
        for secret in
            ["Harbour", "Reception", "Switch 1", "Rack 1", "Front desk", "Main door", "Robin", "wing"]
        {
            assert!(!said.iter().any(|t| t.contains(secret)), "{secret}: {said:?}");
        }
        assert!(!said.iter().any(|t| t.contains("without a name")), "{said:?}");
        assert!(has(&said, "Floor plan 1") && has(&said, "Printer"), "{said:?}");
        assert_eq!(pdf(&doc, &options).file_name, "Floor plans.pdf");
        assert!(svg(&doc, &options).unwrap().notes.is_empty());
    }

    #[test]
    fn the_picture_lies_under_it_and_ends_with_the_sheet() {
        let mut doc = samples::drawn();
        plans::set_strength(&mut doc, &"plan".into(), 0.4).unwrap();
        let find = |options: &FloorOptions| {
            draw(&doc, options).items.into_iter().find_map(|i| match i {
                Item::Group(g) if g.clip.is_some() => Some(g),
                _ => None,
            })
        };
        let group = find(&FloorOptions::default()).unwrap();
        let [Item::Image { at, opacity, .. }] = group.items.as_slice() else { panic!("{group:?}") };
        let clip = group.clip.unwrap();
        assert!((at.0[0] - clip.width).abs() < 1e-6 && (at.0[3] - clip.height).abs() < 1e-6, "{at:?}");
        assert!((opacity - 0.4).abs() < 1e-9);
        assert!(find(&FloorOptions { picture: false, ..Default::default() }).is_none());
        let made = String::from_utf8(svg(&doc, &FloorOptions::default()).unwrap().bytes).unwrap();
        assert!(made.contains("data:image/svg+xml"));
        assert!(pdf(&doc, &FloorOptions::default()).bytes.windows(14).any(|w| w == b"/Subtype /Imag"));
    }

    #[test]
    fn a_crowded_floor_is_made_larger_and_says_what_has_no_room() {
        let mut doc = samples::office();
        let layer = doc.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();
        for i in 0..900 {
            let id = format!("sensor-{i}");
            let kind = nexmap_model::DeviceType::Sensor;
            let device = Device::new(kind, 0., 0., layer.clone());
            doc.devices.insert(Device { id: id.as_str().into(), name: format!("Sensor {i}"), ..device });
            let at = pt(80. + f64::from(i % 60) * 30., 80. + f64::from(i / 60) * 70.);
            let spot = nexmap_model::Spot::new("plan".into(), SpotThing::device(id.as_str().into()), at);
            doc.spots.insert(spot);
        }
        let made = pdf(&doc, &FloorOptions::default());
        assert!(made.notes[0].contains("close together") && made.notes[0].contains("A3"), "{:?}", made.notes);
        let all = words(&draw(&doc, &FloorOptions::default()));
        assert!(has(&all, "901"), "all of them are counted, however small they are drawn");
    }

    #[test]
    fn a_bar_is_a_round_length_and_never_too_long() {
        for metres in [0.0004, 0.01, 0.026, 0.3, 7.] {
            for scale in [0.02, 0.6, 1., 3.3] {
                let plan = FloorPlan { metres_per_unit: Some(metres), ..FloorPlan::new(None, 2000., 1300.) };
                for unit in [LengthUnit::Metres, LengthUnit::Feet] {
                    let (long, words) = bar(&plan, scale, unit).unwrap();
                    assert!((50. ..=130.1).contains(&long), "{long} {words}");
                    assert!(words.trim_end_matches([' ', 'm', 'f', 't']).len() <= 7, "{words}");
                }
            }
        }
    }
}
