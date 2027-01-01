//! Rack drawings, and the packet an installer takes to the rack.

use std::collections::{BTreeMap, HashMap, HashSet};

use nexmap_art::Rgb;
use nexmap_engine::{LengthUnit, fit::cable::Family, topology::display_name};
use nexmap_model::{
    Block, CanvasObject, Device, Document, Id, Lifecycle, ObjectContent, Point, PortRef, Rack, Rect,
};
use nexmap_plan::nameless::Nameless;
use nexmap_rack::{
    Fleet, Side, areas,
    budget::rack_budget,
    buying::{Line, Sort, There, buying},
    cabling::CablePath,
    faceplate::{Detail, Faceplate, Light, Material},
    joining::{Colours, Mark},
    layout::{
        CABINET_END_MM, OFF_WALL_MM, Row, UNIT_MM, arms, cabinet_size, device_rect, frame_height, hanging,
        unit_top,
    },
    mounting::{self, bracket, lift, millimetres, on_wall},
    notes as rack_notes,
    placement::{Fixing, Slot},
    power::{kilos, kilowatts},
    schedules::{self, CableRow, Scope},
    solid::Seat,
};

use crate::{
    Export, ExportError,
    cables::{self, End},
    colour::{self, BODY, INK, MUTED, WHITE, mix},
    diagram::notes,
    draw::{Affine, Anchor, Drawing, Item, Paint, Text},
    fonts::Font,
    fronts::Fronts,
    logo,
    names::{self, filled, line, short},
    pdf, progress, raster,
    sheet::{self, Cell, Column, Flow, Head, Page, Paper, Stamp},
    svg::{self, Fonts},
};

#[derive(Clone, Debug, PartialEq)]
pub struct ElevationOptions {
    /// Draw the back of each rack beside its front.
    pub rear: bool,
    /// Draw the patch cables that stay in their rack.
    pub cables: bool,
    /// Names, makes and units beside the gear.
    pub names: bool,
    /// `None` is transparent.
    pub ground: Option<Rgb>,
    /// What the lengths of cables between areas are in.
    pub unit: LengthUnit,
    /// The colour of each kind of cable, to draw them by kind and not in their own.
    pub by_kind: Option<Colours>,
    /// Who drew it, for the foot of a page. Empty when nobody is to be named.
    pub author: String,
}

impl Default for ElevationOptions {
    fn default() -> Self {
        Self {
            rear: true,
            cables: true,
            names: true,
            ground: Some(WHITE),
            unit: LengthUnit::default(),
            by_kind: None,
            author: String::new(),
        }
    }
}

/// Room for the unit numbers at a rack's left.
const RULER: f64 = 44.;
/// Room for the names between front and rear.
const NAMES: f64 = 330.;
const HEAD: f64 = 92.;
/// One more line there, for where a rack is.
const WHERE: f64 = 24.;
/// Over the racks of an area, for its name.
const AREA_HEAD: f64 = 104.;
/// Between a rack and the frame of its area.
const AREA_EDGE: f64 = 36.;
/// The gap drawn under a wall rack that is drawn alone, where its true height would leave no
/// room for the rack. A break in the line says that it is cut short.
const CUT_LIFT: f64 = 300.;
/// Between one rack and the next.
const APART: f64 = 90.;
const PADDING: f64 = 48.;
/// From the words in front of a line under a rack to the line.
const FOOT_WORDS: f64 = 140.;
/// Heavily patched racks have thousands of ports.
const MOST_RACKS_IN_FULL: usize = 24;

/// Pale gear with dark sockets, as the app shows it on a light ground. It also
/// prints clearly and spares ink.
fn paint(material: Material) -> Rgb {
    let grey = |n| [n; 3];
    match material {
        Material::Plate => grey(0xf8),
        Material::Steel => grey(0xe9),
        Material::BackPlate => grey(0xec),
        Material::Ear => grey(0xda),
        Material::Screw => grey(0xa9),
        Material::Recess => grey(0x2e),
        Material::Vent => grey(0xc4),
        Material::Fan => grey(0xd2),
        Material::FanHub => grey(0x9c),
        Material::DriveBay => grey(0xe6),
        Material::Latch => grey(0x8c),
        Material::Module => grey(0xe2),
        Material::Handle => grey(0x8f),
        Material::Screen => grey(0x1d),
        Material::ScreenInk => [0x8f, 0xb4, 0xff],
        Material::Button => grey(0x9a),
        Material::Accent => grey(0x3a),
        Material::Bristle => grey(0xb8),
        Material::Plastic => grey(0xd6),
        Material::Jack => grey(0xbd),
        Material::Cage => grey(0x9d),
        Material::Coupler => [0x86, 0xae, 0xab],
        Material::Outlet => grey(0xcf),
        Material::Contact => grey(0xd8),
        Material::PortBlock => grey(0x4a),
    }
}

fn faceplate(face: &Faceplate, at: Rect, items: &mut Vec<Item>) {
    let shift = |r: Rect| Rect { x: at.x + r.x, y: at.y + r.y, ..r };
    let mut add = |rect: Rect, material, radius| {
        items.push(Item::Rect { rect: shift(rect), radius, paint: Paint::fill(paint(material)) });
    };
    face.parts.iter().for_each(|p| add(p.rect, p.material, p.radius));
    for port in &face.ports {
        port.parts().iter().for_each(|p| add(p.rect, p.material, p.radius));
    }
    for led in &face.leds {
        let lit = match led.light {
            Light::Power | Light::Status => [0x10, 0xb9, 0x81],
            _ => [0xb0; 3],
        };
        items.push(Item::Rect {
            rect: shift(led.rect),
            radius: led.rect.height / 2.,
            paint: Paint::fill(lit),
        });
    }
    for tag in &face.tags {
        let rect = shift(tag.rect);
        let ink = if tag.dark { WHITE } else { BODY };
        let text = Text::new(rect.x, rect.y + rect.height / 2. + 1.6, 4.6, &tag.text);
        items.push(Item::Text(text.colour(ink).fit(rect.width)));
    }
    items.push(Item::Rect { rect: at, radius: 1.5, paint: Paint::line([0x4a; 3], 1.3) });
}

/// A cable as one side of a rack shows it.
struct Run {
    points: Vec<Point>,
    mark: Mark,
    hue: Rgb,
    ends: [End; 2],
    seats: [Seat; 2],
}

/// Where every cable runs and what it is, worked out once for all racks.
#[derive(Default)]
struct Cables {
    row: Row,
    paths: Vec<CablePath>,
    marks: HashMap<Id, Mark>,
    by_kind: Option<Colours>,
}

impl Cables {
    fn new(fronts: &Fronts, by_kind: Option<&Colours>) -> Self {
        let (row, paths, marks) = fronts.runs();
        Self { row, paths, marks, by_kind: by_kind.cloned() }
    }

    /// The cables that stay in a rack, as far as they are seen from one side. Of a run to
    /// another rack only the plug is drawn: a line that leaves the picture helps nobody.
    fn on(&self, fleet: &Fleet, rack: &Rack, view: Side) -> Vec<Run> {
        let Some(home) = self.row.cabinets.iter().find(|c| c.rack == rack.id).map(|c| c.rect) else {
            return Vec::new();
        };
        let one = |path: &CablePath| {
            let sides = path.sides;
            let path = path.seen_from(view)?;
            let inside = path.points.first().is_some_and(|p| home.contains(*p));
            let cable = fleet.document.rack_cables.get(path.cable.as_str());
            let cable = cable.filter(|_| inside && !path.overhead)?;
            let mark = *self.marks.get(&path.cable)?;
            let points = path.points.iter().map(|p| Point { x: p.x - home.x, y: p.y - home.y }).collect();
            Some(Run {
                seats: path.seats,
                points,
                mark,
                hue: cables::hue(&cable.color, &mark, self.by_kind.as_ref()),
                ends: sides.map(|s| if s == view { End::Seated } else { End::Through }),
            })
        };
        self.paths.iter().filter_map(one).collect()
    }

    /// The plugs of cables to other racks on one side of a rack: where each is, its socket,
    /// what the cable is and its colour.
    fn leaving(&self, fleet: &Fleet, rack: &Rack, view: Side) -> Vec<(Point, Seat, Mark, Rgb)> {
        let Some(home) = self.row.cabinets.iter().find(|c| c.rack == rack.id).map(|c| c.rect) else {
            return Vec::new();
        };
        let ends = |path: &CablePath| {
            let known = fleet.document.rack_cables.get(path.cable.as_str());
            let (cable, mark) = known.zip(self.marks.get(&path.cable).copied())?;
            let hue = cables::hue(&cable.color, &mark, self.by_kind.as_ref());
            let ends = [path.points.first(), path.points.last()].into_iter().zip(path.sides).zip(path.seats);
            let ours = ends.filter_map(|((at, side), seat)| {
                let at = at.filter(|p| side == view && home.contains(**p))?;
                Some((Point { x: at.x - home.x, y: at.y - home.y }, seat, mark, hue))
            });
            Some(ours.collect::<Vec<_>>())
        };
        self.paths.iter().filter(|p| p.overhead).filter_map(ends).flatten().collect()
    }

    fn lines(&self, fleet: &Fleet, rack: &Rack, view: Side) -> Vec<Item> {
        let runs = self.on(fleet, rack, view);
        let plugs = runs.iter().flat_map(|run| {
            let ends = [run.points.first(), run.points.last()];
            ends.into_iter().zip(run.ends).zip(&run.seats).flat_map(|((at, end), seat)| {
                let at = at.filter(|_| end == End::Seated)?;
                Some(cables::seated(*at, seat, &run.mark, run.hue))
            })
        });
        let lines = runs.iter().map(|run| cables::cable(&run.points, &run.mark, run.hue, run.ends));
        let leaving = self.leaving(fleet, rack, view);
        let away = leaving.iter().map(|(at, seat, mark, hue)| cables::seated(*at, seat, mark, *hue));
        away.chain(plugs).chain(lines).flatten().collect()
    }
}

/// How many cables go from some racks to each other rack, which no drawing of racks has.
fn to_others(fleet: &Fleet, racks: &[&Rack]) -> Vec<(String, usize)> {
    let mut to: Vec<(String, usize)> = Vec::new();
    let place = |end: &PortRef| {
        let device = fleet.document.devices.get(end.device_id.as_str())?;
        fleet.place_of(device.rack_id.as_ref()?.as_str())
    };
    for cable in fleet.document.rack_cables.iter() {
        let (Some(a), Some(b)) = (place(&cable.a_end), place(&cable.b_end)) else { continue };
        for (near, far) in [(a, b), (b, a)] {
            let ours = fleet.racks().get(near).is_some_and(|r| racks.iter().any(|own| own.id == r.id));
            let Some(rack) = fleet.racks().get(far).filter(|_| ours && near != far) else { continue };
            let name = short(&rack.name, 40);
            match to.iter_mut().find(|(known, _)| *known == name) {
                Some(known) => known.1 += 1,
                None => to.push((name, 1)),
            }
        }
    }
    to
}

/// Whether cables go from the racks of a drawing to other racks, so that it leaves them out.
pub fn leaves_out(document: &Document, scope: Scope) -> bool {
    let fleet = Fleet::new(document);
    !to_others(&fleet, &scope.racks(&fleet)).is_empty()
}

/// "2 to A02 Servers, 1 to B01. They are in the cable list."
fn others(to: &[(String, usize)]) -> String {
    let some: Vec<String> = to.iter().map(|(rack, count)| format!("{count} to {rack}")).collect();
    format!("{}. Not drawn, but in the cable list.", names::few(&some, 4))
}

/// One face of a cabinet: its frame, unit numbers, gear and cables.
fn cabinet(
    fleet: &Fleet,
    fronts: &Fronts,
    rack: &Rack,
    view: Side,
    cables: &Cables,
    full: bool,
) -> Vec<Item> {
    let (width, height) = (cabinet_size(rack).0, frame_height(rack));
    let inside =
        Item::rect(58.7, 60., width - 117.4, height - 120., 0., Paint::fill([0xe4; 3]).edge([0xb4; 3], 1.2));
    let mut items = Vec::new();
    if bracket(rack).is_some() {
        items.push(inside);
        items.extend(bracketed(fronts, rack));
    } else if mounting::is_open(rack) {
        // Bare posts with a bar at each end, and nothing round them.
        let metal = || Paint::fill([0xf1; 3]).edge([0x5a; 3], 2.);
        items.push(inside);
        for y in [6., height - 36.] {
            items.push(Item::rect(42., y, width - 84., 30., 2., metal()));
        }
        for x in [40., width - 62.] {
            items.push(Item::rect(x, 0., 22., height, 1., metal()));
        }
    } else {
        items.push(Item::rect(0., 0., width, height, 6., Paint::fill([0xf1; 3]).edge([0x5a; 3], 2.4)));
        items.push(inside);
    }
    for unit in 1..=i64::from(rack.ru_height.clamp(1, Rack::MAX_UNITS)) {
        let y = unit_top(rack, unit);
        let line = [Point { x: 58.7, y }, Point { x: width - 58.7, y }];
        items.push(Item::line(&line, Paint::line([0xd2; 3], 0.9)));
        // Every fifth number stands out, for counting.
        let strong = unit % 5 == 0 || unit == 1;
        let text = Text::new(-10., y + UNIT_MM / 2. + 5., 14., unit.to_string())
            .font(if strong { Font::MonoSemi } else { Font::Mono })
            .colour(if strong { INK } else { [0x9a; 3] })
            .anchor(Anchor::End);
        items.push(Item::Text(text));
    }
    let detail = if full { Detail::Full } else { Detail::Low };
    for (id, at, face) in fronts.seen(rack, view, detail) {
        let mut own = Vec::new();
        faceplate(&face, at, &mut own);
        items.push(Item::group(Some(id.as_str().to_owned()), own));
    }
    items.extend(cables.lines(fleet, rack, view));
    items
}

