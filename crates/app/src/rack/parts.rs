//! Ports and parts: the front and the back of a device as they are, and putting together
//! what is on them. It works on the shared design, so every change is one step to undo.

use std::{cell::Cell, collections::HashSet, rc::Rc};

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        input::{Input, InputEvent, InputState},
        menu::{DropdownMenu as _, PopupMenuItem},
        switch::Switch,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::{fit::CONNECTORS, topology::display_name};
use nexmap_model::{
    Device, DevicePart, Document, Id, Interface, PartKind, Point, PortLayout, PortRef, PowerFeed, Rect,
    Redundancy,
};
use nexmap_rack::{
    Side,
    faceplate::face_as_built,
    joining::{modules_for, set_module},
    layouts::{PARTS, READY, Ready, ReadyPart, add_ready, for_device},
    parts::{self, Given, PartError, arrange, ground, own_side, title},
    placement::Slot,
    power::{leads, planned_feeds},
};

use super::{
    bits::{fact, key, segments, tool},
    floor::Plan,
    paint,
};
use crate::{
    audio::{self, Sound},
    editor::{Event, Session, Viewport},
    overlay::{self, Dismissed},
    theme::{MONO, Signal},
    ui::{Held, Tone, eyebrow, name_field},
};

/// Pointer travel before a press becomes a drag.
const DRAG_THRESHOLD: f32 = 4.;
/// How far a key moves a part, in millimetres.
const STEP_MM: f64 = 5.;

/// What is chosen on the device.
#[derive(Clone, Debug, Default, PartialEq)]
enum Chosen {
    #[default]
    Nothing,
    Part(Id),
    /// A port, in the part it belongs to.
    Port(Id),
}

/// A face as it is drawn: where, and how large a millimetre is.
#[derive(Clone, Copy, Debug, Default)]
struct Place {
    bounds: Bounds<Pixels>,
    scale: f64,
}

impl Place {
    fn to_face(self, at: gpui_kit::Point<Pixels>) -> Point {
        let by = at - self.bounds.origin;
        let scale = self.scale.max(1e-6);
        Point { x: f64::from(by.x) / scale, y: f64::from(by.y) / scale }
    }
}

/// What the pointer has in hand.
#[derive(Clone, Debug)]
struct Drag {
    what: Chosen,
    from: gpui_kit::Point<Pixels>,
    /// Where on the part it was taken hold of.
    grab: Point,
    moving: bool,
}

/// A change that takes cables with it, and waits for a yes.
#[derive(Clone, Debug, PartialEq)]
enum Doubt {
    Delete(Id),
    TakeOut(Id),
    Count(Id, usize),
    Port(Id),
}

/// What the side of the window shows when nothing is chosen.
#[derive(Clone, Debug, Default, PartialEq)]
enum Shelf {
    #[default]
    Add,
    /// Choosing devices to give a layout to.
    Give(Giving),
}

/// What can be put on the device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Offer {
    #[default]
    Parts,
    Layouts,
    Templates,
}

#[derive(Clone, Debug, PartialEq)]
struct Giving {
    name: SharedString,
    what: Source,
    to: HashSet<Id>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Field {
    Name,
    Count,
    Pattern,
    First,
    Speed,
    Connector,
    Watts,
    Layout,
}

#[derive(Clone, Debug, PartialEq)]
enum Source {
    Ready(&'static str),
    Own(Id),
    /// The ports and parts of the device in the window.
    This,
}

struct Entry {
    field: Field,
    input: Entity<InputState>,
    known: String,
    /// What the field held after it was filled or stored.
    shown: Held,
    _events: Subscription,
}

pub struct PartsEditor {
    session: Entity<Session>,
    device: Id,
    chosen: Chosen,
    /// Where new parts go.
    side: Side,
    places: Rc<[Cell<Place>; 2]>,
    drag: Option<Drag>,
    pointer: gpui_kit::Point<Pixels>,
    entries: Vec<Entry>,
    /// What the fields belong to, so text typed for one part is never stored on the next.
    fields_for: Chosen,
    doubt: Option<(Doubt, usize)>,
    shelf: Shelf,
    offer: Offer,
    said: Option<(Tone, SharedString)>,
    focus: FocusHandle,
    faces: FocusHandle,
    /// What was pressed is no longer there, so the drawing takes the keyboard.
    refocus: bool,
    _events: Vec<Subscription>,
}

impl EventEmitter<Dismissed> for PartsEditor {}

impl Focusable for PartsEditor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn index(side: Side) -> usize {
    usize::from(side == Side::Rear)
}

impl PartsEditor {
    pub fn new(session: Entity<Session>, device: Id, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let events = vec![cx.subscribe(&session, |this, session, event: &Event, cx| {
            if matches!(event, Event::Edited) {
                let gone = !session.read(cx).document().devices.contains(this.device.as_str());
                if gone {
                    return cx.emit(Dismissed);
                }
                this.tidy(cx);
                cx.notify();
            }
        })];
        let own = session.read(cx).document().devices.get(device.as_str());
        // A server is built at its back, and a switch at its front.
        let side = own.map_or(Side::Front, |d| {
            let rear = d.interfaces.iter().filter(|p| own_side(d, p) == Side::Rear).count();
            let front = d.interfaces.len() - rear;
            use nexmap_model::DeviceType::*;
            let back = matches!(d.device_type, Server | Storage | Nas | Ups | EndUser | Vm | Container);
            if rear > front || rear == front && back { Side::Rear } else { Side::Front }
        });
        Self {
            session,
            device,
            chosen: Chosen::Nothing,
            side,
            places: Rc::default(),
            drag: None,
            pointer: Default::default(),
            entries: Vec::new(),
            fields_for: Chosen::Nothing,
            doubt: None,
            shelf: Shelf::Add,
            offer: Offer::Parts,
            said: None,
            focus: cx.focus_handle(),
            faces: cx.focus_handle(),
            refocus: false,
            _events: events,
        }
    }

    fn own<'a>(&self, cx: &'a App) -> Option<&'a Device> {
        self.session.read(cx).document().devices.get(self.device.as_str())
    }

    /// The device with every port in a part, as the first change will make it.
    fn whole(&self, cx: &App) -> Option<Device> {
        let mut device = self.own(cx)?.clone();
        parts::adopt(&mut device);
        Some(device)
    }

    /// Lets go of what is gone.
    fn tidy(&mut self, cx: &App) {
        let Some(device) = self.own(cx) else { return };
        let there = match &self.chosen {
            Chosen::Nothing => true,
            Chosen::Part(id) => device.part(id.as_str()).is_some(),
            Chosen::Port(id) => device.interface(id.as_str()).is_some(),
        };
        if !there {
            self.chosen = Chosen::Nothing;
        }
        self.doubt = None;
    }

    // ---- changes ---------------------------------------------------------

