//! Draws a sheet, in either direction. Cost follows what the window shows.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

use gpui_kit::{
    App, BorderStyle, Bounds, ContentMask, Corners, Edges, Font, FontWeight, Hsla, PathBuilder, Pixels,
    Point, SharedString, TextAlign, TextRun, TransformationMatrix, Window, component::ActiveTheme as _, fill,
    font, outline, point, px, quad, size,
};

use nexmap_running::plan::{Arranged, Ask, Design, Is, Part, Spot, Standing, Thing, heading, kind_name};

use super::{
    own::Pictures,
    places::{NAMED, PEOPLE, Places},
};
use crate::{
    assets::service_paths,
    editor::sprites::{Finish, Sprites},
    theme::{MONO, SANS, Signal},
    ui::on_one_line,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    pub scale: f32,
    pub at: (f32, f32),
}

impl Eye {
    pub fn back(&self, p: (f32, f32)) -> (f32, f32) {
        ((p.0 - self.at.0) / self.scale, (p.1 - self.at.1) / self.scale)
    }
}

/// What the chosen thing cannot do without, and what hangs on it.
#[derive(Clone, Debug, Default)]
pub struct Ties {
    pub down: HashSet<usize>,
    pub up: HashSet<usize>,
}

pub struct Scene<'a> {
    pub design: &'a Design,
    pub places: &'a Places,
    pub direction: Arranged,
    pub eye: Eye,
    /// The one that is looked at, and any others that are chosen with it.
    pub chosen: Option<usize>,
    pub also: &'a [usize],
    pub hover: Option<usize>,
    pub ties: Option<&'a Ties>,
    pub ask: Option<&'a Ask>,
    /// What a search found.
    pub found: &'a HashSet<usize>,
    /// Where something is about to be put.
    pub drop: Option<Drop>,
    /// A join on its way, in places on the sheet.
    pub joining: Option<[(f32, f32); 2]>,
}

/// Where something that is dragged would go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drop {
    /// On or in this.
    On(usize),
    /// In front of this.
    Before(usize),
}

/// How long a word is, and how it was cut to fit.
type Cut = HashMap<(SharedString, u32, u32, bool, bool), (SharedString, f32)>;

#[derive(Default)]
pub struct Kept {
    cut: Cut,
    svgs: HashMap<(&'static str, &'static str), [SharedString; 2]>,
    /// What the last frame has shown and where, from the corner of the drawing.
    #[cfg(test)]
    pub drawn: Vec<(usize, [f32; 4])>,
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    On,
    Later(f32),
    Off,
    Broken,
}

struct Pen<'a, 'w> {
    window: &'w mut Window,
    cx: &'w mut App,
    kept: &'a mut Kept,
    pictures: &'a mut Pictures,
    origin: Point<Pixels>,
    eye: Eye,
    page: Hsla,
    ink: Hsla,
    muted: Hsla,
    border: Hsla,
    strong: Hsla,
    signal: Signal,
}

/// Words: how large, how heavy, and where they end.
#[derive(Clone, Copy)]
struct Words {
    size: f32,
    weight: FontWeight,
    mono: bool,
    colour: Hsla,
    /// The room there is, on the sheet.
    room: f32,
    right: bool,
}

impl Pen<'_, '_> {
    fn at(&self, x: f32, y: f32) -> Point<Pixels> {
        self.origin + point(px(x * self.eye.scale + self.eye.at.0), px(y * self.eye.scale + self.eye.at.1))
    }

    fn area(&self, [x, y, w, h]: [f32; 4]) -> Bounds<Pixels> {
        Bounds { origin: self.at(x, y), size: size(px(w * self.eye.scale), px(h * self.eye.scale)) }
    }

