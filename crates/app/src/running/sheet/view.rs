//! The Sheet on the screen: pages one under the other, to read, to look closer, and to ask
//! what stops. Nothing here can be moved, as it draws itself.

use std::{cell::RefCell, collections::HashSet, rc::Rc, sync::Arc, time::Duration};

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputEvent, InputState},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_export::{
    onesheet::{self, Facts, Sheet, SheetOptions, Spot, State, Stops, Tolls, What},
    progress::{self, Progress},
    sheet::Paper,
};
use nexmap_model::{Device, DeviceType, Document, Id, Link};
use nexmap_plan::templates;
use nexmap_running::plan::{Design, Key, kind_name};

use super::{
    super::{self as act, Face, faces, plan::Pictures},
    paint::{self, Eye, Places, Scene},
};
use crate::running::{Turned, turned};
use crate::{
    assets::icon,
    audio::{self, Sound},
    editor::{
        Event, Session,
        fields::{self, Field},
        sprites::Sprites,
    },
    home::pieces::{dot, icon_button},
    motion::Mark,
    notes, settings,
    theme::{MONO, Signal},
    ui::{Tone, eyebrow, figures},
};

/// What this asks of the window.
#[derive(Clone, Debug, PartialEq)]
pub enum SheetEvent {
    GoHome,
    Save,
    Export,
    /// Another view of the same, at this if at anything.
    Go(Face, Option<Key>),
    ShowDevice(Id),
}

/// Everything that is drawn, worked out aside for one state of the design.
#[derive(Default)]
struct Made {
    facts: Option<Facts>,
    sheet: Sheet,
    places: Places,
}

/// Room round the pages.
const ROUND: f32 = 18.;
/// What the hint is called among the tours, once it has been seen.
pub const HINT: &str = "sheet-hint";
const LEAST: f32 = 0.15;
const MOST: f32 = 4.;
/// A narrower window gets the pages of smaller paper, on which the type is as large.
const NARROW: f32 = 1180.;
/// How much is worked out after a change: soon, and not at every letter.
const SOON: Duration = Duration::from_millis(160);
/// Lines of things that are counted together. Past that, a list helps nobody.
const LISTED: usize = 300;
/// So many devices take long enough to say that it is being worked out.
const LARGE: usize = 800;

pub struct SheetView {
    session: Entity<Session>,
    made: Rc<Made>,
    /// The state of the design that is shown, and the one that is being worked out.
    shown: Option<u64>,
    coming: Option<u64>,
    paper: Paper,
    making: Task<()>,
    /// Stops what is being worked out, also when this is closed.
    work: Work,
    eye: Eye,
    /// As wide as the window.
    fits: bool,
    size: (f32, f32),
    origin: Point<Pixels>,
    hover: Option<What>,
    /// The page and the place on it that is chosen, and what that is.
    at: Option<(usize, usize)>,
    /// What was said beside the page and has been closed.
    closed: HashSet<&'static str>,
    /// The device whose notes are being written, for a day when something goes wrong, and
    /// whether the keyboard has yet to go there.
    writes: Option<(Id, bool)>,
    key: Option<Key>,
    pub(super) stops: Option<Stops>,
    find: Entity<InputState>,
    found: Vec<(usize, usize)>,
    found_set: HashSet<usize>,
    found_at: usize,
    held: Option<(Point<Pixels>, (f32, f32), bool)>,
    /// Only the pages, for showing them to others.
    alone: bool,
    save_note: Option<(Tone, SharedString)>,
    sprites: Rc<RefCell<Sprites>>,
    pictures: Rc<RefCell<Pictures>>,
    face_mark: Mark,
    focus: FocusHandle,
    _events: Vec<Subscription>,
}

impl EventEmitter<SheetEvent> for SheetView {}

impl Focusable for SheetView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Work that nobody waits for any more once this is gone.
#[derive(Default)]
struct Work(Arc<Progress>);

impl Drop for Work {
    fn drop(&mut self) {
        self.0.stop();
    }
}

fn work_out(document: &Document, paper: Paper) -> Made {
    let design = Arc::new(Design::new(document));
    let facts = Facts::of(document, design);
    let tolls: Tolls = onesheet::stops::weigh(&facts);
    let sheet = Sheet::new(&facts, &SheetOptions { paper, logo: false, ..SheetOptions::default() }, &tolls);
    let places = Places::of(&sheet);
    Made { facts: Some(facts), sheet, places }
}

impl SheetView {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let find = cx.new(|cx| InputState::new(window, cx).placeholder("Find anything"));
        let events = vec![
            cx.subscribe(&session, |_, _, event: &Event, cx| {
                if matches!(event, Event::Edited) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&find, window, |this, _, event, _, cx| match event {
                InputEvent::Change => this.look_for(cx),
                InputEvent::PressEnter { shift, .. } => this.go_on(*shift, cx),
                _ => {}
            }),
        ];
        Self {
            session,
            made: Rc::default(),
            shown: None,
            coming: None,
            paper: Paper::A3,
            making: Task::ready(()),
            work: Work::default(),
            eye: Eye { scale: 1., at: (ROUND, ROUND) },
            fits: true,
            size: (0., 0.),
            origin: Point::default(),
            hover: None,
            at: None,
            closed: HashSet::new(),
            writes: None,
            key: None,
            stops: None,
            find,
            found: Vec::new(),
            found_set: HashSet::new(),
            found_at: usize::MAX,
            held: None,
            alone: false,
            save_note: None,
            sprites: Rc::default(),
            pictures: Rc::default(),
            face_mark: Mark::new("sheet-face-mark"),
            focus: cx.focus_handle().tab_stop(true),
            _events: events,
        }
    }

    /// Only the pages, for a presentation.
    pub fn to_show(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self { alone: true, ..Self::new(session, window, cx) }
    }

    // ---- working it out ---------------------------------------------------------------

    /// The paper for the room there is.
    fn wanted(&self) -> Paper {
        if self.size.0 > 0. && self.size.0 < NARROW { Paper::A4 } else { Paper::A3 }
    }

