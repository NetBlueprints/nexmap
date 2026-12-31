//! The drawing, and what the pointer does on it.

use gpui_kit::{component::ActiveTheme as _, prelude::FluentBuilder as _, *};
use nexmap_ground::{
    lay::Drawn,
    outlines::{self, Draft},
    placing, plans,
    sheet::{Aim, Hit, Sizes, Snapped},
};
use nexmap_model::{Id, Point as Place, Rect, SpotThing};

use super::view::{Floors, Tool};
use crate::{
    audio::{self, Sound},
    running::{Turned, turned},
    theme::Signal,
};

/// How near one can come, in points to a metre, and how far away one can go.
const MOST: f64 = 260.;
const LEAST: f64 = 0.004;
/// A press that moves less than this is a click.
const SLACK: f32 = 5.;
/// How far a point is pulled to what it snaps to.
pub(super) const REACH: f64 = 10.;

/// Where the drawing is looked at from: points of the screen to one unit, and where the corner
/// of the sheet is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    pub scale: f64,
    pub at: (f64, f64),
}

impl Default for Eye {
    fn default() -> Self {
        Self { scale: 1., at: (0., 0.) }
    }
}

impl Eye {
    pub fn back(&self, p: (f32, f32)) -> Place {
        Place { x: (f64::from(p.0) - self.at.0) / self.scale, y: (f64::from(p.1) - self.at.1) / self.scale }
    }

    pub fn over(&self, p: Place) -> (f64, f64) {
        (p.x * self.scale + self.at.0, p.y * self.scale + self.at.1)
    }
}

/// What is under the pointer.
#[derive(Clone, Debug, PartialEq)]
pub enum On {
    Spot(Id),
    Room(Id),
    /// A corner of the chosen room.
    Corner(Id, usize),
    /// A wall of the chosen room, by the corner it begins at.
    Wall(Id, usize, Place),
    /// A number that stands for several things.
    Group(usize),
    /// A point that was set to measure from or to, or for a task.
    Point(usize),
}