    fn change<T, E: std::fmt::Display>(
        &mut self,
        label: &str,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Document) -> Result<T, E>,
    ) -> Option<T> {
        let mut result = None;
        self.session.update(cx, |session, cx| {
            session.edit(label, cx, |document| {
                let mut next = document.clone();
                let done = edit(&mut next);
                if done.is_ok() {
                    *document = next;
                }
                result = Some(done);
            })
        });
        self.said = None;
        match result? {
            Ok(value) => Some(value),
            Err(why) => {
                audio::play(Sound::Error, cx);
                self.said = Some((Tone::Warning, why.to_string().into()));
                cx.notify();
                None
            }
        }
    }

    /// Changes the device itself, with its ports in parts first.
    fn on_device<T>(
        &mut self,
        label: &str,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Device) -> Result<T, PartError>,
    ) -> Option<T> {
        let id = self.device.clone();
        self.change(label, cx, |d| {
            d.devices
                .update(id.as_str(), |device| {
                    parts::adopt(device);
                    edit(device)
                })
                .unwrap_or(Err(PartError::Gone))
        })
    }

    /// Before the first change the parts have names nobody else knows, so choosing one makes
    /// the device be built of parts. That is no change to what it shows.
    fn settle_parts(&mut self, cx: &mut Context<Self>) {
        let loose = self.own(cx).is_some_and(|d| {
            d.interfaces.iter().any(|p| p.part_id.as_ref().is_none_or(|id| d.part(id.as_str()).is_none()))
        });
        if loose {
            self.on_device("Take apart into parts", cx, |_| Ok(()));
        }
    }

    /// Puts a part where there is room for it. Returns whether there was.
    pub fn add_part(&mut self, part: &'static ReadyPart, cx: &mut Context<Self>) -> bool {
        let side = self.side;
        // An empty bay of the kind is where it belongs.
        let bay = self.own(cx).and_then(|d| {
            let fits = |p: &&DevicePart| p.is_empty() && p.kind == part.kind();
            let wanted = match &self.chosen {
                Chosen::Part(id) => d.part(id.as_str()).filter(fits),
                _ => None,
            };
            wanted.or_else(|| d.parts.iter().find(fits)).map(|p| p.id.clone())
        });
        let made = self.on_device("Add a part", cx, |d| match &bay {
            Some(bay) => {
                let spec = part.spec(d);
                parts::fill_bay(d, bay, &spec)
            }
            None => add_ready(d, part, side, None),
        });
        let Some(id) = made else { return false };
        audio::play(Sound::Place, cx);
        self.choose(Chosen::Part(id), cx);
        true
    }

    /// A block of ports to begin with, whose fields then say what it is.
    pub fn add_group(&mut self, cx: &mut Context<Self>) {
        let side = self.side;
        let made = self.on_device("Add ports", cx, |d| {
            let pattern = "Port {n}";
            let spec = parts::Spec {
                count: 4,
                connector: "RJ45".into(),
                pattern: pattern.into(),
                first: parts::next_number(d, pattern),
                ..parts::Spec::default()
            };
            parts::add(d, &spec, side, None)
        });
        if let Some(id) = made {
            audio::play(Sound::Place, cx);
            self.choose(Chosen::Part(id), cx);
        }
    }

    pub fn duplicate(&mut self, cx: &mut Context<Self>) {
        let Chosen::Part(id) = self.chosen.clone() else { return };
        if let Some(copy) = self.on_device("Duplicate the part", cx, |d| parts::duplicate(d, &id)) {
            audio::play(Sound::Place, cx);
            self.choose(Chosen::Part(copy), cx);
        }
    }

    /// How many cables go if these ports do.
    fn cables(&self, ports: &HashSet<Id>, cx: &App) -> usize {
        parts::cables_on(self.session.read(cx).document(), &self.device, ports)
    }

    fn ports_in(&self, part: &Id, cx: &App) -> HashSet<Id> {
        self.own(cx).map(|d| d.ports_of(part).map(|p| p.id.clone()).collect()).unwrap_or_default()
    }

    /// Deletes what is chosen. Ports with cables are asked about first.
    pub fn delete(&mut self, cx: &mut Context<Self>) {
        match self.chosen.clone() {
            Chosen::Nothing => {}
            Chosen::Part(id) => self.doubtful(Doubt::Delete(id), cx),
            Chosen::Port(id) => self.doubtful(Doubt::Port(id), cx),
        }
    }

    /// Goes on with a change, or asks if there are cables that it would take away.
    fn doubtful(&mut self, what: Doubt, cx: &mut Context<Self>) {
        let ports = match &what {
            Doubt::Delete(id) | Doubt::TakeOut(id) => self.ports_in(id, cx),
            Doubt::Port(id) => HashSet::from([id.clone()]),
            Doubt::Count(id, count) => {
                let own = self.own(cx).map(|d| d.ports_of(id).skip(*count).map(|p| p.id.clone()).collect());
                own.unwrap_or_default()
            }
        };
        let cables = self.cables(&ports, cx);
        if cables > 0 && self.doubt.as_ref().map(|(d, _)| d) != Some(&what) {
            audio::play(Sound::Error, cx);
            self.doubt = Some((what, cables));
            return cx.notify();
        }
        self.doubt = None;
        let device = self.device.clone();
        let gone = match what {
            Doubt::Delete(id) => self
                .change("Delete the part", cx, |d| Ok::<_, PartError>(parts::remove(d, &device, &id, false))),
            Doubt::TakeOut(id) => self.change("Take the part out", cx, |d| {
                Ok::<_, PartError>(parts::remove(d, &device, &id, true))
            }),
            Doubt::Count(..) | Doubt::Port(_) => self.change("Remove ports", cx, |d| {
                let gone = parts::remove_ports(d, &device, &ports);
                // A block of ports without any is nothing.
                d.devices.update(device.as_str(), |own| {
                    let used: HashSet<Id> = own.interfaces.iter().filter_map(|p| p.part_id.clone()).collect();
                    own.parts.retain(|p| p.kind != PartKind::Ports || used.contains(&p.id));
                });
                Ok::<_, PartError>(gone)
            }),
        };
        if gone.is_some() {
            audio::play(Sound::Disconnect, cx);
        }
    }

    fn move_part(&mut self, id: &Id, side: Side, at: Point, cx: &mut Context<Self>) {
        if self.on_device("Move the part", cx, |d| parts::move_to(d, id, side, at)).is_some() {
            self.side = side;
            audio::play(Sound::Snap, cx);
        }
    }

    /// Moves what is chosen by a step, or a port along its row.
    fn nudge(&mut self, dx: f64, dy: f64, cx: &mut Context<Self>) {
        match self.chosen.clone() {
            Chosen::Part(id) => {
                let Some(device) = self.own(cx) else { return };
                let Some((side, rect)) = self.where_is(device, &id) else { return };
                let mut after = device.clone();
                let mut at = Point { x: rect.x + dx, y: rect.y + dy };
                // Past a neighbour there may be a gap farther on.
                for _ in 0..80 {
                    if parts::move_to(&mut after, &id, side, at).is_ok() {
                        let now = self.where_is(&after, &id).map(|(_, r)| r).unwrap_or(rect);
                        if (now.x - rect.x) * dx + (now.y - rect.y) * dy > 0.05 {
                            return self.move_part(&id, side, at, cx);
                        }
                    }
                    at = Point { x: at.x + dx, y: at.y + dy };
                }
            }
            Chosen::Port(id) => {
                let Some(device) = self.own(cx) else { return };
                let part = device.interface(id.as_str()).and_then(|p| p.part_id.clone());
                let Some(part) = part else { return };
                let at = device.ports_of(&part).position(|p| p.id == id).unwrap_or(0);
                let count = device.ports_of(&part).count();
                let to = if dx + dy > 0. { (at + 1).min(count - 1) } else { at.saturating_sub(1) };
                if to != at {
                    self.on_device("Move the port", cx, |d| parts::move_port(d, &id, &part, to));
                    audio::play(Sound::Snap, cx);
                }
            }
            Chosen::Nothing => {}
        }
    }

    fn where_is(&self, device: &Device, part: &Id) -> Option<(Side, Rect)> {
        [Side::Front, Side::Rear].into_iter().find_map(|side| {
            let set = arrange(device, side);
            let at = set.parts.iter().find(|p| p.part.id == *part)?.rect;
            Some((side, at))
        })
    }

    fn turn_over(&mut self, cx: &mut Context<Self>) {
        let Chosen::Part(id) = self.chosen.clone() else { return };
        let Some((side, rect)) = self.own(cx).and_then(|d| self.where_is(d, &id)) else { return };
        self.move_part(&id, side.opposite(), Point { x: rect.x, y: rect.y }, cx);
    }

    // ---- choosing --------------------------------------------------------

    fn choose(&mut self, what: Chosen, cx: &mut Context<Self>) {
        self.keep_fields(cx);
        self.doubt = None;
        self.refocus = true;
        self.shelf = Shelf::Add;
        self.chosen = what;
        cx.notify();
    }

    /// Chooses a part by its name, or a port. Used by tests and pictures.
    pub fn choose_named(&mut self, name: &str, cx: &mut Context<Self>) {
        self.settle_parts(cx);
        let Some(device) = self.own(cx) else { return };
        let part = device.parts.iter().find(|p| title(p) == name).map(|p| Chosen::Part(p.id.clone()));
        let port = || device.interfaces.iter().find(|p| p.name == name).map(|p| Chosen::Port(p.id.clone()));
        if let Some(what) = part.or_else(port) {
            self.choose(what, cx);
        }
    }

    /// From a port to the part it is in. Used by pictures.
    pub fn up(&mut self, cx: &mut Context<Self>) {
        if let Chosen::Port(id) = &self.chosen
            && let Some(part) = self.own(cx).and_then(|d| d.interface(id.as_str())?.part_id.clone())
        {
            self.choose(Chosen::Part(part), cx);
        }
    }

    /// Puts the keyboard on the drawing. Used by tests.
    pub fn focus_faces(&self, window: &mut Window, cx: &mut App) {
        self.faces.focus(window, cx);
    }

    /// The middle of a part or a port in the window. Used by tests.
    pub fn point_of(&self, name: &str, cx: &App) -> Option<gpui_kit::Point<Pixels>> {
        let device = self.whole(cx)?;
        for side in [Side::Front, Side::Rear] {
            let place = self.places[index(side)].get();
            let on = |r: Rect| {
                let c = r.center();
                place.bounds.origin + point(px((c.x * place.scale) as f32), px((c.y * place.scale) as f32))
            };
            let drawn = face_as_built(&device, side);
            let port = device.interfaces.iter().find(|p| p.name == name);
            if let Some(at) = port.and_then(|p| drawn.ports.iter().find(|d| d.id == p.id)) {
                return Some(on(at.rect));
            }
            if let Some(part) = arrange(&device, side).parts.iter().find(|p| title(p.part) == name) {
                return Some(on(part.rect));
            }
        }
        None
    }

    /// A place on a side of the device, in millimetres, in the window. Used by tests.
    pub fn window_point(&self, side: Side, at: Point) -> gpui_kit::Point<Pixels> {
        let place = self.places[index(side)].get();
        place.bounds.origin + point(px((at.x * place.scale) as f32), px((at.y * place.scale) as f32))
    }

    fn under(&self, at: gpui_kit::Point<Pixels>, cx: &App) -> Option<(Side, Point, Chosen)> {
        let device = self.own(cx)?;
        [Side::Front, Side::Rear].into_iter().find_map(|side| {
            let place = self.places[index(side)].get();
            if !place.bounds.contains(&at) {
                return None;
            }
            let on = place.to_face(at);
            let drawn = face_as_built(device, side);
            let port = drawn.ports.iter().find(|p| p.rect.contains(on)).map(|p| p.id.clone());
            let set = arrange(device, side);
            let part = set.parts.iter().find(|p| p.rect.contains(on)).map(|p| p.part.id.clone());
            // A port of the part that is chosen is taken by itself, and otherwise its part.
            let is_open = match &self.chosen {
                Chosen::Part(id) => part.as_ref() == Some(id),
                Chosen::Port(id) => {
                    device.interface(id.as_str()).and_then(|p| p.part_id.as_ref()) == part.as_ref()
                }
                Chosen::Nothing => false,
            };
            let what = match (port, part) {
                (Some(port), Some(_)) if is_open => Chosen::Port(port),
                (_, Some(part)) => Chosen::Part(part),
                (Some(port), None) => Chosen::Port(port),
                _ => Chosen::Nothing,
            };
            Some((side, on, what))
        })
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.faces.focus(window, cx);
        self.pointer = event.position;
        // Its ports have to be in parts before one of them can be taken.
        if self.under(event.position, cx).is_some() {
            self.settle_parts(cx);
        }
        let Some((side, on, what)) = self.under(event.position, cx) else { return };
        self.side = side;
        let grab = match (&what, self.own(cx)) {
            (Chosen::Part(id), Some(device)) => {
                self.where_is(device, id).map(|(_, r)| Point { x: on.x - r.x, y: on.y - r.y })
            }
            _ => None,
        };
        if what != self.chosen {
            audio::play(Sound::Select, cx);
        }
        self.choose(what.clone(), cx);
        if what != Chosen::Nothing {
            self.drag =
                Some(Drag { what, from: event.position, grab: grab.unwrap_or_default(), moving: false });
        }
    }

    fn drag_on(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        self.pointer = event.position;
        let Some(drag) = &mut self.drag else { return };
        if event.pressed_button.is_none() {
            // It came up where no event reached us.
            self.drag = None;
            return cx.notify();
        }
        let by = event.position - drag.from;
        drag.moving |= f32::from(by.x).hypot(by.y.into()) >= DRAG_THRESHOLD;
        if drag.moving {
            cx.notify();
        }
    }

    /// What the device becomes if what is in the hand is let go now.
    fn landing(&self, cx: &App) -> Option<Result<Device, PartError>> {
        let drag = self.drag.as_ref().filter(|d| d.moving)?;
        let mut device = self.own(cx)?.clone();
        Some(self.land(&mut device, drag)?.map(|()| device))
    }

    fn land(&self, device: &mut Device, drag: &Drag) -> Option<Result<(), PartError>> {
        let side = [Side::Front, Side::Rear].into_iter().find(|side| {
            let place = self.places[index(*side)].get();
            place.bounds.dilate(px(24.)).contains(&self.pointer)
        })?;
        let on = self.places[index(side)].get().to_face(self.pointer);
        Some(match &drag.what {
            Chosen::Part(id) => {
                parts::move_to(device, id, side, Point { x: on.x - drag.grab.x, y: on.y - drag.grab.y })
            }
            Chosen::Port(id) => {
                let set = arrange(device, side);
                let over = set.parts.iter().find(|p| p.rect.contains(on) && !p.part.is_empty());
                match over.map(|p| p.part.id.clone()) {
                    Some(part) => {
                        // Before the port that is nearest, without counting itself.
                        let drawn = face_as_built(device, side);
                        let own: Vec<Id> =
                            device.ports_of(&part).filter(|p| p.id != *id).map(|p| p.id.clone()).collect();
                        let far = |p: &Id| {
                            let at = drawn.ports.iter().find(|d| d.id == *p).map(|d| d.rect.center());
                            at.map_or(f64::MAX, |c| (c.x - on.x).hypot(c.y - on.y))
                        };
                        let near = (0..own.len()).min_by(|a, b| far(&own[*a]).total_cmp(&far(&own[*b])));
                        let before = near.map_or(0, |i| {
                            let right = drawn
                                .ports
                                .iter()
                                .find(|d| d.id == own[i])
                                .is_some_and(|d| on.x > d.rect.center().x + d.rect.width * 0.25);
                            i + usize::from(right)
                        });
                        parts::move_port(device, id, &part, before)
                    }
                    None => {
                        let at = Point { x: on.x - 8., y: on.y - 10. };
                        parts::set_apart(device, id, side, at).map(drop)
                    }
                }
            }
            Chosen::Nothing => return None,
        })
    }

    fn let_go(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        self.pointer = event.position;
        let Some(drag) = self.drag.take() else { return };
        if !drag.moving {
            return cx.notify();
        }
        let mut next = self.own(cx).cloned();
        let done = next.as_mut().and_then(|device| self.land(device, &drag));
        match (done, next) {
            (Some(Ok(())), Some(next)) => {
                let label =
                    if matches!(drag.what, Chosen::Port(_)) { "Move the port" } else { "Move the part" };
                self.change(label, cx, |d| {
                    d.devices.insert(next);
                    Ok::<_, PartError>(())
                });
                audio::play(Sound::Snap, cx);
            }
            (Some(Err(why)), _) => {
                audio::play(Sound::Error, cx);
                self.said = Some((Tone::Warning, why.to_string().into()));
            }
            _ => {}
        }
        cx.notify();
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        self.settle_parts(cx);
        let Some(device) = self.own(cx) else { return };
        let next = match &self.chosen {
            Chosen::Port(id) => {
                let part = device.interface(id.as_str()).and_then(|p| p.part_id.clone());
                let own: Vec<Id> = part
                    .map(|part| device.ports_of(&part).map(|p| p.id.clone()).collect())
                    .unwrap_or_default();
                let at = own.iter().position(|p| p == id).unwrap_or(0);
                let to = at.saturating_add_signed(by).min(own.len().saturating_sub(1));
                own.get(to).cloned().map(Chosen::Port)
            }
            now => {
                // As they stand: the front first, and each side from the left.
                let mut all: Vec<(Side, Id)> = Vec::new();
                for side in [Side::Front, Side::Rear] {
                    let mut set: Vec<(f64, f64, Id)> = arrange(device, side)
                        .parts
                        .iter()
                        .map(|p| (p.rect.x, p.rect.y, p.part.id.clone()))
                        .collect();
                    set.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
                    all.extend(set.into_iter().map(|(.., id)| (side, id)));
                }
                let at = match now {
                    Chosen::Part(id) => all.iter().position(|(_, p)| p == id),
                    _ => None,
                };
                let to = match at {
                    Some(at) => at.saturating_add_signed(by).min(all.len().saturating_sub(1)),
                    None if by < 0 => all.len().saturating_sub(1),
                    None => 0,
                };
                let found = all.get(to).cloned();
                if let Some((side, _)) = &found {
                    self.side = *side;
                }
                found.map(|(_, id)| Chosen::Part(id))
            }
        };
        if let Some(next) = next {
            self.choose(next, cx);
        }
    }

    fn keys(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let held = event.keystroke.modifiers;
        let command = held.secondary(cx);
        // While text is typed its own keys belong to the field.
        let typing = self.entries.iter().any(|e| e.input.read(cx).focus_handle(cx).is_focused(window));
        let key = event.keystroke.key.as_str();
        match key {
            "z" if command && !typing => {
                self.session.update(cx, |s, cx| if held.shift { s.redo(cx) } else { s.undo(cx) });
                audio::play(if held.shift { Sound::Redo } else { Sound::Undo }, cx);
            }
            "y" if command && !typing => {
                self.session.update(cx, |s, cx| s.redo(cx));
                audio::play(Sound::Redo, cx);
            }
            _ if !self.faces.is_focused(window) => return,
            "d" if command => self.duplicate(cx),
            "left" if held.alt => self.nudge(-STEP_MM, 0., cx),
            "right" if held.alt => self.nudge(STEP_MM, 0., cx),
            "up" if held.alt => self.nudge(0., -STEP_MM, cx),
            "down" if held.alt => self.nudge(0., STEP_MM, cx),
            _ if command || held.alt => return,
            "left" | "up" => self.step(-1, cx),
            "right" | "down" => self.step(1, cx),
            "enter" => {
                if let Chosen::Part(id) = &self.chosen
                    && let Some(first) = self.own(cx).and_then(|d| d.ports_of(id).next())
                {
                    let first = first.id.clone();
                    self.choose(Chosen::Port(first), cx);
                }
            }
            "f" => self.turn_over(cx),
            "delete" | "backspace" => self.delete(cx),
            "escape" if self.drag.is_some() => self.drag = None,
            "escape" if self.chosen != Chosen::Nothing => {
                let part = match &self.chosen {
                    Chosen::Port(id) => {
                        self.own(cx).and_then(|d| d.interface(id.as_str())?.part_id.clone()).map(Chosen::Part)
                    }
                    _ => None,
                };
                self.choose(part.unwrap_or_default(), cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    // ---- fields ----------------------------------------------------------

    fn stored(&self, field: Field, cx: &App) -> String {
        let Some(device) = self.own(cx) else { return String::new() };
        let text = |t: &Option<String>| t.clone().unwrap_or_default();
        match &self.fields_for {
            Chosen::Nothing => String::new(),
            Chosen::Part(id) => {
                let Some(part) = device.part(id.as_str()) else { return String::new() };
                let ports: Vec<&Interface> = device.ports_of(id).collect();
                // One value for all, or nothing where they differ.
                let same = |read: fn(&Interface) -> &Option<String>| {
                    let first = ports.first().map(|p| text(read(p))).unwrap_or_default();
                    if ports.iter().all(|p| text(read(p)) == first) { first } else { String::new() }
                };
                match field {
                    Field::Name => text(&part.name),
                    Field::Count => ports.len().to_string(),
                    Field::Pattern => part
                        .pattern
                        .clone()
                        .or_else(|| ports.first().filter(|_| ports.len() == 1).map(|p| p.name.clone()))
                        .unwrap_or_default(),
                    Field::First => {
                        let first = ports.first().map_or("", |p| p.name.as_str());
                        let digits = first.chars().rev().take_while(char::is_ascii_digit).count();
                        first[first.len() - digits..].to_owned()
                    }
                    Field::Speed => same(|p| &p.speed),
                    Field::Connector => same(|p| &p.kind),
                    Field::Watts => part.watts.map(|w| w.to_string()).unwrap_or_default(),
                    Field::Layout => String::new(),
                }
            }
            Chosen::Port(id) => {
                let Some(port) = device.interface(id.as_str()) else { return String::new() };
                match field {
                    Field::Name => port.name.clone(),
                    Field::Speed => text(&port.speed),
                    Field::Connector => text(&port.kind),
                    _ => String::new(),
                }
            }
        }
    }

    fn sync_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted: &[Field] = match &self.chosen {
            Chosen::Nothing => &[Field::Layout],
            Chosen::Part(id) => {
                let part = self.own(cx).and_then(|d| Some((d.part(id.as_str())?, d.ports_of(id).count())));
                match part {
                    Some((part, _)) if part.is_empty() => &[Field::Name],
                    Some((part, _)) if part.kind == PartKind::Supply => {
                        &[Field::Name, Field::Watts, Field::Connector]
                    }
                    Some((part, 0)) if part.kind == PartKind::Fans => &[Field::Name],
                    _ => &[
                        Field::Name,
                        Field::Count,
                        Field::Pattern,
                        Field::First,
                        Field::Speed,
                        Field::Connector,
                    ],
                }
            }
            Chosen::Port(_) => &[Field::Name, Field::Speed, Field::Connector],
        };
        let same =
            self.fields_for == self.chosen && self.entries.iter().map(|e| e.field).eq(wanted.iter().copied());
        if !same {
            self.fields_for = self.chosen.clone();
            self.entries = wanted
                .iter()
                .map(|&field| {
                    let known = self.stored(field, cx);
                    let hint = match field {
                        Field::Name => "Optional",
                        Field::Pattern => "Gi1/0/{n}",
                        Field::First => "1",
                        Field::Speed => "10G",
                        Field::Connector => "RJ45, SFP+, LC",
                        Field::Watts => "750",
                        Field::Layout => "Such as Our web server",
                        Field::Count => "24",
                    };
                    let value = known.clone();
                    let input = cx.new(|cx| {
                        let input = InputState::new(window, cx).placeholder(hint).default_value(value);
                        if field == Field::Layout { name_field(input) } else { input }
                    });
                    let events = cx.subscribe(&input, move |this, _, event: &InputEvent, cx| {
                        if field != Field::Layout
                            && matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. })
                        {
                            this.keep_fields(cx);
                        }
                        cx.notify();
                    });
                    let shown = Held::in_field(&input, cx);
                    Entry { field, input, known, shown, _events: events }
                })
                .collect();
            return;
        }
        for i in 0..self.entries.len() {
            let now = self.stored(self.entries[i].field, cx);
            let entry = &mut self.entries[i];
            if entry.known != now {
                entry.known = now.clone();
                entry.input.update(cx, |input, cx| input.set_value(now, window, cx));
                entry.shown = Held::in_field(&entry.input, cx);
            }
        }
    }

    /// Types into a field on show, as a person would, and leaves it. Used by tests.
    pub fn type_into(&mut self, label: &str, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_fields(window, cx);
        let text = text.to_owned();
        if let Some(entry) = self.entries.iter().find(|e| label_of(e.field) == label) {
            entry.input.update(cx, |input, cx| input.set_value(text, window, cx));
        }
        self.keep_fields(cx);
    }

    /// Stores what has been typed since the fields were filled in.
    fn keep_fields(&mut self, cx: &mut Context<Self>) {
        let typed: Vec<(usize, Field, String)> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.field != Field::Layout)
            .filter_map(|(i, e)| Some((i, e.field, e.shown.typed(&e.input, cx)?.trim().to_owned())))
            .filter(|(i, _, value)| *value != self.entries[*i].known.trim())
            .collect();
        if typed.is_empty() {
            return;
        }
        for (i, _, value) in &typed {
            let entry = &mut self.entries[*i];
            entry.known.clone_from(value);
            entry.shown = Held::in_field(&entry.input, cx);
        }
        let target = self.fields_for.clone();
        for (field, value) in typed.into_iter().map(|(_, f, v)| (f, v)) {
            self.store(&target, field, &value, cx);
        }
        // What could not be kept shows as it was.
        for i in 0..self.entries.len() {
            if self.entries[i].known.trim() != self.stored(self.entries[i].field, cx).trim() {
                self.entries[i].known = "\u{0}".into();
            }
        }
    }

    fn store(&mut self, target: &Chosen, field: Field, value: &str, cx: &mut Context<Self>) {
        let some = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        match target {
            Chosen::Nothing => {}
            Chosen::Part(id) => {
                let id = id.clone();
                match field {
                    Field::Name => {
                        self.on_device("Name the part", cx, |d| {
                            let part = d.parts.iter_mut().find(|p| p.id == id).ok_or(PartError::Gone)?;
                            part.name = some(value);
                            Ok(())
                        });
                    }
                    Field::Count => match value.parse::<usize>() {
                        Ok(count) if count > 0 => self.set_count(&id, count, cx),
                        _ => self.warn(
                            "Type how many ports there are, from 1. To have none, delete the part.",
                            cx,
                        ),
                    },
                    Field::Pattern | Field::First => {
                        let first = match field {
                            Field::First => value.parse::<usize>().ok(),
                            _ => self.stored(Field::First, cx).parse().ok(),
                        };
                        let pattern = match field {
                            Field::Pattern => value.to_owned(),
                            _ => self.stored(Field::Pattern, cx),
                        };
                        if field == Field::First && first.is_none() {
                            return self.warn("Type a number to count from, such as 1.", cx);
                        }
                        if pattern.is_empty() {
                            return self.warn("Type a name for the ports, such as Gi1/0/{n}.", cx);
                        }
                        self.on_device("Name the ports", cx, |d| {
                            parts::renumber(d, &id, &pattern, first.unwrap_or(1));
                            Ok(())
                        });
                    }
                    Field::Speed => {
                        self.on_device("Speed of the ports", cx, |d| {
                            parts::change(d, &id, None, Some(value), None)
                        });
                    }
                    Field::Connector => self.set_connector(value, cx),
                    Field::Watts => match value
                        .is_empty()
                        .then_some(None)
                        .or(value.parse::<f64>().ok().map(Some))
                    {
                        Some(watts) if watts.is_none_or(|w| w.is_finite() && (0. ..=1e6).contains(&w)) => {
                            self.on_device("Watts of the supply", cx, |d| {
                                let part = d.parts.iter_mut().find(|p| p.id == id).ok_or(PartError::Gone)?;
                                part.watts = watts.filter(|w| *w > 0.);
                                Ok(())
                            });
                        }
                        _ => self.warn("Type the watts as a number, such as 750.", cx),
                    },
                    Field::Layout => {}
                }
            }
            Chosen::Port(id) => {
                let id = id.clone();
                if field == Field::Connector {
                    return self.set_connector(value, cx);
                }
                if field == Field::Name && value.is_empty() {
                    return self.warn("A port needs a name.", cx);
                }
                self.on_device("Edit the port", cx, |d| {
                    let port = d.interfaces.iter_mut().find(|p| p.id == id).ok_or(PartError::Gone)?;
                    match field {
                        Field::Name => port.name = value.to_owned(),
                        _ => port.speed = some(value),
                    }
                    Ok(())
                });
            }
        }
    }

    fn warn(&mut self, words: &'static str, cx: &mut Context<Self>) {
        audio::play(Sound::Error, cx);
        self.said = Some((Tone::Warning, words.into()));
        cx.notify();
    }

    fn set_count(&mut self, id: &Id, count: usize, cx: &mut Context<Self>) {
        let now = self.ports_in(id, cx).len();
        if count < now {
            return self.doubtful(Doubt::Count(id.clone(), count), cx);
        }
        let id = id.clone();
        self.on_device("Number of ports", cx, |d| parts::set_count(d, &id, count).map(drop));
    }

    fn set_connector(&mut self, value: &str, cx: &mut Context<Self>) {
        match self.chosen.clone() {
            Chosen::Part(id) => {
                self.on_device("Connector", cx, |d| parts::change(d, &id, Some(value), None, None));
            }
            Chosen::Port(id) => {
                self.on_device("Connector", cx, |d| {
                    let port = d.interfaces.iter_mut().find(|p| p.id == id).ok_or(PartError::Gone)?;
                    port.kind = (!value.is_empty()).then(|| value.to_owned());
                    port.module = None;
                    Ok(())
                });
            }
            Chosen::Nothing => {}
        }
    }

    // ---- layouts ---------------------------------------------------------

    fn layout_of(&self, source: &Source, cx: &App) -> Option<PortLayout> {
        match source {
            Source::Ready(key) => READY.iter().find(|r| r.key == *key).map(|r| r.layout().clone()),
            Source::Own(id) => self.session.read(cx).document().port_layouts.get(id.as_str()).cloned(),
            Source::This => self.whole(cx).map(|d| PortLayout::of(&d, "")),
        }
    }

    fn give(&mut self, source: &Source, to: &[Id], cx: &mut Context<Self>) {
        let Some(layout) = self.layout_of(source, cx) else { return };
        let done =
            self.change("Give ports and parts", cx, |d| Ok::<Given, PartError>(parts::give(d, to, &layout)));
        let Some(given) = done else { return };
        audio::play(Sound::Success, cx);
        self.choose(Chosen::Nothing, cx);
        let devices = match given.devices {
            1 if to == [self.device.clone()] => "It has the new ports and parts.".to_owned(),
            1 => "1 device has the new ports and parts.".to_owned(),
            n => format!("{n} devices have the new ports and parts."),
        };
        let kept = match given.kept {
            0 => String::new(),
            1 => " 1 port with a cable or a link stays as well, so nothing is unplugged.".into(),
            n => format!(" {n} ports with cables or links stay as well, so nothing is unplugged."),
        };
        self.said = Some((Tone::Good, format!("{devices}{kept}").into()));
        cx.notify();
    }

    /// Uses a ready-made layout for this device. Used by the list, tests and pictures.
    pub fn use_ready(&mut self, key: &'static str, cx: &mut Context<Self>) {
        let own = self.device.clone();
        self.give(&Source::Ready(key), &[own], cx);
    }

    fn save_layout(&mut self, cx: &mut Context<Self>) {
        let name = self.entries.iter().find(|e| e.field == Field::Layout);
        let name = name.map(|e| e.input.read(cx).value().trim().to_owned()).unwrap_or_default();
        if name.is_empty() {
            return self.warn("Give the template a name first.", cx);
        }
        let Some(mut layout) = self.layout_of(&Source::This, cx) else { return };
        layout.name = name;
        // Its ports are their own things in the template, apart from those of this device.
        let ids: std::collections::HashMap<Id, Id> =
            layout.interfaces.iter().map(|p| (p.id.clone(), Id::new())).collect();
        for port in &mut layout.interfaces {
            port.through_to = port.through_to.take().and_then(|to| ids.get(&to).cloned());
            port.id = ids.get(&port.id).cloned().unwrap_or_default();
        }
        let saved = self.change("Save a template", cx, |d| {
            // The same name again is the same template, brought up to date.
            let same = d.port_layouts.iter().find(|l| l.name.eq_ignore_ascii_case(&layout.name));
            let id = same.map(|l| l.id.clone()).unwrap_or(layout.id.clone());
            d.port_layouts.insert(PortLayout { id, ..layout });
            Ok::<_, PartError>(())
        });
        if saved.is_some() {
            audio::play(Sound::Success, cx);
            self.said = Some((Tone::Good, "Saved. You find it under Your templates, in this design.".into()));
        }
    }

    /// Types a name and saves the template. Used by tests.
    pub fn save_as(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.choose(Chosen::Nothing, cx);
        self.sync_fields(window, cx);
        let name = name.to_owned();
        if let Some(entry) = self.entries.iter().find(|e| e.field == Field::Layout) {
            entry.input.update(cx, |input, cx| input.set_value(name, window, cx));
        }
        self.save_layout(cx);
    }

    /// Opens the list of devices to give this device's ports and parts to. Used by tests too.
    pub fn give_to_others(&mut self, cx: &mut Context<Self>) {
        let name = self.own(cx).map(|d| display_name(d).to_owned()).unwrap_or_default();
        self.open_giving(format!("the ports and parts of {name}").into(), Source::This, cx);
    }

    fn open_giving(&mut self, name: SharedString, what: Source, cx: &mut Context<Self>) {
        self.choose(Chosen::Nothing, cx);
        self.shelf = Shelf::Give(Giving { name, what, to: HashSet::new() });
        cx.notify();
    }

    /// The others that a layout can go to: those of the same type first.
    fn others(&self, cx: &App) -> Vec<(Id, SharedString, bool)> {
        let document = self.session.read(cx).document();
        let Some(own) = document.devices.get(self.device.as_str()) else { return Vec::new() };
        let mut all: Vec<(Id, SharedString, bool)> = document
            .devices
            .iter()
            .filter(|d| d.id != own.id)
            .map(|d| (d.id.clone(), display_name(d).to_owned().into(), d.device_type == own.device_type))
            .collect();
        all.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
        all
    }

    // ---- drawing ---------------------------------------------------------

    fn render_face(&self, side: Side, device: &Device, wide: f32, most: f32, cx: &mut Context<Self>) -> Div {
        let drawn = face_as_built(device, side);
        let (width, height) = (drawn.width, drawn.height);
        let scale = (f64::from(wide) / width).min(f64::from(most) / height).min(3.2);
        let set = arrange(device, side);
        let chosen_part = match &self.chosen {
            Chosen::Part(id) => Some(id.clone()),
            Chosen::Port(id) => device.interface(id.as_str()).and_then(|p| p.part_id.clone()),
            Chosen::Nothing => None,
        };
        let part = chosen_part.and_then(|id| set.parts.iter().find(|p| p.part.id == id)).map(|p| p.rect);
        let port = match &self.chosen {
            Chosen::Port(id) => drawn.ports.iter().find(|p| p.id == *id).map(|p| p.rect),
            _ => None,
        };
        let cabled: HashSet<Id> = {
            let document = self.session.read(cx).document();
            let here = |end: &PortRef| (end.device_id == self.device).then(|| end.iface_id.clone());
            document.rack_cables.iter().flat_map(|c| [here(&c.a_end), here(&c.b_end)]).flatten().collect()
        };
        let plan = Rc::new(Plan::from(drawn));
        let places = self.places.clone();
        let refused = self.landing(cx).is_some_and(|l| l.is_err());
        let area = ground(device, side);
        let name = if side == Side::Front { "Front" } else { "Back" };
        let words = match self.chosen_words(device) {
            Some(words) => format!("{name}. {words}"),
            None => format!("{name} of the device, {} parts", set.parts.len()),
        };
        let here = self.side == side;
        let muted = cx.theme().muted_foreground;
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(eyebrow(name, cx))
                    .when(here && self.chosen == Chosen::Nothing, |el| {
                        el.child(div().text_xs().text_color(muted).child("New parts go here"))
                    }),
            )
            .child(
                div()
                    .id(if side == Side::Front { "parts-front" } else { "parts-rear" })
                    .debug_selector(move || format!("parts-{side}"))
                    .role(Role::Group)
                    .aria_label(words)
                    .w(px((width * scale) as f32))
                    .h(px((height * scale) as f32))
                    .cursor(if self.drag.as_ref().is_some_and(|d| d.moving) {
                        CursorStyle::ClosedHand
                    } else {
                        CursorStyle::PointingHand
                    })
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
                    .child(
                        canvas(
                            move |bounds, _, _| {
                                places[index(side)].set(Place { bounds, scale });
                            },
                            move |bounds, (), window, cx| {
                                let view = Viewport { offset: Point::default(), scale };
                                let marks =
                                    paint::Bench { ground: area, part, port, refused, cabled: &cabled };
                                paint::bench(&plan, view, &marks, bounds, window, cx);
                            },
                        )
                        .size_full(),
                    ),
            )
    }

    /// What a screen reader says of what is chosen.
    fn chosen_words(&self, device: &Device) -> Option<String> {
        match &self.chosen {
            Chosen::Nothing => None,
            Chosen::Part(id) => {
                let part = device.part(id.as_str())?;
                let ports = device.ports_of(id).count();
                let what = match (part.is_empty(), &part.kind, ports) {
                    (true, ..) => "empty".to_owned(),
                    (_, PartKind::Supply, _) => "a power supply".to_owned(),
                    (_, _, 1) => "1 port".to_owned(),
                    _ => format!("{ports} ports"),
                };
                Some(format!("{} selected, {what}", title(part)))
            }
            Chosen::Port(id) => {
                let port = device.interface(id.as_str())?;
                Some(format!("Port {} selected", port.name))
            }
        }
    }

    fn input(&self, field: Field, cx: &App) -> Option<Div> {
        let entry = self.entries.iter().find(|e| e.field == field)?;
        let label = label_of(field);
        Some(
            div()
                .debug_selector(move || format!("field-{label}"))
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(eyebrow(label, cx))
                .child(Input::new(&entry.input).small().aria_label(label)),
        )
    }

    fn pair(&self, a: Option<Div>, b: Option<Div>) -> Div {
        div().flex().gap_2().children(a).children(b)
    }

    /// The connectors to choose from, beside the field where others can be typed.
    fn connectors(&self, cx: &mut Context<Self>) -> Div {
        let this = cx.entity().downgrade();
        let input = self.input(Field::Connector, cx);
        div().flex().items_end().gap_1().children(input).child(
            Button::new("parts-connector")
                .debug_selector(|| "parts-connector".into())
                .outline()
                .small()
                .dropdown_caret(true)
                .accessibility_label("Choose a connector")
                .tooltip("Choose a connector")
                .dropdown_menu(move |menu, _, _| {
                    CONNECTORS.iter().fold(menu.scrollable(true).max_h(px(360.)), |menu, (group, words)| {
                        words.iter().fold(menu.label(*group), |menu, &word| {
                            let this = this.clone();
                            menu.item(PopupMenuItem::new(word).on_click(move |_, _, cx| {
                                let _ = this.update(cx, |this, cx| this.set_connector(word, cx));
                            }))
                        })
                    })
                }),
        )
    }

    fn render_part(&self, device: &Device, part: &DevicePart, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let ports = device.ports_of(&part.id).count();
        let id = part.id.clone();
        let side = Side::of(part.side.as_ref());
        let this = cx.entity().downgrade();
        let turn = segments(
            "parts-side",
            "Side",
            &[(Side::Front, "Front"), (Side::Rear, "Back")],
            Some(side),
            cx,
            move |to, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    if to != side {
                        this.turn_over(cx);
                    }
                });
            },
        );
        let label = |text: &'static str, cx: &App| div().flex().flex_col().gap_1().child(eyebrow(text, cx));
        let mut out = div().flex().flex_col().gap_3().children(self.input(Field::Name, cx));
        if part.kind == PartKind::Supply && !part.is_empty() {
            let supplies = parts::supplies_of(device);
            let feeds = planned_feeds(device, &leads(self.session.read(cx).document()));
            let feed = supplies.iter().position(|s| s.part.id == part.id).map(|i| feeds[i]);
            let this = cx.entity().downgrade();
            let own = id.clone();
            let now = match &part.feed {
                Some(PowerFeed::A) => 1u8,
                Some(PowerFeed::B) => 2,
                _ => 0,
            };
            let feeds = segments(
                "parts-feed",
                "Feed",
                &[(0u8, "Auto"), (1, "A"), (2, "B")],
                Some(now),
                cx,
                move |choice, _, cx| {
                    let feed = match choice {
                        1 => Some(PowerFeed::A),
                        2 => Some(PowerFeed::B),
                        _ => None,
                    };
                    let _ = this.update(cx, |this, cx| {
                        this.on_device("Feed of the supply", cx, |d| {
                            let part = d.parts.iter_mut().find(|p| p.id == own).ok_or(PartError::Gone)?;
                            part.feed = feed;
                            Ok(())
                        });
                        audio::play(Sound::Toggle, cx);
                    });
                },
            );
            let own = id.clone();
            out = out
                .child(self.connectors(cx))
                .children(self.input(Field::Watts, cx))
                .child(label("Feed", cx).child(feeds).when(part.feed.is_none(), |el| {
                    let words = feed.map_or(String::new(), |f| {
                        format!("On feed {f} now. A cord you draw to a power strip decides.")
                    });
                    el.child(div().text_xs().text_color(muted).child(words))
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(div().text_sm().child("Hot-swap"))
                        .child(
                            div().debug_selector(|| "parts-hot".into()).child(
                                Switch::new("parts-hot")
                                    .checked(part.hot_swap == Some(true))
                                    .accessibility_label("Hot-swap: it can be changed while the device runs")
                                    .on_change(cx.listener(move |this, on: &bool, _, cx| {
                                        let on = *on;
                                        this.on_device("Hot-swap", cx, |d| {
                                            let mut next = d.clone();
                                            if let Some(part) = next.parts.iter_mut().find(|p| p.id == own) {
                                                part.hot_swap = on.then_some(true);
                                            }
                                            parts::change(&mut next, &own, None, None, None)?;
                                            *d = next;
                                            Ok(())
                                        });
                                    })),
                            ),
                        ),
                );
        } else if ports > 0 && !part.is_empty() {
            let rows = part.rows;
            let this = cx.entity().downgrade();
            let own = id.clone();
            let choose = move |rows: u8, _: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| {
                    let rows = (rows > 0).then_some(rows);
                    this.on_device("Rows of ports", cx, |d| parts::change(d, &own, None, None, Some(rows)));
                });
            };
            out = out
                .child(self.connectors(cx))
                .child(self.pair(self.input(Field::Count, cx), self.input(Field::Speed, cx)))
                .child(self.pair(
                    self.input(Field::Pattern, cx),
                    self.input(Field::First, cx).map(|el| el.max_w(px(76.))),
                ))
                .child(div().text_xs().text_color(muted).child("{n} in the name stands for the number."))
                .child(label("Rows", cx).child(segments(
                    "parts-rows",
                    "Rows",
                    &[(0u8, "Auto"), (1, "1"), (2, "2"), (3, "3"), (4, "4")],
                    Some(rows.unwrap_or(0)),
                    cx,
                    choose,
                )));
        }
        let (dup, out_of, gone) = (id.clone(), id.clone(), id);
        let _ = (&dup, &gone);
        let has_bay = parts::has_bay(&part.kind) && !part.is_empty();
        out.child(label("Side", cx).child(turn))
            .when(part.is_empty(), |el| {
                el.child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child("This place is empty. Add a part of its kind, and it goes in here."),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("parts-duplicate")
                            .debug_selector(|| "parts-duplicate".into())
                            .outline()
                            .small()
                            .label("Duplicate")
                            .on_click(cx.listener(|this, _, _, cx| this.duplicate(cx))),
                    )
                    .when(has_bay, |el| {
                        el.child(
                            Button::new("parts-take-out")
                                .debug_selector(|| "parts-take-out".into())
                                .outline()
                                .small()
                                .label("Take out")
                                .tooltip("Leaves an empty place with a blank over it")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.doubtful(Doubt::TakeOut(out_of.clone()), cx);
                                })),
                        )
                    })
                    .child(
                        Button::new("parts-delete")
                            .debug_selector(|| "parts-delete".into())
                            .outline()
                            .small()
                            .label("Delete")
                            .on_click(cx.listener(|this, _, _, cx| this.delete(cx))),
                    ),
            )
    }

    fn render_port(&self, device: &Device, port: &Interface, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let at = PortRef { device_id: device.id.clone(), iface_id: port.id.clone() };
        let modules = modules_for(device, port);
        let now = port.module.clone();
        let module = (!modules.is_empty() || now.is_some()).then(|| {
            let shown = match &now {
                None => "Empty".to_owned(),
                Some(key) => nexmap_engine::fit::Module::find(key).map_or(key.clone(), |m| m.name.to_owned()),
            };
            let this = cx.entity().downgrade();
            div().flex().flex_col().gap_1().child(eyebrow("Module in it", cx)).child(
                Button::new("parts-module")
                    .debug_selector(|| "parts-module".into())
                    .outline()
                    .small()
                    .w_full()
                    .label(shown)
                    .dropdown_caret(true)
                    .accessibility_label("Module in the port")
                    .dropdown_menu(move |menu, _, _| {
                        let item = |name: &'static str, key: Option<&'static str>| {
                            let (this, at) = (this.clone(), at.clone());
                            PopupMenuItem::new(name).checked(now.as_deref() == key).on_click(
                                move |_, _, cx| {
                                    let at = at.clone();
                                    let _ = this.update(cx, |this, cx| this.put_module(&at, key, cx));
                                },
                            )
                        };
                        let menu =
                            menu.scrollable(true).max_h(px(360.)).item(item("Empty", None)).separator();
                        modules.iter().fold(menu, |menu, (key, name)| menu.item(item(name, Some(key))))
                    }),
            )
        });
        let part = port.part_id.as_ref().and_then(|id| device.part(id.as_str()));
        div()
            .flex()
            .flex_col()
            .gap_3()
            .children(part.map(|p| div().text_xs().text_color(muted).child(format!("In {}", title(p)))))
            .children(self.input(Field::Name, cx))
            .child(self.connectors(cx))
            .children(self.input(Field::Speed, cx))
            .children(module)
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child("Drag it along its row, onto another part, or to an empty spot to stand alone."),
            )
            .child(
                div().flex().gap_2().child(
                    Button::new("parts-delete")
                        .debug_selector(|| "parts-delete".into())
                        .outline()
                        .small()
                        .label("Delete")
                        .on_click(cx.listener(|this, _, _, cx| this.delete(cx))),
                ),
            )
    }

    fn put_module(&mut self, at: &PortRef, module: Option<&'static str>, cx: &mut Context<Self>) {
        let mut unhappy = false;
        self.change("Module", cx, |d| {
            unhappy = set_module(d, at, module);
            Ok::<_, PartError>(())
        });
        audio::play(Sound::Snap, cx);
        if unhappy {
            let words = "The cable in this port now needs something else in between. The checks say what.";
            self.said = Some((Tone::Warning, words.into()));
        }
    }

    /// Ready-made layouts, own templates and the parts, for a device with nothing chosen.
    fn render_shelf(&self, device: &Device, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let supplies = parts::supplies_of(device);
        let this = cx.entity().downgrade();
        let redundancy = (supplies.len() > 1).then(|| {
            let now = match &device.redundancy {
                Some(Redundancy::None) => 1u8,
                Some(Redundancy::OneSpare) => 2,
                Some(Redundancy::Double) => 3,
                _ => 0,
            };
            let this = this.clone();
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(eyebrow("Spare supplies", cx))
                .child(segments(
                    "parts-spare",
                    "Spare supplies",
                    &[(0u8, "Auto"), (1, "None"), (2, "N+1"), (3, "N+N")],
                    Some(now),
                    cx,
                    move |choice, _, cx| {
                        let spare = match choice {
                            1 => Some(Redundancy::None),
                            2 => Some(Redundancy::OneSpare),
                            3 => Some(Redundancy::Double),
                            _ => None,
                        };
                        let _ = this.update(cx, |this, cx| {
                            this.on_device("Spare supplies", cx, |d| {
                                d.redundancy = spare;
                                Ok(())
                            });
                            audio::play(Sound::Toggle, cx);
                        });
                    },
                ))
                .child(div().text_xs().text_color(muted).child(parts::redundancy_words(device)))
        });
        let line = |id: ElementId, name: SharedString, about: SharedString, cx: &App| {
            super::bits::row(id, name.clone(), false, cx)
                .child(div().flex_1().min_w_0().text_sm().child(name).map(|el| {
                    // Layouts can differ only at the end, so theirs goes on to a new line.
                    if about.is_empty() { el.truncate() } else { el.line_clamp(3) }
                }))
                .child(div().flex_none().font_family(MONO).text_size(px(10.5)).text_color(muted).child(about))
        };
        let own: Vec<(Id, SharedString, usize)> = self
            .session
            .read(cx)
            .document()
            .port_layouts
            .iter()
            .map(|l| (l.id.clone(), l.name.clone().into(), parts::port_count(&l.parts, &l.interfaces)))
            .collect();
        let ready: Vec<&'static Ready> = for_device(device);
        let this = this.clone();
        let tabs = segments(
            "parts-offer",
            "What to put on it",
            &[(Offer::Parts, "Parts"), (Offer::Layouts, "Ready-made"), (Offer::Templates, "Templates")],
            Some(self.offer),
            cx,
            move |offer, _, cx| {
                let _ = this.update(cx, |this, cx| this.show_offer(offer, cx));
            },
        );
        let out = div().flex().flex_col().gap_4().child(tabs);
        match self.offer {
            Offer::Parts => out
            .child(
                crate::tour::marked(
                    "parts-group",
                    Button::new("parts-group")
                        .primary()
                        .small()
                        .label("Add a block of ports")
                        .on_click(cx.listener(|this, _, _, cx| this.add_group(cx))),
                ),
            )
            .children(redundancy)
            .child(div().relative().flex().flex_col().child(crate::tour::mark("parts-list")).child(eyebrow("Add a part", cx)).children(PARTS.iter().filter(|p| p.suits(device)).map(
                |part| {
                    line(key("parts-add", part.key), part.label.into(), "".into(), cx)
                        .relative()
                        .child(crate::tour::mark(format!("parts-add-{}", part.key)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.add_part(part, cx);
                        }))
                },
            ))),
            Offer::Layouts => out
                .child(div().text_xs().text_color(muted).child(
                    "A layout takes the place of the ports and parts that are there. Nothing with a cable is unplugged.",
                ))
            .child(div().flex().flex_col().child(eyebrow("Ready-made layouts", cx)).children(
                ready.into_iter().map(|ready| {
                    let layout = ready.layout();
                    let count = parts::port_count(&layout.parts, &layout.interfaces);
                    let kind = ready.model.map_or("", |_| "model · ");
                    line(
                        key("parts-ready", ready.key),
                        ready.label.into(),
                        format!("{kind}{count}p").into(),
                        cx,
                    )
                    .aria_label(format!("{}, {count} ports", ready.label))
                    .relative()
                    .child(crate::tour::mark(format!("parts-ready-{}", ready.key)))
                    .on_click(cx.listener(move |this, _, _, cx| this.use_ready(ready.key, cx)))
                }),
            )),
            Offer::Templates => out
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(eyebrow("Your templates", cx))
                    .children(own.into_iter().map(|(id, name, count)| {
                        let (use_it, give, gone) = (id.clone(), id.clone(), id.clone());
                        let giving = name.clone();
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                line(
                                    key("parts-own", id.as_str()),
                                    name.clone(),
                                    format!("{count} ports").into(),
                                    cx,
                                )
                                .flex_1()
                                .min_w_0()
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        let own = this.device.clone();
                                        this.give(&Source::Own(use_it.clone()), &[own], cx);
                                    },
                                )),
                            )
                            .child(
                                tool(
                                    key("parts-own-give", id.as_str()),
                                    Icon::Duplicate,
                                    "Give it to other devices",
                                    false,
                                )
                                .xsmall()
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.open_giving(giving.clone(), Source::Own(give.clone()), cx);
                                    },
                                )),
                            )
                            .child(
                                tool(
                                    key("parts-own-delete", id.as_str()),
                                    Icon::Trash,
                                    "Delete the template",
                                    false,
                                )
                                .xsmall()
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.change("Delete the template", cx, |d| {
                                            d.port_layouts.remove(gone.as_str());
                                            Ok::<_, PartError>(())
                                        });
                                    },
                                )),
                            )
                    }))
                    .child(
                        div().flex().items_end().gap_1().children(self.input(Field::Layout, cx)).child(
                            Button::new("parts-save")
                                .debug_selector(|| "parts-save".into())
                                .outline()
                                .small()
                                .label("Save")
                                .on_click(cx.listener(|this, _, _, cx| this.save_layout(cx))),
                        ),
                    )
                    .child(
                        Button::new("parts-give")
                            .debug_selector(|| "parts-give".into())
                            .outline()
                            .small()
                            .label("Give these ports and parts to others")
                            .on_click(cx.listener(|this, _, _, cx| this.give_to_others(cx))),
                    ),
            )
        }
    }

    /// Turns to the parts, the layouts or the templates.
    pub fn show_offer(&mut self, offer: Offer, cx: &mut Context<Self>) {
        self.offer = offer;
        cx.notify();
    }

    fn render_giving(&self, giving: &Giving, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let others = self.others(cx);
        let same: Vec<Id> = others.iter().filter(|(.., same)| *same).map(|(id, ..)| id.clone()).collect();
        let count = giving.to.len();
        let rows = others.iter().take(400).map(|(id, name, _)| {
            let own = id.clone();
            Checkbox::new(key("parts-to", id.as_str()))
                .debug_selector({
                    let name = name.clone();
                    move || format!("parts-to-{name}")
                })
                .checked(giving.to.contains(id))
                .label(name.clone())
                .on_change(cx.listener(move |this, on: &bool, _, cx| {
                    if let Shelf::Give(giving) = &mut this.shelf {
                        if *on {
                            giving.to.insert(own.clone());
                        } else {
                            giving.to.remove(&own);
                        }
                        cx.notify();
                    }
                }))
        });
        let what = giving.what.clone();
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_sm().child(format!("Give {} to:", giving.name)))
            .child(
                div().text_xs().text_color(muted).child(
                    "Ports with the same name stay the same, with their cables and addresses. A port with a cable is never taken away.",
                ),
            )
            .when(!same.is_empty(), |el| {
                let all = same.clone();
                el.child(
                    Button::new("parts-to-same")
                        .debug_selector(|| "parts-to-same".into())
                        .outline()
                        .xsmall()
                        .label(format!("All {} of this type", same.len()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Shelf::Give(giving) = &mut this.shelf {
                                giving.to = all.iter().cloned().collect();
                                cx.notify();
                            }
                        })),
                )
            })
            .when(others.is_empty(), |el| {
                el.child(div().text_sm().text_color(muted).child("There are no other devices yet."))
            })
            .child(div().flex().flex_col().gap_1p5().children(rows))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("parts-give-back").outline().small().label("Back").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.shelf = Shelf::Add;
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        Button::new("parts-give-go")
                            .debug_selector(|| "parts-give-go".into())
                            .primary()
                            .small()
                            .disabled(count == 0)
                            .label(match count {
                                0 => "Give".into(),
                                1 => "Give to 1 device".into(),
                                n => format!("Give to {n} devices"),
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let Shelf::Give(giving) = &this.shelf else { return };
                                let to: Vec<Id> = giving.to.iter().cloned().collect();
                                this.give(&what, &to, cx);
                            })),
                    ),
            )
    }

    /// The question before cables go.
    fn render_doubt(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (what, cables) = self.doubt.clone()?;
        let (it, go) = if cables == 1 {
            ("1 cable is plugged in here and goes too.", "Go on without it")
        } else {
            ("", "Go on without them")
        };
        let words = if cables == 1 {
            it.to_owned()
        } else {
            format!("{cables} cables are plugged in here and go too.")
        };
        Some(
            div()
                .debug_selector(|| "parts-doubt".into())
                .flex()
                .flex_col()
                .gap_2()
                .p_2p5()
                .rounded(px(5.))
                .border_1()
                .border_color(Tone::Warning.colour(cx))
                .child(div().text_sm().child(words))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            Button::new("parts-doubt-no")
                                .debug_selector(|| "parts-doubt-no".into())
                                .outline()
                                .small()
                                .label("Keep it")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.doubt = None;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("parts-doubt-yes")
                                .debug_selector(|| "parts-doubt-yes".into())
                                .primary()
                                .small()
                                .label(go)
                                .on_click(cx.listener(move |this, _, _, cx| this.doubtful(what.clone(), cx))),
                        ),
                ),
        )
    }
}

