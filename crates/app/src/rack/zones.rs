//! Draws what the racks stand in and hang on: the areas round them, and the walls behind.
//! Names are the same size at any zoom, so an area's head is measured in pixels.

use gpui_kit::{
    BorderStyle, Bounds, FontWeight, Hsla, PathBuilder, Pixels, SharedString, TextAlign,
    TransformationMatrix, fill, outline, point, px, size,
};
use nexmap_art::Icon;
use nexmap_model::{Point, Rect};
use nexmap_rack::{
    areas,
    layout::Zone,
    mounting::{bracket, is_open, lift, millimetres, on_wall},
    power::kilowatts,
};

use super::{
    floor::{Floor, Hit, RunOut, Work},
    paint::{Look, Pen, Style, readable, style},
    palette::{Palette, hex},
};
use crate::editor::Viewport;

/// The name of an area and what it holds.
const NAME_PX: f64 = 46.;
/// One line about cables to another area.
const LINE_PX: f64 = 14.;
/// Below the floor, for the names of the racks.
pub const FOOT_PX: f64 = 70.;
/// More below that, for the names of the rows, when racks are in any.
const ROWS_PX: f64 = 24.;
/// One of the buttons in the head of a room.
const TOOL_PX: f64 = 24.;
/// More lines about cables than this would push the racks off the stage.
const MOST_LINES: usize = 4;
/// Where the cables overhead and the head of the area meet.
const TRAYS_MM: f64 = 162.;
/// How far a wall reaches past the racks on it.
const WALL_MM: f64 = 58.;

/// A button in the head of a room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Add,
    Alone,
    More,
}

impl Tool {
    pub const ALL: [Self; 3] = [Self::Add, Self::Alone, Self::More];

    pub fn label(self) -> &'static str {
        match self {
            Self::Add => "Add a rack to this room",
            Self::Alone => "Look at it alone, or at all",
            Self::More => "More for this room",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Add => Icon::Plus,
            Self::Alone => Icon::Focus,
            Self::More => Icon::More,
        }
    }
}

/// How far the areas reach below the floor, in pixels.
pub fn foot(floor: &Floor) -> f64 {
    let rows = floor.row.areas.iter().any(|a| !a.closed && !a.rows.is_empty());
    FOOT_PX + if rows { ROWS_PX } else { 0. }
}

/// The name of a room and its buttons, where they show: they stay on the stage while any of
/// the room does. In pixels, on a stage this wide.
pub fn head_box(frame: Rect, stage: f64) -> Rect {
    let x = frame.x.max(0.).min(frame.x + frame.width);
    let right = (frame.x + frame.width).min(stage.max(x));
    let y = frame.y.max(4.).min(frame.y + frame.height - NAME_PX);
    Rect { x, y, width: (right - x).max(0.), height: NAME_PX }
}

/// The buttons there is room for, from right to left.
pub fn tools(head: Rect) -> impl Iterator<Item = (Tool, Rect)> {
    // The menu has them all, so it stays the longest.
    let count = match head.width {
        w if w >= 190. => 3,
        w if w >= 130. => 2,
        w if w >= 74. => 1,
        _ => 0,
    };
    let shown: &[Tool] = match count {
        3 => &[Tool::More, Tool::Alone, Tool::Add],
        2 => &[Tool::More, Tool::Add],
        1 => &[Tool::More],
        _ => &[],
    };
    let right = head.x + head.width - 4.;
    shown.iter().enumerate().map(move |(i, tool)| {
        let x = right - (i + 1) as f64 * TOOL_PX;
        (*tool, Rect { x, y: head.y + 7., width: TOOL_PX, height: TOOL_PX })
    })
}

/// The button in the middle of a room that waits for a rack.
pub fn add_box(frame: Rect) -> Rect {
    let width = (frame.width - 24.).clamp(20., 132.);
    let middle = frame.center();
    Rect { x: middle.x - width / 2., y: middle.y - 12., width, height: 58. }
}