/// What the pointer is doing while a button is down.
pub enum Drag {
    /// Pressed, and not moved yet.
    Pressed {
        at: Point<Pixels>,
        eye: (f64, f64),
        on: Option<On>,
        extend: bool,
    },
    Sliding {
        at: Point<Pixels>,
        eye: (f64, f64),
    },
    /// What is chosen goes along, by so much.
    Moving {
        from: Place,
        by: Place,
    },
    /// Round everything that is to be chosen.
    Within {
        from: Place,
        to: Place,
    },
    /// A room from corner to corner.
    Box {
        from: Place,
        to: Place,
    },
    /// The chosen room with a corner or a wall that goes along.
    Bending {
        room: Id,
        part: Bend,
        from: Place,
        corners: Vec<Place>,
        wrong: bool,
    },
    /// A point that was set goes to a better place.
    Point {
        i: usize,
        was: Place,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bend {
    Corner(usize),
    Wall(usize),
}

/// Something from the list on its way.
#[derive(Clone)]
pub struct Carried(pub SpotThing, pub SharedString);

/// A floor on its way to another place in the list.
#[derive(Clone)]
pub struct CarriedFloor(pub Id, pub SharedString);

pub(super) use crate::running::plan::Ghost;

impl Floors {
    // ---- looking about ------------------------------------------------------------

    fn limits(&self) -> (f64, f64) {
        let metres = self.open_plan().and_then(|p| p.metres_per_unit).filter(|m| *m > 0.);
        // Without a scale it is as if the longer side were 30 metres.
        let metres = metres.or_else(|| self.open_plan().map(|p| 30. / p.width.max(p.height).max(1.)));
        (LEAST * metres.unwrap_or(1.) * 100., MOST * metres.unwrap_or(1.))
    }

    pub(super) fn fitted(&self) -> Eye {
        let (w, h) = (f64::from(self.size.0), f64::from(self.size.1));
        let Some(plan) = self.open_plan() else { return Eye::default() };
        let all = plans::bounds(&self.doc, plan);
        // Clear of the tools, and of what is said under the drawing. A task that says more than
        // fits there has its room from the start.
        let (gap, foot) = (28., 62.);
        let card = if self.tool.says_much() { f64::from(self.card_ends) + 12. } else { 0. };
        let top = card.max(72.);
        let room = ((w - gap * 2.).max(40.), (h - top - foot).max(40.));
        let (least, most) = self.limits();
        let scale = (room.0 / all.width.max(1.)).min(room.1 / all.height.max(1.)).clamp(least, most);
        let at = (
            (w - all.width * scale) / 2. - all.x * scale,
            top + (room.1 - all.height * scale) / 2. - all.y * scale,
        );
        Eye { scale, at }
    }

    pub(super) fn zoom(&mut self, factor: f64, at: Option<(f32, f32)>, cx: &mut Context<Self>) {
        // With the keys it goes where they have brought the cross.
        let cross = self.cross.map(|at| self.eye.over(at)).map(|(x, y)| (x as f32, y as f32));
        let at = at.or(cross).unwrap_or((self.size.0 / 2., self.size.1 / 2.));
        let on = self.eye.back(at);
        let (least, most) = self.limits();
        let scale = (self.eye.scale * factor).clamp(least, most);
        self.eye = Eye { scale, at: (f64::from(at.0) - on.x * scale, f64::from(at.1) - on.y * scale) };
        self.fits = false;
        cx.notify();
    }

    pub(super) fn fit(&mut self, cx: &mut Context<Self>) {
        self.fits = true;
        cx.notify();
    }

    /// Shows a part of the floor as large as it goes.
    pub(super) fn go_to(&mut self, area: Rect, cx: &mut Context<Self>) {
        let (w, h) = (f64::from(self.size.0), f64::from(self.size.1));
        let (least, most) = self.limits();
        let wide = (w - 120.).max(60.) / area.width.max(1.);
        let scale = wide.min((h - 200.).max(60.) / area.height.max(1.)).clamp(least, most * 0.5);
        let mid = (area.x + area.width / 2., area.y + area.height / 2.);
        self.eye = Eye { scale, at: (w / 2. - mid.0 * scale, h / 2. - mid.1 * scale) };
        self.fits = false;
        cx.notify();
    }

    /// Goes closer, or moves, as on the diagram.
    pub fn scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        match turned(event, cx) {
            Turned::Closer(by) => self.zoom(by.into(), Some(self.local(event.position)), cx),
            Turned::Along(dx, dy) => {
                self.eye.at = (self.eye.at.0 + f64::from(dx), self.eye.at.1 + f64::from(dy));
                self.fits = false;
                cx.notify();
            }
        }
        self.point_at(event.position, cx);
    }

    /// How close the drawing is: how much of it there is to one of its own size on paper would
    /// say nothing, so it is compared with all of it.
    pub fn closeness(&self) -> SharedString {
        let whole = self.fitted().scale;
        format!("{:.0}%", self.eye.scale / whole.max(1e-12) * 100.).into()
    }

    /// Slides just so far that what is chosen is in sight.
    fn bring_into_sight(&mut self) {
        let on = self.walk.as_ref().and_then(|walk| walk.on.as_ref());
        let area = match (on.or(self.picked.last()), &self.room) {
            (Some(id), _) => self.spot(id).map(|s| Rect { x: s.x, y: s.y, width: 0., height: 0. }),
            (_, Some(id)) => self.outline(id).and_then(|o| o.bounds()),
            _ => None,
        };
        let Some(area) = area else { return };
        let (left, top) = self.eye.over(Place { x: area.x, y: area.y });
        let (right, bottom) = (left + area.width * self.eye.scale, top + area.height * self.eye.scale);
        let by = |lo: f64, hi: f64, from: f64, to: f64| {
            if lo < from {
                from - lo
            } else if hi > to {
                (to - hi).max(from - lo)
            } else {
                0.
            }
        };
        let (w, h) = (f64::from(self.size.0), f64::from(self.size.1));
        let (dx, dy) = (by(left, right, 40., w - 40.), by(top, bottom, 80., h - 80.));
        if dx != 0. || dy != 0. {
            self.eye.at = (self.eye.at.0 + dx, self.eye.at.1 + dy);
            self.fits = false;
        }
    }

    pub(super) fn local(&self, at: Point<Pixels>) -> (f32, f32) {
        let p = at - self.origin;
        (p.x.into(), p.y.into())
    }

    /// The point of the floor under a point of the window.
    pub(super) fn place_at(&self, at: Point<Pixels>) -> Place {
        self.eye.back(self.local(at))
    }

    /// Where a point of the floor is in the window.
    pub fn window_at(&self, at: Place) -> Point<Pixels> {
        let (x, y) = self.eye.over(at);
        self.origin + point(px(x as f32), px(y as f32))
    }

    pub(super) fn aim(&self, at: Point<Pixels>) -> Option<On> {
        let sheet = self.sheet()?;
        let p = self.place_at(at);
        let scale = self.eye.scale;
        let far = |q: &Place| (q.x - p.x).hypot(q.y - p.y) * scale;
        let near = self.measured.iter().map(far).enumerate().filter(|(_, far)| *far <= REACH);
        if let Some((i, _)) = near.min_by(|a, b| a.1.total_cmp(&b.1)) {
            return Some(On::Point(i));
        }
        let kept = self.kept.borrow();
        let laid = kept.laid();
        let on = |a: &[f64; 4]| {
            let (x, y) = (p.x * scale, p.y * scale);
            x >= a[0] && y >= a[1] && x <= a[0] + a[2] && y <= a[1] + a[3]
        };
        if let Some(i) = laid.groups.iter().position(|g| on(&g.area)) {
            return Some(On::Group(i));
        }
        let size = |spot: &nexmap_model::Spot| {
            let drawn = kept.place_of(&spot.id).and_then(|i| laid.things.get(i)).copied();
            match drawn {
                // A sign is small, and is hit a little beside it as well.
                Some(Drawn::Dot) => (16. / scale, 16. / scale),
                Some(drawn) => (drawn.size().0 / scale, drawn.size().1 / scale),
                None => (0., 0.),
            }
        };
        let hit = sheet.hit(p, &Sizes { reach: REACH * 0.8 / scale, spot: &size }, self.room.as_ref());
        match hit {
            Some(Hit::Spot(spot)) => return Some(On::Spot(spot.id.clone())),
            Some(Hit::Corner(room, i)) => return Some(On::Corner(room.id.clone(), i)),
            Some(Hit::Wall(room, i, at)) => return Some(On::Wall(room.id.clone(), i, at)),
            _ => {}
        }
        // A name is as good as the thing.
        if let Some(name) = laid.names.iter().find(|n| on(&n.area)) {
            return sheet.spots.get(name.of).map(|s| On::Spot(s.id.clone()));
        }
        match hit {
            Some(Hit::Room(room)) => Some(On::Room(room.id.clone())),
            _ => None,
        }
    }

    fn point_at(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.pointer = Some(at);
        self.cross = None;
        if self.drag.is_none() {
            let aim = self.aim(at);
            if aim != self.hover {
                self.hover = aim;
                cx.notify();
            }
        }
        if self.tool == Tool::Room {
            self.snapped = Some(self.snap(self.place_at(at)));
            cx.notify();
        } else if let Some(hand) = &mut self.hand {
            hand.at = self.eye.back((f32::from((at - self.origin).x), f32::from((at - self.origin).y)));
            cx.notify();
        } else if self.measured.len() % 2 == 1 {
            cx.notify();
        }
    }

    // ---- snapping -------------------------------------------------------------------

    pub(super) fn snap(&self, at: Place) -> Snapped {
        let corners = self.draft.corners();
        let n = corners.len();
        self.snap_with(Aim {
            at,
            reach: REACH / self.eye.scale,
            from: &corners[n.saturating_sub(1)..],
            before: (n > 1).then(|| (corners[n - 2], corners[n - 1])),
            first: corners.first().copied().filter(|_| n > 2),
            leave_out: None,
        })
    }

    fn snap_with(&self, aim: Aim) -> Snapped {
        let free = || Snapped { at: aim.at, to: Vec::new() };
        self.sheet().map_or_else(free, |sheet| {
            let snapped = sheet.snap(&aim);
            // Where nothing pulls, a whole 5 centimetres is what one would have measured.
            match sheet.plan.metres_per_unit.filter(|m| *m > 0.) {
                Some(metres) if snapped.to.is_empty() => {
                    let step = 0.05 / metres;
                    let round = |n: f64| (n / step).round() * step;
                    Snapped { at: Place { x: round(aim.at.x), y: round(aim.at.y) }, to: Vec::new() }
                }
                _ => snapped,
            }
        })
    }

    // ---- the pointer ------------------------------------------------------------------

    pub(super) fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        // The second press of a double click that opened the project is not meant for the floor.
        self.clicks = if std::mem::replace(&mut self.pressed_here, true) { event.click_count } else { 1 };
        if self.naming.is_some() {
            return;
        }
        // Whoever clicks without having moved is told what comes next all the same.
        (self.pointer, self.cross) = (Some(event.position), None);
        let pan = event.button == MouseButton::Middle || self.hand.is_some();
        let ours = |on: &On| self.tool == Tool::Select || matches!(on, On::Point(_));
        let on = self.aim(event.position).filter(|on| !pan && ours(on));
        let extend = event.modifiers.shift || event.modifiers.secondary(cx);
        self.drag = Some(Drag::Pressed { at: event.position, eye: self.eye.at, on, extend });
    }