    /// Keeps up with the design, aside. What is shown stays until the next is there.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let now = self.session.read(cx).editor().revision();
        let paper = self.wanted();
        let current = self.shown == Some(now) && self.paper == paper;
        if self.size.0 <= 0. || current || (self.coming == Some(now) && self.paper == paper) {
            return;
        }
        let first = self.shown.is_none() || self.paper != paper;
        (self.coming, self.paper) = (Some(now), paper);
        let document = self.session.read(cx).document().clone();
        self.pictures.borrow_mut().follow(&document);
        self.work = Work::default();
        let watched = self.work.0.clone();
        let wait = cx.background_executor().timer(if first { Duration::ZERO } else { SOON });
        let work = cx.background_spawn(async move {
            wait.await;
            progress::run(&watched, || work_out(&document, paper))
        });
        self.making = cx.spawn(async move |this, cx| {
            // Stopped, another is on its way.
            let Some(made) = work.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.shown = Some(now);
                this.coming = None;
                this.take(made);
                cx.notify();
            });
        });
    }

    fn take(&mut self, made: Made) {
        self.made = Rc::new(made);
        self.hover = None;
        self.at = self.key.as_ref().and_then(|key| self.place_of(key));
        if self.at.is_none() {
            self.key = None;
        }
        if self.writes.is_some() {
            // Where it stands changes with what is written.
            self.at = self.help_spot();
        }
        let asked = self.stops.take();
        if let (Some(asked), Some(facts)) = (asked, &self.made.facts) {
            let minute = asked.ask.minute;
            self.stops = Stops::new(facts, &asked.ask.broken);
            if let Some(stops) = &mut self.stops {
                (stops.ask.minute, stops.called) = (minute, asked.called);
            }
        }
    }

    /// Works it out at once, for pictures and tests.
    #[cfg(any(test, feature = "frames"))]
    pub fn make_now(&mut self, paper: Paper, cx: &mut Context<Self>) {
        self.shown = Some(self.session.read(cx).editor().revision());
        self.paper = paper;
        let document = self.session.read(cx).document().clone();
        self.pictures.borrow_mut().follow(&document);
        self.take(work_out(&document, paper));
        cx.notify();
    }

    /// Whether what is shown is of the design as it is now.
    pub fn is_ready(&self, cx: &App) -> bool {
        self.shown == Some(self.session.read(cx).editor().revision())
    }

    pub fn sheet(&self) -> &Sheet {
        &self.made.sheet
    }

    pub fn facts(&self) -> Option<&Facts> {
        self.made.facts.as_ref()
    }

    pub fn asked(&self) -> Option<&Stops> {
        self.stops.as_ref()
    }

    pub fn picked(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    fn design(&self) -> Option<&Design> {
        Some(&self.made.facts.as_ref()?.design)
    }

    // ---- looking about ------------------------------------------------------------------

    /// Chooses the first things that are counted, for pictures.
    #[cfg(feature = "frames")]
    pub fn choose_first_group(&mut self, cx: &mut Context<Self>) {
        let pages = self.made.sheet.pages.iter().enumerate();
        let first =
            pages.flat_map(|(p, page)| page.spots.iter().enumerate().map(move |(s, spot)| ((p, s), spot)));
        let first = first.filter(|(_, s)| matches!(s.what, What::Group(_))).map(|f| f.0).next();
        self.choose(first, cx);
    }

    fn help_spot(&self) -> Option<(usize, usize)> {
        let pages = self.made.sheet.pages.iter().enumerate();
        let mut all =
            pages.flat_map(|(p, page)| page.spots.iter().enumerate().map(move |(s, spot)| ((p, s), spot)));
        all.find(|(_, s)| matches!(s.what, What::Help(_))).map(|(at, _)| at)
    }

    /// Goes to where one writes what to do when something goes wrong.
    pub fn write_help(&mut self, cx: &mut Context<Self>) {
        self.choose(self.help_spot(), cx);
    }

    fn spot(&self, at: (usize, usize)) -> Option<&Spot> {
        self.made.sheet.pages.get(at.0)?.spots.get(at.1)
    }

    /// Where something is among the pages.
    fn area(&self, at: (usize, usize)) -> Option<[f32; 4]> {
        let page = self.made.sheet.pages.get(at.0)?;
        Some(self.made.places.on(at.0, page.scale, &page.spots.get(at.1)?.at))
    }

    /// The first place of a thing, rather its own than a line in a list.
    fn place_of(&self, key: &Key) -> Option<(usize, usize)> {
        let thing = self.design()?.at(key)?;
        let pages = self.made.sheet.pages.iter().enumerate();
        let all =
            pages.flat_map(|(p, page)| page.spots.iter().enumerate().map(move |(s, spot)| ((p, s), spot)));
        let own = all.filter(|(_, s)| s.what == What::Thing(thing) && !s.asks);
        own.max_by(|a, b| {
            let size = |s: &Spot| s.at.width * s.at.height;
            size(a.1).total_cmp(&size(b.1)).then(b.0.cmp(&a.0))
        })
        .map(|(at, _)| at)
    }

    /// Keeps the pages in the window.
    fn hold(&mut self) {
        let (w, h) = self.size;
        let (wide, high) =
            (self.made.places.size.0 * self.eye.scale, self.made.places.size.1 * self.eye.scale);
        self.eye.at.0 = if wide + 2. * ROUND <= w {
            (w - wide) / 2.
        } else {
            self.eye.at.0.clamp(w - wide - ROUND, ROUND)
        };
        // Something shorter than the window begins at the top.
        self.eye.at.1 =
            if high + 2. * ROUND <= h { ROUND } else { self.eye.at.1.clamp(h - high - 74., ROUND) };
    }

    fn fitted(&self) -> f32 {
        let wide = self.made.places.size.0.max(1.);
        let across = (self.size.0 - 2. * ROUND) / wide;
        // Shown to others, the first page is there whole.
        let high = self.made.places.highs.first().copied().unwrap_or(1.).max(1.);
        let down = if self.alone { (self.size.1 - 2. * ROUND) / high } else { f32::INFINITY };
        across.min(down).clamp(LEAST, 1.6)
    }

    fn zoom(&mut self, factor: f32, at: Option<(f32, f32)>, cx: &mut Context<Self>) {
        let at = at.unwrap_or((self.size.0 / 2., self.size.1 / 2.));
        let scale = (self.eye.scale * factor).clamp(LEAST, MOST);
        let on = ((at.0 - self.eye.at.0) / self.eye.scale, (at.1 - self.eye.at.1) / self.eye.scale);
        self.eye = Eye { scale, at: (at.0 - on.0 * scale, at.1 - on.1 * scale) };
        self.fits = false;
        self.hold();
        cx.notify();
    }

    fn fit(&mut self, cx: &mut Context<Self>) {
        self.fits = true;
        cx.notify();
    }

    fn move_by(&mut self, dx: f32, dy: f32, cx: &mut Context<Self>) {
        self.eye.at = (self.eye.at.0 + dx, self.eye.at.1 + dy);
        self.hold();
        cx.notify();
    }

    /// Along the page or closer to it, as on the diagram.
    pub fn scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        match turned(event, cx) {
            Turned::Closer(by) => {
                let p = event.position - self.origin;
                self.zoom(by, Some((p.x.into(), p.y.into())), cx);
            }
            Turned::Along(dx, dy) => self.move_by(dx, dy, cx),
        }
    }

    fn go_to_page(&mut self, page: usize, cx: &mut Context<Self>) {
        if let Some(top) = self.made.places.tops.get(page) {
            self.eye.at.1 = ROUND - top * self.eye.scale;
            self.hold();
            cx.notify();
        }
    }

    /// The page that is read now.
    fn page(&self) -> usize {
        let at = (self.size.1 * 0.3 - self.eye.at.1) / self.eye.scale;
        self.made.places.tops.iter().rposition(|top| *top <= at).unwrap_or(0)
    }

    fn turn_page(&mut self, on: bool, cx: &mut Context<Self>) {
        let page = self.page();
        let count = self.made.sheet.pages.len();
        if count > 1 {
            self.go_to_page(if on { (page + 1).min(count - 1) } else { page.saturating_sub(1) }, cx);
        } else {
            self.move_by(0., if on { -self.size.1 * 0.8 } else { self.size.1 * 0.8 }, cx);
        }
    }

    /// Slides just so far that a place is in sight.
    fn bring(&mut self, at: (usize, usize)) {
        let Some([x, y, w, h]) = self.area(at) else { return };
        let (scale, (wide, high)) = (self.eye.scale, self.size);
        let step = |from: f32, long: f32, lo: f32, hi: f32| {
            if from < lo || long > hi - lo {
                lo - from
            } else if from + long > hi {
                hi - from - long
            } else {
                0.
            }
        };
        let (left, top) = (x * scale + self.eye.at.0, y * scale + self.eye.at.1);
        self.eye.at.0 += step(left, w * scale, 16., wide - 16.);
        self.eye.at.1 += step(top, h * scale, 70., high - 90.);
        self.hold();
    }

    fn aim(&self, at: Point<Pixels>) -> Option<(usize, usize)> {
        let p = at - self.origin;
        let (x, y) = (
            (f32::from(p.x) - self.eye.at.0) / self.eye.scale,
            (f32::from(p.y) - self.eye.at.1) / self.eye.scale,
        );
        let mut best: Option<((usize, usize), f32)> = None;
        for (p, page) in self.made.sheet.pages.iter().enumerate() {
            let top = self.made.places.tops[p];
            if y < top || y > top + self.made.places.highs[p] {
                continue;
            }
            for (s, spot) in page.spots.iter().enumerate() {
                let [left, up, w, h] = self.made.places.on(p, page.scale, &spot.at);
                if x >= left && x < left + w && y >= up && y < up + h && best.is_none_or(|b| w * h < b.1) {
                    best = Some(((p, s), w * h));
                }
            }
        }
        best.map(|b| b.0)
    }

    // ---- choosing and asking --------------------------------------------------------------

    /// Whoever has pressed something once knows that it can be pressed.
    pub fn know(cx: &mut Context<Self>) {
        if !settings::with(cx, |s| s.tours.contains(HINT)) {
            settings::change(cx, |s| {
                s.tours.insert(HINT.to_owned());
            });
        }
    }

    /// One thing that is worth saying beside the page, at a time: the first time what a page on
    /// a screen can do that one on paper cannot, and then what the design lacks.
    fn slip(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let wide = f32::from(window.viewport_size().width) >= 900.;
        let known = settings::with(cx, |s| s.tours.contains(HINT));
        let busy = self.key.is_some() || self.stops.is_some() || self.at.is_some();
        if !wide || busy {
            return None;
        }
        type Act = fn(&mut SheetView, &mut Window, &mut Context<SheetView>);
        let (id, words, label, act): (&'static str, SharedString, &'static str, Act) = if self.has_example()
            && !self.closed.contains("sheet-example")
        {
            // Before anything else, as it is about to be printed as if it were true.
            let words = "The addresses here are those of the example, and not yours.";
            ("sheet-example", words.into(), "Take the example's addresses out", |this, _, cx| {
                this.session.update(cx, |s, cx| {
                    s.edit("Take the example's addresses out", cx, templates::take_out_examples)
                });
                audio::play(Sound::Success, cx);
            })
        } else if !known {
            let words = "Click anything to see what it needs and what stops without it. What is missing here is not written down yet.";
            ("sheet-hint", words.into(), "Type it in", |_, window, cx| {
                window.dispatch_action(Box::new(act::TypeIn), cx);
            })
        } else if self.lacks_internet() && !self.closed.contains("sheet-internet") {
            ("sheet-internet", "No internet is drawn.".into(), "Add it", |this, _, cx| this.add_internet(cx))
        } else {
            return None;
        };
        let button: &'static str = match id {
            "sheet-hint" => "sheet-hint-type",
            _ => "sheet-slip-do",
        };
        let slip = super::super::plan::afloat(cx)
            .id(id)
            .debug_selector(|| "sheet-slip".into())
            .role(Role::Note)
            .aria_label(words.clone())
            .flex()
            .items_start()
            .gap_1()
            .pl_3()
            .pr_1()
            .py_2()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap_2()
                    .text_sm()
                    .child(words)
                    .child(
                        Button::new(button)
                            .debug_selector(move || button.into())
                            .outline()
                            .small()
                            .label(label)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.close_slip(id, cx);
                                act(this, window, cx);
                            })),
                    ),
            )
            .child(
                icon_button("sheet-hint-close", Icon::Close, "Close")
                    .on_click(cx.listener(move |this, _, _, cx| this.close_slip(id, cx))),
            );
        Some(div().absolute().left(px(14.)).bottom(px(14.)).w(px(268.)).child(slip))
    }

    fn close_slip(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if id == "sheet-hint" {
            Self::know(cx);
        } else {
            self.closed.insert(id);
        }
        cx.notify();
    }

    fn has_example(&self) -> bool {
        let design = self.design().and_then(|d| d.document.as_ref());
        design.is_some_and(|d| !templates::example_addresses(d).0.is_empty())
    }

    /// There is a network, and nothing says how it gets out.
    fn lacks_internet(&self) -> bool {
        self.made.facts.as_ref().is_some_and(|f| f.ways.is_empty() && !f.bands.is_empty())
    }

    /// Puts the line to the internet on what the page begins with.
    fn add_internet(&mut self, cx: &mut Context<Self>) {
        let first = self.made.facts.as_ref().and_then(|f| Some(f.gear[*f.bands.first()?].id.clone()));
        let Some(first) = first else { return };
        self.session.update(cx, |session, cx| {
            session.edit("Add the internet", cx, |document| {
                let Some(on) = document.devices.get(first.as_str()) else { return };
                let (x, y, layer) = (on.x, on.y - 150., on.layer_id.clone());
                let line =
                    Device { name: "Internet".into(), ..Device::new(DeviceType::Isp, x, y, layer.clone()) };
                document.links.insert(Link::new(line.id.clone(), first.clone(), layer));
                document.devices.insert(line);
            });
        });
        audio::play(Sound::Success, cx);
    }

    fn choose(&mut self, at: Option<(usize, usize)>, cx: &mut Context<Self>) {
        self.at = at;
        self.key = at.and_then(|at| match self.spot(at)?.what {
            What::Thing(thing) => Some(self.design()?.get(thing)?.key.clone()),
            _ => None,
        });
        self.writes = at.and_then(|at| match self.spot(at)?.what {
            What::Help(thing) => Some((self.design()?.get(thing)?.key.device()?.clone(), true)),
            _ => None,
        });
        cx.notify();
    }

    fn take_spot(&mut self, at: (usize, usize), cx: &mut Context<Self>) {
        Self::know(cx);
        let Some((what, asks)) = self.spot(at).map(|s| (s.what, s.asks)) else { return };
        audio::play(Sound::Select, cx);
        match what {
            What::Page(page) => self.go_to_page(page, cx),
            What::Help(_) => self.choose(Some(at), cx),
            What::Thing(_) => {
                self.choose(Some(at), cx);
                if asks || self.stops.is_some() {
                    self.ask(cx);
                }
            }
            What::Group(_) if asks => self.ask_together(at, cx),
            What::Group(_) => self.choose(Some(at), cx),
        }
    }

    /// Asks about all of a group at once: a rack, a pair or a feed.
    fn ask_together(&mut self, at: (usize, usize), cx: &mut Context<Self>) {
        let Some(spot) = self.spot(at) else { return };
        let What::Group(group) = spot.what else { return };
        // "If Feed A stops: 0 stop. …"
        let words = spot.words.strip_prefix("If ").and_then(|w| w.split_once(" stops: "));
        let called = words.map(|w| w.0.to_owned());
        let keys: Vec<Key> = match (self.made.sheet.groups.get(group), self.design()) {
            (Some(all), Some(design)) => {
                all.iter().filter_map(|t| Some(design.get(*t)?.key.clone())).collect()
            }
            _ => return,
        };
        self.choose(None, cx);
        self.ask_keys(&keys, cx);
        if let Some(stops) = &mut self.stops {
            stops.called = called;
        }
    }

    pub fn ask_keys(&mut self, keys: &[Key], cx: &mut Context<Self>) {
        self.stops = self.made.facts.as_ref().and_then(|f| Stops::new(f, keys));
        if self.stops.is_some() {
            notes::asked(cx);
            audio::play(Sound::Fail, cx);
        }
        cx.notify();
    }

    /// Asks about what is chosen, or about what takes the most with it.
    pub fn ask(&mut self, cx: &mut Context<Self>) {
        if self.key.is_none()
            && let Some(at) = self.made.sheet.pages.first().and_then(|p| p.spots.iter().position(|s| s.asks))
            && matches!(self.spot((0, at)).map(|s| s.what), Some(What::Group(_)))
        {
            return self.ask_together((0, at), cx);
        }
        let first = || {
            let page = self.made.sheet.pages.first()?;
            let spot = page.spots.iter().find(|s| s.asks)?;
            let What::Thing(thing) = spot.what else { return None };
            Some(self.design()?.get(thing)?.key.clone())
        };
        if let Some(key) = self.key.clone().or_else(first) {
            self.ask_keys(&[key], cx);
        }
    }

    pub fn calm(&mut self, cx: &mut Context<Self>) {
        if self.stops.take().is_some() {
            audio::play(Sound::Recover, cx);
        }
        cx.notify();
    }

    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find.focus_handle(cx).is_focused(window) {
            self.find.update(cx, |input, cx| input.set_value("", window, cx));
            self.look_for(cx);
            return self.focus.focus(window, cx);
        }
        self.focus.focus(window, cx);
        if self.stops.is_some() { self.calm(cx) } else { self.choose(None, cx) }
    }

    /// Goes to something and brings it into sight.
    pub fn reveal(&mut self, key: &Key, cx: &mut Context<Self>) {
        if let Some(at) = self.place_of(key) {
            self.choose(Some(at), cx);
            self.bring(at);
        }
    }

    /// Goes to what is next in a direction, by where things are.
    fn step(&mut self, (dx, dy): (f32, f32), cx: &mut Context<Self>) {
        let places: Vec<((usize, usize), [f32; 4])> = self
            .made
            .sheet
            .pages
            .iter()
            .enumerate()
            .flat_map(|(p, page)| (0..page.spots.len()).map(move |s| (p, s)))
            .filter_map(|at| Some((at, self.area(at)?)))
            .collect();
        let mid = |a: &[f32; 4]| (a[0] + (a[2] / 2.).min(60.), a[1] + (a[3] / 2.).min(20.));
        let next = match self.at.and_then(|at| self.area(at)) {
            None => places.iter().min_by(|a, b| {
                let key = |a: &[f32; 4]| (a[1] + a[0] * 0.2, a[0]);
                key(&a.1).partial_cmp(&key(&b.1)).unwrap_or(std::cmp::Ordering::Equal)
            }),
            Some(from) => {
                let at = mid(&from);
                let far = |a: &[f32; 4]| {
                    let to = mid(a);
                    let (along, aside) = if dx != 0. {
                        ((to.0 - at.0) * dx, (to.1 - at.1).abs())
                    } else {
                        ((to.1 - at.1) * dy, (to.0 - at.0).abs())
                    };
                    (along > 2.).then_some(along + aside * 2.6)
                };
                let others = places.iter().filter(|p| Some(p.0) != self.at);
                others.filter_map(|p| Some((far(&p.1)?, p))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|p| p.1)
            }
        };
        let Some(at) = next.map(|n| n.0) else { return };
        self.choose(Some(at), cx);
        if self.stops.is_some() && self.key.is_some() {
            self.ask(cx);
        }
        self.bring(at);
        audio::play(Sound::Select, cx);
    }

    // ---- finding -----------------------------------------------------------------------

    fn look_for(&mut self, cx: &mut Context<Self>) {
        let typed = self.find.read(cx).value().trim().to_lowercase();
        self.found.clear();
        self.found_set.clear();
        self.found_at = usize::MAX;
        if !typed.is_empty() {
            let mut seen = HashSet::new();
            for (p, page) in self.made.sheet.pages.iter().enumerate() {
                for (s, spot) in page.spots.iter().enumerate() {
                    let What::Thing(thing) = spot.what else { continue };
                    if !spot.asks && spot.words.to_lowercase().contains(&typed) && seen.insert(thing) {
                        self.found.push((p, s));
                    }
                }
            }
            self.found_set = seen;
        }
        cx.notify();
    }

    fn go_on(&mut self, back: bool, cx: &mut Context<Self>) {
        let count = self.found.len();
        if count == 0 {
            return;
        }
        self.found_at = match (self.found_at, back) {
            (usize::MAX, false) => 0,
            (usize::MAX, true) => count - 1,
            (at, false) => (at + 1) % count,
            (at, true) => (at + count - 1) % count,
        };
        let at = self.found[self.found_at];
        self.choose(Some(at), cx);
        self.bring(at);
    }

    pub fn set_save_note(&mut self, note: Option<(Tone, SharedString)>, cx: &mut Context<Self>) {
        self.save_note = note;
        cx.notify();
    }

    // ---- the parts of the screen ------------------------------------------------------------

    fn header(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let title = crate::editor::project_name(&self.session, window, cx);
        let width = f32::from(window.viewport_size().width);
        let scale = crate::settings::with(cx, |s| s.text.scale());
        let (roomy, tight) = (width >= 1240., width / scale < 900.);
        let (border, muted) = (cx.theme().border, cx.theme().muted_foreground);
        let line = || div().w(px(1.)).h(px(20.)).mx_1().flex_none().bg(border);
        let session = self.session.read(cx);
        let (undo, redo) = (session.editor().undo_label().is_some(), session.editor().redo_label().is_some());
        let letters = session.document().project.name.chars().count() as f32;
        let unsaved = session.has_unsaved_changes();
        let (tone, saved) = self.save_note.clone().unwrap_or(if unsaved {
            (Tone::Warning, "Not saved yet".into())
        } else {
            (Tone::Good, "Saved".into())
        });
        let typed = !self.find.read(cx).value().trim().is_empty();
        let place = match (typed, self.found.len(), self.found_at) {
            (false, ..) => String::new(),
            (_, 0, _) => "None".into(),
            (_, n, usize::MAX) => n.to_string(),
            (_, n, at) => format!("{}/{n}", at + 1),
        };
        let this = cx.entity().downgrade();
        div()
            .flex()
            .flex_none()
            .items_center()
            .map(|el| if tight { el.gap_1().px_2() } else { el.gap_2().px_3() })
            .h(px(48.))
            .border_b_1()
            .border_color(border)
            .child(
                icon_button("sheet-back", Icon::ArrowLeft, "Back to home")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SheetEvent::GoHome))),
            )
            .child(
                div()
                    .w(px((letters * 7.6 + 20.).clamp(76., if tight { 112. } else { 240. })))
                    .min_w(px(36.))
                    .flex_shrink(1.)
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                div()
                    .id("sheet-saved")
                    .w(px(8.))
                    .flex_none()
                    .tooltip(crate::home::pieces::tip(saved))
                    .when(tone != Tone::Good, |el| el.child(dot(tone.colour(cx), 6.))),
            )
            .child(line())
            .child(
                div()
                    .relative()
                    .flex_none()
                    .child(faces(Face::Sheet, tight, &self.face_mark, cx, move |face, _, cx| {
                        let _ = this.update(cx, |this, cx| cx.emit(SheetEvent::Go(face, this.key.clone())));
                    }))
                    .child(crate::tour::mark("running-faces")),
            )
            .child(div().flex_1())
            .child(
                div()
                    .w(px(if roomy { 210. } else { 150. }))
                    .flex_shrink(1.)
                    .min_w(px(if tight { 56. } else { 96. }))
                    .child(
                        Input::new(&self.find)
                            .small()
                            .aria_label("Find anything here")
                            .prefix(div().text_color(muted).child(icon(Icon::Search).xsmall()))
                            .suffix(
                                div().font_family(MONO).text_size(px(10.5)).text_color(muted).child(place),
                            ),
                    ),
            )
            .when(!tight, |el| {
                el.child(icon_button("sheet-undo", Icon::Undo, "Undo").disabled(!undo).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.session.update(cx, |s, cx| s.undo(cx));
                    },
                )))
            })
            .when(roomy, |el| {
                el.child(icon_button("sheet-redo", Icon::Redo, "Redo").disabled(!redo).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.session.update(cx, |s, cx| s.redo(cx));
                    },
                )))
            })
            .child(
                div().relative().flex_none().child(crate::tour::mark("sheet-more")).child(
                    Button::new("sheet-more")
                        .debug_selector(|| "sheet-more".into())
                        .outline()
                        .small()
                        .icon(icon(Icon::Keyboard))
                        .accessibility_label("Type in what there is")
                        .tooltip("Type in what there is")
                        .when(roomy, |b| b.label("Type in"))
                        .on_click(cx.listener(|_, _, window, cx| {
                            window.dispatch_action(Box::new(act::TypeIn), cx);
                        })),
                ),
            )
            .child(
                Button::new("sheet-export")
                    .debug_selector(|| "sheet-export".into())
                    .outline()
                    .small()
                    .icon(icon(Icon::Export))
                    .accessibility_label("Export")
                    .when(roomy, |b| b.label("Export"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SheetEvent::Export))),
            )
            .child(
                Button::new("sheet-save")
                    .primary()
                    .small()
                    .label("Save")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SheetEvent::Save))),
            )
    }

    /// What a screen reader says.
    fn spoken(&self) -> SharedString {
        if let Some(spot) = self.at.and_then(|at| self.spot(at)) {
            let mut words = spot.words.clone();
            if let (What::Thing(thing), Some(stops)) = (spot.what, &self.stops) {
                let facts = self.made.facts.as_ref();
                words += match stops.state(thing) {
                    State::On if facts.is_some_and(|f| f.design.is_planned(thing)) => ", is only planned",
                    State::Broken => ", asked about",
                    State::Off => ", stops",
                    State::Later(_) => ", stops later",
                    State::Cut if stops.ask.offline.contains(&thing) => ", without internet",
                    State::Cut => ", cut off",
                    State::Unknown => ", not known",
                    State::Before => ", was off before",
                    State::On => ", goes on",
                };
            }
            return words.into();
        }
        let pages = self.made.sheet.pages.len();
        let more = if pages > 1 { format!(" It has {pages} pages.") } else { String::new() };
        format!("The whole design as a sheet.{more} The arrow keys go from one thing to the next.").into()
    }

    /// Says over the pages what has stopped.
    fn verdict(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (stops, facts) = (self.stops.as_ref()?, self.made.facts.as_ref()?);
        let bad = Signal::of(cx).bad;
        let (first, rest) = stops.words(facts);
        let moments = stops.ask.moments(&facts.design);
        let now = stops.ask.minute;
        let turns = (moments.len() > 1).then(|| {
            div().flex().flex_none().gap_1().children(moments.into_iter().take(4).enumerate().map(
                |(i, m)| {
                    let words = match m.minute {
                        m if m <= 0. => "At once".to_owned(),
                        m => format!("After {}", nexmap_running::lasts::short(m)),
                    };
                    Button::new(("sheet-moment", i))
                        .outline()
                        .xsmall()
                        .label(words)
                        .toggled(m.minute == now)
                        .when(m.minute == now, |b| b.primary())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(stops) = &mut this.stops {
                                stops.ask.minute = m.minute;
                            }
                            cx.notify();
                        }))
                },
            ))
        });
        let bar = super::super::plan::afloat(cx)
            .border_color(bad.opacity(0.8))
            .max_w(px((self.size.0 - 28.).max(200.)))
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x_3()
            .gap_y_1()
            .p(px(8.))
            .text_sm()
            .debug_selector(|| "sheet-verdict".into())
            .child(div().flex_none().font_weight(FontWeight::SEMIBOLD).text_color(bad).child(first))
            .child(component::live_region::LiveRegion::new("sheet-stops", rest).min_w_0().flex_shrink(1.))
            .children(turns)
            .child(
                Button::new("sheet-calm")
                    .debug_selector(|| "sheet-calm".into())
                    .outline()
                    .small()
                    .label("Put it back")
                    .on_click(cx.listener(|this, _, _, cx| this.calm(cx))),
            );
        Some(div().absolute().top(px(12.)).left_0().right_0().flex().justify_center().child(bar))
    }

    fn corner(&self, cx: &mut Context<Self>) -> Div {
        let pages = self.made.sheet.pages.len();
        let page = self.page();
        div().absolute().right(px(14.)).bottom(px(14.)).child(
            super::super::plan::afloat(cx)
                .id("sheet-corner")
                .debug_selector(|| "sheet-corner".into())
                .role(Role::Toolbar)
                .aria_label("Pages and size")
                .flex()
                .items_center()
                .p(px(3.))
                .gap_0p5()
                .when(pages > 1, |el| {
                    el.child(
                        icon_button("sheet-previous", Icon::ArrowLeft, "The page before")
                            .disabled(page == 0)
                            .on_click(cx.listener(|this, _, _, cx| this.turn_page(false, cx))),
                    )
                    .child(div().px_1().child(figures(format!("{} / {pages}", page + 1))))
                    .child(
                        icon_button("sheet-next", Icon::ChevronRight, "The next page")
                            .disabled(page + 1 == pages)
                            .on_click(cx.listener(|this, _, _, cx| this.turn_page(true, cx))),
                    )
                    .child(div().w(px(1.)).h(px(16.)).mx_1().bg(cx.theme().border))
                })
                .child(
                    icon_button("sheet-out", Icon::ZoomOut, "Smaller")
                        .on_click(cx.listener(|this, _, _, cx| this.zoom(1. / 1.25, None, cx))),
                )
                .child(
                    div()
                        .w(px(42.))
                        .flex()
                        .justify_center()
                        .child(figures(format!("{:.0}%", self.eye.scale * 100.))),
                )
                .child(
                    icon_button("sheet-in", Icon::ZoomIn, "Larger")
                        .on_click(cx.listener(|this, _, _, cx| this.zoom(1.25, None, cx))),
                )
                .child(
                    icon_button("sheet-fit", Icon::Fit, "As wide as the window")
                        .on_click(cx.listener(|this, _, _, cx| this.fit(cx))),
                ),
        )
    }

    /// Where one writes what to do when something goes wrong.
    fn help_card(
        &mut self,
        id: &Id,
        fresh: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let name =
            nexmap_engine::topology::display_name(self.session.read(cx).document().devices.get(id.as_str())?)
                .to_owned();
        let notes = fields::cell(&self.session, Field::Notes, id, window, cx);
        if fresh {
            // The first press is enough to write.
            self.writes = Some((id.clone(), false));
            let field = notes.focus_handle(cx);
            window.defer(cx, move |window, cx| field.focus(window, cx));
        }
        let muted = cx.theme().muted_foreground;
        let quiet = |text: String| div().text_xs().line_height(px(16.)).text_color(muted).child(text);
        let close = icon_button("sheet-card-close", Icon::Close, "Close")
            .size(px(20.))
            .on_click(cx.listener(|this, _, _, cx| this.choose(None, cx)));
        let title =
            div().flex_1().min_w_0().font_weight(FontWeight::SEMIBOLD).child("If something goes wrong");
        Some(
            self.on_a_card(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(div().flex().items_start().gap_2().child(title).child(close))
                    .child(quiet(
                        "What to do, and whom to call. It stands on the sheet, for whoever is there then."
                            .into(),
                    ))
                    .child(notes)
                    .child(quiet(format!("These are the notes of {name}."))),
                cx,
            ),
        )
    }

    /// What is known of the chosen thing, and what can be asked about it.
    fn card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        if let Some((id, fresh)) = self.writes.clone() {
            return self.help_card(&id, fresh, window, cx);
        }
        let spot = self.at.and_then(|at| self.spot(at))?.clone();
        let facts = self.made.facts.as_ref()?;
        let design = &facts.design;
        let muted = cx.theme().muted_foreground;
        let close = icon_button("sheet-card-close", Icon::Close, "Close")
            .size(px(20.))
            .on_click(cx.listener(|this, _, _, cx| this.choose(None, cx)));
        let head = |title: SharedString| {
            div()
                .flex()
                .items_start()
                .gap_2()
                .child(div().flex_1().min_w_0().font_weight(FontWeight::SEMIBOLD).child(title))
                .child(close)
        };
        let quiet = |text: String| div().text_xs().line_height(px(16.)).text_color(muted).child(text);
        let body = match spot.what {
            What::Page(_) | What::Help(_) => return None,
            What::Group(group) => {
                let all = self.made.sheet.groups.get(group)?;
                let rows = all.iter().take(LISTED).map(|thing| {
                    let own = &design.things[*thing];
                    let key = own.key.clone();
                    div()
                        .id(("sheet-listed", *thing))
                        .role(Role::Button)
                        .aria_label(format!("{} {}", own.name, own.address))
                        .tab_index(0)
                        .flex()
                        .justify_between()
                        .gap_2()
                        .px_1()
                        .py(px(2.))
                        .rounded(px(3.))
                        .cursor_pointer()
                        .hover(|el| el.bg(cx.theme().accent))
                        .text_xs()
                        .child(div().min_w_0().truncate().child(SharedString::from(own.name.clone())))
                        .child(
                            div()
                                .flex_none()
                                .font_family(MONO)
                                .text_color(muted)
                                .child(SharedString::from(own.address.clone())),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.emit(SheetEvent::Go(Face::Plan, Some(key.clone())));
                            let _ = this;
                        }))
                });
                let more = all.len().saturating_sub(LISTED);
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(head(spot.words.clone().into()))
                    .child(
                        div()
                            .id("sheet-list")
                            .max_h(px((self.size.1 * 0.5).clamp(120., 360.)))
                            .overflow_y_scroll()
                            .children(rows),
                    )
                    .when(more > 0, |el| el.child(quiet(format!("and {more} more"))))
            }
            What::Thing(thing) => {
                let own = design.get(thing)?;
                let gear = own.key.device().and_then(|id| facts.at(id)).map(|g| &facts.gear[g]);
                let mut lines: Vec<String> = Vec::new();
                if let Some(gear) = gear {
                    lines.push(gear.role.clone());
                    lines.push(gear.made.clone());
                    lines.extend(gear.notes.iter().cloned());
                    let nets: Vec<&str> = gear.nets.iter().map(|n| facts.nets[*n].name.as_str()).collect();
                    lines.push(nets.join(", "));
                } else {
                    let kind = if own.slug.is_empty() { "" } else { kind_name(own.slug) };
                    lines.push(if kind == &*own.name { String::new() } else { kind.into() });
                    let on: Vec<String> = design
                        .above(thing)
                        .iter()
                        .rev()
                        .map(|i| design.things[*i].name.to_string())
                        .collect();
                    lines.push(if on.is_empty() {
                        String::new()
                    } else {
                        format!("On {}", on.join(" › "))
                    });
                }
                let name = |i: &usize| design.things[*i].name.to_string();
                let needs: Vec<String> = own
                    .needs
                    .iter()
                    .filter(|n| !n.any.is_empty() && !n.suggested)
                    .map(|n| {
                        let all: Vec<String> = n.any.iter().map(name).collect();
                        let words = nexmap_running::plan::need_words(&all, n.least);
                        if n.optional { format!("{words} (goes on without)") } else { words }
                    })
                    .collect();
                let users: Vec<String> = design.users(thing).iter().map(name).collect();
                let device = own.key.device().cloned();
                let key = own.key.clone();
                let address = design.address(thing);
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(head(own.name.clone().into()))
                    .when(!address.is_empty(), |el| {
                        el.child(div().font_family(MONO).text_xs().child(SharedString::from(address)))
                    })
                    .children(lines.into_iter().filter(|l| !l.is_empty()).map(quiet))
                    .when(!needs.is_empty(), |el| {
                        el.child(div().pt_1().child(eyebrow("Needs", cx)))
                            .child(quiet(nexmap_running::plan::need_list(&needs)))
                    })
                    .when(!users.is_empty(), |el| {
                        el.child(div().pt_1().child(eyebrow("Needed by", cx))).child(quiet(shortened(&users)))
                    })
                    .child(
                        div()
                            .pt_2()
                            .flex()
                            .flex_wrap()
                            .gap_1p5()
                            .when(self.stops.is_none(), |el| {
                                el.child(
                                    Button::new("sheet-ask")
                                        .debug_selector(|| "sheet-ask".into())
                                        .outline()
                                        .xsmall()
                                        .icon(icon(Icon::StressTest))
                                        .label("What stops without it?")
                                        .on_click(cx.listener(|this, _, _, cx| this.ask(cx))),
                                )
                            })
                            .child(
                                Button::new("sheet-to-plan")
                                    .outline()
                                    .xsmall()
                                    .label("Change it in the plan")
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.emit(SheetEvent::Go(Face::Plan, Some(key.clone())));
                                    })),
                            )
                            .children(device.map(|id| {
                                Button::new("sheet-to-device")
                                    .ghost()
                                    .xsmall()
                                    .label("Where it is drawn")
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.emit(SheetEvent::ShowDevice(id.clone()));
                                    }))
                            })),
                    )
            }
        };
        Some(self.on_a_card(body, cx))
    }

    fn on_a_card(&self, body: Div, cx: &App) -> Div {
        let card = super::super::plan::afloat(cx)
            .debug_selector(|| "sheet-card".into())
            .w(px(300.))
            .max_w(px((self.size.0 - 28.).max(180.)));
        div().absolute().left(px(14.)).bottom(px(14.)).child(card.p_3().text_sm().child(body))
    }

    fn nothing(&self, cx: &mut Context<Self>) -> Div {
        div().absolute().inset_0().flex().items_center().justify_center().child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .max_w(px(380.))
                .text_center()
                .child(
                    div()
                        .text_size(px(17.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("There is nothing to draw yet."),
                )
                .child(
                    div().text_sm().text_color(cx.theme().muted_foreground).child(
                        "The sheet draws itself from your devices, their links and what runs on them.",
                    ),
                )
                .child(
                    Button::new("sheet-type")
                        .debug_selector(|| "sheet-type".into())
                        .primary()
                        .small()
                        .label("Type in what there is")
                        .on_click(cx.listener(|_, _, window, cx| {
                            window.dispatch_action(Box::new(act::TypeIn), cx);
                        })),
                )
                .child(
                    Button::new("sheet-begin")
                        .outline()
                        .small()
                        .label("Begin in the plan")
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(SheetEvent::Go(Face::Plan, None)))),
                ),
        )
    }

    fn stage(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let this = cx.entity();
        let cursor = match (&self.held, self.hover) {
            (Some((_, _, true)), _) => CursorStyle::ClosedHand,
            (_, Some(_)) => CursorStyle::PointingHand,
            _ => CursorStyle::Arrow,
        };
        let empty = onesheet::is_empty(self.session.read(cx).document());
        let ready = self.made.facts.is_some();
        let _ = window;
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .child(
                div()
                    .id("sheet-stage")
                    .debug_selector(|| "sheet-stage".into())
                    .size_full()
                    .track_focus(&self.focus)
                    .role(Role::Group)
                    .aria_label(self.spoken())
                    .cursor(cursor)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, window, cx| {
                            window.focus(&this.focus, cx);
                            this.held = Some((event.position, this.eye.at, false));
                        }),
                    )
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                        if let Some((from, at, moved)) = &mut this.held {
                            let by = event.position - *from;
                            let (dx, dy) = (f32::from(by.x), f32::from(by.y));
                            if *moved || dx.hypot(dy) > 5. {
                                *moved = true;
                                this.eye.at = (at.0 + dx, at.1 + dy);
                                this.hold();
                                cx.notify();
                            }
                            return;
                        }
                        let hover = this.aim(event.position).and_then(|at| Some(this.spot(at)?.what));
                        if hover != this.hover {
                            this.hover = hover;
                            cx.notify();
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseUpEvent, _, cx| {
                            if let Some((_, _, false)) = this.held.take() {
                                match this.aim(event.position) {
                                    Some(at) => this.take_spot(at, cx),
                                    None if this.stops.is_none() => this.choose(None, cx),
                                    None => {}
                                }
                            }
                            cx.notify();
                        }),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            if this.held.take().is_some() {
                                cx.notify();
                            }
                        }),
                    )
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| this.scroll(event, cx)))
                    .hover_listener_mode(HoverListenerMode::InputModalityIndependent)
                    .on_hover(cx.listener(|this, over: &bool, _, cx| {
                        if !over && this.hover.take().is_some() {
                            cx.notify();
                        }
                    }))
                    .child(
                        canvas(
                            {
                                let this = this.clone();
                                move |bounds, _, cx| {
                                    let again = this.clone();
                                    this.update(cx, |this, cx| {
                                        this.origin = bounds.origin;
                                        let size = (bounds.size.width.into(), bounds.size.height.into());
                                        if this.size != size {
                                            this.size = size;
                                            // Another paper may fit better now. What is said while a
                                            // frame is being made is not heard, so it is said after it.
                                            if this.wanted() != this.paper || this.shown.is_none() {
                                                cx.defer(move |cx| again.update(cx, |_, cx| cx.notify()));
                                            }
                                        }
                                        if this.fits {
                                            let (old, new) = (this.eye.scale, this.fitted());
                                            this.eye.at.1 = ROUND + (this.eye.at.1 - ROUND) * new / old;
                                            this.eye.scale = new;
                                        }
                                        this.hold();
                                    });
                                }
                            },
                            move |bounds, (), window, cx| {
                                let (made, sprites, pictures) = this.read_with(cx, |this, _| {
                                    (this.made.clone(), this.sprites.clone(), this.pictures.clone())
                                });
                                let Some(facts) = &made.facts else { return };
                                this.update(cx, |this, cx| {
                                    let scene = Scene {
                                        facts,
                                        sheet: &made.sheet,
                                        places: &made.places,
                                        eye: this.eye,
                                        hover: this.hover,
                                        chosen: this.at.and_then(|at| Some(this.spot(at)?.what)),
                                        found: &this.found_set,
                                        stops: this.stops.as_ref(),
                                    };
                                    paint::paint(&scene, (&sprites, &pictures), bounds, window, cx);
                                });
                            },
                        )
                        .size_full(),
                    ),
            )
            .when(!ready && self.session.read(cx).document().devices.len() > LARGE, |el| {
                el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Working out the sheet"),
                )
            })
            .when(!self.alone && !empty && ready, |el| {
                el.children(self.verdict(cx))
                    .children(self.card(window, cx))
                    .children(self.slip(window, cx))
                    .child(self.corner(cx))
            })
            .when(!self.alone && empty, |el| el.child(self.nothing(cx)))
    }
}

