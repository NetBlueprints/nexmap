//! The export window: what to take away, how, and what it will look like.

use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use futures::{FutureExt as _, future::Shared};
use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _,
        button::{Button, ButtonVariants as _},
        input::{InputEvent, InputState},
        scroll::ScrollableElement as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Icon, Scene};
use nexmap_export::{
    Export,
    progress::{self, Progress},
};
use nexmap_library::{Shape, Side};
use nexmap_model::{Care, Document, Id};
use nexmap_plan::{colour::ColourBy, templates};
use nexmap_rack::buying::There;
use nexmap_rack::kinds::Kinds;
use nexmap_running::plan::Arranged;

use super::{
    Close, Go,
    addresses::{self, Without},
    bits::{Frame, filling, key, mono, notes, nothing, quiet, remark, working},
    formats::{self, Choices, Drawn, GROUPS, Kind, Picture, Reach, Sealed, Shown, View},
    rooms::Rooms,
    save::{self, guard},
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    logo,
    motion::{Mark, MarkLook},
    rack::there::{self, Named, Pick},
    settings,
    store::Store,
    theme::Signal,
    ui::{Tone, eyebrow},
};

pub type Outcome = Result<Arc<Export>, SharedString>;
/// A file being made, how far along it is, and the way to stop it.
#[derive(Clone)]
pub struct Job {
    pub made: Shared<Task<Outcome>>,
    pub progress: Arc<Progress>,
}

/// How often a view asks how far along a job is.
pub(super) const GLANCE: Duration = Duration::from_millis(120);

/// What the window asks of the one that shows it.
pub enum ExportEvent {
    /// Ask where to, and write it. `stay` keeps the window open afterwards.
    Save {
        file: Arc<Export>,
        stay: bool,
    },
    Copied(SharedString),
    Password,
    /// Write what to do when something goes wrong in the notes of this device.
    WriteHelp(Id, SharedString),
    /// Take the addresses of a template out of the design, and not only out of this file.
    TakeOutExamples,
    Close,
}

enum Made {
    Nothing,
    Making {
        job: Job,
        /// The person pressed the button, so the save dialog comes next.
        asked: bool,
    },
    Ready(Arc<Export>),
    Failed(SharedString),
}

/// How the floors of a project went out the last time: without what, whether with racks, and at which
/// scale. It is kept while the app is open.
#[derive(Default)]
struct LastFloors(HashMap<Id, (Kinds, bool, Option<u32>)>);

impl Global for LastFloors {}

/// Projects whose files last went out without names: on the drawing, and on the racks. Kept while the
/// app is open, as whoever makes several files for the same people wants all of them so.
#[derive(Default)]
struct LastBare(HashMap<Id, (bool, bool)>);

impl Global for LastBare {}

/// Where to start.
#[derive(Clone, Debug, Default)]
pub struct Start {
    pub kind: Option<Kind>,
    pub rack: Option<Id>,
    /// Only the racks of one area, or those that have none.
    pub area: Option<Option<Id>>,
    pub selection: HashSet<Id>,
    pub projection: Drawn,
    pub colour_by: Option<ColourBy>,
    /// Which way round the plan of what runs is.
    pub arranged: Arranged,
    /// Whose configuration to show first.
    pub device: Option<Id>,
    /// The floor that is open.
    pub floor: Option<Id>,
    /// What the lists of what to buy take as there.
    pub there: There,
}

