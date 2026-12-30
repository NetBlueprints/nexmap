//! Builds the solids from a document: cabinets, gear with its faces, managers,
//! trays, and the cables between them.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use nexmap_model::{Device, Document, Id, PortRef, PostType, Rack, Rect};

use super::{
    Box3, Frame, Order, Piece, Seat, Turn, V3,
    route::{CABLE_ROOM, Cord, Line, Lines, TRAY_CROSSING, routes},
    v3,
};
use crate::{
    Fleet,
    faceplate::{Detail, Faceplate, Led, Light, Material, Part, Port, face},
    gear::{Side, Width, is_cable_manager},
    layout::{
        CABINET_END_MM, OFF_WALL_MM, PANEL_MM, Row, STRIP_MM, UNIT_MM, bracket_length, drawn_depth,
        frame_height, hanging, slot_rect,
    },
    mounting,
    parts::own_side,
    placement::{Fixing, Slot, height_of},
};

/// How thick a layer of cables is.
pub const CORD_LAYER_MM: f32 = 6.;

/// From the gear's front to the front of the cabinet, and the same behind. The cables and
/// their rings have room behind its corners.
const FRONT: f32 = 112.;
const BEHIND: f32 = 112.;
/// The height of the cabinet's roof and base.
const CAP: f32 = 50.;
const FOOT: f32 = 18.;
/// The mounting flange outside a unit's body.
const EAR: f32 = 16.2;
/// Room between a sheet and the solid it lies on.
const LIFT: f32 = 2.;
/// Mounting depth of a cabinet nobody measured.
const DEPTH: f32 = 740.;
const TRAY_ABOVE: f32 = 190.;
/// From the gear in an open frame to the wall it is on.
const WALL_FRAME: f32 = 60.;

/// What a solid is, for choosing its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stuff {
    Frame,
    Post,
    /// The body of a unit.
    Gear,
    /// The rings of a cable manager.
    Ring,
    Tray,
    /// Can be taken off.
    Panel,
    Door,
}

/// A solid box.
#[derive(Clone, Debug)]
pub struct Block {
    pub bounds: Box3,
    pub stuff: Stuff,
    /// Which faces to draw: 1 and 2 for low and high x, then y, then z.
    pub faces: u8,
    /// The first unit it is the body of, and how many are stacked in it.
    pub units: Option<(u32, u32)>,
}

/// Something flat, lying on a solid.
#[derive(Clone, Debug)]
pub struct Sheet {
    pub axis: usize,
    /// Which way it faces along its axis.
    pub positive: bool,
    pub area: Box3,
    pub art: Art,
}

impl Sheet {
    /// Whether it can be seen from a point.
    pub fn faces(&self, eye: V3) -> bool {
        let at = self.area.min.on(self.axis);
        if self.positive { eye.on(self.axis) > at } else { eye.on(self.axis) < at }
    }
}

#[derive(Clone, Debug)]
pub enum Art {
    /// Faces of gear, by their place in [`Room::faces`].
    Faces(Arc<[u32]>),
    /// The sides of the units in a column.
    Flanks(Arc<[Flank]>),
    /// The holes of a mounting post, from the first unit up.
    Holes { units: i32 },
    /// Unit numbers up a corner of the cabinet.
    Numbers { units: i32 },
    /// The rack's name along the roof.
    Plaque,
}

/// The side of a unit's body, on a sheet facing sideways.
#[derive(Clone, Copy, Debug)]
pub struct Flank {
    pub unit: u32,
    pub low: V3,
    pub high: V3,
}

#[derive(Clone, Debug)]
pub enum Thing {
    Block(Block),
    Sheet(Sheet),
    Cords(Vec<Line>),
}

impl Piece for Thing {
    fn bounds(&self) -> Box3 {
        match self {
            Self::Block(b) => b.bounds,
            Self::Sheet(s) => s.area,
            Self::Cords(lines) => {
                let all = lines.iter().map(Line::bounds).reduce(|a, b| a.with(&b));
                all.unwrap_or(Box3 { min: V3::default(), max: V3::default() })
            }
        }
    }

    fn split(self, axis: usize, at: f32) -> (Option<Self>, Option<Self>) {
        let halves =
            |b: Box3| (Box3 { max: b.max.with(axis, at), ..b }, Box3 { min: b.min.with(axis, at), ..b });
        match self {
            Self::Block(b) => {
                let (low, high) = halves(b.bounds);
                // The new faces are inside the solid, so nobody sees them.
                let low = Block { bounds: low, faces: b.faces & !(2 << (2 * axis)), ..b };
                let high = Block { bounds: high, faces: b.faces & !(1 << (2 * axis)), ..b };
                (Some(Self::Block(low)), Some(Self::Block(high)))
            }
            Self::Sheet(s) => {
                let (low, high) = halves(s.area);
                let other = Sheet { area: high, ..s.clone() };
                (Some(Self::Sheet(Sheet { area: low, ..s })), Some(Self::Sheet(other)))
            }
            Self::Cords(lines) => {
                let (low, high) = Lines(lines).split(axis, at);
                (low.map(|l| Self::Cords(l.0)), high.map(|l| Self::Cords(l.0)))
            }
        }
    }

    fn is_loose(&self) -> bool {
        matches!(self, Self::Cords(_))
    }

    fn layer(&self) -> f32 {
        if self.is_loose() { CORD_LAYER_MM } else { f32::INFINITY }
    }

    fn count(&self) -> usize {
        if let Self::Cords(lines) = self { lines.len() } else { 1 }
    }

    fn cuts(&self, axis: usize, at: f32) -> usize {
        match self {
            Self::Cords(lines) => lines.iter().map(|l| l.cuts(axis, at)).sum(),
            _ => {
                let b = self.bounds();
                usize::from(b.min.on(axis) < at && b.max.on(axis) > at)
            }
        }
    }
}

/// Rectangles of one material that do not hide each other.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// Layers with a higher step lie on top of those with a lower one.
    pub step: u8,
    pub material: Material,
    /// Left, top, width, height and corner radius.
    pub shapes: Vec<[f32; 5]>,
}

/// A face taken apart so that many can be drawn together: everything of one
/// step and material, on every unit of a rack, is one shape.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    pub full: Vec<Layer>,
    /// The same with rows of ports and slots joined, for when the gaps between
    /// them are too small to see.
    pub mid: Vec<Layer>,
    pub low: Vec<Layer>,
    pub leds: Vec<Led>,
    pub ports: Vec<Port>,
    pub label: Option<Rect>,
    pub width: f32,
    pub height: f32,
}

/// The most steps a drawing has.
const STEPS: u8 = 12;

fn layers(parts: impl Iterator<Item = Part>) -> Vec<Layer> {
    let mut layers: Vec<Layer> = Vec::new();
    for part in parts {
        let r = part.rect;
        let shape = [r.x as f32, r.y as f32, r.width as f32, r.height as f32, part.radius as f32];
        let over = |o: &[f32; 5]| {
            o[0] < shape[0] + shape[2]
                && shape[0] < o[0] + o[2]
                && o[1] < shape[1] + shape[3]
                && shape[1] < o[1] + o[3]
        };
        // One step above the highest thing it lies on.
        let under = layers.iter().filter(|l| l.shapes.iter().any(over));
        let step = under.map(|l| l.step + 1).max().unwrap_or(0).min(STEPS - 1);
        match layers.iter_mut().find(|l| l.step == step && l.material == part.material) {
            Some(layer) => layer.shapes.push(shape),
            None => layers.push(Layer { step, material: part.material, shapes: vec![shape] }),
        }
    }
    layers.sort_by_key(|l| l.step);
    layers
}

/// Joins neighbours in a row that are alike and no more than `gap` apart.
fn joined(rects: impl Iterator<Item = Rect>, gap: f64) -> Vec<Rect> {
    let mut rects: Vec<Rect> = rects.collect();
    rects.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    let mut out: Vec<Rect> = Vec::new();
    for r in rects {
        match out.last_mut() {
            Some(last)
                if (last.y - r.y).abs() < 0.01
                    && (last.height - r.height).abs() < 0.01
                    && r.x - last.x - last.width <= gap =>
            {
                last.width = r.x + r.width - last.x;
            }
            _ => out.push(r),
        }
    }
    out
}

