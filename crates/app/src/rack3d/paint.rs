//! Draws the room. The order comes from [`nexmap_rack::solid`]; this chooses
//! the colours, leaves out what is too small to see, and joins what it can.

use std::rc::Rc;

use gpui_kit::{
    App, Bounds, ContentMask, Font, FontWeight, Hsla, Pixels, SharedString, TextRun, Window, fill, font,
    point, px, size,
};
use nexmap_engine::fit::{cable::Family, connector, fits, fits_directly};
use nexmap_model::PortRef;
use nexmap_rack::{
    Feed, Side,
    cable_look::{Plug, form},
    faceplate::{Light, Material},
    joining::Mark,
    layout::UNIT_MM,
    placement::Fixing,
    power::{FeedFailure, kilowatts},
    solid::{
        Art, Block, Box3, Drawing, Face, Flank, Frame, Line, NEAR, RackSolid, Room, Sheet, Stuff, Thing,
        Turn, Unit, V3, clip_near, v3,
    },
};

use super::{
    super::{
        floor::{Floor, Hit, Work},
        kinds::{Shown, stripe_colour},
        paint::Look,
        palette::{Palette, hex},
    },
    ink::{Ink, P2},
    letters::{Pen, Stroke, write},
};
use crate::theme::{MONO, SANS};

const UNIT: f32 = UNIT_MM as f32;

/// What to draw, and from where.
pub struct Scene<'a> {
    pub frame: Frame,
    pub room: &'a Room,
    pub floor: &'a Floor,
    pub work: Option<&'a Work>,
    pub look: &'a Look,
    pub panels: bool,
    pub doors: bool,
    /// The camera is moving, so fine detail can wait.
    pub moving: bool,
    /// How much larger than usual things must be to be drawn in full, for a
    /// computer that cannot keep up. Usually 1.
    pub thrift: f32,
    /// Where a cable in the hand is, in the picture.
    pub wire: Option<(PortRef, P2, bool)>,
}

/// Words that keep facing the viewer.
struct Tag {
    text: String,
    at: P2,
    size: f32,
    colour: Hsla,
    mono: bool,
    ground: Option<Hsla>,
}

struct Artist<'a> {
    scene: &'a Scene<'a>,
    /// The camera, as the rack being drawn has it. Racks are built upright, and for one that
    /// hangs another way it is the camera that is turned.
    frame: Frame,
    turn: Option<Turn>,
    c: Palette,
    ink: Ink,
    failure: Option<(&'a FeedFailure, f32)>,
    /// How each kind of cable shows, by its place among the cables.
    kinds: Rc<[(Family, Shown)]>,
    /// The colour of each cable, and how far along it the light has come if it
    /// is part of the lit run.
    cords: Rc<[(Hsla, Option<f32>)]>,
    busy: bool,
    /// Cables seen from too far off for their layers to show. They wait here
    /// until something else is drawn, and then go together.
    waiting: Vec<&'a Line>,
    tags: Vec<Tag>,
    // Kept to save making them again for every shape.
    looked: Vec<V3>,
    cut: Vec<V3>,
    flat: Vec<P2>,
    shapes: Vec<(u16, u32, u8)>,
    points: Vec<P2>,
    sides: (Vec<P2>, Vec<P2>),
}

fn shift(mut colour: Hsla, by: f32) -> Hsla {
    colour.l = (colour.l + by).clamp(0., 1.);
    colour
}

fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    a.blend(b.opacity(t))
}

/// A cable the colour of the page could not be seen, so it is moved away from it.
fn readable(mut colour: Hsla, c: &Palette) -> Hsla {
    colour.l = if c.dark { colour.l.max(0.42) } else { colour.l.min(0.62) };
    colour
}

const MATERIALS: [Material; 25] = {
    use Material::*;
    [
        Plate, Steel, BackPlate, Ear, Screw, Recess, Vent, Fan, FanHub, DriveBay, Latch, Module, Handle,
        Screen, ScreenInk, Button, Accent, Bristle, Plastic, Jack, Cage, Coupler, Outlet, Contact, PortBlock,
    ]
};

/// Keys for shapes on a face above every step of its drawing.
const LIGHTS: u16 = 1000;

pub fn paint(scene: &Scene, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let c = Palette::of(cx);
    let look = scene.look;
    let failure = look
        .failure
        .and_then(|(feed, t)| Some((&scene.work?.analysis.failures[usize::from(feed == Feed::B)], t)));
    let mark = |cord: &nexmap_rack::solid::Cord| {
        let known = scene.work.and_then(|w| w.marks.get(&cord.id).copied());
        known.unwrap_or(Mark { family: cord.family, colour: cord.family.key(), feed: None })
    };
    let own = |cord: &nexmap_rack::solid::Cord| {
        let by_kind = look.kinds.by_kind.as_ref().and_then(|all| all.get(mark(cord).colour));
        readable(hex(by_kind.unwrap_or(&cord.colour)).unwrap_or(c.muted), &c)
    };
    let mut cords: Vec<(Hsla, Option<f32>)> = scene.room.cords.iter().map(|c0| (own(c0), None)).collect();
    let kinds = scene.room.cords.iter().map(|c0| (c0.family, look.kinds.of(c0.family))).collect();
    if let Some(trace) = &look.trace {
        let run: Vec<usize> = trace
            .cables
            .iter()
            .filter_map(|id| scene.room.cords.iter().position(|cord| cord.id == *id))
            .collect();
        let long = |i: &usize| scene.room.cords.get(*i).map_or(0., |c| c.length);
        let mut left = run.iter().map(long).sum::<f32>() * look.traced;
        for index in &run {
            if let Some(cord) = cords.get_mut(*index) {
                cord.1 = Some(left.max(0.));
            }
            left -= long(index);
        }
    }
    if let Some(id) = &look.cable
        && let Some(cord) =
            scene.room.cords.iter().position(|cord| cord.id == *id).and_then(|i| cords.get_mut(i))
    {
        cord.1.get_or_insert(f32::INFINITY);
    }
    let mut artist = Artist::new(scene, bounds, c);
    artist.failure = failure;
    artist.cords = cords.into();
    artist.kinds = kinds;
    artist.busy = look.trace.is_some() || look.cable.is_some() || look.lit.is_some();
    artist.room();
    artist.finish(bounds, window, cx);
}

/// Draws what follows the pointer, over a picture that is already there.
pub fn paint_pointer(scene: &Scene, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let mut artist = Artist::new(scene, bounds, Palette::of(cx));
    artist.pointer();
    artist.finish(bounds, window, cx);
}

impl Tag {
    fn paint(self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let run = TextRun {
            len: self.text.len(),
            font: Font {
                weight: FontWeight::SEMIBOLD,
                ..font(SharedString::new_static(if self.mono { MONO } else { SANS }))
            },
            color: self.colour,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window.text_system().shape_line(self.text.into(), px(self.size), &[run], None);
        let height = px(self.size * 1.3);
        let at = bounds.origin + point(px(self.at.0) - line.width / 2., px(self.at.1) - height / 2.);
        if let Some(ground) = self.ground {
            let area = Bounds { origin: at, size: size(line.width, height) }.dilate(px(3.));
            window.paint_quad(fill(area, ground).corner_radii(px(3.)));
        }
        // A word that cannot be drawn is not worth failing a frame over.
        let _ = line.paint(at, height, gpui_kit::TextAlign::Left, None, window, cx);
    }
}

impl Scene<'_> {
    /// A unit out to the edges of its faceplate.
    fn whole(&self, unit: &Unit) -> Box3 {
        match self.room.faces.get(unit.faces[0] as usize) {
            Some(face) => {
                let (w, h) = (face.drawing.width, face.drawing.height);
                unit.body.with(&Box3::new(face.at(0., 0.), face.at(w, h)))
            }
            None => unit.body,
        }
    }

    /// Whether a unit has lost its power.
    fn is_dark(&self, unit: u32, failure: &FeedFailure) -> bool {
        self.room
            .units
            .get(unit as usize)
            .is_some_and(|u| failure.dark.contains_key(&u.id) || failure.dead_sources.contains(&u.id))
    }
}

impl<'a> Artist<'a> {
    fn new(scene: &'a Scene<'a>, bounds: Bounds<Pixels>, c: Palette) -> Self {
        Self {
            scene,
            frame: scene.frame,
            turn: None,
            ink: Ink::new(bounds.origin, (scene.frame.width, scene.frame.height)),
            busy: false,
            c,
            failure: None,
            cords: Rc::default(),
            kinds: Rc::default(),
            waiting: Vec::new(),
            tags: Vec::new(),
            looked: Vec::new(),
            cut: Vec::new(),
            flat: Vec::new(),
            shapes: Vec::new(),
            points: Vec::new(),
            sides: Default::default(),
        }
    }

