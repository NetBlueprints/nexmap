//! Draws the racks. Everything is a rectangle or a line at its place in
//! millimetres, so it is sharp at any zoom. Whatever would be too small to see
//! is left out, so cost follows the window and not the size of the design.

use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap, HashSet},
    rc::Rc,
};

use gpui_kit::{
    App, BorderStyle, Bounds, ContentMask, Font, FontWeight, Hsla, PathBuilder, Pixels, SharedString,
    TextAlign, TextRun, Window, fill, font, outline, point, px, size,
};
use nexmap_engine::fit::{Connector, cable::Family, connector, fits, fits_directly};
use nexmap_model::{Id, PortRef, Rect};
use nexmap_rack::{
    Feed, Side,
    cable_look::{Stripe, beside, form},
    cabling::CablePath,
    faceplate::{Detail, Light, Material},
    health::Band,
    joining::Mark,
    layout::{CABINET_END_MM, CHANNEL_MM, UNIT_MM, frame_height, unit_top},
    mounting::{bracket, on_wall},
    notes as kept,
    placement::{Fixing, Slot, height_of},
    power::kilowatts,
};

use super::{
    aim, brackets,
    floor::{Faces, Floor, Hit, Plan, Work, bent, distance},
    kinds::{self, Kinds, Marks, Shown, UNKNOWN},
    notes,
    palette::{Palette, hex},
    slides::Sliding,
    zones,
};
use crate::{
    editor::Viewport,
    theme::{MONO, SANS},
};

type Point = nexmap_model::Point;

/// Where something on its way into a rack would land.
#[derive(Clone, Debug, PartialEq)]
pub struct Ghost {
    pub rack: usize,
    pub slot: Slot,
    pub fits: bool,
    pub label: SharedString,
    /// Why the very slot under the pointer cannot be used.
    pub reason: Option<SharedString>,
}

/// The cables and ports of one run, in the order a signal passes them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Traced {
    pub cables: Vec<Id>,
    pub ports: HashSet<PortRef>,
}

/// Which starting units take what is being placed, for each rack.
pub type Lit = Vec<Vec<bool>>;

/// Everything about a frame that is not in the document.
pub struct Look {
    pub view: Viewport,
    pub side: Side,
    /// Show one rack and hide the rest.
    pub only: Option<usize>,
    /// Show one area and hide the others.
    pub zone: Option<usize>,
    /// The area whose details show.
    pub area: Option<usize>,
    /// Make everything fit, however small it gets.
    pub whole: bool,
    /// Where a rack or an area in the hand would go: the area, and the place along the floor.
    pub drop: Option<(Option<usize>, f64)>,
    /// A room that gear in the hand would be let go over.
    pub aimed: Option<usize>,
    /// The racks or the area in the hand. The first has the name.
    pub held: Vec<(Rect, Option<SharedString>)>,
    /// Racks that are chosen together, by their places in the row.
    pub picked: HashSet<usize>,
    pub active: Option<usize>,
    pub detail: Detail,
    pub names: bool,
    /// Its health under the rack, for whoever works on it.
    pub health: bool,
    pub cables: bool,
    /// Which kinds of cable show, and in what colours.
    pub kinds: Rc<Kinds>,
    pub selection: HashSet<Id>,
    /// The cables that are chosen.
    pub chosen: Vec<Id>,
    /// A cable with one end in the hand. The lead in the hand stands for it.
    pub lifted: Option<Id>,
    /// The chosen note.
    pub note: Option<Id>,
    pub hover: Option<Hit>,
    pub trace: Option<Rc<Traced>>,
    /// How far along the run the light has got, from 0 to 1.
    pub traced: f32,
    pub ghosts: Vec<Ghost>,
    /// What a proposed change would keep going.
    pub helped: crate::helps::Shades,
    /// It is still coming or going.
    pub helping: bool,
    /// The height of what is being placed, with where it fits.
    pub lit: Option<(i32, Fixing, Rc<Lit>)>,
    pub failure: Option<(Feed, f32)>,
    pub sliding: Sliding,
    pub tints: Rc<HashMap<Id, Hsla>>,
    /// A cable being drawn, and whether it may end where it is.
    pub wire: Option<(Point, Point, bool)>,
    /// What the cable in the hand comes from. Ports it does not fit look unavailable.
    pub holding: Option<Connector>,
    pub wire_colour: Hsla,
    pub marquee: Option<Rect>,
    pub found: HashSet<Id>,
    /// How much of the left the key of the cables takes, or 0. The racks stand beside it
    /// where there is room.
    pub beside: f64,
}

pub(super) struct Pen<'a, 'b> {
    pub bounds: Bounds<Pixels>,
    pub view: Viewport,
    pub window: &'a mut Window,
    pub cx: &'b mut App,
}

impl Pen<'_, '_> {
    pub fn at(&self, p: Point) -> gpui_kit::Point<Pixels> {
        let p = self.view.to_screen(p);
        point(self.bounds.origin.x + px(p.x as f32), self.bounds.origin.y + px(p.y as f32))
    }

    pub fn rect(&self, r: Rect) -> Bounds<Pixels> {
        let s = self.view.scale;
        Bounds {
            origin: self.at(Point { x: r.x, y: r.y }),
            size: size(px((r.width * s) as f32), px((r.height * s) as f32)),
        }
    }

    /// The same, with its edges on whole pixels, for things with hairlines.
    pub fn crisp(&self, r: Rect) -> Bounds<Pixels> {
        let b = self.rect(r);
        let (left, top) = (b.left().round(), b.top().round());
        Bounds::from_corners(point(left, top), point(b.right().round(), b.bottom().round()))
    }

    pub fn quad(&mut self, bounds: Bounds<Pixels>, colour: Hsla) {
        self.window.paint_quad(fill(bounds, colour));
    }

    pub fn ring(&mut self, bounds: Bounds<Pixels>, colour: Hsla, width: f32) {
        self.window.paint_quad(outline(bounds, colour, BorderStyle::Solid).border_widths(px(width)));
    }

    /// Writes a line and returns its width. Text that is too long is cut short.
    pub fn text(&mut self, text: &str, at: gpui_kit::Point<Pixels>, style: Style) -> Pixels {
        let Some(line) = self.shape(text, style) else { return px(0.) };
        let height = px(style.size * 1.3);
        let x = match style.align {
            TextAlign::Left => at.x,
            TextAlign::Center => at.x - line.width / 2.,
            TextAlign::Right => at.x - line.width,
        };
        let origin = point(x, at.y - height / 2.);
        if let Some(ground) = style.ground {
            let area = Bounds { origin, size: size(line.width, height) }.dilate(px(2.));
            self.window.paint_quad(fill(area, ground).corner_radii(px(2.)));
        }
        // A word that cannot be drawn is not worth failing a frame over.
        let _ = line.paint(origin, height, TextAlign::Left, None, self.window, self.cx);
        line.width
    }