    fn begin_drag(
        &mut self,
        at: Point<Pixels>,
        eye: (f64, f64),
        on: Option<On>,
        extend: bool,
        cx: &mut Context<Self>,
    ) {
        let from = self.place_at(at);
        self.drag = Some(match on {
            Some(On::Point(i)) if i < self.measured.len() => Drag::Point { i, was: self.measured[i] },
            _ if self.tool == Tool::Room && self.draft.is_empty() && self.hand.is_none() => {
                let from = self.snap(from).at;
                Drag::Box { from, to: from }
            }
            _ if self.tool == Tool::Crop && self.hand.is_none() => Drag::Box { from, to: from },
            Some(On::Spot(id)) => {
                if !self.picked.contains(&id) {
                    if extend { self.toggle(&id, cx) } else { self.choose(vec![id], cx) }
                }
                Drag::Moving { from, by: Place { x: 0., y: 0. } }
            }
            Some(On::Corner(room, i)) => self.bending(room, Bend::Corner(i), from),
            Some(On::Wall(room, i, _)) => self.bending(room, Bend::Wall(i), from),
            _ if extend && self.tool == Tool::Select => Drag::Within { from, to: from },
            _ => {
                self.fits = false;
                Drag::Sliding { at, eye }
            }
        });
    }

    fn bending(&self, room: Id, part: Bend, from: Place) -> Drag {
        let corners = self.outline(&room).map(|o| o.corners.clone()).unwrap_or_default();
        Drag::Bending { room, part, from, corners, wrong: false }
    }