/// A vertical bracket: the rails its units are on, the wall they stand on, and under them
/// the gear as it hangs. As the app draws it.
fn bracketed(fronts: &Fronts, rack: &Rack) -> Vec<Item> {
    let (Some(area), Some(facing), Some(arms)) = (hanging(rack), bracket(rack), arms(rack)) else {
        return Vec::new();
    };
    let width = cabinet_size(rack).0;
    let metal = || Paint::fill([0xf1; 3]).edge([0x5a; 3], 1.6);
    let foot = frame_height(rack) - CABINET_END_MM + OFF_WALL_MM;
    let mut items = Vec::new();
    for x in [42., width - 66.] {
        items.push(Item::rect(x, CABINET_END_MM - 8., 24., foot - CABINET_END_MM + 8., 1., metal()));
    }
    items.push(Item::rect(0., foot, width, 16., 0., Paint::fill([0xe6, 0xe4, 0xdf])));
    let mut x = 16.;
    while x <= width {
        let stroke = [Point { x, y: foot }, Point { x: x - 16., y: foot + 16. }];
        items.push(Item::line(&stroke, Paint::line([0x9a; 3], 0.9)));
        x += 16.;
    }
    items.push(Item::line(
        &[Point { x: 0., y: foot }, Point { x: width, y: foot }],
        Paint::line([0x4a; 3], 2.),
    ));
    let wall = Text::new(width, foot + 32., 13., "wall").colour(MUTED).anchor(Anchor::End);
    items.push(Item::Text(wall));
    for arm in arms {
        items.push(Item::rect(arm.x, arm.y, arm.width, arm.height, 1., metal()));
    }
    let units = fronts.hung(rack);
    // The words go on the largest unit when they fit there.
    let size = |r: &Rect| r.width * r.height;
    let large = units.iter().map(|u| u.rect).max_by(|a, b| size(a).total_cmp(&size(b)));
    let middle = large.filter(|r| r.width >= 190. && r.height >= 90.).unwrap_or(area).center();
    for unit in units {
        // A dashed edge is a depth that nobody has given.
        let edge = Paint::fill([0xec; 3]).edge([0x5a; 3], 1.6);
        let edge = if unit.guessed { edge.dashed(&[8., 6.]) } else { edge };
        items.push(Item::Rect { rect: unit.rect, radius: 1.5, paint: edge });
        items.push(Item::Rect { rect: unit.front, radius: 0., paint: Paint::fill([0x8c; 3]) });
    }
    let (dx, dy) = match facing {
        mounting::Facing::Up => (0., -1.),
        mounting::Facing::Down => (0., 1.),
        mounting::Facing::Left => (-1., 0.),
        mounting::Facing::Right => (1., 0.),
    };
    let to = |along: f64, aside: f64| Point {
        x: middle.x + dx * along - dy * aside,
        y: middle.y - 22. + dy * along + dx * aside,
    };
    let ink = || Paint::line([0x5a; 3], 2.4);
    items.push(Item::line(&[to(-18., 0.), to(18., 0.)], ink()));
    items.push(Item::line(&[to(8., -10.), to(18., 0.), to(8., 10.)], ink()));
    let words = Text::new(middle.x, middle.y + 26., 18., mounting::faces(facing));
    items.push(Item::Text(words.colour(BODY).anchor(Anchor::Middle)));
    items
}

/// Names set beside the units they are in, moved down where two would touch, and
/// the height each name ended up at.
fn name_column<'a>(fleet: &Fleet<'a>, rack: &Rack) -> (Vec<Item>, HashMap<&'a Id, f64>) {
    let mut gear: Vec<(&Device, Slot)> = fleet
        .gear_in(rack.id.as_str())
        .iter()
        .map(|d| (*d, Slot::of(d)))
        .filter(|(_, s)| s.fixing == Fixing::Rack)
        .collect();
    gear.sort_by_key(|(_, s)| (std::cmp::Reverse(s.top()), s.side == Side::Rear));
    let mut items = Vec::new();
    let mut heights = HashMap::new();
    let mut free = 0f64;
    for (device, slot) in gear {
        let rect = device_rect(rack, device);
        let middle = rect.y + rect.height / 2.;
        let make = [&device.vendor, &device.model].map(|t| t.as_deref().unwrap_or_default().trim()).join(" ");
        let make = filled(Some(&make)).map(|m| short(m, 60));
        let height = if make.is_some() { 38. } else { 22. };
        let y = (middle - height / 2.).max(free);
        free = y + height + 4.;
        heights.insert(&device.id, y + 14.);
        let tie = [
            Point { x: 6., y: middle },
            Point { x: 26., y: middle },
            Point { x: 40., y: y + 14. },
            Point { x: 48., y: y + 14. },
        ];
        items.push(Item::line(&tie, Paint::line([0x9a; 3], 1.2)));
        items.push(Item::dot(tie[0], 2.6, Paint::fill([0x9a; 3])));
        let units = Text::new(NAMES - 10., y + 19., 13., slot.units())
            .font(Font::Mono)
            .colour(MUTED)
            .anchor(Anchor::End);
        let room = NAMES - 10. - 54. - units.width() - 10.;
        let name = Text::new(54., y + 19.5, 17., short(display_name(device), 60)).font(Font::SansSemi);
        items.push(Item::Text(name.fit(room)));
        items.push(Item::Text(units));
        let side = (slot.side == Side::Rear).then_some("rear");
        let under = make.into_iter().chain(side.map(str::to_owned)).collect::<Vec<_>>().join(", ");
        items.push(Item::Text(Text::new(54., y + 35., 12.5, under).colour(MUTED).fit(NAMES - 64.)));
    }
    (items, heights)
}

/// Between a note's edge and its text.
const NOTE_PADDING: f64 = 9.;
/// Notes on one rack that are drawn. Nobody reads more on one sheet.
const MOST_NOTES: usize = 200;

/// A note ready to draw, in millimetres from its cabinet's top left corner.
struct Note<'a> {
    object: &'a CanvasObject,
    at: Rect,
    text: Vec<Item>,
}

fn notes_on<'a>(document: &'a Document, rack: &'a Rack) -> Vec<Note<'a>> {
    let drawn = rack_notes::on_rack(document, rack.id.as_str()).take(MOST_NOTES);
    drawn
        .filter_map(|object| {
            let ObjectContent::Text { blocks, font_size, color, .. } = &object.content else { return None };
            let at = rack_notes::place(rack, object);
            let size = notes::font_size(*font_size).clamp(6., 96.) * rack_notes::SCALE;
            let ink = colour::or(color.as_deref(), INK);
            let corner = Point { x: at.x + NOTE_PADDING, y: at.y + NOTE_PADDING };
            let room = at.width - 2. * NOTE_PADDING;
            let (text, height) = match rack_notes::swatches(object) {
                Some((heading, lines)) => legend(&heading, &lines, corner, room, size, ink),
                None => notes::text(&notes::rows(blocks, size, room), corner, room, ink, MUTED),
            };
            let height = at.height.max(height + 2. * NOTE_PADDING);
            Some(Note { object, at: Rect { height, ..at }, text })
        })
        .collect()
}

/// A legend's lines, each with its cable's colour in front.
fn legend(
    heading: &str,
    lines: &[(String, String)],
    at: Point,
    room: f64,
    size: f64,
    ink: Rgb,
) -> (Vec<Item>, f64) {
    let title = Text::new(at.x + 4., at.y + size * 1.25, size * 1.25, short(heading, 60));
    let mut items = vec![Item::Text(title.font(Font::SansSemi).colour(ink).fit(room))];
    let mut y = at.y + size * 1.8;
    for (hex, words) in lines.iter().take(60) {
        let hue = colour::or(Some(hex), [0x6b, 0x72, 0x80]);
        let shade = Paint::fill(hue).edge(mix(hue, colour::BLACK, 0.45), 1.);
        items.push(Item::rect(at.x + 4., y + size * 0.36, size * 1.5, size * 0.5, size * 0.25, shade));
        let words = Text::new(at.x + 4. + size * 2.1, y + size, size, short(words, 80));
        items.push(Item::Text(words.colour(ink).fit(room - size * 2.1 - 4.)));
        y += size * 1.45;
    }
    (items, y - at.y)
}

/// Draws the notes of one rack. `beside` is how far a note to the right of the
/// cabinet moves to clear the column of names.
fn draw_notes(
    fleet: &Fleet,
    rack: &Rack,
    notes: Vec<Note>,
    beside: f64,
    heights: &HashMap<&Id, f64>,
) -> Vec<Item> {
    let (width, _) = cabinet_size(rack);
    let (mut lines, mut cards) = (Vec::new(), Vec::new());
    for note in notes {
        let shift = shift_of(&note.at, width, beside);
        let own = Rect { x: note.at.x + shift, ..note.at };
        let device = rack_notes::target(fleet.document, note.object)
            .and_then(|id| fleet.document.devices.get(id.as_str()));
        let target = match (device, rack_notes::spot(rack, note.object)) {
            (Some(device), _) => {
                let rect = device_rect(rack, device);
                match heights.get(&device.id).filter(|_| shift > 0.) {
                    // From the right the line ends at the device's name, not across it.
                    Some(y) => Some(Rect { x: width, y: *y, width: beside - 4., height: 0. }),
                    None => Some(rect),
                }
            }
            (None, spot) => spot.map(|p| Rect { x: p.x, y: p.y, width: 0., height: 0. }),
        };
        if let Some([from, to]) = target.and_then(|t| leader(own, t)) {
            let ObjectContent::Text { leader: line, .. } = &note.object.content else { continue };
            let spark = [0x25, 0x63, 0xeb];
            let (hue, wide, dash) = match line {
                Some(l) => {
                    let wide = if l.width.is_finite() { l.width.clamp(0.25, 20.) } else { 1.5 };
                    (colour::or(Some(&l.color), spark), wide, notes::dashes(&l.dash, wide))
                }
                None => (spark, 1.5, Vec::new()),
            };
            let paint = Paint::line(hue, wide);
            let paint = if dash.is_empty() { paint } else { paint.dashed(&dash) };
            lines.push(Item::line(&[from, to], paint));
            lines.push(Item::dot(to, 3.4, Paint::fill(hue)));
        }
        let paint = Paint::fill(WHITE).edge([0xc8; 3], 1.2);
        cards.push(Item::rect(own.x, own.y, own.width, own.height, 4., paint));
        cards.push(Item::placed(Affine::shift(shift, 0.), None, note.text));
    }
    lines.extend(cards);
    lines
}

/// A line that leaves the side of a note facing its target, level with the target
/// where it can, so that it reads as a pointer and not as a slash.
fn leader(from: Rect, to: Rect) -> Option<[Point; 2]> {
    let y = to.center().y;
    let level = y.clamp(from.y + 8., (from.y + from.height - 8.).max(from.y + 8.));
    if to.x + to.width <= from.x {
        return Some([Point { x: from.x, y: level }, Point { x: to.x + to.width, y }]);
    }
    if to.x >= from.x + from.width {
        return Some([Point { x: from.x + from.width, y: level }, Point { x: to.x, y }]);
    }
    notes::leader(from, to)
}

/// Notes to the right clear the names, and those to the left the unit numbers.
fn shift_of(at: &Rect, width: f64, beside: f64) -> f64 {
    if at.x >= width {
        beside
    } else if at.x < 0. {
        -RULER
    } else {
        0.
    }
}

/// How far a rack's notes reach past its cabinet: left, right, up and down.
fn reach(notes: &[Note], (width, height): (f64, f64)) -> [f64; 4] {
    notes.iter().fold([0.; 4], |[left, right, up, down], n| {
        let r = n.at;
        [left.max(-r.x), right.max(r.x + r.width - width), up.max(-r.y), down.max(r.y + r.height - height)]
    })
}

/// A rack's name over its drawing, with what it holds.
fn title(fleet: &Fleet, rack: &Rack, width: f64, frame: Frame) -> Vec<Item> {
    if frame == Frame::Room {
        // Drawn small, over a table that says the rest.
        let name = Text::new(0., 72., 56., short(&rack.name, 60)).font(Font::SansSemi);
        return vec![Item::Text(name.fit(width))];
    }
    let budget = rack_budget(rack, fleet.gear_in(rack.id.as_str()));
    let mut facts = vec![format!("{} U", budget.height), format!("{} free", budget.free())];
    if budget.watts > 0. {
        facts.push(kilowatts(budget.watts));
    }
    if budget.weight_kg > 0. {
        facts.push(kilos(budget.weight_kg));
    }
    let mut items = vec![
        Item::Text(Text::new(0., 26., 28., short(&rack.name, 60)).font(Font::SansSemi).fit(width)),
        Item::Text(Text::new(0., 50., 14., facts.join("  ·  ")).font(Font::Mono).colour(MUTED).fit(width)),
    ];
    let stands = whereabouts(fleet, rack, frame);
    if !stands.is_empty() {
        items.push(Item::Text(Text::new(0., 72., 14., stands).colour(BODY).fit(width)));
    }
    items
}

/// A rack's area, unless the drawing says it already, and how it hangs.
fn whereabouts(fleet: &Fleet, rack: &Rack, frame: Frame) -> String {
    let place = areas::area_of(fleet.document, rack).filter(|_| frame == Frame::Sheet);
    let place = place.map(|l| short(&l.name, 60));
    let stands = on_wall(rack).then(|| mounting::standing(rack));
    place.into_iter().chain(stands).collect::<Vec<_>>().join("  ·  ")
}