/// The room over the racks, in millimetres, before an area's head.
pub fn above(work: Option<&Work>, cables: bool) -> f64 {
    let crossing = work.is_some_and(|w| cables && w.paths.iter().any(|p| p.overhead));
    if crossing { TRAYS_MM } else { 30. }
}

/// How high the heads of the areas are. All are the same, so that their tops line up.
pub fn head(work: Option<&Work>, cables: bool) -> f64 {
    let most = work.map_or(0, |w| w.runs.iter().map(Vec::len).max().unwrap_or(0));
    NAME_PX + if cables { most.min(MOST_LINES) as f64 * LINE_PX } else { 0. }
}

/// An area's box, in pixels of the stage.
pub fn frame(floor: &Floor, work: Option<&Work>, view: Viewport, cables: bool, zone: &Zone) -> Rect {
    let top = view.to_screen(Point { x: zone.rect.x, y: -above(work, cables) });
    let foot = view.to_screen(Point { x: 0., y: floor.row.height }).y + foot(floor);
    let y = top.y - head(work, cables);
    Rect { x: top.x, y, width: zone.rect.width * view.scale, height: foot - y }
}

/// What of an area a point of the stage is on: its name, one of its buttons, or all of it
/// when it is closed or empty.
pub fn at(
    floor: &Floor,
    work: Option<&Work>,
    view: Viewport,
    cables: bool,
    stage: f64,
    p: Point,
) -> Option<(usize, Option<Tool>)> {
    floor.row.areas.iter().enumerate().find_map(|(i, zone)| {
        let frame = frame(floor, work, view, cables, zone);
        let head = head_box(frame, stage);
        if let Some((tool, _)) = tools(head).find(|(_, at)| at.contains(p)) {
            return Some((i, Some(tool)));
        }
        if zone.racks.is_empty() && add_box(frame).contains(p) {
            return Some((i, Some(Tool::Add)));
        }
        // All of it, where the name is the whole target.
        let whole = zone.closed || zone.racks.is_empty();
        (head.contains(p) || whole && frame.contains(p)).then_some((i, None))
    })
}

/// Whether a point of the stage is on the mark that opens and closes an area.
pub fn on_mark(frame: Rect, zone: &Zone, stage: f64, p: Point) -> bool {
    !zone.racks.is_empty() && Rect { width: 26., ..head_box(frame, stage) }.contains(p)
}

fn colour(floor: &Floor, zone: &Zone, c: &Palette) -> Option<Hsla> {
    let place = zone.place.as_ref().and_then(|id| floor.document.locations.get(id.as_str()))?;
    Some(readable(hex(place.color.as_deref()?)?, c))
}

/// "2 racks · 31/66U · 2.4 kW"
fn holds(floor: &Floor, work: Option<&Work>, zone: &Zone, most: f32) -> String {
    let count = zone.racks.len();
    let mut words = vec![match count {
        0 => "No racks yet".to_owned(),
        1 => "1 rack".to_owned(),
        n => format!("{n} racks"),
    }];
    if let Some(work) = work {
        let racks = floor.racks.get(zone.racks.clone()).unwrap_or_default();
        let reports: Vec<_> = racks.iter().filter_map(|id| work.analysis.rack(id.as_str())).collect();
        if !reports.is_empty() {
            let (used, height) =
                reports.iter().fold((0, 0), |(u, h), r| (u + r.budget.used, h + r.budget.height));
            words.push(format!("{used}/{height}U"));
            let watts = reports.iter().map(|r| r.budget.watts).sum::<f64>() + 0.;
            if watts > 0. {
                words.push(kilowatts(watts));
            }
        }
    }
    // As much of it as there is room for, rather than a figure cut in two.
    while words.len() > 1 && words.join(" · ").chars().count() as f32 * 6.1 > most {
        words.pop();
    }
    words.join(" · ")
}

