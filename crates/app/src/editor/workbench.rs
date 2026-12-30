//! The network editor's window: the canvas and everything around it.

use std::{rc::Rc, time::Duration};

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        menu::{DropdownMenu as _, PopupMenuItem},
        switch::Switch,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::{
    Severity,
    rules::{find_restated, rule_label},
    topology::display_name,
};
use nexmap_export::config::is_configurable;
use nexmap_library::{Task as ToDo, VersionReason};
use nexmap_model::{Camera, CustomRule, DeviceType, Document, Id, Point, View};
use nexmap_plan::{
    colour::ColourBy,
    sites::{self, Level},
    templates,
};

use super::{
    actions::*,
    analysis::Analysis,
    canvas::{Canvas, CanvasEvent},
    fields::{self, Field, icon_button},
    floating::afloat,
    inspector::{Inspector, InspectorEvent},
    lesson::Lesson,
    library::{Carried, Kind, Library, LibraryEvent, art, described},
    panels::{Panel, PanelEvent, Tab},
    picker::{Choice, Picker, PickerEvent},
    review::{Ask, Review},
    session::{Event, Notice, Session},
    sites::{BySite, Chosen, Overview, OverviewEvent, key_of},
    spots::Spot,
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    keys,
    overlay::Dismissed,
    rack::Offer,
    theme::{MONO, Signal},
    tour::{mark, marked},
    ui::{Tone, eyebrow, mid_sentence},
    watch::{self, Note, Watcher},
};

/// Things that belong to the app rather than to the design. The shell acts on them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkbenchEvent {
    /// Leave the project and go back to the list of them.
    Home,
    Save,
    Export,
    Import,
    /// Show one of the project's racks.
    OpenRack(Id),
    /// Show this gear in its racks, which has no power, and what is suggested for it.
    WithoutPower(Vec<Id>),
    /// Show the starter configuration of the selected device, or of them all.
    Configs,
    /// Make labels for what is selected, or for everything.
    Labels,
    /// Open the ports and parts of a device.
    EditPorts(Id),
    /// Ask for an earlier version, then give it to [`Workbench::compare_with`].
    ChooseVersion,
    /// What is on the clipboard may be rows or command output to import.
    Paste,
    /// Write down a task about this device.
    AddTask(Id),
}

/// Which edge is being dragged, with the pointer and size it started from.
#[derive(Clone, Copy)]
struct Resizing {
    side: Side,
    from: Pixels,
    size: Pixels,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
    Bottom,
}

struct Pane {
    open: bool,
    size: Pixels,
    range: (Pixels, Pixels),
}

impl Pane {
    fn resize(&mut self, to: Pixels) {
        self.size = to.clamp(self.range.0, self.range.1);
    }
}

pub struct Workbench {
    pub(super) session: Entity<Session>,
    canvas: Entity<Canvas>,
    library: Entity<Library>,
    inspector: Entity<Inspector>,
    panel: Entity<Panel>,
    analysis: Entity<Analysis>,
    left: Pane,
    right: Pane,
    bottom: Pane,
    resizing: Option<Resizing>,
    /// Panels are chosen to suit the window the first time its size is known.
    settled: bool,
    finding: Option<(Entity<Picker>, Subscription)>,
    pub(super) views_open: bool,
    /// What the shell says about saving, when it knows more than "not saved yet".
    save_note: Option<(Tone, SharedString)>,
    notice: Option<(Notice, Task<()>)>,
    /// The state of the design that the notice is about.
    said_of: u64,
    /// A change being worked out, or shown before it is made.
    pub(super) review: Option<Review>,
    /// Rack gear that is not on the diagram.
    offer: Entity<Offer>,
    /// An example that is gone through, step by step.
    pub(super) lesson: Option<Lesson>,
    /// The sites as cards, over the drawing.
    pub(super) overview: Option<(Entity<Overview>, Subscription)>,
    /// How finely the design was split last.
    level: Level,
    /// The question of how to tidy by site.
    pub(super) by_site: Option<(Entity<BySite>, [Subscription; 2])>,
    /// What a tour would point at.
    pub(super) shown: std::cell::RefCell<super::touring::Shown>,
    /// The word about a task that was just made or done.
    note: Option<Entity<Note>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<WorkbenchEvent> for Workbench {}

impl Focusable for Workbench {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.canvas.focus_handle(cx)
    }
}

impl Workbench {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let canvas = cx.new(|cx| Canvas::new(session.clone(), cx));
        canvas.update(cx, |canvas, _| canvas.chrome = true);
        let analysis = cx.new(|cx| Analysis::new(session.clone(), cx));
        let library = cx.new(|cx| Library::new(session.clone(), window, cx));
        let inspector = cx.new(|cx| Inspector::new(session.clone(), analysis.clone(), cx));
        let panel = cx.new(|cx| Panel::new(session.clone(), canvas.clone(), analysis.clone(), window, cx));

