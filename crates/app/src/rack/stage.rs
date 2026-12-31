//! The stage: draws the racks, and turns the pointer into moves and cables.

use std::{collections::HashSet, rc::Rc};

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::fit;
use nexmap_model::{Id, Point, PortRef, Rect};
use nexmap_rack::{
    Width,
    faceplate::Detail,
    joining::facts,
    layout::{UNIT_MM, unit_at},
    placement::{Fixing, Slot},
    power::kilowatts,
};

use super::{
    aim,
    bits::{segments, tool},
    connect::wire_words,
    floor::Hit,
    kinds::KEY_BESIDE,
    notes,
    paint::{self, Look},
    palette::hex,
    rooms::{Later, Named},
    view::{Gesture, Instead, RackDesigner, Schedule, What},
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    editor::{MIN_SCALE, Viewport},
    motion::{self, Beat, Motion, Run},
    theme::{MONO, Signal},
    tour::marked,
    ui::{Tone, badge, eyebrow},
};

/// Pointer travel, in pixels, before a press becomes a drag.
const DRAG_THRESHOLD: f64 = 4.;
/// The room that the words about a run take at the foot of the stage.
const TRACE_ROOM: f32 = 96.;
/// How tall what is said at the foot is, on one line. A window that waits for it leaves this free.
pub(super) const NOTICE: Rems = Rems(2.25);

/// How near a view is, as the tools say it.
pub(crate) fn percent(scale: f64) -> f64 {
    (scale * 100.).round()
}

fn between(a: Point, b: Point) -> Rect {
    Rect { x: a.x.min(b.x), y: a.y.min(b.y), width: (a.x - b.x).abs(), height: (a.y - b.y).abs() }
}

impl RackDesigner {
    fn on_stage(&self, at: gpui_kit::Point<Pixels>) -> bool {
        self.camera.borrow().bounds.contains(&at)
    }

    /// A window position as stage pixels.
    pub(super) fn local(&self, at: gpui_kit::Point<Pixels>) -> Point {
        let p = at - self.camera.borrow().bounds.origin;
        Point { x: p.x.into(), y: p.y.into() }
    }

    fn on_floor(&self, at: gpui_kit::Point<Pixels>) -> Point {
        self.scene(self.local(at))
    }

    /// A place on the stage as a point of the floor.
    fn scene(&self, at: Point) -> Point {
        if self.space.on { self.room_to_floor(at) } else { self.camera.borrow().view.to_scene(at) }
    }

    /// Where a point of the floor is in the window. Used by tests.
    pub fn window_point(&self, at: Point) -> gpui_kit::Point<Pixels> {
        let camera = self.camera.borrow();
        let p = match self.space.on {
            true => {
                self.floor_to_room(at).map_or(Point::default(), |(x, y)| Point { x: x.into(), y: y.into() })
            }
            false => camera.view.to_screen(at),
        };
        camera.bounds.origin + point(px(p.x as f32), px(p.y as f32))
    }

    /// The middle of a rack's unit on the floor. Used by tests.
    pub fn unit_point(&self, rack: &str, ru: i32) -> Option<Point> {
        let index = self.floor.place_of(&Id::from(rack))?;
        let at = self.floor.slot_at(index, &Slot::new(ru, 1))?;
        Some(at.center())
    }

    /// The middle of a port on the floor, when it faces this way. Used by tests.
    pub fn port_point(&self, port: &PortRef) -> Option<Point> {
        paint::find_port(&self.floor, self.side, (self.only(), self.focused()), port).map(|r| r.center())
    }

    pub(super) fn only(&self) -> Option<usize> {
        self.active().filter(|_| self.single)
    }

    fn hit(&self, at: Point, cx: &App) -> Option<Hit> {
        let camera = self.camera.borrow();
        let (view, detail) = (camera.view, camera.detail);
        let scale = view.scale;
        drop(camera);
        if let Some(note) = self.note_at(at, scale) {
            return Some(Hit::Note(note));
        }
        let index = self.floor.row.cabinets.iter().position(|c| !c.hidden && c.rect.contains(at));
        let index = index.filter(|i| self.sees(*i));
        // The name of a room stays on the stage, over its racks as well.
        if self.only().is_none()
            && let Some(hit) = self.name_at(at, view)
        {
            return Some(hit);
        }
        let (mut device, mut port) = (None, None);
        if let Some(index) = index {
            for id in self.floor.gear.get(index).into_iter().flatten().rev() {
                let Some(shared) = self.document().devices.get_shared(id.as_str()) else { continue };
                let Some(place) = self.floor.seen_at(index, shared, self.side) else { continue };
                if !place.contains(at) {
                    continue;
                }
                device = Some(id.clone());
                if detail == Detail::Full
                    && let Some(plan) = self.faces.borrow_mut().get(shared, self.side, Detail::Full)
                {
                    // A little slack, so small ports are easy to hit.
                    let (x, y) = (at.x - place.x, at.y - place.y);
                    port = plan
                        .ports
                        .iter()
                        .map(|p| (aim::beside(p.rect, x, y), p))
                        .filter(|(off, _)| *off < 0.8)
                        .min_by(|a, b| a.0.total_cmp(&b.0))
                        .map(|(off, p)| aim::Near {
                            what: PortRef { device_id: id.clone(), iface_id: p.id.clone() },
                            off: off * scale,
                        });
                }
                break;
            }
        }
        if device.is_none()
            && let Some(index) = index
            && let Some(c) = self.floor.cabinet(index)
        {
            let at = Point { x: at.x - c.x, y: at.y - c.y };
            device = super::brackets::unit_at(&self.floor, index, at);
        }
        let work = self.work.as_ref().filter(|_| self.cables);
        let cable = work.and_then(|work| paint::cable_at(&self.floor, &self.look(cx), work, at, cx));
        // From afar cables are everywhere, and gear is meant beside them.
        let cable = cable.filter(|c| c.off == 0. || detail == Detail::Full || index.is_none());
        if let Some(hit) = self.on_top(port, cable) {
            return Some(hit);
        }
        // The roof and the base of a cabinet are where it is picked up.
        let edge =
            index.filter(|_| self.only().is_none()).and_then(|i| self.floor.cabinet(i)).is_some_and(|c| {
                let end = nexmap_rack::layout::CABINET_END_MM * 0.8;
                at.y < c.y + end || at.y > c.y + c.height - end
            });
        let hit = device.map(Hit::Device).or(index.map(if edge { Hit::Plate } else { Hit::Cabinet }));
        // So does its name, below it.
        hit.or_else(|| self.named_at(at, view).map(Hit::Plate))
    }

    /// Where the name of a rack stands on the stage: its middle, and the line it is written on.
    pub(super) fn name_under(&self, index: usize, view: Viewport) -> Option<Point> {
        let (rack, cabinet) = (self.floor.rack(index)?, self.floor.cabinet(index)?);
        let (foot, lower) = paint::foot_of(&self.floor, self.only().is_some(), rack, cabinet);
        let foot = view.to_screen(foot);
        Some(Point { x: foot.x, y: foot.y + lower + 24. })
    }

    /// The middle of a rack's name in the window. Used by tests.
    pub fn rack_name_point(&self, rack: &str) -> Option<gpui_kit::Point<Pixels>> {
        let camera = self.camera.borrow();
        let at = self.name_under(self.floor.place_of(&Id::from(rack))?, camera.view)?;
        Some(camera.bounds.origin + point(px(at.x as f32), px(at.y as f32)))
    }

    /// The rack whose name is at a point of the floor.
    fn named_at(&self, at: Point, view: Viewport) -> Option<usize> {
        let at = view.to_screen(at);
        let near = |i: usize| {
            let Some((name, cabinet)) = self.name_under(i, view).zip(self.floor.cabinet(i)) else {
                return false;
            };
            let wide = (cabinet.width * view.scale + 40.).max(60.) / 2.;
            (at.y - name.y).abs() <= 12. && (at.x - name.x).abs() <= wide
        };
        (0..self.floor.racks.len())
            .find(|i| self.sees(*i) && self.floor.row.cabinets.get(*i).is_some_and(|c| !c.hidden) && near(*i))
    }