/// "A, B, C and 9 more"
fn shortened(all: &[String]) -> String {
    match all.len().saturating_sub(6) {
        0 => all.join(", "),
        more => format!("{} and {more} more", all[..6].join(", ")),
    }
}

impl Render for SheetView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow(cx);
        if self.alone {
            return div().size_full().flex().child(self.stage(window, cx)).into_any_element();
        }
        let header = self.header(window, cx);
        let stage = self.stage(window, cx);
        div()
            .id("sheet")
            .key_context(act::SHEET)
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .on_action(cx.listener(|this, _: &act::PutBack, window, cx| this.escape(window, cx)))
            .on_action(cx.listener(|this, _: &act::Fit, _, cx| this.fit(cx)))
            .on_action(cx.listener(|this, _: &act::ZoomIn, _, cx| this.zoom(1.25, None, cx)))
            .on_action(cx.listener(|this, _: &act::ZoomOut, _, cx| this.zoom(1. / 1.25, None, cx)))
            .on_action(cx.listener(|this, _: &act::NextPage, _, cx| this.turn_page(true, cx)))
            .on_action(cx.listener(|this, _: &act::PreviousPage, _, cx| this.turn_page(false, cx)))
            .on_action(cx.listener(|this, _: &act::Undo, _, cx| {
                this.session.update(cx, |s, cx| s.undo(cx));
            }))
            .on_action(cx.listener(|this, _: &act::Redo, _, cx| {
                this.session.update(cx, |s, cx| s.redo(cx));
            }))
            .on_action(cx.listener(
                |this, _: &act::WhatStops, _, cx| {
                    if this.stops.is_some() { this.calm(cx) } else { this.ask(cx) }
                },
            ))
            .on_action(cx.listener(|this, _: &act::Find, window, cx| {
                this.find.update(cx, |input, cx| input.focus(window, cx));
                window.dispatch_action(Box::new(component::input::SelectAll), cx);
            }))
            .on_action(cx.listener(|this, _: &act::Enter, _, cx| {
                if let Some(at) = this.at {
                    this.take_spot(at, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &act::ShowDrawn, _, cx| {
                if let Some(Key::Device(id)) = this.key.clone() {
                    cx.emit(SheetEvent::ShowDevice(id));
                }
            }))
            .on_action(cx.listener(|this, _: &act::ToPlan, _, cx| {
                cx.emit(SheetEvent::Go(Face::Plan, this.key.clone()));
            }))
            .on_action(cx.listener(|this, _: &act::ToRooms, _, cx| {
                cx.emit(SheetEvent::Go(Face::Rooms, this.key.clone()));
            }))
            .on_action(cx.listener(|this, _: &act::Up, _, cx| this.step((0., -1.), cx)))
            .on_action(cx.listener(|this, _: &act::Down, _, cx| this.step((0., 1.), cx)))
            .on_action(cx.listener(|this, _: &act::Left, _, cx| this.step((-1., 0.), cx)))
            .on_action(cx.listener(|this, _: &act::Right, _, cx| this.step((1., 0.), cx)))
            .child(header)
            .child(stage)
            .into_any_element()
    }
}

impl crate::beneath::Beneath for SheetView {
    fn something_at(&self, at: Point<Pixels>, _: &App) -> bool {
        self.aim(at).is_some()
    }

    fn is_framing(&self) -> bool {
        self.hover.is_some()
    }

    fn carry(&mut self, by: Point<Pixels>, cx: &mut Context<Self>) {
        self.eye.at = (self.eye.at.0 + f32::from(by.x), self.eye.at.1 + f32::from(by.y));
        self.fits = false;
        cx.notify();
    }

    fn stands(&self, _: &App) -> String {
        format!("{:?} {:?} {:?}", self.eye, self.key, self.stops.as_ref().map(|s| s.ask.minute))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    // By name, as all of it would bring another `test` along.
    use gpui_kit::{AppContext as _, TestAppContext, component::ThemeMode, point, px, size};
    use nexmap_export::onesheet::{What, marks::Shape};
    use nexmap_model::Rect;
    use nexmap_running::{examples, sizes};

    use super::SheetView;
    use crate::editor::Session;

    #[gpui_kit::test]
    fn every_picture_on_the_pages_is_pressed_where_it_is_drawn(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(ThemeMode::Dark, cx);
        });
        let mut pressed = 0;
        for design in [examples::home(), examples::office(), sizes::office(), examples::large(60, 540)] {
            let session = cx.new(|_| Session::new(design));
            let (view, cx) = cx.add_window_view(|window, cx| SheetView::new(session, window, cx));
            cx.simulate_resize(size(px(1280.), px(800.)));
            cx.run_until_parked();
            view.update(cx, |view, _| {
                assert!(!view.made.sheet.pages.is_empty());
                for scale in [0.1, 0.3, 0.45, 0.8, 1., 2.5] {
                    view.eye.scale = scale;
                    for (p, page) in view.made.sheet.pages.iter().enumerate() {
                        for mark in &page.marks {
                            let (Some(owner), Shape::Model { at, side, .. } | Shape::Symbol { at, side, .. }) =
                                (mark.owner, &mark.shape)
                            else {
                                continue;
                            };
                            let area = Rect { x: at.x, y: at.y, width: *side, height: *side };
                            let [x, y, w, h] = view.made.places.on(p, page.scale, &area);
                            let middle = point(
                                px((x + w / 2.) * scale + view.eye.at.0),
                                px((y + h / 2.) * scale + view.eye.at.1),
                            );
                            let found = view.aim(view.origin + middle).and_then(|at| view.spot(at));
                            let right = found.is_some_and(|spot| match spot.what {
                                What::Thing(thing) => thing == owner,
                                What::Group(group) => view.made.sheet.groups[group].contains(&owner),
                                // A whole room on the first page is a way to its own page.
                                What::Page(_) => !page.spots.iter().any(|s| {
                                    let (across, down) = (at.x + side / 2. - s.at.x, at.y + side / 2. - s.at.y);
                                    s.what == What::Thing(owner)
                                        && (0. ..s.at.width).contains(&across)
                                        && (0. ..s.at.height).contains(&down)
                                }),
                                What::Help(_) => false,
                            });
                            assert!(right, "thing {owner} on page {p} at {scale}: {found:?}");
                            pressed += 1;
                        }
                    }
                }
            });
        }
        assert!(pressed > 1000, "{pressed}");
    }
}