/// The wall behind a rack that hangs, the floor under it, and how far apart they are.
/// Measured from the rack's own top left corner.
fn wall(rack: &Rack, gap: f64, seen: bool, letters: f64) -> Vec<Item> {
    let (width, height) = cabinet_size(rack);
    let past = if seen { 34. } else { 0. };
    let (left, right, floor) = (-past, width + past, height + gap);
    let mut items = Vec::new();
    if seen {
        let plaster = Rect { x: left, y: -4., width: right - left, height: floor + 4. };
        items.push(Item::Rect { rect: plaster, radius: 0., paint: Paint::fill([0xf6, 0xf5, 0xf2]) });
        for x in [left, right] {
            items.push(Item::line(&[Point { x, y: -4. }, Point { x, y: floor }], Paint::line([0xd6; 3], 1.)));
        }
        // Skirting, so that it reads as a wall and not as a sheet of paper.
        items.push(Item::rect(left, floor - 9., right - left, 9., 0., Paint::fill([0xe6, 0xe4, 0xdf])));
        // The plates it is screwed on by. A bracket has feet of its own.
        let plates = [width * 0.18, width * 0.82 - 54.];
        for x in plates.into_iter().filter(|_| bracket(rack).is_none()) {
            for y in [-15., height - 1.] {
                items.push(Item::rect(x, y, 54., 16., 2., Paint::fill([0xd2; 3]).edge([0x6a; 3], 1.2)));
                items.push(Item::dot(Point { x: x + 27., y: y + 8. }, 3.4, Paint::fill([0x6a; 3])));
            }
        }
    }
    let y = floor + 1.;
    items.push(Item::line(&[Point { x: left, y }, Point { x: right, y }], Paint::line([0x4a; 3], 2.2)));
    if gap < 40. || !seen {
        return items;
    }
    let (x, top) = (width / 2., height + 16.);
    let cut = (lift(rack) - gap).abs() > 1.;
    let hue = [0x5a; 3];
    let mut line = |from: f64, to: f64| {
        items.push(Item::line(&[Point { x, y: from }, Point { x, y: to }], Paint::line(hue, 1.5)));
    };
    let middle = (top + floor) / 2.;
    if cut {
        line(top, middle - 8.);
        line(middle + 8., floor);
        for y in [middle - 8., middle + 8.] {
            let slash = [Point { x: x - 12., y: y + 5. }, Point { x: x + 12., y: y - 5. }];
            items.push(Item::line(&slash, Paint::line(hue, 1.5)));
        }
    } else {
        line(top, floor);
    }
    for (y, way) in [(top, 9.), (floor, -9.)] {
        for side in [-5., 5.] {
            items.push(Item::line(
                &[Point { x, y }, Point { x: x + side, y: y + way }],
                Paint::line(hue, 1.5),
            ));
        }
    }
    let high = mounting::lift_said(rack).map_or("height not set".into(), millimetres);
    let words = Text::new(x + 18., middle + letters * 0.36, letters, high).font(Font::Mono).colour(BODY);
    items.push(Item::Text(words));
    items
}

/// "To Reception: T-01, T-02"
fn runs_from(document: &Document, place: Option<&Id>) -> Vec<String> {
    let mut to: Vec<(String, Vec<String>, usize)> = Vec::new();
    let scope = Scope::Area(place.map(Id::as_str));
    for row in areas::cables_between(document, scope, LengthUnit::default()) {
        let at = to.iter().position(|(area, ..)| *area == row.to_area).unwrap_or_else(|| {
            to.push((row.to_area.clone(), Vec::new(), 0));
            to.len() - 1
        });
        to[at].2 += 1;
        if !row.label.trim().is_empty() {
            to[at].1.push(line(&row.label, 40));
        }
    }
    to.into_iter()
        .map(|(area, labels, count)| {
            let cables = names::plural(count, "cable");
            match labels.is_empty() {
                true => format!("To {}: {cables}", short(&area, 60)),
                false => format!("To {}: {cables}, {}", short(&area, 60), names::few(&labels, 6)),
            }
        })
        .collect()
}

/// Draws one rack or all of them, front and rear. A unit of the drawing is a
/// millimetre of the rack. The project's logo is under them.
pub fn elevation(document: &Document, scope: Scope, options: &ElevationOptions) -> Drawing {
    taken(document, scope, options, |document, fronts, scope, options| {
        let mut drawing = whole_row(document, fronts, scope, options);
        logo::sign(&mut drawing, document);
        drawing
    })
}

/// Makes something from the design, or without names from a copy that has none. What the fronts
/// look like comes beside it, as shapes.
fn taken<T>(
    document: &Document,
    scope: Scope,
    options: &ElevationOptions,
    make: impl FnOnce(&Document, &Fronts, Scope, &ElevationOptions) -> T,
) -> T {
    if options.names {
        return make(document, &Fronts::of(document), scope, options);
    }
    let bare = Nameless::of(document);
    let new = |id: &str| bare.id(&Id::from(id)).unwrap_or_default();
    let id = match scope {
        Scope::Rack(id) | Scope::Area(Some(id)) => new(id),
        _ => Id::default(),
    };
    let scope = match scope {
        Scope::Rack(_) => Scope::Rack(id.as_str()),
        Scope::Area(Some(_)) => Scope::Area(Some(id.as_str())),
        other => other,
    };
    let fronts = Fronts::without_names(document, &bare);
    make(&bare.document, &fronts, scope, &ElevationOptions { author: String::new(), ..options.clone() })
}

/// The same for a page that has the logo already.
pub(crate) fn plain_elevation(document: &Document, scope: Scope, options: &ElevationOptions) -> Drawing {
    taken(document, scope, options, whole_row)
}

fn whole_row(document: &Document, fronts: &Fronts, scope: Scope, options: &ElevationOptions) -> Drawing {
    let fleet = Fleet::new(document);
    draw_racks(&fleet, fronts, &scope.racks(&fleet), options, Frame::Areas)
}

/// How racks are set out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Frame {
    /// As they stand in life, each area with its name round it.
    Areas,
    /// The same without the areas.
    Room,
    /// One on a sheet of its own. It hangs nearer the floor than in life, so that it can be
    /// read, and the drawing says so.
    Sheet,
}

fn draw_racks(
    fleet: &Fleet,
    fronts: &Fronts,
    racks: &[&Rack],
    options: &ElevationOptions,
    frame: Frame,
) -> Drawing {
    // Alone it has nothing to be higher than, so the wall under it only takes room.
    let cut = frame == Frame::Sheet || racks.len() == 1;
    let gap = |rack: &Rack| if cut { lift(rack).min(CUT_LIFT) } else { lift(rack) };
    let area = |rack: &Rack| fleet.area_at(fleet.place_of(rack.id.as_str())?);
    let framed = frame == Frame::Areas && in_rooms(fleet);
    let over = if framed { AREA_HEAD } else { 0. };
    let says = racks.iter().any(|r| !whereabouts(fleet, r, frame).is_empty());
    let head = if says { HEAD + WHERE } else { HEAD };
    // A room is drawn smaller than a rack on its own sheet.
    let letters = match frame {
        Frame::Sheet => 17.,
        Frame::Areas => 30.,
        Frame::Room => 56.,
    };
    let full = racks.len() <= MOST_RACKS_IN_FULL;
    let cables = if options.cables && full {
        Cables::new(fronts, options.by_kind.as_ref())
    } else {
        Cables::default()
    };
    let tallest = racks.iter().map(|r| cabinet_size(r).1 + gap(r)).fold(0., f64::max);
    let mut notes: Vec<Vec<Note>> = racks.iter().map(|r| notes_on(fleet.document, r)).collect();
    let reaches: Vec<[f64; 4]> = racks.iter().zip(&notes).map(|(r, n)| reach(n, cabinet_size(r))).collect();
    // Racks of different heights stand on one floor, so they rise together.
    let rise = reaches.iter().map(|r| r[2]).fold(0., f64::max);
    let mut items = Vec::new();
    let mut frames: Vec<(usize, f64, f64)> = Vec::new();
    let floor = PADDING + over + head + rise + tallest;
    let mut x = PADDING + if framed { AREA_EDGE } else { 0. };
    let mut foot = 0f64;
    for ((rack, notes), [left, right, up, down]) in racks.iter().zip(&mut notes).zip(&reaches) {
        let (width, height) = cabinet_size(rack);
        let hang = gap(rack);
        let top = floor - hang - height;
        if let Some(own) = area(rack).filter(|_| framed)
            && frames.last().is_none_or(|(last, ..)| *last != own)
        {
            if !frames.is_empty() {
                x += 2. * AREA_EDGE;
            }
            frames.push((own, x, x));
        }
        x += left;
        let names = if options.names { NAMES } else { 0. };
        // Notes stand between the names and the back of the rack.
        let room = if *right > 0. { right + 24. } else { 0. };
        let gap = if options.names { 0. } else { 40. };
        let span = RULER + width + names + room + if options.rear { gap + RULER + width } else { 0. };
        items.push(Item::placed(
            Affine::shift(x + RULER, top - head - up),
            None,
            title(fleet, rack, span - RULER, frame),
        ));
        let mut faces = vec![(x + RULER, Side::Front, "Front")];
        if options.rear {
            faces.push((x + RULER + width + names + room + gap + RULER, Side::Rear, "Rear"));
        }
        for (left, side, word) in faces {
            let word = Text::eyebrow(0., -12., 12., word);
            let mut face =
                if on_wall(rack) { wall(rack, hang, side == Side::Front, letters) } else { Vec::new() };
            face.push(Item::Text(word));
            face.extend(cabinet(fleet, fronts, rack, side, &cables, full));
            items.push(Item::placed(Affine::shift(left, top), None, face));
        }
        let mut heights = HashMap::new();
        if options.names {
            let (column, at) = name_column(fleet, rack);
            heights = at;
            items.push(Item::placed(Affine::shift(x + RULER + width, top), None, column));
        }
        let drawn = draw_notes(fleet, rack, std::mem::take(notes), names, &heights);
        if !drawn.is_empty() {
            items.push(Item::placed(Affine::shift(x + RULER, top), None, drawn));
        }
        foot = foot.max(*down);
        let rails: Vec<String> = fleet
            .gear_in(rack.id.as_str())
            .iter()
            .filter(|d| Slot::of(d).fixing == Fixing::Rail)
            .map(|d| {
                let slot = Slot::of(d);
                format!("{} ({} {})", short(display_name(d), 40), slot.side, slot.channel())
            })
            .collect();
        let mut feet: Vec<(&str, String)> = Vec::new();
        if options.names && !rails.is_empty() {
            feet.push(("Side rails", rails.join(", ")));
        }
        // A page about a room says it in its own words.
        let to = if options.cables && frame != Frame::Room { to_others(fleet, &[rack]) } else { Vec::new() };
        if !to.is_empty() {
            feet.push(("To other racks", others(&to)));
        }
        for (i, (word, text)) in feet.into_iter().enumerate() {
            let y = floor + 26. + 22. * i as f64;
            items.push(Item::Text(Text::eyebrow(x + RULER, y, 12., word)));
            let text = Text::new(x + RULER + FOOT_WORDS, y, 14., text).colour(BODY);
            // Notes that hang below the rack keep to the right of this line.
            let wide = if *down > 0. { width } else { span - RULER };
            items.push(Item::Text(text.fit(wide - FOOT_WORDS)));
            foot = foot.max(34. + 22. * i as f64);
        }
        if let Some(frame) = frames.last_mut() {
            frame.2 = x + span;
        }
        x += span + APART;
    }
    // The areas go under everything, once it is known how far down it reaches.
    let runs: Vec<Vec<String>> = frames
        .iter()
        .map(|(area, ..)| {
            if !options.cables {
                Vec::new()
            } else {
                runs_from(fleet.document, fleet.areas().get(*area).and_then(|a| a.place.as_ref()))
            }
        })
        .collect();
    let lines = runs.iter().map(Vec::len).max().unwrap_or(0);
    let under = foot;
    if framed {
        foot += 26. + 20. * lines as f64;
        x += AREA_EDGE;
    }
    let mut rooms = Vec::new();
    for ((area, from, to), runs) in frames.into_iter().zip(runs) {
        let Some(row) = fleet.areas().get(area) else { continue };
        let place = row.place.as_ref().and_then(|id| fleet.document.locations.get(id.as_str()));
        let (left, width) = (from - AREA_EDGE, to - from + 2. * AREA_EDGE);
        let hue = colour::or(place.and_then(|p| p.color.as_deref()), [0x8a; 3]);
        let edge = Paint::fill(mix(WHITE, hue, 0.035)).edge(mix(WHITE, hue, 0.55), 1.8);
        rooms.push(Item::rect(left, PADDING, width, floor + foot - PADDING + 8., 6., edge));
        rooms.push(Item::rect(left, PADDING, width, 7., 3., Paint::fill(hue)));
        let name = Text::new(
            left + 26.,
            PADDING + 48.,
            32.,
            short(&areas::name(fleet.document, row.place.as_ref()), 60),
        );
        rooms.push(Item::Text(name.font(Font::SansSemi).fit(width - 52.)));
        let count = names::plural(row.racks.len(), "rack");
        let within = areas::within(fleet.document, row.place.as_ref());
        let about = if within.is_empty() { count } else { format!("{}  ·  {count}", short(&within, 90)) };
        rooms.push(Item::Text(
            Text::new(left + 26., PADDING + 74., 16., about).colour(MUTED).fit(width - 52.),
        ));
        for (i, words) in runs.into_iter().enumerate() {
            let y = floor + under + 26. + 20. * i as f64;
            rooms.push(Item::Text(Text::new(left + 26., y, 14., words).colour(BODY).fit(width - 52.)));
        }
    }
    rooms.append(&mut items);
    let mut items = rooms;
    let faces: &[Side] = if options.rear { &[Side::Front, Side::Rear] } else { &[Side::Front] };
    let seen = racks.iter().flat_map(|rack| faces.iter().flat_map(|side| cables.on(fleet, rack, *side)));
    let seen: Vec<Run> = seen.collect();
    let crossed = seen.iter().any(|run| run.ends.contains(&End::Through));
    let away = racks.iter().flat_map(|rack| faces.iter().flat_map(|side| cables.leaving(fleet, rack, *side)));
    let away = away.map(|(.., mark, hue)| (mark, hue));
    let kinds = cables::kinds(seen.iter().map(|run| (run.mark, run.hue)).chain(away));
    let left = PADDING + if framed { 0. } else { RULER };
    let (key, high) = cables::key(&kinds, crossed, x - APART - left);
    if high > 0. {
        items.push(Item::placed(Affine::shift(left, floor + foot + 30.), None, key));
        foot += 30. + high;
    }
    let mut view =
        Rect { x: 0., y: 0., width: (x - APART + PADDING).max(480.), height: floor + PADDING + foot };
    if racks.is_empty() {
        view = Rect { x: 0., y: 0., width: 480., height: 240. };
        let text =
            Text::new(240., 125., 15., "There are no racks to draw").colour(MUTED).anchor(Anchor::Middle);
        items = vec![Item::Text(text)];
    }
    Drawing {
        title: match document_name(fleet.document) {
            name if name.is_empty() => "Racks".into(),
            name => format!("{name} racks"),
        },
        view,
        ground: options.ground,
        items,
        ..Drawing::default()
    }
}

