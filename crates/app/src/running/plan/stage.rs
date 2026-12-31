//! The drawing, and what the pointer and the arrow keys do on it.

use std::rc::Rc;

use gpui_kit::{component::ActiveTheme as _, prelude::FluentBuilder as _, *};
use nexmap_model::Id;
use nexmap_running::plan::{Is, Key, Part, Spot, Thing, can_carry};
use nexmap_services::Kind;

use super::{
    paint::{self, Drop, Eye, Scene},
    places::Places,
    view::{Plan, PlanEvent, Tool},
};
use crate::audio::{self, Sound};
use crate::running::{Turned, turned};

pub const MOST: f32 = 3.;
pub const LEAST: f32 = 0.05;
/// A press that moves less than this is a click.
const SLACK: f32 = 5.;

/// What the pointer is doing while a button is down.
pub enum Drag {
    /// Pressed, and not moved yet: on this, if on anything.
    Pressed {
        at: Point<Pixels>,
        eye: (f32, f32),
        on: Option<usize>,
        extend: bool,
    },
    Sliding {
        at: Point<Pixels>,
        eye: (f32, f32),
    },
    /// What is chosen is on its way to somewhere else.
    Moving {
        at: Point<Pixels>,
    },
    /// A join from this to wherever the pointer is.
    Joining {
        from: Key,
        at: Point<Pixels>,
    },
}

/// A kind of service, or a machine, on its way from the library.
#[derive(Clone)]
pub struct Carried(pub What);

#[derive(Clone)]
pub enum What {
    Service(&'static Kind),
    Machine(nexmap_model::DeviceType, Option<&'static str>, SharedString),
}

/// What follows the pointer meanwhile.
pub struct Ghost(pub SharedString, pub Point<Pixels>);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        // It is drawn where the row would be, which may be long. The name belongs to the pointer.
        div().pl(self.1.x + px(12.)).pt(self.1.y + px(10.)).child(
            div()
                .px_2()
                .py_1()
                .rounded(theme.radius)
                .border_1()
                .border_color(crate::theme::Signal::of(cx).spark)
                .bg(theme.popover)
                .text_color(theme.foreground)
                .text_xs()
                .child(self.0.clone()),
        )
    }
}

impl Plan {
    // ---- looking about ------------------------------------------------------

    fn fitted(&self) -> Eye {
        let (w, h) = self.size;
        if let Some((mid, scale)) = self.near {
            return Eye { scale, at: (w / 2. - mid.0 * scale, h / 2. - mid.1 * scale) };
        }
        // Clear of the tools, and of what is said under the drawing.
        let foot = if self.ask.is_some() {
            66.
        } else if self.shows_ways() {
            (h * 0.46).min(344.)
        } else {
            58.
        };
        let (gap, top) = (20., 64.);
        let (wide, high) = self.sheet.size;
        let room = ((w - gap * 2.).max(40.), (h - top - foot).max(40.));
        let scale = (room.0 / wide.max(1.)).min(room.1 / high.max(1.)).clamp(LEAST, 1.15);
        Eye { scale, at: ((w - wide * scale) / 2., top + ((room.1 - high * scale) / 2.).max(0.)) }
    }

    pub(super) fn zoom(&mut self, factor: f32, at: Option<(f32, f32)>, cx: &mut Context<Self>) {
        let at = at.unwrap_or((self.size.0 / 2., self.size.1 / 2.));
        let on = self.eye.back(at);
        let scale = (self.eye.scale * factor).clamp(LEAST, MOST);
        self.eye = Eye { scale, at: (at.0 - on.0 * scale, at.1 - on.1 * scale) };
        (self.fits, self.near) = (false, None);
        cx.notify();
    }

