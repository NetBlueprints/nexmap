//! What Plan knows and does. How it looks is in the files beside this one.

use std::{
    cell::RefCell,
    collections::HashSet,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use gpui_kit::{
    component::input::{InputEvent, InputState},
    *,
};
use nexmap_library::VersionReason;
use nexmap_model::{Document, Id, Person, Service, Target};
use nexmap_plan::running::ServiceClip;
use nexmap_running::{
    examples::Example,
    plan::{self, Arranged, Ask, Design, Is, Key, Sheet, Weights},
};
use nexmap_services::{Kind, search};

use super::super::Face;
use super::{
    adding::Adding,
    own::Pictures,
    paint::{Eye, Kept, Ties},
    pick::Picking,
    places::Known,
    stage::Drag,
};
use crate::{
    audio::{self, Sound},
    editor::{Event, Outcome, Session, sprites::Sprites},
    motion::Mark,
    notes,
    ui::Tone,
};

/// What this asks of the window.
#[derive(Clone, Debug, PartialEq)]
pub enum PlanEvent {
    GoHome,
    Save,
    Export,
    /// The same design in another view.
    Go(Face),
    /// Look at a Compose file before it is taken in, on this if on anything.
    Compose(Option<Target>),
    /// Show a machine where it is drawn.
    ShowDevice(Id),
}

/// What a click of the pointer does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Select,
    Pan,
    /// Says that one thing needs another.
    Join,
}

/// Something said at the foot of the drawing.
pub(super) struct Said {
    pub text: SharedString,
    pub tone: Tone,
    /// The design as this left it. Undo is offered while that is how it is.
    pub undo: Option<u64>,
}

/// How much is weighed after a change: soon, and not at every letter.
const SOON: Duration = Duration::from_millis(180);

/// Services copied last, for every design of this window.
#[derive(Default)]
struct Copied(Option<(ServiceClip, String)>);

impl Global for Copied {}

pub struct Plan {
    pub(super) session: Entity<Session>,
    pub(super) design: Rc<Design>,
    /// The state of the document that is of.
    revision: Option<u64>,
    pub(super) sheet: Rc<Sheet>,
    pub(super) known: Known,
    outline: u64,
    pub(super) direction: Arranged,
    pub(super) eye: Eye,
    pub(super) fits: bool,
    /// The middle of what to look at and how close, for a picture.
    pub(super) near: Option<((f32, f32), f32)>,
    pub(super) size: (f32, f32),
    pub(super) origin: Point<Pixels>,
    pub(super) tool: Tool,
    /// What is chosen, the one that is looked at last.
    pub(super) picked: Vec<Key>,
    /// The same, by place. The one looked at is not among `also`.
    pub(super) chosen: Option<usize>,
    pub(super) also: Vec<usize>,
    pub(super) hover: Option<usize>,
    /// Where the pointer came on it.
    pub(super) hovered: Point<Pixels>,
    pub(super) ties: Ties,
    pub(super) ask: Option<Ask>,
    pub(super) adding: Option<Adding>,
    /// Whether the pointer has been pressed here before.
    pub(super) pressed_here: bool,
    /// How many clicks the last press makes, counting only those that were here.
    pub(super) clicks: usize,
    /// The library begins with the machines.
    pub(super) machines_first: bool,
    pub(super) picking: Option<Picking>,
    /// The keyboard goes to the name of what is chosen once that is drawn.
    pub(super) naming_it: bool,
    /// The need whose words are being written.
    pub(super) naming: Option<Id>,
    /// The choice of a picture is open for the one looked at.
    pub(super) picturing: bool,
    /// A picture that is being read, and what came of the last.
    pub(super) reading: Option<nexmap_images::Cancel>,
    pub(super) picture_said: Option<SharedString>,
    pub(super) drag: Option<Drag>,
    pub(super) popup: Option<(Point<Pixels>, Entity<component::menu::PopupMenu>, Subscription)>,
    pub(super) kept: Rc<RefCell<Kept>>,
    pub(super) sprites: Rc<RefCell<Sprites>>,
    pub(super) pictures: Rc<RefCell<Pictures>>,
    pub(super) library: Entity<InputState>,
    pub(super) find: Entity<InputState>,
    pub(super) found: Vec<usize>,
    pub(super) found_set: HashSet<usize>,
    pub(super) found_at: usize,
    /// Groups of the library that are open.
    pub(super) open: HashSet<&'static str>,
    /// Sections of the panel that are closed.
    pub(super) shut: HashSet<&'static str>,
    /// Lists of which all is shown, and not the first few.
    pub(super) whole: HashSet<&'static str>,
    /// The order to start things again was asked for, so it comes first in the answer.
    pub(super) order_first: bool,
    pub(super) library_open: Option<bool>,
    pub(super) panel_open: Option<bool>,
    pub(super) weights: Rc<Weights>,
    weighing: Task<()>,
    /// The weights are those of the design as it is.
    is_weighed: bool,
    /// Somebody has asked what stops with what carries the most, and that is not known yet.
    waits: bool,
    stop: Arc<AtomicBool>,
    pub(super) said: Option<Said>,
    said_over: Task<()>,
    pub(super) save_note: Option<(Tone, SharedString)>,
    pub(super) focus: FocusHandle,
    pub(super) panel_scroll: ScrollHandle,
    /// What slides under the choices at the top.
    pub(super) face_mark: Mark,
    pub(super) way_mark: Mark,
    /// To be brought into sight once it is laid out.
    pub(super) follow: bool,
    _events: Vec<Subscription>,
}