    /// Writes with the middle of the line at `y`, and says how wide it came out, on the sheet.
    fn words(&mut self, text: &SharedString, x: f32, y: f32, words: Words) -> f32 {
        // In steps too small to see, so that words are not shaped anew in every frame of a zoom.
        let shown = (words.size * self.eye.scale * 4.).round() / 4.;
        if shown < 3.2 || words.room <= 4. || words.colour.a < 0.02 {
            return 0.;
        }
        let room = (words.room * self.eye.scale).round();
        let run = |text: &SharedString| TextRun {
            len: text.len(),
            font: Font {
                weight: words.weight,
                ..font(SharedString::new_static(if words.mono { MONO } else { SANS }))
            },
            color: words.colour,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let heavy = words.weight.0 > 450.;
        let key = (text.clone(), shown.to_bits(), room.to_bits(), words.mono, heavy);
        let shape = |window: &Window, text: SharedString| {
            let text = on_one_line(text);
            window.text_system().shape_line(text.clone(), px(shown), &[run(&text)], None)
        };
        let text = match self.kept.cut.get(&key) {
            Some((text, _)) => text.clone(),
            None => {
                let mut fit = text.clone();
                let mut wide = f32::from(shape(self.window, fit.clone()).width);
                let mut left = text.chars().count();
                while wide > room && left > 1 {
                    left = ((left as f32 * room / wide) as usize).min(left - 1);
                    let cut: String = text.chars().take(left).collect();
                    fit = format!("{}…", cut.trim_end()).into();
                    wide = f32::from(shape(self.window, fit.clone()).width);
                }
                self.kept.cut.insert(key, (fit.clone(), wide));
                fit
            }
        };
        let line = shape(self.window, text);
        let wide = f32::from(line.width) / self.eye.scale;
        let high = px(shown * 1.3);
        let at = self.at(if words.right { x - wide } else { x }, y) - point(px(0.), high / 2.);
        // A word that cannot be drawn is not worth failing a frame over.
        let _ = line.paint(at, high, TextAlign::Left, None, self.window, self.cx);
        wide
    }

    fn symbol(
        &mut self,
        slug: &'static str,
        group: &'static str,
        area: Bounds<Pixels>,
        ink: Hsla,
        node: Hsla,
    ) {
        let paths = self.kept.svgs.entry((slug, group)).or_insert_with(|| service_paths(slug, group)).clone();
        let whole = |p: Pixels| {
            let scale = self.window.scale_factor();
            px((f32::from(p) * scale).round() / scale)
        };
        let area = Bounds { origin: point(whole(area.origin.x), whole(area.origin.y)), size: area.size };
        for (path, colour) in paths.into_iter().zip([ink, node]) {
            let _ = self.window.paint_svg(area, path, None, TransformationMatrix::unit(), colour, self.cx);
        }
    }

    /// The picture of a service: the one it was given, or our symbol.
    fn picture(&mut self, own: &Thing, area: Bounds<Pixels>, ink: Hsla, node: Hsla, off: bool) {
        let side = f32::from(area.size.width);
        match own.picture.as_ref().and_then(|p| self.pictures.get(p, side, self.window, self.cx)) {
            Some(picture) => picture.paint(area, ink.a.min(1.), node, off, self.window, self.cx),
            None => self.symbol(own.slug, own.group, area, ink, node),
        }
    }

    /// Notes down what is shown where, for tests.
    #[cfg_attr(not(test), allow(unused_variables, clippy::unused_self))]
    fn drew(&mut self, thing: usize, area: Bounds<Pixels>) {
        #[cfg(test)]
        {
            let at = area.origin - self.origin;
            let (x, y) = (at.x.into(), at.y.into());
            self.kept.drawn.push((thing, [x, y, area.size.width.into(), area.size.height.into()]));
        }
    }

    fn icon(&mut self, icon: nexmap_art::Icon, area: Bounds<Pixels>, ink: Hsla) {
        let path = format!("signal/{}.svg", icon.slug()).into();
        let _ = self.window.paint_svg(area, path, None, TransformationMatrix::unit(), ink, self.cx);
    }

    fn line(&mut self, points: &[(f32, f32)], wide: f32, colour: Hsla) {
        let mut path = PathBuilder::stroke(px(wide));
        for (i, (x, y)) in points.iter().enumerate() {
            let at = self.at(*x, *y);
            if i == 0 { path.move_to(at) } else { path.line_to(at) }
        }
        if let Ok(path) = path.build() {
            self.window.paint_path(path, colour);
        }
    }

    fn dot(&mut self, x: f32, y: f32, r: f32, colour: Hsla) {
        let at = self.at(x, y);
        let area = Bounds { origin: at - point(px(r), px(r)), size: size(px(r * 2.), px(r * 2.)) };
        self.window.paint_quad(fill(area, colour).corner_radii(px(r)));
    }
}

impl Scene<'_> {
    fn state(&self, thing: usize) -> State {
        let Some(ask) = self.ask else {
            let is_off = self.design.is_off(thing) && !self.design.is_planned(thing);
            return if is_off { State::Off } else { State::On };
        };
        match ask.fate(self.design, thing) {
            Standing::Asked => State::Broken,
            Standing::Before => State::Off,
            Standing::Stops(end) if end <= ask.minute => State::Off,
            Standing::Stops(end) => State::Later(end),
            Standing::Planned | Standing::GoesOn => State::On,
        }
    }

    /// What is to say of something that goes on all the same, in a word or two.
    fn note(&self, thing: usize) -> Option<&'static str> {
        let ask = self.ask.filter(|a| a.fate(self.design, thing) == Standing::GoesOn)?;
        if ask.is_open(thing) {
            Some("not known")
        } else if ask.cut.contains(&thing) {
            Some("cut off")
        } else if ask.offline.contains(&thing) {
            Some("no internet")
        } else if ask.away.contains(&thing) {
            Some("out of reach")
        } else if ask.moved.iter().any(|m| m.0 == thing) {
            Some("moves")
        } else {
            None
        }
    }

    /// How far a thing stands out: all of them, unless one is chosen.
    fn shows(&self, thing: usize) -> f32 {
        match (self.chosen, self.ties) {
            (Some(chosen), Some(ties)) if self.ask.is_none() => {
                let near = thing == chosen || self.also.contains(&thing);
                if near || ties.down.contains(&thing) || ties.up.contains(&thing) { 1. } else { 0.3 }
            }
            _ if !self.found.is_empty() && self.ask.is_none() && !self.found.contains(&thing) => 0.3,
            _ => 1.,
        }
    }
}

