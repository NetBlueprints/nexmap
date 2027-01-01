//! Draws a floor. Where everything goes was worked out before, by [`nexmap_ground::lay`], so a
//! frame of sliding only draws again what the window shows.

use std::collections::HashMap;

use gpui_kit::{component::ActiveTheme as _, *};
use nexmap_art::{Look, Seen};
use nexmap_engine::LengthUnit;
use nexmap_ground::{
    lay::{self, Drawn, Front, Laid, Words},
    plans,
    sheet::{Sheet, To},
    units,
};
use nexmap_model::{Id, Point as Place, RoomOutline, SpotKind, SpotThing};

use super::making::New;
use super::{
    stage::{Drag, On, around},
    view::{Floors, Tool},
};
use crate::{
    editor,
    editor::sprites::{Finish, Sprites},
    theme::{MONO, SANS, Signal},
    ui::on_one_line,
};

/// What was worked out for the last frame.
#[derive(Default)]
pub struct Kept {
    laid: Laid,
    /// How many times as large names are as at a desk.
    large: f64,
    /// The scale it was laid out for. Nothing when the design or the choice has changed.
    scale: Option<f64>,
    /// Whether it was known by then what is printed on the picture.
    inked: bool,
    /// Rooms say how large they are in it.
    unit: LengthUnit,
    index: HashMap<Id, usize>,
    wide: HashMap<Words, HashMap<String, f64>>,
}

impl Kept {
    pub fn stale(&mut self) {
        self.scale = None;
    }

    pub fn laid(&self) -> &Laid {
        &self.laid
    }

    pub fn place_of(&self, spot: &Id) -> Option<usize> {
        self.index.get(spot).copied()
    }
}

fn font_of(words: Words) -> (f32, Font) {
    let (size, weight) = match words {
        Words::Room => (12.5, FontWeight::SEMIBOLD),
        Words::Extent => (11., FontWeight::NORMAL),
        Words::Thing => (11., FontWeight::NORMAL),
        Words::Count => (11.5, FontWeight::MEDIUM),
    };
    let family = SharedString::new_static(if words == Words::Extent { MONO } else { SANS });
    (size, Font { weight, ..font(family) })
}

fn shape(text: &str, words: Words, colour: Hsla, window: &Window) -> ShapedLine {
    shape_large(text, words, 1., colour, window)
}

fn shape_large(text: &str, words: Words, large: f32, colour: Hsla, window: &Window) -> ShapedLine {
    let (size, font) = font_of(words);
    let size = size * large;
    let text = on_one_line(text.to_owned());
    let run = TextRun {
        len: text.len(),
        font,
        color: colour,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window.text_system().shape_line(text, px(size), &[run], None)
}

struct Pen<'w> {
    window: &'w mut Window,
    cx: &'w mut App,
    /// The corner of the sheet in the window.
    zero: Point<Pixels>,
    scale: f64,
    paper: Hsla,
    ink: Hsla,
    muted: Hsla,
    wall: Hsla,
    signal: Signal,
    /// For the names of what stands on the floor.
    large: f32,
}