    fn shape(&mut self, text: &str, style: Style) -> Option<gpui_kit::ShapedLine> {
        let clean: String = text.chars().take(80).map(|c| if c.is_control() { ' ' } else { c }).collect();
        if clean.is_empty() || style.size < 4. {
            return None;
        }
        let shape = |text: String, window: &Window| {
            let run = TextRun {
                len: text.len(),
                font: Font {
                    weight: style.weight,
                    ..font(SharedString::new_static(if style.mono { MONO } else { SANS }))
                },
                color: style.colour,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            window.text_system().shape_line(text.into(), px(style.size), &[run], None)
        };
        let line = shape(clean.clone(), self.window);
        if f32::from(line.width) <= style.most {
            return Some(line);
        }
        let count = clean.chars().count() as f32;
        let fits = (style.most / f32::from(line.width) * count) as usize;
        if fits < 4 {
            return None;
        }
        let short: String = clean.chars().take(fits - 1).chain(['…']).collect();
        Some(shape(short, self.window))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Style {
    pub size: f32,
    pub colour: Hsla,
    pub mono: bool,
    pub weight: FontWeight,
    pub align: TextAlign,
    pub most: f32,
    pub ground: Option<Hsla>,
}

pub(super) fn style(size: f32, colour: Hsla) -> Style {
    Style {
        size,
        colour,
        mono: false,
        weight: FontWeight::NORMAL,
        align: TextAlign::Left,
        most: f32::INFINITY,
        ground: None,
    }
}

pub fn paint(
    floor: &Floor,
    work: Option<&Work>,
    look: &Look,
    faces: &mut Faces,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let colours = Palette::of(cx);
    let visible = look.view.visible(bounds.size.width.into(), bounds.size.height.into());
    let mut pen = Pen { bounds, view: look.view, window, cx };
    let shown: Vec<usize> = (0..floor.racks.len())
        .filter(|i| look.shows(floor, *i))
        .filter(|i| {
            floor.cabinet(*i).is_some_and(|c| {
                // Down to the floor, where its name is, also for one that hangs over it.
                let height = floor.row.height - c.y + 900.;
                let near = Rect { x: c.x - 80., y: c.y - 400., width: c.width + 160., height };
                near.intersects(&visible)
            })
        })
        .collect();

    layer(&mut pen, |pen| {
        ground(pen, floor, look, &colours);
        if look.cables
            && look.only.is_none()
            && let Some(work) = work
        {
            crossings(pen, floor, look, work, &colours);
        }
    });
    layer(&mut pen, |pen| {
        zones::paint_areas(pen, floor, work, look, &colours);
        zones::paint_walls(pen, floor, look, &shown, &colours);
        for &index in &shown {
            cabinet(pen, floor, look, index, &colours, &visible);
        }
    });
    layer(&mut pen, |pen| {
        for &index in &shown {
            gear(pen, floor, work, look, faces, index, &colours, &visible);
        }
    });
    if look.cables
        && let Some(work) = work
    {
        layer(&mut pen, |pen| cables(pen, floor, look, work, &colours, &visible));
    }
    layer(&mut pen, |pen| {
        for &index in &shown {
            labels(pen, floor, work, look, index, &colours, &visible);
        }
    });
    // Words are drawn over the ground of their own layer, so what covers some has one to itself.
    layer(&mut pen, |pen| zones::paint_heads(pen, floor, work, look, &colours));
    layer(&mut pen, |pen| {
        for &index in shown.iter().filter(|i| look.picked.contains(i)) {
            let Some(place) = floor.cabinet(index) else { continue };
            let area = pen.crisp(place).dilate(px(3.));
            pen.window.paint_quad(
                outline(area, colours.spark, BorderStyle::Solid).border_widths(px(2.)).corner_radii(px(5.)),
            );
        }
    });
    if let Some(index) = look.only {
        layer(&mut pen, |pen| rack_notes(pen, floor, look, index, &colours, &visible));
    }
    layer(&mut pen, |pen| overlay(pen, floor, look, &colours));
}

/// The notes beside a lone rack, each with a line to what it is about.
fn rack_notes(pen: &mut Pen, floor: &Floor, look: &Look, index: usize, c: &Palette, visible: &Rect) {
    let (Some(rack), Some(cabinet)) = (floor.rack(index), floor.cabinet(index)) else { return };
    let s = pen.view.scale;
    let aside = notes::beside(look.names, s);
    // Nobody reads more notes than this on one rack.
    let drawn: Vec<_> = kept::on_rack(&floor.document, rack.id.as_str())
        .take(200)
        .filter_map(|n| Some((n, notes::place(floor, index, n, aside)?)))
        .collect();
    for (note, at) in &drawn {
        let chosen = look.note.as_ref() == Some(&note.id);
        let device = kept::target(&floor.document, note).and_then(|id| floor.device(id));
        let target = match device {
            Some(device) => floor.seen_at(index, device, look.side),
            None => kept::spot(rack, note).map(|p| Rect {
                x: cabinet.x + p.x,
                y: cabinet.y + p.y,
                width: 0.,
                height: 0.,
            }),
        };
        let Some(target) = target else { continue };
        let (box_, to) = (pen.rect(*at), pen.rect(target));
        let y = to.center().y;
        let level = y.clamp(box_.top() + px(4.), (box_.bottom() - px(4.)).max(box_.top() + px(4.)));
        // From the right, the line stops where the device's own name starts.
        let edge = pen.at(Point { x: cabinet.x + cabinet.width, y: 0. }).x + px(18.);
        let (start, end) = if box_.left() > to.right() {
            let stop =
                if aside > 0. { (edge + px((aside * s) as f32) - px(26.)).max(edge) } else { to.right() };
            (point(box_.left(), level), point(stop, y))
        } else {
            (point(box_.right(), level), point(to.left(), y))
        };
        let mut line = PathBuilder::stroke(px(if chosen { 1.75 } else { 1.25 }));
        line.move_to(start);
        line.line_to(end);
        if let Ok(line) = line.build() {
            pen.window.paint_path(line, c.spark.opacity(if chosen { 1. } else { 0.75 }));
        }
        let dot = Bounds::centered_at(end, size(px(5.), px(5.)));
        pen.window.paint_quad(fill(dot, c.spark).corner_radii(px(2.5)));
    }
    for (note, at) in drawn {
        if !at.intersects(visible) {
            continue;
        }
        let area = pen.crisp(at);
        let chosen = look.note.as_ref() == Some(&note.id);
        let hovered = look.hover.as_ref().is_some_and(|h| *h == Hit::Note(note.id.clone()));
        let edge = match (chosen, hovered) {
            (true, _) => c.spark,
            (_, true) => c.muted,
            _ => c.edge,
        };
        let width = px(if chosen { 1.5 } else { 1. });
        let card = fill(area, c.page).corner_radii(px(3.));
        pen.window.paint_quad(card.border_widths(width).border_color(edge));
        write_note(pen, note, area, c);
    }
}

fn write_note(pen: &mut Pen, note: &nexmap_model::CanvasObject, area: Bounds<Pixels>, c: &Palette) {
    let zoom = pen.view.scale * kept::SCALE;
    let nexmap_model::ObjectContent::Text { font_size, .. } = &note.content else { return };
    let size = font_size.filter(|f| f.is_finite()).unwrap_or(kept::TEXT).clamp(6., 96.) * zoom;
    if size < 4.5 {
        // Too far off to read: bars show that there are words, and how many.
        let (left, right) = (area.left() + px(4.), area.right() - px(4.));
        let mut y = area.top() + px(5.);
        let mut first = true;
        while y < area.bottom() - px(3.) && right > left {
            let long = if first { 0.55 } else { 0.85 };
            let bar = Bounds { origin: point(left, y), size: size_of((right - left) * long, px(1.5)) };
            pen.quad(bar, c.muted.opacity(if first { 0.7 } else { 0.35 }));
            first = false;
            y += px(5.);
        }
        return;
    }
    let ink = match &note.content {
        // Text in the file's near-black would vanish on a dark page.
        nexmap_model::ObjectContent::Text { color: Some(own), .. } => {
            hex(own).filter(|h| h.s > 0.2).map_or(c.ink, |h| readable(h, c))
        }
        _ => c.ink,
    };
    let mask = ContentMask { bounds: area.intersect(&pen.bounds) };
    let cx = &mut *pen.cx;
    if let Some((heading, lines)) = kept::swatches(note) {
        let (bounds, view) = (pen.bounds, pen.view);
        pen.window.with_content_mask(Some(mask), |window| {
            let pen = &mut Pen { bounds, view, window, cx };
            let size = size as f32;
            let left = area.left() + px((10. * zoom) as f32);
            let most = f32::from(area.right() - left) - 4.;
            let mut y = area.top() + px((10. * zoom) as f32 + size * 0.85);
            let head = Style { weight: FontWeight::SEMIBOLD, most, ..style(size * 1.25, ink) };
            pen.text(&heading, point(left, y), head);
            y += px(size * 1.8);
            for (colour, words) in lines.iter().take(40) {
                let bar = Bounds {
                    origin: point(left, y - px(size * 0.22)),
                    size: size_of(px(size * 1.5), px(size * 0.44)),
                };
                let colour = readable(hex(colour).unwrap_or(c.muted), c);
                pen.window.paint_quad(fill(bar, colour).corner_radii(px(size * 0.22)));
                let words_style = Style { most: most - size * 2.1, ..style(size, ink) };
                pen.text(words, point(left + px(size * 2.1), y), words_style);
                y += px(size * 1.45);
            }
        });
        return;
    }
    pen.window.with_content_mask(Some(mask), |window| {
        crate::editor::notes::paint(&note.content, area, zoom, ink, c.muted, window, cx);
    });
}

fn size_of(width: Pixels, height: Pixels) -> gpui_kit::Size<Pixels> {
    size(width, height)
}

fn layer(pen: &mut Pen, draw: impl FnOnce(&mut Pen)) {
    let (bounds, view) = (pen.bounds, pen.view);
    let cx = &mut *pen.cx;
    pen.window.paint_layer(|window| {
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            draw(&mut Pen { bounds, view, window, cx });
        });
    });
}

/// The cables from one area to the next, between the two. They pass behind any area that
/// lies in the way.
fn crossings(pen: &mut Pen, floor: &Floor, look: &Look, work: &Work, c: &Palette) {
    if look.zone.is_some() {
        return;
    }
    let width = px(thickness(pen.view.scale));
    let busy = is_busy(look);
    for path in &work.paths {
        let Some([a, b]) = path.gap.and_then(|at| path.points.get(at..at + 2)) else { continue };
        let Some(cable) = floor.document.rack_cables.get(path.cable.as_str()) else { continue };
        let live = look.trace.as_ref().is_some_and(|t| t.cables.contains(&path.cable))
            || look.chosen.contains(&path.cable);
        let mark = work.marks.get(&path.cable).unwrap_or(&UNKNOWN);
        let shown = look.kinds.of(mark.family);
        if shown == Shown::Hidden && !live {
            continue;
        }
        let colour = look.kinds.colour(cable, mark, c);
        let width = width * nexmap_rack::cable_look::form(mark.family).width as f32;
        let (from, to) = (pen.at(*a), pen.at(*b));
        let (left, right) = (from.x.min(to.x), from.x.max(to.x));
        if right < pen.bounds.left() || left > pen.bounds.right() {
            continue;
        }
        // Dashes say that this stretch is not to scale.
        let (dash, gap) = (px(7.), px(4.));
        let mut x = left;
        while x < right {
            if x + dash > pen.bounds.left() && x < pen.bounds.right() {
                let long = dash.min(right - x);
                let at = Bounds { origin: point(x, from.y - width / 2.), size: size(long, width) };
                if live {
                    pen.quad(at.dilate(px(2.)), c.spark.opacity(0.38));
                }
                pen.quad(
                    at,
                    colour.opacity(if (busy || shown != Shown::Full) && !live { 0.16 } else { 0.92 }),
                );
            }
            x += dash + gap;
        }
    }
}

/// The floor the cabinets stand on.
fn ground(pen: &mut Pen, floor: &Floor, look: &Look, colours: &Palette) {
    let y = pen.at(Point { x: 0., y: floor.row.height }).y.round();
    let gap = 22.;
    let (width, height) = (f32::from(pen.bounds.size.width), f32::from(pen.bounds.size.height));
    let start = |offset: f64| (offset as f32).rem_euclid(gap);
    let dot = colours.muted.opacity(0.16);
    let mut row = start(look.view.offset.y);
    while row < height {
        let mut column = start(look.view.offset.x);
        while column < width {
            let at = pen.bounds.origin + point(px(column), px(row));
            if at.y < y {
                pen.quad(Bounds { origin: at, size: size(px(1.), px(1.)) }, dot);
            }
            column += gap;
        }
        row += gap;
    }
    let line =
        Bounds { origin: point(pen.bounds.left(), y + px(4.)), size: size(pen.bounds.size.width, px(1.)) };
    pen.quad(line, colours.edge);
}

/// Whether names fit on the gear's own label, close up.
fn writes_on_label(scale: f64) -> bool {
    scale >= 0.95
}

/// The empty cabinet: frame, shaded inside, posts with their holes, units.
fn cabinet(pen: &mut Pen, floor: &Floor, look: &Look, index: usize, c: &Palette, visible: &Rect) {
    let (Some(rack), Some(place)) = (floor.rack(index), floor.cabinet(index)) else { return };
    let s = pen.view.scale;
    let unit = UNIT_MM * s;
    let height = height_of(rack);
    if bracket(rack).is_some() {
        brackets::paint(pen, floor, look, index, c);
    }
    // Of a bracket, what shows its units ends where the gear as it hangs begins.
    let place = Rect { height: frame_height(rack), ..place };
    let outer = pen.crisp(place);
    let active = look.active == Some(index) && look.only.is_none() && floor.racks.len() > 1;

    let open = match bracket(rack) {
        Some(_) => brackets::paint_rails(pen, place, active, look.names, c),
        None => zones::paint_open(pen, rack, place, active, c),
    };
    // Feet, then the body in three steps from the light outside to the dark inside.
    let feet =
        if open || on_wall(rack) { &[][..] } else { &[place.x + 30., place.x + place.width - 80.][..] };
    for &x in feet {
        let foot = pen.rect(Rect { x, y: place.y + place.height, width: 50., height: 4. / s });
        pen.quad(foot, c.frame_line);
    }
    if !open {
        pen.window.paint_quad(
            fill(outer, c.frame).corner_radii(px(3.)).border_widths(px(1.)).border_color(if active {
                c.ink.opacity(0.7)
            } else {
                c.frame_line
            }),
        );
    }
    let inner = Rect {
        x: place.x + 8.,
        y: place.y + CABINET_END_MM - 8.,
        width: place.width - 16.,
        height: f64::from(height) * UNIT_MM + 16.,
    };
    if !open {
        let opening = pen.crisp(inner);
        pen.quad(opening, c.inside);
        pen.window.paint_quad(outline(opening, c.frame_line, BorderStyle::Solid));
    }

    // Vents in the roof, and a kick plate at the foot.
    if s > 0.18 && !open {
        for i in 0..14 {
            let slot = Rect {
                x: place.x + place.width / 2. - 126. + f64::from(i) * 18.,
                y: place.y + 20.,
                width: 10.,
                height: 14.,
            };
            let slot = pen.rect(slot);
            pen.window.paint_quad(fill(slot, c.hole.opacity(0.7)).corner_radii(px(1.)));
        }
    }

    // The space gear fills, seen through to the back of the cabinet.
    let left = place.x + CHANNEL_MM;
    let right = place.x + place.width - CHANNEL_MM;
    let bay = Rect {
        x: left,
        y: place.y + CABINET_END_MM,
        width: right - left,
        height: f64::from(height) * UNIT_MM,
    };
    let bay_px = pen.crisp(bay);
    let back = Rect { x: bay.x + 34., width: bay.width - 68., ..bay };
    if open {
        // What is behind it shows through.
        pen.quad(bay_px, c.deep.opacity(if c.dark { 0.45 } else { 0.3 }));
    } else {
        pen.quad(bay_px, c.deep);
        let back_px = pen.crisp(back);
        pen.quad(back_px, c.inside.blend(c.deep.opacity(0.35)));
    }
    if s > 0.1 {
        for x in [back.x, back.x + back.width - 12.] {
            let far = pen.crisp(Rect { x, width: 12., ..back });
            pen.quad(far, c.post.opacity(if c.dark { 0.75 } else { 0.55 }));
        }
    }

    // Only the units in the window.
    let first = ((visible.y - bay.y) / UNIT_MM).floor().max(0.) as i32;
    let last = (((visible.y + visible.height - bay.y) / UNIT_MM).ceil().max(0.) as i32).min(height);
    let post = 15.9;
    for x in [bay.x, bay.x + bay.width - post] {
        let area = pen.crisp(Rect { x, width: post, ..bay });
        pen.quad(area, c.post);
    }
    let every = match unit {
        u if u >= 11. => 1,
        u if u >= 4.5 => 5,
        _ => i32::MAX,
    };
    let size = (unit * 0.42).clamp(7., 11.) as f32;
    for down in first..last {
        let ru = height - down;
        let y = place.y + unit_top(rack, i64::from(ru));
        if unit >= 6. {
            let line = pen.at(Point { x: bay.x, y: y + UNIT_MM });
            let line = Bounds {
                origin: point(bay_px.left(), line.y.round()),
                size: gpui_kit::size(bay_px.size.width, px(1.)),
            };
            pen.quad(line, c.frame_line.opacity(if c.dark { 0.35 } else { 0.45 }));
        }
        if unit >= 14. {
            // Three square holes to a unit, as on a real post.
            for x in [bay.x + 3.5, bay.x + bay.width - post + 3.5] {
                for hole in [6.35, 22.2, 38.1] {
                    let square = pen.rect(Rect { x, y: y + hole - 4.75, width: 9.5, height: 9.5 });
                    pen.quad(square, c.hole);
                }
            }
        }
        if ru % every == 0 || (ru == 1 && every == 5) {
            // Outside the cabinet, clear of the cables in its side channels.
            let style = Style { mono: true, align: TextAlign::Right, ..style(size, c.muted) };
            let at = pen.at(Point { x: place.x, y: y + UNIT_MM / 2. });
            pen.text(&ru.to_string(), at - point(px(5.), px(0.)), style);
        }
    }

    if let Some((span, fixing, lit)) = &look.lit
        && let Some(lit) = lit.get(index)
    {
        lights(pen, rack, place, *span, *fixing, lit, c);
    }
}

/// Lights every run of units that would take what is being placed.
fn lights(
    pen: &mut Pen,
    rack: &nexmap_model::Rack,
    place: Rect,
    span: i32,
    fixing: Fixing,
    lit: &[bool],
    c: &Palette,
) {
    // A unit is lit when any allowed start covers it.
    let mut covered = vec![false; lit.len()];
    let mut left = 0;
    for (unit, starts) in covered.iter_mut().zip(lit) {
        left = if *starts { span.max(1) } else { left - 1 };
        *unit = left > 0;
        left = left.max(0);
    }
    let mut from = 0;
    while from < covered.len() {
        if !covered[from] {
            from += 1;
            continue;
        }
        let to = covered[from..].iter().position(|c| !c).map_or(covered.len(), |n| from + n);
        let top = place.y + unit_top(rack, to as i64);
        let bottom = place.y + unit_top(rack, from as i64);
        let area = if fixing == Fixing::Rail {
            Rect { x: place.x + 8., y: top, width: place.width - 16., height: bottom - top }
        } else {
            Rect {
                x: place.x + CHANNEL_MM,
                y: top,
                width: place.width - 2. * CHANNEL_MM,
                height: bottom - top,
            }
        };
        let area = pen.crisp(area);
        pen.quad(area, c.spark.opacity(if c.dark { 0.16 } else { 0.12 }));
        pen.ring(area, c.spark.opacity(0.55), 1.);
        from = to;
    }
}

#[allow(clippy::too_many_arguments)]
fn gear(
    pen: &mut Pen,
    floor: &Floor,
    work: Option<&Work>,
    look: &Look,
    faces: &mut Faces,
    index: usize,
    c: &Palette,
    visible: &Rect,
) {
    let failure = look.failure.and_then(|(feed, t)| {
        let work = work?;
        Some((&work.analysis.failures[usize::from(feed == Feed::B)], t))
    });
    for id in floor.gear.get(index).into_iter().flatten() {
        let Some(device) = floor.document.devices.get_shared(id.as_str()) else { continue };
        let Some(place) = look.place_of(floor, index, device) else { continue };
        if !place.intersects(visible) {
            continue;
        }
        let Some(plan) = faces.get(device, look.side, look.detail) else { continue };
        let body = pen.crisp(place);
        // A thin shadow sets the unit in front of the posts.
        if pen.view.scale > 0.12 {
            let under = Bounds {
                origin: point(body.left(), body.bottom()),
                size: size(body.size.width, px((pen.view.scale * 3.).clamp(1., 4.) as f32)),
            };
            pen.quad(under, c.deep.blend(c.shade.opacity(0.5)));
        }
        face(
            pen,
            floor,
            look,
            id,
            &plan,
            place,
            c,
            failure.as_ref().is_some_and(|(f, _)| f.dark.contains_key(id)),
        );
        // Lit along the top, shaded along the foot.
        if body.size.height > px(5.) {
            let line = |y| Bounds { origin: point(body.left(), y), size: size(body.size.width, px(1.)) };
            pen.quad(line(body.top()), c.lit);
            pen.quad(line(body.bottom() - px(1.)), c.shade);
        }
        if look.detail == Detail::Full {
            tags(pen, &plan, place, c);
        }
        if look.names
            && writes_on_label(pen.view.scale)
            && let Some(label) = plan.label
        {
            let at = pen.at(Point { x: place.x + label.x, y: place.y + label.y + label.height / 2. });
            let size = (label.height * pen.view.scale * 0.62).min(18.) as f32;
            let most = (label.width * pen.view.scale) as f32;
            let style = Style { weight: FontWeight::MEDIUM, most, ..style(size, c.ink) };
            pen.text(&device.name, at, style);
        }
        if look.sliding.ears > 0. && look.sliding.beside.contains_key(id) {
            // The screws take hold at both sides.
            let wide = body.size.width * 0.034;
            for x in [body.left(), body.right() - wide] {
                let ear = Bounds { origin: point(x, body.top()), size: size(wide, body.size.height) };
                pen.quad(ear, c.spark.opacity(0.8 * look.sliding.ears));
            }
        }
        if let Some(tint) = look.tints.get(id) {
            pen.quad(body, tint.opacity(0.16));
            let band =
                Bounds { origin: body.origin, size: size(px(4.).min(body.size.width), body.size.height) };
            pen.quad(band, *tint);
        }
        let kept = crate::helps::kept(&look.helped, id);
        if kept > 0. {
            pen.quad(body, c.good.opacity(0.14 * kept));
            pen.ring(body, c.good.opacity(kept), 2.);
        }
        if let Some((failure, t)) = &failure {
            // The feed first, and then what hangs on it.
            let first = failure.dead_sources.contains(id);
            let t = &(if first { t * 2. } else { t * 2. - 1. }).clamp(0., 1.);
            if failure.dark.contains_key(id) {
                pen.quad(body, c.page.opacity(0.66 * t));
                pen.ring(body, c.bad.opacity(0.85 * t), 1.);
            } else if failure.dead_sources.contains(id) {
                pen.quad(body, c.page.opacity(0.66 * t));
            } else if failure.tripped.contains_key(id) || failure.overloaded.contains_key(id) {
                pen.ring(body, c.warning.opacity(*t), 1.5);
            }
        }
    }
}

/// What each part of a unit is called, where there is room to read it.
fn tags(pen: &mut Pen, plan: &Plan, place: Rect, c: &Palette) {
    let s = pen.view.scale;
    let size = (4. * s) as f32;
    if size < 6. {
        return;
    }
    for tag in &plan.tags {
        let at = pen.at(Point { x: place.x + tag.rect.x, y: place.y + tag.rect.y + tag.rect.height / 2. });
        let area = Bounds { origin: at, size: gpui_kit::size(px((tag.rect.width * s) as f32), px(size)) };
        if !area.intersects(&pen.bounds) {
            continue;
        }
        let ink = if tag.dark { c.material(Material::Contact) } else { c.ink };
        let style = Style {
            weight: FontWeight::MEDIUM,
            most: (tag.rect.width * s) as f32,
            ..style(size.min(13.), ink)
        };
        pen.text(&tag.text, at, style);
    }
}

#[allow(clippy::too_many_arguments)]
fn face(
    pen: &mut Pen,
    floor: &Floor,
    look: &Look,
    id: &Id,
    plan: &Plan,
    place: Rect,
    c: &Palette,
    dark: bool,
) {
    let s = pen.view.scale as f32;
    let origin = pen.at(Point { x: place.x, y: place.y });
    // The window cuts tall gear, such as a full-height strip, so skip its rest.
    let (top, bottom) = (f32::from(pen.bounds.top()), f32::from(pen.bounds.bottom()));
    let (left, right) = (f32::from(pen.bounds.left()), f32::from(pen.bounds.right()));
    for part in &plan.parts {
        let (width, height) = (part.rect.width as f32 * s, part.rect.height as f32 * s);
        if width * height < 1.6 || width.min(height) < 0.45 {
            continue;
        }
        let x = f32::from(origin.x) + part.rect.x as f32 * s;
        let y = f32::from(origin.y) + part.rect.y as f32 * s;
        if y > bottom || y + height < top || x > right || x + width < left {
            continue;
        }
        let area = Bounds { origin: point(px(x), px(y)), size: size(px(width), px(height)) };
        let quad = fill(area, c.material(part.material));
        // Rounding too small to see costs as much as rounding that is not.
        let radius = part.radius as f32 * s;
        pen.window.paint_quad(if radius >= 0.75 { quad.corner_radii(px(radius)) } else { quad });
    }
    for led in &plan.leds {
        let lit = match &led.light {
            Light::Link(port) => {
                floor.cabled.contains(&PortRef { device_id: id.clone(), iface_id: port.clone() })
            }
            _ => true,
        };
        let side = (led.rect.width as f32 * s).max(1.5);
        let at = origin + point(px(led.rect.x as f32 * s), px(led.rect.y as f32 * s));
        let area = Bounds { origin: at, size: size(px(side), px(side)) };
        let colour = match &led.light {
            _ if dark || !lit => c.off,
            Light::Drive => c.good.opacity(0.6),
            _ => c.good,
        };
        pen.window.paint_quad(fill(area, colour).corner_radii(px(side / 2.)));
    }
    if let Some((holding, device)) = look.holding.zip(floor.device(id)) {
        for port in &plan.ports {
            let takes = device.interface(port.id.as_str()).map(|p| connector(device, p));
            let no = takes.is_some_and(|takes| !fits(takes, holding));
            // One that takes something in between is marked, and can be chosen.
            if !no && takes.is_some_and(|takes| !fits_directly(takes, holding)) {
                let at = origin + point(px(port.rect.x as f32 * s), px(port.rect.y as f32 * s));
                let size = size(px(port.rect.width as f32 * s), px(port.rect.height as f32 * s));
                pen.ring(Bounds { origin: at, size }.dilate(px(1.)), c.warning, 1.5);
            }
            if no {
                let at = origin + point(px(port.rect.x as f32 * s), px(port.rect.y as f32 * s));
                let size = size(px(port.rect.width as f32 * s), px(port.rect.height as f32 * s));
                pen.quad(Bounds { origin: at, size }, c.page.opacity(0.78));
            }
        }
    }
    if look.detail == Detail::Full && s > 0.5 {
        // A lit ring shows which ports are in use without following a cable.
        for port in &plan.ports {
            let at = PortRef { device_id: id.clone(), iface_id: port.id.clone() };
            if floor.cabled.contains(&at) {
                let r = port.rect;
                let light = Rect {
                    x: r.x + r.width * 0.42,
                    y: r.y + r.height - 1.6,
                    width: r.width * 0.16,
                    height: 1.2,
                };
                let area = Bounds {
                    origin: origin + point(px(light.x as f32 * s), px(light.y as f32 * s)),
                    size: size(px(light.width as f32 * s), px((light.height as f32 * s).max(1.))),
                };
                pen.quad(area, if dark { c.off } else { c.good });
            }
        }
    }
}

/// With more cables than this in the window, corners are drawn square.
const ROUND_LIMIT: usize = 260;

/// A cable that is in the window, with what it is and the colour it is drawn in.
struct Near<'a> {
    path: Cow<'a, CablePath>,
    mark: Mark,
    colour: Hsla,
    shown: Shown,
}