/// The areas that are drawn: one when it is looked at alone, otherwise all of them.
fn shown<'a>(floor: &'a Floor, look: &'a Look) -> impl Iterator<Item = (usize, &'a Zone)> {
    let some = floor.row.areas.iter().enumerate();
    some.filter(|(i, _)| look.only.is_none() && look.zone.is_none_or(|only| only == *i))
}

pub(super) fn paint_areas(pen: &mut Pen, floor: &Floor, work: Option<&Work>, look: &Look, c: &Palette) {
    let floor_y = pen.at(Point { x: 0., y: floor.row.height }).y.round();
    for (index, zone) in shown(floor, look) {
        let frame = frame(floor, work, look.view, look.cables, zone);
        let box_ = area_of(pen, frame);
        if !box_.intersects(&pen.bounds) {
            continue;
        }
        let tint = colour(floor, zone, c);
        let chosen = look.area == Some(index);
        let hovered = look.hover == Some(Hit::Area(index));
        let target = look.drop.is_some_and(|(area, _)| area == Some(index)) || look.aimed == Some(index);
        let ground = tint.map_or(c.page, |t| c.page.blend(t.opacity(if c.dark { 0.07 } else { 0.045 })));
        let edge = match (target || chosen, tint) {
            (true, _) => c.spark,
            (_, Some(t)) => c.edge.blend(t.opacity(0.55)),
            _ if hovered => c.muted,
            _ => c.edge,
        };
        let width = if target || chosen { 1.5 } else { 1. };
        pen.window
            .paint_quad(fill(box_, ground).corner_radii(px(5.)).border_widths(px(width)).border_color(edge));
        if let Some(tint) = tint {
            let bar = Bounds { origin: box_.origin, size: size(box_.size.width, px(3.)) };
            pen.window.paint_quad(fill(bar, tint).corner_radii(px(1.5)));
        }
        let line = Bounds {
            origin: point(box_.left() + px(1.), floor_y + px(4.)),
            size: size(box_.size.width - px(2.), px(1.)),
        };
        if !zone.closed {
            pen.quad(line, c.edge);
        }
        if !over_racks(floor, look.view, frame, zone) {
            title(pen, floor, work, look, (index, zone), frame, c);
        }
        if look.cables {
            let runs = work.and_then(|w| w.runs.get(index)).map_or(&[][..], Vec::as_slice);
            lines(pen, box_, runs, zone.closed, c);
        }
        if zone.closed {
            silhouettes(pen, floor, zone, box_, c);
        } else if zone.racks.is_empty() {
            waits(pen, look, index, frame, c);
        }
        if !zone.closed {
            rows(pen, floor, zone, floor_y, c);
        }
    }
}

/// Whether the head of a room, which stays on the stage, lies on the room's racks there.
fn over_racks(floor: &Floor, view: Viewport, frame: Rect, zone: &Zone) -> bool {
    let tops = zone.racks.clone().filter_map(|i| floor.cabinet(i)).map(|c| c.y);
    let top = tops.reduce(f64::min).filter(|_| !zone.closed);
    let head = head_box(frame, f64::MAX);
    top.is_some_and(|y| view.to_screen(Point { x: 0., y }).y < head.y + head.height - 4.)
}

/// The heads that lie on racks, on a ground of their own.
pub(super) fn paint_heads(pen: &mut Pen, floor: &Floor, work: Option<&Work>, look: &Look, c: &Palette) {
    for (index, zone) in shown(floor, look) {
        let frame = frame(floor, work, look.view, look.cables, zone);
        if !over_racks(floor, look.view, frame, zone) || !area_of(pen, frame).intersects(&pen.bounds) {
            continue;
        }
        let head = area_of(pen, head_box(frame, pen.bounds.size.width.into()));
        // From the edge of the stage on, so that nothing shows above it.
        let top = head.top().min(pen.bounds.top() + px(4.)) - px(4.);
        let ground =
            Bounds { origin: point(head.left(), top), size: size(head.size.width, head.bottom() - top) };
        pen.quad(ground, c.page);
        pen.quad(Bounds { origin: ground.bottom_left(), size: size(head.size.width, px(1.)) }, c.edge);
        title(pen, floor, work, look, (index, zone), frame, c);
    }
}

