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
    ink::Ink,
    lay::{self, Crowd, Drawn, Front, Laid, Words},
    placing, plans,
    sheet::Sheet,
    units,
};
use nexmap_model::{Device, Document, FloorPlan, Id, Point, Rect, SpotKind, SpotThing};
use nexmap_plan::nameless::Nameless;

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
    /// The scale on paper, such as 100 for 1:100. `None` is as large as the paper has room for, and
    /// so is one that a floor is too large for.
    pub ratio: Option<u32>,
    /// Floors that go without a page when all of them are taken, as nothing that is wanted stands
    /// there. At least one always has its page.
    pub skip: Vec<Id>,
    /// Floors whose picture may be a photo, see [`plans::may_be_photo`]. It is asked of the design
    /// itself: what is cut for a file is a drawing of the picture, and no longer tells.
    pub photos: Vec<Id>,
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
            ratio: None,
            skip: Vec::new(),
            photos: Vec::new(),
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
/// The same where the picture may be a photo, as the screen says it when somebody measures.
const PHOTO: [&str; 2] = [
    "If the plan is a photo taken at a slant, lengths by this bar",
    "are off. A scale written on it is for its own paper.",
];
/// Said there while nobody has lined up a new picture.
const UNSURE: [&str; 2] = ["The plan is not lined up with the rooms yet,", "so lengths in it are not true."];
/// The part of the foot that says how large everything is.
const RULER: f64 = 320.;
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
    /// How many of them are still to come.
    planned: usize,
}

impl Kind {
    /// "6", "6, planned" or "6, 2 planned"
    fn how_many(&self) -> String {
        match self.planned {
            0 => self.count.to_string(),
            n if n == self.count => format!("{n}, planned"),
            n => format!("{}, {n} planned", self.count),
        }
    }
}

fn look(device: &Device) -> Look {
    let art = Art::from_slug(device.device_type.as_str()).unwrap_or(Art::Generic);
    Look::named(art, device.drawn_look())
}

/// Every kind of thing that stands on a floor, the most frequent first.
fn kinds(document: &Document, sheet: &Sheet) -> Vec<Kind> {
    let mut all: BTreeMap<String, Kind> = BTreeMap::new();
    let to_come = |d: &Device| d.status == Some(nexmap_model::Lifecycle::Planned);
    for spot in &sheet.spots {
        let (label, look, planned) = match spot.what.kind {
            SpotKind::Device => {
                let Some(device) = document.devices.get(spot.what.id.as_str()) else { continue };
                (names::short(placing::kind_of(device), 40), Some(look(device)), to_come(device))
            }
            // A rack has no status of its own, so it goes by what is in it.
            SpotKind::Rack => {
                let mut gear = document.devices.iter().filter(|d| d.rack_id.as_ref() == Some(&spot.what.id));
                let planned = gear.next().is_some_and(|first| to_come(first) && gear.all(to_come));
                ("Rack".to_owned(), None, planned)
            }
            SpotKind::Other(_) => continue,
        };
        let own = all.entry(label.clone()).or_insert(Kind { label, look, count: 0, planned: 0 });
        own.count += 1;
        own.planned += usize::from(planned);
    }
    let mut all: Vec<Kind> = all.into_values().collect();
    all.sort_by_key(|k| std::cmp::Reverse(k.count));
    all
}

/// What there was no room for at a size.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Lost {
    /// Things that stand there without their name, by that.
    unnamed: Vec<String>,
    /// Things and rooms of whose name only the beginning is there.
    cut: Vec<String>,
    /// Rooms without theirs.
    rooms: Vec<String>,
    /// How many things are drawn as a dot, or only counted.
    small: usize,
    /// The scale that was asked for, where the floor is too large for it.
    ratio: Option<u32>,
}

impl Lost {
    fn how_much(&self) -> (usize, usize, usize) {
        (self.unnamed.len(), self.rooms.len() + self.cut.len(), self.small)
    }

