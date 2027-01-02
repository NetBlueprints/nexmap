//! The state of the rack designer and everything it can do. How it looks is in
//! the modules beside this one.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{
    component::{
        input::{InputEvent, InputState},
        menu::PopupMenu,
    },
    *,
};
use nexmap_engine::LengthUnit;
use nexmap_ground::find::Target as Standing;
use nexmap_model::{Device, Document, Id, Point, PortRef, RackCable, Rect};
use nexmap_rack::{
    Feed, Side, Width,
    cabling::{DEFAULT_COLOUR, Plug, settle_ends},
    catalogue::Gear,
    faceplate::Detail,
    gear::{is_cable_manager, is_pdu},
    layout::{Shown, unit_at},
    placement::{Fixing, Landing, Load, Slot, Space, height_of, mount_new, place, shift, unmount},
    trace::{TraceEnd, Wiring},
};

use super::{
    areas::{Card, Covers},
    connect::{Moving, Run},
    dialogs::Dialog,
    floor::{Faces, Floor, Hit, Work},
    inspector::{Field, Fields},
    notes::Writing,
    onto::Offer,
    paint::{Ghost, Lit, Traced},
    rooms::{Later, Renaming},
    schedules::Table,
    slides::Slides,
};
use crate::{
    audio::{self, Sound},
    editor::{Event, Session, Viewport},
    helps::{Helps, HelpsEvent, Showing},
    motion::Motion,
    store::{Changed, Store},
    ui::{Tone, mid_sentence},
    watch::{Note, Watcher},
};

/// Something the rest of the app takes care of.
#[derive(Clone, Debug, PartialEq)]
pub enum RackEvent {
    /// Leave the project for the home screen.
    GoHome,
    Save,
    /// Back to the diagram, from a side with no racks on it.
    GoBack,
    /// Show one device in the network diagram.
    ShowOnDiagram(Id),
    /// Show where a device, a rack or a room stands.
    ShowOnFloor(Standing),
    /// Open the ports and parts of one device.
    EditPorts(Id),
    /// Hand off one rack, or all of them: the drawing, or the list that is open.
    Export {
        rack: Option<Id>,
        list: Option<Schedule>,
    },
    /// Hand off one area, or the racks that have none.
    ExportArea {
        place: Option<Id>,
        list: Option<Schedule>,
    },
}

/// What the colours on the gear stand for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lens {
    #[default]
    Material,
    Status,
    Owner,
    Feed,
}

/// The lists for the person doing the work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Schedule {
    Cables,
    Cords,
    Sources,
    Materials,
    /// Every area with what it holds.
    Areas,
    /// The cables that run from one area to another.
    Between,
    /// What is drawn on the diagram against what is patched here.
    Compare,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tab {
    #[default]
    Details,
    Checks,
}

/// Something on its way into a rack.
#[derive(Clone, Debug)]
pub(super) enum What {
    Gear(&'static Gear),
    Device(Id),
}

impl PartialEq for What {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Gear(a), Self::Gear(b)) => a.key == b.key,
            (Self::Device(a), Self::Device(b)) => a == b,
            _ => false,
        }
    }
}

pub(super) struct Placing {
    pub what: What,
    pub width: Width,
    pub lit: Rc<Lit>,
    pub ghosts: Vec<Ghost>,
    /// Units between the bottom of the gear and where it was grabbed.
    grab: i32,
}

#[derive(Clone, Debug, Default)]
pub(super) enum Gesture {
    #[default]
    None,
    Pan {
        last: Point,
    },
    /// Pressed on something, but not moved far enough to be a drag yet.
    Press {
        from: Point,
        hit: Option<Hit>,
    },
    /// Gear in the hand, from a rack or from the library.
    Carry,
    /// Pressed on the library, in window coordinates.
    Library {
        from: gpui_kit::Point<Pixels>,
    },
    Cable {
        from: PortRef,
        to: Point,
        /// Set when an end of a cable is being moved instead of a new one drawn.
        moving: Option<Moving>,
    },
    /// A rack in the hand, held `grab` from its corner, and where it is let go: the place
    /// in the row of its area, and the rack it goes before.
    Rack {
        rack: usize,
        grab: Point,
        to: Point,
    },
    /// A whole area, on its way along the row.
    Area {
        area: usize,
        to: Point,
    },
    /// A note in the hand, held `grab` from its corner, or by its right edge.
    Note {
        id: Id,
        grab: Point,
        widen: bool,
        /// Its box before, in the file, to tell whether anything has moved.
        was: Rect,
    },
    Marquee {
        from: Point,
        to: Point,
        add: bool,
        /// Chooses racks rather than gear.
        racks: bool,
    },
}

/// What each colour stands for, with how many devices have it.
pub(super) type Legend = Vec<(Hsla, SharedString, usize)>;

/// What the stage is showing, shared with the element that draws it.
pub(super) struct Camera {
    pub view: Viewport,
    pub bounds: Bounds<Pixels>,
    pub detail: Detail,
    /// Keeps everything in view until the person moves it.
    pub auto: bool,
    /// A move that is under way: where from, where to, and since when.
    pub glide: Option<(Viewport, Viewport, Instant)>,
}

pub(super) struct Notice {
    pub text: SharedString,
    pub tone: Tone,
    /// The state of the design it can take back. After another change its button would undo
    /// something else.
    pub undo: Option<u64>,
    pub offer: Option<Instead>,
}

/// What the message about a cable has a button for.
pub(super) enum Instead {
    /// A panel to wire front to back, how many of its ports are not, and the cable that waits
    /// for it. It stays until something is done.
    Wire(Id, usize, Waiting),
    /// A cable from a room that goes to the front of a panel after all.
    InFront(Waiting),
    /// The VLANs and the note of a port that a cable has left, for the one it is in now.
    Bring(Box<nexmap_rack::moves::Went>),
}

/// A cable that could not go where it was meant to.
#[derive(Clone)]
pub(super) enum Waiting {
    Nothing,
    Join(PortRef, PortRef),
    Move(Moving, PortRef),
}

/// One run, end to end, in words.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Readout {
    pub steps: Vec<(SharedString, SharedString)>,
    pub cables: usize,
    pub feet: f64,
    /// Cables whose length nobody has said. Without a word of them the sum would pass for all of it.
    pub unmeasured: usize,
    pub complete: bool,
    pub end: SharedString,
}

impl Readout {
    /// How many cables there are, and how long they are together.
    pub fn sum(&self, unit: LengthUnit) -> String {
        let cables = if self.cables == 1 { "1 cable".into() } else { format!("{} cables", self.cables) };
        match self.unmeasured {
            0 => format!("{cables} · {}", unit.text(self.feet)),
            n if n == self.cables => format!("{cables} · length not known"),
            n => format!("{cables} · {} and {n} not known", unit.text(self.feet)),
        }
    }
}

/// The rack designer. It shares its [`Session`] with the network editor.
pub struct RackDesigner {
    pub(super) session: Entity<Session>,
    /// The project is only racks, so nothing here talks of a diagram.
    pub(super) alone: bool,
    /// What the shell says about saving, when it knows more than "not saved yet".
    pub(super) save_note: Option<(Tone, SharedString)>,
    pub(super) floor: Rc<Floor>,
    pub(super) work: Option<Rc<Work>>,
    /// The state of the design that was worked out last.
    thought_of: Option<u64>,
    /// The tasks that go with the design.
    pub(super) tasks: Option<Entity<Watcher>>,
    /// The word about a task that was just made or done.
    pub(super) task_note: Option<Entity<Note>>,
    thinking: Task<()>,