/// The cables that show in a part of the drawing.
fn near<'a>(floor: &Floor, look: &Look, work: &'a Work, c: &Palette, visible: &Rect) -> Vec<Near<'a>> {
    let only = look.only.and_then(|i| floor.cabinet(i));
    let zone = look.zone.and_then(|i| floor.area(i)).map(|z| z.rect);
    let marks: &Marks = &work.marks;
    let mut inks: HashMap<(&str, &str), Hsla> = HashMap::new();
    work.paths
        .iter()
        .filter(|p| look.lifted.as_ref() != Some(&p.cable))
        .filter_map(|p| p.seen_from(look.side))
        .filter(|p| {
            only.is_none_or(|cabinet| {
                p.points
                    .iter()
                    .any(|q| q.x >= cabinet.x && q.x <= cabinet.x + cabinet.width && q.y >= cabinet.y)
            })
        })
        .filter(|p| {
            zone.is_none_or(|zone| {
                p.points.iter().any(|q| q.x >= zone.x - 1. && q.x <= zone.x + zone.width + 1.)
            })
        })
        .filter(|p| surrounding(&p.points).is_some_and(|r| r.intersects(visible)))
        .filter_map(|path| {
            let cable = floor.document.rack_cables.get(path.cable.as_str())?;
            let mark = marks.get(&path.cable).copied().unwrap_or(UNKNOWN);
            let shown = look.kinds.of(mark.family);
            if shown == Shown::Hidden && !look.chosen.contains(&path.cable) {
                return None;
            }
            // Many cables have few colours, and working one out takes a moment.
            let colour = *inks
                .entry((cable.color.as_str(), mark.colour))
                .or_insert_with(|| look.kinds.colour(cable, &mark, c));
            Some(Near { path, mark, colour, shown })
        })
        .collect()
}