pub fn paint(
    scene: &Scene,
    kept: &Rc<RefCell<Kept>>,
    (sprites, pictures): (&Rc<RefCell<Sprites>>, &Rc<RefCell<Pictures>>),
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let theme = cx.theme();
    let (page, ink, muted, border, dark) =
        (theme.background, theme.foreground, theme.muted_foreground, theme.border, theme.is_dark());
    let signal = Signal::of(cx);
    let finish = if dark { Finish::Dark } else { Finish::Light };
    let sprites = &mut *sprites.borrow_mut();
    sprites.begin(finish, window, cx);
    let pictures = &mut *pictures.borrow_mut();
    let kept = &mut *kept.borrow_mut();
    #[cfg(test)]
    kept.drawn.clear();
    if kept.cut.len() > 6000 {
        kept.cut.clear();
    }
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        grid(scene.eye, bounds, muted.opacity(0.22), window);
        let mut pen = Pen {
            window,
            cx,
            kept,
            pictures,
            origin: bounds.origin,
            eye: scene.eye,
            page,
            ink,
            muted,
            border,
            strong: ink.opacity(if dark { 0.3 } else { 0.42 }),
            signal,
        };
        // One screen's worth, and what is only just outside.
        let seen = |at: [f32; 4]| {
            let area = pen.area(at);
            area.intersects(&bounds.dilate(px(8.)))
        };
        let spots: Vec<Spot> = scene.places.spots().iter().filter(|s| seen(s.at)).copied().collect();
        joins(scene, &mut pen);
        ground(scene, &spots, &mut pen);
        for spot in &spots {
            match spot.part {
                Part::Case => case(scene, spot, &mut pen),
                Part::Foot | Part::Alone => machine(scene, spot, sprites, &mut pen),
                Part::People => people(scene, spot, &mut pen),
                Part::Beam => beam(scene, spot, &mut pen),
                Part::Head => {
                    let text = SharedString::new_static(heading(scene.design, spot.thing));
                    let words = Words { weight: FontWeight::MEDIUM, ..quiet(&pen, 11., WIDTH) };
                    pen.words(&text, spot.at[0], spot.at[1] + 15., words);
                }
                Part::Host(_) | Part::Row(_) => {}
            }
        }
        ties(scene, &mut pen);
        if scene.places.is_afar() {
            from_afar(scene, &spots, &mut pen);
        } else {
            for [x0, y0, x1, y1] in &scene.places.sheet.rules {
                pen.line(&[(*x0, *y0), (*x1, *y1)], 1., border);
            }
            for (host, x, from, to) in &scene.places.sheet.guides {
                let show = scene.shows(*host);
                pen.line(&[(*x, *from), (*x, *to - 4.)], 1., pen.strong.opacity(0.7 * show));
            }
            for spot in spots.iter().filter(|s| matches!(s.part, Part::Host(_) | Part::Row(_))) {
                row(scene, spot, &mut pen);
            }
        }
        let titles = &scene.places.sheet.titles;
        for (title, at, wide) in titles {
            if at[1] * scene.eye.scale + scene.eye.at.1 < -20. {
                continue;
            }
            let fixed = (1. / scene.eye.scale).clamp(1., 2.2);
            let room = room_of(titles, *at);
            let title: SharedString = heading_in(title, 10.5 * fixed, room).to_uppercase().into();
            let words = Words { mono: true, weight: FontWeight::MEDIUM, ..quiet(&pen, 10.5, room) };
            let show = if scene.chosen.is_some() && scene.ask.is_none() { 0.6 } else { 1. };
            let words = Words { size: 10.5 * fixed, colour: words.colour.opacity(show), ..words };
            pen.words(&title, at[0], at[1], words);
            if *wide > 0. {
                pen.line(&[(at[0], at[1] + 14.), (at[0] + wide, at[1] + 14.)], 1., border);
            }
        }
        for thing in scene.chosen.iter().chain(scene.also).filter(|_| scene.ask.is_none()) {
            // A symbol has its ring already.
            let symbol = |s: &Spot| scene.places.is_afar() && matches!(s.part, Part::Row(_));
            let own = |s: &&Spot| s.thing == *thing && !matches!(s.part, Part::Case | Part::Head);
            spots.iter().filter(own).filter(|s| !symbol(s)).for_each(|s| ring(s, &mut pen, signal.spark));
            // What has no place of its own from afar is in the frame of its machine.
            if let Some(frame) = scene.places.find(*thing).filter(|s| s.part == Part::Case) {
                ring(&frame, &mut pen, signal.spark);
            }
        }
        if let Some(drop) = scene.drop {
            landing(drop, &spots, scene.places.is_afar(), &mut pen, signal.spark);
        }
        if let Some([from, to]) = scene.joining {
            let bend = ((to.0 - from.0) / 2.).clamp(-120., 120.);
            curve(&mut pen, from, to, (bend, -bend), 1.6, signal.spark);
            pen.dot(from.0, from.1, 3.5, signal.spark);
            pen.dot(to.0, to.1, 3.5, signal.spark);
        }
        for broken in scene.ask.iter().flat_map(|a| &a.at) {
            let whole = |s: &&Spot| {
                s.thing == *broken && matches!(s.part, Part::Foot | Part::Alone | Part::Beam | Part::People)
            };
            spots.iter().filter(whole).for_each(|spot| ring(spot, &mut pen, signal.bad));
        }
    });
}

/// The room of a heading, up to the next one in its line.
fn room_of(titles: &[(Arc<str>, [f32; 2], f32)], at: [f32; 2]) -> f32 {
    let next = titles.iter().map(|t| t.1).filter(|t| t[1] == at[1] && t[0] > at[0]);
    next.map(|t| t[0] - at[0] - 10.).fold(400., f32::min)
}

/// "Alder School/Library", or "Library" where there is no room for both: next to each other, the
/// ends tell them apart.
fn heading_in(title: &str, size: f32, room: f32) -> &str {
    let wide = title.chars().count() as f32 * size * 0.6;
    if wide <= room { title } else { title.rsplit('/').next().unwrap_or(title).trim() }
}

const WIDTH: f32 = nexmap_running::plan::WIDE - 12.;

fn quiet(pen: &Pen, size: f32, room: f32) -> Words {
    Words { size, weight: FontWeight::NORMAL, mono: false, colour: pen.muted, room, right: false }
}