        let subscriptions = vec![
            cx.subscribe_in(&session, window, |this, _, event, window, cx| {
                match event {
                    Event::Notice(notice) => this.say(notice.clone(), cx),
                    Event::Edited => this.forget_done(cx),
                    Event::Propose(ask) => this.propose(ask.clone(), window, cx),
                    _ => {}
                }
                cx.notify();
            }),
            cx.subscribe(&library, |this, _, LibraryEvent::Add(carried), cx| {
                this.add(carried, None, cx);
            }),
            cx.subscribe_in(&canvas, window, |this, _, event, _, cx| match event {
                CanvasEvent::ColourBy(by) => this.colour_by(*by, cx),
                CanvasEvent::Picked(id) => this.panel.update(cx, |panel, cx| panel.picked(id, cx)),
                CanvasEvent::StressChanged => {
                    // A test shows what is lost now, and the list what would not be.
                    if this.canvas.read(cx).is_stress_testing() {
                        this.panel.read(cx).helps.clone().update(cx, |helps, cx| helps.close(cx));
                    }
                    cx.notify();
                }
                CanvasEvent::PastedOther => cx.emit(WorkbenchEvent::Paste),
            }),
            cx.observe(&analysis, |this, analysis, cx| {
                let (colour, marks) = (analysis.read(cx).colour.clone(), analysis.read(cx).marks.clone());
                this.canvas.update(cx, |canvas, cx| {
                    if !Rc::ptr_eq(&canvas.marks, &marks) {
                        canvas.marks = marks;
                        cx.notify();
                    }
                    if canvas.colour.as_ref().map(std::sync::Arc::as_ptr)
                        != colour.as_ref().map(std::sync::Arc::as_ptr)
                    {
                        canvas.set_colour(colour, cx);
                    }
                });
                cx.notify();
            }),
            cx.observe(&canvas, |_, _, cx| cx.notify()),
            cx.subscribe_in(&panel, window, |this, _, event, window, cx| match event {
                PanelEvent::Open => this.show(Side::Bottom, true, cx),
                PanelEvent::Grow(least) => {
                    let most = window.viewport_size().height * 0.45;
                    let size = this.bottom.size.max((*least).min(most));
                    this.bottom.resize(size);
                    cx.notify();
                }
                PanelEvent::Close => this.show(Side::Bottom, false, cx),
                PanelEvent::ChooseVersion => cx.emit(WorkbenchEvent::ChooseVersion),
                PanelEvent::FocusCanvas => this.canvas.focus_handle(cx).focus(window, cx),
                PanelEvent::PointOut(spot) => this.point_out(spot.clone(), cx),
                PanelEvent::OpenRack(id) => cx.emit(WorkbenchEvent::OpenRack(id.clone())),
                PanelEvent::WithoutPower => this.show_without_power(cx),
            }),
            cx.subscribe(&inspector, |this, _, event, cx| this.heard_details(event, cx)),
        ];
        let offer = cx.new(|cx| Offer::new(session.clone(), false, cx));
        Self {
            session,
            offer,
            lesson: None,
            overview: None,
            level: Level::default(),
            by_site: None,
            shown: Default::default(),
            canvas,
            library,
            inspector,
            panel,
            analysis,
            left: Pane { open: true, size: px(236.), range: (px(200.), px(420.)) },
            right: Pane { open: true, size: px(292.), range: (px(248.), px(520.)) },
            bottom: Pane { open: false, size: px(248.), range: (px(140.), px(640.)) },
            resizing: None,
            settled: false,
            finding: None,
            views_open: false,
            save_note: None,
            notice: None,
            said_of: 0,
            review: None,
            note: None,
            _subscriptions: subscriptions,
        }
    }

    /// Shows the tasks that go with the design: at the findings, on the drawing and in the
    /// panel of a device.
    pub(crate) fn follow_tasks(&mut self, tasks: &Entity<Watcher>, cx: &mut Context<Self>) {
        self.panel.update(cx, |panel, cx| panel.follow_tasks(tasks.clone(), cx));
        self.inspector.update(cx, |inspector, cx| inspector.follow_tasks(tasks.clone(), cx));
        self.note = Some(cx.new(|cx| Note::new(tasks, cx)));
        self._subscriptions.push(cx.observe(tasks, |this, tasks, cx| {
            let marked = tasks.read(cx).marked().clone();
            this.canvas.update(cx, |canvas, cx| {
                if !Rc::ptr_eq(&canvas.tasked, &marked) {
                    canvas.show_tasked(marked, cx);
                }
            });
        }));
    }

    /// Looks at what a task is about, or at the list of them.
    pub(crate) fn show_task(&mut self, task: Option<&ToDo>, cx: &mut Context<Self>) {
        let subject =
            task.and_then(|task| task.watch.as_ref()).into_iter().flat_map(|watch| &watch.subject.objects);
        let document = self.session.read(cx).document();
        let there = |id: &&Id| document.devices.contains(id.as_str()) || document.links.contains(id.as_str());
        let about: Vec<Id> = match task.and_then(|task| task.object.as_ref()) {
            Some(object) if there(&object) => vec![object.clone()],
            _ => subject.filter(there).cloned().collect(),
        };
        self.session.update(cx, |session, cx| match about.is_empty() {
            true => session.select(Default::default(), false, cx),
            false => session.reveal(about, cx),
        });
        self.show(Side::Right, true, cx);
    }

    /// Reads pictures again whose reading was cut off.
    pub fn retry_pictures(&mut self, cx: &mut Context<Self>) {
        self.canvas.update(cx, |canvas, cx| canvas.retry_pictures(cx));
    }

    /// Opens the looks of a type in the library.
    pub fn show_looks(&mut self, kind: DeviceType, window: &mut Window, cx: &mut Context<Self>) {
        self.library.update(cx, |library, cx| library.open_looks(Some(kind), window, cx));
    }

    /// Looks for something in the library.
    pub fn search_library(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.library.update(cx, |library, cx| library.search_for(text, window, cx));
    }

    pub fn session(&self) -> &Entity<Session> {
        &self.session
    }

    /// Stores what is still being typed on the drawing, before the design is saved or left.
    pub fn keep_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.canvas.update(cx, |canvas, cx| canvas.keep_typed(window, cx));
    }

    pub fn canvas(&self) -> &Entity<Canvas> {
        &self.canvas
    }

    pub(crate) fn analysis(&self) -> &Entity<Analysis> {
        &self.analysis
    }

    /// Opens the inspector at one of its fields.
    pub(super) fn point_out(&mut self, spot: Spot, cx: &mut Context<Self>) {
        self.show(Side::Right, true, cx);
        self.inspector.update(cx, |inspector, cx| inspector.point_out(spot, cx));
    }

    /// Does what was asked for among the details, here or beside another side.
    pub(crate) fn heard_details(&mut self, event: &InspectorEvent, cx: &mut Context<Self>) {
        match event {
            InspectorEvent::Places => self.open_tab(Tab::Places, cx),
            InspectorEvent::Config => self.show_config(cx),
            InspectorEvent::Labels => cx.emit(WorkbenchEvent::Labels),
            InspectorEvent::EditPorts => self.edit_ports(cx),
            InspectorEvent::WithoutPower => self.show_without_power(cx),
        }
    }

    #[cfg(feature = "frames")]
    pub(super) fn inspector(&self) -> &Entity<Inspector> {
        &self.inspector
    }

    pub fn panel(&self) -> &Entity<Panel> {
        &self.panel
    }

    /// Replaces what the bars say about saving. `None` goes back to working it out
    /// from the design.
    pub fn set_save_note(&mut self, note: Option<(Tone, SharedString)>, cx: &mut Context<Self>) {
        self.save_note = note;
        cx.notify();
    }

    /// Shows how the design differs from an earlier one.
    pub fn compare_with(&mut self, name: impl Into<SharedString>, before: Document, cx: &mut Context<Self>) {
        self.panel.update(cx, |panel, cx| panel.compare_with(name.into(), before, cx));
    }

    /// Opens the text editor on some NexText, which changes nothing until it is applied.
    pub fn open_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.panel.update(cx, |panel, cx| {
            panel.open(Tab::Text, cx);
            panel.set_text(text, window, cx);
        });
    }

    /// Opens one of the panels along the bottom.
    pub fn open_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.panel.update(cx, |panel, cx| panel.open(tab, cx));
    }

    /// Opens the list of what would help most.
    /// A change is shown before it is made, over all the rest.
    pub fn has_a_dialog(&self) -> bool {
        self.review.is_some()
    }

    pub fn ask_what_helps(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panel.update(cx, |panel, cx| panel.ask_what_helps(window, cx));
    }

    /// Shows a few words for a moment.
    pub fn say(&mut self, notice: Notice, cx: &mut Context<Self>) {
        if !notice.remark {
            audio::play(if notice.refused { Sound::Error } else { Sound::Success }, cx);
        }
        let gone = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(6)).await;
            let _ = this.update(cx, |this, cx| {
                this.notice = None;
                cx.notify();
            });
        });
        self.notice = Some((notice, gone));
        self.said_of = self.session.read(cx).editor().revision();
        cx.notify();
    }

    /// What was said to be done is no longer so once it is taken back, and old after another
    /// change.
    fn forget_done(&mut self, cx: &App) {
        let now = self.session.read(cx).editor().revision();
        self.notice.take_if(|(notice, _)| !notice.refused && !notice.remark && self.said_of != now);
    }

    /// What the designer says over the drawing. Used by tests.
    pub fn notice_words(&self) -> Option<SharedString> {
        self.notice.as_ref().map(|(notice, _)| notice.text.clone())
    }

    /// What the drawing is coloured by.
    pub fn coloured_by(&self, cx: &gpui_kit::App) -> Option<ColourBy> {
        self.analysis.read(cx).colour_by()
    }

    /// Shows the starter configuration of what is selected, or says why there is none.
    fn add_task(&mut self, cx: &mut Context<Self>) {
        let chosen: Vec<Id> = self.session.read(cx).selected_devices().map(|d| d.id.clone()).collect();
        match chosen.as_slice() {
            [device] => cx.emit(WorkbenchEvent::AddTask(device.clone())),
            _ => {
                let text = "Select one device to add a task about it.";
                self.say(Notice::refused(text), cx);
            }
        }
    }

    fn edit_ports(&mut self, cx: &mut Context<Self>) {
        let chosen: Vec<Id> = self.session.read(cx).selected_devices().map(|d| d.id.clone()).collect();
        match chosen.as_slice() {
            [device] => cx.emit(WorkbenchEvent::EditPorts(device.clone())),
            _ => {
                let text = "Select one device to open its ports and parts.";
                self.say(Notice::refused(text), cx);
            }
        }
    }

    fn show_config(&mut self, cx: &mut Context<Self>) {
        let takes: Vec<bool> = self.session.read(cx).selected_devices().map(is_configurable).collect();
        if !takes.is_empty() && !takes.contains(&true) {
            let text =
                "What is selected takes no configuration. Switches, routers, firewalls and the like do.";
            return self.say(Notice::refused(text), cx);
        }
        cx.emit(WorkbenchEvent::Configs);
    }

    /// Colours the drawing by VLAN, subnet, place, status or vendor.
    pub fn colour_by(&mut self, by: Option<ColourBy>, cx: &mut Context<Self>) {
        self.analysis.update(cx, |analysis, cx| analysis.set_colour_by(by, cx));
        if by.is_none() {
            self.canvas.update(cx, |canvas, cx| canvas.set_colour(None, cx));
        }
    }

    fn pane(&mut self, side: Side) -> &mut Pane {
        match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
            Side::Bottom => &mut self.bottom,
        }
    }

    fn show(&mut self, side: Side, open: bool, cx: &mut Context<Self>) {
        let pane = self.pane(side);
        if pane.open != open {
            pane.open = open;
            audio::play(if open { Sound::Open } else { Sound::Close }, cx);
            if side == Side::Bottom {
                self.panel.update(cx, |panel, cx| panel.set_shown(open, cx));
            }
            cx.notify();
        }
    }

    /// Opens the library, and closes the inspector if there is room for only one.
    pub(super) fn open_left(&mut self, alone: bool, cx: &mut Context<Self>) {
        self.show(Side::Left, true, cx);
        if alone {
            self.show(Side::Right, false, cx);
        }
    }

    fn toggle(&mut self, side: Side, cx: &mut Context<Self>) {
        let open = !self.pane(side).open;
        self.show(side, open, cx);
    }

    fn add(&mut self, carried: &Carried, at: Option<Point>, cx: &mut Context<Self>) {
        if carried.hardware.is_none() {
            carried.kind.remember(cx);
        }
        let hardware = carried.hardware;
        self.canvas.update(cx, |canvas, cx| {
            let build = |d: &mut nexmap_model::Device| {
                if let Some(hardware) = hardware {
                    hardware.apply(d);
                }
            };
            canvas.add_built(carried.kind.clone(), at, build, cx)
        });
    }

    /// Runs something the canvas knows how to do, whichever panel has the keyboard.
    fn on_canvas(&self, action: &dyn Action, window: &mut Window, cx: &mut Context<Self>) {
        self.canvas.focus_handle(cx).focus(window, cx);
        window.dispatch_action(action.boxed_clone(), cx);
    }

    pub(super) fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let document = self.session.read(cx).document();
        let text = |t: &Option<String>| t.clone().unwrap_or_default();
        let devices = document.devices.iter().map(|d| Choice {
            key: d.id.to_string().into(),
            icon: Some(art(&d.device_type).icon()),
            title: display_name(d).to_owned().into(),
            detail: text(&d.management_ip).into(),
            also: format!(
                "{} {} {} {} {} {}",
                format_args!("{} {}", d.device_type.label(), described(d)),
                text(&d.role),
                text(&d.vendor),
                text(&d.model),
                text(&d.location),
                text(&d.asset_tag)
            )
            .to_lowercase(),
            deep: false,
        });
        let links = document.links.iter().filter_map(|l| {
            Some(Choice {
                key: l.id.to_string().into(),
                icon: Some(Icon::Link),
                title: l.name.clone().filter(|n| !n.is_empty())?.into(),
                detail: text(&l.bandwidth).into(),
                also: String::new(),
                deep: false,
            })
        });
        let choices: Vec<Choice> = devices.chain(links).collect();
        let picker = cx.new(|cx| {
            Picker::new(choices, "Find a device or link", "Nothing here matches that.", window, cx)
        });
        picker.update(cx, |picker, cx| picker.focus(window, cx));
        let picked = cx.subscribe_in(&picker, window, |this, _, event, window, cx| {
            if let PickerEvent::Picked(key) = event {
                let id = Id::from(key.as_ref());
                this.session.update(cx, |session, cx| session.reveal(vec![id], cx));
            }
            this.finding = None;
            this.canvas.focus_handle(cx).focus(window, cx);
            cx.notify();
        });
        self.finding = Some((picker, picked));
        cx.notify();
    }

    /// Shows the sites as cards, or goes back to the drawing, which stays as it is.
    pub(super) fn toggle_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overview.is_some() {
            return self.close_overview(window, cx);
        }
        let (session, analysis) = (self.session.clone(), self.analysis.clone());
        let overview = cx.new(|cx| Overview::new(session, analysis, window, cx));
        let current = self.session.read(cx);
        // Where one is now is where it begins.
        let (level, at) = match current.focus() {
            Some(focus) => (focus.level, Some(focus.key.clone())),
            None => {
                let device = current.selected_devices().next().map(|d| d.id.clone());
                (self.level, device.and_then(|id| key_of(current.document(), self.level, &id)))
            }
        };
        overview.update(cx, |overview, cx| {
            overview.level = level;
            overview.choose(at, cx);
        });
        let events = cx.subscribe_in(&overview, window, |this, _, event, window, cx| match event {
            OverviewEvent::Open(level, key) => {
                this.level = *level;
                this.close_overview(window, cx);
                audio::play(Sound::Open, cx);
                this.session.update(cx, |session, cx| {
                    let split = sites::split(session.document(), *level);
                    session.focus_on(&split, *level, key, cx)
                });
            }
            OverviewEvent::Close => this.close_overview(window, cx),
            OverviewEvent::Places => {
                this.close_overview(window, cx);
                this.open_tab(Tab::Places, cx);
            }
            OverviewEvent::Tidy => {
                this.close_overview(window, cx);
                this.ask_how_to_tidy(window, cx);
            }
        });
        overview.focus_handle(cx).focus(window, cx);
        audio::play(Sound::Open, cx);
        self.overview = Some((overview, events));
        self.canvas.update(cx, |canvas, cx| {
            canvas.covered = true;
            cx.notify();
        });
        cx.notify();
    }

    /// The overview of the sites, while it is open.
    pub fn overview(&self) -> Option<&Entity<Overview>> {
        self.overview.as_ref().map(|(overview, _)| overview)
    }

    fn close_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((overview, _)) = self.overview.take() {
            self.level = overview.read(cx).level;
            self.canvas.update(cx, |canvas, cx| {
                canvas.covered = false;
                cx.notify();
            });
            self.canvas.focus_handle(cx).focus(window, cx);
            cx.notify();
        }
    }

    /// Asks what to keep together, and then tidies.
    pub(super) fn ask_how_to_tidy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let document = self.session.read(cx).document().clone();
        if sites::split(&document, Level::Site).places() == 0 {
            let text =
                "No device says where it is yet. Add your sites under Places, then put devices in them.";
            self.open_tab(Tab::Places, cx);
            return self.say(Notice::refused(text), cx);
        }
        // All of it moves, so all of it is shown.
        self.session.update(cx, |session, cx| session.leave_focus(cx));
        if self.canvas.read(cx).is_stress_testing() {
            self.canvas.update(cx, |canvas, cx| canvas.end_stress_test(cx));
        }
        let level = self.level;
        let asked = cx.new(|cx| BySite::new(document, level, cx));
        let events = [
            cx.subscribe_in(&asked, window, |this, _, _: &Dismissed, window, cx| {
                this.by_site = None;
                this.canvas.focus_handle(cx).focus(window, cx);
                cx.notify();
            }),
            cx.subscribe_in(&asked, window, |this, _, Chosen(plan), window, cx| {
                this.by_site = None;
                this.level = plan.level;
                this.canvas.focus_handle(cx).focus(window, cx);
                this.propose(Ask::Sites(*plan), window, cx);
            }),
        ];
        asked.focus_handle(cx).focus(window, cx);
        self.by_site = Some((asked, events));
        cx.notify();
    }

    /// Moves the keyboard round the canvas and the panels that are open.
    fn next_region(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let mut regions = vec![self.canvas.focus_handle(cx)];
        if self.right.open {
            regions.push(self.inspector.read(cx).focus.clone());
        }
        if self.bottom.open {
            regions.push(self.panel.read(cx).focus.clone());
        }
        if self.left.open {
            regions.push(self.library.read(cx).focus.clone());
        }
        let here = regions.iter().position(|r| r.contains_focused(window, cx)).unwrap_or(0) as isize;
        let next = (here + by).rem_euclid(regions.len() as isize) as usize;
        if let Some(region) = regions.get(next) {
            region.focus(window, cx);
            // Panels hand the keyboard to their first control.
            if next > 0 {
                window.focus_next(cx);
            }
        }
        cx.notify();
    }

    fn save_view(&mut self, cx: &mut Context<Self>) {
        let canvas = self.canvas.read(cx);
        let (viewport, projection) = (canvas.viewport(), canvas.projection());
        self.session.update(cx, |session, cx| {
            let document = session.document();
            let mut view = View::new(format!("View {}", document.views.len() + 1));
            view.hidden_layers =
                document.layers.iter().filter(|l| !l.visible).map(|l| l.id.clone()).collect();
            view.camera =
                Some(Camera { tx: viewport.offset.x, ty: viewport.offset.y, scale: viewport.scale });
            view.projection = Some(projection);
            session.edit("Save view", cx, |document| {
                document.views.insert(view);
            })
        });
    }

    pub fn show_view(&mut self, id: &Id, cx: &mut Context<Self>) {
        let Some(view) = self.session.read(cx).document().views.get(id.as_str()).cloned() else { return };
        self.session.update(cx, |session, cx| session.show_layers(&view, cx));
        self.canvas.update(cx, |canvas, cx| canvas.show_view(&view, None, cx));
    }

    /// Adds a device in the middle of the view, or joined to the one that is selected.
    pub fn add_kind(&mut self, kind: impl Into<Kind>, cx: &mut Context<Self>) {
        let kind = kind.into();
        kind.remember(cx);
        let session = self.session.read(cx);
        let mut chosen = session.selected_devices().map(|d| d.id.clone());
        let only = chosen.next().filter(|_| chosen.next().is_none() && session.selection().len() == 1);
        drop(chosen);
        self.canvas.update(cx, |canvas, cx| {
            let joined = only.and_then(|to| canvas.add_joined(kind.clone(), &to, cx));
            if joined.is_none() {
                canvas.add_device(kind, None, cx);
            }
        });
    }

    /// Puts a ready-made design into this one, beside what is there.
    pub fn insert_template(&mut self, key: &'static str, name: &str, cx: &mut Context<Self>) {
        let mut added = Vec::new();
        self.session.update(cx, |session, cx| {
            let beside = session.bounds();
            session.edit_large(VersionReason::BeforeTemplate, "Insert template", cx, |document| {
                let at = Point::default();
                let Some(ids) = templates::insert(document, key, at) else { return };
                added = ids;
                let Some(beside) = beside else { return };
                // Measured where it landed, then moved clear of the design.
                let area = |document: &Document| {
                    let device = |id: &Id| document.devices.get(id.as_str()).map(|d| d.bounds());
                    let object = |id: &Id| document.objects.get(id.as_str()).map(|o| o.bounds());
                    added.iter().filter_map(|id| device(id).or_else(|| object(id))).reduce(|a, b| a.union(&b))
                };
                let Some(own) = area(document) else { return };
                let (dx, dy) = (beside.x + beside.width + 140. - own.x, beside.y - own.y);
                for id in &added {
                    let move_by = |x: &mut f64, y: &mut f64| (*x, *y) = (*x + dx, *y + dy);
                    if document.devices.update(id.as_str(), |d| move_by(&mut d.x, &mut d.y)).is_none() {
                        document.objects.update(id.as_str(), |o| move_by(&mut o.x, &mut o.y));
                    }
                }
            });
            if !added.is_empty() {
                session.reveal(added.clone(), cx);
            }
        });
        if !added.is_empty() {
            self.say(Notice::done(format!("{name} is beside your design.")), cx);
        }
    }

    /// Keeps a rule. One that says the same as another takes its place.
    pub fn add_rule(&mut self, rule: CustomRule, cx: &mut Context<Self>) {
        let words = rule_label(&rule);
        let changed = self.session.update(cx, |session, cx| {
            let same = find_restated(session.document(), &rule).map(|r| r.id.clone());
            session.edit("Add rule", cx, |document| match same {
                Some(id) => drop(document.custom_rules.update(id.as_str(), |r| r.min = rule.min)),
                None => drop(document.custom_rules.insert(rule)),
            })
        });
        self.open_tab(Tab::Rules, cx);
        let notice = match changed {
            true => Notice::done(format!("Added: {words}")),
            false => Notice::remark("That rule is already here."),
        };
        self.say(notice, cx);
    }

    fn save_state(&self, cx: &App) -> (Tone, SharedString) {
        self.save_note.clone().unwrap_or_else(|| {
            if self.session.read(cx).has_unsaved_changes() {
                (Tone::Warning, "Not saved yet".into())
            } else {
                (Tone::Good, "Saved".into())
            }
        })
    }

    fn top_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let narrow = window.viewport_size().width < px(1080.);
        let (tone, saved) = self.save_state(cx);
        let editor = self.session.read(cx).editor();
        let hint = |what: &str, label: Option<&str>| match label {
            Some(label) => format!("{what} {}", mid_sentence(label)),
            None => format!("Nothing to {}", what.to_lowercase()),
        };
        let undo = (hint("Undo", editor.undo_label()), editor.undo_label().is_none());
        let redo = (hint("Redo", editor.redo_label()), editor.redo_label().is_none());
        let project = Id::from("project");
        // The field is as wide as the name, so the unsaved mark stays beside it.
        let letters = self.session.read(cx).document().project.name.chars().count() as f32;
        let name_width = (letters * 7.6 + 20.).clamp(90., if narrow { 170. } else { 260. });
        let theme = cx.theme();
        let (border, page) = (theme.border, theme.title_bar);
        let rule = || div().w(px(1.)).h(px(18.)).mx_1p5().bg(border);
        let this = cx.weak_entity();
        let emit = |event: WorkbenchEvent| {
            let this = this.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |_, cx| cx.emit(event.clone()));
            }
        };
        let views_list = self.views_open.then(|| self.views_list(window, cx));
        let views = self.session.read(cx).document().views.len();

        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_0p5()
            .h(px(44.))
            .px_2()
            .bg(page)
            .border_b_1()
            .border_color(border)
            .child(marked(
                "to-library",
                icon_button("home", Icon::ArrowLeft, "All projects").on_click(emit(WorkbenchEvent::Home)),
            ))
            .child(rule())
            .child(
                div()
                    .w(px(name_width))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(mark("project-name"))
                    .child(fields::cell(&self.session, Field::ProjectName, &project, window, cx)),
            )
            .child(
                div()
                    .id("saved")
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .px_1()
                    .tooltip({
                        let saved = saved.clone();
                        move |window, cx| component::tooltip::Tooltip::new(saved.clone()).build(window, cx)
                    })
                    .when(tone != Tone::Good, |el| {
                        el.child(div().size(px(6.)).rounded_full().bg(tone.colour(cx)))
                    }),
            )
            .child(rule())
            .child(marked(
                "undo",
                icon_button("undo", Icon::Undo, "Undo")
                    .tooltip(undo.0)
                    .disabled(undo.1)
                    .on_click(cx.listener(|this, _, window, cx| this.on_canvas(&Undo, window, cx))),
            ))
            .child(
                icon_button("redo", Icon::Redo, "Redo")
                    .tooltip(redo.0)
                    .disabled(redo.1)
                    .on_click(cx.listener(|this, _, window, cx| this.on_canvas(&Redo, window, cx))),
            )
            .child(
                div()
                    .relative()
                    .child(
                        Button::new("views")
                            .ghost()
                            .small()
                            .icon(icon(Icon::Show))
                            .when(!narrow, |b| {
                                b.label(if views > 0 { format!("Views {views}") } else { "Views".into() })
                            })
                            .accessibility_label("Saved views")
                            .tooltip("Saved views")
                            .selected(self.views_open)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.views_open = !this.views_open;
                                cx.notify();
                            })),
                    )
                    .children(views_list),
            )
            .child(div().flex_1())
            .child(
                Button::new("find")
                    .outline()
                    .small()
                    .icon(icon(Icon::Search))
                    .when(!narrow, |b| {
                        b.child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .w(px(150.))
                                .text_color(cx.theme().muted_foreground)
                                .child("Find a device")
                                .child(div().font_family(MONO).text_size(px(10.)).child(shortcut("F"))),
                        )
                    })
                    .accessibility_label("Find a device")
                    .on_click(cx.listener(|this, _, window, cx| this.find(window, cx))),
            )
            .child(marked(
                "more",
                icon_button("more", Icon::More, "More").dropdown_menu_with_anchor(Anchor::TopRight, {
                    let this = cx.entity();
                    let focus = self.canvas.focus_handle(cx);
                    let snap = self.canvas.read(cx).grid_snap;
                    let hides = self.session.read(cx).hides_rack_gear();
                    move |menu, _, _| {
                        let open = |tab: Tab| {
                            let this = this.clone();
                            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                                this.update(cx, |this, cx| this.open_tab(tab, cx));
                            }
                        };
                        menu.action_context(focus.clone())
                            .min_w(px(220.))
                            .item(
                                PopupMenuItem::new("Edit as text")
                                    .icon(icon(Icon::Terminal))
                                    .on_click(open(Tab::Text)),
                            )
                            .item(
                                PopupMenuItem::new("Compare versions")
                                    .icon(icon(Icon::Compare))
                                    .on_click(open(Tab::Compare)),
                            )
                            .separator()
                            .menu_with_icon(
                                "Assign addresses",
                                icon(Icon::Address),
                                Box::new(AssignAddresses),
                            )
                            .menu_with_icon("Arrange in rows", icon(Icon::Topology), Box::new(ArrangeInRows))
                            .menu_with_icon("Tidy by site", icon(Icon::Tidy), Box::new(TidyBySite))
                            .menu_with_icon("Overview of sites", icon(Icon::Location), Box::new(ShowSites))
                            .item(
                                PopupMenuItem::new("Show rack-only gear")
                                    .checked(!hides)
                                    .action(Box::new(ToggleRackGear)),
                            )
                            .item(
                                PopupMenuItem::new("Snap to grid")
                                    .checked(snap)
                                    .action(Box::new(ToggleGridSnap)),
                            )
                            .separator()
                            .menu_with_icon("Present", icon(Icon::Fullscreen), Box::new(keys::Present))
                            .menu_with_icon("Logo\u{2026}", icon(Icon::Image), Box::new(keys::EditLogo))
                            .menu_with_icon("Topology outline", icon(Icon::Docs), Box::new(keys::ShowOutline))
                            .menu_with_icon("Import", icon(Icon::Import), Box::new(Import))
                            .menu_with_icon(
                                "Version history",
                                icon(Icon::History),
                                Box::new(keys::ShowHistory),
                            )
                            .separator()
                            .menu_with_icon("Commands", icon(Icon::Search), Box::new(keys::OpenPalette))
                            .menu_with_icon("Settings", icon(Icon::Settings), Box::new(keys::OpenSettings))
                            .menu_with_icon("Take the tour", icon(Icon::Star), Box::new(keys::TakeTour))
                            .menu_with_icon("Read the guide", icon(Icon::External), Box::new(keys::ReadGuide))
                            .menu_with_icon(
                                "Keyboard shortcuts",
                                icon(Icon::Keyboard),
                                Box::new(keys::ShowShortcuts),
                            )
                            .menu_with_icon("Glossary", icon(Icon::Docs), Box::new(keys::ShowGlossary))
                            .menu_with_icon("What's new", icon(Icon::Star), Box::new(keys::ShowNews))
                            .menu_with_icon(
                                "Report a problem",
                                icon(Icon::Warning),
                                Box::new(keys::ReportProblem),
                            )
                            .menu_with_icon("About NexMap", icon(Icon::Info), Box::new(keys::ShowAbout))
                    }
                }),
            ))
            .child(
                Button::new("export")
                    .outline()
                    .small()
                    .icon(icon(Icon::Export))
                    .when(!narrow, |b| b.label("Export"))
                    .accessibility_label("Export")
                    .on_click(emit(WorkbenchEvent::Export)),
            )
            .child(
                Button::new("save")
                    .primary()
                    .small()
                    .ml_1()
                    .label("Save")
                    .on_click(emit(WorkbenchEvent::Save)),
            )
            .child(rule())
            .children(
                [
                    ("library", Icon::SidebarLeft, "Library", Side::Left, self.left.open),
                    ("panels", Icon::BottomPanel, "Panels", Side::Bottom, self.bottom.open),
                    ("inspector", Icon::SidebarRight, "Inspector", Side::Right, self.right.open),
                ]
                .map(|(id, glyph, name, side, open)| {
                    let button = icon_button(id, glyph, name)
                        .selected(open)
                        .toggled(open)
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle(side, cx)));
                    marked(id, button)
                }),
            )
    }

    fn views_list(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let views: Vec<Id> = self.session.read(cx).document().views.ids().cloned().collect();
        let muted = cx.theme().muted_foreground;
        let rows: Vec<Div> = views
            .iter()
            .map(|id| {
                let (show, gone) = (id.clone(), id.clone());
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(div().flex_1().child(fields::cell(&self.session, Field::ViewName, id, window, cx)))
                    .child(
                        Button::new(ElementId::Name(format!("show-{id}").into()))
                            .outline()
                            .xsmall()
                            .label("Show")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.show_view(&show, cx);
                                this.views_open = false;
                                cx.notify();
                            })),
                    )
                    .child(
                        icon_button(
                            ElementId::Name(format!("drop-{id}").into()),
                            Icon::Close,
                            "Delete this view",
                        )
                        .xsmall()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.session.update(cx, |session, cx| {
                                session.edit("Delete view", cx, |document| {
                                    document.views.remove(gone.as_str());
                                })
                            });
                        })),
                    )
            })
            .collect();
        let empty = rows.is_empty();
        let list = afloat(cx)
            .id("views-list")
            .w(px(260.))
            .p_2()
            .flex()
            .flex_col()
            .gap_1()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.views_open = false;
                cx.notify();
            }))
            .child(div().px_1().pb_0p5().child(eyebrow("Views", cx)))
            .when(empty, |el| {
                el.child(div().px_1().pb_1().text_xs().text_color(muted).child(
                    "A view keeps the zoom, the position and which layers show, so you can come back to it.",
                ))
            })
            .children(rows)
            .child(
                Button::new("save-view")
                    .outline()
                    .small()
                    .icon(icon(Icon::Plus))
                    .label("Keep this view")
                    .on_click(cx.listener(|this, _, _, cx| this.save_view(cx))),
            )
            .child(
                div().pt_1p5().mt_1().px_1().border_t_1().border_color(cx.theme().border).child(
                    Switch::new("task-dots")
                        .small()
                        .checked(watch::has_dots(cx))
                        .label("Dots on devices with tasks")
                        .on_change(|on, _, cx| {
                            watch::set_dots(*on, cx);
                            audio::play(Sound::Toggle, cx);
                        }),
                ),
            );
        deferred(anchored().snap_to_window_with_margin(px(8.)).child(div().pt(px(4.)).child(list)))
            .into_any_element()
    }

    fn show_without_power(&self, cx: &mut Context<Self>) {
        let gear = self.analysis.read(cx).no_power.to_vec();
        if !gear.is_empty() {
            cx.emit(WorkbenchEvent::WithoutPower(gear));
        }
    }

    /// What the foot of the window says about the design. Used by tests.
    pub fn verdict(&self, cx: &App) -> String {
        self.found(cx).1
    }

    /// The colour and the words of what was found, and whether they are about the racks.
    fn found(&self, cx: &App) -> (Tone, String, bool) {
        let analysis = self.analysis.read(cx);
        let count = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
        let of = |s: Severity| analysis.issues.iter().filter(|i| i.severity() == s).count();
        let (tone, words) = match (analysis.ready, of(Severity::Error), of(Severity::Warning)) {
            (false, ..) => (Tone::Neutral, "Checking".to_owned()),
            (_, 0, 0) => match (analysis.issues.len(), analysis.no_power_words()) {
                // Nothing is all clear while something in a rack has no power.
                (0, Some(words)) => return (Tone::Neutral, words, true),
                (0, None) => (Tone::Good, "All clear".to_owned()),
                // They are listed under Checks, and none of them is a fault.
                (n, _) => (Tone::Neutral, count(n, "remark")),
            },
            (_, 0, w) => (Tone::Warning, count(w, "warning")),
            (_, e, 0) => (Tone::Bad, count(e, "error")),
            (_, e, w) => (Tone::Bad, format!("{}, {}", count(e, "error"), count(w, "warning"))),
        };
        (tone, words, false)
    }

    fn status_bar(&self, cx: &mut Context<Self>) -> Div {
        let (tone, saved) = self.save_state(cx);
        let session = self.session.read(cx);
        let document = session.document();
        let count = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
        let (issue_tone, issues, in_racks) = self.found(cx);
        let selected = session.selection().len();
        let theme = cx.theme();
        let (muted, border, hover, ring) = (theme.muted_foreground, theme.border, theme.accent, theme.ring);
        let dot = |tone: Tone| div().size(px(6.)).flex_none().rounded_full().bg(tone.colour(cx));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_4()
            .h(px(26.))
            .px_3()
            .border_t_1()
            .border_color(border)
            .bg(theme.title_bar)
            .text_xs()
            .text_color(muted)
            .child(div().flex().items_center().gap_1p5().child(dot(tone)).child(saved))
            .child(
                div()
                    .id("issues")
                    .relative()
                    .child(mark("issues"))
                    .tab_index(0)
                    .role(Role::Button)
                    .aria_label(format!("{issues}. Show what was found"))
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .px_1p5()
                    .h(px(20.))
                    .rounded(px(3.))
                    .border_1()
                    .border_color(transparent_black())
                    .cursor_pointer()
                    .hover(|el| el.bg(hover))
                    .focus_visible(|el| el.border_color(ring))
                    .child(dot(issue_tone))
                    .child(issues)
                    .on_click(cx.listener(move |this, _, _, cx| match in_racks {
                        true => this.show_without_power(cx),
                        false => this.open_tab(Tab::Checks, cx),
                    })),
            )
            .child(div().flex_1())
            .when(selected > 0, |el| {
                el.child(div().text_color(theme.foreground).child(format!("{selected} selected")))
            })
            .child(div().font_family(MONO).child({
                // What is only in the racks would be looked for here in vain.
                let racked = document.devices.iter().filter(|d| d.is_parked()).count();
                let drawn = count(document.devices.len() - racked, "device");
                let links = count(document.links.len(), "link");
                match racked {
                    0 => format!("{drawn} · {links}"),
                    n => format!("{drawn} · {links} · {n} more in the racks"),
                }
            }))
    }

    /// The edge of a panel, which can be dragged, or moved with the arrow keys.
    fn handle(&self, side: Side, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let spark = Signal::of(cx).spark;
        let upright = side != Side::Bottom;
        let held = self.resizing.is_some_and(|r| r.side == side);
        let (name, label) = match side {
            Side::Left => ("size-left", "Library width"),
            Side::Right => ("size-right", "Inspector width"),
            Side::Bottom => ("size-bottom", "Panel height"),
        };
        let size = match side {
            Side::Left => self.left.size,
            Side::Right => self.right.size,
            Side::Bottom => self.bottom.size,
        };
        div()
            .id(name)
            .role(Role::Splitter)
            .aria_label(label)
            .aria_numeric_value(f64::from(size))
            .tab_index(0)
            .absolute()
            .map(|el| match side {
                Side::Left => el.right(px(-3.)).top_0().bottom_0().w(px(6.)).cursor_col_resize(),
                Side::Right => el.left(px(-3.)).top_0().bottom_0().w(px(6.)).cursor_col_resize(),
                Side::Bottom => el.top(px(-3.)).left_0().right_0().h(px(6.)).cursor_row_resize(),
            })
            .flex()
            .items_center()
            .justify_center()
            .group("handle")
            .child(
                div()
                    .when(upright, |el| el.w(px(1.)).h_full())
                    .when(!upright, |el| el.h(px(1.)).w_full())
                    .when(held, |el| el.bg(spark))
                    .group_hover("handle", |el| el.bg(spark)),
            )
            .focus_visible(|el| el.bg(spark.opacity(0.4)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    let from = if upright { event.position.x } else { event.position.y };
                    let size = this.pane(side).size;
                    this.resizing = Some(Resizing { side, from, size });
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                let by = match (event.keystroke.key.as_str(), side) {
                    ("right", Side::Left) | ("left", Side::Right) | ("up", Side::Bottom) => px(16.),
                    ("left", Side::Left) | ("right", Side::Right) | ("down", Side::Bottom) => px(-16.),
                    _ => return,
                };
                let pane = this.pane(side);
                pane.resize(pane.size + by);
                cx.stop_propagation();
                cx.notify();
            }))
    }

    fn toast(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (notice, _) = self.notice.as_ref()?;
        let (tone, glyph) = match notice {
            Notice { refused: true, .. } => (Tone::Bad, Icon::Error),
            Notice { remark: true, .. } => (Tone::Info, Icon::Info),
            _ => (Tone::Good, Icon::Success),
        };
        let colour = tone.colour(cx);
        Some(
            div()
                .absolute()
                .bottom(px(56.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    afloat(cx)
                        .id("notice")
                        .role(if notice.refused { Role::Alert } else { Role::Status })
                        .aria_label(notice.text.clone())
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .max_w(px(520.))
                        .pl_3()
                        .pr_1()
                        .py_1p5()
                        .border_color(colour.opacity(0.45))
                        .text_sm()
                        .child(icon(glyph).small().text_color(colour))
                        .child(div().min_w_0().child(notice.text.clone()))
                        .when(notice.refused && self.session.read(cx).has_refused(), |el| {
                            el.child(
                                Button::new("allow")
                                    .outline()
                                    .xsmall()
                                    .flex_none()
                                    .label("Make it anyway")
                                    .tooltip("Stops enforcing the rule and makes the change, as one step")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.session.update(cx, |session, cx| session.allow_refused(cx));
                                    })),
                            )
                        })
                        .child(icon_button("dismiss", Icon::Close, "Dismiss").xsmall().on_click(
                            cx.listener(|this, _, _, cx| {
                                this.notice = None;
                                cx.notify();
                            }),
                        )),
                )
                .into_any_element(),
        )
    }

    pub(super) fn settle(&mut self, window: &Window) {
        if self.settled {
            return;
        }
        self.settled = true;
        let width = window.viewport_size().width;
        // The drawing keeps the most room. What gives way first is what can be
        // reached another way: devices can be added by double-clicking.
        if width < px(1040.) {
            self.left.open = false;
            self.right.size = px(264.);
        }
        let most = window.viewport_size().height * 0.45;
        self.bottom.resize(self.bottom.size.min(most));
    }
}