/// Where cables are drawn, when that is not everywhere. Those of a rack that is not shown stop
/// at the edge of the one that is.
fn clip(floor: &Floor, look: &Look) -> Option<Rect> {
    if let Some(cabinet) = look.only.and_then(|i| floor.cabinet(i)) {
        return Some(Rect {
            x: cabinet.x - 26.,
            width: cabinet.width + 52.,
            y: cabinet.y - 260.,
            height: cabinet.height + 260.,
        });
    }
    let zone = floor.area(look.zone?)?.rect;
    Some(Rect { y: -1e5, height: 2e5, ..zone })
}

/// The most that the name of a strip at the side takes over the rack.
const RAIL_NAME: f32 = 110.;

fn name_width(name: &str) -> f32 {
    (name.chars().count() as f32 * 6.1).min(RAIL_NAME)
}

/// In which line over the rack each name goes, counted from below, so that none lies on another.
/// They come from the top of the rack down, each with its middle and its width.
fn name_lines(spans: &[(f32, f32)]) -> Vec<usize> {
    let mut lines = vec![0; spans.len()];
    for i in (0..spans.len()).rev() {
        let clash = |j: &usize| (spans[i].0 - spans[*j].0).abs() < (spans[i].1 + spans[*j].1) / 2. + 4.;
        lines[i] = (i + 1..spans.len()).filter(clash).map(|j| lines[j] + 1).max().unwrap_or(0);
    }
    lines
}

/// Whether something else is looked at, so that all other cables step back.
fn is_busy(look: &Look) -> bool {
    look.trace.is_some() || !look.chosen.is_empty() || look.lit.is_some()
}

/// How large the bends of a cable are, in pixels.
fn bend(scale: f64) -> f64 {
    (14. * scale).clamp(1., 16.)
}

/// How thick a patch cable is drawn, in pixels.
fn thickness(scale: f64) -> f32 {
    ((3. * scale) as f32).clamp(1.2, 7.)
}

fn cables(pen: &mut Pen, floor: &Floor, look: &Look, work: &Work, c: &Palette, visible: &Rect) {
    let s = pen.view.scale;
    let near = near(floor, look, work, c, visible);
    let width = thickness(s);
    let busy = is_busy(look);
    let round = near.len() <= ROUND_LIMIT && s > 0.2;
    let clip = clip(floor, look).map(|area| pen.rect(area).intersect(&pen.bounds));
    if let Some(cabinet) = look.only.and_then(|i| floor.cabinet(i)) {
        leaving(pen, floor, look, &near, cabinet, c);
    }
    let (bounds, view) = (pen.bounds, pen.view);
    // Boxes in the layer of the lines would lie under them, so plugs and signs have their own.
    let mask = Some(ContentMask { bounds: clip.unwrap_or(bounds) });
    let cx = &mut *pen.cx;
    pen.window.paint_layer(|window| {
        window.with_content_mask(mask, |window| {
            let pen = &mut Pen { bounds, view, window, cx };
            for one in &near {
                let live = is_live(look, one);
                if live || width > 2. || round {
                    let faint = !live && (busy || one.shown != Shown::Full);
                    plugs(pen, look, one, width.max(if live { 2. } else { 0. }), faint, c);
                }
            }
        });
    });
    let cx = &mut *pen.cx;
    pen.window.paint_layer(|window| {
        window.with_content_mask(mask, |window| {
            draw_cables(&mut Pen { bounds, view, window, cx }, look, &near, width, busy, round, c);
        });
    });
    let cx = &mut *pen.cx;
    pen.window.paint_layer(|window| {
        window.with_content_mask(mask, |window| {
            let pen = &mut Pen { bounds, view, window, cx };
            // Where one goes through to the other side shows at any size.
            for one in near.iter().filter(|n| n.path.is_crossed()) {
                let live = is_live(look, one);
                if live || !busy && one.shown == Shown::Full {
                    ring(pen, look, one, width.max(if live { 2. } else { 0. }), c);
                }
            }
            signs(pen, look, &near, width, busy, c);
        });
    });
}

/// Whether a cable is the chosen one, or on the run that is followed.
fn is_live(look: &Look, one: &Near) -> bool {
    look.chosen.contains(&one.path.cable)
        || look.trace.as_ref().is_some_and(|t| t.cables.contains(&one.path.cable))
}

/// Says where the cables that leave a lone rack go.
fn leaving(pen: &mut Pen, floor: &Floor, look: &Look, near: &[Near], cabinet: Rect, c: &Palette) {
    let home = look.only.and_then(|i| floor.racks.get(i));
    let mut sides: [(Vec<String>, f64); 2] = [(Vec::new(), f64::INFINITY), (Vec::new(), f64::INFINITY)];
    for path in near.iter().map(|n| &n.path).filter(|p| p.overhead) {
        let Some(cable) = floor.document.rack_cables.get(path.cable.as_str()) else { continue };
        for (end, at) in [(&cable.a_end, path.points.first()), (&cable.b_end, path.points.last())] {
            let rack = floor.device(&end.device_id).and_then(|d| d.rack_id.as_ref());
            let (Some(rack), Some(at)) = (rack.filter(|r| Some(*r) != home), at) else { continue };
            let Some(far) = floor.document.racks.get(rack.as_str()) else { continue };
            let area =
                path.gap.and(nexmap_rack::areas::area_of(&floor.document, far)).map(|l| l.name.as_str());
            let name = match area.filter(|a| *a != far.name) {
                Some(area) => format!("{} ({area})", far.name),
                None => far.name.clone(),
            };
            let side = &mut sides[usize::from(at.x > cabinet.x)];
            if !side.0.contains(&name) {
                side.0.push(name);
            }
            side.1 = path.points.iter().map(|p| p.y).fold(side.1, f64::min);
        }
    }
    for (i, (names, y)) in sides.into_iter().enumerate().filter(|(_, s)| !s.0.is_empty()) {
        let right = i == 1;
        let x = if right { cabinet.x + cabinet.width + 26. } else { cabinet.x - 26. };
        let more = if names.len() > 3 { format!(" and {} more", names.len() - 3) } else { String::new() };
        let text = format!("to {}{more}", names[..names.len().min(3)].join(", "));
        let align = if right { TextAlign::Left } else { TextAlign::Right };
        let gap = point(px(if right { 6. } else { -6. }), px(0.));
        let at = pen.at(Point { x, y }) + gap;
        pen.text(&text, at, Style { align, ..style(11., c.muted) });
    }
}