/// Shows where something would go: a frame round what takes it in, or a line in front of a row or a symbol.
fn landing(drop: Drop, spots: &[Spot], afar: bool, pen: &mut Pen, colour: Hsla) {
    let (thing, before) = match drop {
        Drop::On(thing) => (thing, false),
        Drop::Before(thing) => (thing, true),
    };
    let whole = |s: &&Spot| s.thing == thing && s.part == Part::Case;
    let part = |s: &&Spot| s.thing == thing && !matches!(s.part, Part::Head);
    let Some(spot) = spots.iter().find(whole).or_else(|| spots.iter().find(part)) else { return };
    let area = pen.area(spot.at);
    if before && afar {
        // Symbols stand side by side.
        let at = area.origin - point(px(2.), px(1.));
        let line = Bounds { origin: at, size: size(px(2.), area.size.height + px(2.)) };
        pen.window.paint_quad(fill(line, colour).corner_radii(px(1.)));
    } else if before {
        let line = Bounds { size: size(area.size.width, px(2.)), ..area };
        pen.window.paint_quad(fill(line, colour).corner_radii(px(1.)));
    } else {
        pen.window.paint_quad(quad(area, px(5.), colour.opacity(0.08), px(1.5), colour, BorderStyle::Solid));
    }
}

fn ring(spot: &Spot, pen: &mut Pen, colour: Hsla) {
    let area = pen.area(spot.at);
    let area = if spot.part == Part::Beam {
        Bounds { size: size(px(126. * pen.eye.scale), area.size.height), ..area }
    } else if spot.part == Part::People && spot.at[3] >= PEOPLE {
        // Their name is higher than their sign from afar.
        area.extend(Edges { top: px(9. * pen.eye.scale), bottom: px(9. * pen.eye.scale), ..Edges::default() })
    } else {
        area
    };
    pen.window.paint_quad(quad(area, px(4.), colour.opacity(0.1), px(1.), colour, BorderStyle::Solid));
}

fn grid(eye: Eye, bounds: Bounds<Pixels>, colour: Hsla, window: &mut Window) {
    let mut step = 22. * eye.scale;
    while step < 16. {
        step *= 2.;
    }
    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let mut y = eye.at.1.rem_euclid(step);
    while y < h {
        let mut x = eye.at.0.rem_euclid(step);
        while x < w {
            let at = bounds.origin + point(px(x), px(y));
            window.paint_quad(fill(Bounds { origin: at, size: size(px(1.), px(1.)) }, colour));
            x += step;
        }
        y += step;
    }
}

/// The ink of a thing's name and of its symbol, with the light in it.
fn inks(scene: &Scene, thing: usize, pen: &Pen) -> (Hsla, Hsla, Hsla) {
    let show = scene.shows(thing);
    let own = &scene.design.things[thing];
    let (name, symbol, node) = match scene.state(thing) {
        State::On if own.suggested => (pen.ink.opacity(0.8), pen.ink.opacity(0.7), pen.signal.spark),
        State::On => (pen.ink, pen.ink.opacity(0.88), pen.signal.spark),
        State::Later(_) => (pen.ink, pen.ink.opacity(0.88), pen.signal.warning),
        // Its light is out.
        State::Off => (pen.ink.opacity(0.42), pen.ink.opacity(0.34), pen.ink.opacity(0.)),
        State::Broken => (pen.signal.bad, pen.signal.bad, pen.signal.bad.opacity(0.)),
    };
    (name.opacity(show), symbol.opacity(show), node.opacity(show))
}

pub fn minutes(end: f32) -> SharedString {
    nexmap_running::lasts::short(end).into()
}

fn row(scene: &Scene, spot: &Spot, pen: &mut Pen) {
    let own = &scene.design.things[spot.thing];
    let [x, y, w, h] = spot.at;
    let (deep, host) = match spot.part {
        Part::Host(deep) => (deep, true),
        Part::Row(deep) => (deep, false),
        _ => return,
    };
    let (name, symbol, node) = inks(scene, spot.thing, pen);
    let state = scene.state(spot.thing);
    if host && deep == 0 {
        pen.window
            .paint_quad(fill(pen.area([x + 2., y, w - 4., h]), pen.ink.opacity(0.045)).corner_radii(px(3.)));
    }
    if state == State::Broken {
        let area = pen.area([x + 1., y + 1., w - 2., h - 2.]);
        let bad = pen.signal.bad;
        pen.window.paint_quad(quad(area, px(3.), bad.opacity(0.1), px(1.), bad, BorderStyle::Solid));
    } else if own.suggested {
        let area = pen.area([x + 1., y + 1., w - 2., h - 2.]);
        let spark = pen.signal.spark;
        pen.window.paint_quad(quad(
            area,
            px(3.),
            spark.opacity(0.06),
            px(1.),
            spark.opacity(0.7),
            BorderStyle::Dashed,
        ));
    } else if scene.hover == Some(spot.thing) {
        pen.window
            .paint_quad(fill(pen.area([x + 2., y, w - 4., h]), pen.ink.opacity(0.07)).corner_radii(px(3.)));
    }
    let left = x + 7. + f32::from(deep) * 13.;
    let side = if host { 15. } else { 16.5 };
    let mid = y + h / 2.;
    let off = matches!(state, State::Off | State::Broken);
    let area = pen.area([left, mid - side / 2., side, side]);
    pen.picture(own, area, symbol, node, off);
    pen.drew(spot.thing, area);
    let text = left + side + 7.;
    let end = x + w - 8.;
    let show = scene.shows(spot.thing);
    let (aside, tone): (SharedString, Hsla) = match state {
        State::Later(end) => (minutes(end), pen.signal.warning),
        // One dot says it, however many there are.
        State::Off => ("".into(), pen.signal.bad),
        State::Broken => ("off".into(), pen.signal.bad),
        State::On if scene.note(spot.thing).is_some() => {
            (scene.note(spot.thing).unwrap_or_default().into(), pen.signal.warning)
        }
        State::On if host => {
            // The address of what it is on goes without saying.
            let same = own.on.is_some_and(|on| scene.design.things[on].address == own.address);
            let address = if same { "".into() } else { SharedString::from(own.address.clone()) };
            (address, pen.muted.opacity(show))
        }
        State::On => (own.port.clone().into(), pen.muted.opacity(show)),
    };
    if state == State::Off {
        pen.dot(end - 3., mid, (2.6 * pen.eye.scale).max(1.4), pen.signal.bad.opacity(0.9));
    }
    // The name first: what is beside it only has the room that is left.
    let weight = if host { FontWeight::SEMIBOLD } else { FontWeight::NORMAL };
    let large = Words {
        size: 12.,
        weight,
        mono: false,
        colour: name,
        room: end - text - if state == State::Off { 10. } else { 0. },
        right: false,
    };
    let taken = pen.words(&SharedString::from(own.name.clone()), text, mid, large);
    let need = aside.chars().count() as f32 * 5.9;
    if !aside.is_empty() && text + taken + 8. + need <= end + 1. {
        let small = Words { size: 9.6, mono: true, colour: tone, right: true, ..quiet(pen, 9.6, 120.) };
        pen.words(&aside, end, mid + 0.4, small);
    }
}