/// A face as it looks from a few steps back.
fn mid(face: &Faceplate) -> Vec<Layer> {
    let is_slot = |p: &Part| p.material == Material::Vent && p.radius > 0. && p.rect.height > p.rect.width;
    let small = |p: &&Part| p.rect.width.min(p.rect.height) >= 1.4;
    let mut parts: Vec<Part> = face.parts.iter().filter(|p| !is_slot(p)).filter(small).copied().collect();
    let slots = joined(face.parts.iter().filter(|p| is_slot(p)).map(|p| p.rect), 4.);
    // Half slot and half metal comes out as this.
    parts.extend(slots.into_iter().map(|rect| Part { rect, material: Material::DriveBay, radius: 0. }));
    let mut bodies: Vec<(Material, Vec<Rect>)> = Vec::new();
    let mut holes = Vec::new();
    for port in &face.ports {
        let [body, hole, _] = port.parts();
        match bodies.iter_mut().find(|(m, _)| *m == body.material) {
            Some((_, all)) => all.push(body.rect),
            None => bodies.push((body.material, vec![body.rect])),
        }
        holes.push(hole);
    }
    for (material, all) in bodies {
        parts.extend(joined(all.into_iter(), 2.6).into_iter().map(|rect| Part {
            rect,
            material,
            radius: 0.,
        }));
    }
    layers(parts.into_iter().chain(holes))
}

impl Drawing {
    pub fn new(full: Faceplate, low: Faceplate) -> Self {
        let ports = full.ports.iter().flat_map(Port::parts);
        Self {
            width: full.width as f32,
            height: full.height as f32,
            mid: mid(&full),
            full: layers(full.parts.iter().copied().chain(ports)),
            low: layers(low.parts.into_iter()),
            leds: full.leds,
            ports: full.ports,
            label: full.label,
        }
    }
}

/// A face in its place. A point of the drawing is at
/// `origin + across * x + down * y`.
#[derive(Clone, Debug)]
pub struct Face {
    pub unit: u32,
    /// The side of the rack it can be seen from.
    pub side: Side,
    pub origin: V3,
    pub across: V3,
    pub down: V3,
    pub drawing: Arc<Drawing>,
    /// Which of its ports have a cable, and which of its lights are on.
    pub used: Vec<bool>,
    pub lit: Vec<bool>,
}

impl Face {
    pub fn at(&self, x: f32, y: f32) -> V3 {
        self.origin + self.across * x + self.down * y
    }

    /// Where a point of its plane is on the drawing.
    fn find(&self, p: V3) -> (f32, f32) {
        let d = p - self.origin;
        (d.dot(self.across) / self.across.dot(self.across), d.dot(self.down) / self.down.dot(self.down))
    }

    /// The middle of a port.
    pub fn port(&self, id: &Id) -> Option<V3> {
        let port = self.drawing.ports.iter().find(|p| p.id == *id)?;
        let at = port.centre();
        Some(self.at(at.x as f32, at.y as f32))
    }
}

/// A mounted device.
#[derive(Clone, Debug)]
pub struct Unit {
    pub id: Id,
    pub rack: u32,
    pub slot: Slot,
    /// Its chassis. The faceplate is wider.
    pub body: Box3,
    /// Its front and its back, by their place in [`Room::faces`].
    pub faces: [u32; 2],
}

/// Where a port is, in its rack as that is built. [`RackSolid::out`] takes it to the room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PortPlace {
    pub at: V3,
    /// 1 when it faces the front of the rack, -1 when it faces the rear.
    pub out: f32,
    pub seat: Seat,
    pub side: Side,
    pub rack: usize,
    pub face: u32,
}

/// One rack.
#[derive(Clone, Debug)]
pub struct RackSolid {
    pub id: Id,
    /// The cabinet with everything in it, where it is in the room.
    pub bounds: Box3,
    /// The same as it is built, upright. Its order, units, faces and ports are given there.
    pub own: Box3,
    /// How it hangs, when that is not upright.
    pub turn: Option<Turn>,
    /// The plane behind all its gear.
    pub rear: f32,
    /// The rear mounting posts.
    pub post: f32,
    /// A frame of posts, with no sides or doors to show.
    pub open: bool,
    /// The face of the wall it hangs on.
    pub wall: Option<f32>,
    /// The left edge of a unit's faceplate, from the left of the cabinet.
    pub panel: f32,
    pub height: i32,
    /// What hides everything behind it, as it is built.
    pub fronts: Vec<Cover>,
    pub sides: Vec<Cover>,
    /// Its roof, its base and its side panels, as it is built.
    pub plain: Vec<(Stuff, Box3)>,
    pub order: Order<Thing>,
    /// Its units in [`Room::units`].
    pub units: std::ops::Range<u32>,
}

impl RackSolid {
    /// Where a point of it is in the room.
    pub fn out(&self, point: V3) -> V3 {
        self.turn.map_or(point, |t| t.out(point))
    }

    /// Where a point of the room is, as it is built.
    pub fn upright(&self, point: V3) -> V3 {
        self.turn.map_or(point, |t| t.upright(point))
    }

    /// A line of sight as it meets the rack as it is built.
    pub fn sight(&self, eye: V3, along: V3) -> (V3, V3) {
        self.turn.map_or((eye, along), |t| (t.upright(eye), t.way_into(along)))
    }

    /// The side of its gear that can be seen from a point of the room, or nothing from
    /// between its fronts and its rears.
    pub fn side_seen(&self, eye: V3) -> Option<Side> {
        let z = self.upright(eye).z;
        if z > 0. { Some(Side::Front) } else { (z < self.rear).then_some(Side::Rear) }
    }

    /// The camera that sees it as it is built.
    pub fn frame(&self, frame: &Frame) -> Frame {
        self.turn.map_or(*frame, |t| t.frame(frame))
    }

    /// How solid a side panel or the frame is drawn, from 0 to 1. One that would fill the picture
    /// with grey is left out, and it goes by what it takes of the picture: the same panel is in
    /// the way from farther off when the camera looks at the other side of the rack. In between
    /// it is see-through, so nothing jumps while the camera turns. One that is in the picture as
    /// a whole hides nothing that a step aside would not show, so it stays. What is left is taken
    /// away by the [veil](Room::veil) of the picture, the large parts first. The frame is the
    /// rack's [own](Self::frame).
    pub fn solidity(&self, stuff: Stuff, part: &Box3, frame: &Frame) -> f32 {
        const FADES: (f32, f32) = (0.34, 0.52);
        if !matches!(stuff, Stuff::Panel | Stuff::Frame) {
            return 1.;
        }
        // Most are far too small, whichever way they are turned.
        let size = part.max - part.min;
        let largest = (size.x * size.y).max(size.y * size.z).max(size.z * size.x);
        let least = if frame.veil > 0. { VEILED.0 } else { FADES.0 };
        if 3. * largest * frame.nearest_scale(part).powi(2) < least * frame.width * frame.height {
            return 1.;
        }
        let (share, seen) = frame.share(part);
        let alone = (1. - along(share, FADES)).max(along(seen, CUT_OFF));
        alone.min(1. - frame.veil * along(share, VEILED))
    }

    /// Whether a part of the rack is so faint that the pointer goes through it.
    pub fn is_open(&self, stuff: Stuff, part: &Box3, frame: &Frame) -> bool {
        self.solidity(stuff, part, frame) < 0.5
    }
}

/// How much of a part, or of several, has to be in the picture for them to count as seen whole.
const CUT_OFF: (f32, f32) = (0.88, 1.);
/// From which share of the picture on a part goes with the others that fill it.
const VEILED: (f32, f32) = (0.03, 0.1);