fn document_name(document: &Document) -> String {
    line(&document.project.name, 200)
}

/// What a rack drawing is called. Without names it does not say whose it is.
fn called(document: &Document, scope: Scope, options: &ElevationOptions, ext: &str) -> String {
    let own = if options.names { stem(document, scope, "elevation") } else { "Rack drawing".into() };
    names::file_name(&own, ext)
}

/// "Harbour Street CR1-A elevation"
fn stem(document: &Document, scope: Scope, what: &str) -> String {
    let rack = match scope {
        Scope::Rack(id) => document.racks.get(id).map_or("rack".into(), |r| line(&r.name, 60)),
        Scope::Area(id) => line(&areas::name(document, id.map(Id::from).as_ref()), 60),
        Scope::All => "racks".into(),
    };
    format!("{} {rack} {what}", document.project.name)
}

pub fn elevation_svg(document: &Document, scope: Scope, options: &ElevationOptions) -> Export {
    Export {
        file_name: called(document, scope, options, "svg"),
        media_type: "image/svg+xml",
        bytes: svg::write(&elevation(document, scope, options), Fonts::Embedded).into_bytes(),
        notes: Vec::new(),
    }
}

/// `scale` is pixels to a millimetre of rack.
pub fn elevation_png(
    document: &Document,
    scope: Scope,
    options: &ElevationOptions,
    scale: f64,
) -> Result<Export, ExportError> {
    let (bytes, plan) = raster::png(&elevation(document, scope, options), scale)?;
    Ok(Export {
        file_name: called(document, scope, options, "png"),
        media_type: "image/png",
        bytes,
        notes: plan.note(scale).into_iter().collect(),
    })
}

/// A page for each rack, turned whichever way shows it larger. Racks in areas come area by
/// area, each after a page about it, and a list of contents when there are several.
pub fn elevation_pdf(document: &Document, scope: Scope, options: &ElevationOptions, paper: Paper) -> Export {
    let pages = taken(document, scope, options, |d, fronts, scope, options| {
        elevation_pages(d, fronts, scope, options, paper)
    });
    let title = if options.names { &document.project.name } else { "Racks" };
    Export {
        file_name: called(document, scope, options, "pdf"),
        media_type: "application/pdf",
        bytes: pdf::write(&pages, &pdf::Meta { title, true_size: false }),
        notes: Vec::new(),
    }
}

fn elevation_pages(
    document: &Document,
    fronts: &Fronts,
    scope: Scope,
    options: &ElevationOptions,
    paper: Paper,
) -> Vec<Drawing> {
    let fleet = Fleet::new(document);
    let head = Head::of(document);
    let one = |rack: &Rack| vec![elevation_page(&fleet, fronts, rack, options, paper, &head)];
    let mut pages = by_area(&fleet, fronts, scope, options, paper, &head, one);
    if pages.is_empty() {
        pages.push(nothing(paper, &head));
    }
    let stamp = Stamp { date: names::today(), author: options.author.clone() };
    sheet::number(&mut pages, &stamp, &head, 0);
    pages
}

/// The page that [`elevation_pdf`] has for the first rack, as a picture of `pixels` along its
/// longer side, and whether the page is turned. `None` without a rack.
pub fn elevation_preview(
    document: &Document,
    scope: Scope,
    options: &ElevationOptions,
    paper: Paper,
    pixels: f64,
) -> Result<Option<(Vec<u8>, bool)>, ExportError> {
    let page = taken(document, scope, options, |document, fronts, scope, options| {
        let fleet = Fleet::new(document);
        let rack = scope.racks(&fleet).first().copied()?;
        Some(elevation_page(&fleet, fronts, rack, options, paper, &Head::of(document)))
    });
    let Some(page) = page else { return Ok(None) };
    let (width, height) = (page.view.width, page.view.height);
    let (picture, _) = raster::png(&page, pixels / width.max(height).max(1.))?;
    Ok(Some((picture, width > height)))
}

fn nothing(paper: Paper, head: &Head) -> Drawing {
    let mut flow = Flow::new(Page { paper, landscape: false }, "Racks", head);
    flow.paragraph("There are no racks in this design.", 10., Font::Sans, MUTED, 0.);
    flow.pages.remove(0)
}

/// Whether any rack is in a room. Rooms that wait for a rack are only listed.
fn in_rooms(fleet: &Fleet) -> bool {
    fleet.areas().iter().any(|a| a.place.is_some() && !a.racks.is_empty())
}

/// The pages of every rack, area by area, with one about each area first.
fn by_area(
    fleet: &Fleet,
    fronts: &Fronts,
    scope: Scope,
    options: &ElevationOptions,
    paper: Paper,
    head: &Head,
    mut one: impl FnMut(&Rack) -> Vec<Drawing>,
) -> Vec<Drawing> {
    let racks = scope.racks(fleet);
    if !in_rooms(fleet) || matches!(scope, Scope::Rack(_)) {
        return racks.into_iter().flat_map(&mut one).collect();
    }
    let rows = areas::area_rows(fleet.document);
    let mut sections = Vec::new();
    let mut waiting = Vec::new();
    for (area, row) in fleet.areas().iter().zip(rows) {
        let own: Vec<&Rack> = racks.iter().copied().filter(|r| row.racks.contains(&r.id)).collect();
        if own.is_empty() {
            if row.racks.is_empty() {
                waiting.push(row);
            }
            continue;
        }
        progress::check();
        let mut pages = area_pages(fleet, fronts, area.place.as_ref(), &row, &own, options, (paper, head));
        pages.extend(own.into_iter().flat_map(&mut one));
        sections.push((row, pages));
    }
    if scope != Scope::All || sections.len() < 2 {
        return sections.into_iter().flat_map(|(_, pages)| pages).collect();
    }
    // The list has to know how long it is itself, and says so once it does.
    let mut first = contents(fleet, &sections, &waiting, options, (paper, head), 1);
    first = contents(fleet, &sections, &waiting, options, (paper, head), first.len());
    first.extend(sections.into_iter().flat_map(|(_, pages)| pages));
    first
}

/// The areas, what each holds and the page it is on, and the cables between them.
fn contents(
    fleet: &Fleet,
    sections: &[(areas::AreaRow, Vec<Drawing>)],
    waiting: &[areas::AreaRow],
    options: &ElevationOptions,
    (paper, head): (Paper, &Head),
    before: usize,
) -> Vec<Drawing> {
    let mut flow = Flow::new(Page { paper, landscape: true }, "Rooms", head);
    let count: usize = sections.iter().map(|(row, _)| row.racks.len()).sum();
    flow.section(
        "Where the racks are",
        &[
            Some(format!("{} in {}.", names::plural(count, "rack"), names::plural(sections.len(), "room"))),
            nexmap_plan::places::racks_elsewhere(fleet.document),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" "),
    );
    let mut page = before + 1;
    let rows: Vec<Vec<Cell>> = sections
        .iter()
        .map(|(row, pages)| {
            let at = page;
            page += pages.len();
            let mut cells = area_cells(row);
            cells.push(at.to_string().into());
            cells
        })
        // Those without a rack have no page.
        .chain(waiting.iter().map(|row| {
            let mut cells = area_cells(row);
            cells.push(String::new().into());
            cells
        }))
        .collect();
    let mut columns = area_columns();
    columns.push(Column::mono("Page"));
    flow.table(&columns, &rows);
    if options.cables {
        between(&mut flow, fleet.document, Scope::All, options, false);
    }
    flow.pages
}

fn area_columns() -> Vec<Column> {
    vec![
        Column::text("Room"),
        Column::text("In"),
        Column::mono("Racks"),
        Column::mono("On a wall"),
        Column::mono("Units in use"),
        Column::mono("Power"),
        Column::mono("Weight"),
        Column::mono("To other rooms"),
    ]
}

fn area_cells(row: &areas::AreaRow) -> Vec<Cell> {
    let some = |yes: bool, text: String| if yes { text } else { String::new() };
    let swatch = row.colour.as_deref().map(|c| colour::or(Some(c), [0x8a; 3]));
    vec![
        Cell { text: short(&row.name, 80), swatch },
        short(&row.within, 120).into(),
        row.racks.len().to_string().into(),
        some(row.on_wall > 0, row.on_wall.to_string()).into(),
        format!("{} of {}", row.used, row.height).into(),
        some(row.watts > 0., kilowatts(row.watts)).into(),
        some(row.weight_kg > 0., kilos(row.weight_kg)).into(),
        some(row.runs > 0, names::plural(row.runs, "cable")).into(),
    ]
}

/// Lists the cables between areas, if there are any. `tick` adds a box to each. Without names it
/// says from which rack to which, as the drawing does.
fn between(flow: &mut Flow, document: &Document, scope: Scope, options: &ElevationOptions, tick: bool) {
    let unit = options.unit;
    let cables = areas::cables_between(document, scope, unit);
    if cables.is_empty() {
        return;
    }
    let unknown = cables.iter().filter(|c| c.length.is_empty()).count();
    let intro = match unknown {
        0 => names::plural(cables.len(), "cable") + ".",
        n => format!(
            "{}. {} not known: measure the way the cable takes.",
            names::plural(cables.len(), "cable"),
            if n == 1 { "The length of one is".to_owned() } else { format!("The lengths of {n} are") }
        ),
    };
    flow.section("Between rooms", &intro);
    let place = |rack: String, units: String| if units.is_empty() { rack } else { format!("{rack} {units}") };
    let rows: Vec<Vec<Cell>> = cables
        .into_iter()
        .map(|r| {
            let hue = colour::or(Some(&r.colour), [0x6b, 0x72, 0x80]);
            let length = match r.length_words(unit) {
                none if none.is_empty() => "not known".to_owned(),
                length => length,
            };
            let named = |text: String| options.names.then(|| Cell::from(text));
            let own = [
                Some(Cell { text: colour::name(hue).to_lowercase(), swatch: Some(hue) }),
                named(r.label),
                Some(r.from_area.into()),
                Some(place(r.from_rack, r.from_units).into()),
                named(r.from),
                Some(r.to_area.into()),
                Some(place(r.to_rack, r.to_units).into()),
                named(r.to),
                Some(length.into()),
            ];
            let mark = tick.then(|| Cell { text: String::new(), swatch: Some(WHITE) });
            mark.into_iter().chain(own.into_iter().flatten()).collect()
        })
        .collect();
    let named = |title: &'static str| options.names.then(|| Column::mono(title));
    let own = [
        tick.then(|| Column::mono("Done")),
        Some(Column::text("Colour")),
        named("Label"),
        Some(Column::text("Room")),
        Some(Column::mono("Rack")),
        named("From"),
        Some(Column::text("Room")),
        Some(Column::mono("Rack")),
        named("To"),
        Some(Column::mono("Length")),
    ];
    let columns: Vec<Column> = own.into_iter().flatten().collect();
    flow.table(&columns, &rows);
}

