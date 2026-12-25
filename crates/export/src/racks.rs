//! Rack drawings, and the packet an installer takes to the rack.

use std::collections::{BTreeMap, HashMap};

use nexmap_art::Rgb;
use nexmap_engine::{LengthUnit, topology::display_name};
use nexmap_model::{Block, CanvasObject, Device, Document, Id, ObjectContent, Point, Rack, Rect};
use nexmap_rack::{
    Fleet, Side,
    budget::rack_budget,
    cabling::{CablePath, cable_paths},
    faceplate::{Detail, Faceplate, Light, Material, face_seen},
    layout::{Row, UNIT_MM, cabinet_size, device_rect, unit_top},
    notes as rack_notes,
    placement::{Fixing, Slot},
    power::kilowatts,
    schedules::{self, Scope},
};

use crate::{
    Export, ExportError,
    colour::{self, BODY, INK, MUTED, WHITE, mix},
    diagram::notes,
    draw::{Affine, Anchor, Drawing, Item, Paint, Text},
    fonts::Font,
    names::{self, filled, line, short},
    pdf, progress, raster,
    sheet::{self, Cell, Column, Flow, Page, Paper, Stamp},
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
    /// Who drew it, for the foot of a page. Empty when nobody is to be named.
    pub author: String,
}

impl Default for ElevationOptions {
    fn default() -> Self {
        Self { rear: true, cables: true, names: true, ground: Some(WHITE), author: String::new() }
    }
}

/// Room for the unit numbers at a rack's left.
const RULER: f64 = 44.;
/// Room for the names between front and rear.
const NAMES: f64 = 330.;
const HEAD: f64 = 92.;
/// Between one rack and the next.
const APART: f64 = 90.;
const PADDING: f64 = 48.;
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
    items.push(Item::Rect { rect: at, radius: 1.5, paint: Paint::line([0x4a; 3], 1.3) });
}

/// Where every cable runs, worked out once for all racks.
#[derive(Default)]
struct Cables {
    row: Row,
    paths: Vec<CablePath>,
}

impl Cables {
    fn new(fleet: &Fleet) -> Self {
        let row = Row::new(fleet.racks());
        let paths = cable_paths(fleet, &row);
        Self { row, paths }
    }

    /// The cables that stay on one face of a rack. A run to another rack is in the
    /// schedule instead: a line that leaves the picture helps nobody.
    fn lines(&self, fleet: &Fleet, rack: &Rack, view: Side) -> Vec<Item> {
        let mut items = Vec::new();
        let Some(home) = self.row.cabinets.iter().find(|c| c.rack == rack.id).map(|c| c.rect) else {
            return items;
        };
        for path in &self.paths {
            let inside = path.points.first().is_some_and(|p| home.contains(*p));
            let cable = fleet.document.rack_cables.get(path.cable.as_str());
            let Some(cable) = cable.filter(|_| inside && !path.overhead && path.sides == [view; 2]) else {
                continue;
            };
            let points: Vec<Point> =
                path.points.iter().map(|p| Point { x: p.x - home.x, y: p.y - home.y }).collect();
            let hue = colour::or(Some(&cable.color), [0x6b, 0x72, 0x80]);
            let shade = mix(hue, colour::BLACK, 0.45);
            items.push(Item::line(&points, Paint::line(shade, 6.4)));
            items.push(Item::line(&points, Paint::line(hue, 4.2)));
            let ends = [points.first(), points.last()].into_iter().flatten();
            items.extend(ends.map(|p| Item::dot(*p, 4.6, Paint::fill(hue).edge(shade, 1.2))));
        }
        items
    }
}