fn along(at: f32, (from, to): (f32, f32)) -> f32 {
    ((at - from) / (to - from)).clamp(0., 1.)
}

/// A flat part of a rack that nobody sees through: the fronts of gear without a gap between
/// them, or a side panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cover {
    pub axis: usize,
    pub area: Box3,
}

impl Cover {
    /// Whether it hides a point from the eye, and whatever is as close to it as `near`.
    /// What lies between two points that it hides is hidden too.
    pub fn hides(&self, eye: V3, point: V3, near: f32) -> bool {
        let at = self.area.min.on(self.axis);
        let (from, to) = (eye.on(self.axis), point.on(self.axis));
        if (from - at) * (to - at) >= 0. {
            return false;
        }
        let met = eye.lerp(point, (at - from) / (to - from));
        (0..3)
            .filter(|a| *a != self.axis)
            .all(|a| met.on(a) > self.area.min.on(a) + near && met.on(a) < self.area.max.on(a) - near)
    }
}

/// What a line of sight meets first.
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    /// A unit's face, with the place on it.
    Face { face: u32, x: f32, y: f32 },
    /// Some other part of a unit.
    Unit(u32),
    /// The cabinet, or the space inside it.
    Rack(usize),
}

/// What is under a point, and how far away.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceShot {
    pub far: f32,
    pub hit: Hit,
    /// How far away the first solid thing is. The empty space of a rack is none.
    pub wall: f32,
}

/// The room of one area: its floor, with a wall behind the racks.
#[derive(Clone, Debug, PartialEq)]
pub struct AreaFloor {
    pub place: Option<Id>,
    pub name: String,
    pub colour: Option<String>,
    /// From the floor to the top of the walls.
    pub bounds: Box3,
    pub racks: std::ops::Range<usize>,
}

/// How high the walls of a room are drawn.
const ROOM_MM: f32 = 2500.;
/// From the racks to the front of their room, where its name is on the floor.
const FRONT_ROOM: f32 = 620.;

type Art2 = (Arc<Device>, [Arc<Drawing>; 2]);

/// All the racks of a document, standing on one floor.
#[derive(Clone, Debug, Default)]
pub struct Room {
    pub racks: Vec<RackSolid>,
    /// Rooms side by side, when the racks are in areas.
    pub areas: Vec<AreaFloor>,
    pub units: Vec<Unit>,
    pub faces: Vec<Face>,
    pub ports: HashMap<PortRef, PortPlace>,
    pub cords: Vec<Cord>,
    /// The cable trays, and the cables in them.
    pub overhead: Order<Thing>,
    /// Everything overhead is above this.
    pub roof: f32,
    art: HashMap<Id, Art2>,
}

fn box3(x: (f32, f32), y: (f32, f32), z: (f32, f32)) -> Box3 {
    Box3::new(v3(x.0, y.0, z.0), v3(x.1, y.1, z.1))
}

fn block(bounds: Box3, stuff: Stuff) -> Thing {
    Thing::Block(Block { bounds, stuff, faces: 63, units: None })
}

/// Whether hoops stand out from a cable manager. A duct has a lid and a bar is bare.
pub(super) fn has_rings(device: &Device) -> bool {
    is_cable_manager(device) && !matches!(device.look.as_deref(), Some("duct" | "lacing"))
}

/// How far a unit reaches from its faceplate. Without a measurement, about what
/// its kind usually is.
fn depth_of(device: &Device, slot: &Slot, post: f32) -> f32 {
    drawn_depth(device, slot, post.into()) as f32
}

/// How far from its drawing's lowest edge the wall is that a bracket's units stand on.
const PLATE: f32 = (CABINET_END_MM - OFF_WALL_MM) as f32;
/// How far a bracket's rails reach past its last unit.
const RAIL_END: f32 = 8.;

/// How a rack's insides are measured out, from its own left, lowest edge and front.
struct Plan<'a> {
    rack: &'a Rack,
    x: f32,
    width: f32,
    height: f32,
    /// The left edge of a faceplate.
    panel: f32,
    post: f32,
    open: bool,
    /// Hangs on a wall, this far above the floor.
    wall: bool,
    lift: f32,
    /// How it hangs, when that is not upright.
    turn: Option<Turn>,
}

/// From the front of a rack to its back, as it is built.
pub(crate) fn built_depth(rack: &Rack, gear: &[&Device]) -> f32 {
    if rack.post_type == Some(PostType::TwoPost) {
        return 78.;
    }
    let deepest = gear
        .iter()
        .filter(|d| Slot::of(d).fixing == Fixing::Rack)
        .map(|d| depth_of(d, &Slot::of(d), DEPTH) + 30.)
        .fold(0., f32::max);
    let usual = if mounting::on_wall(rack) { 420. } else { DEPTH };
    let known = rack.depth_mm.filter(|d| d.is_finite() && *d > 0.).map(|d| d as f32);
    known.unwrap_or(deepest.max(usual)).clamp(180., 1500.)
}

impl<'a> Plan<'a> {
    fn new(rack: &'a Rack, cabinet: Rect, gear: &[&Device]) -> Self {
        let (open, wall) = (mounting::is_open(rack), mounting::on_wall(rack));
        let width = cabinet.width as f32;
        let panel = (width - PANEL_MM as f32) / 2.;
        let own = frame_height(rack) as f32;
        let mut lift = mounting::lift(rack) as f32;
        let mut turn = None;
        let mut post = built_depth(rack, gear);
        if let (Some(facing), Some(hangs)) = (mounting::bracket(rack), hanging(rack)) {
            post = bracket_length(rack) as f32;
            // Where the front of the middle of the gear is, on the wall.
            let middle = cabinet.x as f32 + width / 2.;
            let (across, up) = (hangs.width as f32 / 2., hangs.height as f32);
            let front = match facing {
                mounting::Facing::Up => v3(middle, lift + up, 0.),
                mounting::Facing::Down => v3(middle, lift, 0.),
                mounting::Facing::Left => v3(middle - across, lift + up / 2., 0.),
                mounting::Facing::Right => v3(middle + across, lift + up / 2., 0.),
            };
            // It is built as high up as the flat views draw its units.
            lift += cabinet.height as f32 - own;
            // Its outermost gear is level with the fronts of the other racks.
            let last = lift + own - CABINET_END_MM as f32;
            turn = Some(Turn::new(facing, v3(middle, last, 0.), front));
        }
        Self { rack, x: cabinet.x as f32, width, height: own, panel, post, open, wall, lift, turn }
    }

    /// A stretch across the rack given as seen from one side.
    fn across(&self, from: f32, to: f32, side: Side) -> (f32, f32) {
        match side {
            Side::Front => (self.x + from, self.x + to),
            Side::Rear => (self.x + self.width - to, self.x + self.width - from),
        }
    }

    fn body(&self, device: &Device, slot: &Slot) -> Box3 {
        let r = slot_rect(self.rack, slot);
        let top = self.height - r.y as f32;
        let y = (top - r.height as f32, top);
        let (left, right) = (r.x as f32, (r.x + r.width) as f32);
        let depth = if slot.fixing == Fixing::Rail { 44. } else { depth_of(device, slot, self.post) };
        // The faceplate's ears are outside the body.
        let (left, right) = match (slot.fixing, slot.width) {
            (Fixing::Rail, _) => (left, right),
            (_, Width::Full) => (left + EAR, right - EAR),
            (_, Width::Left) => (left + EAR, right),
            (_, Width::Right) => (left, right - EAR),
        };
        let z = match slot.side {
            Side::Front => (-depth.max(LIFT + 2.), -LIFT),
            // Never out through the front.
            Side::Rear => (-self.post + LIFT, (-self.post + depth).clamp(-self.post + LIFT + 2., -LIFT)),
        };
        box3(self.across(left, right, slot.side), y, z)
    }
}