fn label_of(field: Field) -> &'static str {
    match field {
        Field::Name => "Name",
        Field::Count => "How many",
        Field::Pattern => "Port names",
        Field::First => "From",
        Field::Speed => "Speed",
        Field::Connector => "Connector",
        Field::Watts => "Watts",
        Field::Layout => "Save as a template",
    }
}

impl Render for PartsEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_fields(window, cx);
        if std::mem::take(&mut self.refocus) {
            self.faces.focus(window, cx);
        }
        let space = overlay::space(window, cx);
        let (wide, tall) =
            // No more of the window than a card takes, or the drawing would run under the panel.
            ((f32::from(space.width) * 0.94).min(1180.), (f32::from(space.height) * 0.92).min(780.));
        let panel = if wide < 940. { 252. } else { 296. };
        let shown = self.landing(cx).and_then(Result::ok).or_else(|| self.own(cx).cloned());
        let Some(device) = shown else {
            return div().into_any_element();
        };
        let theme = cx.theme();
        let (border, muted, stage) = (theme.border, theme.muted_foreground, theme.muted.opacity(0.4));
        let spark = Signal::of(cx).spark;
        let slot = Slot::of(&device);
        let supplies = parts::supplies_of(&device).len();
        let mut about = vec![nexmap_rack::gear::kind_label(&device).to_owned()];
        if nexmap_rack::placement::belongs_in_a_rack(&device) {
            about.push(format!("{}U", slot.span));
        }
        about.push(match parts::port_count(&device.parts, &device.interfaces) {
            1 => "1 port".into(),
            n => format!("{n} ports"),
        });
        if supplies > 0 {
            about.push(parts::redundancy_words(&device));
        }
        let faces_wide = wide - panel - 48.;
        // Both sides are in sight at once where that leaves them large enough.
        let most = ((tall - 57. - 32. - 2. * 24. - 16.) / 2.).max(if slot.span > 6 { 380. } else { 90. });
        let faces =
            [Side::Front, Side::Rear].map(|side| self.render_face(side, &device, faces_wide, most, cx));
        let head = div()
            .h(px(57.))
            .flex_none()
            .pl_5()
            .pr_3()
            .flex()
            .items_center()
            .gap_2()
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("Ports and parts of {}", display_name(&device))),
                    )
                    .child(div().truncate().text_xs().text_color(muted).child(about.join(" · "))),
            )
            .child(tool("parts-undo", Icon::Undo, "Undo", false).on_click(cx.listener(|this, _, _, cx| {
                this.session.update(cx, |s, cx| s.undo(cx));
                audio::play(Sound::Undo, cx);
            })))
            .child(tool("parts-redo", Icon::Redo, "Redo", false).on_click(cx.listener(|this, _, _, cx| {
                this.session.update(cx, |s, cx| s.redo(cx));
                audio::play(Sound::Redo, cx);
            })))
            .child(
                Button::new("parts-done")
                    .debug_selector(|| "parts-done".into())
                    .primary()
                    .small()
                    .label("Done")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.keep_fields(cx);
                        cx.emit(Dismissed);
                    })),
            );
        let own = self.own(cx).cloned().unwrap_or_else(|| device.clone());
        let (heading, detail) = match (&self.chosen, &self.shelf) {
            (Chosen::Part(id), _) => match own.part(id.as_str()) {
                Some(part) => (title(part).to_owned(), self.render_part(&own, part, cx)),
                None => ("".into(), div()),
            },
            (Chosen::Port(id), _) => match own.interface(id.as_str()) {
                Some(port) => (format!("Port {}", port.name), self.render_port(&own, port, cx)),
                None => ("".into(), div()),
            },
            (Chosen::Nothing, Shelf::Give(giving)) => {
                ("Other devices".into(), self.render_giving(giving, cx))
            }
            (Chosen::Nothing, Shelf::Add) => ("What is on it".into(), self.render_shelf(&own, cx)),
        };
        let some = self.chosen != Chosen::Nothing;
        let side = div()
            .relative()
            .child(crate::tour::mark("parts-side"))
            .w(px(panel))
            .h_full()
            .flex_none()
            .border_l_1()
            .border_color(border)
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .pt_3()
                    .child(
                        div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(heading),
                    )
                    .when(some, |el| {
                        el.child(
                            tool("parts-back", Icon::Close, "Choose nothing", false)
                                .xsmall()
                                .on_click(cx.listener(|this, _, _, cx| this.choose(Chosen::Nothing, cx))),
                        )
                    }),
            )
            .child(div().id("parts-panel").flex_1().min_h_0().overflow_y_scroll().px_4().py_3().child(detail))
            .children(self.render_doubt(cx).map(|el| div().flex_none().px_4().pb_3().child(el)));
        let hint = match &self.chosen {
            Chosen::Nothing if own.parts.is_empty() && own.interfaces.is_empty() => {
                "Nothing is on it yet. Add a block of ports, or a part from the list."
            }
            Chosen::Nothing => "Press a part to change it, or drag it to another place.",
            Chosen::Part(_) => "Press one of its ports for that port alone. Alt and an arrow moves the part.",
            Chosen::Port(_) => "Escape goes back to the part.",
        };
        let said = self.said.clone();
        let body = div().flex_1().min_h_0().flex().child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .flex_col()
                .bg(stage)
                .child(
                    div()
                        .id("parts-faces")
                        .debug_selector(|| "parts-faces".into())
                        .key_context("PartsFaces")
                        .track_focus(&self.faces)
                        .tab_index(0)
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .p_5()
                        .border_1()
                        .border_color(transparent_black())
                        .focus_visible(|el| el.border_color(spark))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, window, cx| {
                                this.faces.focus(window, cx);
                                this.choose(Chosen::Nothing, cx);
                            }),
                        )
                        .flex()
                        .flex_col()
                        .gap_4()
                        .children(faces),
                )
                .child(
                    div()
                        .flex_none()
                        .min_h(px(32.))
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_5()
                        .py_1p5()
                        .text_xs()
                        .map(|el| match said {
                            Some((tone, words)) => el
                                .child(div().size(px(6.)).flex_none().rounded_full().bg(tone.colour(cx)))
                                .child(
                                    component::live_region::LiveRegion::new("parts-said", words).min_w_0(),
                                ),
                            None => el.text_color(muted).child(hint),
                        }),
                ),
        );
        let card = overlay::card("parts-editor", "Ports and parts", cx)
            .w(px(wide))
            .h(px(tall))
            .max_h(px(tall))
            .flex()
            .flex_col()
            .on_key_down(cx.listener(Self::keys))
            .on_mouse_move(cx.listener(|this, event, _, cx| this.drag_on(event, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, event, _, cx| this.let_go(event, cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, event, _, cx| this.let_go(event, cx)))
            .child(head)
            .child(body.child(side));
        overlay::veil("parts-veil", card, &self.focus, cx)
    }
}