/// Cables that are drawn together: of one kind and colour, and shown in full or not. The thick
/// ones come first, so that thin ones lie over them.
type Alike = (i32, Family, bool, [u32; 3]);

/// Cables in the order they are drawn, and after them those that are looked at.
fn in_order<'n, 'a>(
    look: &Look,
    near: &'n [Near<'a>],
) -> (BTreeMap<Alike, Vec<&'n Near<'a>>>, Vec<&'n Near<'a>>) {
    let mut groups: BTreeMap<Alike, Vec<&Near>> = BTreeMap::new();
    let mut live: Vec<&Near> = Vec::new();
    for one in near {
        if is_live(look, one) {
            live.push(one);
        } else {
            let thick = -(form(one.mark.family).width * 100.) as i32;
            let ink = [one.colour.h, one.colour.s, one.colour.l].map(f32::to_bits);
            groups.entry((thick, one.mark.family, one.shown == Shown::Full, ink)).or_default().push(one);
        }
    }
    let order = |path: &CablePath| {
        look.trace.as_ref().and_then(|t| t.cables.iter().position(|c| *c == path.cable)).unwrap_or(0)
    };
    live.sort_by_key(|n| order(&n.path));
    (groups, live)
}

/// The cable that is drawn on top at a point of the floor, or the one that passes closest by.
pub fn cable_at(floor: &Floor, look: &Look, work: &Work, at: Point, cx: &App) -> Option<aim::Near<Id>> {
    let scale = look.view.scale;
    if clip(floor, look).is_some_and(|area| !area.contains(at)) {
        return None;
    }
    let width = f64::from(thickness(scale));
    // The thickest there is, with room beside it.
    let reach = (width * 2. + aim::BESIDE + aim::LEAST) / scale;
    let around = Rect { x: at.x - reach, y: at.y - reach, width: 2. * reach, height: 2. * reach };
    let near = near(floor, look, work, &Palette::of(cx), &around);
    let (groups, live) = in_order(look, &near);
    let mut best: Option<(f64, f64, &Near)> = None;
    for one in groups.values().flatten().chain(&live) {
        let own = width * form(one.mark.family).width;
        let half = if is_live(look, one) { own.max(2.) } else { own } / 2.;
        let line = bent(&one.path.points, bend(scale) / scale);
        let off = (distance(&line, at) * scale - half).max(0.);
        // Of those that it is on, the last.
        if best.is_none_or(|(least, ..)| off <= least) {
            best = Some((off, half, one));
        }
    }
    let (off, half, one) = best?;
    aim::Near::cable(one.path.cable.clone(), off, half)
}

fn draw_cables(pen: &mut Pen, look: &Look, near: &[Near], width: f32, busy: bool, round: bool, c: &Palette) {
    let (groups, live) = in_order(look, near);
    for ((_, family, full, _), group) in &groups {
        let Some(first) = group.first() else { continue };
        let faded = busy || !full;
        let look_of = form(*family);
        let own = width * look_of.width as f32;
        let colour = first.colour.opacity(if faded { 0.16 } else { 0.92 });
        let paths: Vec<&CablePath> = group.iter().map(|n| &*n.path).collect();
        if round {
            if width > 1.4 && !faded {
                // Each with its own dark edge, so a bundle still reads as cables.
                for path in &paths {
                    stroke(pen, &[path], own + 1.2, c.deep.opacity(0.8), 1.);
                    stroke(pen, &[path], own, colour, 1.);
                }
            } else {
                stroke(pen, &paths, own, colour, 1.);
            }
        } else {
            for path in &paths {
                boxes(pen, path, &path.points, own, colour);
            }
        }
        if faded {
            continue;
        }
        stripes(pen, &paths, look_of.stripes, own, first.colour, round);
    }
    let reach = look.traced;
    // The light runs along the cables one after another.
    let lengths: Vec<f64> = live.iter().map(|n| length(&n.path)).collect();
    let mut left = lengths.iter().sum::<f64>() * f64::from(reach);
    for one in live {
        let own = length(&one.path);
        let share = if own > 0. { (left / own).clamp(0., 1.) } else { 1. };
        left -= own;
        let look_of = form(one.mark.family);
        let thick = (width * look_of.width as f32).max(2.);
        stroke(pen, &[&one.path], thick + 6., c.spark.opacity(0.38), share);
        stroke(pen, &[&one.path], thick, one.colour, 1.);
        stripes(pen, &[&one.path], look_of.stripes, thick, one.colour, true);
    }
}

/// Draws the straight stretches of a cable as boxes, which costs far less than a line.
fn boxes(pen: &mut Pen, path: &CablePath, points: &[Point], width: f32, colour: Hsla) {
    let half = px(width / 2.);
    for (i, pair) in points.windows(2).enumerate() {
        if path.gap == Some(i) {
            continue;
        }
        let (a, b) = (pen.at(pair[0]), pen.at(pair[1]));
        let area = Bounds::from_corners(
            point(a.x.min(b.x) - half, a.y.min(b.y) - half),
            point(a.x.max(b.x) + half, a.y.max(b.y) + half),
        );
        pen.quad(area, colour);
    }
}

/// The lines along a cable that say what it is. Too thin to be seen, they are left out.
fn stripes(
    pen: &mut Pen,
    paths: &[&CablePath],
    all: &'static [Stripe],
    width: f32,
    colour: Hsla,
    round: bool,
) {
    for stripe in all {
        let wide = width * stripe.share as f32;
        if wide < 0.65 {
            continue;
        }
        let ink = kinds::stripe_colour(stripe, colour);
        let aside = stripe.aside * f64::from(width) / 2. / pen.view.scale;
        let moved: Vec<CablePath> = match aside == 0. {
            true => Vec::new(),
            false => {
                let aside = |path: &&CablePath| {
                    let mut own = (*path).clone();
                    own.points = beside(&own.points, aside);
                    own
                };
                paths.iter().map(aside).collect()
            }
        };
        let own: Vec<&CablePath> = if moved.is_empty() { paths.to_vec() } else { moved.iter().collect() };
        match stripe.dash {
            Some((long, gap)) => {
                let dash = [long, gap].map(|d| px((d as f32 * width).max(1.5)));
                dashed(pen, &own, wide, ink, &dash, round);
            }
            None if round => stroke(pen, &own, wide, ink, 1.),
            None => own.iter().for_each(|p| boxes(pen, p, &p.points, wide, ink)),
        }
    }
}

/// Dashes along the straight stretches of cables, as boxes. Boxes of their own would lie
/// under `round` lines, so there they are one shape.
fn dashed(pen: &mut Pen, paths: &[&CablePath], width: f32, colour: Hsla, dash: &[Pixels; 2], round: bool) {
    let half = px(width / 2.);
    let mut shape = round.then(PathBuilder::fill);
    let window = pen.bounds;
    for path in paths {
        for (i, pair) in path.points.windows(2).enumerate() {
            if path.gap == Some(i) {
                continue;
            }
            let (a, b) = (pen.at(pair[0]), pen.at(pair[1]));
            let level = (b.x - a.x).abs() > (b.y - a.y).abs();
            let (from, to) = if level { (a.x.min(b.x), a.x.max(b.x)) } else { (a.y.min(b.y), a.y.max(b.y)) };
            let (low, high) =
                if level { (window.left(), window.right()) } else { (window.top(), window.bottom()) };
            let step = dash[0] + dash[1];
            // Only what is in the window, and in step wherever the window is.
            let skip = ((low - from) / step).floor().max(0.);
            let mut at = from + step * skip;
            while at < to.min(high) {
                let end = (at + dash[0]).min(to);
                let area = match level {
                    true => Bounds::from_corners(point(at, a.y - half), point(end, a.y + half)),
                    false => Bounds::from_corners(point(a.x - half, at), point(a.x + half, end)),
                };
                match &mut shape {
                    Some(shape) => {
                        let corners =
                            [area.origin, area.top_right(), area.bottom_right(), area.bottom_left()];
                        shape.add_polygon(&corners, true);
                    }
                    None => pen.quad(area, colour),
                }
                at += step;
            }
        }
    }
    if let Some(Ok(path)) = shape.map(PathBuilder::build) {
        pen.window.paint_path(path, colour);
    }
}

/// The most cables that carry the letter of their kind.
const SIGN_LIMIT: usize = 90;

/// Close up, each cable has the letter of its kind on its longest stretch. It needs no
/// colour to be read.
fn signs(pen: &mut Pen, look: &Look, near: &[Near], width: f32, busy: bool, c: &Palette) {
    if busy || width < 3.2 || near.len() > SIGN_LIMIT {
        return;
    }
    let size = (width * 2.1).clamp(7., 11.);
    for one in near.iter().filter(|n| n.shown == Shown::Full && n.mark.family != Family::Unknown) {
        let pairs = one.path.points.windows(2).enumerate().filter(|(i, _)| one.path.gap != Some(*i));
        let long = |p: &[Point]| (p[1].x - p[0].x).abs() + (p[1].y - p[0].y).abs();
        let Some((_, pair)) = pairs.max_by(|a, b| long(a.1).total_cmp(&long(b.1))) else { continue };
        if long(pair) * pen.view.scale < f64::from(size) * 5. {
            continue;
        }
        // Not in the middle, where those of a bundle would lie on each other. Where the ends
        // are decides, so that it is the same place whenever the design is drawn.
        let ends = [one.path.points.first(), one.path.points.last()];
        let place = ends
            .into_iter()
            .flatten()
            .fold(0u32, |n, end| n.wrapping_mul(31).wrapping_add((end.x / 4.).round() as i64 as u32));
        let share = 0.2 + f64::from(place % 13) / 13. * 0.6;
        let at = Point {
            x: pair[0].x + (pair[1].x - pair[0].x) * share,
            y: pair[0].y + (pair[1].y - pair[0].y) * share,
        };
        let middle = pen.at(at);
        let ground = Bounds::centered_at(middle, self::size(px(size * 1.35), px(size * 1.35)));
        if !ground.intersects(&pen.bounds) || !look.chosen.is_empty() {
            continue;
        }
        pen.window.paint_quad(
            fill(ground, c.page).corner_radii(px(size * 0.68)).border_widths(px(1.)).border_color(one.colour),
        );
        let text =
            Style { mono: true, weight: FontWeight::BOLD, align: TextAlign::Center, ..style(size, c.ink) };
        pen.text(one.mark.family.sign(), middle, text);
    }
}

