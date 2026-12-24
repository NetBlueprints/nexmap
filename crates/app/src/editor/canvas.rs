use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    rc::Rc,
};

use gpui_kit::{prelude::FluentBuilder as _, *};
use nexmap_model::{Id, Point, Rect};

use super::{
    paint::{Look, paint},
    session::{Event, Session, Tool},
    sprites::Sprites,
    viewport::Viewport,
};
use crate::{
    audio::{self, Sound},
    keys,
};

actions!(
    canvas,
    [
        Undo,
        Redo,
        SelectAll,
        Delete,
        Cancel,
        Fit,
        ZoomIn,
        ZoomOut,
        SelectTool,
        PanTool,
        ConnectTool,
        NudgeLeft,
        NudgeRight,
        NudgeUp,
        NudgeDown
    ]
);

/// Sets up the canvas shortcuts. Call once, at start-up.
pub fn init(cx: &mut App) {
    keys::bind(
        cx,
        "Canvas",
        [
            ("secondary-z", Box::new(Undo)),
            ("secondary-shift-z", Box::new(Redo)),
            ("secondary-y", Box::new(Redo)),
            ("secondary-a", Box::new(SelectAll)),
            ("delete", Box::new(Delete)),
            ("backspace", Box::new(Delete)),
            ("escape", Box::new(Cancel)),
            ("secondary-0", Box::new(Fit)),
            ("secondary-=", Box::new(ZoomIn)),
            ("secondary--", Box::new(ZoomOut)),
            ("v", Box::new(SelectTool)),
            ("h", Box::new(PanTool)),
            ("c", Box::new(ConnectTool)),
            ("left", Box::new(NudgeLeft)),
            ("right", Box::new(NudgeRight)),
            ("up", Box::new(NudgeUp)),
            ("down", Box::new(NudgeDown)),
        ],
    );
}

/// Pointer travel, in pixels, before a press becomes a drag.
const DRAG_THRESHOLD: f64 = 4.;
/// Extra room around a device, in pixels, that still counts as hitting it.
const REACH: f64 = 5.;

#[derive(Clone, Default)]
enum Gesture {
    #[default]
    None,
    Pan {
        last: Point,
    },
    /// Pressed on a device, but not moved far enough to be a drag yet.
    Press {
        from: Point,
    },
    Move {
        from: Point,
        origins: Vec<(Id, Point)>,
    },
    Marquee {
        from: Point,
        to: Point,
        add: bool,
    },
    Connect {
        from: Id,
        to: Point,
    },
}

/// The network diagram: draws a session and turns pointer input into edits.
pub struct Canvas {
    session: Entity<Session>,
    viewport: Viewport,
    /// Where the canvas is in the window, as of the last frame.
    bounds: Rc<Cell<Bounds<Pixels>>>,
    sprites: Rc<RefCell<Sprites>>,
    gesture: Gesture,
    hovered: Option<Id>,
    space_held: bool,
    /// Fit the design once the canvas knows its size.
    needs_fit: bool,
    focus: FocusHandle,
    _session_events: Subscription,
}

impl Focusable for Canvas {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Canvas {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let events = cx.subscribe(&session, |_, _, _: &Event, cx| cx.notify());
        Self {
            session,
            viewport: Viewport::default(),
            bounds: Rc::default(),
            sprites: Rc::default(),
            gesture: Gesture::None,
            hovered: None,
            space_held: false,
            needs_fit: true,
            focus: cx.focus_handle(),
            _session_events: events,
        }
    }

    /// A window position as canvas pixels.
    fn local(&self, position: gpui_kit::Point<Pixels>) -> Point {
        let p = position - self.bounds.get().origin;
        Point { x: p.x.into(), y: p.y.into() }
    }

    fn centre(&self) -> Point {
        let size = self.bounds.get().size;
        Point { x: f64::from(size.width) / 2., y: f64::from(size.height) / 2. }
    }

    pub fn fit(&mut self, cx: &mut Context<Self>) {
        let size = self.bounds.get().size;
        if let Some(content) = self.session.read(cx).bounds() {
            self.viewport = Viewport::fit(content, size.width.into(), size.height.into());
        }
        cx.notify();
    }

    fn device_at(&self, at: Point, cx: &App) -> Option<Id> {
        let reach = REACH / self.viewport.scale;
        self.session.read(cx).device_at(self.viewport.to_scene(at), reach).map(|d| d.id.clone())
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        let at = self.local(event.position);
        let tool = self.session.read(cx).tool;
        if event.button != MouseButton::Left || self.space_held || tool == Tool::Pan {
            self.gesture = Gesture::Pan { last: at };
            return;
        }
        let hit = self.device_at(at, cx);
        let add = event.modifiers.shift || event.modifiers.secondary(cx);
        self.gesture = match (tool, hit) {
            (Tool::Connect, Some(from)) => Gesture::Connect { from, to: self.viewport.to_scene(at) },
            (_, Some(id)) => {
                self.session.update(cx, |session, cx| {
                    if add {
                        session.toggle(&id, cx);
                    } else if !session.selection().contains(&id) {
                        session.select(HashSet::from([id.clone()]), false, cx);
                    }
                });
                audio::play(Sound::Select, cx);
                Gesture::Press { from: at }
            }
            (_, None) => {
                if !add {
                    self.session.update(cx, |session, cx| session.select(HashSet::new(), false, cx));
                }
                let from = self.viewport.to_scene(at);
                Gesture::Marquee { from, to: from, add }
            }
        };
        cx.notify();
    }