/// Two units bolted back to back share the depth there is.
fn part_neighbours(units: &mut [Unit]) {
    for i in 0..units.len() {
        for j in 0..units.len() {
            let (a, b) = (&units[i], &units[j]);
            if a.slot.side != Side::Front || b.slot.side != Side::Rear || a.slot.fixing != b.slot.fixing {
                continue;
            }
            let (a, b) = (a.body, b.body);
            let meet = (0..3).all(|k| a.min.on(k) < b.max.on(k) && b.min.on(k) < a.max.on(k));
            if meet {
                let (front, rear) = (a.max.z - a.min.z, b.max.z - b.min.z);
                let at = a.max.z - (a.max.z - b.min.z) * front / (front + rear);
                units[i].body.min.z = at + 1.;
                units[j].body.max.z = at - 1.;
            }
        }
    }
}

impl Room {
    /// Builds the room. Faces that have not changed are taken from `before`.
    pub fn new(document: &Document, before: Option<&Self>) -> Self {
        let fleet = Fleet::new(document);
        let row = Row::new(&fleet);
        let mut room = Self { roof: row.height as f32 + TRAY_ABOVE, ..Self::default() };
        let mut pieces: Vec<Vec<Thing>> = Vec::new();
        let ends = document.rack_cables.iter().flat_map(|c| [&c.a_end, &c.b_end]);
        let cabled: HashSet<(&str, &str)> =
            ends.map(|e| (e.device_id.as_str(), e.iface_id.as_str())).collect();
        for (index, rack) in fleet.racks().iter().enumerate() {
            let Some(cabinet) = row.cabinets.get(index) else { continue };
            let gear = fleet.gear_in(rack.id.as_str());
            let plan = Plan::new(rack, cabinet.rect, gear);
            pieces.push(room.add_rack(document, &plan, gear, &cabled, before));
        }
        for area in &row.areas {
            let racks = room.racks.get(area.racks.clone()).unwrap_or_default();
            let back = racks.iter().map(|r| r.wall.unwrap_or(r.bounds.min.z - 90.)).fold(0., f32::min);
            let top = racks.iter().map(|r| r.bounds.max.y + 120.).fold(ROOM_MM, f32::max);
            let place = area.place.as_ref().and_then(|id| document.locations.get(id.as_str()));
            room.areas.push(AreaFloor {
                place: area.place.clone(),
                name: crate::areas::name(document, area.place.as_ref()),
                colour: place.and_then(|l| l.color.clone()),
                bounds: box3(
                    (area.rect.x as f32, (area.rect.x + area.rect.width) as f32),
                    (0., top),
                    (back, FRONT + FRONT_ROOM),
                ),
                racks: area.racks.clone(),
            });
        }
        room.find_ports(&fleet);
        let tray = room.roof + 8.;
        let mut above = Vec::new();
        for (cord, lines) in routes(&fleet, &room.racks, &room.units, &room.ports, tray) {
            for line in lines {
                let (low, high) = Lines(vec![line]).split(1, room.roof);
                above.extend(high.into_iter().flat_map(|l| l.0));
                for line in low.into_iter().flat_map(|l| l.0) {
                    let Some(x) = line.points.first().map(|p| p.x) else { continue };
                    let home = room.racks.iter().position(|r| x >= r.bounds.min.x && x <= r.bounds.max.x);
                    let Some(home) = home else { continue };
                    let Some(pieces) = pieces.get_mut(home) else { continue };
                    let mut line = line;
                    if let Some(turn) = room.racks.get(home).and_then(|r| r.turn) {
                        let points =
                            line.points.iter_mut().chain(line.lead.iter_mut().flatten().map(|l| &mut l.at));
                        points.for_each(|p| *p = turn.upright(*p));
                        line.lead.iter_mut().flatten().for_each(|l| l.out = turn.way_into(l.out));
                        line.main = (turn.upright(line.main.0), turn.way_into(line.main.1));
                        line.ways.iter_mut().for_each(|w| *w = turn.way_into(*w));
                    }
                    match pieces.last_mut() {
                        Some(Thing::Cords(lines)) => lines.push(line),
                        _ => pieces.push(Thing::Cords(vec![line])),
                    }
                }
            }
            room.cords.push(cord);
        }
        for (rack, pieces) in room.racks.iter_mut().zip(pieces) {
            rack.order = Order::new(pieces);
        }
        room.overhead = Order::new(trays(above, room.roof, tray));
        room
    }

    /// The box round every rack, and the floor of every room that waits for one.
    pub fn bounds(&self) -> Option<Box3> {
        let waiting = self.areas.iter().filter(|a| a.racks.is_empty());
        // A room of its own needs its walls to be seen by.
        let high = if self.racks.is_empty() { f32::MAX } else { 1. };
        let floors =
            waiting.map(|a| Box3 { max: a.bounds.max.with(1, a.bounds.max.y.min(high)), ..a.bounds });
        self.racks.iter().map(|r| r.bounds).chain(floors).reduce(|a, b| a.with(&b))
    }

    /// Whether cables run from rack to rack.
    pub fn has_trays(&self) -> bool {
        !matches!(&self.overhead, Order::Cell(things) if things.is_empty())
    }