    /// All that `laid` could not say of what is on the sheet.
    fn of(document: &Document, sheet: &Sheet, laid: &Laid) -> Self {
        let own = |i: usize| placing::name(document, &sheet.spots[i].what);
        let mut lost = Self::default();
        let mut named = vec![false; sheet.spots.len()];
        for name in &laid.names {
            named[name.of] = true;
            name.with.iter().for_each(|i| named[*i] = true);
            if name.with.is_empty() && !name.is_whole(&own(name.of)) {
                lost.cut.push(own(name.of));
            }
        }
        lost.unnamed = (0..named.len()).filter(|i| !named[*i]).map(own).collect();
        let mut said: Vec<Option<&lay::Name>> = vec![None; sheet.rooms.len()];
        laid.rooms.iter().for_each(|n| said[n.of] = Some(n));
        for (room, said) in sheet.rooms.iter().zip(said) {
            let place = room.outline.location_id.as_ref().and_then(|id| document.locations.get(id.as_str()));
            let Some(name) = place.map(|l| l.name.trim()).filter(|n| !n.is_empty()) else { continue };
            match said {
                None => lost.rooms.push(name.to_owned()),
                // "Room 1.01" may be "1.01" where all of them begin alike.
                Some(n) if n.text.ends_with('\u{2026}') => lost.cut.push(name.to_owned()),
                Some(_) => {}
            }
        }
        lost.small = laid.things.iter().filter(|d| matches!(d, Drawn::Dot | Drawn::Counted)).count();
        lost
    }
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
        let mut wide = 0f64;
        for (n, line) in text.lines().enumerate() {
            let y = y + lay::LINE * n as f64 + words.height() / 2. + size * 0.36;
            let text = Text::new(x, y, size, line).font(font).colour(colour);
            wide = wide.max(text.width());
            self.text(text);
        }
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
                let device = self.document.devices.get(what.id.as_str());
                let device = device.filter(|_| what.kind == SpotKind::Device).zip(turn);
                let front = device.and_then(|(device, turn)| lay::front_of(device, turn, drawn));
                if let Some((front, turn)) = front.zip(turn) {
                    self.front(front, turn, at);
                }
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
        for (a, b) in laid.names.iter().filter_map(|n| n.line) {
            let to = |p: Point| pt(self.zero.0 + p.x, self.zero.1 + p.y);
            self.items.push(Item::line(&[to(a), to(b)], Paint::line(mix(WHITE, INK, 0.5), 0.8)));
        }
        for name in &laid.names {
            let plate = self.pictured || name.over;
            self.words(Words::Thing, &name.text, name.area, mix(WHITE, INK, 0.86), plate);
        }
    }

    /// How large everything is, and where north is.
    fn ruler(&mut self, x: f64, y: f64) {
        let small = |x: f64, text: String| Text::new(x, y + 25., 10.5, text).font(Font::Mono).colour(MUTED);
        let mut end = x;
        let unsure = self.pictured && plans::is_unsure(self.plan);
        match bar(self.plan, self.scale, self.options.unit) {
            None => {
                self.text(small(x, "Not to scale".into()));
                for (n, words) in UNSURE.into_iter().enumerate().filter(|_| unsure) {
                    let y = y + 40. + 12. * n as f64;
                    self.text(Text::new(x, y, 9.5, words.to_owned()).colour(MUTED));
                }
            }
            Some(Bar { long, parts, words }) => {
                let own = self.options.ratio.map(|r| {
                    format!(
                        "{} on {}, printed at 100 %.",
                        say_ratio(r, self.options.unit),
                        self.options.paper.name()
                    )
                });
                // A plan often names its scale, which only holds on paper of its own size.
                let foreign = match unsure {
                    true => UNSURE,
                    false if self.options.photos.contains(&self.plan.id) => PHOTO,
                    false => FOREIGN,
                };
                let foreign = if self.pictured { foreign.map(str::to_owned).to_vec() } else { Vec::new() };
                // On a photo, what is measured may be wrong, and that is no small print.
                let warns = foreign.first().is_some_and(|f| f == PHOTO[0]);
                for (n, words) in own.into_iter().chain(foreign).enumerate() {
                    let y = y + 40. + 12. * n as f64;
                    let colour = if warns { INK } else { MUTED };
                    self.text(Text::new(x, y, 9.5, words).colour(colour));
                }
                let ink = mix(WHITE, INK, 0.8);
                let part = long / f64::from(parts);
                for n in (0..parts).step_by(2) {
                    let x = x + part * f64::from(n);
                    self.items.push(Item::rect(x, y + 6., part, 5., 0., Paint::fill(ink)));
                }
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
            line(x, y, &kind.label, &kind.how_many()).into_iter().for_each(|t| self.text(t));
        }
        if small > 0 {
            let (x, y) = place(kinds.len());
            self.items.push(Item::dot(pt(x + 11., y + 11.), 3.5, Paint::fill(mix(WHITE, INK, 0.6))));
            line(x, y, "Too close to draw", &small.to_string()).into_iter().for_each(|t| self.text(t));
        }
    }
}

/// What is measured with.
struct Bar {
    long: f64,
    /// Light and dark in turn, each a round length too.
    parts: u32,
    words: String,
}