    pub(super) camera: Rc<RefCell<Camera>>,
    /// How tall what stands in the lower left corner is, without the words about a run.
    pub(super) corner_tall: Rc<Cell<f32>>,
    /// How wide the tools at the other corner are.
    pub(super) tools_wide: Rc<Cell<f32>>,
    pub(super) faces: Rc<RefCell<Faces>>,
    pub(super) single: bool,
    /// The areas that are closed, and the empty ones made here.
    pub(super) shown: Shown,
    /// The one area that is looked at, by its place.
    pub(super) zone: Option<Option<Id>>,
    /// The area whose details show.
    pub(super) area: Option<Option<Id>>,
    /// The areas in the overview, while it shows.
    pub(super) cards: Option<Vec<Card>>,
    /// Everything fits on the stage, however small it gets.
    pub(super) whole: bool,
    pub(super) side: Side,
    pub(super) rack: Option<Id>,
    /// Racks chosen by their names, to be moved or changed together.
    pub(super) picked: Vec<Id>,
    /// A name being changed where it stands.
    pub(super) renaming: Option<Renaming>,
    /// The menu that is open on the stage, and where.
    pub(super) popup: Option<(gpui_kit::Point<Pixels>, Entity<PopupMenu>, Subscription)>,
    /// A press of the right button that has not become a drag.
    pub(super) right: Option<gpui_kit::Point<Pixels>>,
    pub(super) later: Option<Later>,
    /// Stores what is being typed after a pause.
    pub(super) pausing: Task<()>,
    /// A press began here. The second of a double click that opened this design is not one of its own.
    pub(super) pressed_here: bool,
    /// The room without a rack that gear in the hand is over.
    pub(super) aimed: Option<usize>,
    /// The list of rooms comes back once what was opened from it is done.
    pub(super) listing: bool,
    pub(super) cable: Option<Id>,
    /// Those that are chosen together with that one.
    pub(super) beside: Vec<Id>,
    pub(super) gesture: Gesture,
    pub(super) hover: Option<Hit>,
    pub(super) pointer: gpui_kit::Point<Pixels>,
    pub(super) space_held: bool,
    pub(super) placing: Option<Placing>,
    /// The selection when a move began, which travels together.
    pub(super) carried: Vec<Id>,
    /// The first end of a cable, picked from a list or the keyboard.
    pub(super) cable_from: Option<PortRef>,
    /// The port a cable began at because somebody pressed gear and not a port. Where the cable
    /// goes may ask for another one of that gear.
    pub(super) start_found: Option<PortRef>,
    /// The end of a cable that the next port chosen is for.
    pub(super) moving: Option<Moving>,
    pub(super) cable_tool: bool,
    /// Gear without ports as it will be once a cable goes to it. They get theirs in the step
    /// that adds the cable.
    pub(super) outfits: RefCell<HashMap<Id, Device>>,
    /// The cable just made, with the pairs that could follow it.
    pub(super) run: Option<Run>,
    /// The chosen note on the rack's drawing.
    pub(super) note: Option<Id>,
    pub(super) writing: Option<Writing>,
    pub(super) offer: Entity<Offer>,
    pub(super) cable_colour: SharedString,
    /// The one kind of cable the lists are about, if one is picked.
    pub(super) listed: Option<nexmap_engine::fit::cable::Family>,
    /// That colour was chosen for the next cables, whatever their kind.
    pub(super) own_colour: bool,
    /// How many cables were made last, for the label of the next.
    pub(super) made: usize,
    /// Kinds of gear that got their usual ports and were told of, which is news once.
    pub(super) outfitted: Vec<nexmap_model::DeviceType>,
    /// The question what goes in between two ports.
    pub(super) asking: Option<super::between::Asking>,
    pub(super) deciding: Option<super::moves::Deciding>,
    pub(super) trace: Option<(Rc<Traced>, Readout, Instant)>,
    pub(super) failure: Option<(Feed, Instant)>,
    /// What would help most, and the change it shows on the racks.
    pub(crate) helps: Entity<Helps>,
    pub(super) proposed: Showing,
    /// Gear on the last bit of its way.
    pub(super) slides: Slides,
    pub(super) lens: Lens,
    pub(super) names: bool,
    pub(super) cables: bool,
    /// Which kinds of cable show, and in what colours.
    pub(super) kinds: Rc<super::kinds::Kinds>,
    /// The key of the kinds is open.
    pub(super) kinds_open: bool,
    /// The racks in the round.
    pub(super) space: super::space::Space,

    /// `None` follows the width of the window.
    pub(super) library_open: Option<bool>,
    pub(super) inspector_open: Option<bool>,
    pub(super) tab: Tab,
    /// The row of rack names.
    pub(super) tabs: ScrollHandle,
    pub(super) schedule: Option<Schedule>,
    pub(super) every_rack: bool,
    /// The lists cover the area of the rack rather than the rack.
    pub(super) whole_area: bool,
    pub(super) table: Option<Rc<Table>>,
    pub(super) stock: super::materials::Stock,
    pub(super) dialog: Option<Dialog>,
    pub(super) dialog_focus: FocusHandle,
    pub(super) notice: Option<Notice>,
    pub(super) notice_over: Task<()>,

    pub(super) search: Entity<InputState>,
    /// Parts of the gear library that are closed.
    pub(super) folded: Vec<nexmap_rack::catalogue::Group>,
    pub(super) find: Entity<InputState>,
    pub(super) found: Vec<nexmap_rack::search::Found>,
    pub(super) found_at: usize,
    finding: Task<()>,
    pub(super) fields: Fields,
    /// The field the keyboard came to, until it is in sight.
    pub(super) unseen: Rc<Cell<Option<Field>>>,
    pub(super) details: ScrollHandle,
    /// What the lengths of cables are shown and typed in.
    pub(super) unit: LengthUnit,

    pub(super) focus: FocusHandle,
    /// Where the whole screen is in the window, as of the last frame.
    pub(super) root: Rc<Cell<Bounds<Pixels>>>,
    _events: Vec<Subscription>,
}

impl EventEmitter<RackEvent> for RackDesigner {}