impl Pen<'_> {
    fn at(&self, p: Place) -> Point<Pixels> {
        self.put(p.x * self.scale, p.y * self.scale)
    }

    /// From points of the sheet's own.
    fn put(&self, x: f64, y: f64) -> Point<Pixels> {
        self.zero + point(px(x as f32), px(y as f32))
    }

    fn area(&self, a: lay::Area) -> Bounds<Pixels> {
        Bounds { origin: self.put(a[0], a[1]), size: size(px(a[2] as f32), px(a[3] as f32)) }
    }

    fn write(&mut self, text: &str, at: Point<Pixels>, words: Words, colour: Hsla) -> Pixels {
        self.write_large(text, at, words, 1., colour)
    }

    fn write_large(
        &mut self,
        text: &str,
        at: Point<Pixels>,
        words: Words,
        large: f32,
        colour: Hsla,
    ) -> Pixels {
        let line = shape_large(text, words, large, colour, self.window);
        let wide = line.width;
        let high = px(words.height() as f32 * large);
        // A word that cannot be drawn is not worth failing a frame over.
        let _ = line.paint(at, high, TextAlign::Left, None, self.window, self.cx);
        wide
    }

    fn polygon(&mut self, corners: &[Point<Pixels>], colour: Hsla) {
        self.path(PathBuilder::fill(), corners, true, colour);
    }

    fn line(&mut self, corners: &[Point<Pixels>], closed: bool, wide: f32, colour: Hsla) {
        let round = PathStyle::Stroke(StrokeOptions {
            line_width: wide,
            line_join: LineJoin::Miter,
            line_cap: LineCap::Square,
            ..Default::default()
        });
        self.path(PathBuilder::stroke(px(wide)).with_style(round), corners, closed, colour);
    }

    fn dashes(&mut self, a: Point<Pixels>, b: Point<Pixels>, colour: Hsla) {
        self.path(PathBuilder::stroke(px(1.)).dash_array(&[px(4.), px(4.)]), &[a, b], false, colour);
    }

    fn path(&mut self, mut to: PathBuilder, corners: &[Point<Pixels>], closed: bool, colour: Hsla) {
        let Some((first, rest)) = corners.split_first() else { return };
        to.move_to(*first);
        rest.iter().for_each(|p| to.line_to(*p));
        if closed {
            to.close();
        }
        if let Ok(path) = to.build() {
            self.window.paint_path(path, colour);
        }
    }

    fn dot(&mut self, at: Point<Pixels>, side: f32, colour: Hsla) {
        let area = Bounds::centered_at(at, size(px(side), px(side)));
        self.window.paint_quad(fill(area, colour).corner_radii(px(side / 2.)));
    }

    /// Words on ground of their own, with their middle there.
    fn plate(&mut self, text: &str, middle: Point<Pixels>, words: Words, edge: Hsla) {
        self.plate_large(text, middle, words, 1., edge);
    }

    fn plate_large(&mut self, text: &str, middle: Point<Pixels>, words: Words, large: f32, edge: Hsla) {
        let line = shape_large(text, words, large, self.ink, self.window);
        let high = px(words.height() as f32 * large + 4.);
        let area = Bounds::centered_at(middle, size(line.width + px(12.), high));
        self.window.paint_quad(quad(area, px(4.), self.paper, px(1.), edge, BorderStyle::Solid));
        let at = area.origin + point(px(6.), px(2.));
        let _ = line.paint(at, high - px(4.), TextAlign::Left, None, self.window, self.cx);
    }
}

impl Floors {
    /// Works out where everything goes, if the size or the design has changed.
    pub(super) fn lay_out(&self, window: &Window, cx: &App) {
        let kept = &mut *self.kept.borrow_mut();
        let large = self.large();
        let ink = self.ink(cx);
        let unit = Self::unit(cx);
        let same = kept.scale == Some(self.eye.scale) && kept.large == large && kept.unit == unit;
        if same && kept.inked == ink.is_some() {
            return;
        }
        kept.unit = unit;
        (kept.scale, kept.large, kept.inked) = (Some(self.eye.scale), large, ink.is_some());
        let Some(sheet) = self.sheet() else {
            (kept.laid, kept.index) = (Laid::default(), HashMap::new());
            return;
        };
        if kept.wide.values().map(HashMap::len).sum::<usize>() > 20_000 {
            kept.wide.clear();
        }
        let known = std::cell::RefCell::new(std::mem::take(&mut kept.wide));
        let measure = |text: &str, words: Words| {
            if let Some(wide) = known.borrow().get(&words).and_then(|all| all.get(text)) {
                return *wide;
            }
            let wide = f32::from(shape(text, words, black(), window).width).into();
            known.borrow_mut().entry(words).or_default().insert(text.to_owned(), wide);
            wide
        };
        let extent = |room: &RoomOutline| self.extent(room, cx).unwrap_or_default();
        let chosen = self.chosen_ids();
        let lies = self.open_plan().and_then(|p| p.picture.as_ref());
        let is_printed = |area| ink.as_ref().zip(lies).is_some_and(|(ink, lies)| ink.is_on(lies, area));
        let view = lay::View {
            scale: self.eye.scale / large,
            chosen: &chosen,
            extent: &extent,
            measure: &measure,
            is_printed: &is_printed,
            paper: false,
        };
        kept.laid = lay::lay(&self.doc, &sheet, &self.crowd, &view).times(large);
        kept.index = sheet.spots.iter().enumerate().map(|(i, s)| (s.id.clone(), i)).collect();
        kept.wide = known.into_inner();
    }