    pub(super) fn slide(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let at = event.position;
        if let Some(Drag::Pressed { at: from, eye, on, extend }) = &self.drag {
            let by = at - *from;
            if f32::from(by.x).hypot(f32::from(by.y)) <= SLACK {
                return;
            }
            let (from, eye, on, extend) = (*from, *eye, on.clone(), *extend);
            self.begin_drag(from, eye, on, extend, cx);
        }
        let to = self.place_at(at);
        let mut drag = self.drag.take();
        match &mut drag {
            None | Some(Drag::Pressed { .. }) => return self.point_at(at, cx),
            Some(Drag::Sliding { at: from, eye }) => {
                let by = at - *from;
                self.eye.at = (eye.0 + f64::from(by.x), eye.1 + f64::from(by.y));
            }
            Some(Drag::Moving { from, by }) => *by = Place { x: to.x - from.x, y: to.y - from.y },
            Some(Drag::Within { to: end, .. }) => *end = to,
            Some(Drag::Point { i, .. }) => {
                // Where a corner of the picture belongs is at the rooms, as when it was set.
                let to = if self.tool == Tool::LineUp && *i % 2 == 1 { self.near_room(to) } else { to };
                if let Some(point) = self.measured.get_mut(*i) {
                    *point = to;
                }
            }
            Some(Drag::Box { to: end, .. }) if self.tool == Tool::Crop => *end = to,
            Some(Drag::Box { to: end, .. }) => {
                let snapped = self.snap_with(Aim {
                    at: to,
                    reach: REACH / self.eye.scale,
                    from: &[],
                    before: None,
                    first: None,
                    leave_out: None,
                });
                *end = snapped.at;
                self.snapped = Some(snapped);
            }
            Some(Drag::Bending { room, part, from, corners, wrong }) => {
                let was = self.outline(room).map(|o| o.corners.clone()).unwrap_or_default();
                let mut next = was.clone();
                let n = was.len();
                match *part {
                    Bend::Corner(i) if i < n => {
                        let beside = [was[(i + n - 1) % n], was[(i + 1) % n]];
                        let snapped = self.snap_with(Aim {
                            at: to,
                            reach: REACH / self.eye.scale,
                            from: &beside,
                            before: None,
                            first: None,
                            leave_out: Some(room),
                        });
                        next[i] = snapped.at;
                        self.snapped = Some(snapped);
                    }
                    Bend::Wall(i) if i < n => {
                        // A wall goes to its side only, so that its neighbours keep their way.
                        let (a, b) = (was[i], was[(i + 1) % n]);
                        let long = (b.x - a.x).hypot(b.y - a.y).max(1e-9);
                        let side = (-(b.y - a.y) / long, (b.x - a.x) / long);
                        let far = (to.x - from.x) * side.0 + (to.y - from.y) * side.1;
                        let moved = Place { x: a.x + side.0 * far, y: a.y + side.1 * far };
                        let snapped = self.snap_with(Aim {
                            at: moved,
                            reach: REACH / self.eye.scale,
                            from: &[],
                            before: None,
                            first: None,
                            leave_out: Some(room),
                        });
                        let far = (snapped.at.x - a.x) * side.0 + (snapped.at.y - a.y) * side.1;
                        for j in [i, (i + 1) % n] {
                            next[j] = Place { x: was[j].x + side.0 * far, y: was[j].y + side.1 * far };
                        }
                    }
                    _ => {}
                }
                *wrong = nexmap_ground::shape::fault(&next).is_some();
                *corners = next;
            }
        }
        self.drag = drag;
        (self.pointer, self.cross) = (Some(at), None);
        cx.notify();
    }

    pub(super) fn lift(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.place_at(event.position);
        let drag = self.drag.take();
        let was_room = self.snapped.take();
        match drag {
            // The wheel only slides, and a press of it chooses nothing.
            Some(Drag::Pressed { .. }) if event.button == MouseButton::Middle => {}
            Some(Drag::Pressed { on, extend, .. }) => self.clicked(at, on, extend, self.clicks, window, cx),
            Some(Drag::Moving { by, .. }) => {
                self.move_picked(by, cx);
                audio::play(Sound::Place, cx);
            }
            Some(Drag::Within { from, to }) => {
                let area = around(from, to);
                let mut spots = self.picked.clone();
                let found: Vec<Id> = self
                    .sheet()
                    .map(|s| s.within(area).iter().map(|s| s.id.clone()).collect())
                    .unwrap_or_default();
                spots.extend(found.into_iter().filter(|id| !self.picked.contains(id)));
                self.choose(spots, cx);
            }
            Some(Drag::Box { from, to }) => self.boxed(from, to, window, cx),
            Some(Drag::Bending { room, corners, .. }) => {
                let label = "Change the walls of a room";
                let done = self.change(label, cx, |doc| outlines::set_corners(doc, &room, corners));
                if done.is_some() {
                    audio::play(Sound::Place, cx);
                }
            }
            Some(Drag::Point { .. }) => {
                audio::play(Sound::Snap, cx);
                self.ask_length(window, cx);
            }
            Some(Drag::Sliding { .. }) | None => self.snapped = was_room.filter(|_| self.tool == Tool::Room),
        }
        cx.notify();
    }