impl EventEmitter<PlanEvent> for Plan {}

impl Focusable for Plan {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Drop for Plan {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// What a name of a table turns out to be.
#[derive(Clone)]
pub(super) enum Answer {
    /// These, each of them or any one.
    Is(Vec<Target>, bool),
    Service,
    Machine,
    Nothing,
}

/// Under what is drawn, so that something new covers nothing there.
fn below(document: &Document) -> nexmap_model::Point {
    let drawn = document.devices.iter().filter(|d| !d.is_parked()).map(|d| d.bounds());
    let all = drawn.reduce(|a, b| a.union(&b));
    all.map_or(nexmap_model::Point { x: 0., y: 0. }, |all| nexmap_model::Point {
        x: all.x + 60.,
        y: all.y + all.height + 100.,
    })
}

impl Plan {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let count = nexmap_services::all().len();
        let library =
            cx.new(|cx| InputState::new(window, cx).placeholder(format!("Search {count} services")));
        let find = cx.new(|cx| InputState::new(window, cx).placeholder("Find anything"));
        let events = vec![
            cx.subscribe_in(&library, window, |this, input, event, window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => {
                    let typed = input.read(cx).value().trim().to_owned();
                    match search(&typed, 1).first() {
                        Some(kind) => this.put(Ok(kind), None, cx),
                        None if !typed.is_empty() => this.put(Err(typed), None, cx),
                        None => return,
                    }
                    input.update(cx, |input, cx| input.set_value("", window, cx));
                    this.focus.focus(window, cx);
                }
                _ => {}
            }),
            cx.subscribe_in(&find, window, |this, _, event, _, cx| match event {
                InputEvent::Change => this.look_for(cx),
                InputEvent::PressEnter { shift, .. } => this.go_on(*shift, cx),
                _ => {}
            }),
            cx.subscribe(&session, |this, _, event: &Event, cx| match event {
                Event::Edited => this.refresh(cx),
                Event::Notice(notice) => {
                    let tone = if notice.refused { Tone::Warning } else { Tone::Good };
                    this.say(notice.text.clone(), tone, cx);
                }
                _ => {}
            }),
        ];
        let mut this = Self {
            session,
            design: Rc::default(),
            revision: None,
            sheet: Rc::default(),
            known: Known::default(),
            outline: 0,
            direction: Arranged::ByMachine,
            eye: Eye { scale: 1., at: (0., 0.) },
            fits: true,
            near: None,
            size: (0., 0.),
            origin: Point::default(),
            tool: Tool::default(),
            picked: Vec::new(),
            chosen: None,
            also: Vec::new(),
            hover: None,
            hovered: Point::default(),
            ties: Ties::default(),
            ask: None,
            adding: None,
            pressed_here: false,
            clicks: 1,
            machines_first: false,
            picking: None,
            naming_it: false,
            naming: None,
            picturing: false,
            reading: None,
            picture_said: None,
            drag: None,
            popup: None,
            kept: Rc::default(),
            sprites: Rc::default(),
            pictures: Rc::default(),
            library,
            find,
            found: Vec::new(),
            found_set: HashSet::new(),
            found_at: usize::MAX,
            open: HashSet::new(),
            shut: HashSet::new(),
            whole: HashSet::new(),
            order_first: false,
            library_open: None,
            panel_open: None,
            weights: Rc::default(),
            weighing: Task::ready(()),
            is_weighed: false,
            waits: false,
            stop: Arc::default(),
            said: None,
            said_over: Task::ready(()),
            save_note: None,
            focus: cx.focus_handle().tab_stop(true),
            panel_scroll: ScrollHandle::new(),
            face_mark: Mark::new("plan-face-mark"),
            way_mark: Mark::new("plan-way-mark"),
            follow: false,
            _events: events,
        };
        this.refresh(cx);
        this
    }