/// How long the bar is, and what that is in the units people use.
fn bar(plan: &FloorPlan, scale: f64, unit: LengthUnit) -> Option<Bar> {
    const MOST: f64 = 225.;
    let metres = plan.metres_per_unit.filter(|m| *m > 0.)?;
    let one = if unit == LengthUnit::Feet { 0.3048 } else { 1. } / metres * scale;
    let most = MOST / one;
    let ten = 10f64.powf(most.log10().floor());
    let long = [(5., 5), (4., 4), (3., 3), (2., 2), (1., 2)].map(|(n, parts)| (n * ten, parts));
    let (long, parts) = long.into_iter().find(|(n, _)| *n <= most * (1. + 1e-9))?;
    let wide = long * one;
    let suffix = if unit == LengthUnit::Feet { "ft" } else { "m" };
    // Two or five of a tenth, without the dust of counting in twos.
    let long = (long * 1e6).round() / 1e6;
    let words = format!("{long} {suffix}");
    (wide.is_finite() && wide > 1. && long > 0.).then_some(Bar { long: wide, parts, words })
}

/// Scales that drawings have. The second are those of plans in feet, by how many inches or parts
/// of one stand for how many feet.
const RATIOS: [u32; 16] = [10, 20, 25, 50, 75, 100, 125, 150, 200, 250, 300, 400, 500, 1000, 2000, 5000];
const IN_FEET: [(u32, &str); 11] = [
    (12, "1 in = 1 ft"),
    (24, "1/2 in = 1 ft"),
    (48, "1/4 in = 1 ft"),
    (96, "1/8 in = 1 ft"),
    (120, "1 in = 10 ft"),
    (192, "1/16 in = 1 ft"),
    (240, "1 in = 20 ft"),
    (480, "1 in = 40 ft"),
    (600, "1 in = 50 ft"),
    (1200, "1 in = 100 ft"),
    (2400, "1 in = 200 ft"),
];

/// "1:100", and for people who count in feet "1:48 (1/4 in = 1 ft)".
pub fn say_ratio(ratio: u32, unit: LengthUnit) -> String {
    match IN_FEET.iter().find(|(r, _)| *r == ratio && unit == LengthUnit::Feet) {
        Some((_, words)) => format!("1:{ratio} ({words})"),
        None => format!("1:{ratio}"),
    }
}

/// How large a unit of the drawing is in a floor drawn to a scale, with `k` points to one.
fn exactly(plan: &FloorPlan, ratio: u32, k: f64) -> Option<f64> {
    let metres = plan.metres_per_unit.filter(|m| *m > 0.)?;
    Some(metres / f64::from(ratio.max(1)) / 0.0254 * 72. / k)
}

/// Which way round the paper is on which a floor fits at a scale, and how large the names can be.
fn exact_page(
    all: Rect,
    kinds: usize,
    plan: &FloorPlan,
    options: &FloorOptions,
    ratio: u32,
) -> Option<(Page, f64)> {
    let fits = |page: Page, k: f64| {
        let (w, h) = (page.body().width / k, page.body().height / k);
        let foot = foot(w, kinds, least(has_picture(plan, options), true));
        exactly(plan, ratio, k)
            .is_some_and(|scale| all.width * scale <= w && all.height * scale <= h - foot - GAP)
    };
    let sides = [true, false].map(|landscape| Page { paper: options.paper, landscape });
    // Wide floors on wide paper, where both have room.
    let sides = if all.width >= all.height { sides } else { [sides[1], sides[0]] };
    POINTS.into_iter().flat_map(|k| sides.map(|page| (page, k))).find(|(page, k)| fits(*page, *k))
}

/// The round scales at which every floor of a PDF fits its paper, the largest first. Floors that
/// nobody has given a scale do not count.
pub fn ratios(document: &Document, options: &FloorOptions) -> Vec<u32> {
    let all: Vec<u32> =
        if options.unit == LengthUnit::Feet { IN_FEET.map(|r| r.0).to_vec() } else { RATIOS.to_vec() };
    fitting(document, options, all).into_iter().take(4).collect()
}

/// Whether every floor of a PDF fits its paper at this scale, also where it is not one of the first
/// that are offered.
pub fn has_room(document: &Document, options: &FloorOptions, ratio: u32) -> bool {
    !fitting(document, options, vec![ratio]).is_empty()
}

fn fitting(document: &Document, options: &FloorOptions, all: Vec<u32>) -> Vec<u32> {
    let floors: Vec<(&FloorPlan, Rect, usize)> = wanted(document, options, true)
        .into_iter()
        .filter(|p| p.metres_per_unit.is_some_and(|m| m > 0.))
        .filter_map(|p| {
            Some((p, plans::bounds(document, p), kinds(document, &Sheet::new(document, &p.id)?).len()))
        })
        .collect();
    if floors.is_empty() {
        return Vec::new();
    }
    let fits = |ratio: &u32| {
        floors.iter().all(|(plan, all, kinds)| exact_page(*all, *kinds, plan, options, *ratio).is_some())
    };
    all.into_iter().filter(fits).collect()
}