/// A cable the colour of the page could not be seen, so it is moved away from it.
pub(super) fn readable(mut colour: Hsla, c: &Palette) -> Hsla {
    colour.l = if c.dark { colour.l.max(0.42) } else { colour.l.min(0.66) };
    colour
}

fn length(path: &CablePath) -> f64 {
    path.points.windows(2).map(|p| (p[1].x - p[0].x).abs() + (p[1].y - p[0].y).abs()).sum()
}

/// The plugs of a cable on this side, for it to be drawn over them.
fn plugs(pen: &mut Pen, look: &Look, one: &Near, width: f32, faint: bool, c: &Palette) {
    for (i, (at, next)) in ends(one).into_iter().enumerate() {
        let (Some(at), Some(seat), true) = (at, one.path.seats.get(i), one.path.sides[i] == look.side) else {
            continue;
        };
        if faint {
            kinds::silhouette(pen, *at, seat, &one.mark, one.colour.opacity(0.3));
        } else {
            kinds::seated(pen, [*at, *next.unwrap_or(at)], seat, &one.mark, width, one.colour, c);
        }
    }
}

/// A ring where a cable goes through to the other side of the rack.
fn ring(pen: &mut Pen, look: &Look, one: &Near, width: f32, c: &Palette) {
    for ((at, _), side) in ends(one).into_iter().zip(one.path.sides) {
        if let (Some(at), true) = (at, side != look.side) {
            let across = px((width * 2.6).max(5.));
            let ring = Bounds::centered_at(pen.at(*at), size(across, across));
            let ring = fill(ring, c.page).corner_radii(across / 2.);
            pen.window.paint_quad(ring.border_widths(px((width * 0.6).max(1.))).border_color(one.colour));
        }
    }
}

/// The first and the last point of a cable, each with the one beside it.
fn ends<'a>(one: &'a Near) -> [(Option<&'a Point>, Option<&'a Point>); 2] {
    let points = &one.path.points;
    [(points.first(), points.get(1)), (points.last(), points.iter().rev().nth(1))]
}

/// Draws paths of one colour as one shape, with their corners rounded. `share`
/// draws only the first part of each.
fn stroke(pen: &mut Pen, paths: &[&CablePath], width: f32, colour: Hsla, share: f64) {
    let radius = bend(pen.view.scale);
    for some in paths.chunks(60) {
        let mut shape = PathBuilder::stroke(px(width));
        for path in some {
            let points: Vec<Point> = path.points.iter().map(|p| pen.view.to_screen(*p)).collect();
            let at = |p: Point| pen.bounds.origin + point(px(p.x as f32), px(p.y as f32));
            let Some(first) = points.first() else { continue };
            shape.move_to(at(*first));
            let total: f64 = points.windows(2).map(|p| (p[1].x - p[0].x).hypot(p[1].y - p[0].y)).sum();
            let mut left = total * share;
            for i in 1..points.len() {
                let (from, to) = (points[i - 1], points[i]);
                let long = (to.x - from.x).hypot(to.y - from.y);
                if long < 0.01 {
                    continue;
                }
                if path.gap == Some(i - 1) {
                    // Between two areas it is drawn as a crossing.
                    left -= long;
                    if left <= 0. {
                        break;
                    }
                    shape.move_to(at(to));
                    continue;
                }
                let along = |d: f64| Point {
                    x: from.x + (to.x - from.x) * d / long,
                    y: from.y + (to.y - from.y) * d / long,
                };
                if left <= long {
                    shape.line_to(at(along(left.max(0.01))));
                    break;
                }
                left -= long;
                match points.get(i + 1).filter(|_| path.gap != Some(i)) {
                    Some(next) => {
                        let then = (next.x - to.x).hypot(next.y - to.y);
                        let r = radius.min(long / 2.).min(then / 2.);
                        if then < 0.01 || r < 0.4 {
                            shape.line_to(at(to));
                            continue;
                        }
                        shape.line_to(at(along(long - r)));
                        let out = Point {
                            x: to.x + (next.x - to.x) * r / then,
                            y: to.y + (next.y - to.y) * r / then,
                        };
                        shape.curve_to(at(out), at(to));
                    }
                    None => shape.line_to(at(to)),
                }
            }
        }
        if let Ok(shape) = shape.build() {
            pen.window.paint_path(shape, colour);
        }
    }
}

fn surrounding(points: &[Point]) -> Option<Rect> {
    points.iter().map(|p| Rect { x: p.x, y: p.y, width: 0., height: 0. }).reduce(|a, b| a.union(&b))
}

/// Names, the plate under each cabinet, and rings round what is chosen.
/// Room for a name beside a rack, from one to the next.
const NAME_LINE: f32 = 11.;

/// How high the name of a device beside its rack stands. What reaches out of the view at the
/// top keeps its name in it, as long as the name of the device below has its place.
fn name_level(middle: f32, foot: f32, top: f32, unit: f32) -> Option<f32> {
    let below = foot + unit / 2.;
    let y = middle.max((top + 8.).min(below - NAME_LINE.min(unit)));
    (y >= top + 5.).then_some(y)
}

fn labels(
    pen: &mut Pen,
    floor: &Floor,
    work: Option<&Work>,
    look: &Look,
    index: usize,
    c: &Palette,
    visible: &Rect,
) {
    let Some(place) = floor.cabinet(index) else { return };
    let s = pen.view.scale;
    let unit = (UNIT_MM * s) as f32;
    let dark =
        look.failure.and_then(|(feed, _)| Some(&work?.analysis.failures[usize::from(feed == Feed::B)].dark));
    let beside = look.only.is_some() && look.names && unit >= 9.;
    let mut free_from = f32::NEG_INFINITY;
    let mut rails = Vec::new();
    for device in floor.top_down(index) {
        let Some(at) = look.place_of(floor, index, device) else { continue };
        if !at.intersects(visible) {
            continue;
        }
        let area = pen.crisp(at);
        let chosen = look.selection.contains(&device.id);
        let hovered = look.hover == Some(Hit::Device(device.id.clone()));
        let slot = Slot::of(device);
        let is_dark = dark.is_some_and(|d| d.contains_key(&device.id));
        let ink = if is_dark { c.bad } else { c.ink };
        if look.names {
            if slot.fixing == Fixing::Rail {
                if beside {
                    rails.push((area.center().x, &device.name, chosen));
                }
            } else if beside {
                let (middle, foot) = (f32::from(area.center().y), f32::from(area.bottom()));
                let y = name_level(middle, foot, f32::from(pen.bounds.top()), unit);
                // Half a pixel for the rounding of the units.
                if let Some(y) = y.filter(|y| y - free_from >= unit.min(NAME_LINE) - 0.5) {
                    free_from = y;
                    let edge = pen.at(Point { x: place.x + place.width, y: 0. }).x;
                    let half = slot.width != nexmap_rack::Width::Full;
                    let line =
                        Bounds { origin: point(edge + px(3.), px(y.round())), size: size(px(14.), px(1.)) };
                    pen.quad(line, if chosen { c.spark } else { c.frame_line });
                    let style = Style {
                        weight: FontWeight::MEDIUM,
                        most: 190.,
                        ..style(12., if chosen { c.spark } else { ink })
                    };
                    let name =
                        if half { format!("{} ({})", device.name, slot.width) } else { device.name.clone() };
                    let used = pen.text(&name, point(edge + px(23.), px(y)), style);
                    let small = Style { mono: true, ..self::style(10., c.muted) };
                    pen.text(&slot.units(), point(edge + px(23.) + used + px(8.), px(y)), small);
                }
            } else if unit >= 7.4 && !hovered && !writes_on_label(s) {
                on_plate(pen, look, device, area, unit, ink, c);
            }
        }
        if chosen {
            pen.ring(area.dilate(px(1.)), c.spark, 2.);
        } else if look.found.contains(&device.id) {
            pen.ring(area.dilate(px(1.)), c.warning, 1.5);
        } else if hovered {
            pen.ring(area, c.ink.opacity(0.55), 1.);
        }
    }

    // Strips above each other, and in a small rack also those at its two sides, have their names
    // above each other as well, in the same order.
    let over = pen.at(Point { x: 0., y: place.y }).y - px(9.);
    let spans: Vec<(f32, f32)> = rails.iter().map(|(x, name, _)| (f32::from(*x), name_width(name))).collect();
    for ((x, name, chosen), line) in rails.iter().zip(name_lines(&spans)) {
        let style = Style {
            mono: true,
            align: TextAlign::Center,
            most: RAIL_NAME,
            ground: Some(c.page.opacity(0.9)),
            ..style(10., if *chosen { c.spark } else { c.muted })
        };
        pen.text(name, point(*x, over - px(13. * line as f32)), style);
    }

    // The plate under the cabinet.
    let Some(rack) = floor.rack(index) else { return };
    let (foot, lower) = foot_of(floor, look.only.is_some(), rack, place);
    let foot = pen.at(foot) + point(px(0.), px(lower as f32));
    let wide = (place.width * s) as f32;
    let active = look.active == Some(index);
    let name = Style {
        weight: FontWeight::SEMIBOLD,
        align: TextAlign::Center,
        most: wide + 60. * s as f32,
        ..style(
            if wide > 90. { 13. } else { 10.5 },
            if active || look.only.is_some() { c.ink } else { c.muted },
        )
    };
    pen.text(&rack.name, foot + point(px(0.), px(20.)), name);
    let Some(report) = work.and_then(|w| w.analysis.rack(rack.id.as_str())) else { return };
    if wide > 56. {
        let line = Style { mono: true, align: TextAlign::Center, most: wide + 20., ..style(10., c.muted) };
        let text = if wide > 130. && report.budget.watts > 0. {
            format!("{}/{}U · {}", report.budget.used, report.budget.height, kilowatts(report.budget.watts))
        } else {
            format!("{}/{}U", report.budget.used, report.budget.height)
        };
        // In a row the notes themselves are not drawn: they would lie on the next rack.
        let notes = match floor.notes.get(&rack.id).filter(|_| look.only.is_none() && wide > 130.) {
            Some(1) => " · 1 note".to_owned(),
            Some(n) => format!(" · {n} notes"),
            None => String::new(),
        };
        let text = text + &notes;
        pen.text(&text, foot + point(px(0.), px(36.)), line);
    }
    if !look.health || wide < 48. || report.budget.used == 0 {
        // Those of neighbours would run into each other, and an empty rack has none.
        return;
    }
    // Health as signal strength, with the number beside it.
    let (score, colour) = match report.health.score.zip(report.health.band()) {
        Some((score, of)) => (score, band(of, c)),
        // Its power is not drawn yet, and a number would say something of it.
        None => return,
    };
    let bars = (f32::from(score) / 20.).ceil() as i32;
    let start = foot + point(px(-22.), px(56.));
    for i in 0..5 {
        let tall = 3. + i as f32 * 2.;
        let bar =
            Bounds { origin: start + point(px(i as f32 * 4.), px(-tall)), size: size(px(2.5), px(tall)) };
        pen.quad(bar, if i < bars { colour } else { c.off.opacity(0.7) });
    }
    let style = Style { mono: true, weight: FontWeight::MEDIUM, ..style(10.5, colour) };
    pen.text(&score.to_string(), start + point(px(24.), px(-5.)), style);
}