    /// Goes closer, or moves, as on the diagram.
    fn scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        match turned(event, cx) {
            Turned::Closer(by) => self.zoom(by, Some(self.local(event.position)), cx),
            Turned::Along(dx, dy) => {
                self.eye.at = (self.eye.at.0 + dx, self.eye.at.1 + dy);
                (self.fits, self.near) = (false, None);
                cx.notify();
            }
        }
        // Something else is under the pointer now.
        if self.drag.is_none() {
            (self.hover, self.hovered) = (self.aim(event.position), event.position);
        }
    }

    /// How close the drawing is, in percent.
    pub fn closeness(&self) -> SharedString {
        format!("{:.0}%", self.eye.scale * 100.).into()
    }

    pub(super) fn fit(&mut self, cx: &mut Context<Self>) {
        (self.fits, self.near) = (true, None);
        cx.notify();
    }

    /// Slides and enlarges a little, for timing.
    #[cfg(feature = "frames")]
    pub fn look_about(&mut self, frame: usize, cx: &mut Context<Self>) {
        let turn = frame as f32 * 0.05;
        self.zoom(1. + turn.sin() * 0.01, Some((300. + turn.cos() * 200., 400.)), cx);
    }

    /// Slides just so far that what is chosen is in sight, and comes closer when it could
    /// not be read there.
    fn bring_into_sight(&mut self) {
        let Some(chosen) = self.chosen else { return };
        if self.fits && self.eye.scale >= 0.5 {
            return;
        }
        let (w, h) = self.size;
        // Where it is once it can be read, which from afar is somewhere else.
        let near = if self.eye.scale < 0.5 { 0.85 } else { self.eye.scale };
        let Some(spot) = self.known.at(&self.sheet, self.direction, near).find(chosen) else { return };
        let [x, y, sw, sh] = spot.at;
        if near != self.eye.scale {
            let scale = near;
            self.eye = Eye { scale, at: (w / 2. - (x + sw / 2.) * scale, h / 2. - (y + sh / 2.) * scale) };
        } else {
            let (left, top) = self.over(x, y);
            let (right, bottom) = self.over(x + sw, y + sh);
            let by = |lo: f32, hi: f32, from: f32, to: f32| {
                if lo < from {
                    from - lo
                } else if hi > to {
                    to - hi
                } else {
                    0.
                }
            };
            let (dx, dy) = (by(left, right, 24., w - 24.), by(top, bottom, 70., h - 70.));
            self.eye.at = (self.eye.at.0 + dx, self.eye.at.1 + dy);
        }
        (self.fits, self.near) = (false, None);
    }

    /// Where a place on the sheet is over the drawing.
    pub(super) fn over(&self, x: f32, y: f32) -> (f32, f32) {
        (x * self.eye.scale + self.eye.at.0, y * self.eye.scale + self.eye.at.1)
    }

    fn local(&self, at: Point<Pixels>) -> (f32, f32) {
        let p = at - self.origin;
        (p.x.into(), p.y.into())
    }

    /// Where everything is, as it is drawn now.
    pub(super) fn places(&self) -> Rc<Places> {
        self.known.at(&self.sheet, self.direction, self.eye.scale)
    }

    fn spot_at(&self, at: Point<Pixels>) -> Option<Spot> {
        self.places().hit(self.eye.back(self.local(at)))
    }

    pub(super) fn aim(&self, at: Point<Pixels>) -> Option<usize> {
        self.spot_at(at).map(|s| s.thing)
    }

    // ---- dropping -------------------------------------------------------------

    /// Where a service that is let go here would run. `moving` are not in front of themselves.
    pub(super) fn landing_at(&self, at: Point<Pixels>, moving: bool) -> Option<Drop> {
        let spot = self.spot_at(at)?;
        let thing = self.design.get(spot.thing)?;
        match (spot.part, thing.is) {
            (Part::Row(_), Is::Service) => {
                if moving && self.picked.contains(&thing.key) {
                    return None;
                }
                Some(Drop::Before(spot.thing))
            }
            (_, Is::Host | Is::Machine(_)) if can_carry(&thing.key) => {
                (!(moving && self.picked.contains(&thing.key))).then_some(Drop::On(spot.thing))
            }
            _ => None,
        }
    }

    /// The thing something would run on, and the service it would be in front of.
    fn meant(&self, drop: Drop) -> Option<(Key, Option<Id>)> {
        match drop {
            Drop::On(thing) => Some((self.design.get(thing)?.key.clone(), None)),
            Drop::Before(thing) => {
                let own = self.design.get(thing)?;
                let on = self.design.get(own.on?)?;
                Some((on.key.clone(), own.key.service().cloned()))
            }
        }
    }

    fn drop_now(&self) -> Option<Drop> {
        match &self.drag {
            Some(Drag::Moving { at }) => self.landing_at(*at, true),
            _ => None,
        }
    }

    fn dropped(&mut self, carried: &Carried, at: Point<Pixels>, cx: &mut Context<Self>) {
        match &carried.0 {
            What::Service(kind) => {
                let on = self.landing_at(at, false).and_then(|d| self.meant(d));
                let (on, before) = on.map_or((None, None), |(on, before)| (Some(on), before));
                self.put(Ok(kind), Some(on.unwrap_or(Key::Nowhere)), cx);
                // Let go between two others, it is there.
                if let (Some(before), Some(Key::Service(_))) = (before, self.picked.last().cloned())
                    && let Some(on) = self.chosen.and_then(|i| self.design.get(self.design.get(i)?.on?))
                {
                    let on = on.key.clone();
                    self.move_quietly(&on, &before, cx);
                }
            }
            What::Machine(kind, look, _) => self.add_machine(kind.clone(), *look, cx),
        }
    }

    /// Puts what was just added in its place among the others, as part of the same thing.
    fn move_quietly(&mut self, on: &Key, before: &Id, cx: &mut Context<Self>) {
        let services = self.picked_services();
        let target = self.target_of(on);
        let before = before.clone();
        let _ = self.change("Move", cx, |document| {
            nexmap_running::plan::move_to(document, &services, target.as_ref(), Some(&before))
        });
    }

    // ---- the keyboard -----------------------------------------------------------

    /// Goes to what is next in a direction, by where things are on the drawing.
    pub(super) fn step(&mut self, (dx, dy): (f32, f32), extend: bool, cx: &mut Context<Self>) {
        let mid = |s: &Spot| (s.at[0] + (s.at[2] / 2.).min(40.), s.at[1] + s.at[3] / 2.);
        let shown = |s: &&Spot| !matches!(s.part, Part::Head | Part::Case);
        let places = self.places();
        let next = match self.chosen.and_then(|i| places.find(i)) {
            None => places.spots().iter().filter(shown).min_by(|a, b| {
                (a.at[1], a.at[0]).partial_cmp(&(b.at[1], b.at[0])).unwrap_or(std::cmp::Ordering::Equal)
            }),
            Some(from) => {
                let at = mid(&from);
                let far = |s: &&Spot| {
                    let to = mid(s);
                    let (along, aside) = if dx != 0. {
                        ((to.0 - at.0) * dx, (to.1 - at.1).abs())
                    } else {
                        ((to.1 - at.1) * dy, (to.0 - at.0).abs())
                    };
                    (along > 2.).then_some(along + aside * 2.6)
                };
                let others = places.spots().iter().filter(shown).filter(|s| Some(s.thing) != self.chosen);
                others.filter_map(|s| Some((far(&s)?, s))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, s)| s)
            }
        };
        let Some(thing) = next.map(|s| s.thing) else { return };
        if self.ask.is_some() {
            self.ask(thing, cx);
        } else if extend {
            self.toggle(thing, cx);
        } else {
            self.choose(Some(thing), cx);
        }
        self.follow = true;
        audio::play(Sound::Select, cx);
    }

    // ---- the drawing ------------------------------------------------------------

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        // The second press of a double click that opened the project is not meant for this.
        self.clicks = if std::mem::replace(&mut self.pressed_here, true) { event.click_count } else { 1 };
        let pan = event.button == MouseButton::Middle || self.tool == Tool::Pan;
        let on = self.aim(event.position).filter(|_| !pan);
        if let (Tool::Join, Some(from)) = (self.tool, on.and_then(|i| self.design.get(i))) {
            self.drag = Some(Drag::Joining { from: from.key.clone(), at: event.position });
            return cx.notify();
        }
        let extend = event.modifiers.shift || event.modifiers.secondary(cx);
        self.drag = Some(Drag::Pressed { at: event.position, eye: self.eye.at, on, extend });
    }

    fn slide(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let to = event.position;
        match &mut self.drag {
            Some(Drag::Pressed { at, eye, on, .. }) => {
                let by = to - *at;
                if f32::from(by.x).hypot(f32::from(by.y)) <= SLACK {
                    return;
                }
                let (at, eye, on) = (*at, *eye, *on);
                let movable = on.and_then(|i| self.design.get(i)).filter(|t| t.key.service().is_some());
                self.drag = Some(match movable.map(|t| t.key.clone()) {
                    Some(key) if self.ask.is_none() => {
                        if !self.picked.contains(&key) {
                            self.choose_key(Some(key), cx);
                        }
                        self.adding = None;
                        Drag::Moving { at: to }
                    }
                    _ => {
                        (self.fits, self.near) = (false, None);
                        Drag::Sliding { at, eye }
                    }
                });
                cx.notify();
            }
            Some(Drag::Sliding { at, eye }) => {
                let by = to - *at;
                self.eye.at = (eye.0 + f32::from(by.x), eye.1 + f32::from(by.y));
                cx.notify();
            }
            Some(Drag::Moving { at } | Drag::Joining { at, .. }) => {
                *at = to;
                self.hover = self.aim(to);
                cx.notify();
            }
            None => {
                let aim = self.aim(to);
                if aim != self.hover {
                    (self.hover, self.hovered) = (aim, to);
                    cx.notify();
                }
            }
        }
    }

    fn lift(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        match self.drag.take() {
            // The wheel only slides, and a press of it chooses nothing.
            Some(Drag::Pressed { .. }) if event.button == MouseButton::Middle => {}
            Some(Drag::Pressed { on, extend, .. }) => {
                self.adding = None;
                match (on, self.ask.is_some()) {
                    (Some(thing), true) if extend => {
                        // Another that fails with those that are asked about.
                        let mut keys = self.ask.as_ref().map(|a| a.broken.clone()).unwrap_or_default();
                        if let Some(key) = self.design.get(thing).map(|t| t.key.clone()) {
                            match keys.iter().position(|k| *k == key) {
                                Some(at) if keys.len() > 1 => drop(keys.remove(at)),
                                Some(_) => {}
                                None => keys.push(key),
                            }
                            self.ask_keys(keys, cx);
                        }
                    }
                    (Some(thing), true) => self.ask(thing, cx),
                    (Some(thing), false) if extend => self.toggle(thing, cx),
                    (on, _) => {
                        self.choose(on, cx);
                        if on.is_some() {
                            audio::play(Sound::Select, cx);
                        }
                        if self.clicks == 2 && on.is_some() {
                            self.rename(window, cx);
                        }
                    }
                }
            }
            Some(Drag::Moving { at }) => {
                if let Some((on, before)) = self.landing_at(at, true).and_then(|d| self.meant(d)) {
                    self.move_picked(&on, before.as_ref(), cx);
                }
            }
            Some(Drag::Joining { from, at }) => {
                let to = self.aim(at).and_then(|i| self.design.get(i)).map(|t| t.key.clone());
                if let Some(to) = to.filter(|to| *to != from) {
                    self.join(&from, &to, cx);
                }
            }
            Some(Drag::Sliding { .. }) | None => {}
        }
        cx.notify();
    }

    /// What a screen reader says of the drawing.
    fn spoken(&self) -> SharedString {
        let Some(thing) = self.chosen.and_then(|i| Some((i, self.design.get(i)?))) else {
            return "The plan of what runs here. The arrow keys go from one thing to the next.".into();
        };
        let (at, thing) = thing;
        let on = self.design.above(at).first().map(|i| self.design.things[*i].name.clone());
        let mut words = thing.name.to_string();
        if let Some(on) = on {
            words += &format!(", on {on}");
        }
        if let Some(ask) = &self.ask {
            let end = ask.end_in_use(&self.design, at);
            words += &if ask.is_broken(at) {
                ", asked about".to_owned()
            } else if self.design.is_off(at) {
                ", was off before".into()
            } else if self.design.is_planned(at) {
                ", is only planned".into()
            } else if end <= 0. {
                ", stops at once".into()
            } else if end.is_finite() {
                format!(", stops after {}", paint::minutes(end))
            } else {
                ", goes on".into()
            };
        } else {
            let (needs, users) = (thing.needs.len(), self.design.users(at).len());
            words += &format!(", needs {needs}, needed by {users}");
            if let Some(off) = self.design.off_words(at) {
                words += &format!(". {off}");
            }
        }
        words.into()
    }

    pub(super) fn stage(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let this = cx.entity();
        let cursor = match (&self.drag, self.tool, self.hover) {
            (Some(Drag::Sliding { .. }), ..) => CursorStyle::ClosedHand,
            (Some(Drag::Moving { at }), ..) if self.landing_at(*at, true).is_none() => {
                CursorStyle::OperationNotAllowed
            }
            (Some(Drag::Moving { .. }), ..) => CursorStyle::ClosedHand,
            (_, Tool::Pan, _) => CursorStyle::OpenHand,
            (_, Tool::Join, _) => CursorStyle::Crosshair,
            (_, _, Some(_)) => CursorStyle::PointingHand,
            _ => CursorStyle::Arrow,
        };
        let hint = match &self.drag {
            Some(Drag::Moving { at }) => Some((*at, self.moving_words(*at))),
            Some(Drag::Joining { from, at }) => Some((*at, self.joining_words(from, *at))),
            // From afar nothing says its name but what the pointer is on.
            None if self.popup.is_none() && self.eye.scale < super::places::NAMED => {
                self.hover.and_then(|i| self.design.get(i)).map(|t| (self.hovered, Some(self.called(t))))
            }
            _ => None,
        };
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .child(
                div()
                    .id("plan-stage")
                    .debug_selector(|| "plan-stage".into())
                    .size_full()
                    .track_focus(&self.focus)
                    .role(Role::Group)
                    .aria_label(self.spoken())
                    .cursor(cursor)
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
                    .on_mouse_down(MouseButton::Middle, cx.listener(Self::press))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, event: &MouseDownEvent, window, cx| {
                            window.focus(&this.focus, cx);
                            // The drawing would take the keyboard back from the menu.
                            window.prevent_default();
                            let aim = this.aim(event.position);
                            let known = aim.and_then(|i| this.design.get(i)).map(|t| t.key.clone());
                            if !known.as_ref().is_some_and(|k| this.picked.contains(k)) {
                                this.choose(aim, cx);
                            }
                            this.open_menu(event.position, window, cx);
                        }),
                    )
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| this.slide(event, cx)))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::lift))
                    .on_mouse_up(MouseButton::Middle, cx.listener(Self::lift))
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            if this.drag.take().is_some() {
                                cx.notify();
                            }
                        }),
                    )
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                        this.scroll(event, cx);
                    }))
                    .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
                    .on_hover(cx.listener(|this, over: &bool, _, cx| {
                        if !over && this.hover.take().is_some() {
                            cx.notify();
                        }
                    }))
                    .on_drop(cx.listener(|this, carried: &Carried, window, cx| {
                        this.dropped(carried, window.mouse_position(), cx);
                        this.focus.focus(window, cx);
                    }))
                    .child(
                        canvas(
                            {
                                let this = this.clone();
                                move |bounds, _, cx| {
                                    let again = this.clone();
                                    this.update(cx, |this, cx| {
                                        this.origin = bounds.origin;
                                        this.size = (bounds.size.width.into(), bounds.size.height.into());
                                        if this.fits {
                                            let before = this.eye.scale;
                                            this.eye = this.fitted();
                                            // How close it is stands in the corner, and that is drawn.
                                            if before != this.eye.scale {
                                                cx.defer(move |cx| again.update(cx, |_, cx| cx.notify()));
                                            }
                                        }
                                        if std::mem::take(&mut this.follow) {
                                            this.bring_into_sight();
                                        }
                                    });
                                }
                            },
                            move |bounds, (), window, cx| {
                                let (kept, sprites, pictures) = this.read_with(cx, |this, _| {
                                    (this.kept.clone(), this.sprites.clone(), this.pictures.clone())
                                });
                                // While something comes over from the library.
                                let over = cx.has_active_drag().then(|| window.mouse_position());
                                this.update(cx, |this, cx| {
                                    let places = this.places();
                                    let drop = this.drop_now().or_else(|| {
                                        this.landing_at(over?, false).filter(|_| this.drag.is_none())
                                    });
                                    let joining = match &this.drag {
                                        Some(Drag::Joining { from, at }) => {
                                            this.design.at(from).and_then(|i| places.find(i)).map(|s| {
                                                let from = (s.at[0] + s.at[2] / 2., s.at[1] + s.at[3] / 2.);
                                                [from, this.eye.back(this.local(*at))]
                                            })
                                        }
                                        _ => None,
                                    };
                                    let scene = Scene {
                                        design: &this.design,
                                        places: &places,
                                        direction: this.direction,
                                        eye: this.eye,
                                        chosen: this.chosen,
                                        also: &this.also,
                                        hover: this.hover,
                                        ties: this.chosen.map(|_| &this.ties),
                                        ask: this.ask.as_ref(),
                                        found: &this.found_set,
                                        drop,
                                        joining,
                                    };
                                    paint::paint(&scene, &kept, (&sprites, &pictures), bounds, window, cx);
                                });
                            },
                        )
                        .size_full(),
                    ),
            )
            .children(hint.and_then(|(at, words)| {
                let at = at - self.origin;
                words.map(|words| {
                    let right = f32::from(at.x) > self.size.0 * 0.7;
                    div()
                        .debug_selector(|| "plan-hint".into())
                        .absolute()
                        .when(!right, |el| el.left(at.x + px(14.)))
                        .when(right, |el| el.right(px(self.size.0) - at.x + px(8.)))
                        .top(at.y + px(12.))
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
                })
            }))
            .child(self.tour_mark())
            .child(self.tools(window, cx))
            .children(self.verdict(cx))
            .children((!self.shows_ways() || self.size.0 > 900.).then(|| self.corner(cx)))
            .children(self.foot(cx))
            .children(self.adding_card(cx))
            .children(self.empty_words(cx))
            .when(self.popup.is_some(), |el| el.children(self.render_popup()))
    }

    /// Its name, and where it runs.
    fn called(&self, thing: &Thing) -> String {
        let on = self.design.at(&thing.key).and_then(|i| self.design.above(i).first().copied());
        match on.and_then(|i| self.design.get(i)) {
            Some(on) => format!("{} on {}", thing.name, on.name),
            None => thing.name.to_string(),
        }
    }

    /// What is said beside the pointer. Used by tests.
    pub fn hint(&self) -> Option<String> {
        self.hover.and_then(|i| self.design.get(i)).map(|t| self.called(t))
    }

    fn moving_words(&self, at: Point<Pixels>) -> Option<String> {
        let what = match self.picked.as_slice() {
            [one] => self.name_of(one).to_string(),
            many => format!("{} services", many.len()),
        };
        Some(match self.landing_at(at, true).and_then(|d| self.meant(d)) {
            Some((on, _)) => format!("{what} to {}", self.name_of(&on)),
            None => what,
        })
    }

    fn joining_words(&self, from: &Key, at: Point<Pixels>) -> Option<String> {
        let to = self.aim(at).and_then(|i| self.design.get(i)).filter(|t| t.key != *from)?;
        let verb = match (from, to.is) {
            (Key::Person(_), _) => "use",
            (Key::Device(_), Is::Power(_) | Is::Strip(_)) => "is plugged into",
            (Key::Device(_), Is::Machine(_) | Is::Line) => "is joined by a cable to",
            _ => "needs",
        };
        Some(format!("{} {verb} {}", self.name_of(from), to.name))
    }

    pub(super) fn show_device(&mut self, cx: &mut Context<Self>) {
        if let Some(Key::Device(id)) = self.picked.last() {
            cx.emit(PlanEvent::ShowDevice(id.clone()));
        }
    }
}

impl crate::beneath::Beneath for Plan {
    fn something_at(&self, at: Point<Pixels>, _: &App) -> bool {
        self.aim(at).is_some()
    }

    fn is_framing(&self) -> bool {
        self.hover.is_some()
    }

    fn carry(&mut self, by: Point<Pixels>, cx: &mut Context<Self>) {
        self.eye.at = (self.eye.at.0 + f32::from(by.x), self.eye.at.1 + f32::from(by.y));
        (self.fits, self.near) = (false, None);
        cx.notify();
    }

    fn stands(&self, _: &App) -> String {
        let broken = self.ask.as_ref().map(|a| &a.broken);
        format!("{:?} {:?} {broken:?} {}", self.eye, self.picked, self.popup.is_some())
    }
}