fn case(scene: &Scene, spot: &Spot, pen: &mut Pen) {
    let show = scene.shows(spot.thing);
    let edge = match scene.state(spot.thing) {
        State::Broken => pen.signal.bad,
        State::Off => pen.signal.bad.opacity(0.45),
        State::Later(_) => pen.signal.warning.opacity(0.5),
        State::On => pen.strong.opacity(0.45 + 0.55 * show),
    };
    let area = pen.area(spot.at);
    let ground = pen.cx.theme().popover;
    pen.window.paint_quad(quad(
        area,
        px(6. * pen.eye.scale.min(1.)),
        ground,
        px(1.),
        edge,
        BorderStyle::Solid,
    ));
}

fn machine(scene: &Scene, spot: &Spot, sprites: &mut Sprites, pen: &mut Pen) {
    let own = &scene.design.things[spot.thing];
    let Is::Machine(look) = own.is else { return };
    let [x, y, w, h] = spot.at;
    let (name, _, _) = inks(scene, spot.thing, pen);
    let show = scene.shows(spot.thing);
    let state = scene.state(spot.thing);
    let alone = spot.part == Part::Alone;
    let small = scene.direction == Arranged::ByNeed;
    let side = if alone { 52. } else { (h - 8.).min(50.) };
    let left = if alone { x + (w - side) / 2. } else { x + if small { 0. } else { 9. } };
    if !alone && !small {
        pen.line(&[(x, y), (x + w, y)], 1., pen.border);
    }
    let area = pen.area([left, y + if alone { 0. } else { (h - side) / 2. }, side, side]);
    pen.drew(spot.thing, area);
    if let Some(image) = sprites.get(look, area.size.width.into(), pen.window, pen.cx) {
        let _ = pen.window.paint_image(area, area, Corners::default(), image, 0, false);
        let veil = if matches!(state, State::Off | State::Broken) { 0.6 } else { 0.85 * (1. - show) };
        if veil > 0. {
            pen.window.paint_quad(fill(area.dilate(px(1.)), pen.cx.theme().popover.opacity(veil)));
        }
    }
    let kind: SharedString = match state {
        State::Later(end) => minutes(end),
        State::Off if scene.design.is_dark(spot.thing) => "no power".into(),
        State::Off | State::Broken => "stopped".into(),
        State::On if scene.note(spot.thing).is_some() => scene.note(spot.thing).unwrap_or_default().into(),
        State::On if own.slug.is_empty() => "".into(),
        State::On => kind_name(own.slug).into(),
    };
    let tone = match state {
        State::Later(_) => pen.signal.warning,
        State::Off | State::Broken => pen.signal.bad,
        State::On if scene.note(spot.thing).is_some() => pen.signal.warning,
        State::On => pen.muted.opacity(show),
    };
    // From afar a name stays as large as one can read.
    let grow = if pen.eye.scale < NAMED { (0.72 / pen.eye.scale).clamp(1., 2.4) } else { 1. };
    let bold = Words {
        size: 13. * grow,
        weight: FontWeight::SEMIBOLD,
        mono: false,
        colour: name,
        room: 0.,
        right: false,
    };
    if alone {
        let text: SharedString = SharedString::from(own.name.clone());
        let far = pen.eye.scale < NAMED;
        let words =
            Words { size: if far { 16.5 } else { 11.5 }, weight: FontWeight::MEDIUM, room: w + 14., ..bold };
        let wide = measure(&text, words, pen).min(w + 14.);
        pen.words(&text, x + (w - wide) / 2., y + side + if far { 14. } else { 9. }, words);
        if far {
            return;
        }
        let address: SharedString =
            if state == State::On { SharedString::from(own.address.clone()) } else { kind };
        let words = Words { mono: true, colour: tone, ..quiet(pen, 9.6, w + 14.) };
        let wide = measure(&address, words, pen).min(w + 14.);
        pen.words(&address, x + (w - wide) / 2., y + side + 23., words);
        return;
    }
    let text = left + side + 10.;
    let room = x + w - 8. - text;
    let far = pen.eye.scale < NAMED;
    let lines = if far || small { 1 } else { 2 + usize::from(!kind.is_empty()) };
    let top = y + h / 2. - (lines as f32 - 1.) * 7.;
    if small {
        pen.words(
            &SharedString::from(own.name.clone()),
            text,
            y + h / 2. - 7.,
            Words { size: 12.5, room, ..bold },
        );
        let words = Words { mono: true, colour: tone, ..quiet(pen, 9.6, room) };
        let below = if state == State::On { SharedString::from(own.address.clone()) } else { kind };
        pen.words(&below, text, y + h / 2. + 8., words);
        return;
    }
    pen.words(
        &SharedString::from(own.name.clone()),
        text,
        top - if lines > 1 { 1.5 } else { 0. },
        Words { room, ..bold },
    );
    if lines > 1 {
        let address = Words { mono: true, colour: pen.muted.opacity(show), ..quiet(pen, 9.8, room) };
        pen.words(&SharedString::from(own.address.clone()), text, top + 14., address);
        if lines > 2 {
            let below = if own.address.is_empty() { top + 14. } else { top + 28. };
            pen.words(&kind, text, below, Words { colour: tone, ..quiet(pen, 10.5, room) });
        }
    }
}