/// One face of a cabinet: its frame, unit numbers, gear and cables.
fn cabinet(fleet: &Fleet, rack: &Rack, view: Side, cables: &Cables, full: bool) -> Vec<Item> {
    let (width, height) = cabinet_size(rack);
    let mut items = vec![
        Item::rect(0., 0., width, height, 6., Paint::fill([0xf1; 3]).edge([0x5a; 3], 2.4)),
        Item::rect(58.7, 60., width - 117.4, height - 120., 0., Paint::fill([0xe4; 3]).edge([0xb4; 3], 1.2)),
    ];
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
    let gear = fleet.gear_in(rack.id.as_str());
    let detail = if full { Detail::Full } else { Detail::Low };
    // Gear seen from behind lies under what is mounted on this side.
    let mut order: Vec<&&Device> = gear.iter().collect();
    order.sort_by_key(|d| Slot::of(d).side == view);
    for device in order {
        let Some(face) = face_seen(device, view, detail) else { continue };
        let slot = Slot::of(device);
        let mut at = device_rect(rack, device);
        if slot.side != view {
            // Walking round the rack swaps left and right.
            at.x = width - at.x - at.width;
        }
        // Gear placed outside its rack is reported by validation, not drawn over.
        if at.y < -1. || at.y + at.height > height + 1. {
            continue;
        }
        let mut own = Vec::new();
        faceplate(&face, at, &mut own);
        items.push(Item::group(Some(device.id.as_str().to_owned()), own));
    }
    items.extend(cables.lines(fleet, rack, view));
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
fn title(fleet: &Fleet, rack: &Rack, width: f64) -> Vec<Item> {
    let budget = rack_budget(rack, fleet.gear_in(rack.id.as_str()));
    let mut facts = vec![format!("{} U", budget.height), format!("{} free", budget.free())];
    if budget.watts > 0. {
        facts.push(kilowatts(budget.watts));
    }
    if budget.weight_kg > 0. {
        facts.push(format!("{} kg", budget.weight_kg.round()));
    }
    vec![
        Item::Text(Text::new(0., 26., 28., short(&rack.name, 60)).font(Font::SansSemi).fit(width)),
        Item::Text(Text::new(0., 50., 14., facts.join("  ·  ")).font(Font::Mono).colour(MUTED)),
    ]
}

fn scope_racks<'a>(fleet: &Fleet<'a>, scope: Scope) -> Vec<&'a Rack> {
    let covers = |r: &&Rack| match scope {
        Scope::Rack(id) => r.id.as_str() == id,
        Scope::All => true,
    };
    fleet.racks().iter().copied().filter(covers).collect()
}

/// Draws one rack or all of them, front and rear. A unit of the drawing is a
/// millimetre of the rack.
pub fn elevation(document: &Document, scope: Scope, options: &ElevationOptions) -> Drawing {
    let fleet = Fleet::new(document);
    draw_racks(&fleet, &scope_racks(&fleet, scope), options)
}

fn draw_racks(fleet: &Fleet, racks: &[&Rack], options: &ElevationOptions) -> Drawing {
    let full = racks.len() <= MOST_RACKS_IN_FULL;
    let cables = if options.cables && full { Cables::new(fleet) } else { Cables::default() };
    let tallest = racks.iter().map(|r| cabinet_size(r).1).fold(0., f64::max);
    let mut notes: Vec<Vec<Note>> = racks.iter().map(|r| notes_on(fleet.document, r)).collect();
    let reaches: Vec<[f64; 4]> = racks.iter().zip(&notes).map(|(r, n)| reach(n, cabinet_size(r))).collect();
    // Racks of different heights stand on one floor, so they rise together.
    let rise = reaches.iter().map(|r| r[2]).fold(0., f64::max);
    let mut items = Vec::new();
    let mut x = PADDING;
    let mut foot = 0f64;
    for ((rack, notes), [left, right, up, down]) in racks.iter().zip(&mut notes).zip(&reaches) {
        let (width, height) = cabinet_size(rack);
        let top = PADDING + HEAD + rise + tallest - height;
        x += left;
        let names = if options.names { NAMES } else { 0. };
        // Notes stand between the names and the back of the rack.
        let room = if *right > 0. { right + 24. } else { 0. };
        let gap = if options.names { 0. } else { 40. };
        let span = RULER + width + names + room + if options.rear { gap + RULER + width } else { 0. };
        items.push(Item::placed(
            Affine::shift(x + RULER, top - HEAD - up),
            None,
            title(fleet, rack, span - RULER),
        ));
        let mut faces = vec![(x + RULER, Side::Front, "Front")];
        if options.rear {
            faces.push((x + RULER + width + names + room + gap + RULER, Side::Rear, "Rear"));
        }
        for (left, side, word) in faces {
            let word = Text::eyebrow(0., -12., 12., word);
            let mut face = vec![Item::Text(word)];
            face.extend(cabinet(fleet, rack, side, &cables, full));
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
        if options.names && !rails.is_empty() {
            let y = top + height + 26.;
            items.push(Item::Text(Text::eyebrow(x + RULER, y, 12., "Side rails")));
            let text = Text::new(x + RULER + 110., y, 14., rails.join(", ")).colour(BODY);
            // Notes that hang below the rack keep to the right of this line.
            let wide = if *down > 0. { width } else { span - RULER };
            items.push(Item::Text(text.fit(wide - 110.)));
            foot = foot.max(34.);
        }
        x += span + APART;
    }
    let mut view = Rect {
        x: 0.,
        y: 0.,
        width: (x - APART + PADDING).max(480.),
        height: 2. * PADDING + HEAD + rise + tallest + foot,
    };
    if racks.is_empty() {
        view = Rect { x: 0., y: 0., width: 480., height: 240. };
        let text =
            Text::new(240., 125., 15., "There are no racks to draw").colour(MUTED).anchor(Anchor::Middle);
        items = vec![Item::Text(text)];
    }
    Drawing {
        title: format!("{} racks", document_name(fleet.document)),
        view,
        ground: options.ground,
        items,
        ..Drawing::default()
    }
}

fn document_name(document: &Document) -> String {
    line(&document.project.name, 200)
}

/// "Harbour Street CR1-A elevation"
fn stem(document: &Document, scope: Scope, what: &str) -> String {
    let rack = match scope {
        Scope::Rack(id) => document.racks.get(id).map_or("rack".into(), |r| line(&r.name, 60)),
        Scope::All => "racks".into(),
    };
    format!("{} {rack} {what}", document.project.name)
}

pub fn elevation_svg(document: &Document, scope: Scope, options: &ElevationOptions) -> Export {
    Export {
        file_name: names::file_name(&stem(document, scope, "elevation"), "svg"),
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
        file_name: names::file_name(&stem(document, scope, "elevation"), "png"),
        media_type: "image/png",
        bytes,
        notes: plan.note(scale).into_iter().collect(),
    })
}

