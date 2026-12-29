//! The room on screen: the picture, the tools beside it and its commands.

use gpui_kit::{
    component::{ActiveTheme as _, Selectable as _, Sizable as _, button::Button},
    *,
};

use super::{
    super::{
        bits::segments,
        floor::Hit,
        stage::percent,
        view::{Gesture, RackDesigner},
    },
    KEY_SLIDE, KEY_TILT, KEY_TURN, ShowIn3d, SlideDown, SlideLeft, SlideRight, SlideUp, TiltDown, TiltUp,
    ToggleDoors, ToggleSides, TurnLeft, TurnRight, Unhurried, ViewCorner, ViewFront, ViewLeft, ViewRear,
    ViewRight, gaps,
    paint::{self, Scene},
    smooth,
};
use crate::{
    audio::{self, Sound},
    motion::{self, Beat, Motion, Run},
    theme::Signal,
};
use nexmap_rack::solid::{Outlook, v3};

impl RackDesigner {
    pub(super) fn go_to_stop(&mut self, yaw: f32, pitch: f32, cx: &mut Context<Self>) {
        self.look_at(yaw, pitch, cx);
        audio::play(Sound::Toggle, cx);
    }

    /// The racks in the round, in place of the flat stage.
    pub(in crate::rack) fn show_room(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let at = self.local(self.pointer);
        let from = match (&self.gesture, &self.cable_from) {
            (Gesture::Cable { from, .. }, _) | (_, Some(from)) => Some(from.clone()),
            _ => None,
        };
        let wire = from.map(|from| {
            let ok = match &self.hover {
                Some(Hit::Port(port)) => self.may_connect(&from, port).is_ok(),
                _ => true,
            };
            (from, (at.x as f32, at.y as f32), ok)
        });
        let look = self.look(cx);
        let (floor, room, eye) = (self.floor.clone(), self.space.room.clone(), self.space.eye.clone());
        let picture = self.kept_picture(cx);
        let cursor = match &self.gesture {
            Gesture::Pan { .. } | Gesture::Carry => CursorStyle::ClosedHand,
            Gesture::Cable { .. } => CursorStyle::Crosshair,
            _ if self.space_held => CursorStyle::OpenHand,
            _ if self.placing.is_some() || self.cable_from.is_some() => CursorStyle::Crosshair,
            _ => match &self.hover {
                Some(Hit::Port(_)) => CursorStyle::Crosshair,
                Some(Hit::Device(_) | Hit::Cable(_)) => CursorStyle::PointingHand,
                _ => CursorStyle::OpenHand,
            },
        };
        let spark = Signal::of(cx).spark;
        let words = format!("3D view {}. {}", self.bearing_words(), self.stage_words(cx));

        div()
            .id("rack-stage")
            .debug_selector(|| "rack-stage".into())
            .key_context("RackStage")
            .track_focus(&self.focus)
            .role(Role::Group)
            .aria_label(words)
            .aria_description(
                "Control or Command with the arrow keys turns and tilts the view, and with Shift slides it. \
                 Arrow keys choose gear and racks. Alt with up or down moves gear.",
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
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let at = this.local(event.position);
                this.scroll_room(event, at, cx);
            }))
            .on_pinch(cx.listener(|this, event: &PinchEvent, _, cx| {
                this.zoom_room(1. + f64::from(event.delta), Some(this.local(event.position)), cx);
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
            .child(picture)
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, cx| {
                        // The picture has been laid out by now, so the camera is known.
                        let eye = eye.borrow();
                        let scene = Scene {
                            frame: eye.now.frame(eye.size.0, eye.size.1),
                            room: &room,
                            floor: &floor,
                            work: None,
                            look: &look,
                            panels: false,
                            doors: false,
                            moving: false,
                            thrift: 1.,
                            wire,
                        };
                        paint::paint_pointer(&scene, bounds, window, cx);
                    },
                )
                .absolute()
                .inset_0(),
            )
    }

    /// The picture itself, without what follows the pointer.
    pub(super) fn picture(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let look = self.look(cx);
        let (floor, work, room) = (self.floor.clone(), self.work.clone(), self.space.room.clone());
        let (eye, camera) = (self.space.eye.clone(), self.camera.clone());
        let pace = eye.clone();
        let (panels, doors) = (self.space.panels, self.space.doors);
        let key = self.key_shows();
        let (said, this) = (self.space.zoom_said.clone(), cx.entity().downgrade());
        let subject = self.subject().map(|mut b| {
            // The trays are part of the row while there is something in them.
            if look.only.is_none() && look.cables && room.has_trays() {
                b.max = v3(b.max.x, b.max.y.max(room.roof + 40.), b.max.z);
            }
            b
        });
        canvas(
            move |bounds, window, cx| {
                let now = cx.background_executor().now();
                camera.borrow_mut().bounds = bounds;
                let mut eye = eye.borrow_mut();
                eye.size = (bounds.size.width.into(), bounds.size.height.into());
                let (w, h) = eye.size;
                if eye.fits
                    && w > 0.
                    && let Some(subject) = &subject
                {
                    eye.to = eye.to.fit(subject, w, h, gaps(eye.size, key));
                }
                eye.now = match eye.from {
                    Some((from, since)) => {
                        let t = Run::new(Beat::Camera, since).at(now, Motion::of(cx));
                        motion::go_on(window);
                        if t >= 1. {
                            eye.from = None;
                            eye.to
                        } else {
                            from.towards(&eye.to, smooth(t))
                        }
                    }
                    None => eye.to,
                };
                let animated = look.traced < 1. || look.failure.is_some_and(|(_, t)| t < 1.);
                let moving = eye.moving(now) || animated;
                if animated {
                    motion::go_on(window);
                }
                // Only here is it known where the camera is, so what is said of it follows.
                if !moving && said.get() != percent(eye.scale()) {
                    let this = this.clone();
                    motion::next_frame(window, move |_, cx| {
                        let _ = this.update(cx, |_, cx| cx.notify());
                    });
                }
                let thrift = if moving { eye.thrift.max(1.) } else { 1. };
                (floor, work, room, look, eye.now.frame(w, h), moving, thrift)
            },
            move |bounds, (floor, work, room, look, frame, moving, thrift), window, cx| {
                let scene = Scene {
                    frame,
                    room: &room,
                    floor: &floor,
                    work: work.as_deref(),
                    look: &look,
                    panels,
                    doors,
                    moving,
                    thrift,
                    wire: None,
                };
                // How long it really takes, so this is the one clock that is not the app's.
                let start = std::time::Instant::now();
                paint::paint(&scene, bounds, window, cx);
                if !cx.has_global::<Unhurried>() {
                    pace.borrow_mut().keep_up(start.elapsed().as_secs_f32() * 1000., moving);
                }
            },
        )
        .size_full()
    }

    /// The compass and what can be taken off, beside the picture.
    pub(in crate::rack) fn render_room_tools(&mut self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (border, page) = (theme.border, theme.popover);
        let open = self.active().and_then(|i| self.space.room.racks.get(i)).is_some_and(|r| r.open);
        let many = self.floor.racks.len() > 1;
        let narrow = self.camera.borrow().bounds.size.width < px(900.);
        let says = self.placing.is_some() || self.cable_from.is_some() || self.failure.is_some();
        let compass = self.render_compass(cx);
        let this = cx.entity().downgrade();
        let toggle = |id: &'static str, name: &'static str, tip: &'static str, on: bool| {
            Button::new(id).outline().xsmall().flex_1().label(name).selected(on).toggled(on).tooltip(tip)
        };
        div()
            .absolute()
            .right_3()
            // Clear of what the stage says along the top, when both cannot fit.
            .top(px(if narrow && says { 72. } else { 12. }))
            .w(px(112.))
            .p_1()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .rounded(px(5.))
            .border_1()
            .border_color(border)
            .bg(page)
            .debug_selector(|| "room-tools".into())
            .occlude()
            .child(compass)
            .children(many.then(|| {
                segments(
                    "room-scope",
                    "How much to show",
                    &[(false, "Row"), (true, "One")],
                    Some(self.single),
                    cx,
                    move |single, _, cx| {
                        let _ = this.update(cx, |this, cx| this.show_single(single, cx));
                    },
                )
                .w_full()
            }))
            .children((!open).then(|| {
                div()
                    .flex()
                    .w_full()
                    .gap_0p5()
                    .child(
                        toggle("room-sides", "Sides", "Side panels on or off", self.space.panels)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_sides(cx))),
                    )
                    .child(
                        toggle("room-doors", "Doors", "Doors on or off", self.space.doors)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_doors(cx))),
                    )
            }))
    }

    pub fn toggle_sides(&mut self, cx: &mut Context<Self>) {
        self.space.panels = !self.space.panels;
        audio::play(Sound::Toggle, cx);
        cx.notify();
    }

    pub fn toggle_doors(&mut self, cx: &mut Context<Self>) {
        self.space.doors = !self.space.doors;
        audio::play(Sound::Toggle, cx);
        cx.notify();
    }

    fn turn_by_key(&mut self, turn: f32, tilt: f32, cx: &mut Context<Self>) {
        if !self.space.on {
            return;
        }
        // From where it is going, so that quick presses add up.
        let mut to = self.space.eye.borrow().to;
        to.turn(turn, tilt);
        self.fly(to, false, cx);
    }

    fn slide_by_key(&mut self, dx: f32, dy: f32, cx: &mut Context<Self>) {
        if !self.space.on {
            return;
        }
        let (mut to, height) = {
            let eye = self.space.eye.borrow();
            (eye.to, eye.size.1)
        };
        to.slide(dx, dy, height);
        self.fly(to, false, cx);
    }

    /// Views and what can be taken off switch the room on if need be.
    fn in_room(&mut self, cx: &mut Context<Self>, act: impl FnOnce(&mut Self, &mut Context<Self>)) {
        self.show_in_3d(true, cx);
        act(self, cx);
    }

    /// Puts the room's shortcuts on the screen's outermost element.
    pub(in crate::rack) fn listen_room(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        let (step, tilt, slide) = (KEY_TURN, KEY_TILT, KEY_SLIDE);
        el.on_action(cx.listener(|this, _: &ShowIn3d, _, cx| this.show_in_3d(!this.space.on, cx)))
            .on_action(cx.listener(move |this, _: &TurnLeft, _, cx| this.turn_by_key(-step, 0., cx)))
            .on_action(cx.listener(move |this, _: &TurnRight, _, cx| this.turn_by_key(step, 0., cx)))
            .on_action(cx.listener(move |this, _: &TiltUp, _, cx| this.turn_by_key(0., tilt, cx)))
            .on_action(cx.listener(move |this, _: &TiltDown, _, cx| this.turn_by_key(0., -tilt, cx)))
            .on_action(cx.listener(move |this, _: &SlideLeft, _, cx| this.slide_by_key(slide, 0., cx)))
            .on_action(cx.listener(move |this, _: &SlideRight, _, cx| this.slide_by_key(-slide, 0., cx)))
            .on_action(cx.listener(move |this, _: &SlideUp, _, cx| this.slide_by_key(0., slide, cx)))
            .on_action(cx.listener(move |this, _: &SlideDown, _, cx| this.slide_by_key(0., -slide, cx)))
            .on_action(cx.listener(|this, _: &ViewCorner, _, cx| {
                this.in_room(cx, |this, cx| this.look_from(Outlook::Corner, cx));
            }))
            .on_action(cx.listener(|this, _: &ViewFront, _, cx| {
                this.in_room(cx, |this, cx| this.look_from(Outlook::Front, cx));
            }))
            .on_action(cx.listener(|this, _: &ViewRear, _, cx| {
                this.in_room(cx, |this, cx| this.look_from(Outlook::Rear, cx));
            }))
            .on_action(cx.listener(|this, _: &ViewLeft, _, cx| {
                this.in_room(cx, |this, cx| this.look_from(Outlook::Left, cx));
            }))
            .on_action(cx.listener(|this, _: &ViewRight, _, cx| {
                this.in_room(cx, |this, cx| this.look_from(Outlook::Right, cx));
            }))
            .on_action(cx.listener(|this, _: &ToggleSides, _, cx| {
                this.in_room(cx, Self::toggle_sides);
            }))
            .on_action(cx.listener(|this, _: &ToggleDoors, _, cx| {
                this.in_room(cx, Self::toggle_doors);
            }))
    }
}
