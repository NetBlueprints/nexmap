//! What this side knows and does. How it looks is in the files beside this one.

use std::{
    cell::{Ref, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
    time::Duration,
};

use gpui_kit::{
    component::{
        input::{InputEvent, InputState},
        slider::{SliderEvent, SliderState},
    },
    *,
};
use nexmap_engine::LengthUnit;
use nexmap_ground::{
    Refusal,
    find::{Found, Target},
    lay::{self, Crowd},
    order::{self, Edge, Way},
    outlines::{self, Draft},
    placing::{self, Offer, Waiting},
    plans,
    sheet::{Sheet, Snapped},
    units,
};
use nexmap_model::{
    Document, FloorPlan, Id, Picture, Point as Place, Rect, RoomOutline, Spot, SpotKind, SpotThing,
};
use nexmap_plan::text::plural;
use nexmap_rack::catalogue::Gear;

use super::{
    adding::{Adding, Choosing, Paper},
    below::Below,
    finding::Flight,
    making::{New, Picking, Sort},
    naming::Naming,
    paint::Kept,
    shelf::FloorNaming,
    stage::{Drag, Eye, On},
};
use crate::{
    audio::{self, Sound},
    editor::{Analysis, Event, Inspector, InspectorEvent, Kind, Outcome, Session, sprites::Sprites},
    settings,
    ui::Tone,
};

/// How far down the card for the scale reaches once it asks for the length. It is given that much
/// from the start, or the other end of a wall would go off as somebody aims at it.
const SCALE_CARD: f32 = 160.;
/// How wide or high a floor is on the smallest page it is printed on, in points.
const PAGE: f64 = 700.;

/// What this asks of the window.
#[derive(Clone, Debug, PartialEq)]
pub enum FloorsEvent {
    GoHome,
    Save,
    Export,
    /// Show a device where it is drawn, or a rack in the rack designer.
    Show(Id),
    /// Show a device among the racks, where it is connected to a port.
    Connect(Id),
    /// Show what runs on a device.
    ShowRunning(Id),
    /// Show a room on another side.
    ShowRoom(Id, crate::shell::Side),
    /// Files were dropped on something that lies over the drawing.
    Dropped(ExternalPaths),
    /// What the details of a device ask for.
    Details(InspectorEvent),
}

/// What a click of the pointer does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Select,
    Room,
    Measure,
    /// Two points and the length between them say how large the floor is.
    Scale,
    /// Two corners of the picture, and where each belongs.
    LineUp,
    /// The two ends of a wall that should be level or upright.
    Straighten,
    /// Round the part of a page that is this floor.
    Crop,
}

/// A line of the list of what is not placed yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Line {
    /// By its place in that list.
    Thing(usize),
    /// Over those that usually stand nowhere.
    Nowhere,
    /// Something that answers what is typed, by its place in that list.
    Found(usize),
    /// Over the answers that stand on a floor, and how many they are.
    OnFloors(usize),
    /// Over those that do not.
    NotPlaced(usize),
}

/// Something said at the foot of the drawing.
pub(super) struct Said {
    pub text: SharedString,
    pub tone: Tone,
    /// The design as this left it. Undo is offered while that is how it is.
    pub undo: Option<u64>,
    /// What mostly follows on it.
    pub then: Option<Then>,
}

/// What can be done next, at a button beside what was said.
#[derive(Clone)]
pub(super) enum Then {
    /// One more of the same kind.
    Another(Sort),
    /// The rest of what belongs to the chosen room goes into it.
    PutAll,
    /// The wall that was measured leans, so the floor is turned until it does not.
    Straighten(Place, Place),
    /// One more of the same kind goes into this rack.
    Mount(Id, &'static Gear),
}

/// A picture that was replaced, while it can still be had back with one click.
pub(super) struct Replaced {
    pub(super) plan: Id,
    /// The floor as it was before.
    pub(super) before: FloorPlan,
    pub(super) by: Picture,
    /// The design as the change left it.
    pub(super) revision: u64,
}

/// What other floors are asked about that still show a picture that was replaced here.
pub(super) struct AlsoThere {
    pub(super) plan: Id,
    pub(super) old: Id,
    pub(super) by: Picture,
}

/// Something from the list on its way to its place.
pub(super) struct Hand {
    pub what: SpotThing,
    /// Where it would go now. Under the pointer once that has been over the drawing.
    pub at: Place,
    /// It is not in the design yet.
    pub new: Option<New>,
}

/// Going from thing to thing without letting go of what is chosen.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Walk {
    /// The thing one is on. `None` past the last one.
    pub(super) on: Option<Id>,
}

/// Where somebody was on the floors before a link led them away.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stand {
    plan: Option<Id>,
    picked: Vec<Id>,
    room: Option<Id>,
    eye: Eye,
    fits: bool,
}

/// From one thing to what it is joined to, and the way back.
pub(super) struct Led {
    pub(super) to: Id,
    pub(super) name: String,
    from: Stand,
}

pub struct Floors {
    pub(super) session: Entity<Session>,
    pub(super) inspector: Entity<Inspector>,
    /// The design as it is drawn, with the revision it is of.
    pub(super) doc: Rc<Document>,
    pub(super) revision: Option<u64>,
    /// The floor that is shown.
    pub(super) plan: Option<Id>,
    pub(super) crowd: Rc<Crowd>,
    pub(super) waiting: Rc<Vec<Waiting>>,
    /// Those of them that fit what is typed.
    pub(super) shown: Rc<Vec<usize>>,
    /// The same with the headings between them.
    pub(super) lines: Rc<Vec<Line>>,
    /// What answers what is typed, over all floors.
    pub(super) found: Rc<Vec<Found>>,
    /// The line that Enter takes.
    pub(super) found_at: usize,
    /// What was typed last, and the floor that was open then.
    pub(super) asked: Option<(String, Option<Id>)>,
    pub(super) joined: Option<super::joined::Known>,
    /// The place that a line under "Joined to" led to, and where that was from.
    pub(super) led: Option<Led>,
    pub(super) eye: Eye,
    pub(super) flight: Option<Flight>,
    /// A part to be shown once it is known how much of it fits.
    pub(super) seek: Option<Rect>,
    /// All of the floor is shown, also when the window changes.
    pub(super) fits: bool,
    pub(super) size: (f32, f32),
    pub(super) origin: Point<Pixels>,
    pub(super) tool: Tool,
    /// Spots that are chosen, the one looked at last.
    pub(super) picked: Vec<Id>,
    /// Where the keyboard is while several are chosen with it, as the ring on the diagram is.
    pub(super) walk: Option<Walk>,
    /// The outline that is chosen. Never together with spots.
    pub(super) room: Option<Id>,
    pub(super) hover: Option<On>,
    pub(super) pointer: Option<Point<Pixels>>,
    /// Where the arrow keys have brought the cross that Enter clicks with. The pointer takes its
    /// place as soon as it moves.
    pub(super) cross: Option<Place>,
    /// How far down the words of a task reach over the drawing.
    pub(super) card_ends: f32,
    pub(super) drag: Option<Drag>,
    /// Whether the pointer has been pressed on this floor before.
    pub(super) pressed_here: bool,
    /// How many clicks the last press makes, counting only those that were here.
    pub(super) clicks: usize,
    pub(super) draft: Draft,
    pub(super) snapped: Option<Snapped>,
    pub(super) naming: Option<Naming>,
    /// A floor of the list that is getting another name.
    pub(super) floor_naming: Option<FloorNaming>,
    /// A device or a rack on the plan that is getting another name.
    pub(super) calling: Option<super::calling::Calling>,
    pub(super) hand: Option<Hand>,
    /// The kinds a new device can be, while they are shown.
    pub(super) picking: Option<Picking>,
    pub(super) made_last: Option<Kind>,
    /// The rack that was added here last.
    pub(super) made_rack: Option<&'static nexmap_rack::catalogue::RackKind>,
    /// Where the menu was opened.
    pub(super) asked_at: Option<Place>,
    /// Things that stand in another room than is written down.
    pub(super) offers: Vec<SpotThing>,
    /// The two ends of what was measured last, and the points of a task.
    pub(super) measured: Vec<Place>,
    pub(super) popup: Option<(Point<Pixels>, Entity<component::menu::PopupMenu>, Subscription)>,
    pub(super) kept: Rc<RefCell<Kept>>,
    pub(super) sprites: Rc<RefCell<Sprites>>,
    pub(super) find: Entity<InputState>,
    pub(super) wide: Entity<InputState>,
    pub(super) deep: Entity<InputState>,
    /// How long it is between the two points of a scale.
    pub(super) long: Entity<InputState>,
    pub(super) strength: Entity<SliderState>,
    /// How strongly the picture shows while that is being changed.
    pub(super) strong: Option<f64>,
    /// A file that is being brought in.
    pub(super) adding: Option<Adding>,
    /// The picture that a new one has just taken the place of.
    pub(super) replaced: Option<Replaced>,
    pub(super) also: Option<AlsoThere>,
    /// A length that makes the floor larger than houses are, once it was asked about.
    pub(super) huge: Option<String>,
    /// The PDF used last, as the next floor is mostly on another page of it.
    pub(super) last_file: Option<(SharedString, Box<Choosing>)>,
    /// What the pages say about their size, by their pictures, while the project is open.
    pub(super) papers: HashMap<Id, Paper>,
    pub(super) below: RefCell<Below>,
    pub(super) library_open: Option<bool>,
    pub(super) panel_open: Option<bool>,
    pub(super) said: Option<Said>,
    said_over: Task<()>,
    pub(super) save_note: Option<(Tone, SharedString)>,
    pub(super) focus: FocusHandle,
    pub(super) list_scroll: UniformListScrollHandle,
    pub(super) panel_scroll: ScrollHandle,
    /// What is chosen is to be brought into sight once its place is known.
    pub(super) follow: bool,
    /// Shown to other people: only the floor, and nothing that could be changed.
    pub(super) bare: bool,
    _events: Vec<Subscription>,
}