    fn drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let at = self.local(event.position);
        // The button can come up outside the window, where no event reaches us.
        if event.pressed_button.is_none() && !matches!(self.gesture, Gesture::None) {
            self.release(cx);
        }
        let scene = self.viewport.to_scene(at);
        match &mut self.gesture {
            Gesture::None => {
                let hovered = self.device_at(at, cx);
                if hovered != self.hovered {
                    self.hovered = hovered;
                    cx.notify();
                }
            }
            Gesture::Pan { last } => {
                let moved = (at.x - last.x, at.y - last.y);
                *last = at;
                self.viewport.pan(moved.0, moved.1);
                cx.notify();
            }
            Gesture::Press { from } => {
                if (at.x - from.x).hypot(at.y - from.y) >= DRAG_THRESHOLD {
                    let from = self.viewport.to_scene(*from);
                    let origins = self.session.read(cx).movable_selection();
                    self.gesture = Gesture::Move { from, origins };
                }
            }
            Gesture::Move { from, origins } => {
                let (dx, dy) = (scene.x - from.x, scene.y - from.y);
                let origins = origins.clone();
                self.session.update(cx, |session, cx| session.drag_to(&origins, dx, dy, cx));
            }
            Gesture::Marquee { to, .. } => {
                *to = scene;
                cx.notify();
            }
            Gesture::Connect { to, .. } => {
                *to = scene;
                self.hovered = self.device_at(at, cx);
                cx.notify();
            }
        }
    }

    fn release(&mut self, cx: &mut Context<Self>) {
        match std::mem::take(&mut self.gesture) {
            Gesture::Move { .. } => {
                self.session.update(cx, |session, _| session.finish_drag());
                audio::play(Sound::Place, cx);
            }
            Gesture::Marquee { from, to, add } => {
                let area = rect_between(from, to);
                if area.width > 0. || area.height > 0. {
                    self.session.update(cx, |session, cx| {
                        let inside = session
                            .document()
                            .devices
                            .iter()
                            .filter(|d| session.is_visible(&d.layer_id) && d.bounds().intersects(&area))
                            .map(|d| d.id.clone())
                            .collect();
                        session.select(inside, add, cx);
                    });
                }
            }
            Gesture::Connect { from, to } => {
                let reach = REACH / self.viewport.scale;
                let target = self.session.read(cx).device_at(to, reach).map(|d| d.id.clone());
                let linked = target
                    .is_some_and(|to| self.session.update(cx, |session, cx| session.connect(&from, &to, cx)));
                if linked {
                    audio::play(Sound::Connect, cx);
                }
            }
            Gesture::None | Gesture::Pan { .. } | Gesture::Press { .. } => {}
        }
        cx.notify();
    }

    fn scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(20.));
        let (dx, dy) = (f64::from(delta.x), f64::from(delta.y));
        if event.modifiers.secondary(cx) || event.modifiers.control {
            self.viewport.zoom((dy * 0.0055).exp(), self.local(event.position));
        } else if event.modifiers.shift && dx == 0. {
            self.viewport.pan(dy, 0.);
        } else {
            self.viewport.pan(dx, dy);
        }
        cx.notify();
    }

    /// Escape undoes the most recent intention: the gesture, the tool, then the selection.
    fn cancel(&mut self, cx: &mut Context<Self>) {
        match std::mem::take(&mut self.gesture) {
            Gesture::Move { origins, .. } => self.session.update(cx, |session, cx| {
                session.drag_to(&origins, 0., 0., cx);
                session.finish_drag();
            }),
            Gesture::None => self.session.update(cx, |session, cx| {
                if session.tool != Tool::Select {
                    session.tool = Tool::Select;
                    cx.notify();
                } else {
                    session.select(HashSet::new(), false, cx);
                }
            }),
            _ => {}
        }
        cx.notify();
    }

    fn choose_tool(&mut self, tool: Tool, cx: &mut Context<Self>) {
        self.session.update(cx, |session, cx| {
            session.tool = tool;
            cx.notify();
        });
        cx.notify();
    }

    fn nudge(&mut self, dx: f64, dy: f64, cx: &mut Context<Self>) {
        self.session.update(cx, |session, cx| session.nudge(dx, dy, cx));
    }

    fn cursor(&self, cx: &App) -> CursorStyle {
        match (&self.gesture, self.session.read(cx).tool) {
            (Gesture::Pan { .. }, _) => CursorStyle::ClosedHand,
            _ if self.space_held => CursorStyle::OpenHand,
            (_, Tool::Pan) => CursorStyle::OpenHand,
            (_, Tool::Connect) => CursorStyle::Crosshair,
            _ if self.hovered.is_some() => CursorStyle::PointingHand,
            _ => CursorStyle::Arrow,
        }
    }
}