/// A page for each rack, turned whichever way shows it larger.
pub fn elevation_pdf(document: &Document, scope: Scope, options: &ElevationOptions, paper: Paper) -> Export {
    let fleet = Fleet::new(document);
    let mut pages: Vec<Drawing> =
        scope_racks(&fleet, scope).into_iter().map(|r| elevation_page(&fleet, r, options, paper)).collect();
    if pages.is_empty() {
        pages.push(nothing(document, paper));
    }
    let stamp = Stamp { date: names::today(), author: options.author.clone() };
    sheet::number(&mut pages, &stamp, 0);
    Export {
        file_name: names::file_name(&stem(document, scope, "elevation"), "pdf"),
        media_type: "application/pdf",
        bytes: pdf::write(&pages, &pdf::Meta { title: &document.project.name, true_size: false }),
        notes: Vec::new(),
    }
}

fn nothing(document: &Document, paper: Paper) -> Drawing {
    let mut flow = Flow::new(Page { paper, landscape: false }, "Racks", &document.project.name);
    flow.paragraph("There are no racks in this design.", 10., Font::Sans, MUTED, 0.);
    flow.pages.remove(0)
}

fn elevation_page(fleet: &Fleet, rack: &Rack, options: &ElevationOptions, paper: Paper) -> Drawing {
    let drawing = draw_racks(fleet, &[rack], &ElevationOptions { ground: Some(WHITE), ..options.clone() });
    let ratio = |body: Rect| (body.width / drawing.view.width).min(body.height / drawing.view.height);
    let [upright, turned] = [false, true].map(|landscape| Page { paper, landscape });
    let page = if ratio(turned.body()) > ratio(upright.body()) { turned } else { upright };
    let body = page.body();
    let k = ratio(body).min(0.75);
    let mut out = sheet::blank(page);
    sheet::heading(&mut out, &format!("{} elevation", line(&rack.name, 80)), &fleet.document.project.name);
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
    unit: LengthUnit,
) -> Export {
    let pages = packet_pages(document, scope, paper, &stamp.into(), unit);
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
    unit: LengthUnit,
    dots: f64,
) -> Result<Export, ExportError> {
    let pages = packet_pages(document, scope, paper, &stamp.into(), unit);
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

fn packet_pages(
    document: &Document,
    scope: Scope,
    paper: Paper,
    stamp: &Stamp,
    unit: LengthUnit,
) -> Vec<Drawing> {
    let fleet = Fleet::new(document);
    let racks = scope_racks(&fleet, scope);
    let mut pages = Vec::new();
    let page = Page { paper, landscape: true };
    let project = &document.project.name;
    let mut by_rack: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for object in document.objects.iter() {
        if let ObjectContent::Text { blocks, rack_scope: Some(rack), .. } = &object.content {
            by_rack.entry(rack.as_str()).or_default().extend(note_text(blocks));
        }
    }
    for rack in &racks {
        progress::check();
        pages.push(elevation_page(&fleet, rack, &ElevationOptions::default(), paper));
        let mut notes: Vec<String> =
            filled(rack.notes.as_deref()).into_iter().flat_map(str::lines).map(str::to_owned).collect();
        notes.extend(by_rack.remove(rack.id.as_str()).unwrap_or_default());
        if !notes.is_empty() {
            let mut flow = Flow::new(page, &format!("{} notes", rack.name), project);
            for note in notes.iter().take(500) {
                flow.paragraph(note, 10., Font::Sans, BODY, 0.);
                flow.space(3.);
            }
            pages.append(&mut flow.pages);
        }
    }

    let tick = || Cell { text: String::new(), swatch: Some(WHITE) };
    let cables = schedules::cable_rows(document, scope, unit);
    let title = match (scope, racks.first()) {
        (Scope::Rack(_), Some(rack)) => format!("{} cabling and power", rack.name),
        _ => "Cabling and power".to_owned(),
    };
    let mut flow = Flow::new(page, &title, project);
    let missing = |flow: &mut Flow, text: &str| flow.paragraph(text, 9., Font::Sans, MUTED, 0.);
    flow.section(
        "Patch cables",
        &format!(
            "{}. Tick each one when both ends are in and labelled.",
            names::plural(cables.len(), "cable")
        ),
    );
    if cables.is_empty() {
        missing(&mut flow, "No cables are recorded.");
    } else {
        let one_rack = matches!(scope, Scope::Rack(_));
        let rows: Vec<Vec<Cell>> = cables
            .into_iter()
            .map(|r| {
                let hue = colour::or(Some(&r.colour), [0x6b, 0x72, 0x80]);
                let length = match r.length.as_str() {
                    "" => String::new(),
                    number => format!("{number} {}", unit.short()),
                };
                vec![
                    tick(),
                    Cell { text: colour::name(hue).to_owned(), swatch: Some(hue) },
                    r.label.into(),
                    r.from.into(),
                    if one_rack { String::new() } else { r.from_rack }.into(),
                    r.from_units.into(),
                    r.to.into(),
                    r.to_rack.into(),
                    r.to_units.into(),
                    r.vlan.into(),
                    length.into(),
                    r.route.into(),
                ]
            })
            .collect();
        let columns = [
            Column::mono("Done"),
            Column::text("Colour"),
            Column::mono("Label"),
            Column::mono("From"),
            Column::mono("Rack"),
            Column::mono("Unit"),
            Column::mono("To"),
            Column::mono("Rack"),
            Column::mono("Unit"),
            Column::mono("VLAN"),
            Column::mono("Length"),
            Column::text("Through"),
        ];
        flow.table(&columns, &rows);
    }
    let cords = schedules::power_cord_rows(document, scope);
    flow.section("Power cords", "Which outlet each unit plugs into.");
    if cords.is_empty() {
        missing(&mut flow, "Power is not planned here: no power strips are mounted.");
    } else {
        let rows: Vec<Vec<Cell>> = cords
            .into_iter()
            .map(|r| {
                let text = [r.rack, r.device, r.units, r.feed, r.strip, r.outlet].map(Cell::from);
                std::iter::once(tick()).chain(text).collect()
            })
            .collect();
        let columns = ["Done", "Rack", "Device", "Unit", "Feed", "Strip", "Outlet"].map(Column::mono);
        flow.table(&columns, &rows);
    }
    let sources = schedules::power_source_rows(document, scope);
    if !sources.is_empty() {
        flow.section("Power strips and UPS", "The load on each now, and if the other feed fails.");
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
    let materials = schedules::bill_of_materials(document, scope);
    if !materials.rows.is_empty() {
        flow.section("Parts", &format!("{} in all.", names::plural(materials.quantity, "unit")));
        let rows: Vec<Vec<Cell>> = materials
            .rows
            .iter()
            .map(|r| {
                let number =
                    |n: f64, unit: &str| if n > 0. { format!("{} {unit}", n.round()) } else { String::new() };
                [
                    r.quantity.to_string(),
                    r.name(),
                    r.device_type.label().into(),
                    number(r.watts, "W"),
                    number(r.weight_kg, "kg"),
                ]
                .map(Cell::from)
                .into()
            })
            .collect();
        let columns = [
            Column::mono("Quantity"),
            Column::text("Part"),
            Column::text("Type"),
            Column::mono("Power"),
            Column::mono("Weight"),
        ];
        flow.table(&columns, &rows);
    }
    pages.append(&mut flow.pages);
    sheet::number(&mut pages, stamp, 0);
    pages
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::office;

    fn words(d: &Drawing) -> Vec<&str> {
        let mut out = Vec::new();
        d.each_text(&mut |t| out.push(t.text.as_str()));
        out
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
        let ends = |rack| {
            let options = ElevationOptions { rear: false, names: false, ..Default::default() };
            let drawing = elevation(&d, Scope::Rack(rack), &options);
            let svg = svg::write(&drawing, Fonts::Named);
            ["#06b6d4", "#f59e0b"].map(|colour| svg.matches(&format!("fill=\"{colour}\"")).count())
        };
        // Two uplinks and no server cables in the first rack, the reverse in the second.
        assert_eq!((ends("ra"), ends("rb")), ([4, 0], [0, 4]));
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
        assert!(!install_packet(&d, Scope::Rack("gone"), Paper::A4, "", LengthUnit::Feet).bytes.is_empty());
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
            elevation_page(&fleet, d.racks.get("ra").unwrap(), &all, Paper::A4)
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
}