pub struct ExportWindow {
    /// Which one of the library this is.
    project: Option<Id>,
    pub(super) design: Document,
    pub(super) choices: Choices,
    pub(super) racks: Vec<(Id, SharedString)>,
    /// The rooms that have racks, and the racks that have no room.
    pub(super) areas: Vec<(Option<Id>, SharedString)>,
    /// Every place that has something in it.
    pub(super) places: Vec<(Id, SharedString)>,
    /// Devices among what is selected.
    pub(super) selected: usize,
    view: Option<Result<View, SharedString>>,
    /// The versions with a name, for what is there already.
    pub(super) versions: Vec<Named>,
    /// The one that was chosen last could not be read.
    pub(super) unread_version: bool,
    /// Its addresses are still those of the template that it began with.
    pub(super) is_example: bool,
    /// Whose notes say what to do when something goes wrong, and whether they do.
    pub(super) help: Option<(Id, bool)>,
    pub(super) help_field: Option<Entity<InputState>>,
    /// Where something in the design looks like a password.
    secrets: Vec<(SharedString, bool)>,
    /// How many devices on hidden layers are on the Sheet and in Lifelines.
    pub(super) hidden_gear: [usize; 2],
    /// The design as it is now has been looked through for them.
    looked: bool,
    /// A file was asked for, and waits for that.
    waits: bool,
    /// It was not made, as something in it looks like a password and nobody had been told.
    held: bool,
    /// What is typed here looks like a password, before it is written and after.
    pub(super) help_secret: bool,
    /// All of them are shown, and not only the first.
    pub(super) all_secrets: bool,
    /// What copies of this project went without before, and this one does so too.
    pub(super) before: Without,
    /// What is on the floors is as it was chosen the last time, and nobody has changed it here.
    pub(super) floors_as_last: bool,
    /// The same for names that are off: on the drawing, and on the racks.
    pub(super) bare_as_last: (bool, bool),
    /// Every kind of thing is offered to be left out, and not only cameras.
    pub(super) all_kinds: bool,
    /// How many pages the Sheet has on each paper, as far as it is known.
    pub(super) sheet_pages: Vec<usize>,
    /// The last picture that was decoded, shown until the next one is.
    drawn: Option<(Shown, Arc<RenderImage>)>,
    /// The pictures that were decoded. They are kept for good unless they are let go of.
    decoded: Vec<Arc<Image>>,
    /// Counts changes, so an answer to an old one is known.
    round: u64,
    /// Counts what was changed in the design from here.
    changes: u64,
    /// Another page is wanted than the one a view is being made of.
    turned: bool,
    /// A view is being made. Changes meanwhile wait for it, so at most one runs.
    busy: bool,
    made: Made,
    /// Whether the project's file has a password. `None` when it has no file.
    pub(super) protected: Option<bool>,
    /// The device whose configuration is shown.
    pub(super) config: Option<Id>,
    /// Where the sheet of labels was last painted.
    pub(super) sheet: Rc<Cell<Bounds<Pixels>>>,
    pub(super) over: Option<usize>,
    /// Fields for a sheet someone measured, made when first needed.
    pub(super) own: Vec<Entity<InputState>>,
    pub(super) focus: FocusHandle,
    rail: FocusHandle,
    rail_scroll: ScrollHandle,
    pub(super) sheet_focus: FocusHandle,
    pub(super) list: UniformListScrollHandle,
    pub(super) lines: UniformListScrollHandle,
    _own: Vec<Subscription>,
}

impl EventEmitter<ExportEvent> for ExportWindow {}

impl Focusable for ExportWindow {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.rail.clone()
    }
}

impl ExportWindow {
    pub fn new(design: Document, project: Option<Id>, start: Start, cx: &mut Context<Self>) -> Self {
        let fleet = nexmap_rack::Fleet::new(&design);
        // One without racks has nothing to draw or to list.
        let areas = fleet.areas().iter().filter(|a| !a.racks.is_empty()).map(|a| {
            let name = match &a.place {
                Some(place) => format!("Room: {}", nexmap_rack::areas::name(&design, Some(place))),
                None => "Racks without a room".into(),
            };
            (a.place.clone(), SharedString::from(name))
        });
        let areas = areas.collect();
        let places = Rooms::of(&design).picks();
        let racks =
            fleet.racks().iter().map(|r| (r.id.clone(), SharedString::from(r.name.clone()))).collect();
        let selected = design.devices.ids().filter(|id| start.selection.contains(*id)).count();
        let mut choices = Choices {
            // A design that is only racks has no diagram to begin with.
            // Nor has Lifelines a plan or a sheet while nothing is in it.
            kind: start.kind.filter(|kind| kind.is_for(&design)).unwrap_or(match Shape::of(&design).only() {
                Some(Side::Racks) => Kind::RackDrawing,
                Some(Side::Services) => Kind::Plan,
                Some(Side::Floors) => Kind::Floor,
                _ => Kind::Diagram,
            }),
            selection: start.selection,
            projection: start.projection,
            colour_by: start.colour_by,
            author: settings::with(cx, |s| s.name.trim().to_owned()),
            unit: settings::length_unit(cx),
            arranged: start.arranged,
            floor: start.floor,
            there: start.there,
            by_kind: settings::with(cx, |s| s.cables_by_kind.then(|| s.cable_colours())),
            logo: logo::on_exports(cx),
            addresses: addresses::shown(cx),
            no_columns: addresses::no_columns(cx),
            ..Choices::default()
        };
        let last = project.as_ref().and_then(|p| cx.try_global::<LastFloors>()?.0.get(p));
        if let Some(own) = last {
            (choices.floor_leave_out, choices.floor_racks, choices.floor_ratio) = own.clone();
        }
        let floors_as_last = last.is_some();
        let bare = project.as_ref().and_then(|p| cx.try_global::<LastBare>()?.0.get(p).copied());
        let bare = bare.unwrap_or_default();
        (choices.labels, choices.names) = (!bare.0, !bare.1);
        // To leave something out does no harm, so that is as before. What puts more into a copy is
        // chosen for each.
        let before = project.as_ref().map(|p| addresses::copies_without(p, cx)).unwrap_or_default();
        choices.leave_out.clone_from(&before.kinds);
        choices.keep_hardware = !before.makers;
        choices.sheet_paper = nexmap_export::onesheet::best_paper(&design);
        if let Some(rack) = start.rack {
            choices.reach = Reach::Rack(rack);
        } else if let Some(area) = start.area {
            choices.reach = Reach::Area(area);
        } else if choices.kind == Kind::Labels && selected > 0 {
            choices.reach = Reach::Selection;
        }
        choices.reach_as_open = true;
        let mut this = Self {
            project: project.clone(),
            design,
            choices,
            racks,
            areas,
            places,
            selected,
            view: None,
            versions: Vec::new(),
            unread_version: false,
            is_example: false,
            help: None,
            help_field: None,
            secrets: Vec::new(),
            hidden_gear: [0; 2],
            looked: false,
            waits: false,
            held: false,
            help_secret: false,
            all_secrets: false,
            before,
            floors_as_last,
            bare_as_last: bare,
            all_kinds: false,
            sheet_pages: Vec::new(),
            drawn: None,
            decoded: Vec::new(),
            round: 0,
            changes: 0,
            turned: false,
            busy: false,
            made: Made::Nothing,
            protected: None,
            config: start.device,
            sheet: Rc::default(),
            over: None,
            own: Vec::new(),
            focus: cx.focus_handle(),
            rail: cx.focus_handle().tab_stop(true),
            rail_scroll: ScrollHandle::new(),
            sheet_focus: cx.focus_handle().tab_stop(true),
            list: UniformListScrollHandle::new(),
            lines: UniformListScrollHandle::new(),
            _own: Vec::new(),
        };
        cx.on_release(|this, cx| {
            this.decoded.drain(..).for_each(|image| image.remove_asset(cx));
            crate::memory::give_back(cx);
        })
        .detach();
        if let Some(project) = project {
            this.look_up_versions(&project, cx);
            this.look_up(project, cx);
        }
        this.is_example = !templates::example_addresses(&this.design).0.is_empty();
        let design = this.design.clone();
        let help = cx.background_spawn(async move { nexmap_export::onesheet::help(&design) });
        cx.spawn(async move |this, cx| {
            let help = help.await;
            let _ = this.update(cx, |this, cx| {
                this.help = help;
                cx.notify();
            });
        })
        .detach();
        this.look_for_secrets(cx);
        this.refresh(cx);
        this
    }