impl Focusable for RackDesigner {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl RackDesigner {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search gear"));
        let find = cx.new(|cx| InputState::new(window, cx).placeholder("Find in the racks"));
        let helps = cx.new(|cx| Helps::new(session.clone(), nexmap_advice::Scope::Racks, cx));
        let events = vec![
            cx.subscribe_in(&helps, window, |this, _, event, window, cx| {
                match event {
                    HelpsEvent::Show { shown, bring } => this.propose(shown.clone(), *bring, cx),
                    HelpsEvent::Closed if this.helps.focus_handle(cx).is_focused(window) => {
                        this.focus.focus(window, cx);
                    }
                    HelpsEvent::Closed => {}
                }
                cx.notify();
            }),
            cx.subscribe_in(&session, window, |this, _, event: &Event, window, cx| match event {
                Event::Edited => {
                    this.edited(cx);
                    this.say_aside(cx);
                }
                Event::SelectionChanged => this.selection_changed(window, cx),
                Event::Notice(notice) if notice.refused => this.refuse(notice.text.clone(), cx),
                Event::Notice(notice) if notice.remark => this.say(notice.text.clone(), Tone::Info, cx),
                Event::Notice(notice) => this.say_done(notice.text.clone(), cx),
                // These are for the diagram.
                Event::Reveal(_)
                | Event::Propose(_)
                | Event::Outgrown
                | Event::Veiled
                | Event::Going { .. } => {}
            }),
            cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&find, window, |this, _, event: &InputEvent, _, cx| match event {
                InputEvent::Change => this.search_racks(cx),
                InputEvent::PressEnter { shift, .. } => this.next_match(!shift, cx),
                _ => {}
            }),
        ];
        // A version that is named while the list is open can be counted with at once.
        let events = Store::global(cx)
            .map(|store| {
                cx.subscribe(&store, |this, _, _: &Changed, cx| {
                    if this.open_schedule() == Some(Schedule::Materials) {
                        this.look_up_versions(cx);
                    }
                })
            })
            .into_iter()
            .chain(events)
            .collect::<Vec<_>>();
        let floor = Rc::new(Floor::new(session.read(cx).document()));
        let offer = cx.new(|cx| Offer::new(session.clone(), true, cx));
        let mut this = Self {
            rack: floor.racks.first().cloned(),
            single: is_alone(&floor),
            alone: !nexmap_library::Shape::has_network(&floor.document),
            save_note: None,
            session,
            floor,
            work: None,
            thought_of: None,
            tasks: None,
            task_note: None,
            thinking: Task::ready(()),
            corner_tall: Default::default(),
            tools_wide: Default::default(),
            camera: Rc::new(RefCell::new(Camera {
                view: Viewport::default(),
                bounds: Bounds::default(),
                detail: Detail::Low,
                auto: true,
                glide: None,
            })),
            faces: Rc::default(),
            shown: Shown::default(),
            zone: None,
            area: None,
            whole: false,
            cards: None,
            side: Side::Front,
            cable: None,
            picked: Vec::new(),
            beside: Vec::new(),
            renaming: None,
            popup: None,
            right: None,
            later: None,
            pausing: Task::ready(()),
            pressed_here: false,
            aimed: None,
            listing: false,
            gesture: Gesture::None,
            hover: None,
            pointer: Default::default(),
            space_held: false,
            placing: None,
            carried: Vec::new(),
            cable_from: None,
            start_found: None,
            moving: None,
            cable_tool: false,
            outfits: RefCell::default(),
            run: None,
            note: None,
            writing: None,
            offer,
            cable_colour: DEFAULT_COLOUR.into(),
            listed: None,
            own_colour: false,
            made: 0,
            outfitted: Vec::new(),
            asking: None,
            deciding: None,
            trace: None,
            failure: None,
            helps,
            proposed: Showing::default(),
            slides: Slides::default(),
            lens: Lens::Material,
            names: true,
            cables: true,
            kinds: Rc::default(),
            kinds_open: false,
            space: Default::default(),
            library_open: None,
            inspector_open: None,
            tab: Tab::Details,
            tabs: ScrollHandle::new(),
            schedule: None,
            every_rack: false,
            whole_area: false,
            table: None,
            stock: Default::default(),
            dialog: None,
            dialog_focus: cx.focus_handle(),
            notice: None,
            notice_over: Task::ready(()),
            search,
            // Few racks hold any, and it is one press away.
            folded: vec![nexmap_rack::catalogue::Group::Telecom],
            find,
            found: Vec::new(),
            found_at: 0,
            finding: Task::ready(()),
            fields: Fields::default(),
            unseen: Rc::default(),
            details: ScrollHandle::new(),
            unit: crate::settings::length_unit(cx),
            focus: cx.focus_handle(),
            root: Rc::default(),
            _events: events,
        };
        this.sync_kinds(cx);
        crate::settings::observe(cx, |this, cx| {
            this.sync_kinds(cx);
            let unit = crate::settings::length_unit(cx);
            if this.unit != unit {
                // What was typed was typed in the old one.
                this.keep_fields(cx);
                this.unit = unit;
                this.think(cx);
            }
        });
        this.think(cx);
        this
    }

    /// Whether the project is only racks.
    pub fn set_alone(&mut self, alone: bool, cx: &mut Context<Self>) {
        if self.alone != alone {
            self.alone = alone;
            cx.notify();
        }
    }

    pub fn is_alone(&self) -> bool {
        self.alone
    }

    /// Replaces what is said about saving. `None` goes back to working it out.
    pub fn set_save_note(&mut self, note: Option<(Tone, SharedString)>, cx: &mut Context<Self>) {
        self.save_note = note;
        cx.notify();
    }

    // ---- what the document says ------------------------------------------

    pub(super) fn document(&self) -> &Document {
        &self.floor.document
    }

    /// The one selected device, if there is exactly one that still exists.
    pub(super) fn chosen<'a>(&'a self, cx: &'a App) -> Vec<&'a Device> {
        let mut chosen: Vec<&Device> =
            self.session.read(cx).selection().iter().filter_map(|id| self.floor.device(id)).collect();
        chosen.sort_by(|a, b| a.rack_id.cmp(&b.rack_id).then(b.ru.cmp(&a.ru)).then(a.id.cmp(&b.id)));
        chosen
    }

    /// The rack or the room that is chosen, as something that stands on a floor.
    pub fn stands(&self) -> Option<Standing> {
        if let Some(room) = &self.area {
            return Some(Standing::Room(room.clone()?));
        }
        let rack = if self.picked.len() == 1 { self.picked.first() } else { self.rack.as_ref() };
        rack.map(|id| Standing::Thing(nexmap_model::SpotThing::rack(id.clone())))
    }

    pub(super) fn active(&self) -> Option<usize> {
        self.rack.as_ref().and_then(|r| self.floor.place_of(r))
    }

    pub(super) fn edited(&mut self, cx: &mut Context<Self>) {
        let now = self.session.read(cx).editor().revision();
        self.notice.take_if(|n| match n.undo {
            Some(said) => said != now,
            None => n.offer.is_some(),
        });
        let before = self.floor.racks.clone();
        let areas: Vec<_> = self.floor.row.areas.iter().map(|a| a.place.clone()).collect();
        self.shown = self.keep_shown(&areas, self.session.read(cx).document());
        let floor = Rc::new(self.arrange(cx));
        if !self.space.on {
            self.slides.follow(&self.floor, &floor, self.side, cx.background_executor().now());
        }
        self.floor = floor;
        let there = |id: &Id| self.floor.document.racks.contains(id.as_str());
        self.picked.retain(there);
        self.faces.borrow_mut().tidy(&self.floor.document);
        if self.active().is_none() {
            // A rack that has gone gives way to its neighbour.
            let place = self.rack.as_ref().and_then(|r| before.iter().position(|b| b == r)).unwrap_or(0);
            self.rack = self.floor.racks.get(place.min(self.floor.racks.len().saturating_sub(1))).cloned();
        }
        let gone = |place: &Option<Id>| self.floor.area_with(place.as_ref()).is_none();
        if self.zone.as_ref().is_some_and(gone) {
            self.zone = None;
            self.camera.borrow_mut().auto = true;
        }
        if self.area.as_ref().is_some_and(gone) {
            self.area = None;
        }
        if areas != self.floor.row.areas.iter().map(|a| a.place.clone()).collect::<Vec<_>>() {
            self.camera.borrow_mut().auto = true;
        }
        if self.cable.as_ref().is_some_and(|c| !self.document().rack_cables.contains(c.as_str())) {
            self.cable = None;
        }
        self.beside.retain(|c| self.floor.document.rack_cables.contains(c.as_str()));
        if self.note.as_ref().is_some_and(|n| !self.document().objects.contains(n.as_str())) {
            self.note = None;
        }
        if self.moving.as_ref().is_some_and(|m| !self.document().rack_cables.contains(m.cable.as_str())) {
            self.disarm(cx);
        }
        self.check_run();
        // Whatever it asked about has just changed.
        self.asking = None;
        self.deciding.take_if(|d| d.revision != now);
        if matches!(self.dialog, Some(Dialog::Ports(_))) {
            self.read_ports(cx);
        }
        if before != self.floor.racks {
            // A first rack is shown close up; a second one makes a row.
            if before.len() <= 1 {
                self.single = is_alone(&self.floor);
            }
            self.camera.borrow_mut().auto = true;
        }
        self.trace = None;
        self.hover = None;
        if let Some(placing) = &self.placing
            && matches!(&placing.what, What::Device(id) if self.floor.device(id).is_none())
        {
            self.placing = None;
        }
        if let Some(what) = self.placing.as_ref().map(|p| p.what.clone()) {
            let lit = self.light(&what);
            if let Some(placing) = &mut self.placing {
                placing.lit = lit;
            }
        }
        self.draw_overview();
        self.think(cx);
        self.build_room(cx);
        self.search_racks(cx);
        cx.notify();
    }

    fn selection_changed(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.keep_fields(cx);
        let chosen = self.chosen(cx);
        let rack = chosen.first().and_then(|d| d.rack_id.clone());
        if !chosen.is_empty() {
            self.cable = None;
            self.note = None;
            self.area = None;
            self.picked.clear();
            self.tab = Tab::Details;
        }
        if let Some(rack) = rack.filter(|r| self.floor.place_of(r).is_some()) {
            self.go_to_rack(rack, cx);
        }
        cx.notify();
    }

    /// Works out the analysis, the cable paths and any open list on another
    /// thread. A newer change replaces an older one still being worked on.
    pub(super) fn think(&mut self, cx: &mut Context<Self>) {
        let editor = self.session.read(cx).editor();
        let (document, about) = (editor.document().clone(), editor.revision());
        self.thought_of = None;
        let rack = self.rack.clone();
        let (schedule, unit, only) = (self.schedule, self.unit, self.listed);
        let (scope, shown) = (self.scope(), self.closed_now());
        let there = self.session.read(cx).there.clone();
        let work = cx.background_spawn(async move {
            let work = Work::arranged(&document, &shown, rack.as_ref().map(Id::as_str), None);
            let table = schedule.map(|s| Table::new(&document, s, scope.scope(), unit, only, &there));
            (work, table)
        });
        self.thinking = cx.spawn(async move |this, cx| {
            let (work, table) = work.await;
            let _ = this.update(cx, |this, cx| {
                this.work = Some(Rc::new(work));
                this.thought_of = Some(about);
                this.table = table.map(Rc::new);
                this.show_typing();
                cx.notify();
            });
        });
    }

    /// The state of the design that everything here is about. `None` while it is worked out.
    pub fn thought_of(&self) -> Option<u64> {
        self.thought_of
    }

    /// What was worked out about one state of the design, if that is the latest.
    pub fn found_at(&self, revision: u64) -> Option<Rc<Work>> {
        self.work.clone().filter(|_| self.thought_of == Some(revision))
    }

    /// Shows which suggestions are in a task, and the tasks of a device.
    pub fn follow_tasks(&mut self, tasks: Entity<Watcher>, cx: &mut Context<Self>) {
        self._events.push(cx.observe(&tasks, |_, _, cx| cx.notify()));
        self.task_note = Some(cx.new(|cx| Note::new(&tasks, cx)));
        self.helps.update(cx, |helps, cx| helps.follow_tasks(tasks.clone(), cx));
        self.tasks = Some(tasks);
        cx.notify();
    }

    /// What the lists cover.
    pub(super) fn scope(&self) -> Covers {
        let rack = self.rack.clone().filter(|_| !self.every_rack);
        let area = self.active().and_then(|i| self.floor.row.area_of(i)).and_then(|a| self.floor.area(a));
        match (rack, area) {
            (Some(_), Some(area)) if self.whole_area => Covers::Area(area.place.clone()),
            (Some(rack), _) => Covers::Rack(rack),
            (None, _) => Covers::All,
        }
    }

    // ---- saying things ---------------------------------------------------

    pub(super) fn say(&mut self, text: impl Into<SharedString>, tone: Tone, cx: &mut Context<Self>) {
        let text: SharedString = text.into();
        // Long enough to read it.
        let time = Duration::from_secs((text.split_whitespace().count() as u64 / 3).max(6));
        self.notice = Some(Notice { text, tone, undo: None, offer: None });
        self.notice_over = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(time).await;
            let _ = this.update(cx, |this, cx| {
                this.notice = None;
                cx.notify();
            });
        });
        cx.notify();
    }

    /// What the designer says at the foot of the stage. Used by tests.
    pub fn notice_words(&self) -> Option<SharedString> {
        self.notice.as_ref().map(|n| n.text.clone())
    }

    /// Says what an edit did beside what it was for, unless that has been said with it.
    fn say_aside(&mut self, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        let now = session.editor().revision();
        if session.aside().is_some() && self.notice.as_ref().is_none_or(|s| s.undo != Some(now)) {
            self.say_done("", cx);
        }
    }

    pub(super) fn say_done(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let text = self.session.read(cx).with_aside(text);
        self.say(text, Tone::Good, cx);
        let now = self.session.read(cx).editor().revision();
        if let Some(notice) = &mut self.notice {
            notice.undo = Some(now);
        }
    }

    pub(super) fn refuse(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        audio::play(Sound::Error, cx);
        self.say(text, Tone::Warning, cx);
    }

    /// Runs an edit that may fail. A failure changes nothing and is explained.
    pub(super) fn attempt<T, E: std::fmt::Display>(
        &mut self,
        label: &str,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Document) -> Result<T, E>,
    ) -> Option<T> {
        let mut result = None;
        let changed = self.session.update(cx, |session, cx| {
            session.edit(label, cx, |document| {
                let mut next = document.clone();
                let done = edit(&mut next);
                if done.is_ok() {
                    *document = next;
                }
                result = Some(done);
            })
        });
        match result? {
            // A rule the design enforces may have taken the edit back.
            Ok(value) => changed.then_some(value),
            Err(error) => {
                self.refuse(error.to_string(), cx);
                None
            }
        }
    }

    pub(super) fn edit(
        &mut self,
        label: &str,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Document),
    ) -> bool {
        self.session.update(cx, |session, cx| session.edit(label, cx, edit))
    }

    // ---- racks -----------------------------------------------------------

    /// Shows one rack up close, or the whole row.
    pub fn show_single(&mut self, single: bool, cx: &mut Context<Self>) {
        self.single = single;
        self.whole = false;
        self.cards = None;
        self.refit(cx);
        audio::play(Sound::Toggle, cx);
    }

    pub fn is_single(&self) -> bool {
        self.single
    }

    pub fn show_side(&mut self, side: Side, cx: &mut Context<Self>) {
        if self.space.on {
            return self.go_to_side(side, cx);
        }
        if self.side != side {
            self.trace = None;
            self.set_side(side);
            audio::play(Sound::Toggle, cx);
            cx.notify();
        }
    }

    pub(super) fn set_side(&mut self, side: Side) {
        self.side = side;
        self.hover = None;
        if let Some(placing) = &mut self.placing {
            placing.ghosts.clear();
        }
        self.relight();
    }

    pub fn side(&self) -> Side {
        self.side
    }

    /// The rack being looked at.
    pub fn current_rack(&self) -> Option<&Id> {
        self.rack.as_ref()
    }

    /// The rack that is looked at on its own, if one is.
    pub fn close_up(&self) -> Option<&Id> {
        self.rack.as_ref().filter(|_| self.single)
    }

    /// Looks at a rack, and at one device in it if there is one.
    pub fn reveal(&mut self, device: &Id, cx: &mut Context<Self>) {
        let Some(device) = self.floor.device(device).cloned() else { return };
        self.session.update(cx, |s, cx| s.select(HashSet::from([device.id.clone()]), false, cx));
        let racks = &self.document().racks;
        if device.ru.is_none() || device.rack_id.as_ref().is_none_or(|r| !racks.contains(r.as_str())) {
            // No rack shows it, so the details are the only place where it can be seen.
            (self.inspector_open, self.tab) = (Some(true), Tab::Details);
            return cx.notify();
        }
        if let Some(rack) = device.rack_id.clone() {
            self.go_to_rack(rack, cx);
        }
        let slot = Slot::of(&device);
        if self.active().is_some_and(|i| self.floor.seen_at(i, &device, self.side).is_none()) {
            self.show_side(slot.side, cx);
        }
        if self.space.on {
            self.bring_selection_near(cx);
        }
        cx.notify();
    }

    /// Looks at a rack.
    pub fn show_rack(&mut self, rack: Id, cx: &mut Context<Self>) {
        self.clear_selection(cx);
        self.go_to_rack(rack, cx);
    }

    pub(super) fn go_to_rack(&mut self, rack: Id, cx: &mut Context<Self>) {
        self.uncover(&rack, cx);
        if self.rack.as_ref() != Some(&rack) {
            self.keep_fields(cx);
            self.rack = Some(rack);
            if let Some(index) = self.active() {
                // The names of the rooms are among the tabs.
                let rooms = self.floor.row.areas.iter().filter(|a| a.racks.start <= index).count();
                self.tabs.scroll_to_item(index + rooms);
            }
            if self.single {
                self.refit(cx);
            } else if self.space.on {
                self.bring_rack_near(cx);
            } else {
                self.bring_into_view();
            }
            self.think(cx);
            cx.notify();
        }
    }

    /// Moves the row just far enough to show the rack being looked at.
    fn bring_into_view(&mut self) {
        let Some(cabinet) = self.active().and_then(|i| self.floor.cabinet(i)) else { return };
        let mut camera = self.camera.borrow_mut();
        let width = f64::from(camera.bounds.size.width);
        if width <= 0. {
            return;
        }
        let left = camera.view.to_screen(Point { x: cabinet.x, y: 0. }).x;
        let right = left + cabinet.width * camera.view.scale;
        let shift = if left < 24. {
            24. - left
        } else if right > width - 24. {
            (width - 24. - right).max(24. - left)
        } else {
            0.
        };
        camera.view.offset.x += shift;
    }

    pub(super) fn step_rack(&mut self, by: isize, cx: &mut Context<Self>) {
        self.keep_fields(cx);
        // A room without a rack is a stop too, or the keyboard would never get there.
        let areas = &self.floor.row.areas;
        let mut stops: Vec<Result<usize, usize>> = Vec::with_capacity(self.floor.racks.len() + areas.len());
        if areas.is_empty() || self.only().is_some() {
            stops.extend((0..self.floor.racks.len()).map(Ok));
        } else {
            for (i, area) in areas.iter().enumerate() {
                match area.racks.is_empty() {
                    true => stops.push(Err(i)),
                    false => stops.extend(area.racks.clone().map(Ok)),
                }
            }
        }
        let area = self.area.as_ref().and_then(|a| self.floor.area_with(a.as_ref()));
        let at = area.and_then(|i| stops.iter().position(|s| *s == Err(i)));
        let at = at.or_else(|| self.active().and_then(|i| stops.iter().position(|s| *s == Ok(i))));
        let to = at.map_or(0, |at| at as isize + by);
        match usize::try_from(to).ok().and_then(|i| stops.get(i)) {
            Some(Ok(rack)) => {
                let Some(rack) = self.floor.racks.get(*rack).cloned() else { return };
                self.area = None;
                self.picked.clear();
                self.session.update(cx, |s, cx| s.select(HashSet::new(), false, cx));
                self.go_to_rack(rack, cx);
                cx.notify();
            }
            Some(Err(area)) => {
                let place = self.floor.area(*area).and_then(|a| a.place.clone());
                self.go_to_room(place, cx);
            }
            None => {}
        }
    }

    /// Goes back to showing everything.
    pub(super) fn refit(&mut self, cx: &mut Context<Self>) {
        if self.space.on {
            return self.refit_room(cx);
        }
        let mut camera = self.camera.borrow_mut();
        camera.auto = true;
        camera.glide = None;
        if Motion::of(cx).moves() && camera.bounds.size.width > px(0.) {
            let view = camera.view;
            camera.glide = Some((view, view, cx.background_executor().now()));
        }
        drop(camera);
        cx.notify();
    }

    pub(super) fn arrive(&mut self, rack: Id, cx: &mut Context<Self>) {
        self.dialog = None;
        self.listing = false;
        self.area = None;
        self.picked.clear();
        audio::play(Sound::Place, cx);
        self.session.update(cx, |s, cx| s.select(HashSet::new(), false, cx));
        // The document is only read again when the edit's event arrives.
        self.edited(cx);
        self.uncover(&rack, cx);
        self.rack = Some(rack);
        self.refit(cx);
        self.think(cx);
    }

    /// Deletes the rack being looked at. Its gear waits under Unplaced gear.
    pub fn delete_current_rack(&mut self, cx: &mut Context<Self>) {
        self.delete_racks(self.rack.clone().into_iter().collect(), cx);
    }

    /// Moves the rack one place along the row.
    pub(super) fn move_rack(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(at) = self.active() else { return };
        let Some(to) = at.checked_add_signed(by).filter(|to| *to < self.floor.racks.len()) else { return };
        let mut racks = self.floor.racks.clone();
        // Past the edge of its area it would only come back.
        if self.floor.row.area_of(at) != self.floor.row.area_of(to) {
            return self.say("It is at the edge of its room. Drag it, or choose its room.", Tone::Info, cx);
        }
        racks.swap(at, to);
        self.edit("Move rack", cx, |d| {
            for (i, id) in racks.iter().enumerate() {
                d.racks.update(id.as_str(), |r| r.order = Some(i as f64));
            }
        });
    }

    // ---- placing gear ----------------------------------------------------

    fn load(&self, what: &What) -> Option<Load> {
        match what {
            What::Gear(gear) => Some(Load::of_gear(gear)),
            What::Device(id) => {
                let device = self.floor.device(id)?;
                let mut load = Load::of_device(self.document(), device);
                // Full-height gear that waits outside a rack fits the next one.
                load.full_height |= device.rack_id.is_none()
                    && load.slot.fixing == Fixing::Rail
                    && load.slot.ru == 1
                    && load.slot.span >= 40;
                Some(load)
            }
        }
    }

    fn space(&self, index: usize) -> Option<Space<'_>> {
        let gear = self.floor.gear.get(index)?.iter().filter_map(|id| self.floor.device(id));
        Some(Space::new(self.floor.rack(index)?, gear))
    }

    /// Which starting units of each rack would take this.
    fn light(&self, what: &What) -> Rc<Lit> {
        let Some(load) = self.load(what) else { return Rc::default() };
        let moving = load.device.as_ref();
        let width = self.placing.as_ref().map_or(load.slot.width, |p| p.width);
        let halves: &[Width] = match (load.slot.fixing, width) {
            (Fixing::Rack, Width::Full) => &[Width::Full],
            _ => &[Width::Left, Width::Right],
        };
        Rc::new(
            (0..self.floor.racks.len())
                .map(|i| {
                    let Some(space) = self.space(i) else { return Vec::new() };
                    let span = if load.full_height { space.height() } else { load.slot.span };
                    (1..=space.height())
                        .map(|ru| {
                            i64::from(ru) + i64::from(span) - 1 <= i64::from(space.height())
                                && halves.iter().any(|&width| {
                                    let slot = Slot { ru, span, width, side: self.side, ..load.slot };
                                    space.fit(&slot, moving).is_ok()
                                })
                        })
                        .collect()
                })
                .collect(),
        )
    }

    fn relight(&mut self) {
        if let Some(what) = self.placing.as_ref().map(|p| p.what.clone()) {
            let lit = self.light(&what);
            if let Some(placing) = &mut self.placing {
                placing.lit = lit;
            }
        }
    }

    /// Takes something in hand. The slots that take it light up.
    pub(super) fn arm(&mut self, what: What, grab: i32, cx: &mut Context<Self>) {
        let Some(load) = self.load(&what) else { return };
        self.cable_from = None;
        self.moving = None;
        self.placing = Some(Placing {
            width: load.slot.width,
            what: what.clone(),
            lit: Rc::default(),
            ghosts: Vec::new(),
            grab,
        });
        let power_strip = match &what {
            What::Gear(gear) => gear.rail && !gear.cable_manager,
            What::Device(id) => self
                .floor
                .device(id)
                .is_some_and(|d| is_pdu(d) && !is_cable_manager(d) && d.rack_id.is_none()),
        };
        if power_strip && self.side == Side::Front {
            self.show_side(Side::Rear, cx);
            self.say("Power strips hang on the rear rails, so this is the rear view.", Tone::Info, cx);
        }
        self.relight();
        cx.notify();
    }

    /// Takes a piece of gear from the library in hand, by its catalogue key.
    pub fn pick_gear(&mut self, key: &str, cx: &mut Context<Self>) {
        self.carried.clear();
        if let Some(gear) = nexmap_rack::catalogue::gear(key) {
            self.arm(What::Gear(gear), 0, cx);
        }
    }

    pub(super) fn disarm(&mut self, cx: &mut Context<Self>) {
        // What to do next with the cable goes with it.
        let next = self.next_words().map(|words| format!("{words}."));
        if next.is_some_and(|next| self.notice.as_ref().is_some_and(|n| n.text.as_ref() == next)) {
            self.notice = None;
        }
        self.moving = None;
        if self.placing.take().is_some() | self.cable_from.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn set_width(&mut self, width: Width, cx: &mut Context<Self>) {
        if let Some(placing) = &mut self.placing {
            placing.width = width;
            placing.ghosts.clear();
            self.relight();
            cx.notify();
        }
    }

    /// Where gear in hand would land in a rack when aimed at a unit.
    fn land(&self, placing: &Placing, index: usize, ru: i32, left: bool) -> Option<Landing> {
        let mut load = self.load(&placing.what)?;
        let space = self.space(index)?;
        let half = if left { Width::Left } else { Width::Right };
        if load.slot.fixing == Fixing::Rail {
            let span = if load.full_height { space.height() } else { load.slot.span };
            let slot = Slot { ru, span, side: self.side, width: half, ..load.slot };
            if let Some(found) = space.nearest_free_rail(&slot, ru, load.device.as_ref()) {
                return Some(Landing {
                    rack: space.rack.id.clone(),
                    slot: found,
                    fits: true,
                    in_the_way: None,
                    label: format!("{} → {}", load.label, found.describe()),
                });
            }
        }
        load.slot.width = if placing.width == Width::Full { Width::Full } else { half };
        Some(load.land(&space, self.side, ru))
    }

    /// Aims gear in hand at a point on the floor.
    pub(super) fn aim_at(&mut self, at: Option<Point>, cx: &mut Context<Self>) {
        let Some(placing) = &self.placing else { return };
        let index = at.and_then(|p| {
            self.floor
                .row
                .cabinets
                .iter()
                .position(|c| !c.hidden && p.x >= c.rect.x && p.x <= c.rect.x + c.rect.width)
        });
        let index = index.filter(|i| self.sees(*i));
        // A room without a rack offers one instead.
        let areas = self.floor.row.areas.iter();
        let aimed = at.filter(|_| index.is_none()).and_then(|p| {
            let over = |a: &nexmap_rack::layout::Zone| p.x >= a.rect.x && p.x <= a.rect.x + a.rect.width;
            areas.clone().position(|a| a.racks.is_empty() && over(a))
        });
        let ghosts = match (index, at) {
            (Some(index), Some(at)) => {
                let (Some(rack), Some(cabinet)) = (self.floor.rack(index), self.floor.cabinet(index)) else {
                    return;
                };
                let ru = unit_at(rack, at.y - cabinet.y).saturating_sub(placing.grab);
                self.ghosts(placing, index, ru, at.x < cabinet.x + cabinet.width / 2.)
            }
            _ => Vec::new(),
        };
        if self.aimed != aimed {
            self.aimed = aimed;
            cx.notify();
        }
        self.show_ghosts(ghosts, cx);
    }

    fn show_ghosts(&mut self, ghosts: Vec<Ghost>, cx: &mut Context<Self>) {
        let Some(placing) = &mut self.placing else { return };
        if placing.ghosts != ghosts {
            if ghosts.iter().any(|g| g.fits) {
                audio::play(Sound::Snap, cx);
            }
            placing.ghosts = ghosts;
            cx.notify();
        }
    }

    fn ghosts(&self, placing: &Placing, index: usize, ru: i32, left: bool) -> Vec<Ghost> {
        let Some(landing) = self.land(placing, index, ru, left) else { return Vec::new() };
        let mut ghosts = vec![Ghost {
            rack: index,
            slot: landing.slot,
            fits: landing.fits,
            label: landing.label.into(),
            reason: landing.in_the_way.map(|b| b.to_string().into()),
        }];
        // Others that are selected come along, keeping their distance.
        if let What::Device(grabbed) = &placing.what
            && let Some(lead) = self.floor.device(grabbed)
        {
            let by = landing.slot.ru.saturating_sub(Slot::of(lead).ru);
            for id in self.companions(grabbed) {
                if let Some(device) = self.floor.device(&id) {
                    let slot = Slot::of(device);
                    let slot = Slot { ru: slot.ru.saturating_add(by), ..slot };
                    ghosts.push(Ghost {
                        rack: index,
                        slot,
                        fits: landing.fits,
                        label: device.name.clone().into(),
                        reason: None,
                    });
                }
            }
        }
        ghosts
    }

    /// Selected gear in the same rack that moves along with one unit.
    fn companions(&self, lead: &Id) -> Vec<Id> {
        let Some(rack) = self.floor.device(lead).and_then(|d| d.rack_id.clone()) else { return Vec::new() };
        self.carried
            .iter()
            .filter(|id| *id != lead)
            .filter(|id| self.floor.device(id).is_some_and(|d| d.rack_id.as_ref() == Some(&rack)))
            .cloned()
            .collect()
    }

    /// Puts down what is in hand. Returns whether it went into a rack.
    pub(super) fn put_down(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(placing) = self.placing.take() else { return false };
        cx.notify();
        if let Some(area) = self.aimed.take() {
            let room = self.floor.area(area).and_then(|a| a.place.clone());
            self.later = Some(Later::Offer(room, placing.what));
            return true;
        }
        let Some(ghost) = placing.ghosts.first().cloned() else { return false };
        if !ghost.fits {
            let why = ghost.reason.clone().unwrap_or_else(|| ghost.label.clone());
            self.slides.refuse(placing.ghosts, cx.background_executor().now());
            self.refuse(why, cx);
            return false;
        }
        let Some(rack) = self.floor.racks.get(ghost.rack).cloned() else { return false };
        self.slides.put_down = true;
        let done = match &placing.what {
            What::Gear(gear) => self.attempt(&format!("Add {}", mid_sentence(gear.label)), cx, |d| {
                mount_new(d, gear, rack.as_str(), &ghost.slot)
            }),
            What::Device(id) => {
                let others = self.companions(id);
                let same = self.floor.device(id).is_some_and(|d| {
                    d.rack_id.as_ref() == Some(&rack) && Slot::of(d) == ghost.slot && d.ru.is_some()
                });
                if same {
                    self.slides.put_down = false;
                    return false;
                }
                self.attempt("Move", cx, |d| {
                    move_together(d, id, &others, &rack, &ghost.slot).map(|()| id.clone())
                })
            }
        };
        let Some(id) = done else {
            self.slides.put_down = false;
            return false;
        };
        audio::play(Sound::Place, cx);
        if matches!(placing.what, What::Gear(_)) {
            self.edited(cx);
            self.session.update(cx, |s, cx| s.select(HashSet::from([id]), false, cx));
        } else if self.space.on {
            // Many mean to turn the view, and at an angle a move is easy to miss.
            let name = self.floor.device(&id).map(|d| d.name.clone()).unwrap_or_default();
            let (units, side) = (ghost.slot.units(), ghost.slot.side);
            self.say_done(
                format!("Moved {name} to {units}, {side}. To turn the view, drag beside the rack."),
                cx,
            );
        }
        true
    }

    /// Moves the aim by keyboard, starting at the lowest free slot.
    pub(super) fn move_aim(&mut self, units: i32, racks: isize, cx: &mut Context<Self>) {
        let Some(placing) = &self.placing else { return };
        let ghost = placing.ghosts.first();
        let index = ghost.map_or_else(|| self.active().unwrap_or(0), |g| g.rack);
        let to = index.checked_add_signed(racks).filter(|i| *i < self.floor.racks.len()).unwrap_or(index);
        let Some(rack) = self.floor.rack(to) else { return };
        let height = height_of(rack);
        let left = ghost.is_some_and(|g| g.slot.width == Width::Left);
        let ghosts = match ghost {
            None => {
                let ru =
                    placing.lit.get(to).and_then(|l| l.iter().position(|f| *f)).map_or(1, |i| i as i32 + 1);
                self.ghosts(placing, to, ru, left)
            }
            Some(ghost) if units != 0 => {
                // Step on until the landing changes, so taken units are skipped.
                let mut ru = ghost.slot.ru;
                loop {
                    ru += units;
                    if ru < 1 || ru > height {
                        return;
                    }
                    let next = self.ghosts(placing, to, ru, left);
                    let moved = next
                        .first()
                        .is_some_and(|n| n.fits && n.slot.ru.cmp(&ghost.slot.ru) == units.cmp(&0));
                    if moved {
                        break next;
                    }
                }
            }
            Some(ghost) if to == index => self.ghosts(placing, to, ghost.slot.ru, racks < 0),
            Some(ghost) => self.ghosts(placing, to, ghost.slot.ru, left),
        };
        if let Some(rack) = self.floor.racks.get(to).cloned() {
            self.go_to_rack(rack, cx);
        }
        self.show_ghosts(ghosts, cx);
    }

    /// Moves the selection up or down.
    pub(super) fn nudge(&mut self, units: i32, cx: &mut Context<Self>) {
        let chosen = self.session.read(cx).selection().clone();
        if self.attempt("Move", cx, |d| shift(d, &chosen, units)).is_some_and(|n| n > 0) {
            audio::play(Sound::Snap, cx);
        }
    }

    pub(super) fn unmount_selection(&mut self, cx: &mut Context<Self>) {
        let chosen: Vec<Id> = self.chosen(cx).iter().map(|d| d.id.clone()).collect();
        let mut count = 0;
        if self.edit("Take out of the rack", cx, |d| count = unmount(d, &chosen)) {
            audio::play(Sound::Disconnect, cx);
            self.say_done(
                if count == 1 {
                    "Took out 1 device. It is under Unplaced gear.".into()
                } else {
                    format!("Took out {count} devices. They are under Unplaced gear.")
                },
                cx,
            );
        }
    }

    pub(super) fn delete(&mut self, cx: &mut Context<Self>) {
        if self.cable.is_some() {
            let cables = self.chosen_cables();
            self.cable = None;
            let step = if cables.len() == 1 { "Delete cable" } else { "Delete cables" };
            if self.edit(step, cx, |d| {
                for cable in &cables {
                    d.rack_cables.remove(cable.as_str());
                }
            }) {
                audio::play(Sound::Disconnect, cx);
            }
            return;
        }
        if self.chosen(cx).is_empty() && self.note.is_none() && !self.picked.is_empty() {
            return self.delete_racks(self.picked.clone(), cx);
        }
        if let Some(note) = self.note.take() {
            if self.edit("Delete note", cx, |d| {
                d.objects.remove(note.as_str());
            }) {
                audio::play(Sound::Delete, cx);
                self.say_done("Deleted the note.", cx);
            }
            return;
        }
        let what = super::library::with_its_links(self.document(), &self.session.read(cx).deletable());
        let asked = self.session.update(cx, |s, cx| {
            let gone = s.deletable();
            s.takes_services(&gone, false, cx)
        });
        if asked {
            return;
        }
        if self.session.update(cx, |s, cx| s.delete_selection(cx)) {
            audio::play(Sound::Delete, cx);
            self.say_done(format!("Deleted {what}."), cx);
        }
    }

    /// Moves the selection to the next unit above or below.
    pub(super) fn step_selection(&mut self, down: bool, add: bool, cx: &mut Context<Self>) {
        let Some(index) = self.active() else { return };
        let gear: Vec<Id> = self
            .floor
            .top_down(index)
            .into_iter()
            .filter(|d| self.floor.seen_at(index, d, self.side).is_some())
            .map(|d| d.id.clone())
            .collect();
        let chosen = self.session.read(cx).selection();
        let at = gear.iter().position(|id| chosen.contains(id));
        let last = gear.iter().rposition(|id| chosen.contains(id));
        let next = match (at, last, down) {
            (_, Some(last), true) => last + 1,
            (Some(at), _, false) => match at.checked_sub(1) {
                Some(at) => at,
                None => return,
            },
            (None, _, false) => gear.len().saturating_sub(1),
            _ => 0,
        };
        if let Some(id) = gear.get(next).cloned() {
            self.session.update(cx, |s, cx| s.select(HashSet::from([id]), add, cx));
        }
    }

    // ---- cables ----------------------------------------------------------

    /// The design with ports on the gear at these ends that had none.
    pub(super) fn fitted_out<'a>(&self, ends: impl IntoIterator<Item = &'a PortRef>) -> Document {
        let mut document = self.document().clone();
        fit_out(&mut document, &self.outfits.borrow(), ends);
        document
    }

    /// Whether a cable may join two ports, and if not, why.
    pub(super) fn may_connect(&self, a: &PortRef, b: &PortRef) -> Result<(), String> {
        settle_ends(&self.fitted_out([a, b]), a.clone(), b.clone()).map(drop).map_err(|e| e.to_string())
    }

    pub fn connect(&mut self, a: PortRef, b: PortRef, cx: &mut Context<Self>) -> Option<Id> {
        self.cable_from = None;
        self.moving = None;
        let [to_a, to_b] = match settle_ends(&self.fitted_out([&a, &b]), a.clone(), b.clone()) {
            Ok(ends) => ends,
            Err(why) => {
                self.refuse_cable(why, Waiting::Join(a, b), cx);
                return None;
            }
        };
        let made = self.join_pairs(vec![(to_a.clone(), to_b.clone())], String::new(), None, cx)?;
        let cable = made.first()?.clone();
        self.choose_cable(cable.clone(), cx);
        let turned = match (to_a != a, to_b != b) {
            (true, _) => Some((Plug::A, a, to_a, to_b)),
            (_, true) => Some((Plug::B, b, to_b, to_a)),
            _ => None,
        };
        if let Some((plug, meant, end, far)) = turned {
            let words = self.other_side_words(&meant, &end, &far);
            match &mut self.notice {
                Some(notice) => notice.text = format!("{words} {}", notice.text).into(),
                None => self.say_done(words, cx),
            }
            self.offer_front(Moving { cable: cable.clone(), plug, origin: end }, meant, &far);
        }
        if let Some(words) = self.ends_at_a_panel(&cable) {
            match &mut self.notice {
                Some(notice) => notice.text = format!("{} {words}", notice.text).into(),
                None => self.say_done(format!("Connected. {words}"), cx),
            }
        }
        Some(cable)
    }

    /// Looks at a cable, in the rack its first end is in.
    pub fn show_cable(&mut self, cable: Id, cx: &mut Context<Self>) {
        let end = self.document().rack_cables.get(cable.as_str()).map(|c| c.a_end.device_id.clone());
        let rack = end.and_then(|d| self.floor.device(&d)?.rack_id.clone());
        if let Some(rack) = rack {
            self.go_to_rack(rack, cx);
        }
        self.choose_cable(cable, cx);
    }

    pub fn choose_cable(&mut self, cable: Id, cx: &mut Context<Self>) {
        self.keep_fields(cx);
        self.session.update(cx, |s, cx| s.select(HashSet::new(), false, cx));
        let end = self.document().rack_cables.get(cable.as_str()).map(|c| c.a_end.clone());
        self.cable = Some(cable);
        self.beside.clear();
        self.note = None;
        self.area = None;
        self.picked.clear();
        self.tab = Tab::Details;
        if let Some(end) = end {
            self.follow(&end, cx);
        }
        cx.notify();
    }

    /// Picks a port from a list: the first press starts a cable, the second
    /// one finishes it.
    pub(super) fn pick_port(&mut self, port: PortRef, cx: &mut Context<Self>) {
        match self.cable_from.take() {
            Some(from) if from == port => {
                self.moving = None;
                cx.notify();
            }
            Some(from) if self.moving.is_some() => {
                let moving = self.moving.take();
                if moving.as_ref().is_some_and(|m| !self.move_plug(m, port, cx)) {
                    (self.cable_from, self.moving) = (Some(from), moving);
                }
            }
            Some(from) => {
                if self.connect(from.clone(), port, cx).is_none() && self.asking.is_none() {
                    self.cable_from = Some(from);
                }
            }
            None => {
                if let Some(cable) = self.cable_on(&port) {
                    self.choose_cable(cable.id.clone(), cx);
                } else {
                    self.placing = None;
                    // The way of the cable before is not that of this one.
                    self.cable = None;
                    self.unfollow(cx);
                    self.cable_from = Some(port);
                    cx.notify();
                }
            }
        }
    }

    pub(super) fn cable_on(&self, port: &PortRef) -> Option<&RackCable> {
        if !self.floor.cabled.contains(port) {
            return None;
        }
        self.document().rack_cables.iter().find(|c| c.a_end == *port || c.b_end == *port)
    }

    /// "sw-01 Gi1/0/1"
    pub(super) fn port_name(&self, port: &PortRef) -> (SharedString, SharedString) {
        let outfits = self.outfits.borrow();
        let device = self.floor.device(&port.device_id).map(|d| outfits.get(&d.id).unwrap_or(d));
        let device = device.filter(|d| d.interface(port.iface_id.as_str()).is_some());
        let device = device.or_else(|| self.floor.device(&port.device_id));
        let name = device.map_or("missing device".into(), |d| d.name.clone());
        let port = device
            .and_then(|d| d.interface(port.iface_id.as_str()))
            .map_or("missing port".into(), |p| p.name.clone());
        (name.into(), port.into())
    }

    /// Follows the run through a port, both ways, and lights it up.
    pub(super) fn follow(&mut self, port: &PortRef, cx: &mut Context<Self>) {
        let document = self.floor.document.clone();
        let wiring = Wiring::around(&document, port);
        let (behind, onward, bad) = wiring.whole(port);
        let back = behind.as_ref().map(|t| t.hops.iter().rev().collect::<Vec<_>>()).unwrap_or_default();
        let hops: Vec<_> = back.into_iter().chain(&onward.hops).collect();
        let mut cables: Vec<Id> =
            behind.iter().flat_map(|t| t.cables().cloned().collect::<Vec<_>>().into_iter().rev()).collect();
        cables.extend(onward.cables().cloned());
        if cables.is_empty() {
            self.unfollow(cx);
            return;
        }
        let traced = Traced { cables, ports: hops.iter().map(|h| h.port.clone()).collect() };
        if self.trace.as_ref().is_some_and(|(t, ..)| t.cables == traced.cables) {
            return;
        }
        let known: Vec<f64> = traced
            .cables
            .iter()
            .filter_map(|c| document.rack_cables.get(c.as_str())?.length_ft)
            .filter(|l| l.is_finite())
            .collect();
        let readout = Readout {
            steps: hops.iter().map(|h| self.port_name(&h.port)).collect(),
            cables: traced.cables.len(),
            feet: known.iter().sum(),
            unmeasured: traced.cables.len() - known.len(),
            complete: bad.is_none(),
            end: bad.unwrap_or(TraceEnd::Reached).explain().into(),
        };
        self.trace = Some((Rc::new(traced), readout, cx.background_executor().now()));
        cx.notify();
    }

    /// The cables of the run that is lit, in the order a signal passes them.
    pub fn lit_run(&self) -> &[Id] {
        self.trace.as_ref().map_or(&[], |(run, ..)| &run.cables)
    }

    pub(super) fn unfollow(&mut self, cx: &mut Context<Self>) {
        if self.trace.take().is_some() {
            cx.notify();
        }
    }

    // ---- power -----------------------------------------------------------

    /// Shows what happens when a feed fails. The same feed again brings it back.
    pub fn fail_feed(&mut self, feed: Option<Feed>, cx: &mut Context<Self>) {
        let next = feed.filter(|f| self.failure.is_none_or(|(now, _)| now != *f));
        audio::play(if next.is_some() { Sound::Fail } else { Sound::Recover }, cx);
        if next.is_some() {
            crate::notes::asked(cx);
        }
        self.failure = next.map(|f| (f, cx.background_executor().now()));
        cx.notify();
    }

    pub fn failed_feed(&self) -> Option<Feed> {
        self.failure.map(|(feed, _)| feed)
    }

    // ---- finding ---------------------------------------------------------

    fn search_racks(&mut self, cx: &mut Context<Self>) {
        let text = self.find.read(cx).value().to_string();
        if text.trim().is_empty() {
            self.finding = Task::ready(());
            if !self.found.is_empty() {
                self.found.clear();
                cx.notify();
            }
            return;
        }
        let document = self.document().clone();
        let search = cx.background_spawn(async move { nexmap_rack::search::find(&document, &text) });
        self.finding = cx.spawn(async move |this, cx| {
            let found = search.await;
            let _ = this.update(cx, |this, cx| {
                if this.found != found {
                    this.found = found;
                    this.found_at = usize::MAX;
                }
                cx.notify();
            });
        });
    }

    pub(super) fn next_match(&mut self, forward: bool, cx: &mut Context<Self>) {
        let count = self.found.len();
        if count == 0 {
            return;
        }
        self.found_at = match (self.found_at, forward) {
            (usize::MAX, true) => 0,
            (usize::MAX | 0, false) => count - 1,
            (at, true) => (at + 1) % count,
            (at, false) => (at - 1).min(count - 1),
        };
        if let Some(found) = self.found.get(self.found_at).cloned() {
            self.reveal(&found.device, cx);
            if let Some(cable) = found.cable {
                self.choose_cable(cable, cx);
            }
        }
    }

    // ---- counting --------------------------------------------------------

    /// A colour for each device, and the key to them.
    pub(super) fn tints(&self, cx: &App) -> (HashMap<Id, Hsla>, Legend) {
        use nexmap_model::{Lifecycle, PowerFeed};
        let mut groups: Vec<(SharedString, Option<Hsla>, Vec<Id>)> = Vec::new();
        let mut add =
            |name: SharedString, colour: Option<Hsla>, id: &Id| match groups.iter_mut().find(|g| g.0 == name)
            {
                Some(group) => group.2.push(id.clone()),
                None => groups.push((name, colour, vec![id.clone()])),
            };
        let gear = self.floor.gear.iter().flatten().filter_map(|id| self.floor.device(id));
        for device in gear {
            match self.lens {
                Lens::Material => return Default::default(),
                Lens::Status => {
                    let (name, tone) = match &device.status {
                        None => ("Not set", Tone::Neutral),
                        Some(Lifecycle::Active) => ("Active", Tone::Good),
                        Some(Lifecycle::Planned) => ("Planned", Tone::Info),
                        Some(Lifecycle::Maintenance) => ("Maintenance", Tone::Warning),
                        Some(Lifecycle::Decommissioned) => ("Decommissioned", Tone::Bad),
                        Some(_) => ("Something else", Tone::Neutral),
                    };
                    add(name.into(), Some(tone.colour(cx)), &device.id);
                }
                Lens::Owner => {
                    let owner = device.owner.as_deref().map(str::trim).filter(|o| !o.is_empty());
                    add(owner.unwrap_or("No owner").to_owned().into(), None, &device.id);
                }
                Lens::Feed => {
                    let powered = nexmap_rack::gear::needs_power_cord(device)
                        || device.device_type == nexmap_model::DeviceType::Ups;
                    if powered {
                        let (name, place) = match device.power_feed {
                            Some(PowerFeed::B) => ("Feed B", 1),
                            Some(PowerFeed::Both) => ("Feeds A and B", 2),
                            _ => ("Feed A", 0),
                        };
                        add(name.into(), super::palette::series(place, cx), &device.id);
                    }
                }
            }
        }
        if self.lens == Lens::Owner {
            groups.sort_by(|a, b| {
                (a.0 == "No owner")
                    .cmp(&(b.0 == "No owner"))
                    .then(b.2.len().cmp(&a.2.len()))
                    .then(a.0.cmp(&b.0))
            });
            let muted = Tone::Neutral.colour(cx);
            let mut rest = Vec::new();
            for (i, group) in groups.iter_mut().enumerate() {
                group.1 = Some(if group.0 == "No owner" {
                    muted
                } else {
                    super::palette::series(i, cx).unwrap_or(muted)
                });
                if i >= 8 && group.0 != "No owner" {
                    rest.append(&mut group.2);
                }
            }
            groups.retain(|g| !g.2.is_empty());
            if !rest.is_empty() {
                groups.push(("Other".into(), Some(muted), rest));
            }
        } else {
            groups.sort_by(|a, b| a.0.cmp(&b.0));
        }
        let mut tints = HashMap::new();
        let mut legend = Vec::new();
        for (name, colour, ids) in groups {
            let colour = colour.unwrap_or(Tone::Neutral.colour(cx));
            legend.push((colour, name, ids.len()));
            tints.extend(ids.into_iter().map(|id| (id, colour)));
        }
        (tints, legend)
    }
}