/// Under what the name of a rack stands: a point of the floor, and how much lower on the screen.
pub(super) fn foot_of(floor: &Floor, alone: bool, rack: &nexmap_model::Rack, place: Rect) -> (Point, f64) {
    let x = place.x + place.width / 2.;
    if alone && on_wall(rack) {
        // Looked at alone, the floor may be far below what shows.
        return (Point { x, y: place.y + place.height }, 10.);
    }
    (Point { x, y: floor.row.height }, 0.)
}

pub fn band(band: Band, c: &Palette) -> Hsla {
    match band {
        Band::Good => c.good,
        Band::Fair => c.warning,
        Band::Poor => c.bad,
    }
}

/// A name written on the unit itself, for a row seen from further back.
fn on_plate(
    pen: &mut Pen,
    look: &Look,
    device: &nexmap_model::Device,
    area: Bounds<Pixels>,
    unit: f32,
    ink: Hsla,
    c: &Palette,
) {
    let scale = pen.view.scale as f32;
    let size = (unit * 0.68).clamp(6., 11.);
    let inset = px(18. * scale + 3.);
    let half = Slot::of(device).width != nexmap_rack::Width::Full;
    let most = f32::from(area.size.width) * if half { 0.8 } else { 0.55 };
    let mut style = Style { weight: FontWeight::MEDIUM, most, ..style(size, ink) };
    // Ports and blocks behind it would make it hard to read.
    style.ground = Some(c.material(Material::Plate).opacity(0.94));
    if look.detail == Detail::Full {
        style.most = most.min(150.);
    }
    let y = area.top() + px(unit / 2.).min(area.size.height / 2.);
    pen.text(&device.name, point(area.left() + inset, y), style);
}

/// What the pointer is doing: ghosts, a cable in hand, a box, a lit port.
fn overlay(pen: &mut Pen, floor: &Floor, look: &Look, c: &Palette) {
    zones::paint_drop(pen, floor, look, c);
    let refused = look.sliding.refused.iter().flat_map(|(ghosts, aside)| ghosts.iter().map(|g| (g, *aside)));
    for (ghost, aside) in look.ghosts.iter().map(|g| (g, 0.)).chain(refused) {
        let Some(area) = floor.slot_at(ghost.rack, &ghost.slot) else { continue };
        let mut area = pen.crisp(area);
        area.origin.x += px(aside);
        let colour = if ghost.fits { c.spark } else { c.bad };
        pen.quad(area, c.page.opacity(0.55));
        pen.quad(area, colour.opacity(0.22));
        pen.ring(area, colour, 2.);
        let middle = area.center();
        let style = Style {
            weight: FontWeight::SEMIBOLD,
            align: TextAlign::Center,
            ground: Some(c.page.opacity(0.92)),
            ..style(12., colour)
        };
        pen.text(&ghost.label, middle, style);
    }
    let port_ring = |pen: &mut Pen, at: &PortRef, colour: Hsla| {
        if let Some(rect) = port_rect(floor, look, at) {
            let area = pen.rect(rect).dilate(px(1.5));
            pen.window.paint_quad(
                outline(area, colour, BorderStyle::Solid).border_widths(px(2.)).corner_radii(px(2.)),
            );
        }
    };
    if let Some(trace) = &look.trace {
        for port in &trace.ports {
            port_ring(pen, port, c.spark);
        }
    }
    if let Some(Hit::Port(port)) = &look.hover {
        let ok = look.wire.is_none_or(|(.., ok)| ok);
        port_ring(pen, port, if ok { c.spark } else { c.bad });
    }
    if let Some((from, to, _)) = look.wire {
        let (a, b) = (pen.at(from), pen.at(to));
        // It hangs a little, the way a lead in the hand does.
        let sag = px(((b.x - a.x).abs().min(px(300.)) / px(1.)) * 0.18 + 12.);
        let middle = point((a.x + b.x) / 2., a.y.max(b.y) + sag);
        for (width, colour) in [(6., c.spark.opacity(0.3)), (2.5, look.wire_colour)] {
            let mut shape = PathBuilder::stroke(px(width));
            shape.move_to(a);
            shape.curve_to(b, middle);
            if let Ok(shape) = shape.build() {
                pen.window.paint_path(shape, colour);
            }
        }
        for end in [a, b] {
            let dot = Bounds::centered_at(end, size(px(8.), px(8.)));
            pen.window.paint_quad(fill(dot, c.spark).corner_radii(px(4.)));
        }
    }
    if let Some(area) = look.marquee {
        let area = pen.rect(area);
        pen.quad(area, c.spark.opacity(0.08));
        pen.ring(area, c.spark, 1.);
    }
}

/// Whether a rack is on the stage when only one rack, or one area, is looked at.
pub fn shows(floor: &Floor, only: Option<usize>, zone: Option<usize>, rack: usize) -> bool {
    match (only, zone.and_then(|z| floor.area(z))) {
        (Some(only), _) => only == rack,
        (None, Some(zone)) => zone.racks.contains(&rack),
        (None, None) => floor.cabinet(rack).is_some(),
    }
}

/// Where a port is on the floor, when it can be seen.
pub fn port_rect(floor: &Floor, look: &Look, at: &PortRef) -> Option<Rect> {
    find_port(floor, look.side, (look.only, look.zone), at)
}

/// `shown` is the one rack, or the one area, that is looked at.
pub fn find_port(
    floor: &Floor,
    view: Side,
    (only, zone): (Option<usize>, Option<usize>),
    at: &PortRef,
) -> Option<Rect> {
    let device = floor.device(&at.device_id)?;
    let index = floor.place_of(device.rack_id.as_ref()?)?;
    if !shows(floor, only, zone, index) {
        return None;
    }
    let place = floor.seen_at(index, device, view)?;
    let face = nexmap_rack::faceplate::face_seen(device, view, Detail::Full)?;
    let port = face.ports.into_iter().find(|p| p.id == at.iface_id)?;
    Some(Rect { x: place.x + port.rect.x, y: place.y + port.rect.y, ..port.rect })
}

/// How large the stage draws the racks when nobody has moved it: all of them,
/// or as much of the row as stays readable, with the active rack in view.
pub fn fit(floor: &Floor, work: Option<&Work>, look: &Look, bounds: Bounds<Pixels>) -> Viewport {
    let (width, height) = (f64::from(bounds.size.width), f64::from(bounds.size.height));
    let only = look.only.and_then(|i| floor.cabinet(i));
    let row = Rect { x: 0., y: 0., width: floor.row.width, height: floor.row.height };
    // One area, or the whole row.
    let row = look.zone.and_then(|i| floor.area(i)).map_or(row, |z| z.rect);
    let area = only.map_or(row, |cabinet| {
        // Room for the notes beside a lone rack. The names have a place of their own.
        let index = look.only.unwrap_or(0);
        let rack = floor.rack(index).map_or("", |r| r.id.as_str());
        let notes = kept::on_rack(&floor.document, rack).take(200);
        let all = notes.filter_map(|n| notes::place(floor, index, n, 0.)).fold(cabinet, |a, b| a.union(&b));
        // One put far away by a slip, or a damaged file, must not shrink the rack to a dot.
        let most = Rect {
            x: cabinet.x - 1200.,
            y: cabinet.y - 400.,
            width: cabinet.width + 2400.,
            height: cabinet.height + 800.,
        };
        let (x, y) = (all.x.max(most.x), all.y.max(most.y));
        let hangs = floor.rack(index).is_some_and(on_wall);
        // As much of the wall below it as leaves the rack large enough to work on.
        let below = if hangs { floor.row.height - cabinet.y - cabinet.height } else { 0. };
        let reach = ((height - 180.) / 0.5 - cabinet.height).clamp(120., below.max(120.));
        let foot = cabinet.y + cabinet.height + if hangs { reach } else { 0. };
        Rect {
            x,
            y,
            width: (all.x + all.width).min(most.x + most.width) - x,
            height: (all.y + all.height).min(most.y + most.height).max(foot) - y,
        }
    });
    let small = height < 520.;
    let areas = only.is_none() && !floor.row.areas.is_empty();
    let top = match (only.is_some(), areas) {
        (true, _) => 58.,
        // One area alone has the way back to the others over it.
        (_, true) => zones::head(work, look.cables) + if look.zone.is_some() { 62. } else { 18. },
        _ => 54.,
    } - if small && !areas { 16. } else { 0. };
    let rows = if areas { zones::foot(floor) - zones::FOOT_PX } else { 0. };
    let bottom = if small { 98. } else { 104. } + if areas { 14. } else { 0. } + rows;
    // The column of names needs units tall enough to put one beside each.
    let tall = (height - top - bottom) / area.height.max(1.) * UNIT_MM >= 9.;
    let names = if only.is_some() && look.names && tall && width > 480. { 190. } else { 0. };
    let (left, right) = if areas { (22., 22.) } else { (40., 28. + names) };
    // Cables between racks run above the row.
    let crossing = look.cables && only.is_none() && floor.racks.len() > 1;
    let above = match areas {
        true => zones::above(work, look.cables),
        false if crossing => 160.,
        false => 0.,
    };
    let across = (width - left - right).max(40.) / area.width.max(1.);
    let down = (height - top - bottom).max(40.) / (area.height + above).max(1.);
    let scale = across.min(down).min(1.3);
    // Below this the names on the gear could not be read.
    let readable = down.min(if areas { 0.2 } else { 0.23 });
    let scale = if only.is_none() && !look.whole && scale < readable { readable } else { scale };
    let y = top + above * scale + ((height - top - bottom) - (area.height + above) * scale).max(0.) / 2.;
    let room = width - left - right;
    let x = if area.width * scale <= room {
        left + (room - area.width * scale) / 2. - area.x * scale
    } else {
        let active = look.active.and_then(|i| {
            let closed = || floor.area_at_rack(i).and_then(|a| floor.area(a)).map(|a| a.rect);
            floor.cabinet(i).or_else(closed)
        });
        // A room whose details show and that the rack in hand is not in.
        let room = look.area.and_then(|i| floor.area(i));
        let room = room.filter(|a| look.active.is_none_or(|i| !a.racks.contains(&i))).map(|a| a.rect);
        let active = room.or(active).unwrap_or(area);
        let centred = width / 2. - active.center().x * scale;
        // The area may be anywhere along the row.
        centred.clamp(width - right - (area.x + area.width) * scale, left - area.x * scale)
    };
    let view = Viewport { scale, offset: Point { x, y: y - area.y * scale } };
    if look.beside <= 0. || x + area.x * scale >= look.beside {
        return view;
    }
    // Smaller, if they need not be much smaller for it.
    // The names beside a lone rack have more room than most of them take.
    let right = if names > 0. { right - 38. } else { right };
    let free = (width - look.beside - right).max(1.);
    let smaller = scale.min(free / area.width.max(1.));
    if smaller < scale * 0.6 || only.is_none() && !look.whole && smaller < readable {
        return view;
    }
    let y = top + above * smaller + ((height - top - bottom) - (area.height + above) * smaller).max(0.) / 2.;
    let x = look.beside + (free - area.width * smaller).min(0.) - area.x * smaller;
    Viewport { scale: smaller, offset: Point { x, y: y - area.y * smaller } }
}