    /// The racks in the order to draw them, the farthest first.
    pub fn far_to_near(&self, eye: V3) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.racks.len()).collect();
        // They stand side by side, so distance along the row settles it.
        let apart = |i: &usize| {
            self.racks.get(*i).map_or(0., |r| (r.bounds.min.x - eye.x).max(eye.x - r.bounds.max.x).max(0.))
        };
        order.sort_by(|a, b| apart(b).total_cmp(&apart(a)));
        order
    }

    fn drawings(&mut self, device: &Arc<Device>, before: Option<&Self>) -> [Arc<Drawing>; 2] {
        if let Some((known, art)) = before.and_then(|b| b.art.get(&device.id))
            && Arc::ptr_eq(known, device)
        {
            self.art.insert(device.id.clone(), (device.clone(), art.clone()));
            return art.clone();
        }
        let art = [Side::Front, Side::Rear].map(|side| {
            Arc::new(Drawing::new(face(device, side, Detail::Full), face(device, side, Detail::Low)))
        });
        self.art.insert(device.id.clone(), (device.clone(), art.clone()));
        art
    }

    fn add_rack(
        &mut self,
        document: &Document,
        plan: &Plan,
        gear: &[&Device],
        cabled: &HashSet<(&str, &str)>,
        before: Option<&Self>,
    ) -> Vec<Thing> {
        let index = self.racks.len();
        let first = self.units.len() as u32;
        let mut units: Vec<Unit> = gear
            .iter()
            .map(|device| {
                let slot = Slot::of(device);
                let body = plan.body(device, &slot);
                Unit { id: device.id.clone(), rack: index as u32, slot, body, faces: [0; 2] }
            })
            .collect();
        // From the floor up, so that a stack is a run.
        units.sort_by(|a, b| {
            a.body.min.y.total_cmp(&b.body.min.y).then(a.body.min.x.total_cmp(&b.body.min.x))
        });
        part_neighbours(&mut units);
        let rear = units.iter().map(|u| u.body.min.z).fold(-plan.post, f32::min);

        let mut things = Vec::new();
        let faces = self.faces.len();
        for (i, unit) in units.iter_mut().enumerate() {
            let Some(device) = document.devices.get_shared(unit.id.as_str()) else { continue };
            let [front, back] = self.drawings(device, before);
            let number = first + i as u32;
            // The plate is flush with the posts, and covers them.
            let panel = slot_rect(plan.rack, &unit.slot);
            let (left, right) = plan.across(panel.x as f32, (panel.x + panel.width) as f32, unit.slot.side);
            let plate = if unit.slot.side == Side::Front { 0. } else { -plan.post };
            let top = unit.body.max.y;
            let place = |side: Side, x: (f32, f32), z: f32, drawing: Arc<Drawing>| {
                let width = (x.1 - x.0) / drawing.width.max(1.);
                let (start, across) = if side == Side::Front { (x.0, width) } else { (x.1, -width) };
                let has = |port: &Id| cabled.contains(&(device.id.as_str(), port.as_str()));
                Face {
                    unit: number,
                    side,
                    used: drawing.ports.iter().map(|p| has(&p.id)).collect(),
                    lit: drawing
                        .leds
                        .iter()
                        .map(|led| if let Light::Link(port) = &led.light { has(port) } else { true })
                        .collect(),
                    origin: v3(start, top, z),
                    across: v3(across, 0., 0.),
                    down: v3(0., -1., 0.),
                    drawing,
                }
            };
            let own = place(unit.slot.side, (left, right), plate, front);
            let other = unit.slot.side.opposite();
            let z = if other == Side::Rear { unit.body.min.z - 0.4 } else { unit.body.max.z + 0.4 };
            let behind = place(other, (unit.body.min.x, unit.body.max.x), z, back);
            unit.faces = [self.faces.len() as u32, self.faces.len() as u32 + 1];
            self.faces.extend([own, behind]);
        }
        self.gear(plan, &units, first, &mut things);
        frame(plan, rear, &mut things);
        for unit in units.iter().filter(|u| u.slot.width == Width::Full || u.slot.fixing == Fixing::Rail) {
            let device = document.devices.get(unit.id.as_str());
            if device.is_some_and(|d| has_rings(d) && d.interfaces.is_empty()) {
                rings(unit, if unit.slot.side == Side::Front { 0. } else { rear }, &mut things);
            }
        }
        let bounds = match (plan.open, plan.wall) {
            (true, false) => box3((plan.x, plan.x + plan.width), (0., plan.height), (rear.min(-300.), 220.)),
            (true, true) => {
                box3((plan.x, plan.x + plan.width), (0., plan.height), (rear - WALL_FRAME, CABLE_ROOM + 10.))
            }
            (false, _) => box3((plan.x, plan.x + plan.width), (0., plan.height), (rear - BEHIND, FRONT)),
        };
        // A bracket is only as large as it is: it starts at the wall and ends with its rails.
        let tight = plan.turn.map(|_| {
            let top = plan.height - CABINET_END_MM as f32 + RAIL_END;
            box3((plan.x, plan.x + plan.width), (PLATE, top), (rear, CABLE_ROOM + 10.))
        });
        // What hangs is raised as a whole, with all that is in it.
        let up = v3(0., plan.lift, 0.);
        let raise = |b: Box3| Box3::new(b.min + up, b.max + up);
        if plan.lift > 0. {
            units.iter_mut().for_each(|u| u.body = raise(u.body));
            let faces = self.faces.iter_mut().skip(faces);
            faces.for_each(|f| f.origin = f.origin + up);
            for thing in &mut things {
                match thing {
                    Thing::Block(b) => b.bounds = raise(b.bounds),
                    Thing::Sheet(s) => {
                        s.area = raise(s.area);
                        if let Art::Flanks(flanks) = &s.art {
                            let raised = |f: &Flank| Flank { low: f.low + up, high: f.high + up, ..*f };
                            s.art = Art::Flanks(flanks.iter().map(raised).collect());
                        }
                    }
                    Thing::Cords(_) => {}
                }
            }
        }
        let own = raise(bounds);
        let bounds = match (plan.turn, tight) {
            (Some(turn), Some(tight)) => turn.out_box(raise(tight)),
            _ => own,
        };
        self.racks.push(RackSolid {
            wall: plan.wall.then_some(bounds.min.z),
            id: plan.rack.id.clone(),
            bounds,
            own,
            turn: plan.turn,
            rear,
            post: plan.post,
            open: plan.open,
            panel: plan.panel,
            height: height_of(plan.rack),
            fronts: fronts(&units),
            sides: things.iter().filter_map(side_cover).collect(),
            plain: things.iter().filter_map(plain_part).collect(),
            order: Order::default(),
            units: first..first + units.len() as u32,
        });
        self.units.extend(units);
        things
    }

    /// The bodies and faces of the gear of one rack.
    fn gear(&self, plan: &Plan, units: &[Unit], first: u32, things: &mut Vec<Thing>) {
        let column = (plan.x + plan.panel + EAR, plan.x + plan.panel + PANEL_MM as f32 - EAR);
        let near = |a: f32, b: f32| (a - b).abs() < 0.6;
        // Neighbours of the same size are one solid, drawn in one go.
        let mut run: Option<(Box3, u32, u32)> = None;
        let mut runs = Vec::new();
        for (i, unit) in units.iter().enumerate().filter(|(_, u)| u.slot.width == Width::Full) {
            let b = unit.body;
            let joins = |r: &Box3| {
                near(r.min.x, b.min.x)
                    && near(r.max.x, b.max.x)
                    && near(r.min.z, b.min.z)
                    && near(r.max.z, b.max.z)
                    && (b.min.y - r.max.y).abs() < 2.
            };
            match &mut run {
                Some((all, _, count)) if unit.slot.fixing == Fixing::Rack && joins(all) => {
                    all.max.y = b.max.y;
                    *count += 1;
                }
                _ => runs.extend(run.replace((b, first + i as u32, 1))),
            }
        }
        runs.extend(run);
        let halves = units.iter().enumerate().filter(|(_, u)| u.slot.width != Width::Full);
        runs.extend(halves.map(|(i, u)| (u.body, first + i as u32, 1)));

        // Fronts bolted to one pair of posts are one sheet.
        let mut fronts: [Vec<u32>; 2] = Default::default();
        for unit in units.iter().filter(|u| u.slot.side == Side::Front) {
            fronts[0].push(unit.faces[0]);
        }
        for (bounds, start, count) in runs {
            let own = |i: u32| units.get((i - first) as usize);
            let (sides, side) = own(start).map_or((63, Side::Front), |u| {
                // The outer sides are drawn as one sheet each.
                let mut faces = 63 & !48;
                if u.slot.fixing == Fixing::Rack {
                    if near(bounds.min.x, column.0) {
                        faces &= !1;
                    }
                    if near(bounds.max.x, column.1) {
                        faces &= !2;
                    }
                }
                (faces, u.slot.side)
            });
            things.push(Thing::Block(Block {
                bounds,
                stuff: Stuff::Gear,
                faces: sides,
                units: Some((start, count)),
            }));
            // Bodies in one run that a later unit splits would not be a run, so
            // its units follow one another.
            let members: Vec<&Unit> = units
                .iter()
                .skip((start - first) as usize)
                .filter(|u| u.body.min.y >= bounds.min.y - 1. && u.body.max.y <= bounds.max.y + 1.)
                .filter(|u| near(u.body.min.x, bounds.min.x) && near(u.body.min.z, bounds.min.z))
                .take(count as usize)
                .collect();
            let mut sheet = |faces: Vec<u32>, z: f32, x: (f32, f32), positive: bool| {
                let area = box3(x, (bounds.min.y, bounds.max.y), (z, z));
                things.push(Thing::Sheet(Sheet { axis: 2, positive, area, art: Art::Faces(faces.into()) }));
            };
            let backs = members.iter().map(|u| u.faces[1]).collect();
            match side {
                Side::Front => sheet(backs, bounds.min.z - 0.4, (bounds.min.x, bounds.max.x), false),
                Side::Rear => {
                    sheet(backs, bounds.max.z + 0.4, (bounds.min.x, bounds.max.x), true);
                    let plate = own(start).map(|u| slot_rect(plan.rack, &u.slot)).unwrap_or_default();
                    let x = plan.across(plate.x as f32, (plate.x + plate.width) as f32, Side::Rear);
                    sheet(members.iter().map(|u| u.faces[0]).collect(), -plan.post, x, false);
                }
            }
        }
        let [fronts, _] = fronts;
        let corners = |f: &u32| {
            let face = self.faces.get(*f as usize)?;
            Some([face.at(0., 0.), face.at(face.drawing.width, face.drawing.height)])
        };
        if let Some(area) = Box3::round(fronts.iter().filter_map(corners).flatten()) {
            things.push(Thing::Sheet(Sheet {
                axis: 2,
                positive: true,
                area,
                art: Art::Faces(fronts.into()),
            }));
        }
        for (x, positive) in [(column.0, false), (column.1, true)] {
            let flanks: Vec<Flank> = units
                .iter()
                .enumerate()
                .filter(|(_, u)| u.slot.fixing == Fixing::Rack)
                .filter(|(_, u)| near(if positive { u.body.max.x } else { u.body.min.x }, x))
                .map(|(i, u)| Flank { unit: first + i as u32, low: u.body.min, high: u.body.max })
                .collect();
            let area = Box3::round(flanks.iter().flat_map(|f| [f.low, f.high]));
            let x = if positive { x + 0.3 } else { x - 0.3 };
            if let Some(area) = area {
                let area = Box3 { min: area.min.with(0, x), max: area.max.with(0, x) };
                things.push(Thing::Sheet(Sheet { axis: 0, positive, area, art: Art::Flanks(flanks.into()) }));
            }
        }
    }

    fn find_ports(&mut self, fleet: &Fleet) {
        for cable in fleet.document.rack_cables.iter() {
            for end in [&cable.a_end, &cable.b_end] {
                if let Some(place) = self.port(fleet.document, end) {
                    self.ports.insert(end.clone(), place);
                }
            }
        }
    }

    /// Where a port of a mounted device is.
    pub fn port(&self, document: &Document, at: &PortRef) -> Option<PortPlace> {
        if let Some(known) = self.ports.get(at) {
            return Some(*known);
        }
        let device = document.devices.get(at.device_id.as_str())?;
        let port = device.interface(at.iface_id.as_str())?;
        let unit = self.units.iter().find(|u| u.id == at.device_id)?;
        let number = unit.faces[usize::from(own_side(device, port) == Side::Rear)];
        let face = self.faces.get(number as usize)?;
        let drawn = face.drawing.ports.iter().find(|p| p.id == at.iface_id)?;
        Some(PortPlace {
            at: face.port(&at.iface_id)?,
            out: if face.side == Side::Front { 1. } else { -1. },
            seat: Seat { width: drawn.rect.width as f32 * face.across.length(), ..Seat::of(drawn) },
            side: face.side,
            rack: unit.rack as usize,
            face: number,
        })
    }

    /// Where a port of a mounted device is in the room.
    pub fn port_in_room(&self, document: &Document, at: &PortRef) -> Option<V3> {
        let place = self.port(document, at)?;
        Some(self.racks.get(place.rack)?.out(place.at))
    }

    /// What a line of sight meets first. Doors are mesh, so it goes through
    /// them, and it stops at side panels only when they are on. What is left out of
    /// the picture stops nothing.
    pub fn look_along(
        &self,
        eye: V3,
        along: V3,
        only: Option<usize>,
        panels: bool,
        picture: Option<&Frame>,
    ) -> Option<FaceShot> {
        self.look_among(eye, along, |rack| only.is_none_or(|only| only == rack), panels, picture)
    }

    /// The picture with its [veil](Self::veil).
    pub fn veiled(&self, frame: Frame, shows: impl Fn(usize) -> bool, panels: bool) -> Frame {
        let veil = self.veil(&frame, shows, panels);
        frame.with_veil(veil)
    }

    /// How far the roofs, bases and side panels are taken away, from 0 to 1, because together they
    /// would be most of the picture, though none of them is alone. Counted at places spread evenly,
    /// by what is met first there. Where all of them are in the picture as a whole they stay: from
    /// above, a row is roofs.
    pub fn veil(&self, frame: &Frame, shows: impl Fn(usize) -> bool, panels: bool) -> f32 {
        const FADES: (f32, f32) = (0.42, 0.56);
        const PLACES: usize = 600;
        struct Near<'a> {
            rack: &'a RackSolid,
            own: Frame,
            parts: Vec<(&'a Box3, bool)>,
        }
        let all = frame.width * frame.height;
        // Those that are far off take next to nothing.
        let is_near = |rack: &RackSolid| {
            let size = rack.bounds.max - rack.bounds.min;
            let largest = (size.x * size.y).max(size.y * size.z).max(size.z * size.x);
            3. * largest * frame.nearest_scale(&rack.bounds).powi(2) > 0.01 * all
        };
        let near = self.racks.iter().enumerate().filter(|(i, rack)| shows(*i) && is_near(rack));
        let mut near: Vec<Near> = near
            .map(|(_, rack)| {
                let parts = rack.plain.iter().filter(|(stuff, _)| panels || *stuff != Stuff::Panel);
                let parts = parts.map(|(_, part)| (part, false)).collect();
                Near { rack, own: rack.frame(frame), parts }
            })
            .collect();
        let mut met = 0;
        for i in 0..PLACES {
            // A sequence that leaves no gaps and has no rows, so an edge is crossed bit by bit.
            let spread = |step: f64| (0.5 + i as f64 * step).fract() as f32;
            let (x, y) = (spread(0.754_877_666), spread(0.569_840_291));
            let ray = frame.ray(x * frame.width, y * frame.height).unit();
            let first = near.iter_mut().filter_map(|n| {
                let (eye, way) = n.rack.sight(frame.eye, ray);
                Some((n.rack.own.meets(eye, way)?, eye, way, n))
            });
            let Some((far, eye, way, first)) = first.min_by(|a, b| a.0.total_cmp(&b.0)) else { continue };
            // Behind the front there is gear, and the panel only behind that.
            let is_met = |part: &Box3| part.meets(eye, way).is_some_and(|at| at < far + 40.);
            if let Some(part) = first.parts.iter_mut().find(|(part, _)| is_met(part)) {
                part.1 = true;
                met += 1;
            }
        }
        let share = met as f32 / PLACES as f32;
        if share <= FADES.0 {
            return 0.;
        }
        let (mut inside, mut whole) = (0., 0.);
        for (part, own) in near.iter().flat_map(|n| n.parts.iter().filter(|p| p.1).map(|p| (p.0, &n.own))) {
            let (share, seen) = own.share(part);
            inside += share;
            whole += share / seen.max(1e-3);
        }
        along(share, FADES) * (1. - along(inside / f32::max(whole, 1e-6), CUT_OFF))
    }

    /// The same among the racks that `shows` lets through.
    pub fn look_among(
        &self,
        eye: V3,
        along: V3,
        shows: impl Fn(usize) -> bool,
        panels: bool,
        picture: Option<&Frame>,
    ) -> Option<FaceShot> {
        let mut best: Option<FaceShot> = None;
        let mut wall = f32::INFINITY;
        for (index, rack) in self.racks.iter().enumerate().filter(|(i, _)| shows(*i)) {
            let Some(enters) = rack.bounds.meets(eye, along) else { continue };
            let (eye, along) = rack.sight(eye, along);
            if wall < enters {
                continue;
            }
            let own = picture.map(|frame| rack.frame(frame));
            let mut found: Option<FaceShot> = None;
            for thing in rack.order.all() {
                let Some(far) = thing.bounds().meets(eye, along) else { continue };
                if found.as_ref().is_some_and(|b| b.far <= far) {
                    continue;
                }
                let through = |b: &Block| {
                    b.stuff == Stuff::Panel && !panels
                        || own.as_ref().is_some_and(|own| rack.is_open(b.stuff, &b.bounds, own))
                };
                if let Some(hit) = self.hit(index, thing, eye, eye + along * far, &through) {
                    found = Some(FaceShot { far, hit, wall: far });
                    wall = wall.min(far);
                }
            }
            // The empty space of a rack is still that rack.
            let found = found.unwrap_or(FaceShot { far: enters, hit: Hit::Rack(index), wall });
            if best.as_ref().is_none_or(|b| found.far < b.far) {
                best = Some(found);
            }
        }
        best.map(|b| FaceShot { wall, ..b })
    }

    fn hit(
        &self,
        rack: usize,
        thing: &Thing,
        eye: V3,
        at: V3,
        through: &impl Fn(&Block) -> bool,
    ) -> Option<Hit> {
        match thing {
            Thing::Block(b) if b.stuff == Stuff::Door || through(b) => None,
            Thing::Block(b) => Some(match b.units {
                Some((first, count)) => {
                    let units = first..first + count;
                    let over =
                        |u: &u32| self.units.get(*u as usize).is_some_and(|u| at.y <= u.body.max.y + 1.);
                    Hit::Unit(units.clone().find(over).unwrap_or(units.end.saturating_sub(1)))
                }
                None => Hit::Rack(rack),
            }),
            Thing::Sheet(s) if !s.faces(eye) => None,
            Thing::Sheet(s) => match &s.art {
                Art::Faces(faces) => faces.iter().find_map(|&number| {
                    let face = self.faces.get(number as usize)?;
                    let (x, y) = face.find(at);
                    let inside = x >= 0. && x <= face.drawing.width && y >= 0. && y <= face.drawing.height;
                    inside.then_some(Hit::Face { face: number, x, y })
                }),
                Art::Flanks(flanks) => flanks
                    .iter()
                    .find(|f| Box3 { min: f.low.with(0, at.x), max: f.high.with(0, at.x) }.holds(at))
                    .map(|f| Hit::Unit(f.unit)),
                _ => Some(Hit::Rack(rack)),
            },
            Thing::Cords(_) => None,
        }
    }

    /// The solid a slot would fill, in its rack as that is built, for showing where
    /// something will go.
    pub fn slot(&self, document: &Document, rack: usize, slot: &Slot) -> Option<Box3> {
        let solid = self.racks.get(rack)?;
        let model = document.racks.get(solid.id.as_str())?;
        let r = slot_rect(model, slot);
        let own = solid.own;
        let (x, width) = (own.min.x, own.max.x - own.min.x);
        let top = own.max.y - r.y as f32;
        let (left, right) = (r.x as f32, (r.x + r.width) as f32);
        let depth = if slot.fixing == Fixing::Rail {
            46.
        } else {
            slot.depth_mm.map_or(if slot.full_depth { 450. } else { 60. }, |d| d as f32).clamp(20., 1500.)
        };
        let (x, z) = match slot.side {
            Side::Front => ((x + left, x + right), (-depth, 1.)),
            Side::Rear => {
                ((x + width - right, x + width - left), (-solid.post - 1., (-solid.post + depth).min(-LIFT)))
            }
        };
        Some(box3(x, (top - r.height as f32, top), z))
    }
}