    /// The note under a point, the one drawn last first.
    fn note_at(&self, at: Point, scale: f64) -> Option<Id> {
        let index = self.only()?;
        let (rack, aside) = (self.floor.racks.get(index)?, notes::beside(self.names, scale));
        nexmap_rack::notes::on_rack(self.document(), rack.as_str())
            .filter(|n| notes::place(&self.floor, index, n, aside).is_some_and(|r| r.contains(at)))
            .last()
            .map(|n| n.id.clone())
    }

    /// Where a note is on the floor now.
    fn note_area(&self, id: &Id) -> Option<Rect> {
        let scale = self.camera.borrow().view.scale;
        let note = self.document().objects.get(id.as_str())?;
        notes::place(&self.floor, self.only()?, note, notes::beside(self.names, scale))
    }

    /// Whether a point is on the edge that changes a note's width.
    fn on_note_edge(&self, id: &Id, at: Point) -> bool {
        let reach = 6. / self.camera.borrow().view.scale;
        self.note_area(id).is_some_and(|r| r.x + r.width - at.x <= reach)
    }

    /// What is under a place in the window.
    pub(super) fn under_window(&self, position: gpui_kit::Point<Pixels>, cx: &App) -> Option<Hit> {
        self.under(position, self.on_floor(position), cx)
    }

    /// What is under the pointer, at a window position or its place on the floor.
    fn under(&self, position: gpui_kit::Point<Pixels>, at: Point, cx: &App) -> Option<Hit> {
        if self.space.on { self.hit_room(self.local(position), cx) } else { self.hit(at, cx) }
    }

    /// The port at a place on the stage, whatever lies over it.
    fn port_beneath(&mut self, local: Point, cx: &App) -> Option<PortRef> {
        let was = std::mem::replace(&mut self.cable_tool, true);
        let hit = if self.space.on { self.hit_room(local, cx) } else { self.hit(self.scene(local), cx) };
        self.cable_tool = was;
        match hit {
            Some(Hit::Port(port)) => Some(port),
            _ => None,
        }
    }

    // ---- the pointer -----------------------------------------------------