/// The name of a room, what it holds, and its buttons.
fn title(
    pen: &mut Pen,
    floor: &Floor,
    work: Option<&Work>,
    look: &Look,
    (index, zone): (usize, &Zone),
    frame: Rect,
    c: &Palette,
) {
    let hovered = look.hover == Some(Hit::Area(index));
    // The head stays in view while the racks under it are.
    let head = head_box(frame, pen.bounds.size.width.into());
    let corner = pen.bounds.origin + point(px(head.x as f32).round(), px(head.y as f32).round());
    let (top, left) = (corner.y, corner.x + px(12.));
    let mut start = left;
    if !zone.racks.is_empty() {
        mark(pen, point(left + px(3.), top + px(19.)), zone.closed, if hovered { c.ink } else { c.muted });
        start += px(14.);
    }
    let end = corner.x + px(head.width as f32);
    let most = f32::from(end - start) - 10.;
    let buttons = tools(head).count() as f32 * TOOL_PX as f32;
    let beside = most - buttons;
    let name = areas::name(&floor.document, zone.place.as_ref());
    let ink = if zone.place.is_some() { c.ink } else { c.muted };
    // A long name is set a little smaller before it is cut short.
    let fits = name.chars().count() as f32 * 8.2 <= beside;
    let size = if fits { 13. } else { 11.5 };
    let words = Style { weight: FontWeight::SEMIBOLD, most: beside, ..style(size, ink) };
    pen.text(&name, point(start, top + px(19.)), words);
    let about = holds(floor, work, zone, most);
    let small = Style { mono: true, most, ..style(10., c.muted) };
    pen.text(&about, point(start, top + px(35.)), small);
    for (tool, at) in tools(head) {
        let hovered = look.hover == Some(Hit::Tool(index, tool));
        let on = tool == Tool::Alone && look.zone == Some(index);
        glyph(pen, tool.icon(), area_of(pen, at), hovered, on, c);
    }
}

/// One of the buttons in the head of a room.
fn glyph(pen: &mut Pen, icon: Icon, at: Bounds<Pixels>, hovered: bool, on: bool, c: &Palette) {
    if hovered || on {
        let ground = c.ink.opacity(if hovered { 0.1 } else { 0.06 });
        pen.window.paint_quad(fill(at, ground).corner_radii(px(4.)));
    }
    let ink = if hovered || on { c.ink } else { c.muted };
    let square = Bounds::centered_at(at.center(), size(px(14.), px(14.)));
    let path: SharedString = format!("signal/{}.svg", icon.slug()).into();
    // A picture that cannot be drawn is not worth failing a frame over.
    let _ = pen.window.paint_svg(square, path, None, TransformationMatrix::unit(), ink, pen.cx);
}