    /// How many times as large names are: those who are shown a floor sit further away from it.
    fn large(&self) -> f64 {
        if !self.bare {
            return 1.;
        }
        let (wide, high) = (f64::from(self.size.0), f64::from(self.size.1));
        // In quarters, so that a window that is made larger does not work it all out each time.
        ((wide / 960.).min(high / 600.) * 4.).floor().clamp(4., 10.) / 4.
    }

    /// How large a room is, in words. Nothing without a scale.
    pub(super) fn extent(&self, room: &RoomOutline, cx: &App) -> Option<String> {
        let metres = self.open_plan()?.metres_per_unit.filter(|m| *m > 0.)?;
        Some(units::show_area(room.area() * metres * metres, Self::unit(cx)))
    }

    fn look(&self, what: &SpotThing) -> Option<Look> {
        if let Some(New::Device(_, device)) = self.hand.as_ref().and_then(|h| h.new.as_ref())
            && device.id == what.id
        {
            return Some(editor::look(device));
        }
        self.doc.devices.get(what.id.as_str()).filter(|_| what.kind == SpotKind::Device).map(editor::look)
    }

    pub(super) fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let theme = cx.theme();
        let dark = theme.is_dark();
        let (page, paper) = (theme.background, theme.popover);
        let (ink, muted, border) = (theme.foreground, theme.muted_foreground, theme.border);
        let signal = Signal::of(cx);
        let sprites = self.sprites.clone();
        let sprites = &mut *sprites.borrow_mut();
        sprites.begin(if dark { Finish::Dark } else { Finish::Light }, window, cx);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            window.paint_quad(fill(bounds, page));
            let Some(sheet) = self.sheet() else { return };
            let kept = self.kept.borrow();
            let zero = bounds.origin + point(px(self.eye.at.0 as f32), px(self.eye.at.1 as f32));
            let wall = paper.blend(ink.opacity(if dark { 0.62 } else { 0.74 }));
            let mut pen = Pen {
                window,
                cx,
                zero,
                scale: self.eye.scale,
                paper,
                ink,
                muted,
                wall,
                signal,
                large: kept.large as f32,
            };
            let pictured = self.ground(&sheet, bounds, border, &mut pen);
            self.rooms(&sheet, bounds, &mut pen);
            self.things(&sheet, &kept.laid, bounds, sprites, &mut pen);
            self.names(&sheet, &kept.laid, bounds, pictured, &mut pen);
            self.under_way(&sheet, sprites, &mut pen);
            self.ruler(bounds, &mut pen);
        });
    }

    /// The sheet itself with its picture, or with a line for each metre or every few feet. Returns
    /// whether there is a picture.
    fn ground(&self, sheet: &Sheet, bounds: Bounds<Pixels>, border: Hsla, pen: &mut Pen) -> bool {
        let plan = sheet.plan;
        let area = pen.area([0., 0., plan.width * pen.scale, plan.height * pen.scale]);
        pen.window.paint_quad(quad(area, px(2.), pen.paper, px(1.), border, BorderStyle::Solid));
        let inside = area.inset(px(1.));
        if self.paint_below(inside.intersect(&bounds), area.origin, pen.window, pen.cx) {
            // Where the edge is between two pixels, the picture may have covered it.
            let clear = gpui_kit::transparent_black();
            pen.window.paint_quad(quad(area, px(2.), clear, px(1.), border, BorderStyle::Solid));
            // It has lines enough.
            return true;
        }
        let Some(metres) = plan.metres_per_unit.filter(|m| *m > 0.) else { return false };
        let metre = pen.scale / metres;
        let feet = Self::unit(pen.cx) == LengthUnit::Feet;
        let steps =
            if feet { [1., 5., 10., 50., 100.].map(|n| n * 0.3048) } else { [1., 5., 10., 50., 100.] };
        let Some(step) = steps.into_iter().find(|n| n * metre >= if feet { 30. } else { 16. }) else {
            return false;
        };
        let seen = area.intersect(&bounds);
        let (faint, step) = (pen.ink.opacity(0.05), step * metre);
        let first =
            |from: Pixels, zero: Pixels| (f64::from(f32::from(from - zero)) / step).ceil().max(1.) as i64;
        let mut i = first(seen.left(), area.left());
        while area.left() + px((i as f64 * step) as f32) < seen.right() {
            let x = area.left() + px((i as f64 * step) as f32);
            pen.window.paint_quad(fill(
                Bounds { origin: point(x, seen.top()), size: size(px(1.), seen.size.height) },
                faint,
            ));
            i += 1;
        }
        let mut i = first(seen.top(), area.top());
        while area.top() + px((i as f64 * step) as f32) < seen.bottom() {
            let y = area.top() + px((i as f64 * step) as f32);
            pen.window.paint_quad(fill(
                Bounds { origin: point(seen.left(), y), size: size(seen.size.width, px(1.)) },
                faint,
            ));
            i += 1;
        }
        false
    }

    fn rooms(&self, sheet: &Sheet, bounds: Bounds<Pixels>, pen: &mut Pen) {
        let over = match (&self.hover, &self.hand) {
            (_, Some(hand)) => sheet.room_at(hand.at).map(|r| r.outline.id.clone()),
            (Some(On::Room(id)), _) if self.tool == Tool::Select => Some(id.clone()),
            _ => None,
        };
        // As thick as a wall is, while that can be seen and does not hide the room.
        let metres = sheet.plan.metres_per_unit.filter(|m| *m > 0.);
        let thick = metres.map_or(2., |m| 0.12 / m * pen.scale).clamp(1.5, 6.) as f32;
        let shown: Vec<_> = sheet
            .rooms
            .iter()
            .filter(|r| {
                let b = r.bounds;
                let s = pen.scale;
                self.bent(&r.outline.id).is_some()
                    || pen
                        .area([b.x * s, b.y * s, b.width * s, b.height * s])
                        .dilate(px(8.))
                        .intersects(&bounds)
            })
            .collect();
        let corners = |pen: &Pen, room: &RoomOutline| -> Vec<Point<Pixels>> {
            let own = self.bent(&room.id).map_or(room.corners.as_slice(), |(corners, _)| corners);
            own.iter().map(|p| pen.at(*p)).collect()
        };
        for room in &shown {
            let id = &room.outline.id;
            let colour = if self.room.as_ref() == Some(id) || over.as_ref() == Some(id) {
                pen.signal.spark.opacity(0.1)
            } else {
                pen.ink.opacity(0.035)
            };
            let own = corners(pen, room.outline);
            pen.polygon(&own, colour);
        }
        for room in &shown {
            let own = corners(pen, room.outline);
            pen.line(&own, true, thick, pen.wall);
        }
        let Some(room) = shown.iter().find(|r| self.room.as_ref() == Some(&r.outline.id)) else { return };
        let wrong = self.bent(&room.outline.id).is_some_and(|(_, wrong)| wrong);
        let colour = if wrong { pen.signal.bad } else { pen.signal.spark };
        let own = corners(pen, room.outline);
        pen.line(&own, true, thick.max(2.), colour);
        let places: Vec<Place> =
            self.bent(&room.outline.id).map_or(room.outline.corners.as_slice(), |(c, _)| c).to_vec();
        for (i, p) in places.iter().enumerate() {
            self.wall_length(*p, places[(i + 1) % places.len()], pen);
        }
        for at in own {
            let area = Bounds::centered_at(at, size(px(9.), px(9.)));
            pen.window.paint_quad(quad(area, px(2.), pen.paper, px(2.), colour, BorderStyle::Solid));
        }
    }

    /// How long a wall is, on it, where it is long enough to hold that.
    fn wall_length(&self, a: Place, b: Place, pen: &mut Pen) {
        let Some(text) = self.length(a, b, pen.cx) else { return };
        let long = (a.x - b.x).hypot(a.y - b.y) * pen.scale;
        let wide = f64::from(f32::from(shape(&text, Words::Extent, pen.ink, pen.window).width));
        // Along the wall there has to be room for its words, whichever way it goes.
        if long < wide.max(20.) + 34. {
            return;
        }
        let middle = pen.at(Place { x: f64::midpoint(a.x, b.x), y: f64::midpoint(a.y, b.y) });
        pen.plate(&text, middle, Words::Extent, pen.signal.spark.opacity(0.6));
    }

    /// How far what is chosen has been dragged, on the screen.
    fn dragged(&self) -> Option<(f64, f64)> {
        match &self.drag {
            Some(Drag::Moving { by, .. }) => Some((by.x * self.eye.scale, by.y * self.eye.scale)),
            _ => None,
        }
    }

    fn things(
        &self,
        sheet: &Sheet,
        laid: &Laid,
        bounds: Bounds<Pixels>,
        sprites: &mut Sprites,
        pen: &mut Pen,
    ) {
        let dragged = self.dragged();
        let hover = if let Some(On::Spot(id)) = &self.hover { Some(id) } else { None };
        let mut last = Vec::new();
        let near = bounds.dilate(px(60.));
        for (i, (spot, drawn)) in sheet.spots.iter().zip(&laid.things).enumerate() {
            if *drawn == Drawn::Counted {
                continue;
            }
            let chosen = self.picked.contains(&spot.id);
            let mut at = pen.at(spot.at());
            if let Some((x, y)) = dragged.filter(|_| chosen) {
                at += point(px(x as f32), px(y as f32));
            }
            if !near.contains(&at) {
                continue;
            }
            if chosen {
                last.push((i, at));
            } else {
                self.thing(&spot.what, spot.turn, *drawn, at, (false, hover == Some(&spot.id)), sprites, pen);
            }
        }
        for (i, at) in last {
            let spot = sheet.spots[i];
            self.thing(&spot.what, spot.turn, laid.things[i], at, (true, false), sprites, pen);
        }
        let on = self.walk.as_ref().and_then(|walk| walk.on.as_ref());
        if let Some(i) = on.and_then(|id| sheet.spots.iter().position(|s| s.id == *id)) {
            let half = match laid.things[i] {
                Drawn::Counted | Drawn::Dot => 10.,
                Drawn::Rack(wide, deep) => wide.hypot(deep) / 2. + 4.,
                Drawn::Picture(side) => side / 2. + 5.,
            };
            let side = px(2. * half as f32);
            let ring = Bounds::centered_at(pen.at(sheet.spots[i].at()), size(side, side));
            let clear = Hsla::transparent_black();
            pen.window.paint_quad(quad(ring, px(8.), clear, px(1.5), pen.ink, BorderStyle::Dashed));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn thing(
        &self,
        what: &SpotThing,
        turn: Option<f64>,
        drawn: Drawn,
        at: Point<Pixels>,
        (chosen, hover): (bool, bool),
        sprites: &mut Sprites,
        pen: &mut Pen,
    ) {
        let mark = if chosen { Some(pen.signal.spark) } else { hover.then_some(pen.muted) };
        match drawn {
            Drawn::Counted => {}
            Drawn::Dot => {
                let device = self.doc.devices.get(what.id.as_str()).filter(|_| what.kind == SpotKind::Device);
                if let Some((device, turn)) = device.zip(turn)
                    && let Some(front) = lay::front_of(device, turn, drawn)
                {
                    Self::front(Some(front), turn, lay::DOT, at, chosen, pen);
                }
                if let Some(colour) = mark {
                    pen.dot(at, 17., colour.opacity(0.3));
                }
                let ink = if chosen { pen.signal.spark } else { pen.paper.blend(pen.ink.opacity(0.6)) };
                pen.dot(at, 9., pen.paper);
                pen.dot(at, 7., ink);
            }
            Drawn::Rack(wide, deep) => {
                let front = turn.unwrap_or(0.);
                let (fx, fy) = lay::way(front);
                // To the side of the front, and the front itself.
                let corner = |a: f64, b: f64| {
                    let (a, b) = (a * wide / 2., b * deep / 2.);
                    at + point(px((a * fy + b * fx) as f32), px((-a * fx + b * fy) as f32))
                };
                let body = [corner(-1., -1.), corner(1., -1.), corner(1., 1.), corner(-1., 1.)];
                let edge = mark.unwrap_or(pen.wall);
                pen.polygon(&body, pen.paper.blend(pen.ink.opacity(0.1)));
                pen.line(&body, true, if chosen { 2. } else { 1. }, edge);
                if wide.min(deep) >= 18. {
                    for side in [-0.72, 0.72] {
                        pen.line(&[corner(side, -0.86), corner(side, 0.8)], false, 1., pen.ink.opacity(0.22));
                    }
                }
                // Nobody has said where the front is of one that was never turned.
                let front = if turn.is_some() || chosen { edge } else { pen.wall };
                let thick = (wide.min(deep) * 0.12).clamp(2.5, 6.) as f32;
                pen.line(&[corner(-0.94, 0.96), corner(0.94, 0.96)], false, thick, front);
            }
            Drawn::Picture(side) => {
                let device = self.doc.devices.get(what.id.as_str());
                let front = device.zip(turn).and_then(|(d, turn)| lay::front(d, turn, side));
                if let Some(turn) = turn {
                    Self::front(front, turn, side, at, chosen, pen);
                }
                // What looks somewhere is seen from there, so that its picture says the same.
                let from =
                    front.and(turn).map(lay::way).map_or_else(Seen::default, |(x, y)| Seen::looking(x, y));
                let side = px(side as f32);
                let area = Bounds::centered_at(at, size(side, side));
                if let Some(colour) = mark {
                    let round = area.dilate(px(3.));
                    pen.window.paint_quad(quad(
                        round,
                        px(6.),
                        colour.opacity(0.1),
                        px(1.5),
                        colour,
                        BorderStyle::Solid,
                    ));
                }
                let look = self.look(what);
                match look.and_then(|look| sprites.seen(look, from, side.into(), pen.window, pen.cx)) {
                    Some(image) => {
                        let _ = pen.window.paint_image(area, area, Corners::default(), image, 0, false);
                    }
                    None => pen.dot(at, 9., pen.muted),
                }
            }
        }
    }

    /// Which way a front looks: before a camera, along the face of a screen, and of anything
    /// else only while it is chosen.
    fn front(front: Option<Front>, turn: f64, side: f64, at: Point<Pixels>, chosen: bool, pen: &mut Pen) {
        let (x, y) = lay::way(turn);
        let to = |ahead: f64, aside: f64| {
            at + point(px((x * ahead + y * aside) as f32), px((y * ahead - x * aside) as f32))
        };
        let spark = pen.signal.spark;
        match front {
            Some(Front::Cone { eye, far }) => {
                let eye = point(px(eye.0 as f32), px(eye.1 as f32));
                let cone: Vec<_> = std::iter::once(at + eye)
                    .chain((-4..=4).map(|i| {
                        let (aside, ahead) = (f64::from(i) * (lay::OPENS / 4.).to_radians()).sin_cos();
                        to(ahead * far, aside * far) + eye
                    }))
                    .collect();
                pen.polygon(&cone, spark.opacity(if chosen { 0.3 } else { 0.18 }));
            }
            Some(Front::Face { ahead, aside }) => {
                let colour = if chosen { spark } else { pen.wall };
                pen.line(&[to(ahead, -aside), to(ahead, aside)], false, 3., colour);
            }
            None if chosen => {
                let near = side * 0.5 + 6.;
                pen.polygon(&[to(near + 7., 0.), to(near, -5.), to(near, 5.)], spark);
            }
            None => {}
        }
    }

    /// Over a picture each name has ground of its own, so that no line runs through it.
    fn names(&self, sheet: &Sheet, laid: &Laid, bounds: Bounds<Pixels>, pictured: bool, pen: &mut Pen) {
        for name in &laid.rooms {
            let area = pen.area(name.area);
            // A name that is under way with its walls would stand anywhere.
            let bent = sheet.rooms.get(name.of).is_some_and(|r| self.bent(&r.outline.id).is_some());
            if bent || !area.intersects(&bounds) {
                continue;
            }
            if pictured {
                let ground = pen.paper;
                pen.window.paint_quad(fill(area.dilate(px(3.)), ground).corner_radii(px(3.)));
            }
            let (mut wide, large) = (px(0.), pen.large);
            for (n, line) in name.text.lines().enumerate() {
                let at = area.origin + point(px(0.), px(lay::LINE as f32 * large * n as f32));
                wide = wide.max(pen.write_large(line, at, Words::Room, large, pen.ink.opacity(0.88)));
            }
            if !name.after.is_empty() {
                let at = area.origin + point(wide + px(7. * large), px(large));
                pen.write_large(&name.after, at, Words::Extent, large, pen.muted);
            }
        }
        for group in &laid.groups {
            let area = pen.area(group.area);
            if area.intersects(&bounds) {
                pen.plate_large(&group.text, area.center(), Words::Count, pen.large, pen.muted.opacity(0.5));
            }
        }
        let dragged = self.dragged();
        for name in &laid.names {
            let chosen = sheet.spots.get(name.of).is_some_and(|s| self.picked.contains(&s.id));
            let mut area = pen.area(name.area);
            if let Some((x, y)) = dragged.filter(|_| chosen) {
                area.origin += point(px(x as f32), px(y as f32));
            }
            if !area.intersects(&bounds) {
                continue;
            }
            if let Some((a, b)) = name.line {
                let moved = area.origin - pen.area(name.area).origin;
                let line = [pen.put(a.x, a.y) + moved, pen.put(b.x, b.y) + moved];
                if pictured {
                    pen.line(&line, false, 3., pen.paper.opacity(0.8));
                }
                pen.line(&line, false, 1., pen.ink.opacity(0.5));
            }
            if pictured || name.over || (chosen && dragged.is_some()) {
                pen.window.paint_quad(fill(area.dilate(px(2.)), pen.paper).corner_radii(px(3.)));
            }
            let colour = if chosen { pen.ink } else { pen.ink.opacity(0.78) };
            pen.write_large(&name.text, area.origin, Words::Thing, pen.large, colour);
        }
    }

    /// What is being drawn, measured or carried.
    fn under_way(&self, sheet: &Sheet, sprites: &mut Sprites, pen: &mut Pen) {
        let spark = pen.signal.spark;
        if let Some(corners) = self.naming.as_ref().and_then(|n| n.corners()) {
            let own: Vec<_> = corners.iter().map(|p| pen.at(*p)).collect();
            pen.polygon(&own, spark.opacity(0.1));
            pen.line(&own, true, 2., spark);
            return;
        }
        let bends = matches!(self.drag, Some(Drag::Bending { .. } | Drag::Box { .. }));
        if let Some(snapped) = self.snapped.as_ref().filter(|_| self.tool == Tool::Room || bends) {
            let at = pen.at(snapped.at);
            for to in &snapped.to {
                match to {
                    To::Square(from) => pen.dashes(pen.at(*from), at, spark.opacity(0.7)),
                    To::Wall(a, b) => {
                        let line = [pen.at(*a), pen.at(*b)];
                        pen.line(&line, false, 2., spark.opacity(0.5));
                    }
                    To::Corner | To::First => {
                        let ring = Bounds::centered_at(at, size(px(18.), px(18.)));
                        pen.window.paint_quad(outline(ring, spark, BorderStyle::Solid).corner_radii(px(9.)));
                    }
                }
            }
        }
        match &self.drag {
            Some(Drag::Box { from, to }) => {
                let b = around(*from, *to);
                let own = [
                    Place { x: b.x, y: b.y },
                    Place { x: b.x + b.width, y: b.y },
                    Place { x: b.x + b.width, y: b.y + b.height },
                    Place { x: b.x, y: b.y + b.height },
                ];
                let line = own.map(|p| pen.at(p));
                pen.polygon(&line, spark.opacity(0.1));
                pen.line(&line, true, 2., spark);
                self.wall_length(own[0], own[1], pen);
                self.wall_length(own[1], own[2], pen);
            }
            Some(Drag::Within { from, to }) => {
                let b = around(*from, *to);
                let s = pen.scale;
                let area = pen.area([b.x * s, b.y * s, b.width * s, b.height * s]);
                pen.window.paint_quad(quad(
                    area,
                    px(0.),
                    spark.opacity(0.08),
                    px(1.),
                    spark,
                    BorderStyle::Dashed,
                ));
            }
            _ => {}
        }
        if !self.draft.is_empty() && self.tool == Tool::Room {
            let corners = self.draft.corners();
            let mut own: Vec<_> = corners.iter().map(|p| pen.at(*p)).collect();
            if own.len() > 1 {
                pen.line(&own, false, 2., spark);
            }
            for wall in corners.windows(2) {
                self.wall_length(wall[0], wall[1], pen);
            }
            if let (Some(snapped), Some(last)) = (&self.snapped, corners.last()) {
                let to = pen.at(snapped.at);
                pen.line(&[pen.at(*last), to], false, 1.5, spark.opacity(0.8));
                self.wall_length(*last, snapped.at, pen);
                own.push(to);
            }
            if own.len() > 2 {
                pen.polygon(&own, spark.opacity(0.07));
            }
            for (i, at) in corners.iter().map(|p| pen.at(*p)).collect::<Vec<_>>().into_iter().enumerate() {
                let side = if i == 0 { 11. } else { 8. };
                pen.dot(at, side, spark);
                pen.dot(at, side - 4., pen.paper);
            }
        }
        if self.tool == Tool::LineUp {
            self.lined_up(pen);
        } else if let Some(first) = self.measured.first() {
            let end = self.measured.get(1).copied().or_else(|| Some(self.place_at(self.pointer?)));
            if let Some(end) = end {
                let (a, b) = (pen.at(*first), pen.at(end));
                pen.line(&[a, b], false, 2., spark);
                if let Some(text) = self.length(*first, end, pen.cx) {
                    let middle = point((a.x + b.x) / 2., (a.y + b.y) / 2. - px(16.));
                    pen.plate(&text, middle, Words::Count, spark);
                }
                self.set_point(b, self.measured.len() > 1, pen);
            }
            self.set_point(pen.at(*first), true, pen);
        }
        if let Some(at) = self.cross_seen().filter(|_| self.tool != Tool::Select) {
            let at = pen.at(at);
            // On paper of its own, so that it is seen over any picture.
            for (wide, colour) in [(5., pen.paper.opacity(0.9)), (1.5, pen.ink)] {
                for (x, y) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
                    let part = |n: f32| at + point(px(x * n), px(y * n));
                    pen.line(&[part(5.), part(17.)], false, wide, colour);
                }
            }
        }
        if let Some(hand) = &self.hand {
            let drawn = match self.footprint(sheet.plan, &hand.what) {
                Some((wide, deep)) if wide.min(deep) * pen.scale >= 9. => {
                    Drawn::Rack(wide * pen.scale, deep * pen.scale)
                }
                None if hand.what.kind == SpotKind::Rack => Drawn::Rack(24., 36.),
                Some(_) => Drawn::Dot,
                None => Drawn::Picture(lay::picture(sheet.plan, pen.scale)),
            };
            let at = pen.at(hand.at);
            self.thing(&hand.what, None, drawn, at, (true, false), sprites, pen);
            // The pointer says it already.
            if self.pointer.is_none() {
                let name = self.held_name();
                let below = px(drawn.size().1 as f32 / 2. + 16.);
                pen.plate(&name, at + point(px(0.), below), Words::Thing, spark);
            }
        }
    }

    /// Corners of the picture, each with an arrow to where it belongs.
    fn lined_up(&self, pen: &mut Pen) {
        let spark = pen.signal.spark;
        for pair in self.measured.chunks(2) {
            let from = pen.at(pair[0]);
            let end = pair.get(1).copied().or_else(|| Some(self.near_room(self.place_at(self.pointer?))));
            if let Some(end) = end {
                let to = pen.at(end);
                pen.line(&[from, to], false, 2., spark);
                let ring = Bounds::centered_at(to, size(px(14.), px(14.)));
                pen.window.paint_quad(outline(ring, spark, BorderStyle::Solid).corner_radii(px(7.)));
            }
            self.set_point(from, true, pen);
        }
    }

    /// A point that is set can be taken hold of, and looks like it.
    fn set_point(&self, at: Point<Pixels>, is_set: bool, pen: &mut Pen) {
        let spark = pen.signal.spark;
        pen.dot(at, if is_set { 12. } else { 8. }, spark);
        if is_set {
            pen.dot(at, 6., pen.paper);
        }
    }

    /// How long something is on the screen, at the lower left.
    fn ruler(&self, bounds: Bounds<Pixels>, pen: &mut Pen) {
        let Some(metres) = self.open_plan().and_then(plans::metre).filter(|_| self.size.0 > 420.) else {
            return;
        };
        const STEPS: [f64; 13] = [0.1, 0.2, 0.5, 1., 2., 5., 10., 20., 50., 100., 200., 500., 1000.];
        let long = |n: f64| n * metres * pen.scale;
        // Whole feet for whoever reads feet.
        let feet = Self::unit(pen.cx) == LengthUnit::Feet;
        let mut steps = STEPS.into_iter().map(|n| if feet { n * 0.3048 } else { n });
        let Some(step) = steps.find(|n| long(*n) >= 56. && (!feet || *n > 0.3)) else { return };
        let from = point(bounds.left() + px(18.), bounds.bottom() - px(20.));
        let to = from + point(px(long(step) as f32), px(0.));
        let up = point(px(0.), px(5.));
        pen.line(&[from - up, from, to, to - up], false, 1.5, pen.ink.opacity(0.6));
        let text = units::show(step, Self::unit(pen.cx));
        pen.write(&text, from - point(px(-4.), px(17.)), Words::Extent, pen.ink.opacity(0.7));
    }
}