/// The supplies of a unit with what each carries, for its details.
pub(super) fn supply_facts(
    device: &Device,
    power: Option<&nexmap_rack::power::RackPower>,
    cx: &App,
) -> Option<Div> {
    let supplies = parts::supplies_of(device);
    if supplies.is_empty() {
        return None;
    }
    let muted = cx.theme().muted_foreground;
    let rows = supplies.iter().map(|supply| {
        let cord = power.and_then(|p| p.cord_in(&device.id, &supply.part.id));
        let feed = cord.and_then(|c| Some(power?.feed_label(c))).unwrap_or(supply.feed.to_string());
        // The outlet of a cord that nobody has drawn is only where the plan has it.
        let outlet = |drawn: bool| cord.filter(|c| c.drawn == drawn).and_then(|c| power?.outlet_words(c));
        let load = power.and_then(|p| p.supply_load(device, &supply.part.id));
        let is_switch = nexmap_rack::gear::is_transfer_switch(device);
        // Nothing gives it power there, so it is on no feed.
        let lost = cord.filter(|c| !c.drawn && c.plug.is_none() && power.is_some_and(|p| !p.is_live(c)));
        let full = lost.is_some_and(|c| power.is_some_and(|p| p.finds_no_outlet(c)));
        let mut value = vec![if lost.is_some() {
            if is_switch && !full { "no cord" } else { "no outlet" }.into()
        } else {
            format!("feed {feed}")
        }];
        value.extend(outlet(true));
        value.extend(load.map(|(now, _)| match supply.part.watts {
            Some(most) if most > 0. => format!("{} of {} W", now.round(), most),
            _ => format!("{} W", now.round()),
        }));
        let stays = power.is_none_or(|p| p.survives_without(&device.id, &supply.part.id));
        let plugged = match cord {
            Some(_) if lost.is_some() && is_switch && !full => {
                let words = "No cord is drawn, so nothing comes in here.";
                Some(outlet(false).map_or(words.into(), |outlet| format!("{words} {outlet} is free for it.")))
            }
            Some(cord) if lost.is_some() => Some(match power.is_some_and(|p| p.has_strip(cord.feed)) {
                true => format!("No cord is drawn, and no outlet on feed {feed} is left for it."),
                false => format!("No cord is drawn, and this rack has no power strip on feed {feed}."),
            }),
            Some(cord) if !cord.drawn => Some(match outlet(false) {
                Some(outlet) => format!("No cord is drawn. It counts as plugged in {outlet}."),
                None => "No cord is drawn.".into(),
            }),
            _ => None,
        };
        let open = power.is_some_and(|p| p.is_open());
        let words = if open {
            "What happens if it fails is not known until a power strip is in the rack."
        } else if lost.is_some() {
            // Nothing can fail that gives nothing.
            "It gives no power until it is plugged in."
        } else if stays && is_switch {
            match supplies.len() {
                1 => "It stands for both inputs, one on each feed.",
                _ => "If it fails, the other input carries on.",
            }
        } else if supplies.len() == 1 {
            "The only one. Without it the device is off."
        } else if stays && supplies.len() == 2 {
            "If it fails, the other carries on."
        } else if stays {
            "If it fails, the others carry on."
        } else {
            "If it fails, the device goes dark."
        };
        div()
            .flex()
            .flex_col()
            .child(fact(title(supply.part).to_owned(), value.join(" · "), cx))
            .children(plugged.map(|plugged| div().text_xs().text_color(muted).child(plugged)))
            .child(div().text_xs().text_color(muted).child(words))
    });
    let cords = supplies.iter().filter_map(|s| power?.cord_in(&device.id, &s.part.id));
    let without = cords.filter(|c| c.plug.is_none() && power.is_some_and(|p| !p.is_live(c))).count();
    let what = if nexmap_rack::gear::is_transfer_switch(device) { "inputs" } else { "supplies" };
    // How many it can do without says nothing true while some give nothing.
    let spare = match supplies.len() {
        n if without == 0 || n == 1 => parts::redundancy_words(device),
        n if without == n => format!("None of its {n} {what} has power"),
        n => format!(
            "{} of its {n} {what} {} power",
            n - without,
            if n - without == 1 { "has" } else { "have" }
        ),
    };
    Some(div().flex().flex_col().gap_2().children(rows).child(div().text_xs().child(spare)))
}

#[cfg(test)]
mod tests {
    use super::{Field, label_of};

    #[test]
    fn the_guide_names_the_port_field_on_both_screens() {
        let moves = include_str!("../../../../docs/guide/rack-moves.md");
        let diagram = format!("**{}**", crate::editor::fields::Field::PortMedia("port".into()).label());
        let racks = format!("**{}**", label_of(Field::Connector));
        assert!(
            moves.lines().any(|line| line.contains(&racks) && line.contains(&diagram)),
            "Name {racks} in Racks and {diagram} on the diagram together in rack-moves.md."
        );
    }
}