    fn finish(self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let Self { ink, tags, .. } = self;
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            window.paint_layer(|window| ink.paint(window));
            window.paint_layer(|window| {
                for tag in tags {
                    tag.paint(bounds, window, cx);
                }
            });
        });
    }

    fn room(&mut self) {
        let scene = self.scene;
        let eye = self.frame.eye;
        self.ground();
        self.rooms();
        let whole_row = scene.look.only.is_none() && scene.look.zone.is_none();
        let under = eye.y < scene.room.roof;
        if whole_row && under {
            self.overhead();
        }
        for index in scene.room.far_to_near(eye) {
            let Some(rack) = scene.room.racks.get(index) else { continue };
            if !scene.look.shows(scene.floor, index) {
                continue;
            }
            self.wall(rack);
            let reach = Box3 { max: rack.bounds.max.with(1, scene.room.roof), ..rack.bounds };
            if !self.frame.may_see(&reach.grown(80.)) {
                continue;
            }
            self.within(rack, |me| {
                rack.order.back_to_front(me.frame.eye, &mut |thing| me.thing(thing, index));
                me.hang();
                me.marks(index);
            });
            self.name_above(index);
        }
        if whole_row && !under {
            self.overhead();
        }
        self.hang();
    }

    /// Draws something of one rack in the directions it is built in.
    fn within(&mut self, rack: &RackSolid, draw: impl FnOnce(&mut Self)) {
        let room = (self.frame, self.turn);
        (self.frame, self.turn) = (rack.frame(&self.scene.frame), rack.turn);
        draw(self);
        (self.frame, self.turn) = room;
    }

    fn overhead(&mut self) {
        if self.scene.look.cables {
            self.scene.room.overhead.back_to_front(self.frame.eye, &mut |thing| self.thing(thing, 0));
            self.hang();
        }
    }

    // ---- shapes ----------------------------------------------------------

    /// Fills a flat shape given by its corners in the room.
    fn shape(&mut self, colour: Hsla, corners: &[V3]) {
        self.project(corners);
        self.ink.fill(colour, &self.flat);
    }

    /// Works out where a flat shape is in the picture, into `flat`.
    fn project(&mut self, corners: &[V3]) {
        self.flat.clear();
        self.looked.clear();
        self.looked.extend(corners.iter().map(|p| self.frame.look(*p)));
        if self.looked.iter().all(|p| p.z >= NEAR) {
            self.flat.extend(self.looked.iter().map(|p| self.frame.place(*p)));
        } else {
            clip_near(&self.looked, &mut self.cut);
            self.flat.extend(self.cut.iter().map(|p| self.frame.place(*p)));
        }
    }

    fn outline(&mut self, colour: Hsla, corners: &[V3], width: f32) {
        self.project(corners);
        self.ink.outline(colour, &self.flat, width);
    }

    fn line(&mut self, colour: Hsla, a: V3, b: V3, width: f32) {
        let (a, b) = (self.frame.look(a), self.frame.look(b));
        if a.z >= NEAR && b.z >= NEAR {
            self.ink.line(colour, self.frame.place(a), self.frame.place(b), width);
        } else if a.z >= NEAR || b.z >= NEAR {
            let cut = a.lerp(b, (NEAR - a.z) / (b.z - a.z));
            let cut = v3(cut.x, cut.y, NEAR);
            let end = if a.z >= NEAR { a } else { b };
            self.ink.line(colour, self.frame.place(end), self.frame.place(cut), width);
        }
    }

    /// Writes on a surface. `at` is the left end of the baseline, and `size` the
    /// height of the letters there.
    fn words(&mut self, colour: Hsla, words: &[Word]) {
        let frame = self.frame;
        self.ink.contours(colour, |out| {
            for word in words {
                let start = frame.look(word.at);
                let (across, down) = (frame.turn(word.across) * word.size, frame.turn(word.down) * word.size);
                let to = |(x, y): (f32, f32)| {
                    let mut p = start + across * x + down * y;
                    p.z = p.z.max(NEAR);
                    frame.place(p)
                };
                // Small letters are drawn with fewer points, a good part of a
                // pixel apart, which looks the same and takes a third of the time.
                let small = frame.scale_at(start.z) * word.size < 15.;
                let mut last = (0., 0.);
                write(&word.text, word.pen, word.most / word.size, |stroke| match stroke {
                    Stroke::Move(x, y) => {
                        last = to((x, y));
                        out.start(last);
                    }
                    Stroke::Curve(_, (x, y)) if small => {
                        let p = to((x, y));
                        if (p.0 - last.0).abs() + (p.1 - last.1).abs() > 0.55 {
                            last = p;
                            out.line(p);
                        }
                    }
                    Stroke::Line(x, y) => {
                        last = to((x, y));
                        out.line(last);
                    }
                    Stroke::Curve(by, end) => out.curve(to(by), to(end)),
                    Stroke::Close => out.close(),
                });
            }
        });
    }

    // ---- the floor -------------------------------------------------------

    fn ground(&mut self) {
        let Some(room) = self
            .scene
            .look
            .only
            .and_then(|i| self.scene.room.racks.get(i))
            .map(|r| r.bounds)
            .or_else(|| self.scene.room.bounds())
        else {
            return;
        };
        let middle = room.middle();
        let eye = self.frame.eye;
        let away = v3(eye.x - middle.x, 0., eye.z - middle.z).length();
        // Seen edge on, the floor is only a line.
        let steep = (eye.y / away.max(1.)).clamp(0., 1.);
        let reach = (room.max.x - room.min.x).max(3200.) * 0.5 + 3600.;
        const TILE: f32 = 600.;
        let strength = if self.c.dark { 0.17 } else { 0.2 } * (0.35 + steep * 2.).min(1.);
        const BANDS: usize = 6;
        let mut bands: [Vec<(V3, V3)>; BANDS] = Default::default();
        let count = ((reach / TILE).ceil() as i32).min(40);
        let snap = |v: f32| (v / TILE).round() * TILE;
        let (cx, cz) = (snap(middle.x), snap(middle.z));
        for i in -count..=count {
            let offset = i as f32 * TILE;
            for j in -count..count {
                let (from, to) = (j as f32 * TILE, (j + 1) as f32 * TILE);
                for (a, b) in [
                    (v3(cx + offset, 0., cz + from), v3(cx + offset, 0., cz + to)),
                    (v3(cx + from, 0., cz + offset), v3(cx + to, 0., cz + offset)),
                ] {
                    let m = a.lerp(b, 0.5);
                    // Fades with the distance from the row, not from its middle.
                    let dx = (room.min.x - m.x).max(m.x - room.max.x).max(0.);
                    let dz = (room.min.z - m.z).max(m.z - room.max.z).max(0.);
                    let fade = 1. - dx.hypot(dz) / 3600.;
                    let band = (fade * BANDS as f32).ceil();
                    if band >= 1.
                        && let Some(lines) = bands.get_mut(band as usize - 1)
                    {
                        lines.push((a, b));
                    }
                }
            }
        }
        for (i, lines) in bands.iter().enumerate() {
            let colour = self.c.muted.opacity(strength * (i + 1) as f32 / BANDS as f32);
            for (a, b) in lines {
                self.line(colour, *a, *b, 1.);
            }
        }
        // Each cabinet darkens the floor under and around it.
        let steps = if self.scene.moving { 7 } else { 14 };
        let shade = if self.c.dark { gpui_kit::black() } else { self.c.ink };
        let most = if self.c.dark { 0.09 } else { 0.0135 } * 14. / steps as f32;
        for step in 0..steps {
            // Close together near the cabinet and wider apart farther out. Each
            // is a path of its own, so that they add up.
            let out = 1. - step as f32 / steps as f32;
            let grow = 6. + 250. * out.powf(1.6);
            let colour = shade.opacity(most + step as f32 * 1e-5);
            for (i, rack) in self.scene.room.racks.iter().enumerate() {
                // What hangs high up leaves no shadow round its feet.
                if !self.scene.look.shows(self.scene.floor, i) || rack.bounds.min.y > 200. {
                    continue;
                }
                let b = rack.bounds;
                let corners = rounded_floor(&b, grow);
                self.shape(colour, &corners);
            }
        }
    }

    /// The rooms of the areas: a floor with its name on it, and the walls behind and beside
    /// the racks, cut away where they would hide them.
    fn rooms(&mut self) {
        let scene = self.scene;
        if scene.look.only.is_some() {
            return;
        }
        for (index, area) in scene.room.areas.iter().enumerate() {
            let zone = scene.floor.area_with(area.place.as_ref());
            if scene.look.zone.is_some_and(|only| zone != Some(only)) {
                continue;
            }
            let b = area.bounds;
            if !self.frame.may_see(&b) {
                continue;
            }
            let tint = area.colour.as_deref().and_then(hex).map(|t| readable(t, &self.c));
            let page = self.c.page;
            let ground = match tint {
                Some(t) => page.blend(t.opacity(if self.c.dark { 0.13 } else { 0.09 })),
                None => page.blend(self.c.ink.opacity(if self.c.dark { 0.05 } else { 0.03 })),
            };
            let (l, h) = (b.min, b.max);
            // Shades that differ a hair keep one room's shapes apart from another's.
            let apart = index as f32 * 1e-4;
            let floor = [v3(l.x, 0., l.z), v3(h.x, 0., l.z), v3(h.x, 0., h.z), v3(l.x, 0., h.z)];
            self.shape(shift(ground, apart), &floor);
            let eye = self.frame.eye;
            let wall = mix(self.c.wall, tint.unwrap_or(self.c.wall), if self.c.dark { 0.08 } else { 0.06 });
            let line = self.c.wall_line;
            if eye.z > l.z {
                let back = [v3(l.x, 0., l.z), v3(h.x, 0., l.z), v3(h.x, h.y, l.z), v3(l.x, h.y, l.z)];
                self.shape(shift(wall, apart), &back);
                self.outline(line, &back, 1.);
            }
            // A side wall is as deep as the racks, and only where it is behind them.
            for (x, seen, by) in [(l.x, eye.x > l.x, -0.012), (h.x, eye.x < h.x, -0.024)] {
                if seen {
                    let near = 140f32.min(h.z);
                    let side = [v3(x, 0., l.z), v3(x, 0., near), v3(x, h.y, near), v3(x, h.y, l.z)];
                    self.shape(shift(wall, by + apart), &side);
                    self.outline(line, &side, 1.);
                }
            }
            self.outline(tint.map_or(line, |t| mix(line, t, 0.6)), &floor, 1.);
            // Written to be read by whoever looks at the racks from this side.
            let front = eye.z > l.z;
            let (at, across, down) = match front {
                true => (v3(l.x + 70., 1., h.z - 90.), v3(1., 0., 0.), v3(0., 0., 1.)),
                false => (v3(h.x - 70., 1., l.z + 60.), v3(-1., 0., 0.), v3(0., 0., -1.)),
            };
            if front || !scene.moving {
                let most = h.x - l.x - 140.;
                let long = write(&area.name, Pen::Sans, 1000., |_| {}).max(0.1);
                let size = (most / long * 0.98).clamp(60., 150.);
                self.words(
                    mix(self.c.muted, self.c.ink, 0.35),
                    &[Word { text: area.name.clone(), at, across, down, size, most, pen: Pen::Sans }],
                );
            }
        }
    }

    /// The stretch of wall a rack hangs on, and the line down to the floor.
    fn wall(&mut self, rack: &RackSolid) {
        let Some(z) = rack.wall else { return };
        let (b, eye) = (rack.bounds, self.frame.eye);
        let (left, right) = (b.min.x - 60., b.max.x + 60.);
        let top = (b.max.y + 90.).max(b.max.y);
        if eye.z <= z {
            // From behind, a wall would hide what hangs on it, so only its edge shows.
            let edge = [v3(left, 0., z), v3(right, 0., z), v3(right, top, z), v3(left, top, z)];
            self.outline(self.c.wall_line, &edge, 1.);
            return;
        }
        let face = shift(self.c.wall, if self.c.dark { 0.02 } else { -0.012 });
        let front = [v3(left, 0., z), v3(right, 0., z), v3(right, top, z), v3(left, top, z)];
        // As thick as it takes to reach the back of its room.
        let areas = self.scene.room.areas.iter();
        let mut areas = areas.filter(|a| b.min.x >= a.bounds.min.x && b.max.x <= a.bounds.max.x);
        let back =
            areas.next().filter(|_| self.scene.look.only.is_none()).map_or(z - 90., |a| a.bounds.min.z);
        if back < z - 1. {
            for (x, seen) in [(left, eye.x < left), (right, eye.x > right)] {
                if seen {
                    let side = [v3(x, 0., back), v3(x, 0., z), v3(x, top, z), v3(x, top, back)];
                    self.shape(shift(face, -0.03), &side);
                    self.outline(self.c.wall_line, &side, 1.);
                }
            }
            if eye.y > top {
                let cap = [v3(left, top, back), v3(right, top, back), v3(right, top, z), v3(left, top, z)];
                self.shape(shift(face, 0.02), &cap);
                self.outline(self.c.wall_line, &cap, 1.);
            }
        }
        self.shape(face, &front);
        self.outline(self.c.wall_line, &front, 1.);
        let foot =
            [v3(left, 0., z + 1.), v3(right, 0., z + 1.), v3(right, 70., z + 1.), v3(left, 70., z + 1.)];
        self.shape(self.c.wall_foot, &foot);
        self.outline(self.c.wall_line, &foot, 1.);
    }

    // ---- solids ----------------------------------------------------------

    fn thing(&mut self, thing: &'a Thing, rack: usize) {
        match thing {
            Thing::Block(b) => self.block(b, rack),
            Thing::Sheet(s) if s.faces(self.frame.eye) => {
                self.hang();
                match &s.art {
                    Art::Faces(faces) => self.faces(faces, &s.area),
                    Art::Flanks(flanks) => self.flanks(flanks, s),
                    Art::Holes { units } => self.holes(*units, s),
                    Art::Numbers { units } => self.numbers(*units, s),
                    Art::Plaque => self.plaque(rack, s),
                }
            }
            Thing::Sheet(_) => {}
            Thing::Cords(lines) => {
                let first = lines.first().and_then(|l| l.points.first());
                let far = first.is_none_or(|p| self.frame.scale_at(self.frame.look(*p).z) < 0.5);
                match self.scene.look.cables {
                    false => {}
                    true if far => self.waiting.extend(lines),
                    true => self.cables(lines.iter()),
                }
            }
        }
    }

    /// The colour of a solid's face, by which way it faces.
    fn tone(&self, stuff: Stuff, face: usize) -> Hsla {
        let c = &self.c;
        let base = match stuff {
            Stuff::Frame | Stuff::Panel | Stuff::Door => c.frame,
            Stuff::Post => c.post,
            Stuff::Gear => c.material(Material::BackPlate),
            Stuff::Ring => c.material(Material::Plastic),
            // Too thin for its sides to tell apart.
            Stuff::Tray => return shift(c.post, if c.dark { 0.02 } else { -0.05 }),
        };
        // Lit from above and a little from the left.
        let light = if c.dark {
            [0.015, -0.015, -0.045, 0.06, 0., 0.02]
        } else {
            [-0.055, -0.085, -0.17, 0.05, -0.02, 0.]
        };
        // The light comes from above the room, whichever way the rack hangs.
        let face = self.turn.map_or(face, |t| t.side(face));
        shift(base, light.get(face).copied().unwrap_or(0.))
    }

    fn block(&mut self, b: &Block, rack: usize) {
        let scene = self.scene;
        let scale = self.frame.nearest_scale(&b.bounds);
        match b.stuff {
            Stuff::Panel if !self.scene.panels => return,
            Stuff::Door => {
                if self.scene.doors {
                    self.hang();
                    self.door(b, scale);
                }
                return;
            }
            // Rings are a few pixels at most from here.
            Stuff::Ring if scale < 0.2 || !self.scene.look.cables => return,
            // So are feet and bars.
            Stuff::Post
                if scale < if scene.moving { 0.3 } else { 0.13 }
                    && (b.bounds.max.y - b.bounds.min.y) < 40. =>
            {
                return;
            }
            _ => self.hang(),
        }
        let eye = self.frame.eye;
        let middle = self.scene.room.racks.get(rack).map_or(0., |r| r.own.middle().x);
        let lines = scale * (b.bounds.max - b.bounds.min).length() > 14.
            && scale > if b.stuff == Stuff::Tray { 0.3 } else { 0.09 }
            && !(scene.moving && b.stuff == Stuff::Post && scale < 0.4);
        let edge = match b.stuff {
            Stuff::Gear => mix(self.tone(Stuff::Gear, 0), self.c.frame_line, 0.8),
            _ => self.c.frame_line,
        };
        let mut seen: [Option<[V3; 4]>; 3] = [None; 3];
        for face in 0..6 {
            let (axis, high) = (face / 2, face % 2 == 1);
            let at = if high { b.bounds.max } else { b.bounds.min }.on(axis);
            let faces = if high { eye.on(axis) > at } else { eye.on(axis) < at };
            if !faces || b.faces & (1 << face) == 0 {
                continue;
            }
            let corners = side_of(&b.bounds, axis, at);
            let inner = b.stuff == Stuff::Panel && axis == 0 && (b.bounds.middle().x < middle) == high;
            let colour = if inner { self.c.inside } else { self.tone(b.stuff, face) };
            let colour = match (b.units, self.failure) {
                (Some((first, count)), Some((failure, t)))
                    if (first..first + count).all(|u| scene.is_dark(u, failure)) =>
                {
                    mix(colour, self.c.page, 0.6 * t)
                }
                _ => colour,
            };
            self.shape(colour, &corners);
            if let Some(place) = seen.iter_mut().find(|s| s.is_none()) {
                *place = Some(corners);
            }
        }
        if lines {
            for corners in seen.into_iter().flatten() {
                self.outline(edge, &corners, 1.);
            }
        }
    }

    /// A frame round a sheet of mesh, which darkens what is behind it.
    fn door(&mut self, b: &Block, scale: f32) {
        let (low, high) = (b.bounds.min, b.bounds.max);
        let eye = self.frame.eye;
        let mesh = if self.c.dark { gpui_kit::black().opacity(0.42) } else { self.c.ink.opacity(0.2) };
        let front = b.bounds.middle().z > -1.;
        let z = if (eye.z > high.z) == front {
            if front { high.z } else { low.z }
        } else if front {
            low.z
        } else {
            high.z
        };
        let leaf =
            |x0: f32, x1: f32, y0: f32, y1: f32| [v3(x0, y0, z), v3(x1, y0, z), v3(x1, y1, z), v3(x0, y1, z)];
        const RIM: f32 = 26.;
        self.shape(mesh, &leaf(low.x + RIM, high.x - RIM, low.y + RIM, high.y - RIM));
        if scale > 0.24 && !self.scene.moving {
            let grain = self.c.ink.opacity(if self.c.dark { 0.05 } else { 0.07 });
            let count = ((high.x - low.x) / 16.) as usize;
            for i in 2..count.saturating_sub(1) {
                let x = low.x + i as f32 * 16.;
                self.line(grain, v3(x, low.y + RIM, z), v3(x, high.y - RIM, z), 1.);
            }
        }
        let rim = self.tone(Stuff::Frame, 5);
        for part in [
            leaf(low.x, low.x + RIM, low.y, high.y),
            leaf(high.x - RIM, high.x, low.y, high.y),
            leaf(low.x + RIM, high.x - RIM, low.y, low.y + RIM),
            leaf(low.x + RIM, high.x - RIM, high.y - RIM, high.y),
        ] {
            self.shape(rim, &part);
        }
        // The thickness of the leaf, on the side the eye can see.
        let x = if eye.x > high.x { Some(high.x) } else { (eye.x < low.x).then_some(low.x) };
        if let Some(x) = x {
            self.shape(self.tone(Stuff::Frame, usize::from(x == high.x)), &side_of(&b.bounds, 0, x));
        }
        let line = self.c.frame_line;
        self.outline(line, &leaf(low.x, high.x, low.y, high.y), 1.);
        self.outline(line, &leaf(low.x + RIM, high.x - RIM, low.y + RIM, high.y - RIM), 1.);
        // A handle on the right, as seen from outside.
        let grip = if front { high.x - 19. } else { low.x + 7. };
        let middle = (low.y + high.y) / 2.;
        self.shape(self.c.material(Material::Handle), &leaf(grip, grip + 12., middle - 70., middle + 70.));
    }

    // ---- faces -----------------------------------------------------------

    /// Draws faces that lie in one plane. Everything of one step and material
    /// goes together, whichever unit it is on.
    fn faces(&mut self, faces: &[u32], area: &Box3) {
        let scene = self.scene;
        let coarse = scene.moving;
        self.shapes.clear();
        self.points.clear();
        let mut near: Vec<(&Face, f32)> = Vec::new();
        for face in faces.iter().filter_map(|f| scene.room.faces.get(*f as usize)) {
            let art = &face.drawing;
            let ends = [face.at(0., 0.), face.at(art.width, art.height)];
            let whole = Box3::new(ends[0], ends[1]);
            if !self.frame.may_see(&whole) {
                continue;
            }
            let scale = self.frame.scale_at(self.frame.look(whole.middle()).z.max(NEAR));
            let scale = scale.max(self.frame.nearest_scale(&whole) * 0.7);
            let full = scale * UNIT > 9. * scene.thrift;
            // A sheet that had to be cut shows only its own part of a face.
            let cut = (0..2)
                .any(|k| whole.min.on(k) < area.min.on(k) - 1. || whole.max.on(k) > area.max.on(k) + 1.);
            let window = cut.then(|| {
                let (a, b) = (area.min - face.origin, area.max - face.origin);
                let along = |v: V3, d: V3| v.dot(d) / d.dot(d);
                let (x0, x1) = (along(a, face.across), along(b, face.across));
                let (y0, y1) = (along(a, face.down), along(b, face.down));
                [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)]
            });
            let layers = match (full, scale > if coarse { 0.6 * scene.thrift } else { 0.42 }) {
                (false, _) => &art.low,
                (true, false) => &art.mid,
                (true, true) => &art.full,
            };
            self.lay(face, layers, scale, window, coarse);
            if full && window.is_none() {
                self.lights(face, art, scale);
            }
            near.push((face, scale));
        }
        self.shapes.sort_by_key(|s| s.0);
        for &(key, start, count) in &self.shapes {
            let colour = match key {
                k if k < LIGHTS => {
                    match MATERIALS.get(usize::from(k % 25)) {
                        // As dark as the ports it stands for are from close by.
                        Some(Material::PortBlock) => {
                            mix(self.c.material(Material::PortBlock), self.c.material(Material::Jack), 0.4)
                        }
                        Some(material) => self.c.material(*material),
                        None => self.c.muted,
                    }
                }
                LIGHTS => self.c.off,
                1001 => self.c.good.opacity(0.6),
                _ => self.c.good,
            };
            let points = self.points.get(start as usize..start as usize + usize::from(count));
            self.ink.fill(colour, points.unwrap_or_default());
        }
        self.over(&near);
        if scene.look.names {
            self.names(&near);
        }
        // A hairline round each unit sets it off from its neighbours.
        let edge = self.c.frame_line.opacity(if self.c.dark { 0.9 } else { 0.75 });
        for (face, scale) in &near {
            if scale * UNIT > 5. * scene.thrift {
                let (w, h) = (face.drawing.width, face.drawing.height);
                let corners = [face.at(0., 0.), face.at(w, 0.), face.at(w, h), face.at(0., h)];
                self.outline(edge, &corners, 1.);
            }
        }
    }

    fn lay(
        &mut self,
        face: &Face,
        layers: &[nexmap_rack::solid::Layer],
        scale: f32,
        window: Option<[f32; 4]>,
        coarse: bool,
    ) {
        let start = self.frame.look(face.origin);
        let (across, down) = (self.frame.turn(face.across), self.frame.turn(face.down));
        let far = |x: f32, y: f32| start + across * x + down * y;
        let (w, h) = (face.drawing.width, face.drawing.height);
        let clear = [far(0., 0.), far(w, 0.), far(0., h), far(w, h)].iter().all(|p| p.z >= NEAR);
        // How much of its size a face keeps when it is seen at a slant.
        let slant = (across.x.hypot(across.y) / across.length().max(1e-6)).max(0.05);
        let (least, thin) = if coarse { (2.2, 0.55) } else { (0.9, 0.38) };
        for layer in layers {
            let index = MATERIALS.iter().position(|m| *m == layer.material).unwrap_or(0) as u16;
            let key = u16::from(layer.step) * 25 + index;
            for &[mut x, mut y, mut w, mut h, r] in &layer.shapes {
                let (wide, tall) = (w * scale * slant, h * scale);
                if wide * tall < least || wide.min(tall) < thin {
                    continue;
                }
                if let Some([x0, y0, x1, y1]) = window {
                    let (right, foot) = ((x + w).min(x1), (y + h).min(y1));
                    (x, y) = (x.max(x0), y.max(y0));
                    (w, h) = (right - x, foot - y);
                    if w <= 0. || h <= 0. {
                        continue;
                    }
                }
                let round = r * scale > 1.1 && r > 0.;
                let corners: &[(f32, f32)] = match round {
                    false => &[(0., 0.), (1., 0.), (1., 1.), (0., 1.)],
                    // A circle, or corners cut off.
                    true if r >= w.min(h) * 0.42 && (w - h).abs() < w * 0.2 => &CIRCLE,
                    true => {
                        let (a, b) = ((r * 0.5 / w).min(0.5), (r * 0.5 / h).min(0.5));
                        &[
                            (a, 0.),
                            (1. - a, 0.),
                            (1., b),
                            (1., 1. - b),
                            (1. - a, 1.),
                            (a, 1.),
                            (0., 1. - b),
                            (0., b),
                        ]
                    }
                };
                let from = self.points.len();
                if clear {
                    self.points
                        .extend(corners.iter().map(|(a, b)| self.frame.place(far(x + a * w, y + b * h))));
                } else {
                    self.looked.clear();
                    self.looked.extend(corners.iter().map(|(a, b)| far(x + a * w, y + b * h)));
                    clip_near(&self.looked, &mut self.cut);
                    self.points.extend(self.cut.iter().map(|p| self.frame.place(*p)));
                }
                self.shapes.push((key, from as u32, (self.points.len() - from) as u8));
            }
        }
    }

    /// The small lights, and the glow under each port in use.
    fn lights(&mut self, face: &Face, art: &Drawing, scale: f32) {
        let scene = self.scene;
        if scale * 2.4 < 0.62 || self.scene.moving && scale < 0.45 {
            return;
        }
        let dark = self.failure.is_some_and(|(failure, _)| scene.is_dark(face.unit, failure));
        let mut spot = |x: f32, y: f32, w: f32, h: f32, key: u16| {
            let corners = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
            let looked = corners.map(|(x, y)| self.frame.look(face.at(x, y)));
            if looked.iter().all(|p| p.z >= NEAR) {
                let from = self.points.len() as u32;
                self.points.extend(looked.map(|p| self.frame.place(p)));
                self.shapes.push((key, from, 4));
            }
        };
        for (led, lit) in art.leds.iter().zip(&face.lit) {
            let key = match led.light {
                _ if dark || !lit => LIGHTS,
                Light::Drive => LIGHTS + 1,
                _ => LIGHTS + 2,
            };
            let size = (led.rect.width as f32).max(1.3 / scale);
            spot(led.rect.x as f32, led.rect.y as f32, size, size.min(led.rect.height as f32 * 1.6), key);
        }
        if scale > 0.4 {
            for (port, _) in art.ports.iter().zip(&face.used).filter(|(_, used)| **used) {
                let r = port.rect;
                let key = if dark { LIGHTS } else { LIGHTS + 2 };
                let (x, w) = ((r.x + r.width * 0.36) as f32, (r.width * 0.28) as f32);
                spot(x, (r.y + r.height - 1.8) as f32, w, 1.5, key);
            }
        }
    }

    /// Colours over whole units: what a lens shows, and what has lost power.
    fn over(&mut self, near: &[(&Face, f32)]) {
        let scene = self.scene;
        let corners = |face: &Face, from: f32, to: f32| {
            let h = face.drawing.height;
            [face.at(from, 0.), face.at(to, 0.), face.at(to, h), face.at(from, h)]
        };
        let id = |face: &Face| scene.room.units.get(face.unit as usize).map(|u| &u.id);
        if let Some(holding) = scene.look.holding {
            for (face, _) in near.iter().filter(|(_, scale)| *scale > 0.3) {
                let Some(device) = id(face).and_then(|id| scene.floor.device(id)) else { continue };
                for port in &face.drawing.ports {
                    let takes = device.interface(port.id.as_str()).map(|p| connector(device, p));
                    let Some(takes) = takes else { continue };
                    let fitting = fits(takes, holding);
                    if fitting && fits_directly(takes, holding) {
                        continue;
                    }
                    let r = port.rect;
                    let (x, y, w, h) = (r.x as f32, r.y as f32, r.width as f32, r.height as f32);
                    let corners =
                        [face.at(x, y), face.at(x + w, y), face.at(x + w, y + h), face.at(x, y + h)];
                    if fitting {
                        // It takes something in between, and can be chosen.
                        self.outline(self.c.warning, &corners, 1.5);
                        continue;
                    }
                    self.shape(self.c.page.opacity(0.78), &corners);
                }
            }
        }
        if !scene.look.tints.is_empty() {
            for (face, scale) in near {
                let Some(tint) = id(face).and_then(|id| scene.look.tints.get(id)) else { continue };
                let w = face.drawing.width;
                self.shape(tint.opacity(0.18), &corners(face, 0., w));
                self.shape(*tint, &corners(face, 0., (3. / scale).clamp(9., w)));
            }
        }
        if !scene.look.helped.is_empty() {
            let kept = |id: &nexmap_model::Id| crate::helps::kept(&scene.look.helped, id) > 0.;
            for (face, _) in near.iter().filter(|(f, _)| id(f).is_some_and(kept)) {
                self.shape(self.c.good.opacity(0.16), &corners(face, 0., face.drawing.width));
                self.outline(self.c.good, &corners(face, 0., face.drawing.width), 2.);
            }
        }
        let Some((failure, t)) = self.failure else { return };
        for (face, _) in near.iter().filter(|(f, _)| scene.is_dark(f.unit, failure)) {
            self.shape(self.c.page.opacity(0.68 * t), &corners(face, 0., face.drawing.width));
        }
        for (face, _) in near {
            let Some(id) = id(face) else { continue };
            let (colour, width) = if failure.dark.contains_key(id) {
                (self.c.bad, 1.4)
            } else if failure.tripped.contains_key(id) || failure.overloaded.contains_key(id) {
                (self.c.warning, 2.)
            } else {
                continue;
            };
            self.outline(colour.opacity(t), &corners(face, 0., face.drawing.width), width);
        }
    }

    /// Names on the gear: on its own label close up, and on a larger plate from
    /// farther back.
    fn names(&mut self, near: &[(&Face, f32)]) {
        let scene = self.scene;
        let mut words: Vec<Word> = Vec::new();
        let mut lost: Vec<Word> = Vec::new();
        for (face, scale) in near {
            let Some(unit) = scene.room.units.get(face.unit as usize) else { continue };
            let Some(device) = scene.floor.device(&unit.id) else { continue };
            if unit.slot.fixing == Fixing::Rail || scale * UNIT < 8.6 * scene.thrift {
                continue;
            }
            let (across, down) = (face.across, face.down);
            let word = match face.drawing.label.filter(|l| l.height as f32 * scale * 0.8 >= 6.5) {
                Some(label) => Word {
                    text: device.name.clone(),
                    at: face.at(label.x as f32, (label.y + label.height * 0.8) as f32),
                    across,
                    down,
                    size: (label.height as f32 * 0.8).min(12.),
                    most: label.width as f32,
                    pen: Pen::Sans,
                },
                None => {
                    // As large as it takes to read, and no larger than fits.
                    let size = (9. / scale).clamp(12., 25.);
                    let half = unit.slot.width != nexmap_rack::Width::Full;
                    let most = face.drawing.width * if half { 0.8 } else { 0.42 };
                    let (x, y) = (21., (UNIT / 2.).min(face.drawing.height / 2.));
                    let wide = write(&device.name, Pen::Sans, most / size, |_| {}) * size;
                    if wide <= 0. {
                        continue;
                    }
                    let (top, foot) = (y - size * 0.72, y + size * 0.72);
                    let patch = [
                        face.at(x - 4., top),
                        face.at(x + wide + 5., top),
                        face.at(x + wide + 5., foot),
                        face.at(x - 4., foot),
                    ];
                    self.shape(self.c.material(Material::Plate).opacity(0.95), &patch);
                    Word {
                        text: device.name.clone(),
                        at: face.at(x, y + size * 0.36),
                        across,
                        down,
                        size,
                        most,
                        pen: Pen::Sans,
                    }
                }
            };
            let dark = self.failure.is_some_and(|(f, _)| f.dark.contains_key(&unit.id));
            if dark { lost.push(word) } else { words.push(word) }
        }
        for (words, colour) in [(words, self.c.ink), (lost, self.c.bad)] {
            if !words.is_empty() {
                self.words(colour, &words);
            }
        }
    }

    /// The sides of the units in a column, with the rails they slide on.
    fn flanks(&mut self, flanks: &[Flank], sheet: &Sheet) {
        let scene = self.scene;
        let x = sheet.area.min.x;
        let scale = self.frame.nearest_scale(&sheet.area);
        let base = self.tone(Stuff::Gear, usize::from(sheet.positive));
        let quad = |y: (f32, f32), z: (f32, f32)| {
            [v3(x, y.0, z.0), v3(x, y.0, z.1), v3(x, y.1, z.1), v3(x, y.1, z.0)]
        };
        for flank in flanks {
            let dark = self.failure.filter(|(f, _)| scene.is_dark(flank.unit, f));
            let colour = dark.map_or(base, |(_, t)| mix(base, self.c.page, 0.6 * t));
            self.shape(colour, &quad((flank.low.y, flank.high.y), (flank.low.z, flank.high.z)));
        }
        if !self.scene.look.tints.is_empty() {
            for flank in flanks {
                let id = self.scene.room.units.get(flank.unit as usize).map(|u| &u.id);
                if let Some(tint) = id.and_then(|id| self.scene.look.tints.get(id)) {
                    let corners = quad((flank.low.y, flank.high.y), (flank.low.z, flank.high.z));
                    self.shape(tint.opacity(0.16), &corners);
                }
            }
        }
        let long = |f: &&Flank| f.high.z - f.low.z > 420.;
        if scale * UNIT > 7. {
            let rail = shift(base, if self.c.dark { 0.05 } else { -0.05 });
            for flank in flanks.iter().filter(long) {
                let y = flank.low.y + UNIT * 0.5;
                self.shape(rail, &quad((y - 9., y + 9.), (flank.low.z + 14., flank.high.z - 10.)));
            }
        }
        if scale * UNIT > 16. && !self.scene.moving {
            let vent = shift(base, if self.c.dark { -0.05 } else { -0.13 });
            for flank in flanks.iter().filter(|f| f.high.z - f.low.z > 160.) {
                let (low, high) = (flank.low.y + 8., flank.high.y - 8.);
                for i in 0..7 {
                    let z = flank.high.z - 46. - i as f32 * 11.;
                    self.shape(vent, &quad((low, high), (z - 5., z)));
                }
            }
        }
        let edge = mix(base, self.c.frame_line, 0.85);
        if scale * UNIT > 6. * scene.thrift {
            for f in flanks {
                // The top of one is the foot of the next, so two lines do.
                self.line(edge, v3(x, f.low.y, f.low.z), v3(x, f.low.y, f.high.z), 1.);
                self.line(edge, v3(x, f.low.y, f.low.z), v3(x, f.high.y, f.low.z), 1.);
            }
        }
    }

    // ---- the cabinet's own marks -----------------------------------------

    /// Three square holes to a unit, as on a real post.
    fn holes(&mut self, units: i32, sheet: &Sheet) {
        let b = sheet.area;
        if self.frame.nearest_scale(&b) * UNIT < 13. {
            return;
        }
        let z = b.min.z;
        let x = (b.min.x + b.max.x) / 2.;
        for unit in 0..units {
            let y = b.min.y + unit as f32 * UNIT;
            if !self.frame.may_see(&Box3 { min: v3(x - 5., y, z), max: v3(x + 5., y + UNIT, z) }) {
                continue;
            }
            for hole in [6.35, 22.2, 38.1] {
                let y = y + hole;
                self.shape(
                    self.c.hole,
                    &[
                        v3(x - 4.75, y - 4.75, z),
                        v3(x + 4.75, y - 4.75, z),
                        v3(x + 4.75, y + 4.75, z),
                        v3(x - 4.75, y + 4.75, z),
                    ],
                );
            }
        }
    }

    fn numbers(&mut self, units: i32, sheet: &Sheet) {
        let b = sheet.area;
        let scale = self.frame.nearest_scale(&b);
        let every = match scale {
            s if s * 8.5 >= 5.5 => 1,
            s if s * 14. >= 5. => 5,
            _ => return,
        };
        let size = if every == 1 { 8.5 } else { 12. };
        let across = v3(if sheet.positive { 1. } else { -1. }, 0., 0.);
        let start = if sheet.positive { b.min.x } else { b.max.x };
        let words: Vec<Word> = (1..=units)
            .filter(|u| u % every == 0 || *u == 1)
            .map(|unit| {
                let text = unit.to_string();
                let wide = write(&text, Pen::Mono, 10., |_| {}) * size;
                let middle = b.min.y + (unit as f32 - 0.5) * UNIT;
                let x = start + across.x * ((b.max.x - b.min.x) - wide) / 2.;
                Word {
                    text,
                    at: v3(x, middle - size * 0.36, b.min.z),
                    across,
                    down: v3(0., -1., 0.),
                    size,
                    most: 100.,
                    pen: Pen::Mono,
                }
            })
            .filter(|w| self.frame.may_see(&Box3 { min: w.at, max: w.at }.grown(20.)))
            .collect();
        if !words.is_empty() {
            self.words(self.c.muted, &words);
        }
    }

    /// Pixels to a millimetre on a rack's plaque, or nothing when it is too far
    /// away to be read.
    fn plaque_scale(&self, rack: usize) -> Option<f32> {
        let b = self.scene.room.racks.get(rack).filter(|r| r.turn.is_none())?.bounds;
        let z = if self.frame.eye.z > b.middle().z { b.max.z } else { b.min.z };
        let scale = self.frame.scale_at(self.frame.look(v3(b.middle().x, b.max.y, z)).z.max(NEAR));
        (scale >= 0.24).then_some(scale)
    }

    /// The rack's name along the roof, with how full it is.
    fn plaque(&mut self, rack: usize, sheet: &Sheet) {
        let b = sheet.area;
        let height = b.max.y - b.min.y;
        let size = height * 0.6;
        let Some(scale) = self.plaque_scale(rack) else { return };
        let Some(model) = self.scene.floor.rack(rack) else { return };
        let across = v3(if sheet.positive { 1. } else { -1. }, 0., 0.);
        let (start, end) = if sheet.positive { (b.min.x, b.max.x) } else { (b.max.x, b.min.x) };
        let base = b.min.y + (height - size * 0.72) / 2.;
        let down = v3(0., -1., 0.);
        let name = Word {
            text: model.name.clone(),
            at: v3(start, base, b.min.z),
            across,
            down,
            size,
            most: (b.max.x - b.min.x) * 0.55,
            pen: Pen::Sans,
        };
        let active = self.scene.look.active == Some(rack);
        self.words(if active { self.c.ink } else { mix(self.c.muted, self.c.ink, 0.3) }, &[name]);
        let Some(report) = self.scene.work.and_then(|w| w.analysis.rack(model.id.as_str())) else { return };
        let small = height * 0.38;
        if scale * small < 5.5 {
            return;
        }
        let budget = &report.budget;
        let mut text = format!("{}/{}U", budget.used, budget.height);
        if budget.watts > 0. {
            text += &format!(" · {}", kilowatts(budget.watts));
        }
        let wide = write(&text, Pen::Mono, 100., |_| {}) * small;
        let at = v3(end - across.x * wide, base, b.min.z);
        self.words(self.c.muted, &[Word { text, at, across, down, size: small, most: 1e4, pen: Pen::Mono }]);
    }

    // ---- cables ----------------------------------------------------------

    /// Draws the cables that wait.
    fn hang(&mut self) {
        if !self.waiting.is_empty() {
            let mut lines = std::mem::take(&mut self.waiting);
            // Back together, now that nothing goes between them.
            lines.sort_by(|a, b| (a.cord, a.plug).cmp(&(b.cord, b.plug)).then(a.from.total_cmp(&b.from)));
            self.cables(lines.iter().copied());
            lines.clear();
            self.waiting = lines;
        }
    }

    /// Draws cables that are not hidden by each other in any way that matters.
    /// `lines` must have the pieces of one cable in a row to have them joined.
    fn cables<'l>(&mut self, lines: impl ExactSizeIterator<Item = &'l Line>) {
        let step = if self.scene.moving { 2.6 * self.scene.thrift } else { 1.8 };
        // Points in the picture with half the width there, run after run.
        let mut spots: Vec<(f32, f32, f32)> = Vec::with_capacity(lines.len() * 12);
        let mut drawn: Vec<Run> = Vec::with_capacity(lines.len());
        let mut last: Option<(&Line, V3)> = None;
        for line in lines {
            let own: f32 = line.points.windows(2).map(|p| (p[1] - p[0]).length()).sum();
            // Goes on from the piece before when it starts where that one ended.
            let joins = last.is_some_and(|(before, end)| {
                before.cord == line.cord
                    && !line.plug
                    && !before.plug
                    && line.points.first().is_some_and(|p| (*p - end).length() < 0.05)
            });
            last = line.points.last().map(|p| (line, *p));
            let from = match drawn.last_mut() {
                Some(run) if joins => {
                    run.own += own;
                    run.from
                }
                _ => {
                    let from = spots.len();
                    let run =
                        Run { cord: line.cord, plug: line.plug, before: line.from, own, from, to: from };
                    drawn.push(run);
                    from
                }
            };
            for (i, point) in line.points.iter().enumerate() {
                let p = self.frame.look(*point);
                if p.z < NEAR {
                    continue;
                }
                let (x, y) = self.frame.place(p);
                let half = line.radius * self.frame.scale_at(p.z);
                if line.plug && half < 0.8 {
                    break;
                }
                let spot = (x, y, half.max(0.55));
                // Bends need fewer points when they are small.
                let near = |l: &(f32, f32, f32)| (l.0 - x).hypot(l.1 - y) < step;
                match spots.get(from..).and_then(<[_]>::last) {
                    Some(l) if near(l) => {
                        // The end has to be where it is, so it takes the place of
                        // the point before.
                        if i + 1 == line.points.len() && spots.len() > from + 1 {
                            spots.pop();
                            spots.push(spot);
                        }
                    }
                    _ => spots.push(spot),
                }
            }
            if let Some(run) = drawn.last_mut() {
                run.to = spots.len();
            }
        }
        let (w, h) = (self.frame.width + 40., self.frame.height + 40.);
        drawn.retain(|run| {
            let points = spots.get(run.from..run.to).unwrap_or_default();
            points.len() > 1 && points.iter().any(|s| s.0 > -40. && s.1 > -40. && s.0 < w && s.1 < h)
        });
        let kinds = self.kinds.clone();
        let kind =
            |run: &Run| kinds.get(run.cord as usize).copied().unwrap_or((Family::Unknown, Shown::Full));
        let cords = self.cords.clone();
        let tone = |run: &Run| cords.get(run.cord as usize).copied();
        let key = |run: &Run| {
            tone(run).map_or(0, |(c, _)| {
                ((c.h * 255.) as u32) << 16 | ((c.s * 255.) as u32) << 8 | (c.l * 255.) as u32
            })
        };
        let (mut live, mut rest): (Vec<_>, Vec<_>) =
            drawn.into_iter().partition(|r| tone(r).is_some_and(|(_, lit)| lit.is_some()));
        rest.retain(|r| kind(r).1 != Shown::Hidden);
        // One colour at a time, plugs over cables.
        rest.sort_by_key(|r| (kind(r).1 as u8, key(r), kind(r).0, r.plug));
        let mut group = rest.as_slice();
        while let Some(first) = group.first() {
            let own = key(first);
            let what = kind(first);
            let count = group.iter().take_while(|r| key(r) == own && kind(r) == what).count();
            let (these, others) = group.split_at(count);
            group = others;
            let Some((colour, _)) = tone(first) else { continue };
            if self.busy || what.1 == Shown::Faint {
                let faint = mix(self.c.deep, colour, 0.3).opacity(0.45);
                for run in these {
                    self.tube(faint, spots.get(run.from..run.to).unwrap_or_default(), 0., 1., f32::INFINITY);
                }
                continue;
            }
            let least = if self.scene.moving { 1.2 } else { 0.9 };
            let thick = these.iter().filter_map(|r| spots.get(r.from)).any(|s| s.2 > least);
            if thick {
                let edge = shift(colour, if self.c.dark { -0.2 } else { -0.17 });
                for run in these {
                    self.tube(edge, spots.get(run.from..run.to).unwrap_or_default(), 0., 1., f32::INFINITY);
                }
            }
            for run in these {
                let share = if run.plug {
                    0.86
                } else if thick {
                    0.68
                } else {
                    1.
                };
                // The metal ends of some kinds are bare.
                let bare = run.plug && matches!(form(what.0).plug, Plug::Metal | Plug::Flat | Plug::Round);
                let colour = match run.plug {
                    true if bare => self.c.material(Material::Cage),
                    true => shift(colour, -0.07),
                    false => colour,
                };
                self.tube(colour, spots.get(run.from..run.to).unwrap_or_default(), 0., share, f32::INFINITY);
            }
            // The lines along each that say what it is.
            if thick && !self.scene.moving {
                for stripe in form(what.0).stripes {
                    let ink = stripe_colour(stripe, colour);
                    for run in these.iter().filter(|r| !r.plug) {
                        let run = spots.get(run.from..run.to).unwrap_or_default();
                        if run.first().is_some_and(|s| s.2 * 2. * stripe.share as f32 > 0.7) {
                            self.tube(ink, run, stripe.aside as f32, stripe.share as f32, f32::INFINITY);
                        }
                    }
                }
            }
            // A thin line of light along the upper side of each.
            if thick && !self.scene.moving {
                let light = shift(colour, 0.16);
                for run in these.iter().filter(|r| !r.plug) {
                    let run = spots.get(run.from..run.to).unwrap_or_default();
                    if run.first().is_some_and(|s| s.2 > 2.2) {
                        self.tube(light, run, -0.34, 0.16, f32::INFINITY);
                    }
                }
            }
        }
        live.sort_by_key(|r| (r.plug, r.cord));
        for piece in live {
            let Some((colour, Some(reach))) = tone(&piece) else { continue };
            let run: Vec<_> = spots
                .get(piece.from..piece.to)
                .unwrap_or_default()
                .iter()
                .map(|s| (s.0, s.1, s.2.max(1.1)))
                .collect();
            let glow: Vec<_> = run.iter().map(|s| (s.0, s.1, s.2 + 3.2)).collect();
            // The light has come this far along the piece.
            let share = ((reach - piece.before) / piece.own.max(1.)).clamp(0., 1.);
            let long: f32 = run.windows(2).map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1)).sum();
            if share > 0. {
                self.tube(mix(self.c.page, self.c.spark, 0.62), &glow, 0., 1., long * share + 0.01);
            }
            self.tube(shift(colour, if self.c.dark { -0.2 } else { -0.17 }), &run, 0., 1., f32::INFINITY);
            self.tube(colour, &run, 0., 0.7, f32::INFINITY);
        }
    }

    /// Fills a line that gets wider and narrower, as something round does in
    /// perspective. `aside` moves it across its own width.
    fn tube(&mut self, colour: Hsla, spots: &[(f32, f32, f32)], aside: f32, share: f32, most: f32) {
        let lap = if share < 1. { 0.5 } else { 0.1 };
        let count = spots.len();
        if count < 2 {
            return;
        }
        // Which way it goes at each point, from the points either side.
        let along = |i: usize| {
            let (a, b) = (spots[i.saturating_sub(1)], spots[(i + 1).min(count - 1)]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let long = dx.hypot(dy).max(1e-4);
            (dx / long, dy / long)
        };
        let mut gentle = true;
        let mut way = along(0);
        let (mut left, mut right) = std::mem::take(&mut self.sides);
        left.clear();
        right.clear();
        let mut gone = 0.;
        for i in 0..count {
            let (mut x, mut y, half) = spots[i];
            let next = along(i);
            gentle &= way.0 * next.0 + way.1 * next.1 > 0.2;
            way = next;
            if i > 0 {
                let before = spots[i - 1];
                let step = (x - before.0).hypot(y - before.1);
                if gone + step > most {
                    let t = ((most - gone) / step.max(1e-4)).clamp(0., 1.);
                    (x, y) = (before.0 + (x - before.0) * t, before.1 + (y - before.1) * t);
                    gone = f32::INFINITY;
                } else {
                    gone += step;
                }
            }
            // A little over its ends, so that pieces of one cable meet.
            let over = if i == 0 {
                -lap
            } else if i == count - 1 {
                lap
            } else {
                0.
            };
            let (x, y) = (x + way.0 * over, y + way.1 * over);
            // Up is the lit side, whichever way the cable runs.
            let up = if way.0 >= 0. { 1. } else { -1. };
            let normal = (-way.1, way.0);
            let (x, y) = (x + normal.0 * aside * half * up, y + normal.1 * aside * half * up);
            let half = half * share;
            left.push((x + normal.0 * half, y + normal.1 * half));
            right.push((x - normal.0 * half, y - normal.1 * half));
            if gone == f32::INFINITY {
                break;
            }
        }
        if gentle {
            left.extend(right.iter().rev());
            self.ink.fill(colour, &left);
        } else {
            // Sharp turns would fold a single outline over itself.
            for i in 1..left.len() {
                self.ink.fill(colour, &[left[i - 1], left[i], right[i], right[i - 1]]);
            }
        }
        self.sides = (left, right);
    }

    // ---- what the person is doing ----------------------------------------

    /// What is under the pointer or in the hand. It is in front of everything:
    /// it could not be pointed at otherwise.
    fn pointer(&mut self) {
        let scene = self.scene;
        let look = scene.look;
        if let Some(Hit::Device(id)) = &look.hover
            && !look.selection.contains(id)
            && let Some(unit) = scene.room.units.iter().find(|u| u.id == *id)
        {
            let rack = scene.room.racks.get(unit.rack as usize);
            let edge = self.c.ink.opacity(0.6);
            rack.into_iter().for_each(|rack| self.within(rack, |me| me.boxed(&scene.whole(unit), edge, 1.2)));
        }
        if let Some(Hit::Port(port)) = &look.hover {
            let ok = scene.wire.as_ref().is_none_or(|(.., ok)| *ok);
            let colour = if ok { self.c.spark } else { self.c.bad };
            let place = scene.room.port(&scene.floor.document, port);
            if let Some(rack) = place.and_then(|p| scene.room.racks.get(p.rack)) {
                self.within(rack, |me| me.port_ring(port, None, colour));
            }
        }
        for ghost in &look.ghosts {
            let Some(b) = scene.room.slot(&scene.floor.document, ghost.rack, &ghost.slot) else { continue };
            let Some(rack) = scene.room.racks.get(ghost.rack) else { continue };
            let colour = if ghost.fits { self.c.spark } else { self.c.bad };
            self.within(rack, |me| {
                me.filled(&b, colour);
                me.boxed(&b, colour, 2.);
            });
            let front = b.middle().with(2, if look.side == Side::Front { b.max.z } else { b.min.z });
            if let Some(at) = self.frame.project(rack.out(front)) {
                self.tags.push(Tag {
                    text: ghost.label.to_string(),
                    at,
                    size: 12.,
                    colour,
                    mono: false,
                    ground: Some(self.c.page.opacity(0.92)),
                });
            }
        }
        self.wire();
    }

    /// Outlines and lights that belong to one rack. Nearer racks cover them.
    fn marks(&mut self, index: usize) {
        let scene = self.scene;
        let look = scene.look;
        let Some(rack) = scene.room.racks.get(index) else { return };
        self.free_slots(rack, index);
        for number in rack.units.clone() {
            let Some(unit) = scene.room.units.get(number as usize) else { continue };
            let chosen = look.selection.contains(&unit.id);
            let (colour, width) = if chosen {
                (self.c.spark, 2.)
            } else if look.found.contains(&unit.id) {
                (self.c.warning, 1.6)
            } else {
                continue;
            };
            self.boxed(&scene.whole(unit), colour, width);
        }
        if let Some(trace) = &look.trace {
            for port in &trace.ports {
                self.port_ring(port, Some(index), self.c.spark);
            }
        }
    }

    /// From far off the plaque cannot be read, so the name floats above.
    fn name_above(&mut self, index: usize) {
        let scene = self.scene;
        let look = scene.look;
        let Some(rack) = scene.room.racks.get(index) else { return };
        let b = rack.bounds;
        let scale = self.frame.scale_at(self.frame.look(b.middle()).z.max(NEAR));
        let named = self.plaque_scale(index).is_some();
        let above = b.middle().with(1, b.max.y);
        let wide = scale * (b.max.x - b.min.x);
        let active = look.active == Some(index);
        // From the side no plaque faces this way.
        let away = self.frame.eye - b.middle();
        let sideways = away.z.abs() < away.x.abs() * 0.3;
        if (sideways || !named)
            && (wide > 40. || active)
            && let (Some(model), Some((x, y))) = (scene.floor.rack(index), self.frame.project(above))
        {
            let most = (wide / 6.) as usize;
            let name: String =
                if active { model.name.clone() } else { model.name.chars().take(most.max(6)).collect() };
            self.tags.push(Tag {
                text: name,
                at: (x, y - 14.),
                size: 11.,
                colour: if active { self.c.ink } else { self.c.muted },
                mono: false,
                ground: Some(self.c.page.opacity(0.8)),
            });
        }
    }

    /// The faces of a box that can be seen, one by one.
    fn seen_faces(&self, b: &Box3) -> Vec<[V3; 4]> {
        let eye = self.frame.eye;
        (0..6)
            .filter_map(|face| {
                let (axis, high) = (face / 2, face % 2 == 1);
                let at = if high { b.max } else { b.min }.on(axis);
                let seen = if high { eye.on(axis) > at } else { eye.on(axis) < at };
                seen.then(|| side_of(b, axis, at))
            })
            .collect()
    }

    fn boxed(&mut self, b: &Box3, colour: Hsla, width: f32) {
        for face in self.seen_faces(b) {
            self.outline(colour, &face, width);
        }
    }

    fn filled(&mut self, b: &Box3, colour: Hsla) {
        for (i, face) in self.seen_faces(b).into_iter().enumerate() {
            // Different enough to be separate paths, so that faces read apart.
            self.shape(self.c.page.opacity(0.5 + i as f32 * 0.02), &face);
            self.shape(colour.opacity(0.24 + i as f32 * 0.05), &face);
        }
    }

    /// Lights every run of units that would take what is being placed.
    fn free_slots(&mut self, rack: &RackSolid, index: usize) {
        let look = self.scene.look;
        let Some((span, fixing, lit)) = &look.lit else { return };
        let Some(starts) = lit.get(index) else { return };
        let front = look.side == Side::Front;
        let z = if front { 1. } else { -rack.post - 1. };
        let across = match fixing {
            Fixing::Rail => (rack.own.min.x + 5., rack.own.max.x - 5.),
            Fixing::Rack => (rack.own.min.x + rack.panel, rack.own.max.x - rack.panel),
        };
        let mut left = 0;
        let covered: Vec<bool> = starts
            .iter()
            .map(|start| {
                left = if *start { (*span).max(1) } else { left - 1 }.max(0);
                left > 0
            })
            .collect();
        let mut from = 0;
        while let Some(start) = covered.iter().skip(from).position(|c| *c).map(|n| n + from) {
            let end = covered.iter().skip(start).position(|c| !c).map_or(covered.len(), |n| n + start);
            // Also in a rack that hangs above the floor.
            let first = rack.own.min.y + 60.;
            let (low, high) = (first + start as f32 * UNIT, first + end as f32 * UNIT);
            let corners =
                [v3(across.0, low, z), v3(across.1, low, z), v3(across.1, high, z), v3(across.0, high, z)];
            self.shape(self.c.spark.opacity(if self.c.dark { 0.2 } else { 0.15 }), &corners);
            self.outline(self.c.spark.opacity(0.6), &corners, 1.);
            from = end;
        }
    }

    fn port_ring(&mut self, at: &PortRef, rack: Option<usize>, colour: Hsla) {
        let scene = self.scene;
        let Some(place) =
            scene.room.port(&scene.floor.document, at).filter(|p| rack.is_none_or(|r| p.rack == r))
        else {
            return;
        };
        // Only from the side it faces.
        if (self.frame.eye.z - place.at.z) * place.out <= 0. {
            return;
        }
        let Some(face) = scene.room.faces.get(place.face as usize) else { return };
        let Some(port) = face.drawing.ports.iter().find(|p| p.id == at.iface_id) else { return };
        let r = port.rect;
        let (x, y, w, h) = (r.x as f32, r.y as f32, r.width as f32, r.height as f32);
        let corners = [
            face.at(x - 1., y - 1.),
            face.at(x + w + 1., y - 1.),
            face.at(x + w + 1., y + h + 1.),
            face.at(x - 1., y + h + 1.),
        ];
        self.outline(colour, &corners, 2.);
    }

    /// A cable in the hand hangs a little.
    fn wire(&mut self) {
        let scene = self.scene;
        let Some((from, to, _)) = &scene.wire else { return };
        let at = |port: &PortRef| scene.room.port_in_room(&scene.floor.document, port);
        let Some(start) = at(from).and_then(|at| self.frame.project(at)) else { return };
        let end = match &scene.look.hover {
            Some(Hit::Port(port)) => at(port).and_then(|p| self.frame.project(p)).unwrap_or(*to),
            _ => *to,
        };
        let sag = (end.0 - start.0).abs().min(300.) * 0.18 + 14.;
        let by = ((start.0 + end.0) / 2., start.1.max(end.1) + sag);
        let curve = |half: f32| -> Vec<(f32, f32, f32)> {
            (0..=22)
                .map(|i| {
                    let t = i as f32 / 22.;
                    let mix =
                        |a: f32, b: f32, c: f32| (1. - t) * (1. - t) * a + 2. * t * (1. - t) * b + t * t * c;
                    (mix(start.0, by.0, end.0), mix(start.1, by.1, end.1), half)
                })
                .collect()
        };
        self.tube(self.c.spark.opacity(0.3), &curve(3.6), 0., 1., f32::INFINITY);
        self.tube(scene.look.wire_colour, &curve(1.6), 0., 1., f32::INFINITY);
        for at in [start, end] {
            let dot: Vec<P2> =
                CIRCLE.iter().map(|(x, y)| (at.0 + (x - 0.5) * 9., at.1 + (y - 0.5) * 9.)).collect();
            self.ink.fill(self.c.spark, &dot);
        }
    }
}