/// The runs of gear without a gap, as planes just behind their faceplates.
fn fronts(units: &[Unit]) -> Vec<Cover> {
    const BEHIND_PLATE: f32 = -LIFT - 1.;
    let mut out: Vec<Cover> = Vec::new();
    let full = units.iter().filter(|u| u.slot.width == Width::Full && u.slot.fixing == Fixing::Rack);
    for b in full.map(|u| u.body).filter(|b| b.min.z < BEHIND_PLATE && b.max.z > BEHIND_PLATE) {
        let area = box3((b.min.x, b.max.x), (b.min.y, b.max.y), (BEHIND_PLATE, BEHIND_PLATE));
        match out.last_mut() {
            Some(last) if (area.min.y - last.area.max.y).abs() < 2. => last.area = last.area.with(&area),
            _ => out.push(Cover { axis: 2, area }),
        }
    }
    out
}

/// A part of the cabinet that is large and shows nothing.
fn plain_part(thing: &Thing) -> Option<(Stuff, Box3)> {
    let large = |b: &Box3| (0..3).filter(|a| b.max.on(*a) - b.min.on(*a) > 100.).count() > 1;
    match thing {
        Thing::Block(b) if matches!(b.stuff, Stuff::Panel | Stuff::Frame) && large(&b.bounds) => {
            Some((b.stuff, b.bounds))
        }
        _ => None,
    }
}