fn measure(text: &SharedString, words: Words, pen: &Pen) -> f32 {
    let text = on_one_line(text.clone());
    let run = TextRun {
        len: text.len(),
        font: Font {
            weight: words.weight,
            ..font(SharedString::new_static(if words.mono { MONO } else { SANS }))
        },
        color: words.colour,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = pen.window.text_system().shape_line(text, px(words.size * pen.eye.scale), &[run], None);
    f32::from(line.width) / pen.eye.scale
}

fn people(scene: &Scene, spot: &Spot, pen: &mut Pen) {
    let own = &scene.design.things[spot.thing];
    let Is::People(count) = own.is else { return };
    let [x, y, w, h] = spot.at;
    let state = scene.state(spot.thing);
    let show = scene.shows(spot.thing);
    let (name, _, _) = inks(scene, spot.thing, pen);
    // Whoever only sits at what is cut off notices too.
    let notices = scene.ask.is_some_and(|a| a.cut_at(spot.thing).is_some_and(|t| t <= a.minute));
    let off = matches!(state, State::Off | State::Broken) || notices;
    let tone = match state {
        State::Later(_) => pen.signal.warning,
        _ if off => pen.signal.bad,
        _ => pen.muted.opacity(show),
    };
    let far = if scene.places.is_afar() { (0.72 / pen.eye.scale).clamp(1., 2.4) } else { 1. };
    let side = if scene.places.is_afar() { PEOPLE } else { 30. };
    let mid = y + h / 2.;
    let round = pen.area([x, mid - side / 2., side, side]);
    pen.drew(spot.thing, round);
    let ring = if off { pen.signal.bad.opacity(0.7) } else { pen.strong.opacity(show) };
    let ground = pen.cx.theme().muted;
    pen.window.paint_quad(quad(round, round.size.width / 2., ground, px(1.), ring, BorderStyle::Solid));
    let glyph = pen.area([x + side * 0.235, mid - side * 0.265, side * 0.53, side * 0.53]);
    pen.icon(nexmap_art::Icon::People, glyph, name);
    let text = x + side + 9.;
    let bold = Words {
        size: 12.5 * far,
        weight: FontWeight::SEMIBOLD,
        mono: false,
        colour: name,
        room: x + w - text,
        right: false,
    };
    pen.words(&SharedString::from(own.name.clone()), text, mid - 7.5 * far, bold);
    let below: SharedString = match state {
        State::Later(end) => format!("after {}", minutes(end)).into(),
        _ if off => "affected".into(),
        _ if count == 1 => "1 person".into(),
        _ => format!("{count} people").into(),
    };
    pen.words(&below, text, mid + 8. * far, Words { colour: tone, ..quiet(pen, 10.5 * far, x + w - text) });
}

fn beam_ink(scene: &Scene, beam: usize, pen: &Pen) -> Hsla {
    let show = scene.shows(beam);
    match scene.state(beam) {
        State::Broken | State::Off => pen.signal.bad,
        State::Later(_) => pen.signal.warning,
        State::On if scene.design.things[beam].is == Is::Line => pen.signal.spark.opacity(show),
        State::On => pen.ink.opacity(0.62 * show),
    }
}

fn beam(scene: &Scene, spot: &Spot, pen: &mut Pen) {
    let own = &scene.design.things[spot.thing];
    let [x, y, w, h] = spot.at;
    let (name, symbol, node) = inks(scene, spot.thing, pen);
    let ink = beam_ink(scene, spot.thing, pen);
    let mid = y + h / 2.;
    pen.drew(spot.thing, pen.area(spot.at));
    let far = scene.places.is_afar();
    if far {
        pen.line(&[(x, mid), (x + w, mid)], 1., ink);
        return;
    }
    let art = pen.area([x, mid - 8., 16., 16.]);
    match own.is {
        Is::Power(Some(_)) => pen.symbol("nut", "monitoring", art, symbol, node),
        Is::Power(None) => pen.icon(nexmap_art::Icon::Power, art, symbol),
        _ => pen.symbol("internet-service", "other", art, symbol, node),
    }
    let bold =
        Words { size: 11.5, weight: FontWeight::MEDIUM, mono: false, colour: name, room: 84., right: false };
    let state = scene.state(spot.thing);
    let aside: Option<SharedString> = match (own.is, state) {
        (_, State::Later(end)) => Some(minutes(end)),
        (_, State::Off | State::Broken) => Some("off".into()),
        (Is::Power(Some(lasts)), _) if lasts.is_finite() => Some(minutes(lasts)),
        _ => None,
    };
    let taken = pen.words(&SharedString::from(own.name.clone()), x + 22., mid, bold);
    let mut from = x + 22. + taken + 8.;
    if scene.direction == Arranged::ByNeed {
        if let Some(aside) = aside {
            pen.words(&aside, from, mid + 0.4, Words { mono: true, ..quiet(pen, 9.6, 70.) });
        }
        return;
    }
    // Beside the name while it is short, and otherwise on the beam.
    if let Some(aside) = aside {
        let colour = if state == State::On { pen.muted.opacity(scene.shows(spot.thing)) } else { ink };
        from += pen.words(&aside, from, mid + 0.4, Words { mono: true, colour, ..quiet(pen, 9.6, 70.) }) + 8.;
    }
    if x + w > from {
        pen.line(&[(from, mid), (x + w, mid)], (1.6 * pen.eye.scale.sqrt()).max(1.), ink);
    }
}

fn ground(scene: &Scene, spots: &[Spot], pen: &mut Pen) {
    let seen: HashSet<usize> = spots.iter().map(|s| s.thing).collect();
    for leg in scene.places.sheet.legs.iter().filter(|l| seen.contains(&l.machine)) {
        let ink = beam_ink(scene, leg.beam, pen).opacity(scene.shows(leg.machine));
        let wide = (1.4 * pen.eye.scale.sqrt()).max(1.);
        pen.line(&[(leg.x, leg.from), (leg.x, leg.to)], wide, ink);
        let r = (3.4 * pen.eye.scale).max(1.6);
        pen.dot(leg.x, leg.to, r, ink);
    }
}

fn curve(pen: &mut Pen, from: (f32, f32), to: (f32, f32), bend: (f32, f32), wide: f32, colour: Hsla) {
    let mut path = PathBuilder::stroke(px(wide));
    path.move_to(pen.at(from.0, from.1));
    path.cubic_bezier_to(pen.at(to.0, to.1), pen.at(from.0 + bend.0, from.1), pen.at(to.0 + bend.1, to.1));
    if let Ok(path) = path.build() {
        pen.window.paint_path(path, colour);
    }
}

/// The lines that are always there, in the direction that reads from left to right.
fn joins(scene: &Scene, pen: &mut Pen) {
    if scene.places.sheet.joins.is_empty() {
        return;
    }
    let mut place: HashMap<usize, [f32; 4]> = HashMap::new();
    for spot in scene.places.spots().iter().filter(|s| s.part != Part::Head) {
        place.insert(spot.thing, spot.at);
    }
    // So many at once say nothing. Then only those of the thing that is asked about are drawn.
    let crowded = scene.places.sheet.joins.len() > 260;
    let known = |i: &usize| {
        scene.chosen == Some(*i) || scene.ties.is_some_and(|t| t.down.contains(i) || t.up.contains(i))
    };
    for (from, to) in &scene.places.sheet.joins {
        let (Some(a), Some(b)) = (place.get(from), place.get(to)) else { continue };
        let lit = scene.chosen.is_some() && known(from) && known(to) && scene.ask.is_none();
        if crowded && !lit && scene.ask.is_none() {
            continue;
        }
        let gone = |i: &usize| matches!(scene.state(*i), State::Off | State::Broken);
        let (wide, colour) = if scene.ask.is_some() {
            if crowded && !(gone(from) && gone(to)) {
                continue;
            }
            if gone(from) && gone(to) {
                (1.3, pen.signal.bad.opacity(0.6))
            } else {
                (1., pen.ink.opacity(0.05))
            }
        } else if lit && (scene.chosen == Some(*from) || scene.chosen == Some(*to)) {
            (1.6, pen.signal.spark.opacity(0.95))
        } else if lit {
            // What lies further along the chain, more quietly.
            (1., pen.signal.spark.opacity(0.34))
        } else {
            (1., pen.ink.opacity(if scene.chosen.is_some() { 0.05 } else { 0.13 }))
        };
        let (y0, y1) = (a[1] + a[3] / 2., b[1] + b[3] / 2.);
        if b[0] >= a[0] + a[2] {
            let (from, to) = ((a[0] + a[2] - 4., y0), (b[0] - 3., y1));
            let bend = ((to.0 - from.0) / 2.).min(90.);
            curve(pen, from, to, (bend, -bend), wide, colour);
        } else {
            // Within a column, or back to one before: round the outside.
            let (from, to) = ((a[0] - 3., y0), (b[0] - 3., y1));
            curve(pen, from, to, (-34., -34.), wide, colour);
        }
    }
}

/// What the chosen thing needs, and what needs it, in the cut through the building.
fn ties(scene: &Scene, pen: &mut Pen) {
    let (Some(chosen), Arranged::ByMachine, None) = (scene.chosen, scene.direction, scene.ask) else {
        return;
    };
    let Some(own) = scene.places.find(chosen) else { return };
    let design = scene.design;
    let needs = design.things[chosen].needs.iter().flat_map(|n| {
        let one_of = n.any.len() > 1;
        n.any.iter().map(move |i| (*i, true, one_of))
    });
    let users = design.users(chosen).iter().map(|i| (*i, false, false));
    let ends: Vec<_> = needs.chain(users).collect();
    for (other, down, one_of) in ends {
        let Some(spot) = scene.places.find(other) else { continue };
        let near = design.machine(other) == design.machine(chosen);
        // From afar lines go from machine to machine.
        let far = scene.places.is_afar();
        if far && near {
            continue;
        }
        let whole = |i: usize, spot: Spot| {
            let machine = design.machine(i);
            let case = scene.places.spots().iter().find(|s| s.part == Part::Case && s.thing == machine);
            case.filter(|_| far).copied().unwrap_or(spot)
        };
        let (own, spot) = (whole(chosen, own), whole(other, spot));
        if matches!(spot.part, Part::Beam) {
            continue;
        }
        let colour = if down { pen.signal.spark } else { pen.ink.opacity(0.5) };
        let (a, b) = (own.at, spot.at);
        let (y0, y1) = (a[1] + a[3] / 2., b[1] + b[3] / 2.);
        let wide = if down { 1.6 } else { 1.2 };
        let colour = if one_of { colour.opacity(0.6) } else { colour };
        // What is in the same machine is only marked: a line there would cross its neighbours.
        let to = if near {
            (b[0] + 3., y1)
        } else if spot.part == Part::People || own.part == Part::People {
            // Between a frame and the people, who stand on top of it all.
            let (inside, who, at) = if own.part == Part::People { (other, a, b) } else { (chosen, b, a) };
            let machine = design.machine(inside);
            let frame = scene.places.spots().iter().find(|s| s.part == Part::Case && s.thing == machine);
            let top = frame.map_or(at[1], |f| f.at[1]);
            let (from, to) = ((at[0] + at[2] / 2., top), (who[0] + 15., who[1] + who[3] - 3.));
            let mut path = PathBuilder::stroke(px(wide));
            let bend = ((from.1 - to.1) * 0.5).max(20.);
            path.move_to(pen.at(from.0, from.1));
            path.cubic_bezier_to(
                pen.at(to.0, to.1),
                pen.at(from.0, from.1 - bend),
                pen.at(to.0, to.1 + bend),
            );
            if let Ok(path) = path.build() {
                pen.window.paint_path(path, colour);
            }
            if own.part == Part::People { (b[0] + 3., y1) } else { to }
        } else if b[0] >= a[0] + a[2] - 1. {
            let to = (b[0] + 2., y1);
            let bend = ((to.0 - a[0] - a[2]) / 2.).clamp(26., 120.);
            curve(pen, (a[0] + a[2], y0), to, (bend, -bend), wide, colour);
            to
        } else if a[0] >= b[0] + b[2] - 1. {
            let to = (b[0] + b[2] - 2., y1);
            let bend = ((a[0] - to.0) / 2.).clamp(26., 120.);
            curve(pen, (a[0], y0), to, (-bend, bend), wide, colour);
            to
        } else {
            let to = (b[0] + b[2] - 2., y1);
            curve(pen, (a[0] + a[2], y0), to, (30., 30.), wide, colour);
            to
        };
        let r = (3.2 * pen.eye.scale).clamp(2., 5.);
        pen.dot(to.0, to.1, r + 1.2, pen.page);
        pen.dot(to.0, to.1, r, colour);
        let marks = pen.area([b[0] + 1., b[1] + 1., b[2] - 2., b[3] - 2.]);
        if matches!(spot.part, Part::Row(_) | Part::Host(_)) && !far {
            pen.window
                .paint_quad(outline(marks, colour.opacity(0.35), BorderStyle::Solid).corner_radii(px(3.)));
        }
    }
}

/// Every machine as the symbols of what is on it, when names would be too small to read.
fn from_afar(scene: &Scene, spots: &[Spot], pen: &mut Pen) {
    for spot in spots.iter().filter(|s| matches!(s.part, Part::Row(_))) {
        let own = &scene.design.things[spot.thing];
        let (_, symbol, node) = inks(scene, spot.thing, pen);
        let place = pen.area(spot.at);
        if scene.chosen == Some(spot.thing) || scene.ask.is_none() && scene.also.contains(&spot.thing) {
            let ring = pen.signal.spark;
            pen.window
                .paint_quad(outline(place.dilate(px(2.)), ring, BorderStyle::Solid).corner_radii(px(3.)));
        }
        let off = matches!(scene.state(spot.thing), State::Off | State::Broken);
        pen.picture(own, place, symbol, node, off);
        pen.drew(spot.thing, place);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Alder School/Library", "/Science block" and "/Sports hall" lay over each other from afar.
    #[test]
    fn headings_in_one_line_keep_to_their_own_room() {
        let names = ["Alder School/Library", "Alder School/Science block", "Alder School/Sports hall"];
        let line = |n: usize| (names[n].into(), [n as f32 * 128., 90.], 0.);
        let titles: Vec<(Arc<str>, [f32; 2], f32)> =
            (0..3).map(line).chain([("Elsewhere".into(), [40., 200.], 0.)]).collect();
        assert_eq!(room_of(&titles, titles[0].1), 118.);
        assert_eq!(room_of(&titles, titles[2].1), 400.);
        assert_eq!(room_of(&titles, titles[3].1), 400.);
        assert_eq!(heading_in(names[0], 10.5, 400.), names[0]);
        assert_eq!(heading_in(names[1], 23., 118.), "Science block");
        assert_eq!(heading_in("Reception", 23., 60.), "Reception");
    }
}