fn rect_between(a: Point, b: Point) -> Rect {
    Rect { x: a.x.min(b.x), y: a.y.min(b.y), width: (a.x - b.x).abs(), height: (a.y - b.y).abs() }
}

impl Render for Canvas {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        const STEP: f64 = 4.;
        let session = self.session.read(cx);
        let document = session.document().clone();
        let mut look = Look {
            viewport: self.viewport,
            selection: session.selection().clone(),
            hovered: self.hovered.clone(),
            marquee: match self.gesture {
                Gesture::Marquee { from, to, .. } => Some(rect_between(from, to)),
                _ => None,
            },
            connecting: match &self.gesture {
                Gesture::Connect { from, to } => Some((from.clone(), *to)),
                _ => None,
            },
        };
        let (known, fit, content) = (self.bounds.clone(), self.needs_fit, session.bounds());
        let sprites = self.sprites.clone();
        let this = cx.weak_entity();

        div()
            .id("canvas")
            .key_context("Canvas")
            .track_focus(&self.focus)
            .size_full()
            .overflow_hidden()
            .cursor(self.cursor(cx))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::press))
            .on_mouse_move(cx.listener(|this, event, _, cx| this.drag(event, cx)))
            .map(|el| {
                [MouseButton::Left, MouseButton::Middle, MouseButton::Right].into_iter().fold(
                    el,
                    |el, button| {
                        el.on_mouse_up(button, cx.listener(|this, _, _, cx| this.release(cx)))
                            .on_mouse_up_out(button, cx.listener(|this, _, _, cx| this.release(cx)))
                    },
                )
            })
            .on_scroll_wheel(cx.listener(|this, event, _, cx| this.scroll(event, cx)))
            .on_pinch(cx.listener(|this, event: &PinchEvent, _, cx| {
                this.viewport.zoom(1. + f64::from(event.delta), this.local(event.position));
                cx.notify();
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
            .on_action(cx.listener(|this, _: &Undo, _, cx| {
                if this.session.update(cx, |session, cx| session.undo(cx)) {
                    audio::play(Sound::Undo, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Redo, _, cx| {
                if this.session.update(cx, |session, cx| session.redo(cx)) {
                    audio::play(Sound::Redo, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Delete, _, cx| {
                if this.session.update(cx, |session, cx| session.delete_selection(cx)) {
                    audio::play(Sound::Delete, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| {
                this.session.update(cx, |session, cx| session.select_all(cx));
            }))
            .on_action(cx.listener(|this, _: &Cancel, _, cx| this.cancel(cx)))
            .on_action(cx.listener(|this, _: &Fit, _, cx| this.fit(cx)))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| {
                this.viewport.zoom(1.25, this.centre());
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| {
                this.viewport.zoom(0.8, this.centre());
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &SelectTool, _, cx| this.choose_tool(Tool::Select, cx)))
            .on_action(cx.listener(|this, _: &PanTool, _, cx| this.choose_tool(Tool::Pan, cx)))
            .on_action(cx.listener(|this, _: &ConnectTool, _, cx| this.choose_tool(Tool::Connect, cx)))
            .on_action(cx.listener(|this, _: &NudgeLeft, _, cx| this.nudge(-STEP, 0., cx)))
            .on_action(cx.listener(|this, _: &NudgeRight, _, cx| this.nudge(STEP, 0., cx)))
            .on_action(cx.listener(|this, _: &NudgeUp, _, cx| this.nudge(0., -STEP, cx)))
            .on_action(cx.listener(|this, _: &NudgeDown, _, cx| this.nudge(0., STEP, cx)))
            .child(
                canvas(
                    move |bounds, _, cx| {
                        known.set(bounds);
                        if fit && bounds.size.width > px(0.) {
                            if let Some(content) = content {
                                look.viewport = Viewport::fit(
                                    content,
                                    bounds.size.width.into(),
                                    bounds.size.height.into(),
                                );
                            }
                            let viewport = look.viewport;
                            // Entities cannot change mid-frame, so keep it for the next one.
                            cx.defer(move |cx| {
                                let _ = this.update(cx, |this, _| {
                                    this.viewport = viewport;
                                    this.needs_fit = false;
                                });
                            });
                        }
                        look
                    },
                    move |bounds, look, window, cx| {
                        window.with_content_mask(
                            Some(ContentMask { bounds, ..Default::default() }),
                            |window| {
                                paint(&document, &look, &mut sprites.borrow_mut(), bounds, window, cx);
                            },
                        );
                    },
                )
                .size_full(),
            )
    }
}