    /// Changes the design that is taken away. All of it is looked through again, as no file
    /// may be written with a password in it that nobody was told of.
    fn alter(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Document)) {
        change(&mut self.design);
        self.looked = false;
        self.changes += 1;
        // A file that was asked for is made again, with this in it.
        self.waits |= matches!(self.made, Made::Making { asked: true, .. });
        self.look_for_secrets(cx);
        self.view = None;
        self.refresh(cx);
    }

    /// Where something looks like a password that can be in this kind of file.
    pub(super) fn secrets(&self) -> Vec<SharedString> {
        let notes = self.choices.kind.holds_notes();
        self.secrets.iter().filter(|(_, is_note)| notes || !is_note).map(|(own, _)| own.clone()).collect()
    }

    fn look_for_secrets(&mut self, cx: &mut Context<Self>) {
        let (design, changes) = (self.design.clone(), self.changes);
        let found = cx.background_spawn(async move {
            let all = design.secrets(Care::Strict);
            let all = all.iter().map(|p| (p.to_string().into(), p.found.is_note)).collect::<Vec<_>>();
            (all, [Kind::Sheet, Kind::Plan].map(|kind| Choices::hidden_gear(kind, &design)))
        });
        cx.spawn(async move |this, cx| {
            let (found, hidden_gear) = found.await;
            let _ = this.update(cx, |this, cx| {
                if changes != this.changes {
                    return;
                }
                this.hidden_gear = hidden_gear;
                let before = this.secrets();
                (this.secrets, this.looked) = (found, true);
                let is_news = this.secrets().iter().any(|own| !before.contains(own));
                // Whoever has asked for the file reads it first, and asks again.
                if std::mem::take(&mut this.waits) {
                    if is_news {
                        this.held = true;
                    } else {
                        this.save(cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Finds out whether the project is protected. Its file then goes into a
    /// package as it is, so that the password still guards it.
    fn look_up_versions(&self, project: &Id, cx: &mut Context<Self>) {
        let versions = there::versions(project, cx);
        cx.spawn(async move |this, cx| {
            let versions = versions.await;
            let _ = this.update(cx, |this, cx| {
                this.versions = versions;
                cx.notify();
            });
        })
        .detach();
    }

    /// Says what the parts list takes as there already.
    pub(super) fn count_as_there(&mut self, pick: Pick, cx: &mut Context<Self>) {
        let there = there::read(pick, self.project.as_ref(), cx);
        cx.spawn(async move |this, cx| {
            let there = there.await;
            let _ = this.update(cx, |this, cx| {
                this.unread_version = there.is_none();
                if let Some(there) = there {
                    this.set(cx, |choices| choices.there = there);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn look_up(&mut self, project: Id, cx: &mut Context<Self>) {
        let Some(store) = Store::global(cx) else { return };
        self.choices.sealed = Sealed::Unread("The project is still being looked up. Try again.".into());
        let found = store.read(cx).read(cx, move |library| library.project(&project));
        cx.spawn(async move |this, cx| {
            let found = found.await;
            let (protected, sealed) = match found {
                Ok(project) if project.protected => {
                    let read = cx.background_spawn(async move { std::fs::read(&project.path) }).await;
                    let sealed = read.map_or_else(
                        |_| {
                            Sealed::Unread(
                                "The protected project file could not be read, so no package was made."
                                    .into(),
                            )
                        },
                        |bytes| Sealed::Protected(Arc::new(nexmap_library::marked(bytes))),
                    );
                    (Some(true), sealed)
                }
                Ok(_) => (Some(false), Sealed::Plain),
                Err(error) => (None, Sealed::Unread(error.to_string())),
            };
            let _ = this.update(cx, |this, cx| {
                this.protected = protected;
                this.choices.sealed = sealed;
                if this.choices.kind == Kind::Package {
                    // A package asked for in the meantime still comes.
                    let asked = matches!(this.made, Made::Making { asked: true, .. } | Made::Failed(_));
                    this.refresh(cx);
                    if asked {
                        this.make(true, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn choices(&self) -> &Choices {
        &self.choices
    }

    pub fn view(&self) -> Option<&View> {
        self.view.as_ref()?.as_ref().ok()
    }

    /// The picture on screen, decoded.
    pub fn painted_now(&self) -> Option<&Arc<RenderImage>> {
        self.drawn.as_ref().map(|(_, picture)| picture)
    }

    /// The finished file, when there is one.
    pub fn file(&self) -> Option<&Arc<Export>> {
        match &self.made {
            Made::Ready(file) => Some(file),
            _ => None,
        }
    }

    /// Changes what is wanted, and shows it.
    pub fn set(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Choices)) {
        let before = self.choices.clone();
        change(&mut self.choices);
        // Other pages, other places in them.
        if before.page == self.choices.page {
            self.choices.page = 0;
        }
        if self.choices.picture == Picture::Jpg && self.choices.ground == formats::Ground::Clear {
            self.choices.ground = formats::Ground::White;
        }
        if before != self.choices {
            let what = |c: &Choices| (c.floor_leave_out.clone(), c.floor_racks);
            self.floors_as_last &= what(&before) == what(&self.choices);
            self.bare_as_last.0 &= !self.choices.labels;
            self.bare_as_last.1 &= !self.choices.names;
            if let Some(project) = self.project.clone() {
                let bare = (!self.choices.labels, !self.choices.names);
                cx.default_global::<LastBare>().0.insert(project, bare);
            }
            self.keep_floors(cx);
            self.refresh(cx);
        }
    }

    /// How a floor goes out is mostly the same the next time, as the same people get it.
    fn keep_floors(&self, cx: &mut App) {
        let c = &self.choices;
        if let Some(project) = self.project.clone().filter(|_| c.kind == Kind::Floor) {
            let own = (c.floor_leave_out.clone(), c.floor_racks, c.floor_ratio);
            cx.default_global::<LastFloors>().0.insert(project, own);
        }
    }

    /// What a safe copy goes without, the next one does too.
    pub(super) fn keep_without(&self, cx: &mut App) {
        if let Some(project) = self.project.as_ref().filter(|_| self.choices.kind == Kind::SafeCopy) {
            let (kinds, makers) = (self.choices.leave_out.clone(), !self.choices.keep_hardware);
            let had_floors = self.choices.keep_floors;
            addresses::keep_copies_without(project, Without { kinds, makers, had_floors }, cx);
        }
    }

    /// Shows another page of a PDF. The file stays as it is.
    pub fn turn_to(&mut self, page: usize, cx: &mut Context<Self>) {
        if self.choices.page != page {
            self.choices.page = page;
            if self.busy {
                self.turned = true;
            } else {
                self.look(cx);
            }
            cx.notify();
        }
    }

    pub fn choose(&mut self, kind: Kind, cx: &mut Context<Self>) {
        if self.choices.kind != kind {
            audio::play(Sound::Select, cx);
            self.view = None;
            self.over = None;
            // Whoever kept them in one kind of file has not said so for another.
            self.set(cx, |c| (c.kind, c.keep_secrets) = (kind, false));
            // A button on another page leads to one that may be out of sight in the list. The mark is
            // the first in it.
            if let Some(at) = GROUPS.iter().position(|(_, kinds)| kinds.contains(&kind)) {
                self.rail_scroll.scroll_to_item(at + 1);
            }
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.round += 1;
        self.stop();
        if !self.busy {
            self.look(cx);
        }
        cx.notify();
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        self.busy = true;
        let (design, choices, round) = (self.design.clone(), self.choices.clone(), self.round);
        let view = cx.background_spawn(async move { guard(|| formats::view(&design, &choices)) });
        cx.spawn(async move |this, cx| {
            let view = view.await;
            let _ = this.update(cx, |this, cx| {
                if round != this.round || std::mem::take(&mut this.turned) {
                    return this.look(cx);
                }
                this.busy = false;
                let empty = matches!(view, Ok(View::Nothing(..)) | Err(_));
                if let Ok(View::Picture { papers, .. }) = &view
                    && !papers.is_empty()
                {
                    this.sheet_pages.clone_from(papers);
                }
                this.view = Some(view);
                // Asked for while the view was still being made.
                let asked = matches!(this.made, Made::Making { .. } | Made::Ready(_));
                if !empty && !asked && !this.choices.is_heavy(&this.design) {
                    this.make(false, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn make(&mut self, asked: bool, cx: &mut Context<Self>) {
        let (design, choices, round) = (self.design.clone(), self.choices.clone(), self.round);
        let progress = Arc::new(Progress::default());
        let watched = progress.clone();
        let made = cx.background_spawn(async move {
            // Stopped, it has nothing to say, and nobody is listening.
            guard(|| {
                progress::run(&watched, || formats::make(&design, &choices))
                    .unwrap_or_else(|| Err("It was stopped.".into()))
            })
            .map(Arc::new)
        });
        let job = Job { made: made.shared(), progress };
        self.stop();
        self.made = Made::Making { job: job.clone(), asked };
        let watched = Arc::downgrade(&job.progress);
        cx.spawn(async move |this, cx| {
            // Until the job is over, or another has taken its place.
            loop {
                cx.background_executor().timer(GLANCE).await;
                let going = this.update(cx, |this, cx| {
                    cx.notify();
                    matches!(&this.made, Made::Making { job, .. } if watched.ptr_eq(&Arc::downgrade(&job.progress)))
                });
                if !going.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
        // Only this waits for the answer, so dropping `made` does not stop it. The
        // round says whether anyone still wants it.
        cx.spawn(async move |this, cx| {
            let made = job.made.await;
            let _ = this.update(cx, |this, cx| {
                let Made::Making { asked, .. } = this.made else { return };
                if round != this.round {
                    return;
                }
                match made {
                    Ok(file) => {
                        // What the file has to say is no reason to wait. It is here while the
                        // system asks where to, and with the news that it is saved.
                        this.made = Made::Ready(file);
                        if asked {
                            this.save(cx);
                        }
                    }
                    Err(why) => {
                        audio::play(Sound::Error, cx);
                        this.made = Made::Failed(why);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Saves the file, making it first if need be.
    pub fn save(&mut self, cx: &mut Context<Self>) {
        // What stands in the field counts, also when nobody has pressed Enter.
        self.write_help(cx);
        if self.is_empty() {
            return;
        }
        if !self.looked {
            self.waits = true;
            return;
        }
        self.held = false;
        match &mut self.made {
            Made::Ready(file) => {
                let (file, stay) = (file.clone(), self.choices.kind == Kind::Configs);
                cx.emit(ExportEvent::Save { file, stay });
                self.keep_without(cx);
            }
            Made::Making { asked, .. } => *asked = true,
            Made::Nothing | Made::Failed(_) => self.make(true, cx),
        }
        cx.notify();
    }

    /// Stops making a file. What there was of it is thrown away.
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        if matches!(self.made, Made::Making { .. }) {
            self.round += 1;
            self.stop();
            cx.notify();
        }
    }

    /// Lets go of the file, and stops it being made if it still was.
    fn stop(&mut self) {
        if let Made::Making { job, .. } = std::mem::replace(&mut self.made, Made::Nothing) {
            job.progress.stop();
        }
    }

    /// The file the person is waiting for, to carry on with once this has closed.
    pub fn leave(&mut self) -> Option<(SharedString, Job)> {
        // Whoever takes the job over sees to it from here on.
        match std::mem::replace(&mut self.made, Made::Nothing) {
            Made::Making { job, asked: true } => Some((self.choices.kind.name().into(), job)),
            Made::Making { job, .. } => {
                job.progress.stop();
                None
            }
            _ => None,
        }
    }

    /// Takes the example's addresses out, here and in the design.
    pub fn take_out_examples(&mut self, cx: &mut Context<Self>) {
        self.is_example = false;
        cx.emit(ExportEvent::TakeOutExamples);
        self.alter(cx, templates::take_out_examples);
    }

    /// A field for what to do when something goes wrong.
    pub(super) fn ensure_help(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.help_field.is_some() {
            return;
        }
        let field = cx.new(|cx| InputState::new(window, cx).placeholder("Such as: call Marie, 555 0100"));
        self._own.push(cx.subscribe(&field, |this, _, event: &InputEvent, cx| match event {
            InputEvent::PressEnter { .. } => this.write_help(cx),
            InputEvent::Change => {
                let typed = this.help_field.as_ref().map(|f| f.read(cx).value());
                this.help_secret =
                    typed.is_some_and(|words| nexmap_export::onesheet::help_looks_secret(&words));
                cx.notify();
            }
            _ => {}
        }));
        self.help_field = Some(field);
    }

    /// Writes it on the Sheet, here and in the design.
    pub(super) fn write_help(&mut self, cx: &mut Context<Self>) {
        let Some(typed) = self.take_typed(cx) else { return };
        self.write(&typed, cx);
        cx.emit(ExportEvent::WriteHelp(typed.0, typed.1));
    }

    /// Here alone, and not in the design it came from.
    pub(super) fn write(&mut self, (id, words): &(Id, SharedString), cx: &mut Context<Self>) {
        self.alter(cx, |design| nexmap_export::onesheet::write_help(design, id, words));
    }

    /// What stands in the field and is not in the design yet, and for whose notes it is. It is
    /// given once: whoever takes it writes it.
    pub(super) fn take_typed(&mut self, cx: &App) -> Option<(Id, SharedString)> {
        let words = self.help_field.as_ref()?.read(cx).value().trim().to_owned();
        let (id, is_written) = self.help.as_mut()?;
        if words.is_empty() || std::mem::replace(is_written, true) {
            return None;
        }
        Some((id.clone(), words.into()))
    }

    fn is_empty(&self) -> bool {
        matches!(self.view, Some(Ok(View::Nothing(..))))
    }

    /// Moves along the list of kinds.
    /// Whether a kind is in the list: also the one that is shown, wherever somebody came from.
    fn is_listed(&self, kind: Kind) -> bool {
        kind == self.choices.kind || kind.is_for(&self.design)
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let all: Vec<Kind> = Kind::all().filter(|k| self.is_listed(*k)).collect();
        let here = all.iter().position(|k| *k == self.choices.kind).unwrap_or(0);
        self.choose(all[here.saturating_add_signed(by).min(all.len() - 1)], cx);
    }

    /// Fields for the sheet someone measured.
    pub(super) fn ensure_own(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.own.is_empty() {
            return;
        }
        let own = self.choices.label.own;
        let values = [own.width, own.height, own.left, own.top, own.gap_x, own.gap_y];
        for (i, value) in values.into_iter().enumerate() {
            let input = cx.new(|cx| InputState::new(window, cx).default_value(value.to_string()));
            self._own.push(cx.subscribe(&input, move |this: &mut Self, input, event: &InputEvent, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let typed = input.read(cx).value().trim().replace(',', ".");
                // Half a number changes nothing.
                let Ok(value) = typed.parse::<f64>() else { return };
                this.set(cx, |c| {
                    let own = &mut c.label.own;
                    let place = [
                        &mut own.width,
                        &mut own.height,
                        &mut own.left,
                        &mut own.top,
                        &mut own.gap_x,
                        &mut own.gap_y,
                    ];
                    if let Some(place) = place.into_iter().nth(i) {
                        *place = value;
                    }
                });
            }));
            self.own.push(input);
        }
    }

    /// The picture to paint now, which may be the one before while the next loads.
    pub(super) fn painted(
        &mut self,
        wanted: &Shown,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<(Shown, Arc<RenderImage>)> {
        let wants = |image: &Arc<Image>| image.id() == wanted.image.id();
        if !self.drawn.as_ref().is_some_and(|(shown, _)| wants(&shown.image)) {
            if !self.decoded.iter().any(wants) {
                self.decoded.push(wanted.image.clone());
            }
            if let Some(ready) = wanted.image.clone().use_render_image(window, cx) {
                self.drawn = Some((wanted.clone(), ready));
                self.decoded.extract_if(.., |image| !wants(image)).for_each(|image| image.remove_asset(cx));
            }
        }
        self.drawn.clone()
    }

    /// Several pictures, one under the other. Those of before are let go of.
    pub(super) fn small_pictures(
        &mut self,
        all: &[Shown],
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let wants = |image: &Arc<Image>| all.iter().any(|shown| shown.image.id() == image.id());
        self.decoded.extract_if(.., |image| !wants(image)).for_each(|image| image.remove_asset(cx));
        let mut out = Vec::new();
        for shown in all {
            if !self.decoded.iter().any(|image| image.id() == shown.image.id()) {
                self.decoded.push(shown.image.clone());
            }
            if let Some(ready) = shown.image.clone().use_render_image(window, cx) {
                let wide = 560f32.min(420. * shown.width / shown.height.max(1.));
                let own = img(ready).w(px(wide)).h(px(wide * shown.height / shown.width.max(1.)));
                let edge = cx.theme().border;
                out.push(div().border_1().border_color(edge).w(px(wide + 2.)).child(own).into_any_element());
            }
        }
        out
    }

    /// Gives back a function that changes one of the choices.
    pub(super) fn pick<T: 'static, F: Fn(&mut Choices, T) + Clone + 'static>(
        cx: &Context<Self>,
        change: F,
    ) -> impl Fn(T, &mut Window, &mut App) + Clone + use<T, F> {
        let this = cx.entity().downgrade();
        move |value, _, cx| {
            let change = change.clone();
            let _ = this.update(cx, |this, cx| {
                audio::play(Sound::Toggle, cx);
                this.set(cx, |choices| change(choices, value));
            });
        }
    }

    fn render_rail(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let spark = Signal::of(cx).spark;
        let ring = self.rail.is_focused(window) && window.last_input_was_keyboard();
        let mark = Mark::new("mark");
        let row = |kind: Kind| {
            let on = kind == self.choices.kind;
            div()
                .id(key("export", kind.name()))
                .debug_selector(move || format!("export-row-{}", kind.name()))
                .relative()
                .child(crate::tour::mark(format!("export-{}", kind.name())))
                .role(Role::Tab)
                .aria_label(format!("{}. {}", kind.name(), kind.about()))
                .aria_selected(on)
                .relative()
                .h(px(27.))
                .px_2()
                .flex()
                .items_center()
                .gap_2()
                .rounded(px(4.))
                .border_1()
                .border_color(if on && ring { theme.ring } else { transparent_black() })
                .cursor_pointer()
                .text_sm()
                .when(on, |el| el.bg(theme.muted).font_weight(FontWeight::MEDIUM))
                .when(!on, |el| el.text_color(theme.muted_foreground))
                .hover(|el| el.bg(theme.muted).text_color(theme.foreground))
                .children(
                    on.then(|| mark.here(kind.name()).left(px(-8.)).top(px(5.)).bottom(px(5.)).w(px(2.))),
                )
                .child(icon(kind.icon()).size(px(15.)))
                .child(div().min_w_0().truncate().child(kind.name()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.rail.focus(window, cx);
                    this.choose(kind, cx);
                }))
        };
        let groups = GROUPS.iter().map(|(name, kinds)| {
            div()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(div().px_2().pt_3().pb_1().child(eyebrow(*name, cx)))
                .children(kinds.iter().filter(|kind| self.is_listed(**kind)).map(|kind| row(*kind)))
        });
        let (state, tone) = match self.protected {
            Some(true) => ("Password on", Tone::Good),
            Some(false) => ("No password", Tone::Neutral),
            None => ("Not in a file", Tone::Neutral),
        };
        div()
            .flex()
            .flex_none()
            .flex_col()
            .w(px(184.))
            .border_r_1()
            .border_color(theme.border)
            .child(
                div()
                    .id("export-kinds")
                    .role(Role::TabList)
                    .aria_label("What to export")
                    .track_focus(&self.rail)
                    .flex_1()
                    .min_h_0()
                    .px_2()
                    .pb_3()
                    .overflow_y_scroll()
                    .track_scroll(&self.rail_scroll)
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                        let by = match event.keystroke.key.as_str() {
                            "up" => -1,
                            "down" => 1,
                            "home" => isize::MIN,
                            "end" => isize::MAX,
                            _ => return,
                        };
                        this.step(by, cx);
                        cx.stop_propagation();
                    }))
                    .child(mark.under(MarkLook { corners: px(1.), ..MarkLook::line(spark) }))
                    .children(groups),
            )
            .child(
                div().flex_none().p_2().border_t_1().border_color(theme.border).child(
                    div()
                        .id("export-password")
                        .debug_selector(|| "export-password".into())
                        .role(Role::Button)
                        .aria_label(format!("{state}. Change the project's password"))
                        .h(px(30.))
                        .px_2()
                        .flex()
                        .items_center()
                        .gap_2()
                        .rounded(px(4.))
                        .border_1()
                        .border_color(transparent_black())
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(icon(Icon::Lock).size(px(15.)).text_color(tone.colour(cx)))
                        .child(div().flex_1().child(state))
                        .when(self.protected.is_some(), |el| {
                            el.tab_index(0)
                                .cursor_pointer()
                                .hover(|el| el.bg(theme.muted).text_color(theme.foreground))
                                .focus_visible(|el| el.border_color(theme.ring))
                                .child(icon(Icon::ChevronRight).size(px(13.)))
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(ExportEvent::Password)))
                        }),
                ),
            )
    }

    fn render_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(view) = self.view.clone() else {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(quiet("Drawing the preview", cx))
                .into_any_element();
        };
        match view {
            Err(why) => nothing(Scene::PathBlocked, "The preview could not be made", why, cx)
                .size_full()
                .into_any_element(),
            Ok(View::Nothing(title, hint)) => {
                let picture = match self.choices.kind {
                    Kind::Links => Scene::NoLinks,
                    kind if kind.needs_racks() => Scene::EmptyRack,
                    _ => Scene::EmptyCanvas,
                };
                nothing(picture, title, hint, cx).size_full().into_any_element()
            }
            Ok(view) => self.render_shown(view, window, cx),
        }
    }

    /// Which file it is, how large, and what the engine had to say.
    fn render_facts(&self, cx: &App) -> Option<impl IntoElement> {
        let (tone, lines, line) = match &self.made {
            Made::Ready(file) => {
                let mut facts = vec![save::size(file.bytes.len())];
                if let Some(pages) = formats::page_count(file) {
                    facts.push(save::count(pages, "page", "pages"));
                }
                if let Some((width, height)) = png_size(file) {
                    facts.push(format!("{width} × {height} pixels"));
                }
                (Tone::Warning, file.notes.clone(), format!("{}  ·  {}", file.file_name, facts.join("  ·  ")))
            }
            Made::Failed(why) => (Tone::Bad, vec![why.to_string()], "The file could not be made".to_owned()),
            _ => match &self.view {
                Some(Ok(View::Pages { notes, pages, .. })) if !notes.is_empty() => {
                    (Tone::Warning, notes.clone(), save::count(pages.len(), "page", "pages"))
                }
                _ => return None,
            },
        };
        let said = lines.join(" ");
        Some(
            div()
                .id("export-facts")
                .debug_selector(|| "export-facts".into())
                .role(Role::Status)
                .aria_label(format!("{line}. {said}"))
                .flex_none()
                .max_h(px(120.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_2()
                .px_4()
                .py_2p5()
                .border_t_1()
                .border_color(cx.theme().border)
                .child(mono(line).text_color(cx.theme().muted_foreground).truncate())
                .when(!lines.is_empty(), |el| {
                    el.child(notes(tone, lines.into_iter().map(SharedString::from), cx))
                }),
        )
    }

    fn render_footer(&self, cx: &mut Context<Self>) -> Div {
        let asked = matches!(self.made, Made::Making { asked: true, .. });
        let blocked = self.is_empty() || matches!(self.view, None | Some(Err(_)));
        let about = match &self.made {
            Made::Making { job, asked: true } => {
                format!("{:.0}% done. You can leave it to run.", job.progress.share() * 100.)
            }
            _ => String::new(),
        };
        let ready = matches!(self.made, Made::Ready(_));
        let verb = match (self.choices.kind, ready || !self.choices.is_heavy(&self.design)) {
            (Kind::Configs, _) => "Save all…",
            (_, true) => "Save as…",
            (_, false) => "Make and save…",
        };
        let about = if self.held {
            let words = format!(
                "Nothing is saved yet: something in it looks like a password. See Passwords, beside the preview. Then press {} again.",
                verb.trim_end_matches('…')
            );
            div()
                .id("export-held")
                .debug_selector(|| "export-held".into())
                .role(Role::Alert)
                .aria_label(words.clone())
                .child(remark(Tone::Warning, words, cx))
        } else {
            div().id("export-about").child(quiet(about, cx))
        };
        let row = div().w_full().flex().items_center().gap_2().child(about.flex_1().min_w_0());
        if asked {
            return row
                .child(
                    Button::new("export-cancel")
                        .outline()
                        .label("Stop")
                        .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
                )
                .child(Button::new("export-leave").primary().label("Leave it to run").on_click(
                    cx.listener(|_, event: &ClickEvent, _, cx| {
                        // It comes up where the button for saving was. The second half of a
                        // double-click on that is not meant for it.
                        if event.click_count() < 2 {
                            cx.emit(ExportEvent::Close);
                        }
                    }),
                ));
        }
        row.child(
            Button::new("export-close")
                .outline()
                .label("Close")
                .on_click(cx.listener(|_, _, _, cx| cx.emit(ExportEvent::Close))),
        )
        .child(
            Button::new("export-save")
                .primary()
                .label(verb)
                .disabled(blocked)
                .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
        )
    }
}

fn png_size(file: &Export) -> Option<(u32, u32)> {
    let side = |at: usize| Some(u32::from_be_bytes(file.bytes.get(at..at + 4)?.try_into().ok()?));
    if file.media_type == "image/png" { Some((side(16)?, side(20)?)) } else { None }
}

impl Render for ExportWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = self.render_view(window, cx);
        let options = self.render_options(window, cx);
        let bar = match &self.made {
            Made::Making { job, asked: true } => Some(filling(job.progress.share(), cx)),
            _ if self.busy => Some(working(cx)),
            _ => None,
        };
        let rail = self.render_rail(window, cx).into_any_element();
        let theme = cx.theme();
        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .child(rail)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().flex_none().h(px(2.)).children(bar))
                    .child(div().flex_1().min_h_0().w_full().bg(theme.background).child(view))
                    .children(self.render_facts(cx)),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(if window.viewport_size().width < px(1000.) { 220. } else { 264. }))
                    .border_l_1()
                    .border_color(theme.border)
                    .child(
                        div().id("export-options").size_full().child(
                            div().size_full().overflow_y_scrollbar().child(
                                div()
                                    .p_4()
                                    .flex()
                                    .flex_col()
                                    .gap_4()
                                    .child(quiet(self.choices.kind.about(), cx))
                                    .children(options),
                            ),
                        ),
                    ),
            );
        let close = cx.entity().downgrade();
        Frame {
            id: "export-window",
            title: "Export".into(),
            about: self.design.project.name.clone().into(),
            width: 1240.,
            height: Some(820.),
        }
        .render(&self.focus, body, self.render_footer(cx), window, cx, move |_, cx| {
            let _ = close.update(cx, |_, cx| cx.emit(ExportEvent::Close));
        })
        .key_context("Transfer")
        .on_action(cx.listener(|_, _: &Close, _, cx| cx.emit(ExportEvent::Close)))
        .on_action(cx.listener(|this, _: &Go, _, cx| this.save(cx)))
    }
}

#[cfg(feature = "frames")]
impl ExportWindow {
    /// The designs of the pictures are made from the examples, and stand for somebody's own.
    pub(super) fn as_ones_own(&mut self, cx: &mut Context<Self>) {
        self.is_example = false;
        cx.notify();
    }

    /// Stands still where a long job is under way, for a picture of it.
    pub(super) fn pretend_making(&mut self, cx: &mut Context<Self>) {
        let progress = Arc::new(Progress::default());
        progress::run(&progress.clone(), || ());
        let job = Job { made: Task::ready(Err("".into())).shared(), progress };
        self.made = Made::Making { job, asked: true };
        cx.notify();
    }
}