    pub(super) fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        self.pointer = event.position;
        // A press is on what is there, and not on what is still on its way.
        self.slides.settle();
        self.popup = None;
        let clicks = if std::mem::replace(&mut self.pressed_here, true) { event.click_count } else { 1 };
        self.right = (event.button == MouseButton::Right && !self.space_held).then_some(event.position);
        let (local, at) = (self.local(event.position), self.on_floor(event.position));
        if self.space.on && self.press_room(event, local, cx) {
            return;
        }
        if event.button != MouseButton::Left || self.space_held {
            self.gesture = Gesture::Pan { last: local };
            return;
        }
        if let Some(what) = self.placing.as_ref().map(|p| p.what.clone()) {
            self.aim_at(Some(at), cx);
            let width = self.placing.as_ref().map_or(Width::Full, |p| p.width);
            let placed = self.put_down(cx);
            if self.later.is_some() {
                return;
            }
            if !placed || event.modifiers.shift {
                self.arm(what, 0, cx);
                self.set_width(width, cx);
            }
            return;
        }
        let hit = self.under(event.position, at, cx);
        if let Some(from) = self.cable_from.clone() {
            let ends = hit.as_ref().and_then(|h| self.ends_meant(&from, h));
            match (ends, &hit) {
                (Some((start, port)), _) => {
                    self.cable_from = Some(start);
                    self.pick_port(port, cx);
                }
                (None, Some(Hit::Device(id))) if *id != from.device_id => {
                    self.say_miss(id, &from, cx);
                }
                _ => {}
            }
            return;
        }
        self.start_found = None;
        let hit = match hit {
            // With the tool on, a press anywhere on gear starts from a free port.
            Some(Hit::Device(id)) if self.cable_tool => match self.port_meant(&Hit::Device(id.clone()), None)
            {
                Some(port) => {
                    self.start_found = Some(port.clone());
                    Some(Hit::Port(port))
                }
                None => return self.refuse(self.no_port(&id, false), cx),
            },
            hit => hit,
        };
        let add = event.modifiers.shift || event.modifiers.secondary(cx);
        match &hit {
            Some(Hit::Device(id)) => {
                let (id, session) = (id.clone(), self.session.clone());
                session.update(cx, |session, cx| {
                    if add {
                        session.toggle(&id, cx);
                    } else if !session.selection().contains(&id) {
                        session.select(HashSet::from([id.clone()]), false, cx);
                    }
                });
                audio::play(Sound::Select, cx);
            }
            Some(Hit::Port(_)) => {}
            Some(Hit::Note(note)) => {
                audio::play(Sound::Select, cx);
                self.choose_note(note.clone(), cx);
            }
            Some(Hit::Cable(cable)) => {
                audio::play(Sound::Select, cx);
                match add {
                    true => self.toggle_cable(cable.clone(), cx),
                    false => self.choose_cable(cable.clone(), cx),
                }
            }
            Some(Hit::Plate(index)) => {
                let index = *index;
                audio::play(Sound::Select, cx);
                let (range, more) = (event.modifiers.shift, event.modifiers.secondary(cx));
                self.pick_rack(index, range, more, cx);
                if clicks == 2 && !add {
                    let rack = self.floor.racks.get(index).cloned();
                    self.later = rack.map(|id| Later::Name(Named::Rack(id)));
                    self.gesture = Gesture::None;
                    return;
                }
                if add {
                    self.gesture = Gesture::None;
                    return;
                }
            }
            Some(Hit::Area(index)) => {
                let index = *index;
                if self.press_area(index, at, clicks, cx) {
                    return;
                }
            }
            Some(Hit::Cabinet(index)) => {
                if !add {
                    self.clear_selection(cx);
                }
                if let Some(rack) = self.floor.racks.get(*index).cloned() {
                    self.go_to_rack(rack, cx);
                }
                self.gesture = Gesture::Marquee { from: at, to: at, add, racks: false };
                cx.notify();
                return;
            }
            Some(Hit::Tool(..)) => {}
            // With Shift or Control, a box from the ground chooses racks.
            None if add && !self.space.on && self.only().is_none() => {
                self.gesture = Gesture::Marquee { from: at, to: at, add, racks: true };
                return;
            }
            None => {
                self.clear_selection(cx);
                self.gesture = Gesture::Pan { last: local };
                return;
            }
        }
        self.gesture = Gesture::Press { from: local, hit };
        cx.notify();
    }

    pub(super) fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.keep_fields(cx);
        self.cable = None;
        self.note = None;
        self.area = None;
        self.picked.clear();
        self.unfollow(cx);
        self.session.update(cx, |session, cx| session.select(HashSet::new(), false, cx));
        cx.notify();
    }

    pub(super) fn drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        // The button can come up outside the window, where no event reaches us.
        if event.pressed_button.is_none() && !matches!(self.gesture, Gesture::None) {
            self.right = None;
            self.release(cx);
        }
        if let Some(from) = self.right {
            let by = event.position - from;
            if f64::from(by.x).hypot(by.y.into()) >= DRAG_THRESHOLD {
                self.right = None;
            } else if matches!(self.gesture, Gesture::Pan { .. }) {
                // A hand is never quite still, and this may be a press for the menu.
                return;
            }
        }
        self.pointer = event.position;
        let (local, at) = (self.local(event.position), self.on_floor(event.position));
        let over = self.on_stage(event.position);
        match self.gesture.clone() {
            Gesture::None if self.placing.is_some() => {
                if over {
                    self.aim_at(Some(at), cx);
                    cx.notify();
                }
            }
            Gesture::None => {
                let hit = if over { self.under(event.position, at, cx) } else { None };
                self.hover_over(hit, cx);
            }
            Gesture::Pan { last } => {
                self.pan(local.x - last.x, local.y - last.y, cx);
                self.gesture = Gesture::Pan { last: local };
            }
            Gesture::Press { from, hit } => {
                if (local.x - from.x).hypot(local.y - from.y) >= DRAG_THRESHOLD {
                    self.start_drag(hit, from, at, cx);
                }
            }
            Gesture::Library { from } => {
                let moved = event.position - from;
                if f64::from(moved.x).hypot(moved.y.into()) >= DRAG_THRESHOLD {
                    self.gesture = Gesture::Carry;
                    self.aim_at(over.then_some(at), cx);
                    cx.notify();
                }
            }
            Gesture::Carry => {
                self.aim_at(over.then_some(at), cx);
                // The picture in the hand follows the pointer.
                cx.notify();
            }
            Gesture::Cable { from, moving, .. } => {
                let ends = self.under(event.position, at, cx).and_then(|h| match moving {
                    Some(_) => Some((from.clone(), self.port_meant(&h, Some(&from))?)),
                    None => self.ends_meant(&from, &h),
                });
                let (from, port) = match ends {
                    Some((start, port)) => (start, Some(port)),
                    None => (from, None),
                };
                self.hover = port.filter(|p| *p != from).map(Hit::Port);
                self.gesture = Gesture::Cable { from, to: at, moving };
                cx.notify();
            }
            Gesture::Note { id, grab, widen, .. } => {
                let corner = if widen { at } else { Point { x: at.x - grab.x, y: at.y - grab.y } };
                self.drag_note(&id, corner, widen, cx);
            }
            Gesture::Rack { rack, grab, .. } => {
                self.gesture = Gesture::Rack { rack, grab, to: at };
                cx.notify();
            }
            Gesture::Area { area, .. } => {
                self.gesture = Gesture::Area { area, to: at };
                cx.notify();
            }
            Gesture::Marquee { from, add, racks, .. } => {
                self.gesture = Gesture::Marquee { from, to: at, add, racks };
                cx.notify();
            }
        }
    }

    fn start_drag(&mut self, hit: Option<Hit>, from: Point, at: Point, cx: &mut Context<Self>) {
        // A cable is not dragged, so what is meant is the free port that it lies over.
        let hit = match hit {
            Some(Hit::Cable(_)) => {
                self.port_beneath(from, cx).filter(|p| self.plug_in(p).is_none()).map(Hit::Port)
            }
            hit => hit,
        };
        match hit {
            Some(Hit::Port(port)) => {
                self.unfollow(cx);
                // A port in use gives up its end of the cable.
                let (from, moving) = match self.plug_in(&port) {
                    Some((moving, far)) => (far, Some(moving)),
                    None => (port, None),
                };
                self.gesture = Gesture::Cable { from, to: at, moving };
            }
            Some(Hit::Plate(rack)) if self.only().is_none() => {
                let start = self.camera.borrow().view.to_scene(from);
                let Some(cabinet) = self.floor.cabinet(rack) else { return };
                let grab = Point { x: start.x - cabinet.x, y: start.y - cabinet.y };
                self.gesture = Gesture::Rack { rack, grab, to: at };
            }
            Some(Hit::Area(area)) if self.floor.area(area).is_some_and(|a| a.place.is_some()) => {
                self.gesture = Gesture::Area { area, to: at };
            }
            Some(Hit::Note(id)) => {
                let start = self.camera.borrow().view.to_scene(from);
                let Some(area) = self.note_area(&id) else { return };
                let widen = self.on_note_edge(&id, start);
                // The view would shift under the note if it kept fitting itself.
                self.camera.borrow_mut().auto = false;
                let grab = Point { x: start.x - area.x, y: start.y - area.y };
                let was = self.document().objects.get(id.as_str()).map(|o| o.bounds()).unwrap_or_default();
                self.gesture = Gesture::Note { id, grab, widen, was };
            }
            Some(Hit::Device(id)) => {
                let Some(device) = self.floor.device(&id) else { return };
                if device.is_locked() {
                    let text = format!("{} is locked, so it stays where it is.", device.name);
                    self.gesture = Gesture::None;
                    self.refuse(text, cx);
                    return;
                }
                let start = self.scene(from);
                let index = device.rack_id.as_ref().and_then(|r| self.floor.place_of(r));
                let grab = index
                    .and_then(|i| {
                        let (rack, cabinet) = (self.floor.rack(i)?, self.floor.cabinet(i)?);
                        // From where a bracket's gear hangs, it is held by its first unit.
                        if start.y - cabinet.y > nexmap_rack::layout::frame_height(rack) {
                            return None;
                        }
                        Some(unit_at(rack, start.y - cabinet.y).saturating_sub(Slot::of(device).ru))
                    })
                    .unwrap_or(0);
                self.carried = self.session.read(cx).selection().iter().cloned().collect();
                self.arm(What::Device(id), grab, cx);
                self.gesture = Gesture::Carry;
                self.aim_at(Some(at), cx);
            }
            _ => self.gesture = Gesture::None,
        }
        self.hover = None;
        cx.notify();
    }

    pub(in crate::rack) fn hover_over(&mut self, hit: Option<Hit>, cx: &mut Context<Self>) {
        if hit == self.hover {
            return;
        }
        self.hover = hit;
        match self.hover.clone() {
            Some(Hit::Port(port)) if self.floor.cabled.contains(&port) => self.follow(&port, cx),
            Some(Hit::Cable(cable)) => {
                if let Some(end) = self.document().rack_cables.get(cable.as_str()).map(|c| c.a_end.clone()) {
                    self.follow(&end, cx);
                }
            }
            _ => match self
                .cable
                .as_ref()
                .filter(|_| self.beside.is_empty())
                .and_then(|c| self.document().rack_cables.get(c.as_str()))
            {
                Some(cable) => {
                    let end = cable.a_end.clone();
                    self.follow(&end, cx);
                }
                None => self.unfollow(cx),
            },
        }
        cx.notify();
    }

    /// The button of the mouse has come up, with the window at hand for what that opens.
    pub(super) fn lift(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        // It counts where the button comes up, even if no move to there was told.
        if self.pointer != event.position && !matches!(self.gesture, Gesture::None) {
            let (position, modifiers) = (event.position, event.modifiers);
            self.drag(&MouseMoveEvent { position, modifiers, pressed_button: Some(event.button) }, cx);
        }
        // The next key is for what was just put down, and not for the list it came from.
        if matches!(self.gesture, Gesture::Carry) && self.on_stage(self.pointer) {
            self.focus.focus(window, cx);
        }
        self.release(cx);
        if let Some(at) = self.right.take().filter(|_| event.button == MouseButton::Right)
            && self.on_stage(at)
        {
            self.later = Some(Later::Menu(at));
        }
        self.after_release(window, cx);
    }

    pub(super) fn release(&mut self, cx: &mut Context<Self>) {
        if self.space.on {
            self.release_room(self.local(self.pointer), cx);
        }
        // What a cable is let go over, while it is in the hand and so not in its own way.
        let over = matches!(self.gesture, Gesture::Cable { .. }) && self.on_stage(self.pointer);
        let over = over.then(|| self.under(self.pointer, self.on_floor(self.pointer), cx)).flatten();
        match std::mem::take(&mut self.gesture) {
            Gesture::Carry => {
                if self.on_stage(self.pointer) {
                    self.put_down(cx);
                }
                self.placing = None;
                self.aimed = None;
                self.carried.clear();
            }
            Gesture::Note { .. } => self.session.update(cx, |session, _| session.finish_drag()),
            Gesture::Rack { rack, to, .. } if self.on_stage(self.pointer) => self.drop_rack(rack, to, cx),
            Gesture::Area { area, to } if self.on_stage(self.pointer) => self.drop_area(area, to, cx),
            Gesture::Press { hit: Some(Hit::Tool(area, tool)), .. } => {
                self.later = Some(Later::Tool(area, tool));
            }
            // A press on one of several, without a drag, chooses that one.
            Gesture::Press { hit: Some(Hit::Plate(rack)), .. } if self.picked.len() > 1 => {
                self.picked = self.floor.racks.get(rack).cloned().into_iter().collect();
            }
            Gesture::Press { hit: Some(Hit::Port(port)), .. } if self.cable_tool => {
                self.pick_port(port, cx);
                audio::play(Sound::Select, cx);
            }
            Gesture::Press { hit: Some(Hit::Port(port)), .. } => {
                if let Some(cable) = self.cable_on(&port).map(|c| c.id.clone()) {
                    self.choose_cable(cable, cx);
                } else {
                    let ids = HashSet::from([port.device_id]);
                    self.session.update(cx, |session, cx| session.select(ids, false, cx));
                }
                audio::play(Sound::Select, cx);
            }
            Gesture::Cable { from, moving, .. } => match (self.hover.take(), moving) {
                (Some(Hit::Port(to)), Some(moving)) => {
                    self.move_plug(&moving, to, cx);
                }
                (Some(Hit::Port(to)), None) => {
                    self.connect(from, to, cx);
                }
                // Let go over nothing, a cable stays in the port it was in.
                _ => {
                    if let Some(Hit::Device(id)) = over
                        && id != from.device_id
                    {
                        self.say_miss(&id, &from, cx);
                    }
                }
            },
            Gesture::Marquee { from, to, racks: true, .. } => {
                let area = between(from, to);
                let inside = (0..self.floor.racks.len())
                    .filter(|i| self.sees(*i) && self.floor.cabinet(*i).is_some_and(|c| c.intersects(&area)));
                let inside: Vec<Id> = inside.filter_map(|i| self.floor.racks.get(i).cloned()).collect();
                if !inside.is_empty() {
                    let mut all = self.picked.clone();
                    all.extend(inside.into_iter().filter(|id| !self.picked.contains(id)));
                    self.pick_racks(all, cx);
                }
            }
            Gesture::Marquee { from, to, add, .. } => {
                let area = between(from, to);
                let scale = self.camera.borrow().view.scale;
                if area.width.max(area.height) * scale >= DRAG_THRESHOLD {
                    let inside: HashSet<Id> = (0..self.floor.racks.len())
                        .filter(|i| self.sees(*i))
                        .flat_map(|i| self.floor.gear[i].iter().map(move |id| (i, id)))
                        .filter(|(i, id)| {
                            self.floor
                                .device(id)
                                .and_then(|d| self.floor.seen_at(*i, d, self.side))
                                .is_some_and(|place| place.intersects(&area))
                        })
                        .map(|(_, id)| id.clone())
                        .collect();
                    self.session.update(cx, |session, cx| session.select(inside, add, cx));
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn pan(&mut self, dx: f64, dy: f64, cx: &mut Context<Self>) {
        if self.space.on {
            return self.drag_room(dx, dy, cx);
        }
        let mut camera = self.camera.borrow_mut();
        camera.view.pan(dx, dy);
        camera.auto = false;
        camera.glide = None;
        drop(camera);
        cx.notify();
    }

    pub(super) fn zoom(&mut self, factor: f64, at: Option<Point>, cx: &mut Context<Self>) {
        if self.space.on {
            return self.zoom_room(factor, at, cx);
        }
        let mut camera = self.camera.borrow_mut();
        let size = camera.bounds.size;
        let at = at.unwrap_or(Point { x: f64::from(size.width) / 2., y: f64::from(size.height) / 2. });
        camera.view.zoom(factor, at, MIN_SCALE);
        camera.auto = false;
        camera.glide = None;
        drop(camera);
        cx.notify();
    }

    fn scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(20.));
        let (dx, dy) = (f64::from(delta.x), f64::from(delta.y));
        let held = event.modifiers.secondary(cx) || event.modifiers.control;
        if crate::settings::with(cx, |s| s.wheel_zooms(held)) {
            let factor = crate::settings::with(cx, |s| s.zoom_factor(dy));
            self.zoom(factor, Some(self.local(event.position)), cx);
        } else if event.modifiers.shift && dx == 0. {
            self.pan(dy, 0., cx);
        } else {
            self.pan(dx, dy, cx);
        }
        // Something else is under the pointer now.
        self.pointer = event.position;
        if matches!(self.gesture, Gesture::None) && self.placing.is_none() {
            let at = self.on_floor(event.position);
            let hit = self.under(event.position, at, cx).filter(|_| self.on_stage(event.position));
            self.hover_over(hit, cx);
        }
    }

    // ---- drawing ---------------------------------------------------------

    pub(super) fn look(&self, cx: &App) -> Look {
        let (now, motion) = (cx.background_executor().now(), Motion::of(cx));
        let since = |at: std::time::Instant, beat: Beat| Run::new(beat, at).at(now, motion);
        let wire = match (&self.gesture, &self.cable_from) {
            (Gesture::Cable { from, to, moving }, _) => Some((from.clone(), *to, moving.clone())),
            (_, Some(from)) => Some((from.clone(), self.on_floor(self.pointer), self.moving.clone())),
            _ => None,
        };
        let holding = wire.as_ref().and_then(|(from, ..)| self.takes(from));
        let lifted = wire.as_ref().and_then(|(.., moving)| moving.as_ref()).map(|m| m.cable.clone());
        let cabled = lifted.as_ref().and_then(|c| self.document().rack_cables.get(c.as_str()));
        let colour = cabled.map_or(self.cable_colour.as_ref(), |c| c.color.as_str());
        let wire_colour = hex(colour).unwrap_or(Signal::of(cx).spark);
        let wire = wire.and_then(|(from, to, moving)| {
            let shown = (self.only(), self.focused());
            let seen = |port| paint::find_port(&self.floor, self.side, shown, port);
            // The far end may be on the other side, or in a rack that is not shown.
            // Gear without ports yet is held by its middle.
            let whole = |port: &PortRef| {
                let device = self.floor.device(&port.device_id)?;
                let rack = self.floor.place_of(device.rack_id.as_ref()?)?;
                self.floor.seen_at(rack, device, self.side)
            };
            let origin = moving.as_ref().map(|m| &m.origin);
            let start = seen(&from).or_else(|| seen(origin?)).or_else(|| whole(&from))?.center();
            let ok = match &self.hover {
                Some(Hit::Port(port)) => self.may_end(&from, moving.as_ref(), port),
                _ => true,
            };
            Some((start, to, ok))
        });
        // The room is one picture that is kept, so there it is simply on or off.
        let how = if self.space.on { Motion::still() } else { motion };
        let (helped, helping) = self.proposed.frame(now, how);
        let helped = if self.failure.is_none() && self.shows_helps() { helped } else { Vec::new() };
        let camera = self.camera.borrow();
        Look {
            view: camera.view,
            side: self.side,
            only: self.only(),
            zone: self.focused(),
            area: self.area.as_ref().and_then(|a| self.floor.area_with(a.as_ref())),
            whole: self.whole,
            drop: self.drop_mark(),
            aimed: self.aimed.filter(|_| self.placing.is_some()),
            held: self.held(),
            picked: (0..self.floor.racks.len()).filter(|i| self.is_picked(*i)).collect(),
            active: self.active(),
            detail: camera.detail,
            names: self.names,
            health: true,
            cables: self.cables,
            kinds: self.kinds(),
            selection: self.session.read(cx).selection().clone(),
            chosen: self.chosen_cables(),
            lifted,
            note: self.note.clone(),
            hover: self.hover.clone(),
            trace: self.trace.as_ref().map(|(t, ..)| t.clone()),
            traced: self.trace.as_ref().map_or(1., |(.., at)| motion::follow(since(*at, Beat::Trace))),
            ghosts: match &self.placing {
                Some(placing) => placing.ghosts.clone(),
                // While a feed fails, what that does is what there is to see.
                None => self.proposed_strip().filter(|_| self.failure.is_none()).into_iter().collect(),
            },
            helped,
            helping,
            lit: self.placing.as_ref().map(|p| {
                let (span, fixing) = self.shape_in_hand();
                (span, fixing, p.lit.clone())
            }),
            failure: self.failure.map(|(feed, at)| (feed, motion::come(since(at, Beat::Light)))),
            sliding: if self.space.on {
                Default::default()
            } else {
                self.slides.frame(camera.view.scale, now, motion)
            },
            tints: Rc::new(self.tints(cx).0),
            wire,
            holding,
            wire_colour,
            marquee: match self.gesture {
                Gesture::Marquee { from, to, .. } => Some(between(from, to)),
                _ => None,
            },
            found: self.found.iter().map(|f| f.device.clone()).collect(),
            beside: if self.key_shows() { KEY_BESIDE } else { 0. },
        }
    }

    /// The height and kind of place that what is in hand takes.
    fn shape_in_hand(&self) -> (i32, Fixing) {
        let slot = match self.placing.as_ref().map(|p| &p.what) {
            Some(What::Gear(gear)) => gear.slot(1, gear.span),
            Some(What::Device(id)) => self.floor.device(id).map_or(Slot::new(1, 1), Slot::of),
            None => Slot::new(1, 1),
        };
        let tall = self.placing.as_ref().is_some_and(|p| matches!(p.what, What::Gear(g) if g.full_height));
        (if tall { i32::MAX } else { slot.span }, slot.fixing)
    }

    /// What a screen reader says about the stage: where the selection is.
    pub(super) fn stage_words(&self, cx: &App) -> String {
        let chosen = self.chosen(cx);
        if let Some(place) = &self.area {
            let area = self.floor.area_with(place.as_ref()).and_then(|i| self.floor.area(i));
            let racks = area.map_or(0, |a| a.racks.len());
            let racks = if racks == 1 { "1 rack".to_owned() } else { format!("{racks} racks") };
            return format!("Room {}, {racks}", nexmap_rack::areas::name(self.document(), place.as_ref()));
        }
        if self.picked.len() > 1 {
            return format!("{} racks selected", self.picked.len());
        }
        let Some(rack) = self.active().and_then(|i| self.floor.rack(i)) else { return "No racks".into() };
        let count = self.active().and_then(|i| self.floor.gear.get(i)).map_or(0, Vec::len);
        let place =
            format!("{}, {} units, {count} devices, seen from the {}", rack.name, rack.ru_height, self.side);
        if let Some(ghost) = self.placing.as_ref().and_then(|p| p.ghosts.first()) {
            return format!("{}. {place}", ghost.label);
        }
        match chosen.as_slice() {
            [] => place,
            [one] => format!("{}, {}. {place}", one.name, Slot::of(one).describe()),
            many => format!("{} devices selected. {place}", many.len()),
        }
    }

    pub(super) fn render_stage(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut look = self.look(cx);
        let (floor, work, faces, camera) =
            (self.floor.clone(), self.work.clone(), self.faces.clone(), self.camera.clone());
        let said = percent(camera.borrow().view.scale);
        let cursor = match &self.gesture {
            Gesture::Pan { .. } => CursorStyle::ClosedHand,
            Gesture::Carry | Gesture::Rack { .. } | Gesture::Area { .. } => CursorStyle::ClosedHand,
            _ if self.space_held => CursorStyle::OpenHand,
            Gesture::Cable { .. } => CursorStyle::Crosshair,
            Gesture::Note { widen: true, .. } => CursorStyle::ResizeLeftRight,
            Gesture::Note { .. } => CursorStyle::ClosedHand,
            _ if self.placing.is_some() || self.cable_from.is_some() => CursorStyle::Crosshair,
            _ => match &self.hover {
                Some(Hit::Port(_)) => CursorStyle::Crosshair,
                Some(Hit::Device(_)) if self.cable_tool => CursorStyle::Crosshair,
                Some(Hit::Note(id)) if self.on_note_edge(id, self.on_floor(self.pointer)) => {
                    CursorStyle::ResizeLeftRight
                }
                Some(Hit::Plate(_)) if self.only().is_some() => CursorStyle::PointingHand,
                Some(Hit::Note(_) | Hit::Plate(_)) => CursorStyle::OpenHand,
                Some(Hit::Device(_) | Hit::Cable(_) | Hit::Area(_) | Hit::Tool(..)) => {
                    CursorStyle::PointingHand
                }
                _ => CursorStyle::Arrow,
            },
        };
        let spark = Signal::of(cx).spark;
        let words = self.stage_words(cx);

        div()
            .id("rack-stage")
            .debug_selector(|| "rack-stage".into())
            .key_context("RackStage")
            .track_focus(&self.focus)
            .role(Role::Group)
            .aria_label(words)
            .aria_description(
                "Arrow keys choose gear, racks and empty rooms. Alt with an arrow moves them. Delete removes them. The menu key has more.",
            )
            .relative()
            .size_full()
            .overflow_hidden()
            .cursor(cursor)
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .focus_visible(|el| el.border_color(spark))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::press))
            .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over && matches!(this.gesture, Gesture::None) {
                    this.hover_over(None, cx);
                }
            }))
            .on_scroll(cx.listener(|this, event, _, cx| this.scroll(event, cx)))
            .on_pinch(cx.listener(|this, event: &PinchEvent, _, cx| {
                this.zoom(1. + f64::from(event.delta), Some(this.local(event.position)), cx);
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "space" && !this.space_held {
                    this.space_held = true;
                    cx.notify();
                }
            }))
            .on_key_up(cx.listener(|this, event: &KeyUpEvent, _, cx| {
                if event.keystroke.key == "space" {
                    this.space_held = false;
                    cx.notify();
                }
            }))
            .child(
                canvas(
                    move |bounds, window, cx| {
                        let mut camera = camera.borrow_mut();
                        camera.bounds = bounds;
                        if camera.auto && bounds.size.width > px(0.) {
                            let target = paint::fit(&floor, work.as_deref(), &look, bounds);
                            camera.view = match camera.glide {
                                Some((from, _, since)) => {
                                    let (now, motion) = (cx.background_executor().now(), Motion::of(cx));
                                    let run = Run::new(Beat::Camera, since);
                                    if run.is_over(now, motion) {
                                        camera.glide = None;
                                        target
                                    } else {
                                        motion::go_on(window);
                                        mix(from, target, f64::from(run.way(now, motion)))
                                    }
                                }
                                None => target,
                            };
                            // The tools say how near it is, and were made before this.
                            if percent(camera.view.scale) != said {
                                motion::once_more(window);
                            }
                        }
                        let moving = look.sliding.moving || look.helping || look.traced < 1. || look.failure.is_some_and(|(_, t)| t < 1.);
                        if moving {
                            motion::go_on(window);
                        }
                        camera.detail = camera.detail.for_zoom(camera.view.scale * UNIT_MM);
                        look.view = camera.view;
                        look.detail = camera.detail;
                        (floor, work, look)
                    },
                    move |bounds, (floor, work, look), window, cx| {
                        let faces = &mut faces.borrow_mut();
                        paint::paint(&floor, work.as_deref(), &look, faces, bounds, window, cx);
                    },
                )
                .size_full(),
            )
    }

    /// What floats above the racks.
    pub(super) fn render_floating(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (border, page) = (theme.border, theme.popover);
        let panel = move || {
            div()
                .flex()
                .items_center()
                .gap_1()
                .p_1()
                .rounded(px(5.))
                .border_1()
                .border_color(border)
                .bg(page)
                .occlude()
        };
        let stage = f32::from(self.camera.borrow().bounds.size.width);
        let narrow = stage < 700.;
        // One thing at a time in the corner.
        let quiet = self.run.as_ref().is_none_or(|r| r.next.is_empty()) && self.notice.is_none();
        let schedules = self.schedule.is_none().then(|| {
            if narrow {
                return tool("rack-schedules", Icon::Table, "Schedules", false)
                    .on_click(cx.listener(|this, _, _, cx| this.show_schedule(Some(Schedule::Cables), cx)));
            }
            Button::new("rack-schedules")
                .outline()
                .small()
                .h(px(34.))
                .icon(icon(Icon::Table))
                .label("Schedules")
                .bg(page)
                .on_click(cx.listener(|this, _, _, cx| this.show_schedule(Some(Schedule::Cables), cx)))
        });
        let tools = self.render_tools(cx);
        let (small_button, wide_button) = if narrow { (schedules, None) } else { (None, schedules) };
        let scale = if self.space.on { self.room_scale() } else { self.camera.borrow().view.scale };
        let zoom = percent(scale);
        self.space.zoom_said.set(zoom);
        // Beside the tools at the other corner. What a run offers has buttons that need all the
        // room there is, so where that is too little it goes above them.
        let tools_wide = self.tools_wide.clone();
        let beside = stage - tools_wide.get() - 32.;
        let offers = self.run.as_ref().is_some_and(|r| !r.next.is_empty());
        let (corner, lift) = match offers {
            true if beside < 290. => (stage - 24., 42.),
            true => (beside, 0.),
            false => ((stage - if narrow { 326. } else { 440. }).max(160.), 0.),
        };
        let this = cx.entity().downgrade();
        let measure_tools = canvas(
            move |at: Bounds<Pixels>, window: &mut Window, _: &mut App| {
                let wide = f32::from(at.size.width);
                if (tools_wide.replace(wide) - wide).abs() > 1. {
                    motion::next_frame(window, move |_, cx| {
                        let _ = this.update(cx, |_, cx| cx.notify());
                    });
                }
            },
            |_, (), _, _| (),
        )
        .absolute()
        .inset_0();
        let (trace, aside) = (self.render_trace(cx), self.is_over_trace(corner, lift));
        let (below, above) = if aside { (None, trace) } else { (trace, None) };
        let measure = |own: bool| {
            let tall = self.corner_tall.clone();
            // The words about the run stand below the rest, with a gap, and are taken off again.
            let keep = move |at: Bounds<Pixels>, _: &mut Window, _: &mut App| {
                let height = f32::from(at.size.height);
                tall.set(if own { height } else { tall.get() - height - 8. });
            };
            canvas(keep, |_, (), _, _| ()).absolute().inset_0()
        };
        let below = below.map(|el| el.relative().child(measure(false)));
        div()
            .absolute()
            .inset_0()
            .child(
                div()
                    .absolute()
                    .bottom_3()
                    .right_3()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(measure_tools)
                    .children(
                        wide_button
                            .map(|b| div().debug_selector(|| "rack-schedules".into()).occlude().child(b)),
                    )
                    .children(
                        self.schedule
                            .is_none()
                            .then(|| panel().debug_selector(|| "rack-tools".into()).children(tools)),
                    )
                    .child(
                        panel()
                            .debug_selector(|| "rack-zoom".into())
                            .children(small_button)
                            .child(
                                tool("rack-zoom-out", Icon::ZoomOut, "Zoom out", false)
                                    .on_click(cx.listener(|this, _, _, cx| this.zoom(0.8, None, cx))),
                            )
                            .child(
                                div()
                                    .debug_selector(move || format!("rack-zoom-{zoom}"))
                                    .w(px(38.))
                                    .text_center()
                                    .font_family(MONO)
                                    .text_size(px(10.5))
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!("{zoom}%")),
                            )
                            .child(
                                tool("rack-zoom-in", Icon::ZoomIn, "Zoom in", false)
                                    .on_click(cx.listener(|this, _, _, cx| this.zoom(1.25, None, cx))),
                            )
                            .child(
                                tool("rack-fit", Icon::Fit, "Show everything", false)
                                    .on_click(cx.listener(|this, _, _, cx| this.refit(cx))),
                            ),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .top_3()
                    .left_0()
                    .right_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_2()
                    .children(self.render_hand(cx))
                    .children(self.render_failure(cx).map(|bar| div().max_w_full().px_3().child(bar)))
                    .children(self.render_focus_bar(cx))
                    .children(above.map(|el| el.self_start().ml_3().max_w(px(corner)))),
            )
            .child(
                div()
                    .absolute()
                    .bottom_3()
                    .when(lift > 0., |el| el.bottom(rems(3.75)))
                    .left_3()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap_2()
                    .max_w(px(corner))
                    .child(measure(true))
                    .children(self.render_legend(cx))
                    .children(self.render_kinds(cx))
                    .children(below)
                    .when(quiet && !self.alone, |el| el.child(self.offer.clone()))
                    // Over a window it is shown beside that instead.
                    .children(self.dialog.is_none().then(|| self.render_notice(cx)).flatten())
                    // Lowest, so that its button stays under the pointer when a word comes up.
                    .children(self.render_run(cx)),
            )
            .children(self.tour_marks(cx))
            .children(self.render_renaming(cx))
            .children(self.space.on.then(|| self.render_room_tools(cx)))
            .children(self.render_tip(cx))
    }

    /// The tools that change what a press on the racks means.
    fn render_tools(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let on = self.cable_tool;
        vec![
            marked(
                "rack-cable-tool",
                tool("rack-cable-tool", Icon::Connect, "Cable tool", on)
                    .on_click(cx.listener(move |this, _, _, cx| this.use_cable_tool(!on, cx))),
            )
            .into_any_element(),
            tool("rack-ports", Icon::Port, "Connect ports from lists", false)
                .on_click(cx.listener(|this, _, window, cx| this.open_ports(window, cx)))
                .into_any_element(),
            marked(
                "rack-kinds-open",
                tool("rack-kinds", Icon::ColourBy, "Key of the cables", self.kinds_open)
                    .on_click(cx.listener(|this, _, _, cx| this.open_kinds(!this.kinds_open, cx))),
            )
            .into_any_element(),
            tool("rack-note", Icon::Note, "Add a note", false)
                .on_click(cx.listener(|this, _, window, cx| this.add_note(window, cx)))
                .into_any_element(),
        ]
    }

    /// What is in the hand, and how it will go in. There may be ports beneath, so under the
    /// pointer it fades and lets everything through but to its buttons.
    fn render_hand(&self, cx: &mut Context<Self>) -> Option<Div> {
        let theme = cx.theme();
        let bar = div()
            .flex()
            .items_center()
            .gap_3()
            .pl_3()
            .pr_1p5()
            .py_1p5()
            .rounded(px(5.))
            .border_1()
            .border_color(Signal::of(cx).spark.opacity(0.6))
            .bg(theme.popover)
            .shadow_md()
            .text_sm()
            .debug_selector(|| "rack-hand".into())
            .hover(|bar| bar.opacity(0.15));
        fn own(button: impl IntoElement) -> Div {
            div().debug_selector(|| "rack-hand-button".into()).flex_none().occlude().child(button)
        }
        let cancel = Button::new("rack-hand-cancel")
            .ghost()
            .xsmall()
            .label("Cancel")
            .on_click(cx.listener(|this, _, _, cx| this.disarm(cx)));
        if let Some(from) = &self.cable_from {
            let port = self.moving.as_ref().map_or(from, |m| &m.origin);
            let (device, port) = self.port_name(port);
            let hint = match (&self.moving, self.cable_tool) {
                (Some(_), _) => "Choose the port to move this end to",
                (None, true) => "Choose the other port, or the gear to plug into",
                (None, false) => "Choose the port at the other end",
            };
            return Some(
                bar.child(div().font_weight(FontWeight::MEDIUM).child(format!("{device} {port}")))
                    .child(div().text_color(theme.muted_foreground).child(hint))
                    .child(own(cancel)),
            );
        }
        if self.cable_tool && self.placing.is_none() {
            return Some(
                bar.child(div().font_weight(FontWeight::MEDIUM).child("Cable tool"))
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child("Drag from one unit to another. Each takes its first free port."),
                    )
                    .child(own(Button::new("rack-tool-done")
                        .ghost()
                        .xsmall()
                        .label("Done")
                        .on_click(cx.listener(|this, _, _, cx| this.use_cable_tool(false, cx))))),
            );
        }
        let placing = self.placing.as_ref()?;
        let name = match &placing.what {
            What::Gear(gear) => gear.label.to_owned(),
            What::Device(id) => self.floor.device(id).map(|d| d.name.clone()).unwrap_or_default(),
        };
        let ghost = placing.ghosts.first();
        let aimed = self.aimed.and_then(|i| self.floor.area(i));
        let hint: SharedString = match ghost {
            _ if aimed.is_some() => {
                let room = aimed.and_then(|a| a.place.as_ref());
                let name = nexmap_rack::areas::name(self.document(), room);
                format!("{name} has no rack yet. Let go to add one").into()
            }
            Some(ghost) => match &ghost.reason {
                Some(reason) if ghost.fits => {
                    format!("{reason} It goes in {} instead.", ghost.slot.units()).into()
                }
                Some(reason) => reason.clone(),
                None if ghost.fits => format!("Goes in {}", ghost.slot.describe()).into(),
                None => ghost.label.clone(),
            },
            None if placing.lit.iter().flatten().any(|l| *l) => "Choose a lit slot".into(),
            None => "Nothing here has room for it".into(),
        };
        let tone = match ghost {
            Some(ghost) if !ghost.fits => Tone::Bad.colour(cx),
            Some(ghost) if ghost.reason.is_some() => Tone::Warning.colour(cx),
            _ => theme.muted_foreground,
        };
        let rail = self.shape_in_hand().1 == Fixing::Rail;
        let full = placing.width == Width::Full;
        let this = cx.entity().downgrade();
        Some(
            bar.child(div().font_weight(FontWeight::MEDIUM).flex_none().child(name))
                .child(div().min_w_0().max_w(px(420.)).text_color(tone).child(hint))
                .when(!rail, |el| {
                    el.child(own(segments(
                        "rack-hand-width",
                        "Width",
                        &[(true, "Full"), (false, "Half")],
                        Some(full),
                        cx,
                        move |full, _, cx| {
                            let _ = this.update(cx, |this, cx| {
                                this.set_width(if full { Width::Full } else { Width::Left }, cx);
                            });
                        },
                    )))
                })
                .child(own(cancel)),
        )
    }

    /// What the test of a feed says, and in the same breath how much of what it counts is not in use.
    pub fn feed_words(&self) -> Option<String> {
        let (feed, _) = self.failure?;
        let failure = &self.work.as_ref()?.analysis.failures[usize::from(feed == nexmap_rack::Feed::B)];
        let words = without_heading(&failure.summary());
        Some(match failure.not_in_use.words() {
            Some(counted) => format!("{words}. {counted}"),
            None => words,
        })
    }

    fn render_failure(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (feed, _) = self.failure?;
        let work = self.work.as_ref()?;
        let failure = &work.analysis.failures[usize::from(feed == nexmap_rack::Feed::B)];
        let bad = !failure.dark.is_empty() || !failure.tripped.is_empty() || !failure.overloaded.is_empty();
        let words = self.feed_words()?;
        let tone = match bad {
            true => Tone::Bad,
            // Green is for what is known to go on.
            false if !failure.unknown.is_empty() => Tone::Neutral,
            false => Tone::Good,
        };
        Some(
            div()
                .flex()
                .items_center()
                .gap_3()
                .pl_3()
                .pr_1p5()
                .py_1p5()
                .rounded(px(5.))
                .border_1()
                .border_color(tone.colour(cx).opacity(0.5))
                .bg(cx.theme().popover)
                .shadow_md()
                .text_sm()
                .debug_selector(|| "rack-failure".into())
                .occlude()
                .child(badge(tone, format!("Feed {feed} down"), cx))
                .child(
                    component::live_region::LiveRegion::new("rack-failure", words).min_w_0().max_w(px(620.)),
                )
                .child(
                    div().flex_none().debug_selector(|| "rack-recover".into()).child(
                        Button::new("rack-recover")
                            .outline()
                            .xsmall()
                            .label("Restore")
                            .on_click(cx.listener(|this, _, _, cx| this.fail_feed(None, cx))),
                    ),
                ),
        )
    }

    fn render_legend(&self, cx: &App) -> Option<Div> {
        let (_, legend) = self.tints(cx);
        (!legend.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .p_2p5()
                .rounded(px(5.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().popover)
                .debug_selector(|| "rack-legend".into())
                .occlude()
                .child(eyebrow("Key", cx))
                .children(legend.into_iter().map(|(colour, name, count)| {
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .child(div().size(px(8.)).rounded(px(1.)).bg(colour))
                        .child(div().max_w(px(160.)).truncate().child(name))
                        .child(
                            div()
                                .ml_auto()
                                .pl_3()
                                .font_family(MONO)
                                .text_color(cx.theme().muted_foreground)
                                .child(count.to_string()),
                        )
                }))
        })
    }

    /// Whether the words about a run would come up under the pointer, or push the key under it.
    fn is_over_trace(&self, wide: f32, lift: f32) -> bool {
        let at = self.local(self.pointer);
        let foot = f64::from(f32::from(self.camera.borrow().bounds.size.height));
        self.on_stage(self.pointer)
            && at.x < f64::from(wide + 24.)
            && at.y > foot - f64::from(self.corner_tall.get() + lift + TRACE_ROOM)
    }

    fn render_trace(&self, cx: &App) -> Option<Div> {
        let (_, readout, _) = self.trace.as_ref()?;
        let theme = cx.theme();
        let spark = Signal::of(cx).spark;
        let mut line = div().flex().flex_wrap().items_center().gap_x_2().gap_y_1();
        // Two ports of one panel read as one step.
        let mut steps: Vec<(SharedString, Vec<SharedString>)> = Vec::new();
        for (device, port) in &readout.steps {
            match steps.last_mut() {
                Some((last, ports)) if last == device => ports.push(port.clone()),
                _ => steps.push((device.clone(), vec![port.clone()])),
            }
        }
        for (i, (device, ports)) in steps.into_iter().enumerate() {
            if i > 0 {
                line = line.child(div().w(px(18.)).h(px(1.5)).bg(spark));
            }
            line = line.child(
                div()
                    .flex()
                    .gap_1p5()
                    .text_xs()
                    .child(div().font_weight(FontWeight::MEDIUM).child(device))
                    .child(
                        div().font_family(MONO).text_color(theme.muted_foreground).child(ports.join(" / ")),
                    ),
            );
        }
        let cables =
            if readout.cables == 1 { "1 cable".into() } else { format!("{} cables", readout.cables) };
        let length =
            if readout.feet > 0. { format!(" · {}", self.unit.text(readout.feet)) } else { String::new() };
        let tone = if readout.complete { Tone::Good } else { Tone::Warning };
        Some(
            div()
                .debug_selector(|| "rack-trace".into())
                .occlude()
                .flex()
                .flex_col()
                .gap_2()
                .p_2p5()
                .rounded(px(5.))
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .child(line)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(div().size(px(6.)).flex_none().rounded_full().bg(tone.colour(cx)))
                        .child(div().flex_none().font_family(MONO).child(format!("{cables}{length}")))
                        .child(div().min_w_0().child(readout.end.clone())),
                ),
        )
    }

    pub(super) fn render_notice(&self, cx: &mut Context<Self>) -> Option<Div> {
        let notice = self.notice.as_ref()?;
        let stage = f32::from(self.camera.borrow().bounds.size.width);
        let theme = cx.theme();
        Some(
            div()
                // In pixels, so that text on two lines is measured as such.
                .max_w(px((stage - if stage < 700. { 326. } else { 440. }).max(160.)))
                .min_h(NOTICE)
                .flex()
                .items_center()
                .gap_2p5()
                .pl_3()
                .pr_1p5()
                .py_1p5()
                .rounded(px(5.))
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .shadow_md()
                .text_sm()
                .occlude()
                .child(div().size(px(7.)).flex_none().rounded_full().bg(notice.tone.colour(cx)))
                .child(component::live_region::LiveRegion::new("rack-notice", notice.text.clone()).min_w_0())
                .when(notice.undo.is_some(), |el| {
                    el.child(
                        Button::new("rack-notice-undo")
                            .debug_selector(|| "rack-notice-undo".into())
                            .outline()
                            .xsmall()
                            .label("Undo")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.notice = None;
                                this.undo(cx);
                            })),
                    )
                })
                .when_some(notice.offer.as_ref(), |el, offer| {
                    let button =
                        Button::new("rack-notice-offer").debug_selector(|| "rack-notice-offer".into());
                    let button = match offer {
                        Instead::Wire(_, count, _) => button.primary().label(wire_words(*count)),
                        Instead::InFront(_) => button.outline().label("Put it in front"),
                        Instead::Bring(went) if went.gives.serves(&went.needs).is_none() => {
                            button.outline().label(format!("Take {} along", went.needs.short_words()))
                        }
                        Instead::Bring(_) => button.outline().label("Take the note along"),
                    };
                    el.child(button.xsmall().on_click(cx.listener(|this, _, _, cx| this.take_offer(cx))))
                })
                .child(tool("rack-notice-close", Icon::Close, "Dismiss", false).xsmall().on_click(
                    cx.listener(|this, _, _, cx| {
                        this.notice = None;
                        cx.notify();
                    }),
                )),
        )
    }

    /// A few facts about what is under the pointer.
    fn render_tip(&self, cx: &App) -> Option<Div> {
        let busy = self.popup.is_some() || self.renaming.is_some();
        if !matches!(self.gesture, Gesture::None) || self.placing.is_some() || busy {
            return None;
        }
        let theme = cx.theme();
        let (title, lines) = match self.hover.as_ref()? {
            Hit::Port(port) => {
                let (device, name) = self.port_name(port);
                let port_of = self.floor.device(&port.device_id)?.interface(port.iface_id.as_str())?;
                let mut facts = Vec::new();
                facts.extend(port_of.speed.clone());
                facts.extend(port_of.vlan.map(|v| format!("VLAN {v}")));
                facts.extend(port_of.notes.as_deref().map(nexmap_rack::suggestions::short));
                let state = match (self.floor.cabled.contains(port), self.cable_from.is_some()) {
                    (true, true) if self.moving.is_some() => {
                        "In use. Choose it to swap the two, or to move the other one."
                    }
                    (true, true) => "In use.",
                    (false, true) => "Free.",
                    (true, false) => "In use. Drag to move this end.",
                    (false, false) => "Free. Drag to connect it.",
                };
                let misfit = self.cable_from.as_ref().filter(|from| *from != port);
                let misfit = misfit.and_then(|from| fit::check_ports(self.document(), from, port).err());
                facts.push(misfit.map_or_else(|| state.to_owned(), |misfit| misfit.to_string()));
                (format!("{device} {name}"), facts)
            }
            Hit::Device(id) => {
                let device = self.floor.device(id)?;
                let slot = Slot::of(device);
                let mut facts = vec![slot.describe()];
                let model = [device.vendor.as_deref(), device.model.as_deref()];
                let model = model.into_iter().flatten().collect::<Vec<_>>().join(" ");
                if !model.trim().is_empty() {
                    facts.push(model);
                }
                if let Some(watts) = device.watts.filter(|w| w.is_finite() && *w > 0.) {
                    facts.push(kilowatts(watts));
                }
                if let (Some((feed, _)), Some(work)) = (self.failure, &self.work) {
                    let failure = &work.analysis.failures[usize::from(feed == nexmap_rack::Feed::B)];
                    let rack = device.rack_id.as_ref().and_then(|r| work.analysis.rack(r.as_str()));
                    if let Some((rack, fate)) = rack.and_then(|r| Some((r, r.power.fate(id, failure)?))) {
                        facts.push(fate.text);
                        facts.extend(rack.power.not_in_use.words());
                    }
                }
                (device.name.clone(), facts)
            }
            Hit::Note(id) => {
                // From far off the words on the drawing are too small to read.
                let note = self.document().objects.get(id.as_str())?;
                if self.camera.borrow().view.scale > 0.7 {
                    return None;
                }
                let lines = crate::editor::notes::plain_lines(&note.content, 13);
                let mut lines = lines.iter().map(|l| readable_line(l));
                (lines.next().unwrap_or_default(), lines.collect())
            }
            Hit::Area(index) => {
                let zone = self.floor.area(*index)?;
                let place = zone.place.as_ref();
                let mut facts = vec![nexmap_rack::areas::within(self.document(), place)];
                let note = place.and_then(|id| self.document().locations.get(id.as_str())?.notes.clone());
                facts.extend(
                    note.iter().flat_map(|n| n.lines()).take(4).map(|l| l.chars().take(160).collect()),
                );
                facts.retain(|f| !f.trim().is_empty());
                (nexmap_rack::areas::name(self.document(), place), facts)
            }
            Hit::Tool(_, tool) => (tool.label().to_owned(), Vec::new()),
            Hit::Cable(id) => {
                let cable = self.document().rack_cables.get(id.as_str())?;
                let known = facts(self.document(), cable)?;
                let mut lines = Vec::new();
                lines.extend(cable.label.clone().filter(|l| !l.trim().is_empty()));
                for end in [&cable.a_end, &cable.b_end] {
                    let (device, port) = self.port_name(end);
                    let module = self.floor.device(&end.device_id);
                    let module = module.and_then(|d| d.interface(end.iface_id.as_str())?.module.clone());
                    let module =
                        module.map(|m| fit::Module::find(&m).map_or(m.clone(), |m| m.name.to_owned()));
                    lines.push(match module {
                        Some(module) => format!("{device} {port}, with an {module}"),
                        None => format!("{device} {port}"),
                    });
                }
                lines.push(cable.length_ft.map_or("No length yet".into(), |feet| self.unit.text(feet)));
                lines.extend(self.mark(id).feed.map(|feed| format!("On feed {feed}")));
                if cable.as_is == Some(true) {
                    lines.push("Connected as it is: something belongs in between.".into());
                }
                (known.words(), lines)
            }
            Hit::Cabinet(_) | Hit::Plate(_) => return None,
        };
        let camera = self.camera.borrow();
        let at = self.pointer - camera.bounds.origin;
        let size = camera.bounds.size;
        let left_side = at.x > size.width - px(260.);
        let above = at.y > size.height - px(140.);
        Some(
            div()
                .debug_selector(|| "rack-tip".into())
                .absolute()
                .when(left_side, |el| el.right(size.width - at.x + px(14.)))
                .when(!left_side, |el| el.left(at.x + px(16.)))
                .when(above, |el| el.bottom(size.height - at.y + px(10.)))
                .when(!above, |el| el.top(at.y + px(16.)))
                .max_w(px(240.))
                .px_2p5()
                .py_2()
                .rounded(px(4.))
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .shadow_md()
                .flex()
                .flex_col()
                .gap_0p5()
                .text_xs()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                .children(lines.into_iter().map(|line| div().text_color(theme.muted_foreground).child(line))),
        )
    }

    /// The gear in the hand, drawn beside the pointer while it is outside a rack.
    pub(super) fn render_in_hand(&self, cx: &App) -> Option<Div> {
        let placing = self.placing.as_ref()?;
        if !matches!(self.gesture, Gesture::Carry) || !placing.ghosts.is_empty() {
            return None;
        }
        let name = match &placing.what {
            What::Gear(gear) => gear.label.to_owned(),
            What::Device(id) => self.floor.device(id)?.name.clone(),
        };
        let origin = self.root.get().origin;
        let at = self.pointer - origin;
        Some(
            div()
                .absolute()
                .left(at.x + px(12.))
                .top(at.y + px(8.))
                .px_2()
                .py_1()
                .rounded(px(3.))
                .border_1()
                .border_color(Signal::of(cx).spark)
                .bg(cx.theme().popover)
                .shadow_md()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .child(name),
        )
    }

    /// Drops whatever the pointer is in the middle of. Returns whether it was.
    pub(super) fn stop_gesture(&mut self) -> bool {
        let busy = !matches!(self.gesture, Gesture::None | Gesture::Library { .. });
        self.gesture = Gesture::None;
        self.aimed = None;
        if busy {
            self.placing = None;
            self.carried.clear();
        }
        busy
    }
}