    pub(super) fn document<'a>(&self, cx: &'a App) -> &'a Document {
        self.session.read(cx).document()
    }

    /// Follows the document after a change, whoever made it.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let now = self.session.read(cx).editor().revision();
        if self.revision.replace(now) == Some(now) {
            return;
        }
        let document = self.document(cx).clone();
        self.design = Rc::new(Design::new(&document));
        self.pictures.borrow_mut().follow(&document);
        let outline = self.design.outline();
        if outline != self.outline || self.sheet.spots.is_empty() {
            self.outline = outline;
            self.lay();
        }
        self.hover = None;
        if let Some(ask) = &self.ask {
            let minute = ask.minute;
            self.ask = Ask::new(&self.design, &ask.broken).map(|ask| Ask { minute, ..ask });
        }
        if let Some(adding) = &self.adding
            && self.design.at(&adding.on).is_none()
        {
            self.adding = None;
        }
        self.settle();
        self.weigh(cx);
        self.look_again();
        cx.notify();
    }

    fn lay(&mut self) {
        self.sheet = Rc::new(plan::lay(&self.design, self.direction, plan::PAGE));
    }

    /// Finds what is chosen in the design as it is now. What is gone is not chosen any more.
    fn settle(&mut self) {
        self.picked.retain(|key| self.design.at(key).is_some());
        let mut at: Vec<usize> = self.picked.iter().filter_map(|key| self.design.at(key)).collect();
        self.chosen = at.pop();
        self.also = at;
        self.tie();
    }

    fn tie(&mut self) {
        self.ties = self.chosen.map_or_else(Ties::default, |thing| {
            let (mut down, mut up) = self.design.both_ways(thing);
            // Cables and power count too, which only asking about each thing can tell.
            down.extend(self.weights.down(thing).into_iter().flatten());
            up.extend(self.weights.up(thing).into_iter().flatten());
            Ties { down, up }
        });
    }

    /// Works out aside how much each thing carries.
    fn weigh(&mut self, cx: &mut Context<Self>) {
        self.stop.store(true, Ordering::Relaxed);
        self.stop = Arc::default();
        // The old ones are by places that may be others by now.
        self.weights = Rc::default();
        self.is_weighed = self.design.things.is_empty();
        if self.is_weighed {
            return;
        }
        let (design, stop) = ((*self.design).clone(), self.stop.clone());
        let first = cx.background_executor().timer(SOON);
        let work = cx.background_spawn(async move {
            first.await;
            Weights::new(&design, &stop)
        });
        self.weighing = cx.spawn(async move |this, cx| {
            let Some(weights) = work.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.weights = Rc::new(weights);
                this.is_weighed = true;
                this.tie();
                if std::mem::take(&mut this.waits) && this.ask.is_none() {
                    this.ask_the_most(cx);
                }
                cx.notify();
            });
        });
    }

    /// Weighs at once, for pictures and tests.
    #[cfg(any(test, feature = "frames"))]
    pub fn weigh_now(&mut self) {
        self.weights = Rc::new(Weights::new(&self.design, &Arc::default()).unwrap_or_default());
        self.is_weighed = true;
        self.tie();
    }

    pub fn turn(&mut self, direction: Arranged, cx: &mut Context<Self>) {
        if self.direction != direction {
            self.direction = direction;
            (self.fits, self.near) = (true, None);
            self.lay();
        }
        cx.notify();
    }

    // ---- choosing -------------------------------------------------------------

    pub(super) fn choose(&mut self, thing: Option<usize>, cx: &mut Context<Self>) {
        let key = thing.and_then(|i| self.design.get(i)).map(|t| t.key.clone());
        self.choose_key(key, cx);
    }

    pub(super) fn choose_key(&mut self, key: Option<Key>, cx: &mut Context<Self>) {
        self.session.update(cx, |session, cx| session.finish_typing(cx));
        self.waits = false;
        let next: Vec<Key> = key.into_iter().collect();
        if next != self.picked {
            self.panel_scroll.set_offset(Point::default());
            (self.picking, self.picturing, self.picture_said, self.naming) = (None, false, None, None);
        }
        self.picked = next;
        self.settle();
        cx.notify();
    }

    /// Adds one to what is chosen, or takes it away again.
    pub(super) fn toggle(&mut self, thing: usize, cx: &mut Context<Self>) {
        let Some(key) = self.design.get(thing).map(|t| t.key.clone()) else { return };
        match self.picked.iter().position(|k| *k == key) {
            Some(at) => drop(self.picked.remove(at)),
            None => self.picked.push(key),
        }
        (self.picking, self.waits) = (None, false);
        self.settle();
        cx.notify();
    }

    pub fn arranged(&self) -> Arranged {
        self.direction
    }

    // ---- for the tour -----------------------------------------------------------

    /// What a tour points at: the machine with the most on it, or a service that needs
    /// something.
    pub fn to_show(&self, machine: bool) -> Option<Key> {
        let design = &self.design;
        let all = 0..design.things.len();
        let best = if machine {
            let on =
                |i: &usize| (0..design.things.len()).filter(|t| t != i && design.machine(*t) == *i).count();
            let of = all.filter(|i| matches!(design.things[*i].is, Is::Machine(_)));
            of.filter(|i| design.things[*i].key.device().is_some()).max_by_key(|i| (on(i), usize::MAX - i))
        } else {
            let of = all.filter(|i| design.things[*i].is == Is::Service && !design.users(*i).is_empty());
            of.max_by_key(|i| (design.things[*i].needs.len(), usize::MAX - i))
        };
        best.map(|i| design.things[i].key.clone())
    }

    /// Chooses only this, or nothing, and is about nothing else.
    pub fn show_only(&mut self, key: Option<Key>, cx: &mut Context<Self>) {
        (self.adding, self.ask) = (None, None);
        self.choose_key(key, cx);
    }

    pub fn ask_about(&mut self, key: Option<Key>, cx: &mut Context<Self>) {
        self.ask_keys(key.into_iter().collect(), cx);
    }

    /// Something is being typed or carried past, so nothing should come in the way.
    pub fn has_hands_full(&self) -> bool {
        self.adding.is_some() || self.drag.is_some()
    }

    /// Where the service is that the tour points at.
    pub(super) fn tour_mark(&self) -> Div {
        let at = self.to_show(false).and_then(|key| self.design.at(&key)).and_then(|i| self.places().find(i));
        let at = at.map(|spot| {
            let (x, y) =
                (spot.at[0] * self.eye.scale + self.eye.at.0, spot.at[1] * self.eye.scale + self.eye.at.1);
            let size = size(px(spot.at[2] * self.eye.scale), px(spot.at[3] * self.eye.scale));
            Bounds { origin: point(px(x), px(y)), size }
        });
        crate::tour::mark_at("tour-service", at)
    }

    /// Goes to something and brings it into sight.
    pub fn reveal(&mut self, key: &Key, cx: &mut Context<Self>) {
        self.refresh(cx);
        if self.design.at(key).is_none() {
            return;
        }
        self.ask = None;
        self.choose_key(Some(key.clone()), cx);
        self.follow = true;
    }

    /// The services among what is chosen.
    pub(super) fn picked_services(&self) -> HashSet<Id> {
        self.picked.iter().filter_map(Key::service).cloned().collect()
    }

    pub(super) fn service<'a>(&self, id: &Id, cx: &'a App) -> Option<&'a Service> {
        self.document(cx).services.get(id.as_str())
    }

    pub(super) fn person<'a>(&self, id: &Id, cx: &'a App) -> Option<&'a Person> {
        self.document(cx).people.get(id.as_str())
    }

    pub(super) fn name_of(&self, key: &Key) -> SharedString {
        let thing = self.design.at(key).and_then(|i| self.design.get(i));
        thing.map_or_else(|| "something".into(), |t| t.name.clone().into())
    }

    // ---- what stops -----------------------------------------------------------

    /// Asks what stops when this does.
    pub(super) fn ask(&mut self, thing: usize, cx: &mut Context<Self>) {
        let Some(key) = self.design.get(thing).map(|t| t.key.clone()) else { return };
        self.ask_keys(vec![key], cx);
    }

    pub(super) fn ask_keys(&mut self, keys: Vec<Key>, cx: &mut Context<Self>) {
        (self.adding, self.picking, self.waits) = (None, None, false);
        self.ask = Ask::new(&self.design, &keys);
        self.whole.clear();
        self.order_first = false;
        if self.ask.is_some() {
            notes::asked(cx);
            self.said = None;
            self.panel_scroll.set_offset(Point::default());
            self.picked = keys;
            self.settle();
            audio::play(Sound::Fail, cx);
        }
        cx.notify();
    }

    /// What to start first after a power cut: all of the order, before the rest of the answer.
    pub(super) fn ask_order(&mut self, cx: &mut Context<Self>) {
        notes::asked(cx);
        let ask = Ask::new(&self.design, &[Key::Mains]);
        if ask.is_none_or(|ask| ask.back(&self.design).is_empty()) {
            return self.say(
                "Nothing here stops in a power cut, so nothing has to be started.",
                Tone::Info,
                cx,
            );
        }
        self.ask_keys(vec![Key::Mains], cx);
        self.order_first = true;
        self.whole.insert("back");
        self.shut.remove("back");
        self.panel_open = Some(true);
    }

    /// Asks about what is chosen, or about what carries the most.
    pub(super) fn ask_or_calm(&mut self, cx: &mut Context<Self>) {
        if self.ask.is_some() {
            return self.calm(cx);
        }
        if !self.picked.is_empty() {
            return self.ask_keys(self.picked.clone(), cx);
        }
        if !self.is_weighed {
            self.waits = true;
            return self.say("Working out what carries the most.", Tone::Info, cx);
        }
        self.ask_the_most(cx);
    }

    fn ask_the_most(&mut self, cx: &mut Context<Self>) {
        match self.weights.all.first() {
            Some(own) => self.ask(own.thing, cx),
            None => {
                let words = match self.design.planned_words() {
                    None => "Nothing here hangs on anything yet. Say what runs where first.".to_owned(),
                    Some(planned) => format!("Nothing else stops with any one of these. {planned}"),
                };
                self.say(words, Tone::Info, cx)
            }
        }
    }

    pub(super) fn calm(&mut self, cx: &mut Context<Self>) {
        if self.ask.take().is_some() {
            audio::play(Sound::Recover, cx);
        }
        cx.notify();
    }

    pub(super) fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.popup.take().is_some() {
            self.focus.focus(window, cx);
            return cx.notify();
        }
        // From a search it is only back to the drawing, with what was found.
        for input in [self.find.clone(), self.library.clone()] {
            if input.focus_handle(cx).is_focused(window) {
                input.update(cx, |input, cx| input.set_value("", window, cx));
                self.look_for(cx);
                return self.focus.focus(window, cx);
            }
        }
        self.focus.focus(window, cx);
        // Whoever goes on to something else is not shown the answer any more.
        if std::mem::take(&mut self.waits) {
            self.said = None;
            return cx.notify();
        }
        if self.drag.take().is_some() || self.adding.take().is_some() || self.picking.take().is_some() {
            return cx.notify();
        }
        if self.ask.is_some() {
            return self.calm(cx);
        }
        if self.tool != Tool::Select {
            self.tool = Tool::Select;
            return cx.notify();
        }
        self.choose_key(None, cx);
    }

    // ---- saying ---------------------------------------------------------------

    pub(super) fn say(&mut self, text: impl Into<SharedString>, tone: Tone, cx: &mut Context<Self>) {
        self.said = Some(Said { text: text.into(), tone, undo: None });
        self.said_over = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(6)).await;
            let _ = this.update(cx, |this, cx| {
                this.said = None;
                cx.notify();
            });
        });
        cx.notify();
    }

    /// Says what was done, with a way to undo it.
    /// What was said last, while it is there to read.
    pub fn told(&self) -> Option<SharedString> {
        self.said.as_ref().map(|s| s.text.clone())
    }

    pub(super) fn say_done(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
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

    /// Shows all of a list, and not only its first few.
    pub fn show_whole(&mut self, list: &'static str, cx: &mut Context<Self>) {
        self.whole.insert(list);
        cx.notify();
    }

    /// How much there is to bring back, and how much of it the panel shows. Used by tests.
    pub fn to_bring_back(&self) -> (usize, usize) {
        let all = self.ask.as_ref().map_or(0, |a| a.back(&self.design).len());
        (all, self.first_of("back", all, 6))
    }

    /// How many of a list are shown: the first few, or all of them.
    pub(super) fn first_of(&self, list: &str, all: usize, few: usize) -> usize {
        // One more takes no more room than to say that there is one.
        if self.whole.contains(list) || all <= few + 1 { all } else { few }
    }

    /// What is said at the foot of the drawing. Used by tests.
    pub fn words(&self) -> Option<SharedString> {
        self.said.as_ref().map(|s| s.text.clone())
    }

    // ---- changing -------------------------------------------------------------

    /// Runs one step. What goes wrong changes nothing and is explained.
    pub(super) fn change<T>(
        &mut self,
        label: &str,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Document) -> Result<T, &'static str>,
    ) -> Option<T> {
        let mut result = Err("");
        let outcome = self.session.update(cx, |session, cx| {
            session.attempt(label, cx, |document| {
                let mut next = document.clone();
                result = edit(&mut next);
                if result.is_ok() {
                    *document = next;
                }
            })
        });
        match (outcome, result) {
            (Outcome::Refused, _) => None,
            (_, Err(why)) => {
                self.refuse(why, cx);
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

    /// Where something new would run: on what is chosen, or beside it. With nothing chosen, on
    /// what carries containers already, or the first machine.
    pub(super) fn landing(&self) -> Option<Key> {
        let holds = |i: usize| {
            let thing = self.design.get(i)?;
            let is = matches!(thing.is, Is::Host | Is::Machine(_));
            (is && plan::can_carry(&thing.key)).then(|| thing.key.clone())
        };
        let near = self.chosen.and_then(|i| holds(i).or_else(|| holds(self.design.get(i)?.on?)));
        let things = 0..self.design.things.len();
        let engine = || things.clone().find(|i| matches!(self.design.things[*i].slug, "docker" | "podman"));
        // On a server rather than on whatever stands first, such as the router.
        let fits = |i: &usize| {
            use nexmap_model::DeviceType::*;
            let document = self.design.document.as_ref()?;
            let device = document.devices.get(self.design.things[*i].key.device()?.as_str())?;
            Some(match device.device_type {
                Server => 0,
                Nas | Storage => 1,
                EndUser => 2,
                _ => 3,
            })
        };
        let machine = || {
            let all = things.clone().filter(|i| self.design.things[*i].folded.is_none());
            all.filter(|i| holds(*i).is_some()).min_by_key(|i| fits(i).unwrap_or(4)).and_then(holds)
        };
        near.or_else(|| holds(engine()?)).or_else(machine)
    }

    /// What a service on a thing runs on: the system of a machine where that carries the rest.
    pub(super) fn target_of(&self, key: &Key) -> Option<Target> {
        let system = self.design.at(key).and_then(|i| self.design.get(i)?.system);
        match system.and_then(|i| self.design.get(i)) {
            Some(system) => system.key.target(),
            None => key.target(),
        }
    }

    /// Adds a service there, or where it would usually go, and shows what NexMap filled in.
    pub fn put(&mut self, kind: Result<&'static Kind, String>, on: Option<Key>, cx: &mut Context<Self>) {
        let on = on.or_else(|| self.landing());
        let target = on.as_ref().and_then(|key| self.target_of(key));
        let made = self.change("Add service", cx, |document| {
            let kind = kind.as_ref().map(|k| *k).map_err(String::as_str);
            Ok(plan::add_service(document, kind, target.as_ref()))
        });
        let Some(made) = made else { return };
        audio::play(Sound::Place, cx);
        (self.adding, self.ask, self.picking) = (None, None, None);
        self.choose_key(Some(Key::Service(made)), cx);
        self.panel_open = Some(true);
        self.follow = true;
        if target.is_none() && self.design.count(|is| matches!(is, Is::Machine(_))) <= 1 {
            self.say("It has no machine yet. Add one, or drag it there once you have.", Tone::Info, cx);
        }
    }

    /// Adds a machine of the design, on the diagram as well.
    pub fn add_machine(
        &mut self,
        kind: nexmap_model::DeviceType,
        look: Option<&'static str>,
        cx: &mut Context<Self>,
    ) {
        let made = self.session.update(cx, |session, cx| {
            let at = below(session.document());
            let line = kind == nexmap_model::DeviceType::Isp;
            let mut device = session.draft(crate::editor::Kind { device_type: kind, look }, at)?;
            if line {
                device.name = "Internet line".into();
            }
            session.add_drafted(device, None, cx)
        });
        if let Some(id) = made {
            self.refresh(cx);
            audio::play(Sound::Place, cx);
            self.choose_key(Some(Key::Device(id)), cx);
            self.panel_open = Some(true);
            self.follow = true;
        }
    }

    pub(super) fn add_people(&mut self, cx: &mut Context<Self>) {
        let made = self.change("Add people", cx, |document| {
            let taken = |name: &str| document.people.iter().any(|p| p.name == name);
            let name =
                (1..).map(|n| if n == 1 { "New person".to_owned() } else { format!("New person {n}") });
            let name = name.into_iter().find(|n| !taken(n)).unwrap_or_default();
            Ok(plan::add_people(document, &name, nexmap_model::PersonKind::Person))
        });
        if let Some(made) = made {
            audio::play(Sound::Place, cx);
            self.choose_key(Some(Key::Person(made)), cx);
            // Whoever they are is what one types next.
            self.naming_it = true;
            self.panel_open = Some(true);
            self.follow = true;
        }
    }

    /// Fills an empty design with an example, or adds one beside what is there.
    pub(super) fn begin_with(&mut self, example: Example, cx: &mut Context<Self>) {
        let made = example.document();
        let done = self.session.update(cx, |session, cx| {
            session.edit_large(VersionReason::BeforeImport, "Start from an example", cx, |document| {
                let mut next = made;
                // It is still the project it was.
                next.project = document.project.clone();
                if next.project.name.trim().is_empty() || next.project.name == "Untitled" {
                    next.project.name = example.name().into();
                }
                *document = next;
            })
        });
        if done {
            audio::play(Sound::Success, cx);
            (self.fits, self.near) = (true, None);
            self.choose_key(None, cx);
            self.say_done("This is an example. Change whatever you like.", cx);
        }
    }

    /// Whether an example can be put here without taking anything away.
    pub(super) fn is_blank(&self, cx: &App) -> bool {
        let document = self.document(cx);
        document.devices.is_empty() && document.racks.is_empty() && self.design.is_bare()
    }

    pub(super) fn copy(&mut self, cx: &mut Context<Self>) -> bool {
        let services = self.picked_services();
        let clip = ServiceClip::copy(self.document(cx), &services);
        if clip.is_empty() {
            self.refuse("Choose a service first, then copy it.", cx);
            return false;
        }
        let names: Vec<String> = self.picked.iter().map(|k| self.name_of(k).to_string()).collect();
        let text = names.join("\n");
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        cx.set_global(Copied(Some((clip, text))));
        let said = match services.len() {
            1 => format!("Copied {}.", names.first().map_or("", String::as_str)),
            n => format!("Copied {n} services."),
        };
        audio::play(Sound::Snap, cx);
        self.say(said, Tone::Good, cx);
        true
    }

    /// Puts what was copied on what is chosen. Text that is a Compose file is looked at instead.
    pub(super) fn paste(&mut self, cx: &mut Context<Self>) {
        let on = self.landing().filter(|_| self.chosen.is_some());
        let target = on.as_ref().and_then(|key| self.target_of(key));
        let text = crate::clipboard::read(cx).and_then(|c| c.text());
        if text.as_deref().is_some_and(super::looks_like_compose) {
            return cx.emit(PlanEvent::Compose(target));
        }
        // Something else has been copied since.
        let ours = cx.try_global::<Copied>().and_then(|c| c.0.clone());
        let ours = ours.filter(|(_, words)| text.as_deref().is_none_or(|text| text == words));
        let Some((clip, _)) = ours else {
            return self
                .refuse("There is nothing here to paste. Copy a service or a Compose file first.", cx);
        };
        let made = self.change("Paste", cx, |document| Ok(clip.paste(document, target.as_ref())));
        self.show_made(made, "Pasted", cx);
    }

    pub(super) fn duplicate(&mut self, cx: &mut Context<Self>) {
        let services = self.picked_services();
        if services.is_empty() {
            return self.refuse("Choose a service first, then copy it.", cx);
        }
        let made =
            self.change("Duplicate", cx, |document| Ok(nexmap_plan::running::duplicate(document, &services)));
        self.show_made(made, "Made", cx);
    }

    fn show_made(&mut self, made: Option<Vec<Id>>, verb: &str, cx: &mut Context<Self>) {
        let Some(made) = made.filter(|m| !m.is_empty()) else { return };
        audio::play(Sound::Place, cx);
        self.choose_key(None, cx);
        self.picked = made.into_iter().map(Key::Service).collect();
        self.settle();
        self.follow = true;
        let said = match self.picked.as_slice() {
            [one] => format!("{verb} {}.", self.name_of(one)),
            many => format!("{verb} {} services.", many.len()),
        };
        self.say_done(said, cx);
    }

    /// Shows what was just taken in from elsewhere. An import has `told` of it already.
    pub fn show_added(&mut self, made: &[Id], told: bool, cx: &mut Context<Self>) {
        self.refresh(cx);
        self.show_made(Some(made.to_vec()), "Added", cx);
        // The names that are still open are in the panel of the whole design.
        let open = self.document(cx).open_names().len();
        if open > 0 {
            self.choose_key(None, cx);
            self.shut.remove("names");
            self.panel_open = Some(true);
            let names = if open == 1 { "1 name is".to_owned() } else { format!("{open} names are") };
            self.say_done(format!("Added {} services. {names} still open.", made.len()), cx);
        }
        if told {
            self.said = None;
        }
    }

    /// Says what a name of a table is, wherever it is open.
    pub(super) fn answer_name(&mut self, name: &str, answer: Answer, cx: &mut Context<Self>) {
        let machine = matches!(answer, Answer::Machine).then(|| {
            let session = self.session.read(cx);
            let kind = nexmap_import::machine_type(name);
            session.draft(crate::editor::Kind { device_type: kind, look: None }, below(session.document()))
        });
        let stuck = self.change("Say what a name is", cx, |document| {
            let (all, each) = match answer {
                Answer::Is(all, each) => (all, each),
                Answer::Service => {
                    (vec![Target::service(plan::add_service(document, Err(name), None))], false)
                }
                Answer::Machine => {
                    let device = machine.flatten().ok_or("There is no layer to put it on.")?;
                    let id = device.id.clone();
                    document.devices.insert(nexmap_model::Device { name: name.trim().to_owned(), ..device });
                    (vec![Target::device(id)], false)
                }
                Answer::Nothing => {
                    document.forget_name(name);
                    return Ok(0);
                }
            };
            Ok(document.answer_name(name, &all, each).len())
        });
        let Some(stuck) = stuck else { return };
        audio::play(Sound::Connect, cx);
        self.refresh(cx);
        match (stuck, self.document(cx).open_names().len()) {
            (0, 0) => self.say_done("That was the last open name.", cx),
            (0, n) => self.say_done(format!("Done. {n} left to answer."), cx),
            (1, _) => {
                self.say("One service cannot run on that, so the name stays open there.", Tone::Warning, cx)
            }
            (n, _) => {
                self.say(
                    format!("{n} services cannot run on that, so the name stays open there."),
                    Tone::Warning,
                    cx,
                );
            }
        }
    }

    /// Takes out what is chosen. What goes with it is said first.
    pub fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let services = self.picked_services();
        let people: HashSet<Id> = self
            .picked
            .iter()
            .filter_map(|k| if let Key::Person(id) = k { Some(id.clone()) } else { None })
            .collect();
        let devices: HashSet<Id> = self.picked.iter().filter_map(Key::device).cloned().collect();
        if services.is_empty() && people.is_empty() && devices.is_empty() {
            if !self.picked.is_empty() {
                self.refuse("That is part of every design, so it stays.", cx);
            }
            return;
        }
        let what = match self.picked.as_slice() {
            [one] => self.name_of(one).to_string(),
            many => format!("{} things", many.len()),
        };
        let words = self.document(cx).goes_with(&devices, &services).words(self.document(cx));
        // A machine is on the diagram or in a rack too, which is worth a word by itself.
        let machine = (!devices.is_empty()).then(|| {
            let one = devices.len() == 1;
            format!(
                "{} of the design, so {} from the diagram and the racks as well.",
                if one { "It is a machine" } else { "Machines are part" },
                if one { "it goes" } else { "they go" }
            )
        });
        let said = [words, machine].into_iter().flatten().collect::<Vec<_>>().join(" ");
        let go = move |this: &mut Self, cx: &mut Context<Self>| {
            this.take_out(&devices, &services, &people, cx);
        };
        if said.is_empty() {
            return go(self, cx);
        }
        super::menu::confirm(format!("Delete {what}?"), said, "Delete", go, window, cx);
    }

    fn take_out(
        &mut self,
        devices: &HashSet<Id>,
        services: &HashSet<Id>,
        people: &HashSet<Id>,
        cx: &mut Context<Self>,
    ) {
        let names: Vec<SharedString> = self.picked.iter().map(|k| self.name_of(k)).collect();
        let chosen = |d: &Document| {
            let running = nexmap_model::Running::new(d);
            d.services.iter().filter(|s| services.contains(&s.id) && !running.is_host(s)).count()
        };
        let document = self.document(cx);
        let (before, own) = (document.tally(), chosen(document));
        let done = self.change("Delete", cx, |document| {
            document.remove_services(services);
            if !devices.is_empty() {
                document.remove_devices(devices);
            }
            document.remove_people(people);
            Ok(())
        });
        if done.is_none() {
            return;
        }
        audio::play(Sound::Delete, cx);
        // The virtual machine or the engine that they ran in is not one of the services.
        let after = self.document(cx).tally();
        let more = before.services.saturating_sub(after.services + own);
        let hosts = before.hosts > after.hosts && services.is_empty();
        let what = match names.as_slice() {
            [one] => one.to_string(),
            many => format!("{} things", many.len()),
        };
        let with = match more {
            0 if hosts => ", and what ran there".into(),
            0 => String::new(),
            1 => ", and a service that ran there".into(),
            n => format!(", and {n} services that ran there"),
        };
        self.say_done(format!("Deleted {what}{with}."), cx);
    }

    /// Joins two things: what the first one needs, or what it is plugged into.
    pub(super) fn join(&mut self, from: &Key, to: &Key, cx: &mut Context<Self>) {
        let joined = self.change("Join", cx, |document| plan::join(document, from, to));
        let Some(joined) = joined else { return };
        audio::play(Sound::Connect, cx);
        let (from, to) = (from.clone(), to.clone());
        let words = match joined {
            plan::Joined::Plugged => {
                format!("{} is plugged into {}.", self.name_of(&from), self.name_of(&to))
            }
            plan::Joined::Linked => {
                format!(
                    "A cable joins {} and {}, on the diagram too.",
                    self.name_of(&from),
                    self.name_of(&to)
                )
            }
            plan::Joined::Needs(owner, _) => {
                let other = if owner == from { &to } else { &from };
                let verb = if matches!(owner, Key::Person(_)) { "use" } else { "needs" };
                let text = format!("{} {verb} {} from now on.", self.name_of(&owner), self.name_of(other));
                self.choose_key(Some(owner), cx);
                text
            }
        };
        self.say_done(words, cx);
    }

    /// Puts what is chosen on something else.
    pub(super) fn move_picked(&mut self, on: &Key, before: Option<&Id>, cx: &mut Context<Self>) {
        let services = self.picked_services();
        let target = self.target_of(on);
        // Dropped where it is, nothing has to happen.
        let stays = before.is_none()
            && services.iter().all(|id| {
                let own = self.service(id, cx);
                own.is_some_and(|s| self.document(cx).host_of(s) == target.as_ref())
            });
        if services.is_empty() || stays || before.is_some_and(|b| services.contains(b)) {
            return;
        }
        let before = before.cloned();
        let done = self.change("Move", cx, |document| {
            plan::move_to(document, &services, target.as_ref(), before.as_ref())
        });
        if done.is_some() {
            audio::play(Sound::Place, cx);
            let what = match self.picked.as_slice() {
                [one] => self.name_of(one).to_string(),
                many => format!("{} services", many.len()),
            };
            let on = self.name_of(on);
            self.say_done(
                format!("{what} now {} on {on}.", if services.len() == 1 { "runs" } else { "run" }),
                cx,
            );
        }
    }

    // ---- finding --------------------------------------------------------------

    fn look_for(&mut self, cx: &mut Context<Self>) {
        self.found_at = usize::MAX;
        let typed = self.find.read(cx).value().trim().to_lowercase();
        self.found = if typed.is_empty() { Vec::new() } else { self.fitting(&typed, cx) };
        self.found_set = self.found.iter().copied().collect();
        cx.notify();
    }

    /// Keeps what was found in step with the design.
    fn look_again(&mut self) {
        if !self.found.is_empty() {
            let count = self.design.things.len();
            self.found.retain(|i| *i < count);
            self.found_set = self.found.iter().copied().collect();
        }
    }

    /// Whatever has this in its name, address, ports or notes, names first.
    fn fitting(&self, typed: &str, cx: &App) -> Vec<usize> {
        let document = self.document(cx);
        let has = |text: &str| text.to_lowercase().contains(typed);
        let some = |text: &Option<String>| text.as_deref().is_some_and(has);
        let mut out: Vec<(u8, usize)> = Vec::new();
        for (i, thing) in self.design.things.iter().enumerate().filter(|(_, t)| t.folded.is_none()) {
            let rank = if thing.name.to_lowercase().starts_with(typed) {
                0
            } else if has(&thing.name) {
                1
            } else if has(&thing.address)
                || has(&thing.port)
                || (!thing.slug.is_empty() && has(plan::kind_name(thing.slug)))
            {
                2
            } else {
                let written = match &thing.key {
                    Key::Service(id) => document.services.get(id.as_str()).is_some_and(|s| {
                        let compose = [&s.project, &s.container];
                        [&s.network, &s.data, &s.backup, &s.start, &s.notes, &s.version, &s.image]
                            .into_iter()
                            .chain(compose)
                            .any(some)
                    }),
                    Key::Person(id) => document
                        .people
                        .get(id.as_str())
                        .is_some_and(|p| [&p.role, &p.contact, &p.notes].into_iter().any(some)),
                    Key::Device(id) => document
                        .devices
                        .get(id.as_str())
                        .is_some_and(|d| [&d.vendor, &d.model, &d.role, &d.notes].into_iter().any(some)),
                    _ => false,
                };
                if !written {
                    continue;
                }
                3
            };
            out.push((rank, i));
        }
        out.sort_unstable();
        out.into_iter().map(|(_, i)| i).collect()
    }

    /// Goes to the next that was found, or the one before.
    pub(super) fn go_on(&mut self, back: bool, cx: &mut Context<Self>) {
        let count = self.found.len();
        if count == 0 {
            if !self.find.read(cx).value().trim().is_empty() {
                self.refuse("Nothing here has that in it.", cx);
            }
            return;
        }
        self.found_at = match (self.found_at, back) {
            (usize::MAX, false) => 0,
            (usize::MAX, true) => count - 1,
            (at, false) => (at + 1) % count,
            (at, true) => (at + count - 1) % count,
        };
        if let Some(key) =
            self.found.get(self.found_at).and_then(|i| self.design.get(*i)).map(|t| t.key.clone())
        {
            self.reveal(&key, cx);
        }
    }

    // ---- for the window round it ----------------------------------------------

    pub fn set_save_note(&mut self, note: Option<(Tone, SharedString)>, cx: &mut Context<Self>) {
        self.save_note = note;
        cx.notify();
    }

    /// What is chosen now. Used by tests.
    pub fn picked(&self) -> &[Key] {
        &self.picked
    }

    pub fn design(&self) -> &Design {
        &self.design
    }

    /// Whether something is asked about, and about what.
    pub fn asked(&self) -> Option<&Ask> {
        self.ask.as_ref()
    }

    /// The middle of a thing on the drawing, from its corner.
    pub fn place_of(&self, key: &Key) -> Option<(f32, f32)> {
        let spot = self.places().find(self.design.at(key)?)?;
        Some(self.over(spot.at[0] + (spot.at[2] / 2.).min(60.), spot.at[1] + spot.at[3] / 2.))
    }

    /// Asks by name of a thing, for scripts and pictures.
    pub fn key_of(&self, name: &str) -> Option<Key> {
        self.design.things.iter().find(|t| *t.name == *name).map(|t| t.key.clone())
    }
}