/// What a room without a rack says: how to fill it.
fn waits(pen: &mut Pen, look: &Look, index: usize, frame: Rect, c: &Palette) {
    let box_ = area_of(pen, add_box(frame));
    if box_.size.width < px(24.) {
        return;
    }
    let hovered = look.hover == Some(Hit::Tool(index, Tool::Add));
    let edge = if hovered { c.spark } else { c.muted.opacity(0.55) };
    let mut ground = fill(box_, c.page.opacity(0.6)).corner_radii(px(5.));
    ground = ground.border_widths(px(1.)).border_color(edge);
    ground.border_style = BorderStyle::Dashed;
    pen.window.paint_quad(ground);
    let ink = if hovered { c.ink } else { c.muted };
    let middle = box_.center();
    let mark = Bounds::centered_at(point(middle.x, middle.y - px(9.)), size(px(16.), px(16.)));
    let path = SharedString::new_static("signal/plus.svg");
    let _ = pen.window.paint_svg(mark, path, None, TransformationMatrix::unit(), ink, pen.cx);
    let most = f32::from(box_.size.width) - 8.;
    let words = Style { align: TextAlign::Center, weight: FontWeight::MEDIUM, most, ..style(12., ink) };
    pen.text("Add a rack", point(middle.x, middle.y + px(14.)), words);
    let below = point(middle.x, box_.bottom() + px(14.));
    let most = (frame.width - 16.) as f32;
    let words = Style { align: TextAlign::Center, most, ..style(10.5, c.muted) };
    pen.text("or drag one here", below, words);
}

/// The rows of a room under the racks: a line as long as each, with its name.
fn rows(pen: &mut Pen, floor: &Floor, zone: &Zone, floor_y: Pixels, c: &Palette) {
    for row in &zone.rows {
        let Some(place) = &row.place else { continue };
        let racks = row.racks.clone().filter_map(|i| floor.cabinet(i));
        let Some(all) = racks.reduce(|a, b| a.union(&b)) else { continue };
        let (left, right) =
            (pen.at(Point { x: all.x, y: 0. }).x, pen.at(Point { x: all.x + all.width, y: 0. }).x);
        let y = floor_y + px(FOOT_PX as f32 + 10.);
        let line = Bounds { origin: point(left, y), size: size(right - left, px(1.)) };
        pen.quad(line, c.muted.opacity(0.6));
        for x in [left, right - px(1.)] {
            pen.quad(
                Bounds { origin: point(x, y - px(4.)), size: size(px(1.), px(4.)) },
                c.muted.opacity(0.6),
            );
        }
        // In the middle of the part that shows.
        let (left, right) = (left.max(pen.bounds.left()), right.min(pen.bounds.right()));
        if right - left < px(24.) {
            continue;
        }
        let most = f32::from(right - left) - 12.;
        let ground = Some(c.page);
        let words = Style { align: TextAlign::Center, most, ground, ..style(10.5, c.muted) };
        let name = areas::name(&floor.document, Some(place));
        pen.text(&name, point((left + right) / 2., y), words);
    }
}

fn area_of(pen: &Pen, r: Rect) -> Bounds<Pixels> {
    let origin = pen.bounds.origin + point(px(r.x as f32).round(), px(r.y as f32).round());
    Bounds { origin, size: size(px(r.width as f32).round(), px(r.height as f32).round()) }
}

/// A triangle that points down while an area is open.
fn mark(pen: &mut Pen, at: gpui_kit::Point<Pixels>, closed: bool, colour: Hsla) {
    let mut shape = PathBuilder::fill();
    let corners = if closed { [(-2., -4.), (3., 0.), (-2., 4.)] } else { [(-4., -2.), (4., -2.), (0., 3.)] };
    let to = |(x, y): (f32, f32)| at + point(px(x), px(y));
    shape.move_to(to(corners[0]));
    shape.line_to(to(corners[1]));
    shape.line_to(to(corners[2]));
    if let Ok(shape) = shape.build() {
        pen.window.paint_path(shape, colour);
    }
}