    /// Something was drawn round from one corner to the other.
    pub(super) fn boxed(&mut self, from: Place, to: Place, window: &mut Window, cx: &mut Context<Self>) {
        if self.tool == Tool::Crop {
            if let Some(area) = self.part_of_page(from, to) {
                self.crop(area, cx);
            }
            return;
        }
        let area = around(from, to);
        let corners = [
            (area.x, area.y),
            (area.x + area.width, area.y),
            (area.x + area.width, area.y + area.height),
            (area.x, area.y + area.height),
        ];
        if area.width.min(area.height) * self.eye.scale >= 8. {
            self.ask_name(corners.map(|(x, y)| Place { x, y }).to_vec(), window, cx);
        }
    }

    pub(super) fn clicked(
        &mut self,
        at: Place,
        on: Option<On>,
        extend: bool,
        clicks: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.hand.is_some() {
            return self.put_down(at, cx);
        }
        // A point is there already. Only a corner may belong right beside where it is now.
        if matches!(on, Some(On::Point(_))) && self.tool != Tool::LineUp {
            return self.ask_length(window, cx);
        }
        match self.tool {
            Tool::Room => {
                if clicks > 1 && self.draft.corners().len() > 2 {
                    return self.close_draft(window, cx);
                }
                let to = self.snap(at).at;
                let reach = REACH / self.eye.scale;
                match self.draft.go(to, reach) {
                    Ok(outlines::Drawn::Closed) => self.close_draft(window, cx),
                    Ok(outlines::Drawn::Corner) => audio::play(Sound::Snap, cx),
                    Ok(outlines::Drawn::Nothing) => {}
                    Err(why) => self.refuse(why.to_string(), cx),
                }
            }
            Tool::Measure => {
                if self.measured.len() > 1 {
                    self.measured.clear();
                }
                self.measured.push(at);
                audio::play(Sound::Snap, cx);
            }
            Tool::Scale | Tool::LineUp | Tool::Straighten => self.click_task(at, window, cx),
            // It is dragged, and a click of it says nothing yet.
            Tool::Crop => {}
            Tool::Select => match on {
                Some(On::Group(i)) => {
                    let area = self.group_area(i);
                    if let Some(area) = area {
                        self.go_to(area, cx);
                    }
                }
                Some(On::Spot(id)) if extend => self.toggle(&id, cx),
                Some(On::Spot(id)) => {
                    self.choose(vec![id], cx);
                    audio::play(Sound::Select, cx);
                    if clicks > 1 {
                        self.rename_picked(window, cx);
                    }
                }
                Some(On::Wall(room, i, at)) if clicks > 1 => {
                    self.change("Add a corner", cx, |doc| outlines::add_corner(doc, &room, i, at));
                }
                Some(On::Room(id) | On::Corner(id, _) | On::Wall(id, ..)) => {
                    // The name of a room is for changing it, and the floor for what stands there.
                    if clicks > 1 && !self.on_name(&id, at) {
                        return self.begin_device(Some(at), window, cx);
                    }
                    self.choose_room(Some(id), cx);
                    audio::play(Sound::Select, cx);
                    if clicks > 1 {
                        self.rename_room(window, cx);
                    }
                }
                None if clicks > 1 && self.on_sheet(at) => self.begin_device(Some(at), window, cx),
                None if !extend => self.choose(Vec::new(), cx),
                None | Some(On::Point(_)) => {}
            },
        }
    }

    /// Whether a point is on the name of a room, or on how large it is.
    fn on_name(&self, room: &Id, at: Place) -> bool {
        let (Some(sheet), laid) = (self.sheet(), self.laid()) else { return false };
        let (x, y) = (at.x * self.eye.scale, at.y * self.eye.scale);
        laid.rooms.iter().any(|name| {
            let [left, top, wide, high] = name.area;
            sheet.rooms.get(name.of).is_some_and(|r| r.outline.id == *room)
                && (left - 2. ..=left + wide + 2.).contains(&x)
                && (top - 2. ..=top + high + 2.).contains(&y)
        })
    }

    fn on_sheet(&self, at: Place) -> bool {
        self.open_plan().is_some_and(|p| plans::bounds(&self.doc, p).contains(at))
    }

    /// What to come closer to for a number: its room, or all that it stands for.
    fn group_area(&self, i: usize) -> Option<Rect> {
        let (sheet, laid) = (self.sheet()?, self.laid());
        let group = laid.groups.get(i)?;
        if let Some(room) = group.room.and_then(|r| sheet.rooms.get(r)) {
            return Some(room.bounds);
        }
        let dots = group.spots.iter().filter_map(|i| sheet.spots.get(*i));
        dots.map(|s| Rect { x: s.x, y: s.y, width: 1., height: 1. }).reduce(|a, b| a.union(&b))
    }