/// A small picture of the racks on a floor, standing at the foot of its
/// box. `tallest` units would fill the height, so pictures share a scale.
pub fn miniature(
    floor: &Floor,
    faces: &mut Faces,
    side: Side,
    tallest: f64,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(place) = floor.cabinet(0) else { return };
    let colours = Palette::small(cx);
    let (width, height) = (f64::from(bounds.size.width), f64::from(bounds.size.height));
    // The whole row, where there is one, with a wall rack at its height over the floor.
    let wide = floor.row.width.max(place.width);
    let scale = ((height - 5.) / (tallest * UNIT_MM + 2. * CABINET_END_MM)).min((width - 6.) / wide);
    let offset = Point { x: (width - wide * scale) / 2., y: height - 5. - floor.row.height * scale };
    let look = Look { view: Viewport { offset, scale }, side, only: None, ..Look::plain() };
    let visible = Rect { x: -1e4, y: -1e4, width: 4e4, height: 2e4 };
    let all: Vec<usize> = (0..floor.racks.len()).collect();
    let mut pen = Pen { bounds, view: look.view, window, cx };
    layer(&mut pen, |pen| {
        zones::paint_floors(pen, floor, &colours);
        zones::paint_walls(pen, floor, &look, &all, &colours);
        for &index in &all {
            cabinet(pen, floor, &look, index, &colours, &visible);
            gear(pen, floor, None, &look, faces, index, &colours, &visible);
        }
    });
}

/// Every rack on a floor in a row, standing at the foot of the box, with a unit never
/// taller than `most` pixels. Small, and with nothing written on it.
pub fn row(
    floor: &Floor,
    work: Option<&Work>,
    faces: &mut Faces,
    most: f64,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    if floor.racks.is_empty() {
        return;
    }
    let colours = Palette::small(cx);
    let (width, height) = (f64::from(bounds.size.width), f64::from(bounds.size.height));
    // Cables between racks run above them.
    let above = if work.is_some() && floor.racks.len() > 1 { 170. } else { 0. };
    let (wide, tall) = (floor.row.width.max(1.), (floor.row.height + above).max(1.));
    let scale = (width / wide).min((height - 4.) / tall).min(most / UNIT_MM);
    if scale <= 0. {
        return;
    }
    let offset = Point { x: (width - wide * scale) / 2., y: height - 4. - floor.row.height * scale };
    let detail = Detail::Low.for_zoom(scale * UNIT_MM);
    let look = Look {
        view: Viewport { offset, scale },
        only: None,
        cables: work.is_some(),
        detail,
        ..Look::plain()
    };
    let visible = look.view.visible(width, height);
    let mut pen = Pen { bounds, view: look.view, window, cx };
    let all: Vec<usize> = (0..floor.racks.len()).collect();
    layer(&mut pen, |pen| {
        zones::paint_floors(pen, floor, &colours);
        zones::paint_walls(pen, floor, &look, &all, &colours);
        for &index in &all {
            cabinet(pen, floor, &look, index, &colours, &visible);
        }
    });
    layer(&mut pen, |pen| {
        for index in 0..floor.racks.len() {
            gear(pen, floor, None, &look, faces, index, &colours, &visible);
        }
    });
    if let Some(work) = work {
        layer(&mut pen, |pen| cables(pen, floor, &look, work, &colours, &visible));
    }
}

/// One face on its own, filling the width of its box.
pub fn portrait(plan: &Plan, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    // Most of a long list is scrolled out of sight, and costs nothing there.
    if !bounds.intersects(&window.content_mask().bounds) {
        return;
    }
    let colours = Palette::of(cx);
    let (width, height) = (f64::from(bounds.size.width), f64::from(bounds.size.height));
    let scale = (width / plan.width).min(height / plan.height);
    let offset = Point { x: (width - plan.width * scale) / 2., y: (height - plan.height * scale) / 2. };
    let floor = Floor::new(&nexmap_model::Document::new(""));
    let look = Look { view: Viewport { offset, scale }, ..Look::plain() };
    let mut pen = Pen { bounds, view: look.view, window, cx };
    let place = Rect { x: 0., y: 0., width: plan.width, height: plan.height };
    layer(&mut pen, |pen| {
        face(pen, &floor, &look, &Id::from(""), plan, place, &colours, false);
        let edge = pen.crisp(place);
        pen.ring(edge, colours.frame_line, 1.);
    });
}

/// What is marked on a face in the editor of ports and parts.
pub struct Bench<'a> {
    /// Where parts can stand.
    pub ground: Rect,
    pub part: Option<Rect>,
    pub port: Option<Rect>,
    /// What is in the hand has no room here.
    pub refused: bool,
    /// Ports with a cable.
    pub cabled: &'a HashSet<Id>,
}

/// One face close up, with what is chosen on it.
pub fn bench(
    plan: &Plan,
    view: Viewport,
    marks: &Bench,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let colours = Palette::of(cx);
    let mut floor = Floor::new(&nexmap_model::Document::new(""));
    let own = Id::from("");
    floor.cabled =
        marks.cabled.iter().map(|p| PortRef { device_id: own.clone(), iface_id: p.clone() }).collect();
    let look = Look { view, detail: Detail::Full, ..Look::plain() };
    let place = Rect { x: 0., y: 0., width: plan.width, height: plan.height };
    let mut pen = Pen { bounds, view, window, cx };
    layer(&mut pen, |pen| face(pen, &floor, &look, &own, plan, place, &colours, false));
    layer(&mut pen, |pen| {
        tags(pen, plan, place, &colours);
        let edge = pen.crisp(place);
        pen.ring(edge, colours.frame_line, 1.);
        let mark = if marks.refused { colours.bad } else { colours.spark };
        if let Some(part) = marks.part {
            let area = pen.crisp(part).dilate(px(1.));
            pen.window.paint_quad(
                outline(area, mark, BorderStyle::Solid).border_widths(px(2.)).corner_radii(px(3.)),
            );
        }
        if let Some(port) = marks.port {
            let area = pen.crisp(port).dilate(px(2.));
            pen.quad(area, mark.opacity(0.25));
            pen.ring(area, mark, 2.);
        }
        if marks.refused {
            let area = pen.crisp(marks.ground);
            pen.window.paint_quad(outline(area, colours.bad, BorderStyle::Dashed).border_widths(px(1.)));
        }
    });
}

impl Look {
    /// Whether a rack is on the stage.
    /// Where gear is drawn: at its place, or on the last bit of the way there.
    fn place_of(&self, floor: &Floor, index: usize, device: &nexmap_model::Device) -> Option<Rect> {
        let place = floor.seen_at(index, device, self.side)?;
        let (x, y) = self.sliding.beside.get(&device.id).copied().unwrap_or_default();
        Some(Rect { x: place.x + x, y: place.y + y, ..place })
    }

    pub fn shows(&self, floor: &Floor, rack: usize) -> bool {
        shows(floor, self.only, self.zone, rack)
    }

    /// Nothing chosen, nothing going on.
    pub fn plain() -> Self {
        Self {
            view: Viewport::default(),
            beside: 0.,
            side: Side::Front,
            only: Some(0),
            zone: None,
            area: None,
            whole: false,
            drop: None,
            aimed: None,
            held: Vec::new(),
            picked: HashSet::new(),
            active: None,
            detail: Detail::Low,
            names: false,
            health: true,
            cables: false,
            kinds: Rc::default(),
            selection: HashSet::new(),
            chosen: Vec::new(),
            lifted: None,
            note: None,
            hover: None,
            trace: None,
            traced: 1.,
            ghosts: Vec::new(),
            helped: Vec::new(),
            helping: false,
            lit: None,
            failure: None,
            sliding: Sliding::default(),
            tints: Rc::default(),
            wire: None,
            holding: None,
            wire_colour: gpui_kit::black(),
            marquee: None,
            found: HashSet::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    /// What was half out at the top took the place of the name below it.
    #[test]
    fn a_name_beside_the_rack_never_costs_the_next_one_its_own() {
        for unit in [9., 10., 11., 13.4, 17., 26., 40.] {
            for moved in 0..80 {
                let (top, first) = (100., 100. - moved as f32 * 0.5);
                let mut last = f32::NEG_INFINITY;
                for n in 0..6 {
                    let foot = first + unit * (n + 1) as f32;
                    let middle = foot - unit / 2.;
                    let Some(y) = super::name_level(middle, foot, top, unit) else {
                        assert!(middle < top + 5., "{unit} {moved} {n}");
                        continue;
                    };
                    assert!(y - last >= unit.min(super::NAME_LINE) - 0.5, "{unit} {moved} {n}");
                    last = y;
                }
            }
        }
    }

    #[test]
    fn names_of_strips_never_lie_on_each_other() {
        // Two on the right and one on the left, then the same in a small rack.
        assert_eq!(super::name_lines(&[(300., 40.), (300., 52.), (30., 52.)]), [1, 0, 0]);
        assert_eq!(super::name_lines(&[(60., 40.), (60., 52.), (30., 52.)]), [2, 1, 0]);
        assert!(super::name_lines(&[]).is_empty());
    }
}