/// Where the cables that leave go, just over the trays they leave in.
fn lines(pen: &mut Pen, box_: Bounds<Pixels>, runs: &[RunOut], closed: bool, c: &Palette) {
    // Of a room wider than the stage, the part that shows has the words.
    let left = box_.left().max(pen.bounds.left());
    let right = box_.right().min(pen.bounds.right()).max(left);
    let box_ = Bounds { origin: point(left, box_.top()), size: size(right - left, box_.size.height) };
    // Many racks of few rooms are told by the room.
    let mut rooms: Vec<RunOut> = Vec::new();
    if runs.len() > MOST_LINES {
        for run in runs {
            match rooms.iter_mut().find(|r| r.area == run.area) {
                Some(room) => {
                    room.count += run.count;
                    room.unmeasured += run.unmeasured;
                }
                None => rooms.push(RunOut { rack: run.area.clone(), ..run.clone() }),
            }
        }
    }
    let runs = if rooms.is_empty() { runs } else { &rooms };
    let top = box_.top() + px(NAME_PX as f32 + 5.);
    let most = f32::from(box_.size.width) - 24.;
    let (named, rest) = match runs.len() > MOST_LINES {
        true => (MOST_LINES - 1, runs.len() - MOST_LINES + 1),
        false => (runs.len(), 0),
    };
    let words = runs.iter().take(named).map(|r| (r.words((most / 5.6) as usize), r.right));
    let more = (rest > 0).then(|| (format!("and {rest} more"), false));
    for (i, (text, right)) in words.chain(more).enumerate() {
        let y = top + px(i as f32 * LINE_PX as f32);
        let right = right && !closed;
        let align = if right { TextAlign::Right } else { TextAlign::Left };
        let x = if right { box_.right() - px(12.) } else { box_.left() + px(12.) };
        pen.text(&text, point(x, y), Style { align, most, ..style(10.5, c.muted) });
    }
}

/// The racks of a closed area as small outlines, so it is plain what is in it.
fn silhouettes(pen: &mut Pen, floor: &Floor, zone: &Zone, box_: Bounds<Pixels>, c: &Palette) {
    let racks: Vec<_> = zone.racks.clone().filter_map(|i| floor.rack(i)).take(24).collect();
    let sizes: Vec<_> = racks.iter().map(|r| (nexmap_rack::layout::cabinet_size(r), lift(r))).collect();
    let wide: f64 = sizes.iter().map(|((w, _), _)| w + 90.).sum::<f64>() - 90.;
    let tall = sizes.iter().map(|((_, h), up)| h + up).fold(1., f64::max);
    let room = (f64::from(box_.size.width) - 44., f64::from(box_.size.height) * 0.4);
    if room.0 < 20. || wide <= 0. {
        return;
    }
    let k = (room.0 / wide).min(room.1 / tall).min(0.16);
    let foot = box_.bottom() - px(26.);
    let mut x = box_.center().x - px((wide * k / 2.) as f32);
    for ((w, h), up) in sizes {
        let (w_px, h_px) = (px((w * k) as f32), px((h * k) as f32));
        let area = Bounds { origin: point(x, foot - px((up * k) as f32) - h_px), size: size(w_px, h_px) };
        pen.quad(area, c.frame);
        pen.window.paint_quad(outline(area, c.frame_line, BorderStyle::Solid));
        x += w_px + px((90. * k) as f32);
    }
    let line =
        Bounds { origin: point(box_.left() + px(16.), foot), size: size(box_.size.width - px(32.), px(1.)) };
    pen.quad(line, c.frame_line);
}

/// The floor each area stands on, for a picture too small for names.
pub(super) fn paint_floors(pen: &mut Pen, floor: &Floor, c: &Palette) {
    let foot = |r: Rect| Rect { x: r.x - 20., width: r.width + 40., ..r };
    let whole = Rect { x: 0., y: 0., width: floor.row.width, height: floor.row.height };
    let areas = floor.row.areas.iter().map(|a| a.rect);
    let hangs = (0..floor.racks.len()).any(|i| floor.rack(i).is_some_and(on_wall));
    let floors: Vec<Rect> = if floor.row.areas.is_empty() { vec![whole] } else { areas.collect() };
    for place in floors.into_iter().filter(|_| hangs || !floor.row.areas.is_empty()) {
        let place = pen.rect(foot(place));
        let line =
            Bounds { origin: point(place.left(), place.bottom()), size: size(place.size.width, px(1.)) };
        pen.quad(line, c.frame_line);
    }
}