/// A shortcut with Command or Control, written the way the system does.
fn shortcut(key: &str) -> String {
    if cfg!(target_os = "macos") { format!("⌘{key}") } else { format!("Ctrl {key}") }
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // It compares every field of everything that is selected. Of a crowd it is drawn again
        // when something changes, and not whenever the pointer moves over the drawing.
        const CROWD: usize = 40;
        let crowded = self.session.read(cx).selection().len() > CROWD;
        let inspector = match self.inspector.clone() {
            view if crowded => view.cached(StyleRefinement::default().size_full()).into_any_element(),
            view => view.into_any_element(),
        };
        self.settle(window);
        let theme = cx.theme();
        let (page, ink, border) = (theme.background, theme.foreground, theme.border);
        let top_bar = self.top_bar(window, cx);
        // The overview has a list of its own, and nothing for the inspector to show.
        let drawing = self.overview.is_none();
        let (left, right, bottom) = (self.left.open && drawing, self.right.open && drawing, self.bottom.open);

        let centre = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(self.canvas.clone())
                    .child(mark("tour-stage"))
                    .when(drawing, |el| el.child(self.tour_marks(cx)))
                    .children(self.lesson_card(cx).filter(|_| drawing))
                    .children(self.overview.as_ref().map(|(overview, _)| overview.clone()))
                    .on_drop(cx.listener(|this, carried: &Carried, window, cx| {
                        let at = this.canvas.read(cx).place_at(window.mouse_position());
                        this.add(carried, at, cx);
                        this.canvas.focus_handle(cx).focus(window, cx);
                    }))
                    .child(
                        div()
                            .absolute()
                            .bottom_3()
                            .left_3()
                            // Clear of the zoom in the corner.
                            .right(px(148.))
                            .flex()
                            .justify_center()
                            // An empty drawing offers the same in its middle.
                            .when(drawing && self.session.read(cx).document().is_drawn(), |el| {
                                el.child(self.offer.clone())
                            }),
                    )
                    .children(self.toast(cx))
                    .children(watch::over_the_drawing(self.note.as_ref()))
                    .children(self.finding.as_ref().map(|(picker, _)| {
                        deferred(
                            div()
                                .absolute()
                                .top_3()
                                .left_0()
                                .right_0()
                                .flex()
                                .justify_center()
                                .child(picker.clone()),
                        )
                    })),
            )
            .child(
                div()
                    .relative()
                    .flex_none()
                    .border_t_1()
                    .border_color(border)
                    .when(bottom, |el| el.h(self.bottom.size))
                    .child(self.panel.clone())
                    .when(bottom, |el| el.child(self.handle(Side::Bottom, cx))),
            );

        div()
            .id("workbench")
            .key_context("Workbench")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(page)
            .text_color(ink)
            .text_sm()
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                let Some(held) = this.resizing else { return };
                if event.pressed_button != Some(MouseButton::Left) {
                    this.resizing = None;
                } else {
                    let moved = match held.side {
                        Side::Left => event.position.x - held.from,
                        Side::Right => held.from - event.position.x,
                        Side::Bottom => held.from - event.position.y,
                    };
                    this.pane(held.side).resize(held.size + moved);
                }
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.resizing.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .on_action(cx.listener(|this, a: &Undo, window, cx| this.on_canvas(a, window, cx)))
            .on_action(cx.listener(|this, a: &Redo, window, cx| this.on_canvas(a, window, cx)))
            .on_action(cx.listener(|this, a: &TidyUp, window, cx| this.on_canvas(a, window, cx)))
            .on_action(cx.listener(|this, _: &Fit, _, cx| this.canvas.update(cx, Canvas::fit)))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| {
                this.canvas.update(cx, |canvas, cx| canvas.zoom(1.25, cx));
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| {
                this.canvas.update(cx, |canvas, cx| canvas.zoom(0.8, cx));
            }))
            .on_action(cx.listener(|this, _: &Find, window, cx| this.find(window, cx)))
            .on_action(cx.listener(|_, _: &Export, _, cx| cx.emit(WorkbenchEvent::Export)))
            .on_action(cx.listener(|_, _: &Import, _, cx| cx.emit(WorkbenchEvent::Import)))
            .on_action(cx.listener(|this, _: &ToggleLibrary, _, cx| this.toggle(Side::Left, cx)))
            .on_action(cx.listener(|this, _: &ToggleInspector, _, cx| this.toggle(Side::Right, cx)))
            .on_action(cx.listener(|this, _: &TogglePanel, _, cx| this.toggle(Side::Bottom, cx)))
            .on_action(cx.listener(|this, _: &NextRegion, window, cx| this.next_region(1, window, cx)))
            .on_action(cx.listener(|this, _: &PreviousRegion, window, cx| this.next_region(-1, window, cx)))
            .on_action(cx.listener(|this, _: &OpenNexText, _, cx| this.open_tab(Tab::Text, cx)))
            .on_action(cx.listener(|this, _: &CompareVersions, _, cx| this.open_tab(Tab::Compare, cx)))
            .on_action(cx.listener(|this, _: &ShowIssues, _, cx| this.open_tab(Tab::Checks, cx)))
            .on_action(cx.listener(|this, _: &ShowInventory, _, cx| this.open_tab(Tab::Inventory, cx)))
            .on_action(cx.listener(|this, _: &ShowLinks, _, cx| this.open_tab(Tab::Links, cx)))
            .on_action(cx.listener(|this, _: &ShowIpPlan, _, cx| this.open_tab(Tab::IpPlan, cx)))
            .on_action(cx.listener(|this, _: &ShowVlans, _, cx| this.open_tab(Tab::Vlans, cx)))
            .on_action(cx.listener(|this, _: &ShowRackTable, _, cx| this.open_tab(Tab::Racks, cx)))
            .on_action(cx.listener(|this, _: &ShowPlaces, _, cx| this.open_tab(Tab::Places, cx)))
            .on_action(cx.listener(|this, _: &ShowSites, window, cx| this.toggle_overview(window, cx)))
            .on_action(cx.listener(|this, _: &TidyBySite, window, cx| this.ask_how_to_tidy(window, cx)))
            .on_action(cx.listener(|this, a: &ToggleRackGear, window, cx| this.on_canvas(a, window, cx)))
            .on_action(cx.listener(|this, a: &LeaveSite, window, cx| this.on_canvas(a, window, cx)))
            .on_action(cx.listener(|this, _: &ShowConfig, _, cx| this.show_config(cx)))
            .on_action(cx.listener(|this, _: &EditPorts, _, cx| this.edit_ports(cx)))
            .on_action(cx.listener(|_, _: &MakeLabels, _, cx| cx.emit(WorkbenchEvent::Labels)))
            .on_action(cx.listener(|this, _: &AddTask, _, cx| this.add_task(cx)))
            .on_action(cx.listener(|this, _: &ShowHealth, _, cx| this.open_tab(Tab::Health, cx)))
            .on_action(cx.listener(|this, _: &WhatHelps, window, cx| this.ask_what_helps(window, cx)))
            .on_action(cx.listener(|this, _: &ShowRules, _, cx| this.open_tab(Tab::Rules, cx)))
            .on_action(cx.listener(|this, _: &FixSafe, window, cx| this.propose(Ask::Safe, window, cx)))
            .on_action(cx.listener(|this, _: &FixRules, window, cx| {
                if this.analysis.read(cx).violations.is_empty() {
                    let document = this.session.read(cx).document();
                    let text = match nexmap_engine::rules::has_rules(document) {
                        true => this.analysis.read(cx).none_broken(document),
                        false => "There are no rules yet.",
                    };
                    return this.say(Notice::remark(text), cx);
                }
                this.propose(Ask::AllRules, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SaveRules, window, cx| this.save_rules(window, cx)))
            .on_action(cx.listener(|this, _: &LoadRules, window, cx| this.choose_rules(window, cx)))
            .on_action(cx.listener(|this, _: &AllowRefused, _, cx| {
                this.session.update(cx, |session, cx| session.allow_refused(cx));
            }))
            .on_action(cx.listener(|this, _: &OpenCalculator, _, cx| {
                this.panel.update(cx, |panel, cx| panel.open_calculator(cx));
            }))
            .on_action(cx.listener(|this, _: &KeepView, _, cx| {
                this.save_view(cx);
                let text = "This view is kept. Find it under Views.";
                this.say(Notice::done(text), cx);
            }))
            .on_action(cx.listener(|this, _: &NoColours, _, cx| this.colour_by(None, cx)))
            .on_action(cx.listener(|this, _: &ColourByVlan, _, cx| {
                this.colour_by(Some(ColourBy::Vlan), cx);
            }))
            .on_action(cx.listener(|this, _: &ColourBySubnet, _, cx| {
                this.colour_by(Some(ColourBy::Subnet), cx);
            }))
            .on_action(cx.listener(|this, _: &ColourBySite, _, cx| {
                this.colour_by(Some(ColourBy::Site), cx);
            }))
            .on_action(cx.listener(|this, _: &ColourByLocation, _, cx| {
                this.colour_by(Some(ColourBy::Location), cx);
            }))
            .on_action(cx.listener(|this, _: &ColourByStatus, _, cx| {
                this.colour_by(Some(ColourBy::Status), cx);
            }))
            .on_action(cx.listener(|this, _: &ColourByVendor, _, cx| {
                this.colour_by(Some(ColourBy::Vendor), cx);
            }))
            .on_action(cx.listener(|this, _: &ColourByCable, _, cx| {
                this.colour_by(Some(ColourBy::Cable), cx);
            }))
            .on_action(cx.listener(|this, _: &CheckPath, _, cx| {
                this.open_tab(Tab::Path, cx);
                this.panel.update(cx, |panel, cx| panel.path_from_selection(cx));
            }))
            .child(top_bar)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(left, |el| {
                        el.child(
                            div()
                                .relative()
                                .flex_none()
                                .w(self.left.size)
                                .h_full()
                                .border_r_1()
                                .border_color(border)
                                .child(self.library.clone())
                                .child(self.handle(Side::Left, cx)),
                        )
                    })
                    .child(centre)
                    .when(right, |el| {
                        el.child(
                            div()
                                .relative()
                                .flex_none()
                                .w(self.right.size)
                                .h_full()
                                .border_l_1()
                                .border_color(border)
                                .child(inspector)
                                .child(self.handle(Side::Right, cx)),
                        )
                    }),
            )
            .child(self.status_bar(cx))
            .children(self.render_review(window, cx))
            .children(self.by_site.as_ref().map(|(asked, _)| asked.clone()))
    }
}