/// A stretch of one cable in the picture.
struct Run {
    cord: u32,
    plug: bool,
    /// How much of the cable comes before it, and how much this is.
    before: f32,
    own: f32,
    /// Its points.
    from: usize,
    to: usize,
}

/// Something written on a surface.
struct Word {
    text: String,
    at: V3,
    across: V3,
    down: V3,
    size: f32,
    /// The widest it may be.
    most: f32,
    pen: Pen,
}

/// Twelve points round a circle in a square of one.
const CIRCLE: [(f32, f32); 12] = [
    (0.5, 0.),
    (0.75, 0.067),
    (0.933, 0.25),
    (1., 0.5),
    (0.933, 0.75),
    (0.75, 0.933),
    (0.5, 1.),
    (0.25, 0.933),
    (0.067, 0.75),
    (0., 0.5),
    (0.067, 0.25),
    (0.25, 0.067),
];

/// One side of a box.
fn side_of(b: &Box3, axis: usize, at: f32) -> [V3; 4] {
    let (l, h) = (b.min, b.max);
    match axis {
        0 => [v3(at, l.y, l.z), v3(at, l.y, h.z), v3(at, h.y, h.z), v3(at, h.y, l.z)],
        1 => [v3(l.x, at, l.z), v3(h.x, at, l.z), v3(h.x, at, h.z), v3(l.x, at, h.z)],
        _ => [v3(l.x, l.y, at), v3(h.x, l.y, at), v3(h.x, h.y, at), v3(l.x, h.y, at)],
    }
}

/// The floor under a box and some way round it, with its corners rounded.
fn rounded_floor(b: &Box3, grow: f32) -> Vec<V3> {
    let mut out = Vec::with_capacity(16);
    for (x, z, start) in
        [(b.max.x, b.max.z, 0), (b.min.x, b.max.z, 1), (b.min.x, b.min.z, 2), (b.max.x, b.min.z, 3)]
    {
        for step in 0..4 {
            let turn = (start as f32 + step as f32 / 3.) * std::f32::consts::FRAC_PI_2;
            out.push(v3(x + turn.cos() * grow, 0., z + turn.sin() * grow));
        }
    }
    out
}