/// The walls behind the racks that hang, and how high up they are.
pub(super) fn paint_walls(pen: &mut Pen, floor: &Floor, look: &Look, shown: &[usize], c: &Palette) {
    let hangs = |i: usize| floor.rack(i).is_some_and(on_wall);
    let s = pen.view.scale;
    let bottom = floor.row.height;
    let mut from = 0;
    while from < shown.len() {
        let first = shown[from];
        let mut to = from + 1;
        if !hangs(first) {
            from = to;
            continue;
        }
        // Neighbours on the same wall share it.
        while to < shown.len()
            && shown[to] == shown[to - 1] + 1
            && hangs(shown[to])
            && floor.row.area_of(shown[to]) == floor.row.area_of(first)
        {
            to += 1;
        }
        let racks: Vec<Rect> = shown[from..to].iter().filter_map(|i| floor.cabinet(*i)).collect();
        // Brackets have feet of their own.
        let flat = |i: &&usize| floor.rack(**i).is_some_and(|r| bracket(r).is_none());
        let plated: Vec<Rect> =
            shown[from..to].iter().filter(flat).filter_map(|i| floor.cabinet(*i)).collect();
        from = to;
        let Some(all) = racks.iter().copied().reduce(|a, b| a.union(&b)) else { continue };
        let top = (all.y - 90.).max(-26.).min(all.y - 34.);
        let wall = Rect { x: all.x - WALL_MM, y: top, width: all.width + 2. * WALL_MM, height: bottom - top };
        let area = pen.crisp(wall);
        pen.quad(area, c.wall);
        for x in [area.left(), area.right() - px(1.)] {
            pen.quad(
                Bounds { origin: point(x, area.top()), size: size(px(1.), area.size.height) },
                c.wall_line,
            );
        }
        pen.quad(Bounds { origin: area.origin, size: size(area.size.width, px(1.)) }, c.wall_line);
        let skirting = pen.crisp(Rect { y: bottom - 70., height: 70., ..wall });
        pen.quad(skirting, c.wall_foot);
        pen.quad(Bounds { origin: skirting.origin, size: size(area.size.width, px(1.)) }, c.wall_line);
        for place in plated {
            // The plates it is screwed on by stick out above and below.
            for x in [place.x + place.width * 0.16, place.x + place.width * 0.84 - 60.] {
                for y in [place.y - 20., place.y + place.height - 4.] {
                    let plate = pen.crisp(Rect { x, y, width: 60., height: 24. });
                    pen.window.paint_quad(
                        fill(plate, c.post)
                            .corner_radii(px(1.))
                            .border_widths(px(1.))
                            .border_color(c.frame_line),
                    );
                    if s > 0.16 {
                        let near = if y < place.y { y + 9. } else { y + 15. };
                        let screw = pen.rect(Rect { x: x + 25., y: near - 5., width: 10., height: 10. });
                        pen.window.paint_quad(fill(screw, c.hole).corner_radii(px((5. * s) as f32)));
                    }
                }
            }
        }
    }
    // Not in a picture too small for words.
    for &index in shown.iter().filter(|_| look.names) {
        height(pen, floor, look, index, c);
    }
}