fn side_cover(thing: &Thing) -> Option<Cover> {
    match thing {
        Thing::Block(b) if b.stuff == Stuff::Panel => {
            let x = b.bounds.middle().x;
            let area = Box3 { min: b.bounds.min.with(0, x), max: b.bounds.max.with(0, x) };
            Some(Cover { axis: 0, area })
        }
        _ => None,
    }
}

/// The cabinet itself.
fn frame(plan: &Plan, rear: f32, things: &mut Vec<Thing>) {
    let (x, w, h) = (plan.x, plan.width, plan.height);
    let both = |from: f32, to: f32| [(x + from, x + to), (x + w - to, x + w - from)];
    let units = height_of(plan.rack);
    let sheet = |axis, positive, area, art| Thing::Sheet(Sheet { axis, positive, area, art });
    let holes = |z: f32, positive: bool, things: &mut Vec<Thing>| {
        for side in both(plan.panel, plan.panel + 15.9) {
            let area = box3(side, (60., h - 60.), (z, z));
            things.push(sheet(2, positive, area, Art::Holes { units }));
        }
    };
    if plan.turn.is_some() {
        return rails(plan, things);
    }
    if plan.open && (plan.wall || plan.rack.post_type == Some(PostType::OpenFrame)) {
        // Four posts, held apart at the top and the bottom.
        let back = -plan.post;
        let posts = both(plan.panel - 4., plan.panel + 15.9);
        let foot = if plan.wall { 0. } else { FOOT };
        for post in posts {
            for z in [(-34., -LIFT), (back + LIFT, back + 34.)] {
                things.push(block(box3(post, (foot, h), z), Stuff::Post));
            }
            for y in [(foot + 4., foot + 34.), (h - 34., h - 4.)] {
                if back + 34. < -40. {
                    things.push(block(box3(post, y, (back + 34., -34.)), Stuff::Frame));
                }
                // Out to the plates on the wall.
                if plan.wall {
                    things.push(block(box3(post, y, (rear - WALL_FRAME, back + LIFT)), Stuff::Frame));
                }
            }
            if !plan.wall {
                things.push(block(
                    box3((post.0 - 6., post.1 + 6.), (0., FOOT), (back - 40., 40.)),
                    Stuff::Frame,
                ));
            }
        }
        for y in [(foot + 4., foot + 34.), (h - 34., h - 4.)] {
            for z in [(-30., -LIFT - 2.), (back + LIFT + 2., back + 30.)] {
                things.push(block(
                    box3((x + plan.panel + 15.9, x + w - plan.panel - 15.9), y, z),
                    Stuff::Frame,
                ));
            }
        }
        holes(-LIFT + 0.4, true, things);
        holes(back + LIFT - 0.4, false, things);
        let name = |z: f32| box3((x + plan.panel + 20., x + w - plan.panel - 20.), (h - 33., h - 5.), (z, z));
        things.push(sheet(2, true, name(-LIFT - 1.5), Art::Plaque));
        things.push(sheet(2, false, name(back + LIFT + 1.5), Art::Plaque));
        for (z, positive) in [(-LIFT + 0.4, true), (back + LIFT - 0.4, false)] {
            let side = both(plan.panel - 20., plan.panel - 6.)[usize::from(!positive)];
            things.push(sheet(2, positive, box3(side, (60., h - 60.), (z, z)), Art::Numbers { units }));
        }
        return;
    }
    if plan.open {
        // Two posts on a wide foot, joined at the top.
        for side in both(plan.panel - 22., plan.panel + 15.9) {
            things.push(block(box3(side, (14., h - 30.), (-plan.post + 2., -LIFT)), Stuff::Post));
        }
        things.push(block(box3((x, x + w), (h - 30., h), (-plan.post + 2., -LIFT)), Stuff::Frame));
        things.push(block(box3((x, x + w), (0., 14.), (-290., 210.)), Stuff::Frame));
        holes(-LIFT + 0.4, true, things);
        holes(-plan.post + LIFT - 0.4, false, things);
        let name = |z: f32| box3((x + 20., x + w - 20.), (h - 28., h - 2.), (z, z));
        things.push(sheet(2, true, name(-LIFT + 0.4), Art::Plaque));
        things.push(sheet(2, false, name(-plan.post + LIFT - 0.4), Art::Plaque));
        for (z, positive) in [(-LIFT + 0.4, true), (-plan.post + LIFT - 0.4, false)] {
            let side = both(plan.panel - 20., plan.panel - 6.)[usize::from(!positive)];
            things.push(sheet(2, positive, box3(side, (60., h - 60.), (z, z)), Art::Numbers { units }));
        }
        return;
    }
    let back = rear - BEHIND;
    let depth = (back, FRONT);
    things.push(block(box3((x, x + w), (h - CAP, h), depth), Stuff::Frame));
    things.push(block(box3((x, x + w), (FOOT, CAP), depth), Stuff::Frame));
    for foot in both(24., 62.) {
        if plan.wall {
            break;
        }
        for z in [(FRONT - 70., FRONT - 32.), (back + 32., back + 70.)] {
            things.push(block(box3(foot, (0., FOOT), z), Stuff::Post));
        }
    }
    let between = (CAP, h - CAP);
    for corner in both(3., 17.) {
        things.push(block(box3(corner, between, (FRONT - 28., FRONT)), Stuff::Frame));
        things.push(block(box3(corner, between, (back, back + 28.)), Stuff::Frame));
    }
    for side in both(0., 2.6) {
        things.push(block(box3(side, between, depth), Stuff::Panel));
    }
    for post in both(plan.panel - 4., plan.panel + 15.9) {
        things.push(block(box3(post, between, (-34., -LIFT)), Stuff::Post));
        things.push(block(box3(post, between, (-plan.post + LIFT, -plan.post + 34.)), Stuff::Post));
    }
    // Bars that hold the posts apart.
    for brace in both(plan.panel - 4., plan.panel + 4.) {
        for y in [h * 0.25, h * 0.5, h * 0.75] {
            let z = (-plan.post + 34., -34.);
            if z.1 - z.0 > 40. {
                things.push(block(box3(brace, (y - 14., y + 14.), z), Stuff::Post));
            }
        }
    }
    holes(-LIFT + 0.4, true, things);
    holes(-plan.post + LIFT - 0.4, false, things);
    for (z, positive) in [(FRONT + 0.4, true), (back - 0.4, false)] {
        let left = both(3., 17.)[usize::from(!positive)];
        things.push(sheet(2, positive, box3(left, (60., h - 60.), (z, z)), Art::Numbers { units }));
        let name = box3((x + 18., x + w - 18.), (h - CAP + 4., h - 4.), (z, z));
        things.push(sheet(2, positive, name, Art::Plaque));
    }
    let door = |z: (f32, f32)| block(box3((x + 1., x + w - 1.), (CAP - 14., h - CAP + 2.), z), Stuff::Door);
    things.push(door((FRONT + 1., FRONT + 17.)));
    things.push(door((back - 17., back - 1.)));
}