/// A line of a note without the colour a legend's line starts with.
fn readable_line(line: &str) -> String {
    let words = line.trim_start_matches("\u{2022} ");
    let words = match words.split_once(' ') {
        Some((colour, rest)) if colour.starts_with('#') && hex(colour).is_some() => rest,
        _ => words,
    };
    words.chars().take(160).collect()
}

/// The badge beside it already says which feed failed.
fn without_heading(summary: &str) -> String {
    let text = summary.split_once(": ").map_or(summary, |(_, rest)| rest);
    let mut letters = text.chars();
    letters.next().map(|c| c.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

fn mix(a: Viewport, b: Viewport, t: f64) -> Viewport {
    let blend = |a: f64, b: f64| a + (b - a) * t;
    Viewport {
        scale: blend(a.scale, b.scale),
        offset: Point { x: blend(a.offset.x, b.offset.x), y: blend(a.offset.y, b.offset.y) },
    }
}

impl crate::beneath::Beneath for RackDesigner {
    fn something_at(&self, at: gpui_kit::Point<Pixels>, cx: &App) -> bool {
        self.on_stage(at) && self.under(at, self.on_floor(at), cx).is_some()
    }

    fn is_framing(&self) -> bool {
        self.hover.is_some()
    }

    fn carry(&mut self, by: gpui_kit::Point<Pixels>, cx: &mut Context<Self>) {
        let turns = std::mem::replace(&mut self.space.sliding, true);
        self.pan(by.x.into(), by.y.into(), cx);
        self.space.sliding = turns;
    }

    fn stands(&self, cx: &App) -> String {
        let session = self.session.read(cx);
        let mut chosen: Vec<_> = session.selection().iter().map(ToString::to_string).collect();
        chosen.sort();
        let camera = if self.space.on {
            self.camera_stands()
        } else {
            let view = self.camera.borrow().view;
            format!("{view:?}")
        };
        let revision = session.editor().revision();
        format!(
            "{camera} {chosen:?} {:?} {:?} {revision:?} {}",
            self.picked,
            self.chosen_cables(),
            self.popup.is_some()
        )
    }
}