/// One area: how its racks stand, what it holds, what to know there, and its cables to
/// other areas.
fn area_pages(
    fleet: &Fleet,
    fronts: &Fronts,
    place: Option<&Id>,
    row: &areas::AreaRow,
    racks: &[&Rack],
    options: &ElevationOptions,
    (paper, head): (Paper, &Head),
) -> Vec<Drawing> {
    let title = match place {
        Some(_) => line(&row.name, 80),
        None => "Racks without a room".to_owned(),
    };
    let page = Page { paper, landscape: true };
    let mut flow = Flow::new(page, &title, head);
    if !row.within.is_empty() {
        flow.paragraph(&row.within, 10., Font::Sans, MUTED, 0.);
    }
    for note in row.note.lines().filter(|l| !l.trim().is_empty()).take(40) {
        flow.paragraph(note, 10., Font::Sans, BODY, 0.);
    }
    flow.space(6.);
    let plain = ElevationOptions { rear: false, names: false, ground: None, ..options.clone() };
    flow.drawing(draw_racks(fleet, fronts, racks, &plain, Frame::Room), page.body().height * 0.44);
    if options.cables && !to_others(fleet, racks).is_empty() {
        flow.paragraph(
            "Cables from one rack to another are not drawn. The page of each rack counts them.",
            9.,
            Font::Sans,
            MUTED,
            0.,
        );
    }
    flow.space(4.);
    let rows: Vec<Vec<Cell>> = racks
        .iter()
        .map(|rack| {
            let budget = rack_budget(rack, fleet.gear_in(rack.id.as_str()));
            [
                line(&rack.name, 80),
                mounting::describe(rack).into(),
                match (on_wall(rack), mounting::lift_said(rack)) {
                    (true, Some(mm)) => format!("Wall, {} up", millimetres(mm)),
                    (true, None) => "Wall, height not set".into(),
                    (false, _) => "Floor".into(),
                },
                format!("{} of {}", budget.used, budget.height),
                budget.power_words(),
                budget.weight_words(),
                rack.depth_mm.filter(|d| d.is_finite()).map_or(String::new(), millimetres),
            ]
            .map(Cell::from)
            .into()
        })
        .collect();
    let columns = [
        Column::mono("Rack"),
        Column::text("Kind"),
        Column::text("Stands"),
        Column::mono("Units in use"),
        Column::mono("Power"),
        Column::mono("Weight"),
        Column::mono("Depth"),
    ];
    flow.section("Racks", "");
    flow.table(&columns, &rows);
    if options.cables {
        between(&mut flow, fleet.document, Scope::Area(place.map(Id::as_str)), options, false);
    }
    flow.pages
}

fn elevation_page(
    fleet: &Fleet,
    fronts: &Fronts,
    rack: &Rack,
    options: &ElevationOptions,
    paper: Paper,
    head: &Head,
) -> Drawing {
    let drawing = draw_racks(
        fleet,
        fronts,
        &[rack],
        &ElevationOptions { ground: Some(WHITE), ..options.clone() },
        Frame::Sheet,
    );
    let ratio = |body: Rect| (body.width / drawing.view.width).min(body.height / drawing.view.height);
    let [upright, turned] = [false, true].map(|landscape| Page { paper, landscape });
    let page = if ratio(turned.body()) > ratio(upright.body()) { turned } else { upright };
    let body = page.body();
    let k = ratio(body).min(0.75);
    let mut out = sheet::blank(page);
    sheet::heading(&mut out, &format!("{} elevation", line(&rack.name, 80)), head);
    let at = Affine::place(body.x + (body.width - drawing.view.width * k) / 2., body.y, k);
    out.push(Item::placed(at, None, drawing.items));
    out
}

fn note_text(blocks: &[Block]) -> Vec<String> {
    let join = |spans: &[nexmap_model::Span]| spans.iter().map(|s| s.text.as_str()).collect::<String>();
    blocks
        .iter()
        .flat_map(|b| match b {
            Block::Heading { spans, .. }
            | Block::Subheading { spans, .. }
            | Block::Paragraph { spans, .. } => {
                vec![join(spans)]
            }
            Block::Bullets { items, .. } | Block::Numbers { items, .. } => {
                items.iter().map(|i| format!("• {}", join(i))).collect()
            }
            Block::Code { text } => text.lines().map(str::to_owned).collect(),
        })
        .filter(|t| !t.trim().is_empty())
        .collect()
}

/// Everything an installer needs, for one rack or all: the drawing of each rack,
/// then every cable, power cord and power source, and the parts to bring. Each
/// cable and cord has a box to tick.
pub fn install_packet(
    document: &Document,
    scope: Scope,
    paper: Paper,
    stamp: impl Into<Stamp>,
    there: &There,
    unit: LengthUnit,
) -> Export {
    let pages = packet_pages(document, scope, paper, &stamp.into(), there, unit);
    let title = format!("{} install packet", document.project.name);
    Export {
        file_name: names::file_name(&stem(document, scope, "install packet"), "pdf"),
        media_type: "application/pdf",
        bytes: pdf::write(&pages, &pdf::Meta { title: &title, true_size: false }),
        notes: Vec::new(),
    }
}

/// The install packet as pictures, `dots` to the inch: one PNG, or a ZIP with one for
/// each page.
pub fn install_packet_png(
    document: &Document,
    scope: Scope,
    paper: Paper,
    stamp: impl Into<Stamp>,
    there: &There,
    unit: LengthUnit,
    dots: f64,
) -> Result<Export, ExportError> {
    let pages = packet_pages(document, scope, paper, &stamp.into(), there, unit);
    let stem = stem(document, scope, "install packet");
    let mut parts = progress::stage(pages.len());
    let mut pictures = Vec::with_capacity(pages.len());
    for (i, page) in pages.iter().enumerate() {
        parts.next();
        // Pages are measured in points, 72 to the inch.
        pictures.push((format!("page-{:02}.png", i + 1), raster::png(page, dots / 72.)?.0));
    }
    if pictures.len() == 1 {
        let bytes = pictures.pop().map(|(_, bytes)| bytes).unwrap_or_default();
        let file_name = names::file_name(&stem, "png");
        return Ok(Export { file_name, media_type: "image/png", bytes, notes: Vec::new() });
    }
    Ok(Export {
        file_name: names::file_name(&stem, "zip"),
        media_type: "application/zip",
        bytes: crate::package::zip(&pictures)?,
        notes: vec![format!(
            "It has {}, so they are in one ZIP file.",
            names::plural(pictures.len(), "page")
        )],
    })
}

/// "63 cables: 32 between gear in racks, 31 to things outside them." Whoever fetches patch cords by
/// the number must not count in the runs through the building.
fn what_cables(cables: &[CableRow], cords: usize) -> String {
    let power = cables.iter().filter(|r| r.family == Family::Power).count();
    let out = |r: &&CableRow| r.family != Family::Power && (r.from_rack.is_empty() || r.to_rack.is_empty());
    let outside = cables.iter().filter(out).count();
    let inside = cables.len() - power - outside;
    let mut parts = Vec::new();
    if outside > 0 || power > 0 {
        let kinds = [
            (inside, "between gear in racks"),
            (outside, "to things outside the racks"),
            (power, "for power"),
        ];
        parts = kinds.iter().filter(|(n, _)| *n > 0).map(|(n, what)| format!("{n} {what}")).collect();
    }
    let all = names::plural(cables.len(), "cable");
    let mut out = if parts.is_empty() { format!("{all}.") } else { format!("{all}: {}.", parts.join(", ")) };
    if cords > 0 {
        out += &format!(
            " {} below, under Power cords.",
            if cords == 1 { "1 more is".to_owned() } else { format!("{cords} more are") }
        );
    }
    out
}

fn packet_pages(
    document: &Document,
    scope: Scope,
    paper: Paper,
    stamp: &Stamp,
    there: &There,
    unit: LengthUnit,
) -> Vec<Drawing> {
    let (fleet, fronts) = (Fleet::new(document), Fronts::of(document));
    let racks = scope.racks(&fleet);
    let mut pages = Vec::new();
    let page = Page { paper, landscape: true };
    let head = Head::of(document);
    let mut by_rack: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for object in document.objects.iter() {
        if let ObjectContent::Text { blocks, rack_scope: Some(rack), .. } = &object.content {
            by_rack.entry(rack.as_str()).or_default().extend(note_text(blocks));
        }
    }
    let options = ElevationOptions { unit, ..ElevationOptions::default() };
    let mut one = |rack: &Rack| {
        progress::check();
        let mut pages = vec![elevation_page(&fleet, &fronts, rack, &options, paper, &head)];
        let mut notes: Vec<String> =
            filled(rack.notes.as_deref()).into_iter().flat_map(str::lines).map(str::to_owned).collect();
        notes.extend(by_rack.remove(rack.id.as_str()).unwrap_or_default());
        if !notes.is_empty() {
            let mut flow = Flow::new(page, &format!("{} notes", rack.name), &head);
            for note in notes.iter().take(500) {
                flow.paragraph(note, 10., Font::Sans, BODY, 0.);
                flow.space(3.);
            }
            pages.append(&mut flow.pages);
        }
        pages
    };
    pages.extend(by_area(&fleet, &fronts, scope, &options, paper, &head, &mut one));

    let tick = || Cell { text: String::new(), swatch: Some(WHITE) };
    let cords = schedules::power_cord_rows(document, scope);
    // A cord with a line among the power cords is ticked there, and only there.
    let in_cords: HashSet<&Id> = cords.iter().filter_map(|c| c.cable.as_ref()).collect();
    let all = schedules::cable_rows(document, scope, unit).into_iter();
    let (plugged, cables): (Vec<_>, Vec<_>) = all.partition(|r| in_cords.contains(&r.cable));
    let plugged: HashMap<&Id, &CableRow> = plugged.iter().map(|r| (&r.cable, r)).collect();
    let title = match (scope, racks.first()) {
        (Scope::Rack(_), Some(rack)) => format!("{} cabling and power", rack.name),
        (Scope::Area(place), _) => {
            format!("{} cabling and power", areas::name(document, place.map(Id::from).as_ref()))
        }
        _ => "Cabling and power".to_owned(),
    };
    let mut flow = Flow::new(page, &title, &head);
    let missing = |flow: &mut Flow, text: &str| flow.paragraph(text, 9., Font::Sans, MUTED, 0.);
    between(&mut flow, document, scope, &options, true);
    flow.section(
        "Cables",
        &format!("{} Tick each one when both ends are in and labelled.", what_cables(&cables, plugged.len())),
    );
    let here: HashSet<&Id> = cables.iter().map(|r| &r.cable).collect();
    for words in nexmap_rack::poe::sentences(document, |id| here.contains(id)) {
        flow.paragraph(&words, 9., Font::Sans, BODY, 0.);
        flow.space(3.);
    }
    if cables.is_empty() {
        missing(&mut flow, "No cables are recorded.");
    } else {
        let about = cables.iter().any(|r| r.is_estimated).then_some("A length with “about” is an estimate.");
        let words: Vec<&str> = std::iter::once(nexmap_rack::buying::USUAL_ONES).chain(about).collect();
        flow.paragraph(&words.join(" "), 9., Font::Sans, MUTED, 0.);
        flow.space(3.);
        let one_rack = matches!(scope, Scope::Rack(_));
        let rows: Vec<Vec<Cell>> = cables
            .into_iter()
            .map(|r| {
                let hue = colour::or(Some(&r.colour), [0x6b, 0x72, 0x80]);
                let length = r.length_words(unit);
                let note = r.notes();
                vec![
                    tick(),
                    Cell { text: colour::name(hue).to_lowercase(), swatch: Some(hue) },
                    r.label.into(),
                    r.kind.into(),
                    r.from.into(),
                    if one_rack { String::new() } else { r.from_rack }.into(),
                    r.from_units.into(),
                    r.to.into(),
                    r.to_rack.into(),
                    r.to_units.into(),
                    r.vlan.into(),
                    length.into(),
                    r.modules.into(),
                    r.route.into(),
                    note.into(),
                ]
            })
            .collect();
        let columns = [
            Column::mono("Done"),
            Column::text("Colour"),
            Column::mono("Label"),
            Column::text("Kind"),
            Column::mono("From"),
            Column::mono("Rack"),
            Column::mono("Unit"),
            Column::mono("To"),
            Column::mono("Rack"),
            Column::mono("Unit"),
            Column::mono("VLAN"),
            Column::mono("Length"),
            Column::text("Modules"),
            Column::text("Through"),
            Column::text("Note"),
        ];
        flow.table(&columns, &rows);
    }
    let mut about = "Which outlet each unit plugs into. A cord that is planned is not drawn yet, and counts as plugged in there.".to_owned();
    if let Some(words) = schedules::strip_cords_words(schedules::strips_without_cord(document, scope)) {
        about = format!("{about} {words}");
    }
    flow.section("Power cords", &about);
    if cords.is_empty() {
        missing(&mut flow, "Power is not planned here: no power strips are mounted.");
    } else {
        let rows: Vec<Vec<Cell>> = cords
            .iter()
            .cloned()
            .map(|r| {
                let own = r.cable.as_ref().and_then(|id| plugged.get(id));
                let label = own.map_or(String::new(), |c| c.label.clone());
                let length = own.map_or(String::new(), |c| c.length_words(unit));
                let text =
                    [r.rack, r.device, r.units, r.feed, r.strip, r.outlet, r.cord.to_owned(), label, length];
                let text = text.map(Cell::from);
                std::iter::once(tick()).chain(text).collect()
            })
            .collect();
        let columns =
            ["Done", "Rack", "Device", "Unit", "Feed", "Strip", "Outlet", "Cord", "Label", "Length"]
                .map(Column::mono);
        flow.table(&columns, &rows);
    }
    let sources = schedules::power_source_rows(document, scope);
    if !sources.is_empty() {
        let mut about = "The load on each now, and if the other feed fails.".to_owned();
        if let Some(counted) = schedules::power_not_in_use(document, scope) {
            about += &format!(" {counted}");
        }
        flow.section("Power strips and UPS", &about);
        let rows: Vec<Vec<Cell>> = sources
            .into_iter()
            .map(|r| {
                [r.rack, r.source, r.feed, r.rating, r.load, r.failover, r.status].map(Cell::from).into()
            })
            .collect();
        let columns =
            ["Rack", "Source", "Feed", "Rating", "Load", "If the other fails", "Status"].map(Column::mono);
        flow.table(&columns, &rows);
    }
    bring_pages(&mut flow, document, scope, there, unit);
    pages.append(&mut flow.pages);
    sheet::number(&mut pages, stamp, &head, 0);
    pages
}