/// How large a floor may come out.
#[derive(Clone, Copy)]
enum Room {
    /// Its longer side, and as much under it as it takes.
    Side(f64),
    /// All of it in so much.
    Within(f64, f64),
    /// So wide with what is under it, and a unit of the floor exactly so large.
    Exact(f64, f64),
}

/// The copy without names that every other drawing is made from, and the floor that is wanted in it.
/// "Switch 3" would look like the real name of a thing, so here each has none and says its kind.
fn nameless(document: &Document, options: &FloorOptions) -> (Document, FloorOptions) {
    let bare = Nameless::with_floors(document);
    let floor = options.floor.as_ref().and_then(|id| bare.id(id));
    let own = |ids: &[Id]| ids.iter().filter_map(|id| bare.id(id)).collect();
    let (skip, photos) = (own(&options.skip), own(&options.photos));
    let options = FloorOptions { floor, skip, photos, author: String::new(), ..options.clone() };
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
fn least(pictured: bool, exact: bool) -> f64 {
    let lines = if pictured { 2. } else { 0. } + if exact { 1. } else { 0. };
    34. + if lines > 0. { 12. * lines - 2. } else { 0. }
}

/// The same with the legend, where one more line may be needed for what is only a dot.
fn foot(wide: f64, kinds: usize, least: f64) -> f64 {
    ((kinds + 1).div_ceil(columns(wide)) as f64 * ROW).max(least)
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
    match room {
        Room::Side(side) => {
            let scale = side / pw.max(ph);
            ((pw * scale).max(LEAST), scale)
        }
        Room::Within(w, h) => {
            let foot = foot(w, kinds, least(pictured, false));
            (w, (w / pw).min((h - foot - GAP).max(40.) / ph))
        }
        Room::Exact(w, scale) => (w, scale),
    }
}

fn draw_in(
    document: &Document,
    plan: &FloorPlan,
    options: &FloorOptions,
    crowd: &Crowd,
    ink: Option<&Ink>,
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
    let printed = ink.zip(plan.picture.as_ref());
    let is_printed = |area| printed.is_some_and(|(ink, lies)| ink.is_on(lies, area));
    let laid = lay::lay(
        document,
        &sheet,
        crowd,
        &lay::View {
            scale,
            chosen: &chosen,
            extent: &extent,
            measure: &measure,
            is_printed: &is_printed,
            paper: true,
        },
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
    let lost = Lost::of(document, &sheet, &laid);
    let small = lost.small;
    let under = all.height * scale + GAP;
    pen.ruler(0., under);
    let columns = columns(wide);
    pen.legend(&kinds, small, if wide > RULER + COLUMN { RULER } else { 0. }, under, columns);
    let rows = (kinds.len() + usize::from(small > 0)).div_ceil(columns) as f64;
    let high = under + (rows * ROW).max(least(has_picture(plan, options), options.ratio.is_some()));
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

/// The first of some sizes at which all of it can be read, or else the one that says most.
fn best(
    document: &Document,
    plan: &FloorPlan,
    options: &FloorOptions,
    rooms: impl IntoIterator<Item = Room>,
) -> Option<Made> {
    let crowd = Crowd::new(document, &Sheet::new(document, &plan.id)?);
    let lies = plan.picture.as_ref().filter(|_| options.picture);
    let ink = lies.and_then(|lies| {
        pictures::ink(&document.picture_or_drawing(&lies.picture_id)?, lies.turn.unwrap_or(0.))
    });
    let mut best: Option<Made> = None;
    for room in rooms {
        let made = draw_in(document, plan, options, &crowd, ink.as_deref(), room)?;
        let lost = made.lost.how_much();
        if lost == (0, 0, 0) {
            return Some(made);
        }
        // Of two that say as much, the one with larger names.
        if best.as_ref().is_none_or(|b| lost < b.lost.how_much()) {
            best = Some(made);
        }
    }
    best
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
        None if paper => {
            let some = all.iter().any(|p| !options.skip.contains(&p.id));
            all.into_iter().filter(|p| !some || !options.skip.contains(&p.id)).collect()
        }
        None => all.into_iter().take(1).collect(),
    }
}

/// The names of the floors that are not in the file.
pub fn left_out(document: &Document, options: &FloorOptions, paper: bool) -> Vec<String> {
    let inside: Vec<&Id> = wanted(document, options, paper).into_iter().map(|p| &p.id).collect();
    let one = options.floor.as_ref().is_some_and(|id| document.floor_plans.contains(id.as_str()));
    // Those that go without a page are told of by themselves.
    let empty = |id: &Id| paper && !one && options.skip.contains(id);
    let rest = plans::in_order(document).into_iter().filter(|p| !inside.contains(&&p.id) && !empty(&p.id));
    rest.map(|p| plans::told_apart(document, p)).collect()
}

/// "2 floors have none of these and are left out: Floor 1, Floor 2."
pub fn say_skipped(document: &Document, options: &FloorOptions) -> Option<String> {
    let inside = inside(document, options, true);
    let one = options.floor.as_ref().is_some_and(|id| document.floor_plans.contains(id.as_str()));
    let gone = plans::in_order(document)
        .into_iter()
        .filter(|p| !one && options.skip.contains(&p.id) && !inside.contains(&p.id));
    let gone: Vec<String> = gone.map(|p| names::short(&plans::told_apart(document, p), 60)).collect();
    match gone.len() {
        0 => None,
        1 => Some(format!("One floor has none of these and is left out: {}.", gone[0])),
        n => Some(format!("{n} floors have none of these and are left out: {}.", names::few(&gone, 4))),
    }
}

/// Said beside the file, as it is on the paper.
fn say_unsure(plan: &FloorPlan, title: &str, options: &FloorOptions) -> Option<String> {
    (has_picture(plan, options) && plans::is_unsure(plan)).then(|| {
        format!("On {title}, the plan is not lined up with the rooms yet, so lengths in it are not true.")
    })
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
pub fn title(document: &Document, plan: &FloorPlan, options: &FloorOptions) -> String {
    if options.names {
        return plans::in_full(document, plan);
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

/// What to tell the person about names there was no room for: how many, and which.
fn say_lost(floor: &str, lost: &Lost, options: &FloorOptions, paper: bool) -> Vec<String> {
    const MOST: usize = 24;
    let on = names::short(floor, 60);
    let mut out = Vec::new();
    // Without names there are none to tell of.
    let which = |all: &[String]| {
        let all: Vec<String> = all.iter().map(|n| names::short(n, 60)).collect();
        if options.names { format!(": {}", names::few(&all, MOST)) } else { String::new() }
    };
    let larger = match options.paper {
        _ if !paper => "",
        Paper::A3 => "",
        _ => " A3 has room for more.",
    };
    if let Some(ratio) = lost.ratio {
        let words = say_ratio(ratio, options.unit);
        let paper = options.paper.name();
        out.push(format!("{on} is too large for {words} on {paper}, so it is as large as it fits."));
    }
    if !lost.unnamed.is_empty() {
        let n = lost.unnamed.len();
        let what = names::plural_as(n, "thing has no name", "things have no name");
        let what = if paper { format!("{what} on this paper") } else { what };
        out.push(format!("On {on}, {what}{}. Nothing near was free for it.{larger}", which(&lost.unnamed)));
    }
    if !lost.rooms.is_empty() {
        let what = names::plural_as(lost.rooms.len(), "room has no name", "rooms have no name");
        out.push(format!("On {on}, {what} for want of room{}.{larger}", which(&lost.rooms)));
    }
    if !lost.cut.is_empty() {
        let what = names::plural_as(lost.cut.len(), "name is cut short", "names are cut short");
        out.push(format!("On {on}, {what}{}.{larger}", which(&lost.cut)));
    }
    out
}

/// One floor as a picture: its name over it, and what explains it under it.
fn picture(document: &Document, options: &FloorOptions) -> Option<(Drawing, Vec<String>)> {
    let (own, options) = seen(document, options);
    // A picture has no size on paper.
    let options = &FloorOptions { ratio: None, ..options.into_owned() };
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
    notes.extend(say_unsure(plan, &name, options));
    notes.extend(say_lost(&name, &lost, options, false));
    Some((drawing, notes))
}

/// One floor as one drawing.
pub fn draw(document: &Document, options: &FloorOptions) -> Drawing {
    picture(document, options).map(|(drawing, _)| drawing).unwrap_or_default()
}

/// The page of one floor, how large the names on it print, and what there was no room for.
fn page(document: &Document, plan: &FloorPlan, options: &FloorOptions, head: &Head) -> Option<OnPage> {
    let on = Sheet::new(document, &plan.id)?;
    let (all, kinds) = (plans::bounds(document, plan), kinds(document, &on).len());
    let scaled = plan.metres_per_unit.is_some_and(|m| m > 0.);
    let exact = options.ratio.filter(|_| scaled);
    let exact = exact.and_then(|ratio| Some((ratio, exact_page(all, kinds, plan, options, ratio)?)));
    let fitting = FloorOptions { ratio: None, ..options.clone() };
    let (page, mut made) = if let Some((ratio, (page, first))) = exact {
        let sizes = POINTS.into_iter().filter(|k| *k <= first);
        let room = |k: f64| Some(Room::Exact(page.body().width / k, exactly(plan, ratio, k)?));
        // Smaller words take less room under it too, so all that follow fit as well.
        (page, best(document, plan, options, sizes.filter_map(room))?)
    } else {
        let sides = [true, false].map(|landscape| Page { paper: options.paper, landscape });
        let within = |page: Page, k: f64| Room::Within(page.body().width / k, page.body().height / k);
        // Whichever way round it is larger.
        let size = |page: Page| measures(all, kinds, has_picture(plan, options), within(page, POINTS[0])).1;
        let page = if size(sides[1]) > size(sides[0]) * 1.02 { sides[1] } else { sides[0] };
        (page, best(document, plan, &fitting, POINTS.map(|k| within(page, k)))?)
    };
    made.lost.ratio = options.ratio.filter(|_| scaled && exact.is_none());
    let title = title(document, plan, options);
    let (body, view) = (page.body(), made.drawing.view);
    let k = (body.width / view.width).min(body.height / view.height);
    let mut drawing = sheet::blank(page);
    sheet::heading(&mut drawing, &title, head);
    drawing.symbols = made.drawing.symbols;
    drawing.push(Item::placed(Affine::place(body.x, body.y, k), None, made.drawing.items));
    let mut notes: Vec<String> = say_unsure(plan, &title, options).into_iter().collect();
    notes.extend(say_lost(&title, &made.lost, options, true));
    Some((drawing, PageInfo { title, points: Some(k * font(Words::Thing).1) }, notes))
}

type OnPage = (Drawing, PageInfo, Vec<String>);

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
    notes.extend(say_skipped(&own, options).filter(|_| options.names));
    let mut out = Vec::new();
    for plan in wanted(&own, options, true) {
        let Some((drawing, _, lost)) = page(&own, plan, options, &head) else { continue };
        out.push(drawing);
        notes.extend(lost);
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
        bytes: pdf::write(&pages, &pdf::Meta { title: &title, true_size: options.ratio.is_some() }),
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
    let (drawing, info, notes) = page(&own, plan, options, &head).ok_or(ExportError::Drawing)?;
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
    Ok(Preview { png, ratio: width / height, pages: infos, at, notes })
}

#[cfg(test)]
mod tests {
    use nexmap_ground::samples;
    use nexmap_model::DeviceType;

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
        assert!(all.iter().any(|t| t == "3 m"), "{all:?}");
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

    #[test]
    fn the_foot_says_what_is_planned() {
        let mut doc = samples::office();
        let all = |doc: &Document| words(&picture(doc, &FloorOptions::default()).unwrap().0);
        for id in ["desk-1", "printer", "switch"] {
            doc.devices.update(id, |d| d.status = Some(nexmap_model::Lifecycle::Planned));
        }
        let all = all(&doc);
        // One of three, the only one, and one of two racks by what is in it.
        for text in ["3, 1 planned", "1, planned", "2, 1 planned"] {
            assert!(has(&all, text), "{text}: {all:?}");
        }
    }

    /// A plan often says what scale it has, and that holds for its own paper only.
    /// Files keep a power strip and a transfer switch as a UPS, which they are not.
    #[test]
    fn a_power_strip_is_called_one_wherever_a_floor_names_it() {
        let mut doc = samples::office();
        let mut on_it = doc.spots.iter().filter(|s| s.what.kind == SpotKind::Device);
        let ids = [(); 3].map(|()| on_it.next().unwrap().what.id.clone());
        for (id, look) in ids.iter().zip([Some("strip"), Some("transfer"), None]) {
            doc.devices.update(id.as_str(), |d| {
                d.device_type = DeviceType::Ups;
                d.look = look.map(Into::into);
            });
        }
        let all = words(&picture(&doc, &FloorOptions::default()).unwrap().0);
        for text in ["Power strip", "Transfer switch", "UPS"] {
            assert!(has(&all, text), "{text}: {all:?}");
        }
        let doc = Document { spots: Default::default(), ..doc };
        let kinds: Vec<String> = placing::not_placed(&doc, None, None).into_iter().map(|w| w.kind).collect();
        assert!(has(&kinds, "Power strip") && has(&kinds, "Transfer switch"), "{kinds:?}");
    }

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
        // There is no bar to measure with while nobody has said how large the floor is.
        let mut doc = samples::drawn();
        plans::clear_scale(&mut doc, &"plan".into()).unwrap();
        let all = words(&draw(&doc, &FloorOptions::default()));
        assert!(has(&all, "Not to scale") && !all.iter().any(|t| t.contains("bar")), "{all:?}");
    }

    /// The bar is only as true as the picture, and a photo is seldom taken straight from the front.
    #[test]
    fn a_plan_that_may_be_a_photo_says_so_beside_the_bar() {
        let doc = samples::drawn();
        let room = fonts::width(Font::Sans, PHOTO[0], 9.5).max(fonts::width(Font::Sans, PHOTO[1], 9.5));
        assert!(room < RULER - 12., "{room} is beside the legend");
        for names in [true, false] {
            let options = FloorOptions { names, photos: vec!["plan".into()], ..Default::default() };
            let (paper, _) = pages(&doc, &options);
            for drawing in [&draw(&doc, &options), &paper[0]] {
                let all = words(drawing);
                assert!(PHOTO.iter().all(|line| has(&all, line)), "{all:?}");
                assert!(!has(&all, FOREIGN[0]), "{all:?}");
                let mut colour = None;
                drawing.each_text(&mut |t| colour = colour.or((t.text == PHOTO[0]).then_some(t.colour)));
                assert_eq!(colour, Some(INK), "it is no small print");
            }
            let bare = FloorOptions { picture: false, ..options };
            assert!(!has(&words(&draw(&doc, &bare)), PHOTO[0]));
        }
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
        assert!(made.notes[0].contains("have no name on this paper: "), "{:?}", made.notes);
        assert!(made.notes[0].contains(" more. Nothing near was free for it. A3"), "{:?}", made.notes);
        let all = words(&draw(&doc, &FloorOptions::default()));
        assert!(has(&all, "901"), "all of them are counted, however small they are drawn");
    }

    /// Whether something is on a floor by its name, looked up in what is written there.
    fn is_said(all: &[String], name: &str) -> bool {
        all.iter().any(|t| t == name || t.split(", ").any(|part| part == name))
    }

    /// What the note tells of has no name on the paper, and all the rest has one.
    #[test]
    fn the_note_names_exactly_what_has_no_name() {
        let mut seed = 7u64;
        let mut next = |most: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) % most
        };
        let kinds = [DeviceType::Camera, DeviceType::IpPhone, DeviceType::Printer, DeviceType::AccessPoint];
        let (mut told, mut all_named) = (0, 0);
        for round in 0..60 {
            let mut doc = samples::office();
            let ids: Vec<Id> = doc.spots.ids().cloned().collect();
            ids.iter().for_each(|id| drop(doc.spots.remove(id.as_str())));
            let layer = doc.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();
            let mut names = Vec::new();
            for i in 0..4 + next(40) {
                let id = format!("thing-{i}");
                let name =
                    format!("{} {round}-{i}", ["Cam", "Desk by the window", "Telephone"][next(3) as usize]);
                let kind = kinds[next(4) as usize].clone();
                let device = Device::new(kind, 0., 0., layer.clone());
                doc.devices.insert(Device { id: id.as_str().into(), name: name.clone(), ..device });
                // Some in a corner together, and some anywhere.
                let plan = doc.floor_plans.at(0).unwrap();
                let all = (plan.width as u64 - 160, plan.height as u64 - 160);
                let (wide, high) = if next(4) == 0 { (400, 300) } else { all };
                let at = pt(80. + next(wide) as f64, 80. + next(high) as f64);
                let mut spot =
                    nexmap_model::Spot::new("plan".into(), SpotThing::device(id.as_str().into()), at);
                spot.turn = (next(2) == 0).then(|| next(360) as f64);
                doc.spots.insert(spot);
                names.push(name);
            }
            let options = FloorOptions {
                paper: [Paper::A4, Paper::Letter, Paper::A3][round % 3],
                ..Default::default()
            };
            let (made, notes) = pages(&doc, &options);
            let written = words(&made[0]);
            let gone: Vec<&String> = names.iter().filter(|n| !is_said(&written, n)).collect();
            let note = notes.iter().find(|n| n.contains("no name"));
            match (gone.len(), note) {
                (0, None) => all_named += 1,
                (n, Some(note)) => {
                    told += 1;
                    assert!(note.contains(&format!("{n} thing")), "{note}: {gone:?}");
                    let list = note.split_once(": ").unwrap().1.split_once(". Nothing").unwrap().0;
                    let list: HashSet<&str> = list.split(", ").collect();
                    assert!(n > 24 || list == gone.iter().map(|n| n.as_str()).collect(), "{note}: {gone:?}");
                }
                other => panic!("{other:?}: {gone:?}"),
            }
            assert!(!notes.iter().any(|n| n.contains("cut short")), "{notes:?}");
        }
        assert!(all_named > 20 && told > 5, "{all_named} floors have every name, {told} say which have none");
    }

    #[test]
    fn a_thing_alone_has_its_name_and_a_camera_says_which_way_it_looks() {
        let mut doc = samples::office();
        let camera = doc.spots.iter().find(|s| s.what.id.as_str() == "camera").unwrap().id.clone();
        let phone = doc.spots.iter().find(|s| s.what.id.as_str() == "front-desk").map(|s| s.id.clone());
        doc.spots.update(camera.as_str(), |s| s.turn = Some(90.));
        if let Some(phone) = phone {
            let at = doc.spots.get(camera.as_str()).unwrap().at();
            doc.spots.update(phone.as_str(), |s| (s.x, s.y) = (at.x + 20., at.y));
        }
        let (made, notes) = pages(&doc, &FloorOptions::default());
        assert!(notes.is_empty(), "{notes:?}");
        assert!(is_said(&words(&made[0]), "Camera 1"));
        let cone = |d: &Drawing| format!("{:?}", d.items).contains(&format!("{:?}", Paint::tint(SPARK, 0.2)));
        assert!(cone(&made[0]), "its cone is there though the phone is beside it");
    }

    #[test]
    fn a_floor_comes_out_at_a_round_scale_that_fits() {
        let doc = two();
        let options = FloorOptions::default();
        let all = ratios(&doc, &options);
        assert!(!all.is_empty() && all.is_sorted(), "{all:?}");
        let on_a3 = ratios(&doc, &FloorOptions { paper: Paper::A3, ..options.clone() });
        assert!(on_a3[0] < all[0], "{on_a3:?} {all:?}");
        for ratio in all {
            let options = FloorOptions { ratio: Some(ratio), ..options.clone() };
            let (made, notes) = pages(&doc, &options);
            assert!(!notes.iter().any(|n| n.contains("too large")), "{notes:?}");
            let page = &made[0];
            let words = words(page);
            assert!(has(&words, &format!("1:{ratio} on A4, printed at 100 %.")), "{words:?}");
            // The sheet is as wide on paper as it says.
            let plan = plans::in_order(&doc)[0];
            let wide = plan.width * plan.metres_per_unit.unwrap() / f64::from(ratio) / 0.0254 * 72.;
            let Some(Item::Group(group)) = page.items.iter().find(|i| matches!(i, Item::Group(_))) else {
                panic!("{:?}", page.items)
            };
            let own = group.items[0].bounds().unwrap().width * group.transform.0[0];
            assert!((own - wide).abs() < 1.5, "1:{ratio}: {own} and {wide}");
            let b = group.items.iter().filter_map(Item::bounds).map(|b| b.y + b.height).fold(0., f64::max);
            assert!(
                b * group.transform.0[0] <= Page { paper: Paper::A4, landscape: true }.body().height + 1.
            );
        }
        let (_, notes) = pages(&doc, &FloorOptions { ratio: Some(1), ..options.clone() });
        assert!(notes[0].contains("is too large for 1:1 on A4, so it is as large as it fits."), "{notes:?}");
        let feet = ratios(&doc, &FloorOptions { unit: LengthUnit::Feet, ..options });
        assert!(feet.iter().all(|r| r % 12 == 0), "{feet:?}");
        // One from another floor or in other units is not offered here, and fits all the same.
        assert!(
            has_room(&doc, &FloorOptions::default(), 5000) && !has_room(&doc, &FloorOptions::default(), 1)
        );
        assert_eq!(say_ratio(48, LengthUnit::Feet), "1:48 (1/4 in = 1 ft)");
        assert_eq!(say_ratio(50, LengthUnit::Feet), "1:50");
    }

    #[test]
    fn floors_that_are_passed_over_are_told_of() {
        let doc = two();
        let upper = plans::in_order(&doc)[1].id.clone();
        let options = FloorOptions { skip: vec![upper.clone()], ..Default::default() };
        let (made, notes) = pages(&doc, &options);
        assert_eq!(
            (made.len(), notes),
            (1, vec!["One floor has none of these and is left out: First floor.".into()])
        );
        assert!(left_out(&doc, &options, true).is_empty());
        // One that was asked for by itself comes, and so does everything if nothing would be left.
        let one = FloorOptions { floor: Some(upper.clone()), ..options.clone() };
        assert_eq!(inside(&doc, &one, true), std::slice::from_ref(&upper));
        assert_eq!(say_skipped(&doc, &one), None);
        let both = FloorOptions { skip: vec![upper, "plan".into()], ..options.clone() };
        assert_eq!(pages(&doc, &both).0.len(), 2);
        assert_eq!(say_skipped(&doc, &both), None);
        let bare = pages(&doc, &FloorOptions { names: false, ..options });
        assert_eq!((bare.0.len(), bare.1.len()), (1, 0));
    }

    #[test]
    fn a_bar_is_a_round_length_and_never_too_long() {
        for metres in [0.0004, 0.01, 0.026, 0.3, 7.] {
            for scale in [0.02, 0.6, 1., 3.3] {
                let plan = FloorPlan { metres_per_unit: Some(metres), ..FloorPlan::new(None, 2000., 1300.) };
                for unit in [LengthUnit::Metres, LengthUnit::Feet] {
                    let Bar { long, words, .. } = bar(&plan, scale, unit).unwrap();
                    assert!((112. ..=225.1).contains(&long), "{long} {words}");
                    assert!(words.trim_end_matches([' ', 'm', 'f', 't']).len() <= 7, "{words}");
                }
            }
        }
    }
}
