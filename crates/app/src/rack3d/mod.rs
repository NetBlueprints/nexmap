//! The racks in the round: a room to walk about in, with the same gear, cables,
//! selection and undo as the flat views. This module lives inside the rack
//! designer; [`Space`] is its state, and the designer hands the pointer over.

mod compass;
mod ink;
pub(crate) mod letters;
mod paint;
mod part;
#[cfg(feature = "frames")]
pub(super) mod shots;
mod view;

use std::{
    cell::RefCell,
    f32::consts::PI,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::*;
use nexmap_model::{Point as Flat, PortRef};
use nexmap_rack::{
    Side,
    solid::{Box3, Camera, Gaps, Hit as Met, NEAR, Outlook, Room, V3, v3},
};

use super::{
    floor::Hit,
    view::{Gesture, RackDesigner},
};
use crate::{
    audio::{self, Sound},
    motion::Motion,
    ui::Tone,
};

/// How long the camera takes from one view to another.
/// How long after the last movement everything is drawn in full again.
const REST: Duration = Duration::from_millis(130);
/// Turn for each pixel the pointer moves.
const TURN: f32 = 0.0062;
/// One press of a key.
const KEY_TURN: f32 = PI / 12.;
const KEY_TILT: f32 = 0.09;
const KEY_SLIDE: f32 = 60.;
/// Pointer travel, in pixels, before a press is a drag.
const DRAG: f64 = 4.;

actions!(
    rack,
    [
        ShowIn3d,
        TurnLeft,
        TurnRight,
        TiltUp,
        TiltDown,
        SlideLeft,
        SlideRight,
        SlideUp,
        SlideDown,
        ViewCorner,
        ViewFront,
        ViewRear,
        ViewLeft,
        ViewRight,
        ToggleSides,
        ToggleDoors
    ]
);

/// While there is one of these, a room that moves is drawn with everything in it, however
/// long that takes. For films, which nobody waits for.
pub struct Unhurried;

impl Global for Unhurried {}

/// Sets up the shortcuts of the room.
pub fn init(cx: &mut App) {
    crate::keys::bind(
        cx,
        "RackStage",
        [
            ("3", Box::new(ShowIn3d)),
            ("secondary-left", Box::new(TurnLeft)),
            ("secondary-right", Box::new(TurnRight)),
            ("secondary-up", Box::new(TiltUp)),
            ("secondary-down", Box::new(TiltDown)),
            ("secondary-shift-left", Box::new(SlideLeft)),
            ("secondary-shift-right", Box::new(SlideRight)),
            ("secondary-shift-up", Box::new(SlideUp)),
            ("secondary-shift-down", Box::new(SlideDown)),
            ("5", Box::new(ViewCorner)),
            ("6", Box::new(ViewFront)),
            ("7", Box::new(ViewRear)),
            ("8", Box::new(ViewLeft)),
            ("9", Box::new(ViewRight)),
            ("s", Box::new(ToggleSides)),
            ("d", Box::new(ToggleDoors)),
        ],
    );
}

/// Where the camera is, and where it is going.
#[derive(Clone, Debug, Default)]
struct Eye {
    now: Camera,
    to: Camera,
    /// Where it set off from, and when.
    from: Option<(Camera, Instant)>,
    /// Keeps the racks in view until the person moves the camera.
    fits: bool,
    size: (f32, f32),
    moved: Option<Instant>,
    /// How much detail to leave out while it moves, above 1.
    thrift: f32,
}

impl Eye {
    /// Leaves out more while the picture takes too long to draw, and less again
    /// when there is time to spare.
    fn keep_up(&mut self, took: f32, moving: bool) {
        if !moving {
            // A picture that took this long in full would stutter at first.
            if took > 6. {
                self.thrift = self.thrift.max(1.35);
            }
            return;
        }
        let by = if took > 4.5 {
            1.12
        } else if took < 3. {
            0.98
        } else {
            1.
        };
        self.thrift = (self.thrift.max(1.) * by).clamp(1., 2.4);
    }

    fn moving(&self, now: Instant) -> bool {
        self.from.is_some() || self.moved.is_some_and(|at| now.saturating_duration_since(at) < REST)
    }
}

/// The room, and how it is being looked at.
pub(super) struct Space {
    pub on: bool,
    room: Arc<Room>,
    building: Task<()>,
    eye: Rc<RefCell<Eye>>,
    panels: bool,
    doors: bool,
    /// Show the racks near the one in hand rather than the whole of a long row.
    nearby: bool,
    /// The pointer went down on nothing that can be picked up.
    pressed: Option<(Flat, Option<Hit>)>,
    /// Dragging slides the picture instead of turning it.
    pub(in crate::rack) sliding: bool,
    greeted: bool,
    rest: Task<()>,
    parts: Option<part::Parts>,
}

impl Default for Space {
    fn default() -> Self {
        Self {
            on: false,
            room: Arc::default(),
            building: Task::ready(()),
            eye: Rc::new(RefCell::new(Eye { fits: true, ..Eye::default() })),
            panels: false,
            doors: false,
            nearby: true,
            pressed: None,
            sliding: false,
            greeted: false,
            rest: Task::ready(()),
            parts: None,
        }
    }
}

/// Room for the tools that float over the picture.
fn gaps(size: (f32, f32), key: bool) -> Gaps {
    let small = size.1 < 520. || size.0 < 700.;
    let gaps = if small {
        Gaps { left: 24., right: 24., top: 22., bottom: 56. }
    } else {
        Gaps { left: 56., right: 56., top: 46., bottom: 64. }
    };
    // Beside the key of the cables and clear of the compass, where that leaves enough.
    let beside = super::kinds::KEY_BESIDE as f32;
    match size.0 / beside {
        _ if !key => gaps,
        wide if wide >= 3. => Gaps { left: beside, right: 110., ..gaps },
        wide if wide >= 2.2 => Gaps { left: beside, ..gaps },
        _ => gaps,
    }
}

/// The same down to the floor, so that a rack on a wall is seen over it.
fn to_floor(mut b: Box3) -> Box3 {
    b.min.y = 0.;
    b
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * t * (t * (t * 6. - 15.) + 10.)
}

impl RackDesigner {
    /// Shows the racks in the round, or goes back to the flat view.
    pub fn show_in_3d(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.space.on == on {
            return;
        }
        self.space.on = on;
        self.gesture = Gesture::None;
        // The room has every area open, so the two agree on where things are.
        self.rearrange(cx);
        if on {
            let (yaw, pitch) = Outlook::Corner.angles();
            let yaw = if self.side == Side::Front { yaw } else { PI - yaw };
            let mut eye = self.space.eye.borrow_mut();
            // Starts square on, as the flat view was, and swings round.
            let (flat, level) =
                if self.side == Side::Front { Outlook::Front } else { Outlook::Rear }.angles();
            eye.now = Camera { yaw: flat, pitch: level, ..eye.now };
            eye.to = Camera { yaw, pitch, ..eye.to };
            eye.fits = true;
            eye.from = None;
            drop(eye);
            self.space.nearby = true;
            self.build_room(cx);
            if !self.space.greeted {
                self.space.greeted = true;
                self.say("Right-drag to turn. Scroll to zoom. Hold Space to slide.", Tone::Info, cx);
            }
        } else {
            self.refit(cx);
        }
        audio::play(Sound::Toggle, cx);
        cx.notify();
    }

    pub fn is_in_3d(&self) -> bool {
        self.space.on
    }

    /// Builds the room again on another thread. The old one shows until then.
    pub(super) fn build_room(&mut self, cx: &mut Context<Self>) {
        if !self.space.on {
            return;
        }
        let (document, before) = (self.document().clone(), self.space.room.clone());
        let built = cx.background_spawn(async move { Room::new(&document, Some(&before)) });
        self.space.building = cx.spawn(async move |this, cx| {
            let room = built.await;
            let _ = this.update(cx, |this, cx| {
                this.space.room = Arc::new(room);
                cx.notify();
            });
        });
    }

    // ---- the camera ------------------------------------------------------

    /// What a fitted picture shows.
    fn subject(&self) -> Option<Box3> {
        let room = &self.space.room;
        if let Some(only) = self.only() {
            return room.racks.get(only).map(|r| r.bounds);
        }
        if let Some(zone) = self.focused().and_then(|i| self.floor.area(i)) {
            let racks = room.racks.get(zone.racks.clone()).unwrap_or_default();
            if racks.is_empty() {
                return room.areas.iter().find(|a| a.place == zone.place).map(|a| a.bounds);
            }
            return racks.iter().map(|r| r.bounds).reduce(|a, b| a.with(&b)).map(to_floor);
        }
        let whole = room.bounds().map(to_floor)?;
        // With the names on the floors in front of the racks.
        let front = room.areas.iter().map(|a| a.bounds.max.z).fold(whole.max.z, f32::max);
        let whole = Box3 { max: whole.max.with(2, front), ..whole };
        const MANY: usize = 6;
        if self.space.nearby && room.racks.len() > MANY {
            let from = self.active().unwrap_or(0).min(room.racks.len() - MANY + 1);
            let some = room.racks.iter().skip(from).take(MANY - 1).map(|r| r.bounds);
            return some.reduce(|a, b| a.with(&b)).map(to_floor);
        }
        Some(whole)
    }

    /// Goes to a camera, smoothly unless motion is reduced.
    fn fly(&mut self, to: Camera, fits: bool, cx: &mut Context<Self>) {
        let mut eye = self.space.eye.borrow_mut();
        eye.to = to;
        eye.fits = fits;
        eye.from =
            (Motion::of(cx).moves() && eye.size.0 > 0.).then(|| (eye.now, cx.background_executor().now()));
        eye.moved = None;
        drop(eye);
        self.space.sliding = false;
        self.face_camera();
        cx.notify();
    }

    /// Moves the picture for something that takes a part of it, or gives it back. One that
    /// somebody has moved stays where it is.
    pub(super) fn make_way(&mut self, cx: &mut Context<Self>) {
        if self.space.on {
            let mut eye = self.space.eye.borrow_mut();
            if eye.fits {
                eye.from = (Motion::of(cx).moves() && eye.size.0 > 0.)
                    .then(|| (eye.now, cx.background_executor().now()));
            }
        } else if self.camera.borrow().auto {
            self.refit(cx);
        }
    }

    /// Changes the camera at once, as when it is dragged.
    fn steer(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Camera, (f32, f32))) {
        let hull = match self.only().and_then(|i| self.space.room.racks.get(i)) {
            Some(rack) => Some(rack.bounds),
            None => self.space.room.bounds(),
        };
        let mut eye = self.space.eye.borrow_mut();
        let (mut camera, size) = (eye.now, eye.size);
        change(&mut camera, size);
        if let Some(hull) = hull {
            camera.keep_near(&hull);
        }
        (eye.now, eye.to) = (camera, camera);
        eye.fits = false;
        eye.from = None;
        eye.moved = Some(cx.background_executor().now());
        drop(eye);
        if self.face_camera() {
            cx.notify();
        }
        // One more frame once it has come to rest, with everything in it.
        self.space.rest = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REST + Duration::from_millis(20)).await;
            let _ = this.update(cx, |this, cx| this.redraw_room(cx));
        });
        self.redraw_room(cx);
    }

    /// The side being worked on is the one the camera sees. Returns whether that
    /// is another one now.
    fn face_camera(&mut self) -> bool {
        let camera = self.space.eye.borrow().to;
        let rack = self.active().and_then(|i| self.space.room.racks.get(i));
        let eye = camera.eye();
        let side = match rack {
            Some(rack) => rack.side_seen(eye),
            None if eye.z > 0. => Some(Side::Front),
            None => (eye.z < -900.).then_some(Side::Rear),
        };
        let Some(side) = side.filter(|s| *s != self.side) else { return false };
        self.set_side(side);
        true
    }

    /// Looks at the racks from a side.
    pub fn look_from(&mut self, from: Outlook, cx: &mut Context<Self>) {
        let (yaw, pitch) = from.angles();
        self.look_at(yaw, pitch, cx);
        audio::play(Sound::Toggle, cx);
    }

    fn look_at(&mut self, yaw: f32, pitch: f32, cx: &mut Context<Self>) {
        let to = Camera { yaw, pitch, ..self.space.eye.borrow().to };
        // The side is known already, though the picture is only fitted later.
        if let Some(room) = self.subject() {
            let (w, h) = self.space.eye.borrow().size;
            let to = to.fit(&room, w.max(400.), h.max(300.), gaps((w, h), self.key_shows()));
            self.fly(to, true, cx);
        } else {
            self.fly(to, true, cx);
        }
    }

    /// Goes to the front or the rear. From a corner, to the other corner.
    pub(super) fn go_to_side(&mut self, side: Side, cx: &mut Context<Self>) {
        let now = self.space.eye.borrow().to;
        let square = now.yaw.sin().abs() < 0.2;
        if side == self.side || square {
            return self.look_from(if side == Side::Front { Outlook::Front } else { Outlook::Rear }, cx);
        }
        self.look_at((PI - now.yaw + PI).rem_euclid(2. * PI) - PI, now.pitch, cx);
        audio::play(Sound::Toggle, cx);
    }

    /// Fits everything in the picture again.
    pub(super) fn refit_room(&mut self, cx: &mut Context<Self>) {
        self.space.nearby = false;
        let to = self.space.eye.borrow().to;
        self.look_at(to.yaw, to.pitch, cx);
    }

    /// Brings the rack being looked at into the picture if it is outside it.
    pub(super) fn bring_rack_near(&mut self, cx: &mut Context<Self>) {
        let eye = self.space.eye.borrow().clone();
        let Some(rack) = self.active().and_then(|i| self.space.room.racks.get(i)) else { return };
        let frame = eye.to.frame(eye.size.0, eye.size.1);
        let middle = rack.bounds.middle();
        let inside = frame
            .project(middle)
            .is_some_and(|(x, y)| x > eye.size.0 * 0.12 && x < eye.size.0 * 0.88 && y > 0. && y < eye.size.1);
        if inside || eye.fits && !self.space.nearby {
            return;
        }
        if eye.fits {
            self.look_at(eye.to.yaw, eye.to.pitch, cx);
        } else {
            self.fly(Camera { target: eye.to.target.with(0, middle.x), ..eye.to }, false, cx);
        }
    }

    /// Moves in on the selection when it is too small or out of the picture.
    pub(super) fn bring_selection_near(&mut self, cx: &mut Context<Self>) {
        let chosen = self.session.read(cx).selection();
        let units = self.space.room.units.iter().filter(|u| chosen.contains(&u.id));
        let rack = |u: &nexmap_rack::solid::Unit| self.space.room.racks.get(u.rack as usize);
        let place = units.map(|u| match rack(u).and_then(|r| r.turn) {
            Some(turn) => turn.out_box(u.body),
            None => u.body,
        });
        let Some(place) = place.reduce(|a, b| a.with(&b)) else { return };
        let eye = self.space.eye.borrow().clone();
        let frame = eye.to.frame(eye.size.0.max(1.), eye.size.1.max(1.));
        let seen = frame
            .project(place.middle())
            .is_some_and(|(x, y)| x > 40. && y > 40. && x < eye.size.0 - 40. && y < eye.size.1 - 40.);
        let near = frame.nearest_scale(&place) > 0.24;
        if !(seen && near) {
            let distance = eye.to.distance.min(3400.);
            self.fly(Camera { target: place.middle(), distance, ..eye.to }, false, cx);
        }
    }

    pub(super) fn zoom_room(&mut self, factor: f64, at: Option<Flat>, cx: &mut Context<Self>) {
        self.steer(cx, |camera, size| {
            let at = at.map_or((size.0 / 2., size.1 / 2.), |p| (p.x as f32, p.y as f32));
            camera.zoom(factor as f32, at, size);
        });
    }

    /// Pixels to a millimetre at the middle of the picture.
    pub(super) fn room_scale(&self) -> f64 {
        let eye = self.space.eye.borrow();
        f64::from(eye.now.frame(eye.size.0, eye.size.1).scale_at(eye.now.distance))
    }

    /// The pointer dragged the picture.
    pub(super) fn drag_room(&mut self, dx: f64, dy: f64, cx: &mut Context<Self>) {
        let sliding = self.space.sliding;
        self.steer(cx, |camera, size| {
            if sliding {
                camera.slide(dx as f32, dy as f32, size.1);
            } else {
                camera.turn(-dx as f32 * TURN, dy as f32 * TURN);
            }
        });
    }

    /// A wheel zooms. Two fingers turn and tilt, and with Shift they slide.
    pub(super) fn scroll_room(&mut self, event: &ScrollEvent, at: Flat, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(20.));
        let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
        let held = event.modifiers.secondary(cx) || event.modifiers.control;
        let fingers = matches!(event.delta, ScrollDelta::Pixels(_));
        if event.modifiers.shift {
            // A wheel with Shift goes sideways.
            let (dx, dy) = if fingers { (dx, dy) } else { (dx + dy, 0.) };
            self.steer(cx, |camera, size| camera.slide(dx, dy, size.1));
        } else if fingers && !held && !crate::settings::with(cx, |s| s.wheel_zooms(false)) {
            self.steer(cx, |camera, _| camera.turn(-dx * TURN * 0.7, dy * TURN * 0.7));
        } else {
            let factor = crate::settings::with(cx, |s| s.zoom_factor(f64::from(dy)));
            self.zoom_room(factor, Some(at), cx);
        }
    }

    // ---- the pointer -----------------------------------------------------

    /// Takes a press that is about the room and not the gear. Returns whether
    /// it did.
    pub(super) fn press_room(&mut self, event: &MouseDownEvent, at: Flat, cx: &mut Context<Self>) -> bool {
        self.space.pressed = None;
        self.space.sliding = false;
        if event.button != MouseButton::Left || self.space_held {
            self.space.sliding =
                self.space_held || event.button == MouseButton::Middle || event.modifiers.shift;
            self.gesture = Gesture::Pan { last: at };
            cx.notify();
            return true;
        }
        if self.placing.is_some() || self.cable_from.is_some() {
            return false;
        }
        let hit = self.hit_room(at);
        if matches!(hit, None | Some(Hit::Cabinet(_))) {
            self.space.pressed = Some((at, hit));
            self.gesture = Gesture::Pan { last: at };
            cx.notify();
            return true;
        }
        false
    }

    /// A press on the floor or a cabinet that did not become a drag.
    pub(super) fn release_room(&mut self, at: Flat, cx: &mut Context<Self>) {
        let Some((from, hit)) = self.space.pressed.take() else { return };
        if (at.x - from.x).hypot(at.y - from.y) >= DRAG {
            return;
        }
        self.clear_selection(cx);
        // The floor of a room stands for the room.
        if hit.is_none()
            && let Some(place) = self.floor_area(at).and_then(|i| self.floor.area(i)).map(|a| a.place.clone())
        {
            self.choose_area(place, cx);
        }
        if let Some(Hit::Cabinet(index)) = hit
            && let Some(rack) = self.floor.racks.get(index).cloned()
        {
            self.go_to_rack(rack, cx);
        }
    }

    /// The area whose floor is under a place in the picture.
    pub(super) fn floor_area(&self, at: Flat) -> Option<usize> {
        let (from, along) = self.sight(at);
        if self.only().is_some() || along.y >= -1e-4 {
            return None;
        }
        let on = from + along * (from.y / -along.y);
        let inside = |b: &Box3| on.x >= b.min.x && on.x <= b.max.x && on.z >= b.min.z && on.z <= b.max.z;
        let area = self.space.room.areas.iter().find(|a| inside(&a.bounds))?;
        let area = self.floor.area_with(area.place.as_ref())?;
        self.focused().is_none_or(|only| only == area).then_some(area)
    }

    fn sight(&self, at: Flat) -> (V3, V3) {
        let eye = self.space.eye.borrow();
        let frame = eye.now.frame(eye.size.0, eye.size.1);
        (frame.eye, frame.ray(at.x as f32, at.y as f32).unit())
    }

    /// What is under a place in the picture.
    pub(super) fn hit_room(&self, at: Flat) -> Option<Hit> {
        let room = &self.space.room;
        let (from, along) = self.sight(at);
        let shot = room.look_among(from, along, |i| self.sees(i), self.space.panels);
        let eye = self.space.eye.borrow();
        let frame = eye.now.frame(eye.size.0, eye.size.1);
        let mut hit = None;
        if let Some(shot) = &shot {
            let unit = |u: u32| Some(Hit::Device(room.units.get(u as usize)?.id.clone()));
            hit = match shot.hit {
                Met::Rack(index) => Some(Hit::Cabinet(index)),
                Met::Unit(number) => unit(number),
                Met::Face { face, x, y } => {
                    let face = room.faces.get(face as usize)?;
                    let scale = frame.scale_at(frame.look(from + along * shot.far).z);
                    // A little slack, so small ports are easy to hit.
                    let slack = f64::from((2. / scale).clamp(0.8, 3.));
                    let (x, y) = (f64::from(x), f64::from(y));
                    let port = face
                        .drawing
                        .ports
                        .iter()
                        .filter(|p| p.rect.width as f32 * scale > 3.5)
                        .filter(|p| {
                            let r = p.rect;
                            x > r.x - slack
                                && x < r.x + r.width + slack
                                && y > r.y - slack
                                && y < r.y + r.height + slack
                        })
                        .min_by(|a, b| {
                            let far = |r: nexmap_model::Rect| (r.center().x - x).hypot(r.center().y - y);
                            far(a.rect).total_cmp(&far(b.rect))
                        });
                    let device = room.units.get(face.unit as usize)?.id.clone();
                    Some(match port {
                        Some(port) => Hit::Port(PortRef { device_id: device, iface_id: port.id.clone() }),
                        None => Hit::Device(device),
                    })
                }
            };
        }
        if matches!(hit, Some(Hit::Port(_))) || !self.cables {
            return hit;
        }
        let limit = match (&hit, shot) {
            (Some(Hit::Cabinet(_)) | None, _) => f32::INFINITY,
            (_, shot) => shot.map_or(f32::INFINITY, |s| s.far + 20.),
        };
        self.cable_at(&frame, at, limit).or(hit)
    }

    /// The cable that passes nearest a place in the picture, within reach.
    fn cable_at(&self, frame: &nexmap_rack::solid::Frame, at: Flat, limit: f32) -> Option<Hit> {
        let room = &self.space.room;
        let only = self.only().and_then(|i| room.racks.get(i)).map(|r| r.bounds.grown(2.));
        let (x, y) = (at.x as f32, at.y as f32);
        let mut best: Option<(f32, usize)> = None;
        for (index, cord) in room.cords.iter().enumerate() {
            let mut last: Option<(f32, f32, f32)> = None;
            for point in &cord.points {
                let seen = only.is_none_or(|b| point.x >= b.min.x && point.x <= b.max.x);
                let p = frame.look(*point);
                if p.z < NEAR || !seen {
                    last = None;
                    continue;
                }
                let (px, py) = frame.place(p);
                let far = p.length();
                if let Some((lx, ly, lf)) = last {
                    let (dx, dy) = (px - lx, py - ly);
                    let long = dx * dx + dy * dy;
                    let t =
                        if long > 0. { (((x - lx) * dx + (y - ly) * dy) / long).clamp(0., 1.) } else { 0. };
                    let off = (x - lx - dx * t).hypot(y - ly - dy * t);
                    let reach = (3.5 * frame.scale_at(p.z)).max(3.5);
                    if off <= reach && lf + (far - lf) * t < limit && best.is_none_or(|(b, _)| off < b) {
                        best = Some((off, index));
                    }
                }
                last = Some((px, py, far));
            }
        }
        best.and_then(|(_, i)| room.cords.get(i)).map(|c| Hit::Cable(c.id.clone()))
    }

    /// Where a line of sight meets the side of the racks being worked on, as a
    /// point of the flat view's floor. The flat view's rules then apply.
    pub(super) fn room_to_floor(&self, at: Flat) -> Flat {
        let room = &self.space.room;
        let (from, along) = self.sight(at);
        let nearest = room
            .racks
            .iter()
            .enumerate()
            .filter(|(i, _)| self.sees(*i))
            .filter_map(|(i, rack)| {
                // On the plane of its fronts or its rears, as it is built.
                let (from, along) = rack.sight(from, along);
                let plane = if self.side == Side::Front { 0. } else { -rack.post };
                let t = (plane - from.z) / along.z;
                let p = (t.is_finite() && t > 0.).then(|| from + along * t)?;
                let b = rack.own;
                let inside = p.x >= b.min.x && p.x <= b.max.x && p.y >= b.min.y - 40. && p.y <= b.max.y + 40.;
                inside.then_some((t, i, p))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let p = match nearest {
            Some((_, index, p)) => {
                let b = room.racks.get(index).map(|r| r.own);
                match (self.side, b) {
                    // The flat rear view keeps the cabinets where they are and
                    // turns each one round.
                    (Side::Rear, Some(b)) => v3(b.min.x + b.max.x - p.x, p.y, p.z),
                    _ => p,
                }
            }
            None => return Flat { x: f64::MIN, y: 0. },
        };
        Flat { x: p.x.into(), y: self.floor.row.height - f64::from(p.y) }
    }

    /// Where a point of the flat view's floor is in the picture.
    pub(super) fn floor_to_room(&self, at: Flat) -> Option<(f32, f32)> {
        let room = &self.space.room;
        let x = at.x as f32;
        let rack = room.racks.iter().find(|r| x >= r.own.min.x && x <= r.own.max.x)?;
        let b = rack.own;
        let y = (self.floor.row.height - at.y) as f32;
        let point = match self.side {
            Side::Front => v3(x, y, 0.),
            Side::Rear => v3(b.min.x + b.max.x - x, y, -rack.post),
        };
        let eye = self.space.eye.borrow();
        eye.now.frame(eye.size.0, eye.size.1).project(rack.out(point))
    }

    /// Where a port is in the window, from whichever side it faces. Used by tests.
    pub fn port_in_room(&self, port: &PortRef) -> Option<gpui_kit::Point<Pixels>> {
        let place = self.space.room.port_in_room(self.document(), port)?;
        let eye = self.space.eye.borrow();
        let (x, y) = eye.now.frame(eye.size.0, eye.size.1).project(place)?;
        Some(self.camera.borrow().bounds.origin + point(px(x), px(y)))
    }

    /// Turns the camera as a drag of the pointer does. Used by tests.
    pub fn turn_room(&mut self, turn: f32, tilt: f32, cx: &mut Context<Self>) {
        self.steer(cx, |camera, _| camera.turn(turn, tilt));
    }

    /// The camera's turn and tilt. Used by tests.
    pub fn bearing(&self) -> (f32, f32) {
        let eye = self.space.eye.borrow();
        (eye.now.yaw, eye.now.pitch)
    }

    /// Where the camera is and looks. Used by tests.
    pub(in crate::rack) fn camera_stands(&self) -> String {
        format!("{:?}", self.space.eye.borrow().to)
    }

    /// What a screen reader says about where the camera is.
    fn bearing_words(&self) -> &'static str {
        let yaw = self.space.eye.borrow().to.yaw;
        let eighth = ((yaw / (PI / 4.)).round() as i32).rem_euclid(8);
        [
            "from the front",
            "from the front right",
            "from the right",
            "from the rear right",
            "from the rear",
            "from the rear left",
            "from the left",
            "from the front left",
        ]
        .get(eighth as usize)
        .copied()
        .unwrap_or("from the front")
    }
}

#[cfg(test)]
mod tests {
    use super::{Eye, smooth};

    #[test]
    fn a_slow_computer_gets_less_detail_and_a_fast_one_gets_it_back() {
        let mut eye = Eye::default();
        (0..40).for_each(|_| eye.keep_up(20., true));
        assert!((eye.thrift - 2.4).abs() < 1e-3);
        (0..200).for_each(|_| eye.keep_up(1., true));
        assert_eq!(eye.thrift, 1.);
        // One that is slow to draw at rest starts with less when it moves.
        eye.keep_up(12., false);
        assert!(eye.thrift > 1.);
    }

    #[test]
    fn moving_between_views_starts_and_ends_gently() {
        assert_eq!((smooth(0.), smooth(1.), smooth(5.)), (0., 1., 1.));
        assert!(smooth(0.05) < 0.01 && smooth(0.95) > 0.99);
    }
}