/// Everything that is needed, from the list that the materials in the racks and the parts list have
/// too: what to bring, how much of it lies in stock, and what is there already.
fn bring_pages(flow: &mut Flow, document: &Document, scope: Scope, there: &There, unit: LengthUnit) {
    let list = buying(document, scope, there, unit);
    let lines: Vec<&Line> =
        list.lines.iter().filter(|l| !l.is_gone && (l.needed > 0. || l.pieces > 0)).collect();
    let of = |sorts: &[Sort]| -> Vec<&Line> {
        lines.iter().filter(|l| sorts.contains(&l.key.sort)).copied().collect()
    };
    let gear = of(&[Sort::Gear, Sort::Rack, Sort::Own]);
    let is_mixed = || {
        let is_planned = |d: &&Device| d.status == Some(Lifecycle::Planned);
        document.devices.iter().any(|d| is_planned(&d)) && !document.devices.iter().all(|d| is_planned(&d))
    };
    // Where some of it is only planned, the rest may well be there, and nobody has said so.
    let not_said = (*there == There::Nothing && is_mixed()).then(|| {
        "All of it counts as to bring. Say under “There already” in Materials or in Export what is there."
            .to_owned()
    });
    let elsewhere = schedules::elsewhere_words(scope, list.elsewhere);
    let about: Vec<String> = not_said
        .into_iter()
        .chain(list.there.clone())
        .chain(elsewhere)
        .chain(list.left_out.clone())
        .collect();
    if !gear.is_empty() || !list.left_out.is_empty() || list.elsewhere > 0 {
        let mut about = about;
        if !gear.is_empty() {
            about.insert(0, brought(&gear));
        }
        if gear.iter().any(|l| l.key.sort == Sort::Rack) {
            about.push("Rails and screws of a rack are not counted.".into());
        }
        flow.section("Parts", &about.join(" "));
    }
    let amounts = |lines: &[&Line]| -> (Vec<Column>, bool, bool) {
        let has_stock = lines.iter().any(|l| l.from_stock() > 0.);
        let has_there = lines.iter().any(|l| l.pieces_there > 0);
        let mut columns = vec![Column::mono("To bring")];
        columns.extend(has_stock.then(|| Column::mono("From stock")));
        columns.extend(has_there.then(|| Column::mono("There already")));
        (columns, has_stock, has_there)
    };
    let cells = |line: &Line, has_stock: bool, has_there: bool| -> Vec<Cell> {
        // A run in the wall that nobody has measured is not in the sum, and no nothing either.
        let text = |n: f64, pieces: usize| match line.is_by_length() && n == 0. && pieces > 0 {
            true => "not known".to_owned(),
            false => line.amount(n, unit),
        };
        let mut out: Vec<Cell> = vec![text(line.to_bring(), line.pieces - line.pieces_there).into()];
        out.extend(has_stock.then(|| line.amount(line.from_stock(), unit).into()));
        out.extend(has_there.then(|| text(line.there, line.pieces_there).into()));
        out
    };
    if !gear.is_empty() {
        let (mut columns, has_stock, has_there) = amounts(&gear);
        let rows: Vec<Vec<Cell>> = gear
            .iter()
            .map(|l| {
                let kind = if l.key.sort == Sort::Own { "Added by hand" } else { l.key.kind.as_str() };
                let more = [
                    l.name(unit),
                    kind.to_owned(),
                    if l.watts > 0. { format!("{} W", l.watts.round()) } else { String::new() },
                    if l.weight_kg > 0. { kilos(l.weight_kg) } else { String::new() },
                ];
                cells(l, has_stock, has_there).into_iter().chain(more.map(Cell::from)).collect()
            })
            .collect();
        columns.extend([
            Column::text("Part"),
            Column::text("Type"),
            Column::mono("Power"),
            Column::mono("Weight"),
        ]);
        flow.table(&columns, &rows);
    }
    for (title, name, about, sorts) in [
        ("Modules", "Module", "What goes into the ports before the cables do.", &[Sort::Module][..]),
        ("Cables to bring", "Cable", "By kind and length.", &[Sort::Cable, Sort::Wall][..]),
    ] {
        let own = of(sorts);
        if own.is_empty() {
            continue;
        }
        flow.section(title, &format!("{} {about}", brought(&own)));
        let (mut columns, has_stock, has_there) = amounts(&own);
        let has_notes = own.iter().any(|l| !l.remark().is_empty());
        columns.push(Column::text(name));
        columns.extend(has_notes.then(|| Column::text("Note")));
        let rows: Vec<Vec<Cell>> = own
            .iter()
            .map(|l| {
                let more = std::iter::once(l.name(unit)).chain(has_notes.then(|| l.remark()));
                cells(l, has_stock, has_there).into_iter().chain(more.map(Cell::from)).collect()
            })
            .collect();
        flow.table(&columns, &rows);
    }
}