impl EventEmitter<FloorsEvent> for Floors {}

impl Focusable for Floors {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Floors {
    /// Without the diagram beside it, for tests.
    pub fn alone(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let analysis = cx.new(|cx| Analysis::new(session.clone(), cx));
        Self::new(session, analysis, window, cx)
    }

    /// The floors by themselves, to show them to other people.
    pub fn to_show(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self { bare: true, ..Self::alone(session, window, cx) }
    }

    /// Shows all of a floor, for that.
    pub fn present(&mut self, plan: &Id, cx: &mut Context<Self>) {
        self.show_floor_quietly(Some(plan.clone()));
        self.fits = true;
        self.settle(cx);
        cx.notify();
    }

    pub fn new(
        session: Entity<Session>,
        analysis: Entity<Analysis>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let find = cx.new(|cx| InputState::new(window, cx).placeholder("Search all floors"));
        let [wide, deep] = [(); 2].map(|()| cx.new(|cx| InputState::new(window, cx)));
        let long = cx.new(|cx| {
            InputState::new(window, cx).placeholder(match settings::length_unit(cx) {
                LengthUnit::Metres => "Such as 4.2 m",
                LengthUnit::Feet => "Such as 13 ft 9 in",
            })
        });
        let strength = cx.new(|_| {
            SliderState::new().min(5.).max(100.).step(5.).default_value((plans::STRENGTH * 100.) as f32)
        });
        let inspector = cx.new(|cx| Inspector::new(session.clone(), analysis, cx));
        inspector.update(cx, |inspector, _| inspector.on_floors = true);
        let mut events = vec![
            cx.subscribe_in(&find, window, |this, _, event, window, cx| match event {
                InputEvent::Change => {
                    this.sift(cx);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    this.take_line(window, cx);
                }
                _ => {}
            }),
            cx.subscribe(&session, |this, _, event: &Event, cx| match event {
                Event::Edited => {
                    this.refresh(cx);
                    this.say_aside(cx);
                }
                Event::Notice(notice) => {
                    if notice.refused {
                        this.say(notice.text.clone(), Tone::Warning, cx);
                    } else {
                        let text = this.session.read(cx).with_aside(notice.text.clone());
                        this.say(text, Tone::Good, cx);
                    }
                }
                _ => {}
            }),
            cx.subscribe(&inspector, |_, _, event: &InspectorEvent, cx| {
                cx.emit(FloorsEvent::Details(event.clone()));
            }),
        ];
        events.push(cx.subscribe_in(&long, window, |this, _, event, window, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => this.take_length(window, cx),
            _ => {}
        }));
        events.push(cx.subscribe(&strength, |this, _, event: &SliderEvent, cx| match event {
            SliderEvent::Change(value) => {
                this.strong = Some(f64::from(value.end()) / 100.);
                cx.notify();
            }
            SliderEvent::Release(value) => this.set_strength(f64::from(value.end()) / 100., cx),
        }));
        events.push(cx.on_release(|this, cx| {
            this.stop_adding_quietly();
            this.below.borrow_mut().clear(cx);
        }));
        for input in [&wide, &deep] {
            events.push(cx.subscribe_in(input, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.take_size(window, cx);
                }
            }));
        }
        let mut this = Self {
            session,
            inspector,
            doc: Rc::new(Document::new("")),
            revision: None,
            plan: None,
            crowd: Rc::default(),
            waiting: Rc::default(),
            shown: Rc::default(),
            lines: Rc::default(),
            found: Rc::default(),
            found_at: 0,
            asked: None,
            joined: None,
            led: None,
            eye: Eye::default(),
            flight: None,
            seek: None,
            fits: true,
            size: (0., 0.),
            origin: Point::default(),
            tool: Tool::default(),
            picked: Vec::new(),
            walk: None,
            room: None,
            hover: None,
            pointer: None,
            cross: None,
            card_ends: 0.,
            drag: None,
            pressed_here: false,
            clicks: 1,
            draft: Draft::default(),
            snapped: None,
            naming: None,
            floor_naming: None,
            calling: None,
            hand: None,
            picking: None,
            made_last: None,
            made_rack: None,
            asked_at: None,
            offers: Vec::new(),
            measured: Vec::new(),
            popup: None,
            kept: Rc::default(),
            sprites: Rc::default(),
            find,
            wide,
            deep,
            long,
            strength,
            strong: None,
            adding: None,
            replaced: None,
            also: None,
            huge: None,
            last_file: None,
            papers: HashMap::new(),
            below: RefCell::default(),
            library_open: None,
            panel_open: None,
            said: None,
            said_over: Task::ready(()),
            save_note: None,
            focus: cx.focus_handle().tab_stop(true),
            list_scroll: UniformListScrollHandle::new(),
            panel_scroll: ScrollHandle::new(),
            follow: false,
            bare: false,
            _events: events,
        };
        this.refresh(cx);
        this
    }

    // ---- following the design -------------------------------------------------

    /// Follows the design after a change, whoever made it.
    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        let now = self.session.read(cx).editor().revision();
        if self.revision.replace(now) == Some(now) {
            return;
        }
        self.doc = Rc::new(self.session.read(cx).document().clone());
        if self.open_plan().is_none() {
            let first = plans::in_order(&self.doc).first().map(|p| p.id.clone());
            self.show_floor_quietly(first);
        }
        self.settle(cx);
        cx.notify();
    }

    /// Works out again what follows from the design and the floor that is open.
    fn settle(&mut self, cx: &mut Context<Self>) {
        let doc = self.doc.clone();
        let sheet = self.plan.as_ref().and_then(|id| Sheet::new(&doc, id));
        let standing: HashSet<&Id> = sheet.iter().flat_map(|s| &s.spots).map(|s| &s.id).collect();
        self.picked.retain(|id| standing.contains(id));
        let drawn = |id: &Id| sheet.as_ref().is_some_and(|s| s.rooms.iter().any(|r| r.outline.id == *id));
        self.room = self.room.take().filter(drawn);
        self.crowd = Rc::new(sheet.as_ref().map(|s| Crowd::new(&doc, s)).unwrap_or_default());
        self.kept.borrow_mut().stale();
        self.hover = None;
        self.waiting = Rc::new(placing::not_placed(&doc, self.plan.as_ref(), None));
        if self.hand.as_ref().is_some_and(|h| h.new.is_none() && !doc.has_thing(&h.what)) {
            self.hand = None;
        }
        self.offers.retain(|what| offer_of(&doc, what).is_some());
        self.sift(cx);
    }

    pub(super) fn open_plan(&self) -> Option<&FloorPlan> {
        self.doc.floor_plans.get(self.plan.as_ref()?.as_str())
    }

    pub(super) fn sheet(&self) -> Option<Sheet<'_>> {
        Sheet::new(&self.doc, self.plan.as_ref()?)
    }

    pub(super) fn has_scale(&self) -> bool {
        self.open_plan().is_some_and(|p| p.metres_per_unit.is_some_and(|m| m > 0.))
    }

    pub(super) fn unit(cx: &App) -> LengthUnit {
        settings::length_unit(cx)
    }

    /// How long something on this floor is, in words. Nothing without a scale.
    pub(super) fn length(&self, a: Place, b: Place, cx: &App) -> Option<String> {
        Some(units::show(plans::metres(self.open_plan()?, a, b)?, Self::unit(cx)))
    }

    pub(super) fn outline(&self, id: &Id) -> Option<&RoomOutline> {
        self.doc.room_outlines.get(id.as_str())
    }

    pub(super) fn spot(&self, id: &Id) -> Option<&Spot> {
        self.doc.spots.get(id.as_str())
    }

    pub(super) fn room_name(&self, outline: &RoomOutline) -> String {
        let place = outline.location_id.as_ref().and_then(|id| self.doc.locations.get(id.as_str()));
        place.map_or_else(|| "Room without a name".into(), |l| l.name.clone())
    }

    pub(super) fn place_name(&self, id: &Id) -> String {
        self.doc.locations.get(id.as_str()).map_or_else(String::new, |l| l.name.clone())
    }

    // ---- floors -----------------------------------------------------------------

    fn show_floor_quietly(&mut self, plan: Option<Id>) {
        if self.plan == plan {
            return;
        }
        self.plan = plan;
        (self.fits, self.follow) = (true, false);
        self.forget();
    }

    /// Lets go of corners and points that are nothing yet.
    pub(super) fn drop_draft(&mut self) {
        (self.draft, self.snapped, self.cross, self.drag) = (Draft::default(), None, None, None);
        self.measured.clear();
    }

    /// Puts away whatever was under way on the floor that was open.
    fn forget(&mut self) {
        (self.draft, self.snapped, self.naming, self.cross) = (Draft::default(), None, None, None);
        self.measured.clear();
        self.picked.clear();
        self.walk = None;
        (self.strong, self.picking, self.calling) = (None, None, None);
        if self.tool.is_task() {
            self.tool = Tool::Select;
        }
        (self.room, self.drag, self.hover) = (None, None, None);
    }

    pub fn show_floor(&mut self, plan: &Id, cx: &mut Context<Self>) {
        if !self.doc.floor_plans.contains(plan.as_str()) || self.plan.as_ref() == Some(plan) {
            return;
        }
        self.show_floor_quietly(Some(plan.clone()));
        self.tell_session(cx);
        self.settle(cx);
        audio::play(Sound::Select, cx);
        cx.notify();
    }

    /// Goes to the floor after this one, or before it.
    pub(super) fn step_floor(&mut self, back: bool, cx: &mut Context<Self>) {
        let all: Vec<Id> = plans::in_order(&self.doc).into_iter().map(|p| p.id.clone()).collect();
        let Some(at) = all.iter().position(|id| Some(id) == self.plan.as_ref()) else { return };
        let next = if back { at.checked_sub(1) } else { Some(at + 1) };
        if let Some(id) = next.and_then(|i| all.get(i)) {
            self.show_floor(id, cx);
        }
    }

    /// Begins an empty floor at once. How large it is and which one stand at the side.
    pub fn begin_floor(&mut self, cx: &mut Context<Self>) {
        let unit = Self::unit(cx);
        let first = match unit {
            LengthUnit::Feet => plans::FIRST_IN_FEET,
            LengthUnit::Metres => plans::FIRST,
        };
        let begun = self.change("Add floor plan", cx, |doc| plans::begin(doc, first));
        let Some(id) = begun else { return };
        audio::play(Sound::Place, cx);
        self.show_floor(&id, cx);
        self.panel_open = Some(true);
        let floor = self.open_plan().and_then(|p| plans::floor(&self.doc, p));
        let name = floor.map_or("The floor", |l| l.name.trim());
        let real = self.open_plan().and_then(plans::size_of).unwrap_or(first);
        let size = [real.0, real.1].map(|n| units::show(n, unit)).join(" by ");
        self.say_done(format!("{name} is {size} to begin with. Press R to draw a room."), cx);
    }

    pub(super) fn move_floor(&mut self, id: &Id, before: Option<&Id>, cx: &mut Context<Self>) {
        let order =
            |doc: &Document| -> Vec<Id> { plans::in_order(doc).into_iter().map(|p| p.id.clone()).collect() };
        let mut next = (*self.doc).clone();
        if plans::move_before(&mut next, id, before).is_ok() && order(&next) != order(&self.doc) {
            self.change("Move floor", cx, |doc| plans::move_before(doc, id, before));
            audio::play(Sound::Place, cx);
        }
    }

    /// Moves a floor by one place in the list.
    pub(super) fn shift_floor(&mut self, id: Option<&Id>, up: bool, cx: &mut Context<Self>) {
        let Some(id) = id.cloned().or_else(|| self.plan.clone()) else { return };
        let order: Vec<Id> = plans::in_order(&self.doc).into_iter().map(|p| p.id.clone()).collect();
        let Some(at) = order.iter().position(|o| *o == id) else { return };
        let before = match up {
            true if at == 0 => return,
            true => order.get(at - 1),
            false if at + 1 == order.len() => return,
            false => order.get(at + 2),
        };
        self.move_floor(&id, before, cx);
    }

    pub(super) fn remove_floor(&mut self, cx: &mut Context<Self>) {
        let Some(plan) = self.open_plan() else { return };
        let (id, name) = (plan.id.clone(), plans::name(&self.doc, plan));
        let things = self.doc.spots.iter().filter(|s| s.floor_plan_id == id && self.doc.is_standing(s));
        let rooms = self.doc.room_outlines.iter().filter(|o| o.floor_plan_id == id).count();
        // What went with it cannot be told from the floor that is open next.
        let mut went = Vec::new();
        match things.count() {
            0 => {}
            n => went.push(format!("the places of {}", plural(n, "thing"))),
        }
        if rooms > 0 {
            went.push(plural(rooms, "drawn room"));
        }
        let went = match went.is_empty() {
            true => String::new(),
            false => format!(", and with it {}", went.join(" and ")),
        };
        let gone = self.change("Delete floor plan", cx, |doc| {
            if doc.remove_floor_plan(&id) { Ok(()) } else { Err(Refusal::NoPlan) }
        });
        if gone.is_some() {
            audio::play(Sound::Delete, cx);
            self.say_done(
                format!("The plan of {name} is gone{went}. The devices and racks are still in the project."),
                cx,
            );
        }
    }

    /// Puts the size of the open floor into its two fields, unless somebody is typing there.
    pub(super) fn follow_size(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((wide, deep)) = self.open_plan().and_then(plans::size_of) else { return };
        for (input, long) in [(&self.wide, wide), (&self.deep, deep)] {
            let text = units::show(long, Self::unit(cx));
            let typing = input.focus_handle(cx).is_focused(window);
            if !typing && input.read(cx).value() != text {
                input.update(cx, |input, cx| input.set_value(text, window, cx));
            }
        }
    }

    /// A side longer than houses are is asked about once.
    fn asks_of_size(&mut self, side: f64, was: (f64, f64)) -> bool {
        let typed = format!("{side}");
        if side <= super::lying::HUGE
            || was.0.max(was.1) > super::lying::HUGE
            || self.huge.as_ref() == Some(&typed)
        {
            self.huge = None;
            return false;
        }
        self.huge = Some(typed);
        true
    }

    fn take_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, was)) = self.open_plan().and_then(|p| Some((p.id.clone(), plans::size_of(p)?))) else {
            return;
        };
        let unit = Self::unit(cx);
        let typed = |input: &Entity<InputState>, was: f64, cx: &App| {
            let text = input.read(cx).value().to_string();
            // What it says already is rounded, and no reason to change anything.
            if text.trim() == units::show(was, unit) { Ok(was) } else { units::read(&text, unit) }
        };
        let now = (typed(&self.wide, was.0, cx), typed(&self.deep, was.1, cx));
        match now {
            (Ok(wide), Ok(deep)) if (wide, deep) != was && self.asks_of_size(wide.max(deep), was) => {
                let size = units::show(wide.max(deep), unit);
                self.refuse(
                    format!(
                        "{size} is larger than most buildings. If the floor is that large, type it once more."
                    ),
                    cx,
                );
            }
            (Ok(wide), Ok(deep)) if (wide, deep) != was => {
                self.change("Size of the floor", cx, |doc| plans::set_size(doc, &id, wide, deep));
                self.fits = true;
            }
            (Err(why), _) | (_, Err(why)) => self.refuse(why.to_string(), cx),
            _ => return,
        }
        for (input, long) in self
            .open_plan()
            .and_then(plans::size_of)
            .map_or([None, None], |(w, d)| [Some((&self.wide, w)), Some((&self.deep, d))])
            .into_iter()
            .flatten()
        {
            input.update(cx, |input, cx| input.set_value(units::show(long, unit), window, cx));
        }
    }

    // ---- choosing -----------------------------------------------------------------

    pub(super) fn chosen_ids(&self) -> HashSet<Id> {
        self.picked.iter().cloned().collect()
    }

    /// The details beside the drawing are those of what the whole window has selected.
    fn tell_session(&mut self, cx: &mut Context<Self>) {
        let device = |id: &Id| {
            let what = &self.spot(id)?.what;
            (what.kind == SpotKind::Device).then(|| what.id.clone())
        };
        let next: HashSet<Id> = match self.picked.as_slice() {
            [one] => device(one).into_iter().collect(),
            many => many.iter().filter_map(device).collect(),
        };
        let cabinets = self.picked.iter().filter_map(|id| self.spot(id));
        let cabinets =
            cabinets.filter(|s| s.what.kind == SpotKind::Rack).map(|s| s.what.id.clone()).collect();
        self.inspector.update(cx, |inspector, _| inspector.cabinets = cabinets);
        self.session.update(cx, |session, cx| {
            session.finish_typing(cx);
            session.choose_only(next, cx);
        });
    }

    fn chosen_anew(&mut self, cx: &mut Context<Self>) {
        self.kept.borrow_mut().stale();
        self.panel_scroll.set_offset(Point::default());
        self.tell_session(cx);
        cx.notify();
    }

    pub fn choose(&mut self, spots: Vec<Id>, cx: &mut Context<Self>) {
        if self.walk.take().is_some() {
            cx.notify();
        }
        if self.picked != spots || self.room.is_some() {
            (self.picked, self.room) = (spots, None);
            self.chosen_anew(cx);
        }
    }

    pub fn choose_room(&mut self, outline: Option<Id>, cx: &mut Context<Self>) {
        self.walk = None;
        if self.room != outline || !self.picked.is_empty() {
            self.picked.clear();
            self.room = outline;
            self.chosen_anew(cx);
        }
    }

    pub(super) fn toggle(&mut self, spot: &Id, cx: &mut Context<Self>) {
        (self.room, self.walk) = (None, None);
        match self.picked.iter().position(|id| id == spot) {
            Some(at) => drop(self.picked.remove(at)),
            None => self.picked.push(spot.clone()),
        }
        self.chosen_anew(cx);
    }

    /// Chooses all that stands in the chosen room, or else on the whole floor.
    pub(super) fn choose_all(&mut self, cx: &mut Context<Self>) {
        let Some(sheet) = self.sheet() else { return };
        let room = self.room.as_ref().and_then(|id| sheet.rooms.iter().position(|r| r.outline.id == *id));
        let inside = |i: usize| room.is_none() || self.crowd.inside.get(i).copied().flatten() == room;
        let all: Vec<Id> =
            sheet.spots.iter().enumerate().filter(|(i, _)| inside(*i)).map(|(_, s)| s.id.clone()).collect();
        if all.is_empty() {
            let where_ = if room.is_some() { "in this room" } else { "on this floor" };
            return self.say(format!("Nothing stands {where_} yet."), Tone::Neutral, cx);
        }
        if self.tool != Tool::Select {
            self.use_tool(Tool::Select, cx);
        }
        self.choose(all, cx);
    }

    /// Takes the thing the keyboard is on into the choice, or out of it. What Tab chose by
    /// itself is held by this, so that the next Tab does not let go of it.
    fn hold(&mut self, cx: &mut Context<Self>) {
        let on = match &self.walk {
            Some(walk) => walk.on.clone(),
            None if self.picked.len() == 1 => {
                self.walk = Some(Walk { on: self.picked.last().cloned() });
                return cx.notify();
            }
            None => self.picked.last().cloned(),
        };
        if let Some(id) = on.filter(|id| self.spot(id).is_some()) {
            self.toggle(&id, cx);
            self.walk = Some(Walk { on: Some(id) });
        }
    }

    // ---- saying -------------------------------------------------------------------

    pub(super) fn say(&mut self, text: impl Into<SharedString>, tone: Tone, cx: &mut Context<Self>) {
        self.said = Some(Said { text: text.into(), tone, undo: None, then: None });
        self.said_over = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(6)).await;
            let _ = this.update(cx, |this, cx| {
                this.said = None;
                cx.notify();
            });
        });
        cx.notify();
    }

    /// Says what an edit did beside what it was for, unless that has been said with it.
    fn say_aside(&mut self, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        let now = session.editor().revision();
        if session.aside().is_some() && self.said.as_ref().is_none_or(|s| s.undo != Some(now)) {
            self.say_done("", cx);
        }
    }

    /// Says what was done, with a way to undo it.
    pub(super) fn say_done(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let text = self.session.read(cx).with_aside(text);
        self.say(text, Tone::Good, cx);
        let now = self.session.read(cx).editor().revision();
        if let Some(said) = &mut self.said {
            said.undo = Some(now);
        }
    }

    pub(super) fn refuse(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        audio::play(Sound::Error, cx);
        self.say(text, Tone::Warning, cx);
    }

    // ---- changing -----------------------------------------------------------------

    /// Runs one step. What goes wrong changes nothing and is explained.
    pub(super) fn change<T>(
        &mut self,
        label: &str,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Document) -> Result<T, Refusal>,
    ) -> Option<T> {
        let mut result = None;
        let outcome = self.session.update(cx, |session, cx| {
            session.attempt(label, cx, |document| {
                let mut next = document.clone();
                let done = edit(&mut next);
                if done.is_ok() {
                    *document = next;
                }
                result = Some(done);
            })
        });
        match (outcome, result?) {
            (Outcome::Refused, _) => None,
            (_, Err(why)) => {
                self.refuse(why.to_string(), cx);
                None
            }
            (_, Ok(done)) => {
                // Not only once word of it comes round: what was made is to be chosen now.
                self.refresh(cx);
                Some(done)
            }
        }
    }

    pub(super) fn undo(&mut self, cx: &mut Context<Self>) {
        self.said = None;
        // A corner is no step of the design yet, so it goes first.
        if self.draft.back() {
            audio::play(Sound::Undo, cx);
            return cx.notify();
        }
        if self.session.update(cx, |session, cx| session.undo(cx)) {
            audio::play(Sound::Undo, cx);
        }
    }

    pub(super) fn redo(&mut self, cx: &mut Context<Self>) {
        self.said = None;
        if self.session.update(cx, |session, cx| session.redo(cx)) {
            audio::play(Sound::Redo, cx);
        }
    }

    /// Takes what is chosen off the plan. All of it stays in the project.
    pub fn delete(&mut self, cx: &mut Context<Self>) {
        if let Some(room) = self.room.clone() {
            let name = self.outline(&room).map(|o| self.room_name(o)).unwrap_or_default();
            let gone = self.change("Delete drawn room", cx, |doc| {
                if outlines::remove(doc, &room) { Ok(()) } else { Err(Refusal::NoOutline) }
            });
            if gone.is_some() {
                audio::play(Sound::Delete, cx);
                self.say_done(format!("{name} is not drawn any more. The room itself is still there."), cx);
            }
            return;
        }
        if self.picked.is_empty() {
            return;
        }
        let what = self.called(&self.picked);
        let (gone, one) = (self.chosen_ids(), self.picked.len() == 1);
        self.change("Take off the plan", cx, |doc| {
            placing::take_away(doc, &gone);
            Ok(())
        });
        audio::play(Sound::Delete, cx);
        self.say_done(
            format!("{what} {} off the plan, and still in the project.", if one { "is" } else { "are" }),
            cx,
        );
    }

    pub(super) fn called(&self, spots: &[Id]) -> String {
        match spots {
            [one] => self.spot(one).map(|s| placing::name(&self.doc, &s.what)).unwrap_or_default(),
            many => plural(many.len(), "thing"),
        }
    }

    // ---- placing ------------------------------------------------------------------

    /// Takes something from the list, to be put down with a click or with Enter.
    pub fn take_up(&mut self, what: SpotThing, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_plan().is_none() {
            return self.say("Add a floor plan first, then there is somewhere to put it.", Tone::Info, cx);
        }
        self.tool = Tool::Select;
        (self.draft, self.naming) = (Draft::default(), None);
        let at = self.good_place(&what);
        self.hand = Some(Hand { what, at, new: None });
        self.focus.focus(window, cx);
        audio::play(Sound::Select, cx);
        cx.notify();
    }

    /// Where something goes that nobody points at: in its room if that is drawn here, else in
    /// the middle of what is seen, and beside what is there already.
    pub(super) fn good_place(&self, what: &SpotThing) -> Place {
        let middle = self.eye.back((self.size.0 / 2., self.size.1 / 2.));
        let Some(sheet) = self.sheet() else { return middle };
        let place = match what.kind {
            SpotKind::Device => self.doc.devices.get(what.id.as_str()).and_then(|d| d.location_id.as_ref()),
            _ => self.doc.racks.get(what.id.as_str()).and_then(|r| r.location_id.as_ref()),
        };
        let room =
            place.and_then(|id| sheet.rooms.iter().find(|r| r.outline.location_id.as_ref() == Some(id)));
        let start = room.map_or(middle, |r| r.middle);
        let step = self.body(what) * 1.15;
        // Round by round about the middle, to the first that is free.
        let free = |p: &Place| {
            sheet.spots.iter().all(|s| (s.x - p.x).abs().max((s.y - p.y).abs()) >= step * 0.95)
                && room.is_none_or(|r| r.outline.contains(*p))
        };
        let round = |n: i32| {
            (-n..=n)
                .flat_map(move |y| (-n..=n).map(move |x| (x, y)))
                .filter(move |(x, y)| x.abs().max(y.abs()) == n)
        };
        let all = (0..12).flat_map(round);
        let places =
            all.map(|(x, y)| Place { x: start.x + f64::from(x) * step, y: start.y + f64::from(y) * step });
        places.into_iter().find(free).unwrap_or(start)
    }

    /// How large a rack is on its plan, also one that is only in the hand.
    pub(super) fn footprint(&self, plan: &FloorPlan, what: &SpotThing) -> Option<(f64, f64)> {
        match self.hand.as_ref().filter(|h| h.what.is(what)).and_then(|h| h.new.as_ref()) {
            Some(New::Rack(_, rack)) => lay::footprint_of(plan, rack),
            _ => lay::footprint(&self.doc, plan, what),
        }
    }

    /// How large something is on the plan, for putting things beside each other.
    pub(super) fn body(&self, what: &SpotThing) -> f64 {
        let Some(plan) = self.open_plan() else { return 1. };
        match self.footprint(plan, what) {
            Some((wide, deep)) => wide.max(deep),
            None => lay::natural(plan),
        }
    }

    /// Puts something down, and says what follows from the room it is in now.
    pub fn put(&mut self, what: &SpotThing, at: Place, cx: &mut Context<Self>) -> bool {
        let Some(plan) = self.plan.clone() else { return false };
        let Some(placed) = self.change("Place on the plan", cx, |doc| placing::put(doc, &plan, what, at))
        else {
            return false;
        };
        audio::play(Sound::Place, cx);
        self.choose(vec![placed.spot], cx);
        self.ask_about(std::slice::from_ref(what));
        cx.notify();
        true
    }

    /// Puts down what is in the hand, and takes the next one of the list.
    pub(super) fn put_down(&mut self, at: Place, cx: &mut Context<Self>) {
        let Some(hand) = self.hand.take() else { return };
        if let Some(new) = hand.new {
            return self.put_down_new(new, at, cx);
        }
        let list: Vec<SpotThing> =
            self.shown.iter().filter_map(|i| self.waiting.get(*i)).map(|w| w.what.clone()).collect();
        let next = list.iter().position(|w| w.is(&hand.what)).and_then(|i| list.get(i + 1)).cloned();
        if self.put(&hand.what, at, cx)
            && let Some(what) = next
        {
            let at = self.good_place(&what);
            self.hand = Some(Hand { what, at, new: None });
        }
    }

    /// Everything that belongs to the chosen room and is not placed yet goes into it.
    pub fn put_all(&mut self, cx: &mut Context<Self>) {
        let chosen = self.room.as_ref().and_then(|id| self.outline(id)).and_then(|o| o.location_id.clone());
        let Some((plan, room)) = self.plan.clone().zip(chosen) else {
            return self.refuse("Choose a drawn room with a name first.", cx);
        };
        let doc = self.doc.clone();
        // As the whole floor is seen, and on a window no larger than a page, so that names and walls
        // are clear on paper and on a smaller screen too.
        let scale = self.open_plan().map_or(1., |p| self.fitted().scale.min(PAGE / p.width.max(p.height)));
        let size = |what: &SpotThing| lay::body(self.body(what), &placing::name(&doc, what), scale);
        let mut tried = (*doc).clone();
        let filled = placing::put_all(&mut tried, &plan, &room, &size);
        let name = self.place_name(&room);
        match filled {
            Ok(filled) if filled.spots.is_empty() && filled.left == 0 => {
                self.say(format!("All that belongs in {name} is placed."), Tone::Info, cx);
            }
            Ok(filled) if filled.spots.is_empty() => {
                self.refuse(format!("There is no room left in {name}."), cx);
            }
            Err(why) => self.refuse(why.to_string(), cx),
            Ok(filled) => {
                if self
                    .change("Place all of a room", cx, |doc| {
                        *doc = tried;
                        Ok(())
                    })
                    .is_none()
                {
                    return;
                }
                audio::play(Sound::Place, cx);
                let count = plural(filled.spots.len(), "thing");
                let left = match filled.left {
                    0 => String::new(),
                    n => format!(" There was no room for {n} more."),
                };
                self.choose(filled.spots, cx);
                self.say_done(
                    format!("Put {count} into {name}. Drag them to where they really are.{left}"),
                    cx,
                );
            }
        }
    }

    /// Notes for whom to offer the room that they stand in now.
    pub(super) fn ask_about(&mut self, things: &[SpotThing]) {
        for what in things {
            self.offers.retain(|o| !o.is(what));
            if offer_of(&self.doc, what).is_some() {
                self.offers.push(what.clone());
            }
        }
    }

    /// The offer in words, and what the button for it says.
    pub(super) fn offered(&self) -> Option<(String, String)> {
        if let [one] = self.offers.as_slice() {
            let (offer, name) = (offer_of(&self.doc, one)?, placing::name(&self.doc, one));
            return Some(match offer {
                Offer::Set(to) => {
                    let to = self.place_name(&to);
                    (
                        format!("{name} stands in {to}. Its room is not written down yet."),
                        format!("Set room to {to}"),
                    )
                }
                Offer::Narrow { from, to } | Offer::Change { from, to } => {
                    let (from, to) = (self.place_name(&from), self.place_name(&to));
                    (
                        format!("{name} stands in {to}, and is written down for {from}."),
                        format!("Set room to {to}"),
                    )
                }
                Offer::Said { words, to } => {
                    let to = self.place_name(&to);
                    (
                        format!("{name} stands in {to}, and \u{201c}{words}\u{201d} is written down for it."),
                        format!("Set room to {to}"),
                    )
                }
                Offer::Nothing => return None,
            });
        }
        // A thing with no room written down is not in a wrong one.
        let blank = |what: &&SpotThing| {
            matches!(offer_of(&self.doc, what), Some(Offer::Set(_) | Offer::Narrow { .. }))
        };
        let (n, blank) = (self.offers.len(), self.offers.iter().filter(blank).count());
        let words = match blank {
            _ if n == 0 => return None,
            0 => format!("{n} things stand in another room than is written down."),
            b if b == n => format!("The rooms of {n} things are not written down yet."),
            b => {
                let others = match n - b {
                    1 => "1 stands".to_owned(),
                    n => format!("{n} stand"),
                };
                let rooms =
                    if b == 1 { "The room of 1 thing is" } else { &format!("The rooms of {b} things are") };
                format!("{rooms} not written down yet, and {others} in another than is written down.")
            }
        };
        Some((words, "Set their rooms".into()))
    }

    pub fn take_offer(&mut self, cx: &mut Context<Self>) {
        let all: Vec<(SpotThing, Id)> = self
            .offers
            .iter()
            .filter_map(|what| match offer_of(&self.doc, what)? {
                Offer::Set(to)
                | Offer::Narrow { to, .. }
                | Offer::Change { to, .. }
                | Offer::Said { to, .. } => Some((what.clone(), to)),
                Offer::Nothing => None,
            })
            .collect();
        self.offers.clear();
        let done = self.change("Set room", cx, |doc| {
            all.iter().try_for_each(|(what, room)| placing::accept(doc, what, room).map(|_| ()))
        });
        if done.is_some() {
            audio::play(Sound::Success, cx);
            let said = match all.as_slice() {
                [(what, room)] => {
                    format!("{} is in {} now.", placing::name(&self.doc, what), self.place_name(room))
                }
                many => format!("The rooms of {} are written down.", plural(many.len(), "thing")),
            };
            self.say_done(said, cx);
        }
    }

    pub(super) fn leave_offer(&mut self, cx: &mut Context<Self>) {
        self.offers.clear();
        cx.notify();
    }

    pub(super) fn move_picked(&mut self, by: Place, cx: &mut Context<Self>) {
        let spots = self.chosen_ids();
        if spots.is_empty() || (by.x == 0. && by.y == 0.) {
            return;
        }
        self.change("Move on the plan", cx, |doc| {
            placing::move_by(doc, &spots, by);
            Ok(())
        });
        self.ask_about_picked();
    }

    pub(super) fn align_picked(&mut self, edge: Edge, cx: &mut Context<Self>) {
        let words =
            ("Align on the plan", "Choose two or more things to line them up.", "They are lined up already.");
        self.put_in_order(2, words, cx, |doc, spots| order::align(doc, spots, edge));
    }

    /// Makes the gaps the same. The outer two stay.
    pub(super) fn space_out(&mut self, way: Way, cx: &mut Context<Self>) {
        let words = (
            "Space out on the plan",
            "Choose three or more things to space them out.",
            "They are evenly spaced already.",
        );
        self.put_in_order(3, words, cx, |doc, spots| order::space(doc, spots, way));
    }

    fn put_in_order(
        &mut self,
        least: usize,
        (step, too_few, already): (&str, &str, &str),
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Document, &HashSet<Id>) -> bool,
    ) {
        let spots = self.chosen_ids();
        if spots.len() < least {
            self.say(too_few.to_owned(), Tone::Info, cx);
            return;
        }
        if self.change(step, cx, |doc| Ok(edit(doc, &spots))) == Some(true) {
            audio::play(Sound::Snap, cx);
            self.ask_about_picked();
        } else {
            self.say(already.to_owned(), Tone::Info, cx);
        }
    }

    fn ask_about_picked(&mut self) {
        let things: Vec<SpotThing> =
            self.picked.iter().filter_map(|id| self.spot(id)).map(|s| s.what.clone()).collect();
        self.ask_about(&things);
    }

    pub(super) fn turn_picked(&mut self, by: f64, cx: &mut Context<Self>) {
        if self.picked.is_empty() {
            return;
        }
        let spots = self.picked.clone();
        // Those that nobody has turned yet look down the sheet first. A rack is drawn so already.
        self.change("Turn on the plan", cx, |doc| {
            for id in &spots {
                let now = doc.spots.get(id.as_str()).map(|s| match (s.turn, &s.what.kind) {
                    (Some(turn), _) => turn + by,
                    (None, SpotKind::Rack) => by,
                    (None, _) => 0.,
                });
                if let Some(turn) = now {
                    placing::turn(doc, &[id.clone()].into(), turn);
                }
            }
            Ok(())
        });
        audio::play(Sound::Snap, cx);
    }

    /// How far an arrow key moves: 10 centimetres or 3 inches, or as much as can just be seen.
    /// Further is a metre or a foot.
    pub(super) fn nudge(&self, further: bool, cx: &App) -> f64 {
        let metres = self.open_plan().and_then(|p| p.metres_per_unit).filter(|m| *m > 0.);
        let Some(metres) = metres else { return if further { 40. } else { 4. } / self.eye.scale };
        let (near, far) = match Self::unit(cx) {
            LengthUnit::Metres => (0.1, 1.),
            LengthUnit::Feet => (0.0762, 0.3048),
        };
        if further { far / metres } else { near / metres }
    }

    pub(super) fn arrow(&mut self, x: f64, y: f64, further: bool, cx: &mut Context<Self>) {
        let step = self.nudge(further, cx);
        let by = Place { x: x * step, y: y * step };
        if let Some(hand) = &mut self.hand {
            (hand.at.x, hand.at.y) = (hand.at.x + by.x, hand.at.y + by.y);
            self.pointer = None;
            return cx.notify();
        }
        if self.tool != Tool::Select {
            return self.move_cross(by, further, cx);
        }
        if !self.picked.is_empty() {
            return self.move_picked(by, cx);
        }
        if let Some(room) = self.room.clone() {
            self.change("Move room", cx, |doc| outlines::move_all(doc, &room, by));
            return;
        }
        let far = if further { 240. } else { 60. };
        self.eye.at = (self.eye.at.0 - x * far, self.eye.at.1 - y * far);
        self.fits = false;
        cx.notify();
    }

    /// Everything on the floor in the order one reads it: each room, then what stands there.
    fn in_order(&self) -> Vec<On> {
        let Some(sheet) = self.sheet() else { return Vec::new() };
        let mut rooms: Vec<usize> = (0..sheet.rooms.len()).collect();
        let band = |y: f64| (y / (sheet.plan.height / 12.).max(1.)).floor();
        let by = |a: (f64, f64), b: (f64, f64)| band(a.1).total_cmp(&band(b.1)).then(a.0.total_cmp(&b.0));
        rooms.sort_by(|a, b| {
            let of = |i: &usize| (sheet.rooms[*i].bounds.x, sheet.rooms[*i].bounds.y);
            by(of(a), of(b))
        });
        let mut spots: Vec<usize> = (0..sheet.spots.len()).collect();
        spots.sort_by(|a, b| {
            let of = |i: &usize| (sheet.spots[*i].x, sheet.spots[*i].y);
            by(of(a), of(b))
        });
        let mut out = Vec::new();
        let inside = |room: Option<usize>| {
            let of = |i: &&usize| self.crowd.inside.get(**i).copied().flatten() == room;
            spots.iter().filter(of).map(|i| On::Spot(sheet.spots[*i].id.clone())).collect::<Vec<_>>()
        };
        for room in rooms {
            out.push(On::Room(sheet.rooms[room].outline.id.clone()));
            out.extend(inside(Some(room)));
        }
        out.extend(inside(None));
        out
    }

    /// Chooses what is next. At the end the keyboard goes on to whatever is beside the drawing.
    pub(super) fn step(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let mut all = self.in_order();
        if self.walk.is_some() || self.picked.len() > 1 {
            all.retain(|on| matches!(on, On::Spot(_)));
            let on = self.walk.as_ref().and_then(|walk| walk.on.clone());
            let at = on.and_then(|id| all.iter().position(|on| *on == On::Spot(id.clone())));
            let on = match next_of(at, back, all.len()).map(|i| all.swap_remove(i)) {
                Some(On::Spot(id)) => Some(id),
                _ => None,
            };
            self.follow = on.is_some();
            if on.is_none() {
                if back { window.focus_prev(cx) } else { window.focus_next(cx) }
            }
            self.walk = Some(Walk { on });
            return cx.notify();
        }
        let now = match (self.picked.last(), &self.room) {
            (Some(id), _) => Some(On::Spot(id.clone())),
            (_, Some(id)) => Some(On::Room(id.clone())),
            _ => None,
        };
        let at = now.and_then(|now| all.iter().position(|on| *on == now));
        match next_of(at, back, all.len()).and_then(|i| all.get(i)).cloned() {
            Some(On::Spot(id)) => self.choose(vec![id], cx),
            Some(On::Room(id)) => self.choose_room(Some(id), cx),
            _ => {
                self.choose(Vec::new(), cx);
                if back {
                    window.focus_prev(cx)
                } else {
                    window.focus_next(cx)
                }
                return;
            }
        }
        self.follow = true;
    }

    // ---- drawing rooms ------------------------------------------------------------

    /// Whether a room is drawn on this floor.
    pub(super) fn has_rooms(&self) -> bool {
        self.sheet().is_some_and(|s| !s.rooms.is_empty())
    }

    pub(super) fn use_tool(&mut self, tool: Tool, cx: &mut Context<Self>) {
        if tool == Tool::Measure && !self.has_scale() {
            return self.refuse("This floor has no scale yet, so nothing on it has a length.", cx);
        }
        let Some(plan) = self.open_plan() else { return };
        if matches!(tool, Tool::LineUp | Tool::Straighten | Tool::Crop) && plan.picture.is_none() {
            return self.refuse("There is no picture under this floor. Lay one under it first.", cx);
        }
        let much = self.tool.says_much();
        self.tool = tool;
        (self.draft, self.snapped, self.naming, self.hand) = (Draft::default(), None, None, None);
        self.cross = None;
        if self.drag.is_some() {
            self.drag = None;
        }
        self.measured.clear();
        if tool.is_task() {
            // What was typed for another wall would be taken for this one.
            // One finds the two ends where one looks now, so nothing moves for that. Of a page
            // one has to see all to say which part it is.
            self.card_ends = if tool == Tool::Scale { SCALE_CARD } else { 0. };
            self.fits = tool == Tool::Crop || self.fits && (!much || tool.says_much());
            self.said = None;
        }
        if tool != Tool::Select {
            self.choose(Vec::new(), cx);
        }
        cx.notify();
    }

    /// Whether anything is under way that Esc would leave.
    pub(super) fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.floor_naming.take().is_some() || self.calling.take().is_some() {
            self.focus.focus(window, cx);
            return cx.notify();
        }
        if self.picking.take().is_some() || self.popup.take().is_some() || self.stop_adding(cx) {
            self.focus.focus(window, cx);
            return cx.notify();
        }
        if self.naming.take().is_some() {
            // Back to the corners, which are all still there.
            self.focus.focus(window, cx);
            return cx.notify();
        }
        if self.find.focus_handle(cx).is_focused(window) {
            self.find.update(cx, |input, cx| input.set_value("", window, cx));
            self.sift(cx);
            self.focus.focus(window, cx);
            return cx.notify();
        }
        self.focus.focus(window, cx);
        if self.drop_drag() || self.hand.take().is_some() {
            return cx.notify();
        }
        if !self.draft.is_empty() || !self.measured.is_empty() {
            (self.draft, self.snapped) = (Draft::default(), None);
            self.measured.clear();
            return cx.notify();
        }
        if self.tool != Tool::Select {
            let later = self.tool == Tool::LineUp && self.open_plan().is_some_and(plans::is_unsure);
            (self.tool, self.cross) = (Tool::Select, None);
            if later {
                return self.line_up_later(cx);
            }
            return cx.notify();
        }
        self.choose(Vec::new(), cx);
    }

    /// Ends the room that is being drawn, wherever its last corner is.
    pub(super) fn close_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let corners = self.draft.corners().to_vec();
        match nexmap_ground::shape::fault(&corners) {
            Some(why) => self.refuse(why.to_string(), cx),
            None => self.ask_name(corners, window, cx),
        }
    }

    pub(super) fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(at) = self.hand.as_ref().map(|h| h.at) {
            return self.put_down(at, cx);
        }
        if self.tool == Tool::Room && !self.draft.is_empty() && self.cross.is_none() {
            return self.close_draft(window, cx);
        }
        if self.tool != Tool::Select {
            return self.click_with_keys(window, cx);
        }
        if self.room.is_some() {
            return self.rename_room(window, cx);
        }
        self.hold(cx);
    }

    // ---- for the window round it ----------------------------------------------------

    pub fn set_save_note(&mut self, note: Option<(Tone, SharedString)>, cx: &mut Context<Self>) {
        self.save_note = note;
        cx.notify();
    }

    /// Something is being drawn or carried past, so nothing should come in the way.
    pub fn has_hands_full(&self) -> bool {
        self.drag.is_some()
            || self.hand.is_some()
            || self.naming.is_some()
            || self.calling.is_some()
            || self.adding.is_some()
            || self.picking.is_some()
            || self.tool.is_task()
            || !self.draft.is_empty()
    }

    pub(super) fn show_drawn(&mut self, cx: &mut Context<Self>) {
        if let Some(spot) = self.picked.last().and_then(|id| self.spot(id)) {
            let id = spot.what.id.clone();
            cx.emit(FloorsEvent::Show(id));
        }
    }

    /// The device that is chosen, if it stands by itself and there are racks with ports to join it
    /// to.
    pub(super) fn to_connect(&self) -> Option<Id> {
        let [one] = self.picked.as_slice() else { return None };
        let device = self.doc.devices.get(self.spot(one)?.what.id.as_str())?;
        (!self.doc.racks.is_empty() && !nexmap_rack::placement::belongs_in_a_rack(device))
            .then(|| device.id.clone())
    }

    pub(super) fn connect(&mut self, cx: &mut Context<Self>) {
        match self.to_connect() {
            Some(id) => match crate::rack::why_no_cable(&self.doc, &id) {
                Some(why) => self.refuse(why, cx),
                None => cx.emit(FloorsEvent::Connect(id)),
            },
            None if self.doc.racks.is_empty() => {
                self.refuse("There is no rack with a port in this project yet.", cx);
            }
            None => self.refuse("Choose one device that stands on the plan by itself.", cx),
        }
    }

    pub(super) fn show_running(&mut self, cx: &mut Context<Self>) {
        if let Some(spot) = self.picked.last().and_then(|id| self.spot(id)) {
            let id = spot.what.id.clone();
            cx.emit(FloorsEvent::ShowRunning(id));
        }
    }

    /// What is open and chosen, to come back to.
    pub(crate) fn stand(&self) -> Stand {
        Stand {
            plan: self.plan.clone(),
            picked: self.picked.clone(),
            room: self.room.clone(),
            eye: self.eye,
            fits: self.fits,
        }
    }

    /// Goes back there, with what was chosen in sight.
    pub(crate) fn stand_again(&mut self, stand: Stand, cx: &mut Context<Self>) {
        if stand.plan.as_ref().is_some_and(|id| self.doc.floor_plans.contains(id.as_str())) {
            self.show_floor_quietly(stand.plan);
            (self.eye, self.fits, self.flight) = (stand.eye, stand.fits, None);
            (self.picked, self.room) = (stand.picked, stand.room);
        }
        self.settle(cx);
        self.chosen_anew(cx);
        self.follow = true;
    }

    /// Goes to what the chosen thing is joined to, and remembers from where.
    pub(super) fn follow_joint(&mut self, far: Id, window: &mut Window, cx: &mut Context<Self>) {
        let from = self.stand();
        let name = match self.picked.as_slice() {
            [one] => self.spot(one).map(|s| placing::name(&self.doc, &s.what)),
            _ => None,
        };
        self.reveal(&Target::Thing(SpotThing::device(far)), window, cx);
        if let (Some(name), [to]) = (name, self.picked.as_slice())
            && from.picked != self.picked
        {
            self.led = Some(Led { to: to.clone(), name, from });
        }
    }

    pub(super) fn go_back(&mut self, cx: &mut Context<Self>) {
        if let Some(led) = self.led.take() {
            self.stand_again(led.from, cx);
            // It was about where one has just been.
            self.said = None;
            cx.notify();
        }
    }

    /// Somebody has come here by themselves. What is chosen on the floor is what the details are
    /// about, whatever was chosen elsewhere meanwhile.
    pub(crate) fn shown_again(&mut self, cx: &mut Context<Self>) {
        if !self.picked.is_empty() {
            self.tell_session(cx);
        }
    }

    /// What is chosen here.
    pub fn chosen_target(&self) -> Option<nexmap_ground::find::Target> {
        if let Some(room) = self.room.as_ref().and_then(|id| self.outline(id)?.location_id.clone()) {
            return Some(nexmap_ground::find::Target::Room(room));
        }
        let [one] = self.picked.as_slice() else { return None };
        Some(nexmap_ground::find::Target::Thing(self.spot(one)?.what.clone()))
    }

    // ---- for tests ------------------------------------------------------------------

    pub fn floor(&self) -> Option<&Id> {
        self.plan.as_ref()
    }

    /// What is asked about rooms.
    pub fn offer_words(&self) -> Option<String> {
        self.offered().map(|(words, _)| words)
    }

    /// The name of what is in the hand.
    pub fn in_hand(&self) -> Option<String> {
        self.hand.as_ref().map(|_| self.held_name())
    }

    /// Looks from somewhere else, for tests.
    pub fn look_from(&mut self, at: (f64, f64), cx: &mut Context<Self>) {
        (self.eye.at, self.fits) = (at, false);
        cx.notify();
    }

    pub fn picked(&self) -> &[Id] {
        &self.picked
    }

    pub fn chosen_room(&self) -> Option<&Id> {
        self.room.as_ref()
    }

    /// Where the arrow keys have brought the cross.
    pub fn cross(&self) -> Option<Place> {
        self.cross
    }

    pub fn tool(&self) -> Tool {
        self.tool
    }

    /// What is said at the foot of the drawing.
    pub fn words(&self) -> Option<SharedString> {
        self.said.as_ref().map(|s| s.text.clone())
    }

    /// What is in the hand.
    pub fn holding(&self) -> Option<&SpotThing> {
        self.hand.as_ref().map(|h| &h.what)
    }

    pub fn laid(&self) -> Ref<'_, lay::Laid> {
        Ref::map(self.kept.borrow(), Kept::laid)
    }
}

/// What to ask about where a thing stands now, if anything.
pub(super) fn offer_of(doc: &Document, what: &SpotThing) -> Option<Offer> {
    let spot = doc.spot_of(what)?;
    Some(placing::offer(doc, what, &spot.floor_plan_id, spot.at())).filter(|o| *o != Offer::Nothing)
}

/// The place after or before `at` among `many`, and from outside the first or the last.
fn next_of(at: Option<usize>, back: bool, many: usize) -> Option<usize> {
    let next = match (at, back) {
        (None, false) => 0,
        (None, true) => many.checked_sub(1)?,
        (Some(i), false) => i + 1,
        (Some(i), true) => i.checked_sub(1)?,
    };
    (next < many).then_some(next)
}