    /// The part of the page between two corners, as far as there is a page.
    fn part_of_page(&self, a: Place, b: Place) -> Option<Rect> {
        let (plan, area) = (self.open_plan()?, around(a, b));
        let (left, top) = (area.x.max(0.), area.y.max(0.));
        let (right, bottom) =
            ((area.x + area.width).min(plan.width), (area.y + area.height).min(plan.height));
        let part = Rect { x: left, y: top, width: right - left, height: bottom - top };
        (part.width.min(part.height) * self.eye.scale >= 8.).then_some(part)
    }

    /// Takes the corner under the pointer away, or the last one of a draft, or what is chosen.
    pub(super) fn back(&mut self, cx: &mut Context<Self>) {
        if self.tool.is_task() {
            if self.drag.take().is_some() || self.measured.pop().is_some() {
                audio::play(Sound::Undo, cx);
                cx.notify();
            }
            return;
        }
        if self.tool == Tool::Room {
            if self.draft.back() {
                audio::play(Sound::Undo, cx);
                if let Some(at) = self.pointer {
                    self.snapped = Some(self.snap(self.place_at(at)));
                }
                cx.notify();
            }
            return;
        }
        if let Some(On::Corner(room, i)) = self.hover.clone() {
            self.change("Take a corner away", cx, |doc| outlines::remove_corner(doc, &room, i));
            return;
        }
        self.delete(cx);
    }

    // ---- the drawing --------------------------------------------------------------------

    /// What a screen reader says of the drawing.
    pub(super) fn spoken(&self, cx: &App) -> SharedString {
        let Some(plan) = self.open_plan() else { return "No floor yet".into() };
        if let Some(hand) = &self.hand {
            let name = self.held_name();
            let room = self.doc.outline_at(&plan.id, hand.at).map(|o| self.room_name(o));
            let room = room.map_or_else(|| "in no room".into(), |r| format!("in {r}"));
            return format!("Placing {name}, {room}. The arrow keys move it, Enter puts it down.").into();
        }
        if self.tool != Tool::Select {
            let what = match self.tool {
                Tool::Room if self.draft.corners().len() > 2 => {
                    "Enter sets a corner, and there once more ends the room."
                }
                Tool::Room => "Enter sets a corner.",
                Tool::Crop if self.drag.is_some() => "Enter sets the other corner.",
                Tool::Crop => "Enter sets the first corner.",
                _ => "Enter sets a point.",
            };
            let at = self.cross_seen().map(|at| self.cross_spoken(at, cx));
            let at = at.unwrap_or_else(|| "The arrow keys move a cross".into());
            return format!("{at}. {what}").into();
        }
        if let Some(spot) = self.walk.as_ref().and_then(|w| self.spot(w.on.as_ref()?)) {
            let room = self.doc.outline_at(&plan.id, spot.at()).map(|o| self.room_name(o));
            let room = room.map_or_else(|| "in no room".into(), |r| format!("in {r}"));
            let is = if self.picked.contains(&spot.id) { "chosen" } else { "not chosen" };
            let name = placing::name(&self.doc, &spot.what);
            return format!("{name}, {room}, {is}. {} chosen in all. Enter changes it.", self.picked.len())
                .into();
        }
        if let Some(id) = self.picked.last().filter(|_| self.picked.len() == 1)
            && let Some(spot) = self.spot(id)
        {
            let room = self.doc.outline_at(&plan.id, spot.at()).map(|o| self.room_name(o));
            let room = room.map_or_else(|| "in no room".into(), |r| format!("in {r}"));
            return format!("{}, {room}", placing::name(&self.doc, &spot.what)).into();
        }
        if self.picked.len() > 1 {
            return format!("{} things are chosen", self.picked.len()).into();
        }
        if let Some(room) = self.room.as_ref().and_then(|id| self.outline(id)) {
            let size = self.extent(room, cx).map(|a| format!(", {a}")).unwrap_or_default();
            return format!("{}{size}", self.room_name(room)).into();
        }
        let name = plans::name(&self.doc, plan);
        format!("The plan of {name}. Tab goes from room to room and to what stands there.").into()
    }