/// A measured line from the floor to the lowest edge of a rack that hangs.
fn height(pen: &mut Pen, floor: &Floor, look: &Look, index: usize, c: &Palette) {
    let (Some(rack), Some(place)) = (floor.rack(index).filter(|r| on_wall(r)), floor.cabinet(index)) else {
        return;
    };
    let x = place.x + place.width / 2.;
    let alone = look.only.is_some();
    let mut from = pen.at(Point { x, y: place.y + place.height + 24. });
    if alone {
        // Under the rack's name.
        from.y = pen.at(Point { x, y: place.y + place.height }).y + px(84.);
    }
    let floor_y = pen.at(Point { x, y: floor.row.height }).y;
    // Of a line that leaves the stage, the part that shows has the figure.
    let end = pen.bounds.bottom() - px(18.);
    let to = point(from.x, if alone { floor_y.min(end) } else { floor_y });
    let long = f32::from(to.y - from.y);
    if long < 30. {
        return;
    }
    let ink = if look.active == Some(index) || look.only.is_some() { c.ink.opacity(0.75) } else { c.muted };
    let line = Bounds { origin: point(from.x.round(), from.y), size: size(px(1.), px(long)) };
    pen.quad(line, ink.opacity(0.7));
    for (at, way) in [(from, 1.), (to, -1.)] {
        if way < 0. && to.y < floor_y {
            continue;
        }
        let mut arrow = PathBuilder::fill();
        arrow.move_to(at + point(px(0.5), px(0.)));
        arrow.line_to(at + point(px(-2.5), px(6. * way)));
        arrow.line_to(at + point(px(3.5), px(6. * way)));
        if let Ok(arrow) = arrow.build() {
            pen.window.paint_path(arrow, ink);
        }
    }
    let words = Style {
        mono: true,
        align: TextAlign::Center,
        ground: Some(c.wall),
        most: (place.width * pen.view.scale) as f32,
        ..style(10., ink)
    };
    pen.text(&millimetres(lift(rack)), point(from.x, from.y + px(long / 2.)), words);
}

/// A rack in the hand, and where it or an area would go.
pub(super) fn paint_drop(pen: &mut Pen, floor: &Floor, look: &Look, c: &Palette) {
    if let Some((_, x)) = look.drop {
        let (top, foot) = (pen.at(Point { x, y: -20. }), pen.at(Point { x, y: floor.row.height }));
        let line = Bounds { origin: point(top.x - px(1.5), top.y), size: size(px(3.), foot.y - top.y) };
        pen.window.paint_quad(fill(line, c.spark).corner_radii(px(1.5)));
    }
    for (place, name) in look.held.iter().rev() {
        let area = pen.crisp(*place);
        let ground = fill(area, c.spark.opacity(0.14)).corner_radii(px(3.));
        pen.window.paint_quad(ground.border_widths(px(1.5)).border_color(c.spark));
        let Some(name) = name else { continue };
        let words = Style {
            weight: FontWeight::SEMIBOLD,
            align: TextAlign::Center,
            ground: Some(c.page.opacity(0.92)),
            ..style(12., c.ink)
        };
        pen.text(name, area.center(), words);
    }
}

/// The posts of an open rack: nothing round them, and the wall or the room behind.
pub(super) fn paint_open(
    pen: &mut Pen,
    rack: &nexmap_model::Rack,
    place: Rect,
    active: bool,
    c: &Palette,
) -> bool {
    if !is_open(rack) {
        return false;
    }
    let line = if active { c.ink.opacity(0.7) } else { c.frame_line };
    let wide = nexmap_rack::layout::CHANNEL_MM;
    for y in [place.y + 8., place.y + place.height - 40.] {
        let bar =
            pen.crisp(Rect { x: place.x + wide - 14., y, width: place.width - 2. * wide + 28., height: 32. });
        pen.window
            .paint_quad(fill(bar, c.post).corner_radii(px(1.)).border_widths(px(1.)).border_color(line));
    }
    for x in [place.x + wide - 16., place.x + place.width - wide - 8.] {
        let post = pen.crisp(Rect { x, y: place.y, width: 24., height: place.height });
        pen.window.paint_quad(fill(post, c.post).border_widths(px(1.)).border_color(line));
    }
    if !on_wall(rack) {
        let foot = pen.crisp(Rect {
            x: place.x + 20.,
            y: place.y + place.height - 14.,
            width: place.width - 40.,
            height: 14.,
        });
        pen.window.paint_quad(fill(foot, c.frame).border_widths(px(1.)).border_color(line));
    }
    true
}