/// "3 to bring, 1 of them from stock. 8 are there already." Cable in the wall counts by its runs.
fn brought(lines: &[&Line]) -> String {
    let runs = |l: &Line, of: fn(&Line) -> f64, pieces: usize| match l.is_by_length() {
        true => pieces as f64,
        false => of(l),
    };
    let sum = |of: &dyn Fn(&Line) -> f64| lines.iter().map(|l| of(l)).sum::<f64>();
    let bring = sum(&|l| runs(l, Line::to_bring, l.pieces - l.pieces_there));
    let there = sum(&|l| runs(l, |l| l.there, l.pieces_there));
    let stock = sum(&|l| runs(l, Line::from_stock, 0));
    let mut out = match bring {
        0. => "Nothing to bring".to_owned(),
        n => format!("{n} to bring"),
    };
    if stock > 0. {
        out += &format!(", {stock} of {} from stock", if bring == 1. { "it" } else { "them" });
    }
    out += ".";
    match there {
        0. => {}
        1. => out += " 1 is there already.",
        n => out += &format!(" {n} are there already."),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexmap_model::{DeviceType, Location, LocationKind};

    use crate::cables::THROUGH;
    use crate::testing::office;

    fn words(d: &Drawing) -> Vec<&str> {
        let mut out = Vec::new();
        d.each_text(&mut |t| out.push(t.text.as_str()));
        out
    }

    /// The packet prints what each strip carries if the other feed fails, and what that counts.
    #[test]
    fn the_packet_says_what_the_loads_count_that_is_not_in_use() {
        let mut d = office();
        let mut strip = d.devices.iter().find(|d| d.rack_id.is_some()).unwrap().clone();
        strip.id = "own strip".into();
        (strip.device_type, strip.look) = (nexmap_model::DeviceType::Ups, Some("strip".into()));
        strip.power_feed = Some(nexmap_model::PowerFeed::B);
        let rack = strip.rack_id.clone().unwrap();
        d.devices.insert(strip);
        let said = |d: &Document, scope| {
            let pages =
                packet_pages(d, scope, Paper::A4, &"2026-01-02".into(), &There::Nothing, LengthUnit::Metres);
            let all: Vec<&str> = pages.iter().flat_map(words).collect();
            let all = all.join(" ");
            assert!(all.contains("if the other feed fails."), "{all}");
            all.contains("1 planned device counts here as if it were in use.")
        };
        assert!(!said(&d, Scope::All));
        d.devices.update("own strip", |d| d.status = Some(nexmap_model::Lifecycle::Planned));
        assert!(said(&d, Scope::All) && said(&d, Scope::Rack(rack.as_str())));
    }

    /// The rows of the packet below "To bring", as its tables have them.
    fn listed(d: &Document, scope: Scope, there: &There) -> Vec<(Vec<String>, String)> {
        let pages = packet_pages(d, scope, Paper::A4, &"2026-12-31".into(), there, LengthUnit::Metres);
        let mut out: Vec<(Vec<String>, String)> = Vec::new();
        for page in &pages {
            // By their lines: a title says how many numbers stand before the name.
            let mut lines: BTreeMap<i64, Vec<(f64, String)>> = BTreeMap::new();
            page.each_text(&mut |t| {
                lines.entry((t.at.y * 10.).round() as i64).or_default().push((t.at.x, t.text.clone()));
            });
            let mut numbers = 0;
            for (_, mut line) in lines {
                line.sort_by(|a, b| a.0.total_cmp(&b.0));
                let words: Vec<String> = line.into_iter().map(|w| w.1).collect();
                if words[0].eq_ignore_ascii_case("to bring") {
                    let is_name =
                        |w: &String| ["part", "module", "cable"].contains(&w.to_lowercase().as_str());
                    numbers = words.iter().position(is_name).unwrap();
                } else if numbers > 0 && words.len() > numbers && words[0].chars().all(|c| c.is_ascii_digit())
                {
                    out.push((words[..numbers].to_vec(), words[numbers].clone()));
                } else {
                    numbers = 0;
                }
            }
        }
        out
    }

    /// What to bring, what comes from stock and what is there already is in the packet what it is in the
    /// materials, whatever somebody has marked, counted or typed.
    #[test]
    fn the_packet_goes_by_the_same_list_as_the_materials() {
        let mut found = (0, 0, 0);
        for seed in 1..60_u64 {
            let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut roll = |n: u64| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state % n
            };
            let mut d = office();
            let then = d.clone();
            let ids: Vec<Id> = d.devices.iter().map(|d| d.id.clone()).collect();
            for id in &ids {
                let status =
                    [None, Some(Lifecycle::Planned), Some(Lifecycle::Active)][roll(3) as usize].clone();
                d.devices.update(id.as_str(), |d| d.status = status);
            }
            let cables: Vec<Id> = d.rack_cables.iter().map(|c| c.id.clone()).collect();
            for id in cables.iter().filter(|_| roll(4) == 0) {
                d.rack_cables.remove(id.as_str());
            }
            let there = match roll(3) {
                0 => There::Nothing,
                1 => There::Marked,
                _ => There::Version { id: "v".into(), name: "As found".into(), design: then.into() },
            };
            let unit = LengthUnit::Metres;
            for line in buying(&d, Scope::All, &there, unit).lines {
                if roll(2) == 0 {
                    let typed = roll(6).to_string();
                    nexmap_rack::buying::write(&mut d, &line, nexmap_rack::buying::Typed::Have, &typed, unit);
                }
            }
            for scope in [Scope::All, Scope::Rack("ra")] {
                let list = buying(&d, scope, &there, unit);
                let rows = listed(&d, scope, &there);
                let lines: Vec<&Line> =
                    list.lines.iter().filter(|l| !l.is_gone && !l.is_by_length()).collect();
                assert!(rows.len() >= lines.len(), "{seed}: {} of {}", rows.len(), lines.len());
                for line in lines {
                    let of = |words: &[String]| words.iter().map(|w| w.parse::<f64>().unwrap()).sum::<f64>();
                    let name = line.name(unit);
                    let fits = |own: &&(Vec<String>, String)| {
                        // A long name goes on below.
                        name.starts_with(own.1.trim_end_matches('…'))
                            && own.0[0] == line.to_bring().to_string()
                            && of(&own.0) == line.to_bring() + line.from_stock() + line.there
                    };
                    assert!(rows.iter().any(|own| fits(&own)), "{seed} {name}: {line:?} {rows:?}");
                    let (bring, stock, has) = (line.to_bring(), line.from_stock(), line.there);
                    found.0 += usize::from(bring > 0.);
                    found.1 += usize::from(stock > 0.);
                    found.2 += usize::from(has > 0.);
                }
            }
        }
        assert!(found.0 > 50 && found.1 > 50 && found.2 > 50, "{found:?}");
    }

    #[test]
    fn the_packet_and_the_parts_list_have_the_cabinet_too() {
        let mut d = Document::new("x");
        d.racks.insert(Rack { id: "r".into(), ..Rack::new("Hall", 12) });
        let bytes = crate::csv::bill_of_materials(&d, Scope::All, LengthUnit::Metres).bytes;
        let list = String::from_utf8(bytes).unwrap();
        assert!(list.contains("1,,12U floor cabinet,Rack,"), "{list}");
        let pages = packet_pages(
            &d,
            Scope::All,
            Paper::A4,
            &"2026-12-31".into(),
            &There::Nothing,
            LengthUnit::Metres,
        );
        assert!(pages.iter().any(|p| words(p).contains(&"12U floor cabinet")));
    }

    #[test]
    fn a_rack_shows_its_gear_by_name_and_unit() {
        let d = office();
        let one = elevation(&d, Scope::Rack("ra"), &ElevationOptions::default());
        let text = words(&one);
        for want in ["CR1-A", "core-01", "U17", "FRONT", "REAR", "Cisco Catalyst 9500-24Y4C", "U1–U2"] {
            assert!(text.contains(&want), "{want}");
        }
        assert!(!text.contains(&"core-02"));
        assert!(words(&elevation(&d, Scope::All, &ElevationOptions::default())).contains(&"core-02"));
    }

    #[test]
    fn a_rack_shows_only_the_cables_that_stay_in_it() {
        let d = office();
        let fleet = Fleet::new(&d);
        let cables = Cables::new(&Fronts::of(&d), None);
        let seen = |rack: &str| {
            let rack = d.racks.get(rack).unwrap();
            let drawn = cables.on(&fleet, rack, Side::Front);
            [[0x06, 0xb6, 0xd4], [0xf5, 0x9e, 0x0b]].map(|c| drawn.iter().filter(|run| run.hue == c).count())
        };
        // Two uplinks and no server cables in the first rack, the reverse in the second.
        assert_eq!((seen("ra"), seen("rb")), ([2, 0], [0, 2]));
    }

    /// A cable to another rack is not drawn, but its plug is, and it says where they go.
    #[test]
    fn a_rack_says_which_cables_leave_it() {
        let d = office();
        let fleet = Fleet::new(&d);
        let cables = Cables::new(&Fronts::of(&d), None);
        let plugs = |rack: &str| {
            let rack = d.racks.get(rack).unwrap();
            [Side::Front, Side::Rear]
                .map(|side| cables.leaving(&fleet, rack, side).len())
                .iter()
                .sum::<usize>()
        };
        assert_eq!((plugs("ra"), plugs("rb")), (4, 4));
        // Without names the other rack is the second.
        let said = |names| match names {
            true => "4 to CR1-B. Not drawn, but in the cable list.",
            false => "4 to Rack 2. Not drawn, but in the cable list.",
        };
        for scope in [Scope::Rack("ra"), Scope::All] {
            assert!(leaves_out(&d, scope));
            for names in [true, false] {
                let options = ElevationOptions { names, ..ElevationOptions::default() };
                assert!(words(&elevation(&d, scope, &options)).contains(&said(names)), "{scope:?}");
            }
            let none = ElevationOptions { cables: false, ..ElevationOptions::default() };
            assert!(!words(&elevation(&d, scope, &none)).contains(&said(true)));
        }
        let mut alone = d.clone();
        alone.devices.retain(|x| x.rack_id != Some("rb".into()));
        assert!(!leaves_out(&alone, Scope::Rack("ra")) && !leaves_out(&alone, Scope::All));
    }

    /// Every plug is in its port, with the letter of its feed, and under every cable.
    #[test]
    fn plugs_lie_under_the_cables() {
        let mut d = office();
        d.devices.update("core-01", |x| {
            for name in ["PSU 1", "PSU 2"] {
                let mut port = x.interfaces[0].clone();
                (port.id, port.name, port.side) = (name.into(), name.into(), Some(nexmap_model::Face::Rear));
                x.interfaces.push(port);
            }
        });
        for (inlet, strip) in ["PSU 1", "PSU 2"].map(Id::from).iter().zip(["pdu-a-a", "pdu-a-b"]) {
            let at = |device: &str, port: &Id| nexmap_model::PortRef {
                device_id: device.into(),
                iface_id: port.clone(),
            };
            let outlet = d.devices.get(strip).unwrap().interfaces[3].id.clone();
            d.rack_cables.insert(nexmap_model::RackCable::new(
                at(strip, &outlet),
                at("core-01", inlet),
                "#262626",
            ));
        }
        let fleet = Fleet::new(&d);
        let cables = Cables::new(&Fronts::of(&d), None);
        let items = cables.lines(&fleet, d.racks.get("ra").unwrap(), Side::Rear);
        let letters: Vec<&str> = items
            .iter()
            .filter_map(|i| match i {
                Item::Text(t) => Some(t.text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(letters, ["A", "A", "B", "B"]);
        let last = items.iter().rposition(|i| matches!(i, Item::Rect { .. })).unwrap();
        let first = items.iter().position(|i| matches!(i, Item::Path { .. })).unwrap();
        assert!(last < first);
    }

    #[test]
    fn a_cable_from_front_to_back_is_on_both_sides() {
        let mut d = office();
        let far = |c: &nexmap_model::RackCable| c.b_end.clone();
        let id = d.rack_cables.iter().find(|c| c.color == "#f59e0b").map(|c| c.id.clone()).unwrap();
        let end = far(d.rack_cables.get(id.as_str()).unwrap());
        d.devices.update(end.device_id.as_str(), |x| {
            for port in x.interfaces.iter_mut().filter(|p| p.id == end.iface_id) {
                (port.side, port.part_id) = (Some(nexmap_model::Face::Rear), None);
            }
        });
        let fleet = Fleet::new(&d);
        let cables = Cables::new(&Fronts::of(&d), None);
        let rack = d.racks.get("rb").unwrap();
        let ends = |side| -> Vec<[End; 2]> {
            cables.on(&fleet, rack, side).iter().map(|r| r.ends).filter(|e| e[0] != e[1]).collect()
        };
        let [mut front, rear] = [Side::Front, Side::Rear].map(ends);
        assert_eq!((front.len(), rear.len()), (1, 1));
        front[0].reverse();
        assert_eq!(front, rear);
        assert!(words(&elevation(&d, Scope::All, &ElevationOptions::default())).contains(&THROUGH));
    }

    #[test]
    fn a_wall_rack_drawn_alone_is_not_mostly_wall() {
        let kind = nexmap_rack::catalogue::rack_kind("wall-12u").unwrap();
        let mut d = Document::new("Depot");
        d.racks.insert(Rack { floor_mm: Some(1300.), ..kind.rack("Wall") });
        let one = d.racks.at(0).unwrap().id.clone();
        let high =
            |d: &Document| elevation(d, Scope::Rack(one.as_str()), &ElevationOptions::default()).view.height;
        assert!(high(&d) < 2. * cabinet_size(d.racks.at(0).unwrap()).1);
        let (png, turned) = elevation_preview(&d, Scope::All, &ElevationOptions::default(), Paper::A4, 400.)
            .unwrap()
            .unwrap();
        assert!(turned && png.starts_with(b"\x89PNG"));
    }

    /// Whoever ticks off the packet meets each cable in one list, and counts patch cords as such.
    #[test]
    fn a_cord_is_ticked_once_and_runs_are_told_from_patch_cords() {
        let mut d = Document::new("Shop");
        d.racks.insert(Rack { id: "r1".into(), ..Rack::new("Rack 1", 24) });
        let mount = |d: &mut Document, key: &str, ru| {
            let gear = nexmap_rack::catalogue::gear(key).unwrap();
            nexmap_rack::placement::mount_new(d, gear, "r1", &gear.slot(ru, gear.span)).unwrap()
        };
        let (switch, other, strip) =
            (mount(&mut d, "sw-24", 5), mount(&mut d, "sw-24", 7), mount(&mut d, "pdu-1u", 1));
        let camera = nexmap_rack::catalogue::gear("sw-4").unwrap().device("Camera", "l".into());
        let camera = Device { ru: None, rack_id: None, name: "Camera".into(), ..camera };
        let on_wall = camera.id.clone();
        d.devices.insert(camera);
        let end = |d: &Document, id: &Id, is: &dyn Fn(&nexmap_model::Interface) -> bool| {
            let device = d.devices.get(id.as_str()).unwrap();
            let port = device.interfaces.iter().find(|p| is(p)).unwrap();
            PortRef { device_id: id.clone(), iface_id: port.id.clone() }
        };
        let named = |name: &'static str| move |p: &nexmap_model::Interface| p.name == name;
        let supply =
            nexmap_rack::parts::supplies_of(d.devices.get(switch.as_str()).unwrap())[0].part.id.clone();
        let outlet = schedules::power_cord_rows(&d, Scope::All)[0].outlet.clone();
        let joined = [
            (end(&d, &switch, &named("Gi1/0/1")), end(&d, &other, &named("Gi1/0/1"))),
            (end(&d, &switch, &named("Gi1/0/2")), end(&d, &on_wall, &named("Gi1/0/1"))),
            (
                end(&d, &switch, &|p| p.part_id.as_ref() == Some(&supply)),
                end(&d, &strip, &|p| p.name == outlet),
            ),
        ];
        for (a, b) in joined {
            nexmap_rack::cabling::connect(&mut d, a, b, "#2563eb", LengthUnit::Metres).unwrap();
        }
        let cord = d.rack_cables.iter().last().unwrap().id.clone();
        d.rack_cables
            .update(cord.as_str(), |c| (c.label, c.length_ft) = (Some("PWR-7".into()), Some(3.28084)));
        let pages = packet_pages(
            &d,
            Scope::Rack("r1"),
            Paper::A4,
            &Stamp::default(),
            &There::Nothing,
            LengthUnit::Metres,
        );
        let all: Vec<&str> = pages.iter().flat_map(words).collect();
        let said = all.join(" ");
        assert_eq!(all.iter().filter(|w| **w == "PWR-7").count(), 1, "{said}");
        for want in [
            "2 cables: 1 between gear in racks, 1 to things outside the racks. 1 more is below",
            "1 thing outside this rack is not in this list.",
            "not drawn yet",
        ] {
            assert!(said.contains(want), "{want}: {said}");
        }
        assert!(all.contains(&"Cables") && !all.contains(&"Patch cables"));
    }

    #[test]
    fn everything_stays_inside_the_picture() {
        inside(&elevation(&office(), Scope::All, &ElevationOptions::default()));
    }

    #[test]
    fn damaged_racks_draw_without_trouble() {
        let mut d = office();
        d.racks.update("ra", |r| r.ru_height = i32::MAX);
        for (id, ru, span) in [("fw-01", i32::MAX, i32::MAX), ("core-01", i32::MIN, 1), ("acc-01", 5, -7)] {
            d.devices.update(id, |x| (x.ru, x.ru_span) = (Some(ru), Some(span)));
        }
        assert!(!elevation_svg(&d, Scope::All, &ElevationOptions::default()).bytes.is_empty());
        assert!(
            !install_packet(&d, Scope::Rack("gone"), Paper::A4, "", &There::Nothing, LengthUnit::Feet)
                .bytes
                .is_empty()
        );
        assert!(
            !elevation_pdf(&Document::new("x"), Scope::All, &ElevationOptions::default(), Paper::A4)
                .bytes
                .is_empty()
        );
    }

    fn noted() -> Document {
        let mut d = office();
        rack_notes::add(&mut d, "ra", Some(&"core-01".into()), "Core switch", "Moves on Friday night")
            .unwrap();
        rack_notes::add_written(&mut d, "ra", rack_notes::Written::TitleBlock).unwrap();
        rack_notes::add_written(&mut d, "ra", rack_notes::Written::Legend).unwrap();
        d
    }

    fn inside(drawing: &Drawing) {
        let v = drawing.view;
        for item in &drawing.items {
            let b = item.bounds().unwrap();
            let fits = b.x >= 0. && b.y >= 0. && b.x + b.width <= v.width && b.y + b.height <= v.height;
            assert!(fits, "{b:?} in {v:?}");
        }
    }

    #[test]
    fn notes_are_drawn_with_their_own_rack_on_every_elevation() {
        let d = noted();
        let says = |scope, options: &ElevationOptions| {
            words(&elevation(&d, scope, options)).contains(&"Core switch")
        };
        let all = ElevationOptions::default();
        let plain = ElevationOptions {
            rear: false,
            names: false,
            cables: false,
            ground: None,
            by_kind: None,
            unit: LengthUnit::Metres,
            author: String::new(),
        };
        for options in [&all, &plain] {
            assert!(says(Scope::Rack("ra"), options) && says(Scope::All, options));
            assert!(!says(Scope::Rack("rb"), options));
            inside(&elevation(&d, Scope::All, options));
        }
        let drawing = elevation(&d, Scope::Rack("ra"), &all);
        // The legend's lines are words beside a colour, never the colour's code.
        assert!(words(&drawing).iter().any(|w| w.starts_with("Blue, ")));
        assert!(!words(&drawing).iter().any(|w| w.contains('#')));
        let page = |d: &Document| {
            let fleet = Fleet::new(d);
            elevation_page(
                &fleet,
                &Fronts::of(d),
                d.racks.get("ra").unwrap(),
                &all,
                Paper::A4,
                &Head::default(),
            )
        };
        assert!(words(&page(&d)).contains(&"Core switch"));
        assert!(!words(&page(&office())).contains(&"Core switch"));
    }

    #[test]
    fn a_note_put_anywhere_still_fits_the_picture() {
        let mut d = noted();
        let ids: Vec<Id> = d.objects.iter().filter(|o| o.y >= 0.).map(|o| o.id.clone()).collect();
        let places = [(-900., -400.), (2400., 4000.), (100., 100.), (f64::NAN, f64::INFINITY)];
        for (id, (x, y)) in ids.iter().zip(places.into_iter().cycle()) {
            d.objects.update(id.as_str(), |o| (o.x, o.y) = (x, y));
        }
        inside(&elevation(&d, Scope::All, &ElevationOptions::default()));
        inside(&elevation(&d, Scope::Rack("ra"), &ElevationOptions { names: false, ..Default::default() }));
    }

    /// A school with a floor rack and three wall cabinets, each in its own area.
    fn school() -> Document {
        let mut d = Document::new("Alder School");
        nexmap_rack::templates::template("site-school").unwrap().add_to(&mut d);
        d
    }

    fn all_pages(d: &Document, scope: Scope) -> Vec<Vec<String>> {
        let fleet = Fleet::new(d);
        let options = ElevationOptions { unit: LengthUnit::Metres, ..Default::default() };
        let one = |rack: &Rack| {
            vec![elevation_page(&fleet, &Fronts::of(d), rack, &options, Paper::A4, &Head::default())]
        };
        let pages = by_area(&fleet, &Fronts::of(d), scope, &options, Paper::A4, &Head::default(), one);
        pages.iter().map(|p| words(p).into_iter().map(str::to_owned).collect()).collect()
    }

    #[test]
    fn a_drawing_goes_area_by_area_after_a_list_that_names_the_right_pages() {
        let d = school();
        let pages = all_pages(&d, Scope::All);
        let first = &pages[0];
        assert!(first.contains(&"Where the racks are".to_owned()));
        let rows = areas::area_rows(&d);
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Comms room", "Library", "Science block", "Sports hall"]);
        for name in names {
            let at = first.iter().position(|w| w == name).unwrap();
            let page: usize = first[at..].iter().find_map(|w| w.parse().ok().filter(|n| *n > 1)).unwrap();
            assert_eq!(pages[page - 1][0], name, "page {page}");
        }
        // One area alone needs no list, and brings nothing of the others.
        let hall = rows[3].place.as_ref().map(Id::as_str);
        let one = all_pages(&d, Scope::Area(hall));
        assert_eq!(one[0][0], "Sports hall");
        assert_eq!(one.len(), 2);
        assert!(one[0].iter().any(|w| w.contains("Bring a ladder")));
        assert!(one[0].contains(&"210 m".to_owned()));
        // Without places it is as it always was: a page for each rack.
        let mut plain = d.clone();
        for id in d.racks.ids() {
            plain.racks.update(id.as_str(), |r| r.location_id = None);
        }
        assert_eq!(all_pages(&plain, Scope::All).len(), 4);
    }

    #[test]
    fn a_bracket_is_drawn_with_its_fronts_and_as_it_hangs() {
        let mut d = Document::new("Shop");
        let rack = nexmap_rack::templates::template("counter-bracket-5u").unwrap().add_to(&mut d).unwrap();
        for facing in mounting::Facing::ALL {
            d.racks.update(rack.as_str(), |r| r.post_type = Some(facing.post_type()));
            let drawing = elevation(&d, Scope::All, &ElevationOptions::default());
            inside(&drawing);
            let said = words(&drawing);
            assert!(said.contains(&mounting::faces(facing)) && said.contains(&"wall"), "{said:?}");
            for name in ["counter-panel", "counter-sw", "counter-fw", "counter-ups"] {
                assert_eq!(said.iter().filter(|w| **w == name).count(), 1, "{said:?}");
            }
        }
        assert_eq!(all_pages(&d, Scope::All).len(), 1);
    }

    #[test]
    fn a_room_that_waits_for_a_rack_is_listed_and_has_no_page() {
        let mut d = school();
        let before = all_pages(&d, Scope::All).len();
        areas::make(&mut d, "Boiler house", None, None);
        let pages = all_pages(&d, Scope::All);
        assert_eq!(pages.len(), before);
        assert_eq!(pages.iter().filter(|p| p.contains(&"Boiler house".to_owned())).count(), 1);
        assert!(String::from_utf8_lossy(&crate::csv::areas(&d).bytes).contains("Boiler house"));
        // Where no rack is in a room, the drawing is as it is without rooms.
        let ids: Vec<Id> = d.racks.ids().cloned().collect();
        areas::put(&mut d, &ids, None, None);
        assert_eq!(all_pages(&d, Scope::All).len(), 4);
    }

    #[test]
    fn a_cable_between_areas_without_a_length_is_said_to_have_none() {
        let mut d = school();
        for id in d.rack_cables.ids().cloned().collect::<Vec<_>>() {
            d.rack_cables.update(id.as_str(), |c| c.length_ft = None);
        }
        let first = &all_pages(&d, Scope::All)[0];
        assert_eq!(first.iter().filter(|w| *w == "not known").count(), 6);
        let packet =
            packet_pages(&d, Scope::All, Paper::A4, &Stamp::from(""), &There::Nothing, LengthUnit::Feet);
        assert!(
            packet.iter().any(|p| words(p).iter().any(|w| w.contains("Cabling and power"))
                && words(p).contains(&"not known"))
        );
    }

    #[test]
    fn a_wall_rack_is_drawn_and_said_to_hang() {
        let mut d = school();
        let id = d.racks.iter().find(|r| r.name == "Library").unwrap().id.clone();
        d.racks.update(id.as_str(), |r| r.floor_mm = Some(1234.));
        for scope in [Scope::All, Scope::Rack(id.as_str())] {
            let drawing = elevation(&d, scope, &ElevationOptions::default());
            inside(&drawing);
            assert!(words(&drawing).contains(&"1,234 mm"));
        }
        let page = all_pages(
            &d,
            Scope::Area(d.racks.get(id.as_str()).unwrap().location_id.as_ref().map(Id::as_str)),
        );
        assert!(page[0].contains(&"Wall, 1,234 mm up".to_owned()));
        assert!(page[1].iter().any(|w| w.contains("On the wall, 1,234 mm above the floor")));
        // Nobody is to drill where NexMap happens to draw it.
        d.racks.update(id.as_str(), |r| r.floor_mm = None);
        let drawing = elevation(&d, Scope::Rack(id.as_str()), &ElevationOptions::default());
        assert!(words(&drawing).contains(&"height not set"));
        let room = d.racks.get(id.as_str()).unwrap().location_id.clone();
        let page = all_pages(&d, Scope::Area(room.as_ref().map(Id::as_str)));
        assert!(page[0].contains(&"Wall, height not set".to_owned()));
    }

    #[test]
    fn the_packet_marks_lengths_that_are_estimated() {
        let mut d = school();
        let packet = |d: &Document| {
            let pages =
                packet_pages(d, Scope::All, Paper::A4, &Stamp::from(""), &There::Nothing, LengthUnit::Metres);
            pages.iter().flat_map(words).map(str::to_owned).collect::<Vec<_>>()
        };
        let about = |d: &Document| packet(d).iter().filter(|w| w.starts_with("about ")).count();
        for id in d.rack_cables.ids().cloned().collect::<Vec<_>>() {
            d.rack_cables.update(id.as_str(), |c| c.give_length(Some(10.)));
        }
        let cords = about(&d);
        for id in d.rack_cables.ids().cloned().collect::<Vec<_>>() {
            d.rack_cables.update(id.as_str(), |c| c.estimate(Some(10.)));
        }
        assert!(about(&d) > cords + 5, "{cords}");
        assert!(packet(&d).iter().any(|w| w.contains("the one NexMap uses for its kind")));
    }

    #[test]
    fn odd_areas_draw_without_trouble() {
        let mut d = school();
        let ids: Vec<Id> = d.locations.ids().cloned().collect();
        for (i, id) in ids.iter().enumerate() {
            d.locations.update(id.as_str(), |l| {
                l.name = ["", "\u{0}\n", "A very long name ".repeat(60).as_str()][i % 3].to_owned();
                l.color = Some("nonsense".into());
                l.notes = Some("line\n".repeat(5000));
            });
        }
        for id in d.racks.ids().cloned().collect::<Vec<_>>() {
            d.racks.update(id.as_str(), |r| (r.floor_mm, r.depth_mm) = (Some(f64::MAX), Some(f64::NAN)));
        }
        inside(&elevation(&d, Scope::All, &ElevationOptions::default()));
        assert!(!elevation_pdf(&d, Scope::All, &ElevationOptions::default(), Paper::Letter).bytes.is_empty());
        assert!(
            !elevation_pdf(&d, Scope::Area(Some("gone")), &ElevationOptions::default(), Paper::A4)
                .bytes
                .is_empty()
        );
        assert!(
            !elevation_pdf(&d, Scope::Area(None), &ElevationOptions::default(), Paper::A4).bytes.is_empty()
        );
    }

    #[test]
    fn each_kind_of_cable_has_a_form_and_a_place_in_the_key() {
        let mut d = office();
        let one = |d: &Document, options: &ElevationOptions| elevation(d, Scope::All, options);
        let plain = one(&d, &ElevationOptions::default());
        assert!(words(&plain).contains(&"CABLES"));
        let id = d.rack_cables.iter().find(|c| c.kind.is_none()).map(|c| c.id.clone()).unwrap();
        d.rack_cables.update(id.as_str(), |c| c.kind = Some(nexmap_model::CableKind::Aoc));
        // Told apart without colour: the same cable in the same colour is drawn another way.
        assert_ne!(one(&d, &ElevationOptions::default()).items, plain.items);
        let none = ElevationOptions { cables: false, ..ElevationOptions::default() };
        assert!(!words(&one(&d, &none)).contains(&"CABLES"));
        let by_kind = Some(nexmap_rack::joining::usual_colours());
        let kinds = ElevationOptions { by_kind, ..ElevationOptions::default() };
        assert_ne!(one(&d, &kinds).items, one(&d, &ElevationOptions::default()).items);
    }

    /// Two racks in each of two rooms, one room in each of two sites, with cables between them all,
    /// and words of its own in every field.
    fn wrens() -> Document {
        let mut d = Document::new("Wren Quarry");
        let mut ports = Vec::new();
        for site in ["Wren North", "Wren South"] {
            let place = |name: &str, kind, up: Option<&Id>| Location {
                parent_id: up.cloned(),
                notes: Some("wren notes".into()),
                code: Some("wren-code".into()),
                ..Location::new(name, kind)
            };
            let top = place(site, LocationKind::Site, None);
            let room = place("Wren cellar", LocationKind::Room, Some(&top.id));
            for n in 1..3 {
                let rack = Rack {
                    location_id: Some(room.id.clone()),
                    site: Some("Wren yard".into()),
                    notes: Some("wren notes".into()),
                    ..Rack::new(format!("Wren rack {n}"), 12)
                };
                let mut device = Device::new(DeviceType::Switch, 0., 0., Id::from("layer"));
                (device.name, device.rack_id) = ("wren-core".into(), Some(rack.id.clone()));
                (device.ru, device.ru_span) = (Some(3), Some(1));
                let own = |text: &str| Some(format!("wren {text}"));
                (device.hostname, device.owner, device.role) = (own("host"), own("owner"), own("role"));
                (device.vendor, device.model, device.serial) = (own("maker"), own("model"), own("serial"));
                (device.notes, device.location, device.asset_tag) = (own("notes"), own("place"), own("tag"));
                (device.management_ip, device.system) = (Some("10.77.41.7".into()), own("system"));
                for name in ["wren port", "lan 10.77.41.9", "02:4b:1d:77:19:2b", "Gi1/0/7"] {
                    let port = nexmap_model::Interface {
                        notes: own("port notes"),
                        ip: Some("10.77.41.8/24".into()),
                        ..nexmap_model::Interface::new(name)
                    };
                    ports.push(PortRef { device_id: device.id.clone(), iface_id: port.id.clone() });
                    device.interfaces.push(port);
                }
                let role = Some("title-block".into());
                let mut block = CanvasObject::text(700., 100., "Wren title", Id::from("layer"));
                if let ObjectContent::Text { role: own, rack_scope, .. } = &mut block.content {
                    (*own, *rack_scope) = (role, Some(rack.id.clone()));
                }
                d.objects.insert(block);
                d.devices.insert(device);
                d.racks.insert(rack);
            }
            d.locations.extend([top, room]);
        }
        // Ports 0 to 3 are of the first rack, and so on.
        for (a, b) in [(0, 4), (1, 8), (2, 9), (3, 12), (5, 13), (10, 14), (11, 7)] {
            let mut cable = nexmap_model::RackCable::new(ports[a].clone(), ports[b].clone(), "#2563eb");
            cable.label = Some("WREN-C1".into());
            d.rack_cables.insert(cable);
        }
        d
    }

    #[test]
    fn without_names_no_drawing_of_racks_says_one() {
        let d = wrens();
        let pages = |scope, options: &ElevationOptions| {
            taken(&d, scope, options, |d, fronts, scope, options| {
                elevation_pages(d, fronts, scope, options, Paper::A4)
            })
        };
        let tells = |text: &str| {
            let low = text.to_lowercase();
            low.contains("wren") || low.contains("10.77") || low.contains("02:4b")
        };
        let all = ElevationOptions::default();
        let bare = ElevationOptions { names: false, ..all.clone() };
        let room = d.racks.at(0).and_then(|r| r.location_id.clone());
        let rack = d.racks.at(3).map(|r| r.id.clone()).unwrap();
        for scope in [Scope::All, Scope::Area(room.as_ref().map(Id::as_str)), Scope::Rack(rack.as_str())] {
            let said = |options: &ElevationOptions| -> Vec<String> {
                let mut drawings = pages(scope, options);
                drawings.push(elevation(&d, scope, options));
                let own = drawings.iter().flat_map(|p| words(p).into_iter().chain([p.title.as_str()]));
                own.map(str::to_owned).collect()
            };
            assert!(said(&all).iter().any(|t| tells(t)));
            let said = said(&bare);
            let found: Vec<&String> = said.iter().filter(|t| tells(t)).collect();
            assert!(found.is_empty(), "{scope:?} {found:?}");
            assert!(said.iter().any(|t| t.starts_with("Rack ")), "{said:?}");
            for made in [elevation_svg(&d, scope, &bare), elevation_pdf(&d, scope, &bare, Paper::A4)] {
                assert!(!tells(&made.file_name) && !tells(&String::from_utf8_lossy(&made.bytes)));
            }
        }
        // The list of cables between the rooms says the same of a thing each time.
        let pages = pages(Scope::All, &bare);
        let first = words(&pages[0]);
        for text in ["Room A", "Room B", "Rack 1 U3", "Rack 4 U3"] {
            assert!(first.contains(&text), "{text} {first:?}");
        }
    }

    #[test]
    fn fronts_look_the_same_without_names() {
        let mut d = school();
        d.rack_cables.retain(|_| false);
        let boxes = |names| {
            let options = ElevationOptions { names, cables: false, ..Default::default() };
            let items = taken(&d, Scope::All, &options, |document, fronts, _, _| {
                let fleet = Fleet::new(document);
                let on = |rack: &&Rack| cabinet(&fleet, fronts, rack, Side::Front, &Cables::default(), true);
                fleet.racks().iter().flat_map(on).collect()
            });
            let text = svg::write(&Drawing { items, ..Drawing::default() }, Fonts::Named);
            // The ids are other ones.
            let parts = text.split(" data-id=\"");
            parts
                .enumerate()
                .map(|(i, p)| if i == 0 { p } else { p.split_once('"').unwrap().1 }.to_owned())
                .collect::<String>()
        };
        assert!(boxes(true) == boxes(false));
    }
}