/// Gives gear its usual ports, where a cable is to go in one of them. Returns what got them.
pub(super) fn fit_out<'a>(
    document: &mut Document,
    outfits: &HashMap<Id, Device>,
    ends: impl IntoIterator<Item = &'a PortRef>,
) -> Vec<Id> {
    let mut given = Vec::new();
    for end in ends {
        let Some(outfit) = outfits.get(&end.device_id) else { continue };
        let bare = document.devices.get(end.device_id.as_str()).is_some_and(is_bare_gear);
        if bare && outfit.interface(end.iface_id.as_str()).is_some() {
            document.devices.update(end.device_id.as_str(), |d| {
                (d.interfaces, d.parts) = (outfit.interfaces.clone(), outfit.parts.clone());
            });
            given.push(end.device_id.clone());
        }
    }
    given
}

/// Drawn, with nothing said about its ports.
pub(super) fn is_bare_gear(device: &Device) -> bool {
    device.interfaces.is_empty() && device.parts.is_empty()
}

/// Whether there is one rack and nothing else to see, so that it is shown close up.
fn is_alone(floor: &Floor) -> bool {
    floor.racks.len() == 1 && floor.row.areas.len() <= 1
}

/// Moves a unit, and others with it at the same distance. All go, or none.
fn move_together(
    document: &mut Document,
    lead: &Id,
    others: &[Id],
    rack: &Id,
    slot: &Slot,
) -> Result<(), String> {
    let Some(old) = document.devices.get(lead.as_str()).map(Slot::of) else {
        return Err("That device is no longer in the project.".into());
    };
    let by = slot.ru.saturating_sub(old.ru);
    let slots: Vec<(Id, Slot)> = others
        .iter()
        .filter_map(|id| {
            let own = Slot::of(document.devices.get(id.as_str())?);
            Some((id.clone(), Slot { ru: own.ru.saturating_add(by), ..own }))
        })
        .collect();
    // Out of the racks first, so none of them is in another's way.
    unmount(document, others);
    place(document, lead.as_str(), rack.as_str(), slot).map_err(|e| e.to_string())?;
    for (id, slot) in slots {
        place(document, id.as_str(), rack.as_str(), &slot).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{LengthUnit, Readout};

    #[test]
    fn a_length_that_nobody_said_is_not_left_out_in_silence() {
        let said = |cables, feet, unmeasured| {
            Readout { cables, feet, unmeasured, ..Readout::default() }.sum(LengthUnit::Feet)
        };
        assert_eq!(said(1, 5., 0), "1 cable · 5 ft");
        assert_eq!(said(3, 5., 1), "3 cables · 5 ft and 1 not known");
        assert_eq!(said(2, 0., 2), "2 cables · length not known");
    }
}