    pub(super) fn stage(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let this = cx.entity();
        let cursor = match (&self.drag, self.tool, &self.hover) {
            (Some(Drag::Sliding { .. } | Drag::Moving { .. } | Drag::Bending { .. }), ..) => {
                CursorStyle::ClosedHand
            }
            (Some(Drag::Within { .. }), ..) => CursorStyle::Crosshair,
            (None, _, Some(On::Point(_))) => CursorStyle::OpenHand,
            (_, tool, _) if tool != Tool::Select => CursorStyle::Crosshair,
            _ if self.hand.is_some() => CursorStyle::ClosedHand,
            (_, _, Some(On::Room(_)) | None) => CursorStyle::Arrow,
            (_, _, Some(_)) => CursorStyle::PointingHand,
        };
        let has_floor = self.open_plan().is_some();
        let spoken = self.spoken(cx);
        let hint = self.hint();
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .child(crate::tour::mark("tour-stage"))
            .child(
                div()
                    .id("floor-stage")
                    .debug_selector(|| "floor-stage".into())
                    .key_context(super::GROUND)
                    .size_full()
                    .track_focus(&self.focus)
                    .role(Role::Group)
                    .aria_label(spoken)
                    .cursor(cursor)
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
                    .on_mouse_down(MouseButton::Middle, cx.listener(Self::press))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, event: &MouseDownEvent, window, cx| {
                            window.focus(&this.focus, cx);
                            // The drawing would take the keyboard back from the menu.
                            window.prevent_default();
                            this.point_out(event.position, cx);
                            this.open_menu(event.position, window, cx);
                        }),
                    )
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| this.slide(event, cx)))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::lift))
                    .on_mouse_up(MouseButton::Middle, cx.listener(Self::lift))
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            if this.drop_drag() {
                                cx.notify();
                            }
                        }),
                    )
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| this.scroll(event, cx)))
                    .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
                    .on_hover(cx.listener(|this, over: &bool, _, cx| {
                        if !over && this.pointer.take().is_some() {
                            this.hover = None;
                            if this.drag.is_none() {
                                this.snapped = None;
                            }
                            cx.notify();
                        }
                    }))
                    .on_drop(cx.listener(|this, carried: &Carried, window, cx| {
                        let at = this.place_at(window.mouse_position());
                        this.hand = None;
                        this.put(&carried.0, at, cx);
                        this.focus.focus(window, cx);
                    }))
                    .child(Self::painted(this)),
            )
            .children(hint.map(|(at, words)| {
                let at = at - self.origin;
                // About as wide as it gets, to the side where there is room for it.
                let wide = words.chars().count() as f32 * 6.6 + 34.;
                let right = f32::from(at.x) + wide > self.size.0 && f32::from(at.x) > self.size.0 * 0.4;
                div()
                    .debug_selector(|| "floor-hint".into())
                    .absolute()
                    .when(!right, |el| el.left(at.x + px(14.)))
                    .when(right, |el| el.right(px(self.size.0) - at.x + px(8.)))
                    .top(at.y + px(14.))
                    .px_2()
                    .py_1()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().popover)
                    .shadow_md()
                    .text_xs()
                    .whitespace_nowrap()
                    .child(words)
            }))
            // What a task says stands where the tools are, so the drawing can stay where it is.
            .when(has_floor && !self.tool.is_task(), |el| el.child(self.tools(window, cx)))
            .when(has_floor, |el| el.child(self.corner(cx)))
            .children(self.foot(cx))
            .children(self.task_card(window, cx))
            .children(self.naming_card(window, cx))
            .children(self.calling_field(cx))
            .children(self.first_card(cx))
            .children(self.adding_card(cx))
            .when(self.popup.is_some(), |el| el.children(self.render_popup()))
            .children(self.picker())
            .drag_over::<Carried>({
                let spark = Signal::of(cx).spark;
                move |style, _, _, _| style.bg(spark.opacity(0.04))
            })
    }

    /// The floor itself, without anything round it or over it.
    pub(super) fn painted(this: Entity<Self>) -> impl IntoElement {
        canvas(
            {
                let this = this.clone();
                move |bounds, window, cx| {
                    let again = this.clone();
                    this.update(cx, |this, cx| {
                        this.origin = bounds.origin;
                        let before = (this.size, this.eye.scale);
                        this.size = (bounds.size.width.into(), bounds.size.height.into());
                        this.advance(window, cx);
                        if this.fits {
                            this.eye = this.fitted();
                        }
                        // How close it is stands in the corner, and the cards are as wide as there is
                        // room. Both are drawn already.
                        if before != (this.size, this.eye.scale) {
                            cx.defer(move |cx| again.update(cx, |_, cx| cx.notify()));
                        }
                        if std::mem::take(&mut this.follow) {
                            this.bring_into_sight();
                        }
                        this.follow_cross();
                        this.lay_out(window, cx);
                        this.look_below(window, cx);
                    });
                }
            },
            move |bounds, (), window, cx| {
                this.update(cx, |this, cx| this.paint(bounds, window, cx));
            },
        )
        .size_full()
    }

    /// Chooses what a menu is about, unless it is among what is chosen.
    fn point_out(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        match self.aim(at) {
            Some(On::Spot(id)) if !self.picked.contains(&id) => self.choose(vec![id], cx),
            Some(On::Room(id) | On::Corner(id, _) | On::Wall(id, ..)) => self.choose_room(Some(id), cx),
            None | Some(On::Group(_) | On::Point(_)) => self.choose(Vec::new(), cx),
            Some(On::Spot(_)) => {}
        }
    }

    /// What is said beside the pointer.
    fn hint(&self) -> Option<(Point<Pixels>, String)> {
        let at = self.pointer?;
        if self.popup.is_some() || self.calling.is_some() || self.naming.is_some() || self.picking.is_some() {
            return None;
        }
        let plan = self.open_plan()?;
        if let Some(hand) = &self.hand {
            let room = self.doc.outline_at(&plan.id, hand.at).map(|o| self.room_name(o));
            let name = self.held_name();
            let words = room.map_or_else(|| name.clone(), |r| format!("{name} in {r}"));
            // Whoever puts down one mostly has more of them, and has to know how it ends.
            let words = if hand.new.is_some() {
                format!("{words}. Click to put it down, Esc to stop.")
            } else {
                words
            };
            return Some((at, words));
        }
        if self.tool == Tool::Room && self.draft.is_empty() && self.drag.is_none() {
            let words = if self.cross.is_some() {
                "Enter sets a corner, and the arrow keys go to the next"
            } else {
                "Click corner by corner, or drag from one corner to the other"
            };
            return Some((at, words.into()));
        }
        if self.tool == Tool::Room && self.drag.is_none() {
            let words = match (self.draft.corners().len(), self.cross.is_some()) {
                (1, false) => "Now click the next corner",
                (3, false) => "Click the first corner again, or press Enter, and the room is closed",
                _ => return None,
            };
            return Some((at, words.into()));
        }
        let on_point = matches!(self.hover, Some(On::Point(i)) if i < self.measured.len());
        if self.drag.is_none() && on_point {
            return Some((at, "Drag it to correct it".into()));
        }
        if self.drag.is_some() || self.tool != Tool::Select {
            return None;
        }
        let laid = self.laid();
        match self.hover.as_ref()? {
            On::Group(i) => {
                let group = laid.groups.get(*i)?;
                Some((at, format!("{}. Click to come closer.", group.text)))
            }
            On::Spot(id) => {
                // Only what does not say its name.
                let sheet = self.sheet()?;
                let i = sheet.spots.iter().position(|s| s.id == *id)?;
                let name = placing::name(&self.doc, &sheet.spots[i].what);
                let shown = laid.names.iter().find(|n| n.of == i).is_some_and(|n| n.text == name);
                if !shown {
                    return Some((at, name));
                }
                self.points(sheet.spots[i])
                    .then(|| (at, "The blue shape shows which way it looks, not what it sees".into()))
            }
            On::Room(id) => {
                let sheet = self.sheet()?;
                let i = sheet.rooms.iter().position(|r| r.outline.id == *id)?;
                let name = self.room_name(sheet.rooms[i].outline);
                let shown = laid.rooms.iter().any(|n| n.of == i && n.text == name);
                (!shown).then_some((at, name))
            }
            _ => None,
        }
    }

    /// Slides a little, for timing.
    #[cfg(feature = "frames")]
    pub fn look_about(&mut self, frame: usize, closer: bool, cx: &mut Context<Self>) {
        let turn = frame as f64 * 0.05;
        if closer {
            self.zoom(1. + turn.sin() * 0.01, Some((300., 400.)), cx);
        } else {
            self.eye.at = (self.eye.at.0 + turn.cos() * 4., self.eye.at.1 + turn.sin() * 3.);
            self.fits = false;
            cx.notify();
        }
    }

    /// Lets go of what the pointer is doing, as if it had not begun.
    pub(super) fn drop_drag(&mut self) -> bool {
        let drag = self.drag.take();
        if let Some(Drag::Point { i, was }) = &drag
            && let Some(point) = self.measured.get_mut(*i)
        {
            *point = *was;
        }
        drag.is_some()
    }

    /// Whether this room is being drawn or bent now.
    pub(super) fn bent(&self, id: &Id) -> Option<(&[Place], bool)> {
        match &self.drag {
            Some(Drag::Bending { room, corners, wrong, .. }) if room == id => Some((corners, *wrong)),
            _ => None,
        }
    }

    /// What is said beside the pointer, for tests.
    pub fn hinted(&self) -> Option<String> {
        self.hint().map(|(_, words)| words)
    }

    pub fn draft(&self) -> &Draft {
        &self.draft
    }
}

pub(super) fn around(a: Place, b: Place) -> Rect {
    Rect { x: a.x.min(b.x), y: a.y.min(b.y), width: (a.x - b.x).abs(), height: (a.y - b.y).abs() }
}

impl crate::beneath::Beneath for Floors {
    fn something_at(&self, at: Point<Pixels>, _: &App) -> bool {
        self.aim(at).is_some()
    }

    fn is_framing(&self) -> bool {
        self.hover.is_some()
    }

    fn carry(&mut self, by: Point<Pixels>, cx: &mut Context<Self>) {
        self.eye.at = (self.eye.at.0 + f64::from(by.x), self.eye.at.1 + f64::from(by.y));
        self.fits = false;
        cx.notify();
    }

    fn stands(&self, _: &App) -> String {
        format!("{:?} {:?} {:?} {:?} {}", self.eye, self.picked, self.walk, self.room, self.popup.is_some())
    }
}