/// The two halves of a vertical bracket: a foot on the wall, a plate that stands out from
/// it, and the rail the gear is screwed to.
fn rails(plan: &Plan, things: &mut Vec<Thing>) {
    let (x, w) = (plan.x, plan.width);
    let units = height_of(plan.rack);
    let end = plan.height - CABINET_END_MM as f32 + RAIL_END;
    for (left, inner) in [(true, plan.panel), (false, w - plan.panel)] {
        // Outwards from the gear, whichever half it is.
        let out = |a: f32, b: f32| {
            let (a, b) = if left { (inner - a, inner - b) } else { (inner + a, inner + b) };
            (x + a.min(b), x + a.max(b))
        };
        let foot = box3(out(-15.9, 34.), (PLATE, PLATE + 4.), (-plan.post, -LIFT));
        things.push(block(foot, Stuff::Frame));
        things.push(block(box3(out(-15.9, 4.), (PLATE + 4., end), (-34., -LIFT)), Stuff::Post));
        let plate = (PLATE + 4., PLATE + 4. + (end - PLATE) * 0.55);
        if plan.post > 60. {
            things.push(block(box3(out(1., 4.), plate, (-plan.post, -34.)), Stuff::Post));
        }
    }
    let z = -LIFT + 0.4;
    let height = plan.height - CABINET_END_MM as f32;
    for side in [(plan.panel, plan.panel + 15.9), (w - plan.panel - 15.9, w - plan.panel)] {
        let area = box3((x + side.0, x + side.1), (60., height), (z, z));
        things.push(Thing::Sheet(Sheet { axis: 2, positive: true, area, art: Art::Holes { units } }));
    }
    let area = box3((x + plan.panel - 20., x + plan.panel - 6.), (60., height), (z, z));
    things.push(Thing::Sheet(Sheet { axis: 2, positive: true, area, art: Art::Numbers { units } }));
}

/// Half the width of a ring.
pub(super) const RING_HALF: f32 = 4.;

/// Where the rings of a level manager are along it.
pub(super) fn ring_places(b: &Box3) -> [f32; 5] {
    let step = (b.max.x - b.min.x) / 5.;
    [0.5, 1.5, 2.5, 3.5, 4.5].map(|i| b.min.x + step * i)
}

/// The rings that hold cables in front of a manager. `base` is the plane the
/// cables stand out from.
fn rings(unit: &Unit, base: f32, things: &mut Vec<Thing>) {
    let b = unit.body;
    let out = if unit.slot.side == Side::Front { 1. } else { -1. };
    let plate = if out > 0. { 1. } else { b.min.z - 1. };
    let far = base + out * CABLE_ROOM;
    let mut ring = |x: (f32, f32), y: (f32, f32), arms: [((f32, f32), (f32, f32)); 2]| {
        things.push(block(box3(x, y, (far, far + out * 4.)), Stuff::Ring));
        for (x, y) in arms {
            things.push(block(box3(x, y, (plate, far - out * 0.2)), Stuff::Ring));
        }
    };
    if unit.slot.fixing == Fixing::Rail {
        let (low, high) = (b.min.x + 1., b.min.x + STRIP_MM as f32 - 1.);
        let step = UNIT_MM as f32 * 4.;
        let count = ((b.max.y - b.min.y) / step).floor().max(1.) as usize;
        for i in 0..count.min(60) {
            let y = b.min.y + step * (i as f32 + 0.5);
            let y = (y, y + 9.);
            ring((low, high), y, [((low, low + 2.), y), ((high - 2., high), y)]);
        }
    } else {
        let (low, high) = (b.min.y + 3., b.max.y - 3.);
        for x in ring_places(&b) {
            let x = (x - RING_HALF, x + RING_HALF);
            ring(x, (low, high), [(x, (low, low + 2.)), (x, (high - 2., high))]);
        }
    }
}

/// Ladders over the racks for the cables that run between them.
fn trays(cables: Vec<Line>, roof: f32, floor: f32) -> Vec<Thing> {
    let mut things = Vec::new();
    let runs = |front: bool| {
        // What crosses from front to rear is higher, and needs no ladder.
        let low = |p: &V3| p.y > floor && p.y < floor + TRAY_CROSSING - 10. && (p.z > -90.) == front;
        Box3::round(cables.iter().flat_map(|l| l.points.iter().copied()).filter(low))
    };
    for front in [true, false] {
        let Some(b) = runs(front) else { continue };
        let (left, right) = (b.min.x - 70., b.max.x + 70.);
        let (back, near) = (b.min.z - 16., b.max.z + 16.);
        for z in [(back - 4., back), (near, near + 4.)] {
            things.push(block(box3((left, right), (roof, floor + 38.), z), Stuff::Tray));
        }
        let count = (((right - left) / 260.).ceil() as usize).clamp(1, 400);
        let step = (right - left) / count as f32;
        for i in 0..=count {
            let x = (left + i as f32 * step).min(right - 14.);
            things.push(block(box3((x, x + 14.), (roof, floor), (back, near)), Stuff::Tray));
        }
    }
    if !cables.is_empty() {
        things.push(Thing::Cords(cables));
    }
    things
}
