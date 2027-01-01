//! The main window: the opening the first time, then the open project.

use std::{
    collections::HashSet,
    ffi::OsString,
    fs,
    mem::take,
    path::{Path, PathBuf},
    rc::Rc,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _, TitleBar, WindowExt as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputState},
        notification::{Notification, NotificationType},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::topology::display_name;
pub use nexmap_library::Side;
use nexmap_library::{
    Error, Library, NewProject, NewTask, OnConflict, Opened, Shape, Task as ToDo, VersionReason, read_file,
    read_own_file,
};
use nexmap_model::{Document, Id};
use nexmap_plan::templates;
use serde_json::json;
use zeroize::Zeroizing;

use crate::{
    app::Front,
    assets::icon,
    audio::{self, Sound},
    editor::{self, InspectorEvent, Plane, Session, Workbench, WorkbenchEvent, is_blank},
    ground::{Floors, FloorsEvent},
    history::{History, HistoryEvent},
    home::{Home, HomeEvent},
    intro::{Finished, Intro, Place},
    keys::{CompareFile, GoHome, Save, ShowHistory},
    logo::{self, Followed},
    notes, origin,
    project::{self, Kept, OldCopies, OriginalKept, Project, SaveState, StateChanged},
    rack::{Changes, PartsEditor, RackDesigner, RackEvent, ShowChange},
    running::{
        Elsewhere, Face, RunningEvent, RunningView, TypeIn, TypedIn, TypedView, forget_unfinished,
        is_unfinished,
        plan::{ComposeAdded, ComposeView, looks_like_compose, mark_of},
    },
    sandbox,
    settings::{self, PROFILE},
    start::{self, Making},
    store::Store,
    transfer::{self, Drawn, Input as Incoming, SafeCopy, SetPassword, Start, Transfer, TransferEvent},
    ui::Tone,
    updates,
    watch::{self, News, Offer, Watcher},
};

/// Sets up shortcuts that work everywhere. Call once, at start-up.
pub fn init(cx: &mut App) {
    crate::app::init(cx);
}

pub(crate) enum Stage {
    /// Finding out what to show. Normally over within a frame or two.
    Starting,
    Intro {
        view: Entity<Intro>,
        _events: Subscription,
    },
    Home {
        view: Entity<Home>,
        _events: Subscription,
    },
    Design(Box<Design>),
}

/// An open project, with a screen for each side of it.
pub(crate) struct Design {
    /// Both sides are wanted, though one may still be empty: it was begun as both, or
    /// the person asked for the other side.
    pub joined: bool,
    /// Absent while a design belongs to no file.
    pub project: Option<Entity<Project>>,
    pub session: Entity<Session>,
    pub diagram: Entity<Workbench>,
    /// Made when first shown.
    pub racks: Option<Entity<RackDesigner>>,
    /// The tasks that go with the design, once it is a project of the library.
    pub tasks: Option<Box<Entity<Watcher>>>,
    /// What runs on the machines, made when first shown.
    pub running: Option<Entity<RunningView>>,
    /// The person asked for that side, or began with it.
    pub with_services: bool,
    /// Where things stand on the floors, made when first shown.
    pub floors: Option<Entity<Floors>>,
    /// The person asked for that side.
    pub with_floors: bool,
    pub showing: Side,
    /// The sides that links led away from, the last one last.
    pub(crate) came: Vec<crate::between::Left>,
    /// The racks were gone to from the diagram, so there is a way back even while both are empty.
    from_diagram: bool,
    filing: Filing,
    /// The design as it was when the person chose to leave without keeping it. Anything
    /// drawn after that is asked about again.
    given_up: Option<Box<Document>>,
    /// Beside the name in the title bar.
    logo: Box<Followed>,
    /// Made here and not opened from somewhere, so someone new may be shown round in it.
    pub begun_here: bool,
    /// Something has been done in it since it was opened, so nobody is shown round by itself.
    pub worked_in: bool,
    /// Whether the person is to be told where the file is, once it is saved. They are told once.
    told_where: Told,
    /// What comes back once this one, a sample to try things on, is done with.
    pub behind: Option<Box<Stage>>,
    _events: Vec<Subscription>,
}

/// Whether somebody who saved was told where the file is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Told {
    #[default]
    No,
    /// As soon as it is saved.
    Soon,
    Yes,
}

impl Design {
    fn note_saving(&self, note: Option<(Tone, SharedString)>, cx: &mut Context<Shell>) {
        self.diagram.update(cx, |diagram, cx| diagram.set_save_note(note.clone(), cx));
        if let Some(racks) = &self.racks {
            racks.update(cx, |racks, cx| racks.set_save_note(note.clone(), cx));
        }
        if let Some(running) = &self.running {
            running.update(cx, |running, cx| running.set_save_note(note.clone(), cx));
        }
        if let Some(floors) = &self.floors {
            floors.update(cx, |floors, cx| floors.set_save_note(note, cx));
        }
    }

    /// What has the keyboard on the side that is showing.
    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        match (self.showing, &self.racks, &self.running) {
            (Side::Racks, Some(racks), _) => racks.focus_handle(cx),
            (Side::Services, _, Some(running)) => running.focus_handle(cx),
            _ if self.showing == Side::Floors && self.floors.is_some() => {
                self.floors.as_ref().map_or_else(|| self.diagram.focus_handle(cx), |f| f.focus_handle(cx))
            }
            _ => self.diagram.focus_handle(cx),
        }
    }
}

/// Where a design that is no project of the library stands.
#[derive(Default)]
enum Filing {
    #[default]
    Nowhere,
    /// Its project is being made.
    Underway,
    /// Nowhere, and it never will be: it is there to try things on.
    Sample,
    /// In a file, with no library to look after it. What was written there last tells
    /// whether anything else has changed it since.
    Loose { path: PathBuf, written: Vec<u8> },
}

pub(crate) type Leave = Box<dyn Fn(&mut Shell, &mut Window, &mut Context<Shell>)>;

/// Whether nothing is in a project and nobody has done anything in it.
fn untouched(session: &Session) -> bool {
    let doc = session.document();
    session.editor().undo_label().is_none()
        && is_blank(doc)
        && doc.services.is_empty()
        && doc.people.is_empty()
}

pub struct Shell {
    pub(crate) stage: Stage,
    /// What is open over the stage.
    pub(crate) front: Front,
    /// The Compose file that was added last, by its number.
    pub(crate) composed: Option<u64>,
    /// The opening is over, so files can be opened.
    pub(crate) ready: bool,
    /// Files the system asked for before then.
    pub(crate) waiting: Vec<PathBuf>,
    /// The project being opened. Asking again, as a double-click does, is ignored.
    pub(crate) opening: Option<Id>,
    /// Leaving the design on screen, once it is known whether it has a file.
    pub(crate) after_filing: Option<Leave>,
    /// Waiting for the last edits to be stored.
    pub(crate) closing: bool,
    /// The export and import windows, over whatever is showing.
    pub(crate) transfer: Entity<Transfer>,
}

impl Shell {
    /// Shows the opening to a new person, and the library to anyone else.
    pub fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        crate::motion::watch(window, cx);
        // Task bars show it from the very first moment.
        window.set_window_title("NexMap");
        cx.on_focus_lost(window, Self::refocus).detach();
        let shell = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            // `close` closes the window itself, a moment later.
            shell.update(cx, |shell, cx| shell.close(window, cx)).is_err()
        });
        let news = updates::of(cx);
        cx.observe_in(&news, window, |this, _, window, cx| {
            this.tell_news(window, cx);
            cx.notify();
        })
        .detach();
        let Some(store) = Store::global(cx) else {
            return match Store::why_closed(cx) {
                Some(why) => Self::without_library(why, window, cx),
                None => Self::first_launch(window, cx),
            };
        };
        let found = store.read(cx).read(cx, |library| {
            // A failed scan is no reason not to start; the library reports it.
            let report = library.rescan().unwrap_or_default();
            let stored = settings::read(library)?;
            let made = library.setting(start::LAST)?;
            let kept = [library.setting(logo::KEPT)?, library.setting(transfer::addresses::KEPT)?];
            // The opening has no room to say it, so the first start after it does.
            let left_out = match stored.1 {
                Some(_) => origin::not_told(library, &report).unwrap_or_default(),
                None => Vec::new(),
            };
            Ok((stored, left_out, made, kept, updates::to_reopen(library)))
        });
        cx.observe_window_appearance(window, |_, _, cx| settings::system_changed(cx)).detach();
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.look_again(cx);
                settings::system_revisited(cx);
                settings::revisited(cx);
                this.tell_outrun(window, cx);
            }
        })
        .detach();
        cx.spawn_in(window, async move |this, cx| {
            let found = found.await;
            let _ = this.update_in(cx, |this, window, cx| match found {
                Ok((stored, left_out, made, [logo, exports], open)) if stored.1.is_some() => {
                    this.ready = true;
                    start::adopt(made.as_ref(), cx);
                    logo::adopt(logo.as_ref(), cx);
                    transfer::addresses::adopt(exports.as_ref(), cx);
                    settings::adopt(&stored, cx);
                    this.go_home(window, cx);
                    if settings::is_newer(&stored) {
                        warn_of_all(NEWER_SETTINGS, window, cx);
                    }
                    if let Some((title, words)) = origin::left_out(&left_out) {
                        notes::tell_until_read(Notification::info(words).title(title), window, cx);
                    }
                    // Somebody who opened a file wants that one.
                    if let Some(id) = open.filter(|_| this.waiting.is_empty()) {
                        this.open_project(id, Then::Show, window, cx);
                    }
                    updates::opened(true, cx);
                    if let Some(store) = Store::global(cx).filter(|store| store.read(cx).rebuilt) {
                        store.update(cx, |store, _| store.rebuilt = false);
                        warn_of_all(REBUILT, window, cx);
                    }
                    if let Some(store) = Store::global(cx) {
                        for name in store.update(cx, |store, _| take(&mut store.two_drafts)) {
                            warn_of_all(two_drafts(&name), window, cx);
                        }
                    }
                    this.open_waiting(window, cx);
                }
                Ok((stored, ..)) => {
                    // The welcome may come again to somebody who has settings already. They
                    // stand, and what it changes is added to them.
                    if stored.0.is_some() {
                        settings::adopt(&stored, cx);
                    }
                    *this = Self { waiting: take(&mut this.waiting), ..Self::first_launch(window, cx) };
                    updates::opened(false, cx);
                }
                Err(error) => {
                    this.show(Document::new("Untitled"), window, cx);
                    warn(format!("{error} Your work will not be saved."), window, cx);
                }
            });
        })
        .detach();
        Self::blank(window, cx)
    }

    fn blank(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            stage: Stage::Starting,
            front: Front::default(),
            composed: None,
            ready: false,
            waiting: Vec::new(),
            opening: None,
            after_filing: None,
            closing: false,
            transfer: transfers(window, cx),
        }
    }

    /// Starts with an empty drawing and says why there is nothing else. To someone with
    /// years of projects, the opening would look as if they had all gone.
    fn without_library(why: SharedString, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Notices belong to the window's root, which exists from the next turn.
        cx.spawn_in(window, async move |this, cx| {
            let _ = this.update_in(cx, |this, window, cx| {
                this.show(Document::new("Untitled"), window, cx);
                let said = format!("{why} Your projects are untouched. You can draw here, and Save asks where to put the drawing.");
                warn(said, window, cx);
            });
        })
        .detach();
        Self::blank(window, cx)
    }

    /// Starts with the opening.
    pub fn first_launch(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let intro = cx.new(|cx| Intro::new(window, cx));
        let events = cx.subscribe_in(&intro, window, |this, _, Finished(choices), window, cx| {
            // The look follows the system and there is no name until the person says so in
            // the settings.
            settings::change(cx, |s| {
                s.tours.clear();
                if choices.motion != settings::Motion::System {
                    s.motion = choices.motion;
                }
            });
            if let Some(store) = Store::global(cx) {
                let (name, look) = settings::with(cx, |s| (s.name.clone(), s.look.word()));
                let profile = json!({
                    "name": name,
                    "place": choices.place.word(),
                    "making": choices.making.word(),
                    "look": look,
                });
                store
                    .update(cx, |store, cx| store.write(cx, move |l| l.set_setting(PROFILE, &profile)))
                    .detach_and_log_err(cx);
            }
            this.ready = true;
            if !choices.skipped {
                start::remember(choices.making, cx);
            }
            if choices.skipped && this.waiting.is_empty() {
                this.go_home(window, cx);
            } else if this.waiting.is_empty() && choices.making == Making::Floors {
                this.begin_floors(window, cx);
            } else if this.waiting.is_empty() {
                let unit = settings::length_unit(cx);
                let (first, _) = start::first(choices.making, choices.place, unit);
                this.create_as(first, Some(choices.making), window, cx);
            } else {
                // Whatever comes of the files, there is something behind them.
                this.go_home(window, cx);
                this.open_waiting(window, cx);
            }
        });
        let stage = Stage::Intro { view: intro, _events: events };
        Self {
            stage,
            front: Front::default(),
            composed: None,
            ready: false,
            waiting: Vec::new(),
            opening: None,
            after_filing: None,
            closing: false,
            transfer: transfers(window, cx),
        }
    }

    /// Makes a design a project of its own and opens it. Without a library it is
    /// still shown, so nothing already drawn is lost.
    pub fn create(&mut self, document: Document, window: &mut Window, cx: &mut Context<Self>) {
        self.create_as(document, None, window, cx);
    }

    /// Makes a project that opens as what the person set out to make.
    pub fn create_as(
        &mut self,
        document: Document,
        making: Option<Making>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let again = document.clone();
        let then = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.create_as(again.clone(), making, window, cx);
        };
        if !self.may_leave(window, cx, then) {
            return;
        }
        forget_warnings(window, cx);
        let session = cx.new(|_| Session::new(document));
        self.enter(None, session, making.map(Making::side), window, cx);
        if let Stage::Design(design) = &mut self.stage {
            design.joined = making == Some(Making::Both);
            design.begun_here = true;
            // Only the example that has something to find goes on from here.
            design.diagram.update(cx, |diagram, cx| diagram.start_lesson(window, cx));
        }
        self.tell_sides(cx);
        self.expect_tour(cx);
        match Store::global(cx) {
            Some(store) => self.put_in_file(None, store, window, cx),
            None => warn(
                "The project library could not be opened. Save asks where to put this design.",
                window,
                cx,
            ),
        }
    }

    /// Makes the design on screen a project, in a file of the person's choosing or one
    /// named after it.
    fn put_in_file(
        &mut self,
        path: Option<PathBuf>,
        store: Entity<Store>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Stage::Design(design) = &mut self.stage else { return };
        design.filing = Filing::Underway;
        let session = design.session.clone();
        let document = session.read(cx).document().clone();
        let opened = store.update(cx, |store, cx| {
            store.write(cx, move |l| {
                l.create_project(document, &NewProject { path: path.as_deref(), ..Default::default() })
            })
        });
        cx.spawn_in(window, async move |this, cx| {
            let opened = opened.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match opened {
                    Ok(opened) => {
                        // The drawing has been open to edits all along, so it stays, and
                        // the file joins it. If the person has moved on, the project still
                        // takes those edits, and keeps them as it closes.
                        let project = Project::attach(opened, session.clone(), store, cx);
                        if this.session().as_ref() == Some(&session) {
                            forget_warnings(window, cx);
                            this.give_file(project, window, cx);
                        }
                    }
                    Err(error) => {
                        if let Stage::Design(design) = &mut this.stage
                            && design.session == session
                        {
                            design.filing = Filing::Nowhere;
                        }
                        warn(
                            format!("{error} This design is not in a file yet. Save asks where to put it."),
                            window,
                            cx,
                        );
                    }
                }
                this.filed(window, cx);
            });
        })
        .detach();
    }

    /// Asks where a design without a file should go, and puts it there.
    fn save_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_typed(window, cx);
        let Some(session) = self.session() else { return };
        session.update(cx, |session, cx| session.finish_typing(cx));
        let name = nexmap_export::file_name(&session.read(cx).document().project.name, "nexmap");
        let asked = cx.prompt_for_new_path(&transfer::first_folder(), Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let asked = asked.await;
            let _ = this.update_in(cx, |this, window, cx| match asked {
                Ok(Ok(Some(path))) if this.session().as_ref() == Some(&session) => {
                    this.save_at(path, window, cx);
                }
                Ok(Err(error)) => {
                    warn(transfer::no_dialog(&error), window, cx);
                }
                // Called off, or the design has gone from the screen.
                Ok(Ok(_)) | Err(_) => {}
            });
        })
        .detach();
    }

    /// Puts a design without a file at a path the person chose.
    pub fn save_at(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let (path, renamed) = transfer::with_ending(path, "design.nexmap");
        audio::play(Sound::Save, cx);
        match Store::global(cx) {
            Some(store) => self.put_in_file(Some(path), store, window, cx),
            // The system asked about the name it returned, and about no other.
            None => self.write_loose(path, None, !renamed, window, cx),
        }
    }

    /// Writes the design to a file without the library, which could not be opened.
    fn write_loose(
        &mut self,
        path: PathBuf,
        known: Option<Vec<u8>>,
        replace: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.session() else { return };
        session.update(cx, |session, cx| session.finish_typing(cx));
        let document = session.read(cx).document().clone();
        let (written, target) = (document.clone(), path.clone());
        let work = cx.background_spawn(async move {
            if let Some(known) = known
                && fs::read(&target).is_ok_and(|now| now != known)
            {
                return Err("The file was changed elsewhere, so it was not replaced. Save again to choose another place.".to_owned());
            }
            let bytes = nexmap_model::to_json(&written).map_err(|e| e.to_string())?.into_bytes();
            transfer::write_file(&target, &bytes, replace && target.exists())?;
            Ok(bytes)
        });
        cx.spawn_in(window, async move |this, cx| {
            let done = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let filing = match done {
                    Ok(written) => {
                        session.update(cx, |session, cx| session.mark_saved(document, cx));
                        forget_warnings(window, cx);
                        Filing::Loose { path, written }
                    }
                    Err(why) => {
                        warn(why, window, cx);
                        Filing::Nowhere
                    }
                };
                if let Stage::Design(design) = &mut this.stage
                    && design.session == session
                {
                    design.filing = filing;
                }
                this.show_state(window, cx);
                this.filed(window, cx);
            });
        })
        .detach();
    }

    /// Whether the design on screen can be let go of. One that is in no file would be
    /// lost, so the person is asked first; `then` runs if they choose to lose it.
    pub(crate) fn may_leave(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> bool {
        self.keep_typed(window, cx);
        // A sample goes without a question, and what is behind it is left in its place.
        if self.leave_sample(window, cx)
            && let Some(project) = self.project()
        {
            project.update(cx, Project::keep);
        }
        let Stage::Design(design) = &self.stage else { return true };
        if is_unfinished(&design.session, cx) {
            leave_list(then, window, cx);
            return false;
        }
        if let Some(project) = &design.project {
            // It is only in this window. What was given up may go, and nothing after it.
            let session = design.session.read(cx);
            let lost = project.read(cx).is_unkept()
                && session.has_unsaved_changes()
                && design.given_up.as_deref() != Some(session.document());
            if lost {
                leave_anyway(then, window, cx);
            }
            return !lost;
        }
        if matches!(design.filing, Filing::Underway) {
            // It may yet turn out to be in no file.
            self.after_filing = Some(Box::new(then));
            return false;
        }
        let session = design.session.read(cx);
        if !session.has_unsaved_changes() || design.given_up.as_deref() == Some(session.document()) {
            return true;
        }
        unfiled(then, window, cx);
        false
    }

    /// Shows a design to try things on, over what is on screen now. It is in no file, and
    /// [`Self::leave_sample`] throws it away.
    pub(crate) fn show_sample(
        &mut self,
        document: Document,
        side: Side,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.keep_typed(window, cx);
        if let Some(project) = self.project() {
            project.update(cx, Project::keep);
        }
        self.leave_sample(window, cx);
        forget_warnings(window, cx);
        let behind = std::mem::replace(&mut self.stage, Stage::Starting);
        let session = cx.new(|_| Session::new(document));
        self.enter(None, session, Some(side), window, cx);
        if let Stage::Design(design) = &mut self.stage {
            (design.behind, design.filing) = (Some(Box::new(behind)), Filing::Sample);
            let (session, analysis) = (design.session.clone(), design.diagram.read(cx).analysis().clone());
            let tasks = cx.new(|cx| Watcher::sample(session, analysis, cx));
            self.follow_tasks(tasks, window, cx);
        }
        self.show_state(window, cx);
    }

    /// Puts back what a sample was shown over, just as it was. Returns whether there was one.
    pub(crate) fn leave_sample(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Stage::Design(design) = &mut self.stage else { return false };
        let Some(behind) = design.behind.take() else { return false };
        self.stage = *behind;
        self.put_away();
        let back = match &self.stage {
            Stage::Design(design) => Some((design.session.clone(), design.project.clone())),
            _ => None,
        };
        match back {
            Some((session, project)) => {
                self.transfer.update(cx, |transfer, cx| {
                    transfer.attach(session, None, cx);
                    if let Some(project) = project {
                        transfer.join(project, cx);
                    }
                });
                self.show_state(window, cx);
            }
            None => {
                self.transfer.update(cx, Transfer::detach);
                window.set_window_title("NexMap");
                window.set_window_edited(false);
            }
        }
        self.refocus(window, cx);
        cx.notify();
        true
    }

    /// Its file is made, or could not be: leaves, if that was waiting for it.
    fn filed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(leave) = self.after_filing.take() {
            leave(self, window, cx);
        }
    }

    /// The person did not get to where they were going, so the design on screen is not
    /// to be lost after all.
    fn stay(&mut self) {
        if let Stage::Design(design) = &mut self.stage {
            design.given_up = None;
        }
    }

    /// The design on screen, whether or not it has a file yet.
    fn session(&self) -> Option<Entity<Session>> {
        match &self.stage {
            Stage::Design(design) => Some(design.session.clone()),
            _ => None,
        }
    }

    /// Says where the file of a design is, the first time that somebody saves it.
    fn tell_where(&mut self, project: &Entity<Project>, window: &mut Window, cx: &mut Context<Self>) {
        let Stage::Design(design) = &mut self.stage else { return };
        if design.told_where != Told::Soon {
            return;
        }
        design.told_where = Told::Yes;
        let path = project.read(cx).path();
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let folder = transfer::save::place_of(&path);
        let inside =
            move |cx: &mut App| {
                let path = path.clone();
                div()
                    .debug_selector(|| "saved-where".into())
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div().flex_1().min_w_0().text_sm().child(format!("Saved {name}")).child(
                            div().text_xs().text_color(cx.theme().muted_foreground).child(folder.clone()),
                        ),
                    )
                    .child(
                        Button::new("saved-show")
                            .outline()
                            .small()
                            .label("Show in folder")
                            .on_click(move |_, _, cx| cx.reveal_path(&path)),
                    )
                    .into_any_element()
            };
        let note = Notification::new().with_type(NotificationType::Success).id::<SavedWhere>();
        notes::tell_more(note, inside, window, cx);
    }

    /// Joins a file to the design on screen, and follows how saving it goes.
    fn give_file(&mut self, project: Entity<Project>, window: &mut Window, cx: &mut Context<Self>) {
        let followed = cx.subscribe_in(&project, window, |this, project, _: &StateChanged, window, cx| {
            match project.read(cx).state().clone() {
                SaveState::Failed(reason) => not_safe(reason, project.read(cx).is_unkept(), window, cx),
                SaveState::Conflict(reason) => conflict(project, reason, window, cx),
                SaveState::Saved => {
                    forget_trouble(window, cx);
                    this.tell_where(project, window, cx);
                }
                SaveState::Unsaved | SaveState::Saving => {}
            }
            this.show_state(window, cx);
        });
        let safe = cx.subscribe_in(&project, window, |_, _, _: &Kept, window, cx| {
            window.remove_notification::<NotKept>(cx);
            window.remove_notification::<StillOpen>(cx);
        });
        let warned =
            cx.subscribe_in(&project, window, |_, _, _: &OldCopies, window, cx| old_copies(window, cx));
        let kept = cx.subscribe_in(&project, window, |_, _, OriginalKept(path), window, cx| {
            tell_kept(origin::kept(path).into(), window, cx);
        });
        if let Some((diagram, store)) = self.diagram().zip(Store::global(cx)) {
            let analysis = diagram.read(cx).analysis().clone();
            let tasks = cx.new(|cx| Watcher::new(&project, analysis, store, cx));
            self.follow_tasks(tasks, window, cx);
        }
        let Stage::Design(design) = &mut self.stage else { return };
        design._events.extend([followed, safe, warned, kept]);
        design.project = Some(project.clone());
        let id = project.read(cx).id().clone();
        design.session.update(cx, |session, _| session.project = Some(id));
        self.note_side(cx);
        // The same design as before, so what is open over it stays.
        self.transfer.update(cx, |transfer, cx| transfer.join(project, cx));
        self.show_state(window, cx);
        cx.notify();
    }

    /// Has the design on screen and its tasks know of each other.
    fn follow_tasks(&mut self, tasks: Entity<Watcher>, window: &mut Window, cx: &mut Context<Self>) {
        let told = cx.subscribe_in(&tasks, window, |this, _, news: &News, window, cx| {
            this.tell_tasks(news, window, cx);
        });
        let Stage::Design(design) = &mut self.stage else { return };
        design._events.push(told);
        tasks.update(cx, |tasks, _| tasks.in_window(window));
        design.diagram.update(cx, |diagram, cx| diagram.follow_tasks(&tasks, cx));
        if let Some(racks) = &design.racks {
            join_tasks(racks, &tasks, cx);
        }
        design.tasks = Some(Box::new(tasks));
    }

    /// Closes the window once the last edits have reached the disk.
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_leave(window, cx, |this, window, cx| this.close(window, cx)) {
            return;
        }
        let Some(store) = Store::global(cx) else { return self.leave(window, cx) };
        if std::mem::replace(&mut self.closing, true) {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let kept = this.update(cx, |this, cx| match this.project() {
                Some(project) => project.update(cx, Project::keep_now),
                None => Task::ready(Ok(())),
            });
            let kept = match kept {
                Ok(kept) => kept.await,
                Err(_) => Ok(()),
            };
            store.read_with(cx, |store, cx| store.settled(cx)).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.closing = false;
                match kept {
                    Ok(()) => this.leave(window, cx),
                    Err(error) => {
                        let shell = cx.weak_entity();
                        close_anyway(shell, error, window, cx);
                    }
                }
            });
        })
        .detach();
    }

    /// Closes the window, having the new version open next if one was just installed.
    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match updates::leave(cx) {
            Ok(()) => window.remove_window(),
            Err(why) => warn(why, window, cx),
        }
    }

    /// Shows the library. Unsaved work in the open project is kept, not saved:
    /// the library offers it back.
    pub fn go_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if Store::global(cx).is_none() || matches!(self.stage, Stage::Home { .. }) {
            return;
        }
        if !self.may_leave(window, cx, |this, window, cx| this.go_home(window, cx)) {
            return;
        }
        if let Some(project) = self.project() {
            project.update(cx, Project::keep);
        }
        let view = cx.new(|cx| Home::new(window, cx));
        let events = cx.subscribe_in(&view, window, |this, _, event: &HomeEvent, window, cx| match event {
            HomeEvent::Open(id) => this.open_project(id.clone(), Then::Show, window, cx),
            HomeEvent::OpenAt { project, object } => {
                this.open_project(project.clone(), Then::Select(object.clone()), window, cx);
            }
            HomeEvent::Restore { project, version } => {
                this.open_project(project.clone(), Then::Restore(version.clone()), window, cx);
            }
            HomeEvent::New => this.begin(None, window, cx),
            // There is one way to begin a floor, so nothing is asked.
            HomeEvent::Make(Making::Floors) => this.begin_floors(window, cx),
            HomeEvent::Make(making) => this.begin(Some(*making), window, cx),
            HomeEvent::OpenFile => this.open_file(window, cx),
            HomeEvent::Logo { project, name, logos } => {
                this.open_logo_of(project.clone(), name.clone(), logos.clone(), window, cx);
            }
            // What went wrong is said behind the dialog, so that gives way.
            HomeEvent::Refused => {
                if this.logo_view().is_some() {
                    this.uncover(window, cx);
                }
            }
            HomeEvent::Separate { path, original } => {
                this.separate(path.clone(), original.clone(), None, window, cx);
            }
            HomeEvent::Unclear(path) => this.join_if_ours(path.clone(), window, cx),
        });
        window.set_window_title("NexMap");
        window.set_window_edited(false);
        // Without the keyboard no shortcut would work here until something was clicked.
        view.focus_handle(cx).focus(window, cx);
        self.stage = Stage::Home { view, _events: events };
        forget_trouble(window, cx);
        forget_warnings(window, cx);
        self.put_away();
        self.transfer.update(cx, Transfer::detach);
        cx.notify();
    }

    pub fn open_project(&mut self, id: Id, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        forget_warnings(window, cx);
        self.try_open(id, None, then, window, cx);
    }

    fn try_open(
        &mut self,
        id: Id,
        password: Option<Zeroizing<String>>,
        then: Then,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(store) = Store::global(cx) else { return };
        let here = self.project().is_some_and(|p| *p.read(cx).id() == id);
        // It is on screen already, and would be said to be open in another window.
        if self.opening.as_ref() == Some(&id) || (here && matches!(then, Then::Show)) {
            return;
        }
        let (wanted, next) = (id.clone(), then.clone());
        let leave = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.open_project(wanted.clone(), next.clone(), window, cx);
        };
        if !self.may_leave(window, cx, leave) {
            return;
        }
        self.opening = Some(id.clone());
        let (wanted, asked, given) = (id.clone(), password.is_some(), password.clone());
        let restore = match &then {
            Then::Restore(version) => Some(version.clone()),
            _ => None,
        };
        let opened = store.update(cx, |store, cx| {
            store.write(cx, move |library| {
                let password = password.as_ref().map(|p| p.as_str());
                let opened = project::open(library, &wanted, password, restore.is_some())?;
                let earlier = match restore {
                    Some(version) => {
                        // Before anything else: adding a version can take the place of the
                        // oldest, which may be this one.
                        let earlier = library.load_version(opened.project.id(), &version)?;
                        // Nothing is lost by restoring: the design as it is now goes
                        // into the history first.
                        library.add_version(
                            &opened.project,
                            &opened.document,
                            VersionReason::BeforeRestore,
                            None,
                        )?;
                        Some(earlier)
                    }
                    None => None,
                };
                let side = library.project(opened.project.id())?.side;
                Ok((opened, earlier, side))
            })
        });
        cx.spawn_in(window, async move |this, cx| {
            let opened = opened.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.opening = None;
                match opened {
                    Ok((opened, earlier, side)) => {
                        let session = this.welcome(opened, side, store, window, cx);
                        match (then, earlier) {
                            (Then::Select(object), _) => this.show_object(object, window, cx),
                            (Then::Say(words), _) => tell_kept(words, window, cx),
                            (_, Some(earlier)) => session.update(cx, |session, cx| {
                                session.edit("Restore version", cx, |document| *document = earlier);
                            }),
                            _ => {}
                        }
                    }
                    Err(Error::PasswordNeeded | Error::Locked | Error::WrongPassword) => {
                        let answer =
                            move |this: &mut Self, password, window: &mut Window, cx: &mut Context<Self>| {
                                this.try_open(id.clone(), Some(password), then.clone(), window, cx);
                            };
                        ask_password(asked, answer, window, cx);
                    }
                    // Only now that it is unlocked does it say so.
                    Err(Error::UnclearOrigin { path }) => {
                        this.stay();
                        let ours = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                            this.open_vouched(id.clone(), given.clone(), then.clone(), window, cx);
                        };
                        origin::ask(&path, ours, window, cx);
                    }
                    // It was locked, and only now does it say whose copy it is.
                    Err(Error::Copy { path, project, .. }) => {
                        this.stay();
                        this.ask_copy(path, project, given, window, cx);
                    }
                    Err(error) => {
                        this.stay();
                        warn(error.to_string(), window, cx);
                    }
                }
            });
        })
        .detach();
    }

    /// Opens a project the person says is a desktop one.
    fn open_vouched(
        &mut self,
        id: Id,
        password: Option<Zeroizing<String>>,
        then: Then,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(store) = Store::global(cx) else { return };
        let project = id.clone();
        let vouched = store.update(cx, |store, cx| store.write(cx, move |l| l.vouch_for(&project)));
        cx.spawn_in(window, async move |this, cx| {
            let vouched = vouched.await;
            let _ = this.update_in(cx, |this, window, cx| match vouched {
                Ok(()) => this.try_open(id, password, then, window, cx),
                Err(error) => warn(error.to_string(), window, cx),
            });
        })
        .detach();
    }

    pub(crate) fn open_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        forget_warnings(window, cx);
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) | Err(_) => None,
                Ok(Err(error)) => {
                    let _ = this.update_in(cx, |_, window, cx| {
                        warn(transfer::no_dialog(&error), window, cx);
                    });
                    None
                }
            };
            if let Some(path) = path {
                let _ = this.update_in(cx, |this, window, cx| this.open_path(path, window, cx));
            }
        })
        .detach();
    }

    /// Opens a file the system asked for: a double-click, or a command line. Only
    /// the last of several is shown; the rest join the library.
    pub fn open_from_system(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        self.waiting.extend(paths);
        if self.ready {
            self.open_waiting(window, cx);
        }
    }

    fn open_waiting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // One that is not there must not keep the others from being opened.
        let (mut paths, gone): (Vec<_>, Vec<_>) =
            take(&mut self.waiting).into_iter().partition(|p| p.exists());
        if !(paths.is_empty() && gone.is_empty()) {
            forget_warnings(window, cx);
            tell_gone(&gone, window, cx);
        }
        let Some(last) = paths.pop() else { return };
        for path in paths {
            self.join(path, false, None, window, cx);
        }
        self.open_path_as(last, false, window, cx);
    }

    /// Adds a file to the library where it is, without opening it. `ours` is the person's
    /// word that it is a desktop project. `done` is said once it is there.
    fn join(
        &mut self,
        path: PathBuf,
        ours: bool,
        done: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if sandbox::hides(&path) {
            return out_of_reach(window, cx);
        }
        let Some(store) = Store::global(cx) else { return };
        let added = store.update(cx, |store, cx| store.write(cx, move |l| add(l, &path, ours)));
        cx.spawn_in(window, async move |this, cx| {
            let added = added.await;
            let _ = this.update_in(cx, |this, window, cx| match added {
                Ok(_) => {
                    if let Some(done) = done {
                        inform(done, window, cx);
                    }
                }
                Err(Error::UnclearOrigin { path }) => this.join_if_ours(path, window, cx),
                Err(error @ Error::Copy { .. }) => found_copy(&error, window, cx),
                Err(error) => warn(error.to_string(), window, cx),
            });
        })
        .detach();
    }

    /// Asks where a file is from, and adds it if it is ours.
    fn join_if_ours(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let file = path.clone();
        let ours = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.join(file.clone(), true, Some("The project is in your library.".into()), window, cx);
        };
        origin::ask(&path, ours, window, cx);
    }

    /// Opens a file from anywhere on disk, adding it to the library where it is.
    pub fn open_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        forget_warnings(window, cx);
        self.open_path_as(path, false, window, cx);
    }

    fn open_path_as(&mut self, path: PathBuf, ours: bool, window: &mut Window, cx: &mut Context<Self>) {
        if sandbox::hides(&path) {
            return out_of_reach(window, cx);
        }
        let Some(store) = Store::global(cx) else {
            let why = Store::why_closed(cx).unwrap_or_default();
            return warn(format!("The project could not be opened. {why}"), window, cx);
        };
        self.keep_typed(window, cx);
        if let Some(project) = self.project() {
            project.update(cx, Project::keep);
        }
        let looked_at = path.clone();
        let added = store.update(cx, |store, cx| store.write(cx, move |l| add(l, &path, ours)));
        cx.spawn_in(window, async move |this, cx| {
            let added = added.await;
            let _ = this.update_in(cx, |this, window, cx| match added {
                Ok(id) => this.try_open(id, None, Then::Show, window, cx),
                Err(Error::UnclearOrigin { path }) => {
                    let file = path.clone();
                    let ours = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                        this.open_path_as(file.clone(), true, window, cx);
                    };
                    origin::ask(&path, ours, window, cx);
                }
                Err(Error::Copy { path, project, .. }) => this.ask_copy(path, project, None, window, cx),
                Err(Error::BadProject(why)) => this.no_project(looked_at, why, window, cx),
                Err(error) => warn(error.to_string(), window, cx),
            });
        })
        .detach();
    }

    /// A file that was to be opened is no project. Says what it is, and offers to import what can
    /// be imported. `why` is for one that is a project, and broken.
    fn no_project(&mut self, path: PathBuf, why: String, window: &mut Window, cx: &mut Context<Self>) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let (file, named) = (path.clone(), name.clone());
        let floors = settings::with(cx, |s| s.floors);
        let looked = cx.background_spawn(async move {
            // It may be too large for an import, and a floor plan is often that large.
            if floors && is_plan_only(&file) {
                return Err(());
            }
            Ok(transfer::read_bytes(&file).ok().map(|bytes| nexmap_import::file_kind(&bytes, &named)))
        });
        cx.spawn_in(window, async move |this, cx| {
            let kind = looked.await;
            let _ = this.update_in(cx, |this, window, cx| {
                use nexmap_import::FileKind::{Importable, Other};
                let kind = match kind {
                    Err(()) => return this.offer_plan(path, false, window, cx),
                    Ok(Some(Importable("a picture"))) if floors => {
                        return this.offer_plan(path, true, window, cx);
                    }
                    Ok(kind) => kind,
                };
                let is_ours = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("nexmap"));
                match kind {
                    Some(Importable(what)) => {
                        let shell = cx.weak_entity();
                        let words = format!("{name} is {what}, and no project of NexMap. It can be imported.");
                        let notice = Notification::info(words).id::<NoProject>().autohide(false);
                        let notice = notice.action(move |_, _, _| {
                            let (shell, path) = (shell.clone(), path.clone());
                            Button::new("import-instead")
                                .debug_selector(|| "import-instead".into())
                                .label("Import it into a new project")
                                .on_click(move |_, window, cx| {
                                    window.remove_notification::<NoProject>(cx);
                                    let _ = shell.update(cx, |shell, cx| {
                                        shell.import_as_new(path.clone(), window, cx);
                                    });
                                })
                        });
                        notes::tell(notice, window, cx);
                    }
                    Some(Other(Some(what))) if !is_ours => warn(
                        format!(
                            "{name} is {what}. NexMap opens its own projects, which end in .nexmap. It can import \
                             tables from Excel and CSV, Visio and draw.io drawings, scans, and pictures."
                        ),
                        window,
                        cx,
                    ),
                    _ => warn(why, window, cx),
                }
            });
        })
        .detach();
    }

    /// Begins an empty project, and shows what the file would bring into it.
    fn import_as_new(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.create(Document::new("Untitled"), window, cx);
        if matches!(self.stage, Stage::Design(_)) {
            let transfer = self.transfer.clone();
            transfer.update(cx, |t, cx| t.import(Some(Incoming::File(path)), window, cx));
        }
    }

    /// A file that was to be opened is a copy of a project in the library: asks which of the two
    /// is meant.
    fn ask_copy(
        &mut self,
        path: PathBuf,
        original: Id,
        password: Option<Zeroizing<String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(store) = Store::global(cx) else { return };
        // The library does not tell of unsaved work that is open.
        let here = self.project().filter(|p| *p.read(cx).id() == original);
        let unsaved = here.is_some_and(|p| p.read(cx).session.read(cx).has_unsaved_changes());
        let wanted = original.clone();
        let found = store.update(cx, |store, cx| {
            store.write(cx, move |l| {
                let kept = l.drafts()?.iter().any(|draft| draft.project == wanted);
                Ok((l.project(&wanted)?.name, kept))
            })
        });
        cx.spawn_in(window, async move |this, cx| {
            let found = found.await;
            let _ = this.update_in(cx, |_, window, cx| match found {
                Ok((name, kept)) => {
                    let copy = Copied { path, original, name, unsaved: unsaved || kept, password };
                    ask_which(Rc::new(copy), window, cx);
                }
                Err(error) => warn(error.to_string(), window, cx),
            });
        })
        .detach();
    }

    /// Makes a copy of a project one of its own, named after its file, and opens it.
    fn separate(
        &mut self,
        path: PathBuf,
        original: Id,
        password: Option<Zeroizing<String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        forget_copy(window, cx);
        let Some(store) = Store::global(cx) else { return };
        let (file, given) = (path.clone(), password.clone());
        let made = store.update(cx, |store, cx| {
            store.write(cx, move |l| l.adopt_copy(&file, given.as_ref().map(|p| p.as_str())))
        });
        cx.spawn_in(window, async move |this, cx| {
            let made = made.await;
            let _ = this.update_in(cx, |this, window, cx| match made {
                Ok((id, kept)) => {
                    let then = kept.map_or(Then::Show, |path| Then::Say(origin::kept(&path).into()));
                    this.try_open(id, password, then, window, cx);
                }
                Err(Error::PasswordNeeded | Error::Locked | Error::WrongPassword) => {
                    let answer =
                        move |this: &mut Self, given, window: &mut Window, cx: &mut Context<Self>| {
                            this.separate(path.clone(), original.clone(), Some(given), window, cx);
                        };
                    ask_password(password.is_some(), answer, window, cx);
                }
                Err(error) => warn(error.to_string(), window, cx),
            });
        })
        .detach();
    }

    /// Shows a project the library has just opened, and says what happened to it.
    fn welcome(
        &mut self,
        opened: Opened,
        side: Option<Side>,
        store: Entity<Store>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Session> {
        let newer = opened.newer.is_some();
        let set_back = opened.draft.as_ref().is_some_and(|draft| draft.file_changed);
        let project = Project::new(opened, store, cx);
        let (recovered, repairs, session) = project.read_with(cx, |project, _| {
            (project.recovered, project.repairs.clone(), project.session.clone())
        });
        self.enter(Some(project), session.clone(), side, window, cx);
        if recovered {
            inform(
                "Your unsaved changes from last time are back. Undo returns to the saved file.",
                window,
                cx,
            );
        }
        if set_back {
            warn(
                "This file was changed elsewhere, so your unsaved work was not put back. It is in the project's versions as Unsaved work.",
                window,
                cx,
            );
        }
        if let Some(repairs) = repairs {
            warn(repairs, window, cx);
        }
        if newer {
            inform(
                "A newer version of NexMap saved this project. What this version does not know is not shown, but it stays in the file.",
                window,
                cx,
            );
        }
        session
    }

    /// Shows a design that belongs to no file.
    pub fn show(&mut self, document: Document, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_typed(window, cx);
        let session = cx.new(|_| Session::new(document));
        self.enter(None, session, None, window, cx);
    }

    /// Shows what a task is about on the side that is showing.
    fn show_task(&mut self, task: Option<&ToDo>, cx: &mut Context<Self>) {
        let Stage::Design(design) = &self.stage else { return };
        match (design.showing, &design.racks) {
            (Side::Racks, Some(racks)) => racks.update(cx, |racks, cx| racks.show_task(task, cx)),
            _ => design.diagram.update(cx, |diagram, cx| diagram.show_task(task, cx)),
        }
    }

    /// How many tasks of the open project are not done.
    pub fn open_tasks(&self, cx: &App) -> usize {
        match &self.stage {
            Stage::Design(design) => design.tasks.as_ref().map_or(0, |t| t.read(cx).index().open().len()),
            _ => 0,
        }
    }

    /// What the tasks ask of the window.
    fn tell_tasks(&mut self, news: &News, window: &mut Window, cx: &mut Context<Self>) {
        match news {
            News::Show(task) => self.show_task(task.as_deref(), cx),
            News::Failed(why) => warn(why.clone(), window, cx),
            // The word about these stands over the drawing.
            News::Made { .. } | News::Turned(_) => {}
        }
    }

    /// Asks for a task about a device, and puts it with the project's others.
    fn add_task(&mut self, device: &Id, window: &mut Window, cx: &mut Context<Self>) {
        let Stage::Design(design) = &self.stage else { return };
        let (Some(project), Some(store)) = (&design.project, Store::global(cx)) else {
            // The library keeps tasks by project, and this is in none.
            return warn("Save this design as a project first. Tasks are kept with the project.", window, cx);
        };
        let project = project.read(cx).id().clone();
        let session = design.session.read(cx);
        let Some(name) = session.document().devices.get(device.as_str()).map(|d| display_name(d).to_owned())
        else {
            return;
        };
        let (device, shell) = (device.clone(), cx.weak_entity());
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("What is there to do?"));
        input.update(cx, |input, cx| input.focus(window, cx));
        let tasks = design.tasks.as_ref().map(|tasks| tasks.downgrade());
        let offer = tasks.map(|tasks| cx.new(|cx| Offer::new(&input, tasks, device.clone(), cx)));
        window.open_dialog(cx, move |dialog, _, _| {
            let add = {
                let (input, store, offer) = (input.clone(), store.clone(), offer.clone());
                let (project, device, shell) = (project.clone(), device.clone(), shell.clone());
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    let title = input.read(cx).value().trim().to_owned();
                    if title.is_empty() {
                        return false;
                    }
                    let wish = offer.as_ref().and_then(|offer| offer.read(cx).taken().cloned());
                    let watch = wish.map(|wish| wish.watch());
                    let new = NewTask { title, object: Some(device.clone()), watch, ..Default::default() };
                    let project = project.clone();
                    let made = store.update(cx, |store, cx| {
                        store.write(cx, move |l| l.add_task(&project, &new).map(drop))
                    });
                    let _ = shell.update(cx, |_, cx| {
                        cx.spawn_in(window, async move |this, cx| {
                            let made = made.await;
                            let _ = this.update_in(cx, |_, window, cx| match made {
                                Ok(()) => {
                                    forget_warnings(window, cx);
                                    let text = "Task added. You find it under Tasks in the project library.";
                                    notes::tell(Notification::success(text), window, cx);
                                }
                                Err(error) => {
                                    warn(format!("The task was not added. {error}"), window, cx);
                                }
                            });
                        })
                        .detach();
                    });
                    true
                }
            };
            dialog
                .title(format!("Add a task about {name}"))
                .w(px(440.))
                .child(div().pt_2().child(Input::new(&input).aria_label("What is there to do?")))
                .children(offer.clone())
                .footer(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("task-cancel")
                                .label("Cancel")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(Button::new("task-add").primary().label("Add the task").on_click({
                            let add = add.clone();
                            move |event, window, cx| {
                                if add(event, window, cx) {
                                    window.close_dialog(cx);
                                }
                            }
                        })),
                )
                .on_ok(add)
        });
    }

    /// Opens on the side used last, or the one that has something in it.
    fn enter(
        &mut self,
        project: Option<Entity<Project>>,
        session: Entity<Session>,
        side: Option<Side>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let diagram = cx.new(|cx| Workbench::new(session.clone(), window, cx));
        let side = Shape::of(session.read(cx).document()).opens_on(side);
        let edits =
            cx.subscribe_in(
                &session,
                window,
                |this, session, event: &editor::Event, window, cx| match event {
                    editor::Event::Edited => {
                        if let Stage::Design(design) = &mut this.stage {
                            design.worked_in = true;
                        }
                        this.tell_sides(cx);
                    }
                    editor::Event::Going { gone, words, rules } => {
                        ask_going(session.clone(), gone.clone(), words, *rules, window, cx);
                    }
                    _ => {}
                },
            );
        let events = vec![
            edits,
            cx.subscribe_in(&diagram, window, |this, _, event: &WorkbenchEvent, window, cx| match event {
                WorkbenchEvent::Home => this.go_home(window, cx),
                WorkbenchEvent::Save => this.save(&Save, window, cx),
                WorkbenchEvent::ChooseVersion => this.show_history(window, cx),
                WorkbenchEvent::Export => this.export(window, cx),
                WorkbenchEvent::OpenRack(rack) => this.led(window, cx, |this, window, cx| {
                    this.turn_to(Side::Racks, window, cx);
                    if let Stage::Design(design) = &this.stage
                        && let Some(racks) = &design.racks
                    {
                        racks.update(cx, |racks, cx| racks.show_rack(rack.clone(), cx));
                    }
                }),
                WorkbenchEvent::WithoutPower(gear) => this.led(window, cx, |this, window, cx| {
                    this.turn_to(Side::Racks, window, cx);
                    if let Stage::Design(design) = &this.stage
                        && let Some(racks) = &design.racks
                    {
                        racks.update(cx, |racks, cx| racks.show_suggested(gear, cx));
                    }
                }),
                WorkbenchEvent::Configs => this.export_as(transfer::Kind::Configs, window, cx),
                WorkbenchEvent::EditPorts(device) => this.edit_ports(device.clone(), window, cx),
                WorkbenchEvent::Labels => this.export_as(transfer::Kind::Labels, window, cx),
                WorkbenchEvent::AddTask(device) => this.add_task(device, window, cx),
                WorkbenchEvent::Import => {
                    this.transfer.update(cx, |transfer, cx| transfer.import(None, window, cx));
                }
                WorkbenchEvent::Paste => {
                    this.transfer.update(cx, |transfer, cx| transfer.paste(window, cx));
                }
            }),
        ];
        let drawn = session.clone();
        self.transfer.update(cx, |transfer, cx| transfer.attach(drawn, None, cx));
        // What was said about the design before is not about this one.
        forget_trouble(window, cx);
        self.stage = Stage::Design(Box::new(Design {
            project: None,
            session,
            diagram,
            joined: false,
            racks: None,
            tasks: None,
            running: None,
            with_services: false,
            floors: None,
            with_floors: false,
            showing: Side::Diagram,
            came: Vec::new(),
            from_diagram: false,
            filing: Filing::default(),
            given_up: None,
            logo: Box::default(),
            begun_here: false,
            worked_in: false,
            told_where: Told::default(),
            behind: None,
            _events: events,
        }));
        self.put_away();
        self.turn_to(side, window, cx);
        if let Stage::Design(design) = &mut self.stage {
            design.from_diagram = false;
        }
        self.tell_sides(cx);
        match project {
            Some(project) => self.give_file(project, window, cx),
            None => self.show_state(window, cx),
        }
        cx.notify();
    }

    /// The person is back at the window.
    fn look_again(&mut self, cx: &mut Context<Self>) {
        if let Stage::Design(design) = &self.stage {
            design.diagram.update(cx, |diagram, cx| diagram.retry_pictures(cx));
        }
    }

    /// Shows the diagram or the racks of the open project.
    pub fn turn_to(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let Stage::Design(design) = &mut self.stage else { return };
        // Whoever goes to a side by themselves was not led there.
        if side != design.showing {
            design.came.clear();
        }
        design.from_diagram |= side == Side::Racks && design.showing == Side::Diagram;
        design.showing = side;
        match side {
            Side::Diagram => {
                design.diagram.focus_handle(cx).focus(window, cx);
                design.diagram.update(cx, |diagram, cx| diagram.retry_pictures(cx));
            }
            Side::Services => {
                design.with_services = true;
                if design.running.is_none() {
                    let session = design.session.clone();
                    let running = cx.new(|cx| RunningView::new(session, window, cx));
                    design._events.push(cx.subscribe_in(&running, window, Self::heard_running));
                    design.running = Some(running);
                }
                design.focus_handle(cx).focus(window, cx);
            }
            Side::Floors => {
                design.with_floors = true;
                if design.floors.is_none() {
                    let session = design.session.clone();
                    let analysis = design.diagram.read(cx).analysis().clone();
                    let floors = cx.new(|cx| Floors::new(session, analysis, window, cx));
                    design._events.push(cx.subscribe_in(&floors, window, Self::heard_floors));
                    design.floors = Some(floors);
                } else if let Some(floors) = design.floors.clone() {
                    floors.update(cx, |floors, cx| floors.shown_again(cx));
                }
                design.focus_handle(cx).focus(window, cx);
            }
            Side::Racks => {
                let session = design.session.clone();
                let racks = match &design.racks {
                    Some(racks) => racks.clone(),
                    None => {
                        let racks = cx.new(|cx| RackDesigner::new(session, window, cx));
                        design._events.push(cx.subscribe_in(
                            &racks,
                            window,
                            |this, _, event: &RackEvent, window, cx| match event {
                                RackEvent::GoHome => this.go_home(window, cx),
                                RackEvent::Save => this.save(&Save, window, cx),
                                RackEvent::GoBack => this.turn_to(Side::Diagram, window, cx),
                                RackEvent::ShowOnDiagram(id) => this.led(window, cx, |this, window, cx| {
                                    this.turn_to(Side::Diagram, window, cx);
                                    if let Stage::Design(design) = &this.stage {
                                        design.session.update(cx, |s, cx| s.reveal(vec![id.clone()], cx));
                                    }
                                }),
                                RackEvent::ShowOnFloor(target) => {
                                    this.show_on_floor(Some(target.clone()), window, cx);
                                }
                                RackEvent::EditPorts(device) => {
                                    this.edit_ports(device.clone(), window, cx);
                                }
                                RackEvent::Export { rack, list } => {
                                    let start = transfer::from_racks(rack.clone(), *list);
                                    this.transfer.update(cx, |t, cx| t.export(start, window, cx));
                                }
                                RackEvent::ExportArea { place, list } => {
                                    let start = transfer::from_area(place.clone(), *list);
                                    this.transfer.update(cx, |t, cx| t.export(start, window, cx));
                                }
                            },
                        ));
                        if let Some(tasks) = &design.tasks {
                            join_tasks(&racks, tasks, cx);
                        }
                        design.racks.insert(racks).clone()
                    }
                };
                racks.focus_handle(cx).focus(window, cx);
            }
        }
        self.note_side(cx);
        self.tell_sides(cx);
        self.expect_tour(cx);
        self.show_state(window, cx);
        cx.notify();
    }

    fn heard_running(
        &mut self,
        _: &Entity<RunningView>,
        event: &RunningEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            RunningEvent::GoHome => self.go_home(window, cx),
            RunningEvent::Save => self.save(&Save, window, cx),
            RunningEvent::Export => self.export(window, cx),
            RunningEvent::Compose(on) => self.open_compose(on.clone(), None, window, cx),
            RunningEvent::ShowDevice(id) => {
                let Stage::Design(design) = &self.stage else { return };
                let document = design.session.read(cx).document();
                let device = document.devices.get(id.as_str());
                let racked = device.is_some_and(nexmap_engine::topology::is_parked);
                self.led(window, cx, |this, window, cx| {
                    this.turn_to(if racked { Side::Racks } else { Side::Diagram }, window, cx);
                    this.show_object(id.clone(), window, cx);
                });
            }
        }
    }

    fn heard_floors(
        &mut self,
        _: &Entity<Floors>,
        event: &FloorsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            FloorsEvent::GoHome => self.go_home(window, cx),
            FloorsEvent::Save => self.save(&Save, window, cx),
            FloorsEvent::Export => self.export(window, cx),
            FloorsEvent::Dropped(paths) => self.dropped(paths.paths(), window, cx),
            FloorsEvent::Show(id) => {
                self.led(window, cx, |this, window, cx| this.show_object(id.clone(), window, cx));
            }
            FloorsEvent::Connect(id) => {
                let id = id.clone();
                self.led(window, cx, |this, window, cx| {
                    this.turn_to(Side::Racks, window, cx);
                    if let Some(racks) = this.design().and_then(|design| design.racks.clone()) {
                        racks.update(cx, |racks, cx| racks.begin_outside(&id, cx));
                    }
                });
            }
            FloorsEvent::ShowRunning(id) => self.show_running(id.clone(), window, cx),
            FloorsEvent::ShowRoom(room, side) => self.show_room(room.clone(), *side, window, cx),
            FloorsEvent::Details(event) => {
                let Stage::Design(design) = &self.stage else { return };
                let (diagram, session) = (design.diagram.clone(), design.session.read(cx));
                if matches!(event, InspectorEvent::EditPorts) {
                    if let Some(id) = session.selection().iter().next().cloned() {
                        self.edit_ports(id, window, cx);
                    }
                    return;
                }
                // The others open something that stands beside the diagram.
                if !matches!(event, InspectorEvent::Labels) {
                    self.led(window, cx, |this, window, cx| this.turn_to(Side::Diagram, window, cx));
                }
                diagram.update(cx, |diagram, cx| diagram.heard_details(event, cx));
            }
        }
    }

    /// Shows what is in a Docker Compose file before any of it is taken in.
    pub fn open_compose(
        &mut self,
        on: Option<nexmap_model::Target>,
        file: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_busy(window, cx) || self.presentation().is_some() {
            return;
        }
        let Stage::Design(design) = &self.stage else { return };
        let session = design.session.clone();
        session.update(cx, |session, cx| session.finish_typing(cx));
        let view = cx.new(|cx| ComposeView::new(session, on, window, cx));
        self.show_compose(&view, window, cx);
        let pasted = crate::clipboard::read(cx).and_then(|c| c.text()).filter(|t| looks_like_compose(t));
        // One that has just been added is done with, though it is still on the clipboard.
        let pasted = pasted.filter(|t| self.composed.is_none() || mark_of(t) != self.composed);
        view.update(cx, |view, cx| match (file, pasted) {
            (Some(file), _) => view.read_file(file, cx),
            // What was copied to be pasted here saves a step.
            (None, Some(text)) => view.set_text(text, window, cx),
            _ => {}
        });
    }

    /// What is open over the window, if it is one of these.
    pub fn on_top<V: Render>(&self) -> Option<Entity<V>> {
        self.front.over()?.downcast::<V>().ok()
    }

    fn show_compose(&mut self, view: &Entity<ComposeView>, window: &mut Window, cx: &mut Context<Self>) {
        let events = vec![
            self.dismisses(view, window, cx),
            cx.subscribe_in(view, window, |this, view, ComposeAdded(made), window, cx| {
                this.composed = view.read(cx).mark(cx);
                this.uncover(window, cx);
                this.turn_to(Side::Services, window, cx);
                if let Some(running) = this.running() {
                    running.update(cx, |running, cx| running.show_added(made, false, cx));
                }
            }),
        ];
        self.cover(view.clone(), events, window, cx);
    }

    /// From what runs, over to where the network is weighed.
    pub fn what_helps(&mut self, _: &crate::running::WhatHelps, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_busy(window, cx) || self.presentation().is_some() {
            return;
        }
        self.led(window, cx, |this, window, cx| this.turn_to(Side::Diagram, window, cx));
        if let Some(diagram) = self.diagram() {
            diagram.update(cx, |diagram, cx| diagram.ask_what_helps(window, cx));
        }
    }

    /// A design as a list, typed. What was there stays.
    pub fn type_in(&mut self, _: &TypeIn, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_busy(window, cx) || self.presentation().is_some() {
            return;
        }
        let Stage::Design(design) = &self.stage else { return };
        let session = design.session.clone();
        session.update(cx, |session, cx| session.finish_typing(cx));
        let compose_for = session.clone();
        let view = cx.new(|cx| TypedView::new(session, window, cx));
        let events = vec![
            self.dismisses(&view, window, cx),
            cx.subscribe_in(&view, window, move |this, _, event: &Elsewhere, window, cx| {
                let text = match event {
                    Elsewhere::Compose(text) => text,
                    Elsewhere::Table(text) => {
                        this.uncover(window, cx);
                        let table = Incoming::Text(text.clone());
                        return this.transfer.update(cx, |t, cx| t.import(Some(table), window, cx));
                    }
                };
                let view = cx.new(|cx| ComposeView::new(compose_for.clone(), None, window, cx));
                view.update(cx, |view, cx| {
                    view.moved();
                    view.set_text(text.clone(), window, cx);
                });
                this.uncover(window, cx);
                this.show_compose(&view, window, cx);
            }),
            cx.subscribe_in(&view, window, |this, _, _: &TypedIn, window, cx| {
                this.uncover(window, cx);
                // From Lifelines it is seen at once as what it came to be.
                if let Some(running) = this.running() {
                    running.update(cx, |running, cx| running.go(Face::Sheet, None, window, cx));
                }
            }),
        ];
        self.cover(view, events, window, cx);
    }

    /// Remembers the side on screen, for the next time the project opens.
    fn note_side(&self, cx: &mut Context<Self>) {
        let Stage::Design(design) = &self.stage else { return };
        let Design { project: Some(project), showing, .. } = &**design else { return };
        let Some(store) = Store::global(cx) else { return };
        let (id, side) = (project.read(cx).id().clone(), *showing);
        // Not knowing it costs one press, so a failure is not worth a word.
        store.read(cx).read(cx, move |library| library.set_side(&id, side)).detach();
    }

    /// Of the diagram and the racks, the one the design is about while it is about only one:
    /// nothing is on the other, and nobody has asked for it. What runs on the machines is
    /// beside either.
    pub fn alone(&self, cx: &App) -> Option<Side> {
        let Stage::Design(design) = &self.stage else { return None };
        if design.joined {
            return None;
        }
        let document = design.session.read(cx).document();
        let (network, racks) = (Shape::has_network(document), Shape::has_racks(document));
        match (network, racks) {
            (true, true) => None,
            // Looking at the empty side is a reason to show the way back.
            (true, false) => (design.showing != Side::Racks).then_some(Side::Diagram),
            (false, true) => (design.showing != Side::Diagram).then_some(Side::Racks),
            (false, false) if design.showing != Side::Racks => Some(Side::Diagram),
            (false, false) => (!design.from_diagram).then_some(Side::Racks),
        }
    }

    /// Whether what runs is offered or shown for this design. Those who do not want it turn
    /// it off in the settings, and see it only where a design has something there.
    pub(crate) fn has_services(&self, cx: &App) -> (bool, bool) {
        let Stage::Design(design) = &self.stage else { return (false, false) };
        let shown = design.showing == Side::Services
            || design.with_services
            || !design.session.read(cx).document().services.is_empty();
        (shown, shown || settings::with(cx, |s| s.services))
    }

    /// Whether the floors are shown or offered for this design, in the same way.
    pub(crate) fn has_floors(&self, cx: &App) -> (bool, bool) {
        let Stage::Design(design) = &self.stage else { return (false, false) };
        let shown = design.showing == Side::Floors
            || design.with_floors
            || !design.session.read(cx).document().floor_plans.is_empty();
        (shown, shown || settings::with(cx, |s| s.floors))
    }

    /// Lets the rack designer know whether there is a diagram, so that it does not talk of
    /// one. The diagram says nothing of racks until there are some.
    fn tell_sides(&mut self, cx: &mut Context<Self>) {
        let alone = self.alone(cx);
        let Stage::Design(design) = &self.stage else { return };
        if let Some(racks) = &design.racks {
            racks.update(cx, |racks, cx| racks.set_alone(alone == Some(Side::Racks), cx));
        }
    }

    /// Goes to the other side because the person wants something there. From now on the
    /// two know of each other.
    pub fn add_side(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let Stage::Design(design) = &mut self.stage else { return };
        // What runs, or where it stands, is no reason to speak of racks, or of a diagram.
        if matches!(side, Side::Diagram | Side::Racks) {
            design.joined = true;
        }
        self.turn_to(side, window, cx);
    }

    /// The open diagram.
    pub fn diagram(&self) -> Option<Entity<Workbench>> {
        match &self.stage {
            Stage::Design(design) => Some(design.diagram.clone()),
            _ => None,
        }
    }

    /// The open racks, once they have been shown.
    pub fn racks(&self) -> Option<Entity<RackDesigner>> {
        match &self.stage {
            Stage::Design(design) => design.racks.clone(),
            _ => None,
        }
    }

    /// The window with the ports and parts of a device, while it is open.
    pub fn parts(&self) -> Option<Entity<PartsEditor>> {
        self.front.over()?.downcast().ok()
    }

    /// What runs on the machines, once it has been shown.
    pub fn running(&self) -> Option<Entity<RunningView>> {
        match &self.stage {
            Stage::Design(design) => design.running.clone(),
            _ => None,
        }
    }

    /// Where things stand on the floors, once it has been shown.
    pub fn floors(&self) -> Option<Entity<Floors>> {
        match &self.stage {
            Stage::Design(design) => design.floors.clone(),
            _ => None,
        }
    }

    /// Which side of the open project is showing.
    pub fn showing(&self) -> Option<Side> {
        match &self.stage {
            Stage::Design(design) => Some(design.showing),
            _ => None,
        }
    }

    /// Tells the window and the editor how saving stands.
    fn show_state(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Stage::Design(design) = &self.stage else { return };
        let Some(project) = &design.project else {
            let note = match &design.filing {
                Filing::Loose { .. } => None,
                Filing::Sample => Some((Tone::Neutral, "A sample. It is not kept".into())),
                Filing::Underway => Some((Tone::Neutral, "Saving".into())),
                Filing::Nowhere => Some((Tone::Warning, "Not in a file".into())),
            };
            window.set_window_title(&format!("{} – NexMap", design.session.read(cx).document().project.name));
            design.note_saving(note, cx);
            return;
        };
        title(project, window, cx);
        let note = match project.read(cx).state() {
            SaveState::Saved if untouched(design.session.read(cx)) => {
                Some((Tone::Neutral, "Nothing to save yet".into()))
            }
            // The editor words these two itself.
            SaveState::Saved | SaveState::Unsaved => None,
            SaveState::Saving => Some((Tone::Neutral, "Saving".into())),
            SaveState::Failed(_) => Some((Tone::Bad, "Not saved".into())),
            SaveState::Conflict(_) => Some((Tone::Warning, "The file has changed".into())),
        };
        design.note_saving(note, cx);
    }

    /// Shows the project's earlier versions.
    pub fn show_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_busy(window, cx) {
            return;
        }
        let Some(project) = self.project().cloned() else {
            if self.is_open() {
                inform("Save the design first. Versions are kept from then on.", window, cx);
            }
            return;
        };
        let view = cx.new(|cx| History::new(project, window, cx));
        let events = vec![
            self.dismisses(&view, window, cx),
            cx.subscribe_in(&view, window, |this, _, event: &HistoryEvent, window, cx| match event {
                HistoryEvent::Compare { name, earlier } => {
                    this.uncover(window, cx);
                    this.compare(name.clone(), (**earlier).clone(), window, cx);
                }
                HistoryEvent::CompareFile => {
                    this.uncover(window, cx);
                    this.choose_to_compare(window, cx);
                }
                HistoryEvent::Restored(words) => {
                    this.uncover(window, cx);
                    audio::play(Sound::Success, cx);
                    inform(words.clone(), window, cx);
                }
                HistoryEvent::Said(words) => inform(words.clone(), window, cx),
            }),
        ];
        self.cover(view, events, window, cx);
    }

    /// Shows how the design differs from another: on the diagram, or beside the racks when
    /// they are all there is.
    pub(crate) fn compare(
        &mut self,
        name: SharedString,
        earlier: Document,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.alone(cx) == Some(Side::Racks)
            && let Stage::Design(design) = &self.stage
        {
            let session = design.session.clone();
            let view = cx.new(|cx| Changes::new(name, earlier, session, cx));
            let events = vec![
                self.dismisses(&view, window, cx),
                cx.subscribe_in(&view, window, |this, _, ShowChange(id), window, cx| {
                    this.uncover(window, cx);
                    this.show_changed(id.clone(), window, cx);
                }),
            ];
            return self.cover(view, events, window, cx);
        }
        self.turn_to(Side::Diagram, window, cx);
        if let Stage::Design(design) = &self.stage {
            design.diagram.update(cx, |diagram, cx| diagram.compare_with(name, earlier, cx));
        }
    }

    /// Opens the ports and parts of a device, from the racks or from the diagram.
    pub(crate) fn edit_ports(
        &mut self,
        device: nexmap_model::Id,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Stage::Design(design) = &self.stage else { return };
        let session = design.session.clone();
        let view = cx.new(|cx| PartsEditor::new(session, device, window, cx));
        let events = vec![self.dismisses(&view, window, cx)];
        self.cover(view, events, window, cx);
    }

    /// Asks for a file to compare with, such as a colleague's.
    fn choose_to_compare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_open() {
            return;
        }
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Compare".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update_in(cx, |this, window, cx| match chosen {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        this.compare_file(path, None, window, cx);
                    }
                }
                Ok(Err(error)) => {
                    warn(transfer::no_dialog(&error), window, cx);
                }
                Ok(Ok(None)) | Err(_) => {}
            });
        })
        .detach();
    }

    /// Compares the design with the one in a file. The file is only read, and does not
    /// join the library.
    pub fn compare_file(
        &mut self,
        path: PathBuf,
        password: Option<Zeroizing<String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.compare_file_as(path, false, password, window, cx);
    }

    fn compare_file_as(
        &mut self,
        path: PathBuf,
        ours: bool,
        password: Option<Zeroizing<String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (asked, from, given) = (password.is_some(), path.clone(), password.clone());
        let word = move || password.as_ref().map(|p| p.as_str().to_owned()).map(Zeroizing::new);
        let read = match Store::global(cx) {
            _ if ours => {
                cx.background_spawn(async move { read_own_file(&from, word().as_ref().map(|p| p.as_str())) })
            }
            // The library knows its own files, also those from before there was a mark.
            Some(store) => store
                .read(cx)
                .read(cx, move |library| library.read_file(&from, word().as_ref().map(|p| p.as_str()))),
            None => cx.background_spawn(async move { read_file(&from, word().as_ref().map(|p| p.as_str())) }),
        };
        cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            let _ = this.update_in(cx, |this, window, cx| match read {
                Ok(theirs) => {
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
                    this.compare(name.unwrap_or_default().into(), theirs, window, cx);
                }
                Err(Error::PasswordNeeded | Error::WrongPassword) => {
                    let answer =
                        move |this: &mut Self, password, window: &mut Window, cx: &mut Context<Self>| {
                            this.compare_file_as(path.clone(), ours, Some(password), window, cx);
                        };
                    ask_password(asked, answer, window, cx);
                }
                Err(Error::UnclearOrigin { .. }) => {
                    let file = path.clone();
                    let yes = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                        this.compare_file_as(file.clone(), true, given.clone(), window, cx);
                    };
                    origin::ask(&path, yes, window, cx);
                }
                Err(error) => warn(error.to_string(), window, cx),
            });
        })
        .detach();
    }

    /// The export window starts with what is showing: the drawing as it looks on the
    /// canvas, or the racks.
    fn export_start(&self, cx: &App) -> Start {
        let Stage::Design(design) = &self.stage else { return Start::default() };
        if let (Side::Racks, Some(racks)) = (design.showing, &design.racks) {
            let racks = racks.read(cx);
            return transfer::from_racks(racks.close_up().cloned(), racks.open_schedule());
        }
        if let (Side::Services, Some(running)) = (design.showing, &design.running) {
            let running = running.read(cx);
            let arranged = running.plan().read(cx).arranged();
            let kind =
                if running.face() == Face::Sheet { transfer::Kind::Sheet } else { transfer::Kind::Plan };
            return Start { kind: Some(kind), arranged, ..Start::default() };
        }
        if let (Side::Floors, Some(floors)) = (design.showing, &design.floors) {
            let floor = floors.read(cx).floor().cloned();
            return Start {
                kind: floor.is_some().then_some(transfer::Kind::Floor),
                floor,
                ..Start::default()
            };
        }
        let diagram = design.diagram.read(cx);
        let canvas = diagram.canvas().read(cx);
        let projection = match canvas.plane() {
            _ if canvas.is_blueprint() => Drawn::Blueprint,
            Plane::Iso => Drawn::Iso,
            Plane::Flat => Drawn::Flat,
        };
        Start { projection, colour_by: diagram.coloured_by(cx), ..Start::default() }
    }

    fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let start = self.export_start(cx);
        self.transfer.update(cx, |transfer, cx| transfer.export(start, window, cx));
    }

    /// Opens the export window on one kind of thing, for what is selected.
    fn export_as(&mut self, kind: transfer::Kind, window: &mut Window, cx: &mut Context<Self>) {
        let Stage::Design(design) = &self.stage else { return };
        let session = design.session.read(cx);
        let selection = session.selection().clone();
        // In document order, so that the same selection always opens on the same one.
        let first = |d: &&nexmap_model::Device| {
            selection.contains(&d.id) && nexmap_export::config::is_configurable(d)
        };
        let device = session.document().devices.iter().find(first).map(|d| d.id.clone());
        let start = Start { kind: Some(kind), selection, device, ..self.export_start(cx) };
        self.transfer.update(cx, |transfer, cx| transfer.export(start, window, cx));
    }

    /// The export and import windows.
    pub fn transfer(&self) -> &Entity<Transfer> {
        &self.transfer
    }

    /// Files dropped on the window. Projects are opened; anything else is imported
    /// into the open design, one after another.
    pub fn dropped(&mut self, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        // A Compose file is no picture and no list of devices.
        if self.is_open()
            && let [path] = paths
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("yml") || e.eq_ignore_ascii_case("yaml"))
        {
            return self.open_compose(None, Some(path.clone()), window, cx);
        }
        if self.dropped_plan(paths, window, cx) {
            return;
        }
        let is_project = |path: &PathBuf| path.extension().is_some_and(|e| e.eq_ignore_ascii_case("nexmap"));
        let (projects, others): (Vec<_>, Vec<_>) = paths.iter().cloned().partition(is_project);
        if others.is_empty() {
            if self.ready {
                self.open_from_system(projects, window, cx);
            }
            return;
        }
        if !self.is_open() {
            return inform("Open a project first, then drop the file on it.", window, cx);
        }
        // Opening a project would take the design away from under the import.
        for path in projects {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let done = format!("{name} joined your library. The other files are imported here.");
            self.join(path, false, Some(done.into()), window, cx);
        }
        let files = others.into_iter().map(Incoming::File).collect();
        self.transfer.update(cx, |transfer, cx| transfer.import_all(files, window, cx));
    }

    /// Takes a dropped file as the plan of a floor where it can only be that: any picture while the
    /// floors are shown, and a PDF or an SVG everywhere, as nothing else is read from one. Elsewhere
    /// it asks first, and also about a picture where no project is open. Returns whether that was so.
    fn dropped_plan(&mut self, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) -> bool {
        let ends = |path: &PathBuf, all: &[&str]| {
            path.extension().is_some_and(|e| all.iter().any(|a| e.eq_ignore_ascii_case(a)))
        };
        let pdf = |path: &PathBuf| ends(path, &["pdf"]);
        let picture = |path: &PathBuf| pdf(path) || ends(path, &["png", "jpg", "jpeg", "webp", "gif", "svg"]);
        if let (Some(Side::Floors), Some(floors)) = (self.showing(), self.floors()) {
            let Some(path) = paths.iter().find(|p| picture(p)).cloned() else { return false };
            if self.is_busy(window, cx) || self.presentation().is_some() {
                return true;
            }
            floors.update(cx, |floors, cx| floors.take_plan(&path, window, cx));
            if paths.len() > 1 {
                inform("One plan at a time: the first one was taken.", window, cx);
            }
            return true;
        }
        let ([path], true) = (paths, settings::with(cx, |s| s.floors)) else { return false };
        let imported = !pdf(path) && !ends(path, &["svg"]);
        // In an open project a picture is read for its devices, as ever.
        let ours = !imported || self.is_home() && picture(path);
        if !ours || self.is_busy(window, cx) || self.presentation().is_some() {
            return false;
        }
        if !self.is_open() && !self.is_home() {
            return false;
        }
        self.offer_plan(path.clone(), imported, window, cx);
        true
    }

    /// Offers to take a file as the plan of a floor, in the open project or in a new one. A picture
    /// can be `imported` as well: a photo of a drawing becomes devices and links.
    fn offer_plan(&mut self, path: PathBuf, imported: bool, window: &mut Window, cx: &mut Context<Self>) {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let (answer, there) = match self.is_open() {
            true => ("Add it as a floor plan", "It goes to the floors of this project."),
            false => ("Start a project with it", ""),
        };
        let words = match (imported, self.is_open()) {
            (true, _) => format!("Is it the plan of a floor? {there}").trim().to_owned(),
            (false, true) => format!("NexMap reads the plan of a floor from a file like this. {there}"),
            (false, false) => {
                "NexMap reads the plan of a floor from a file like this, and can start a project with it."
                    .into()
            }
        };
        let this = cx.entity().downgrade();
        let inside = move |_: &mut App| {
            let (shell, file) = (this.clone(), path.clone());
            let take = Button::new("take-plan")
                .debug_selector(|| "take-plan".into())
                .primary()
                .small()
                .label(answer)
                .on_click(move |_, window, cx| {
                    let _ = shell.update(cx, |this, cx| this.take_plan(&file, window, cx));
                });
            let (shell, file) = (this.clone(), path.clone());
            let import = Button::new("import-instead")
                .debug_selector(|| "import-instead".into())
                .outline()
                .small()
                .label("Read devices from it")
                .on_click(move |_, window, cx| {
                    window.remove_notification::<PlanDropped>(cx);
                    let _ = shell.update(cx, |shell, cx| shell.import_as_new(file.clone(), window, cx));
                });
            div()
                .flex()
                .flex_col()
                .gap_2()
                .text_sm()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(name.clone()))
                .child(words.clone())
                .child(div().flex().gap_2().child(take).when(imported, |el| el.child(import)))
                .into_any_element()
        };
        let notice =
            Notification::new().with_type(NotificationType::Info).id::<PlanDropped>().autohide(false);
        notes::tell_more(notice, inside, window, cx);
    }

    /// Goes to the floors with the plan of one, in the open project or in a new one.
    fn take_plan(&mut self, path: &std::path::Path, window: &mut Window, cx: &mut Context<Self>) {
        window.remove_notification::<PlanDropped>(cx);
        if self.is_open() {
            self.turn_to(Side::Floors, window, cx);
        } else {
            self.keep(cx);
            self.create_as(Document::new("Untitled"), Some(Making::Floors), window, cx);
        }
        if let Some(floors) = self.floors() {
            floors.update(cx, |floors, cx| floors.read_plan(path, crate::ground::Goal::New, window, cx));
        }
    }

    pub fn is_open(&self) -> bool {
        matches!(self.stage, Stage::Design(_))
    }

    pub fn is_home(&self) -> bool {
        matches!(self.stage, Stage::Home { .. })
    }

    /// The open project, once it has a file.
    pub fn project(&self) -> Option<&Entity<Project>> {
        match &self.stage {
            Stage::Design(design) => design.project.as_ref(),
            _ => None,
        }
    }

    /// What stands in a field counts, also when nobody has left it yet. Call it before a design is
    /// saved or left.
    pub(crate) fn keep_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.stage {
            Stage::Design(design) => {
                design.diagram.update(cx, |diagram, cx| diagram.keep_typed(window, cx));
                if let Some(racks) = &design.racks {
                    racks.update(cx, |racks, cx| racks.keep_typed(window, cx));
                }
                self.transfer.update(cx, |transfer, cx| transfer.keep_typed(cx));
            }
            Stage::Home { view, .. } => view.update(cx, |home, cx| home.keep_typed(window, cx)),
            _ => {}
        }
    }

    fn save(&mut self, _: &Save, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_typed(window, cx);
        let Stage::Design(design) = &mut self.stage else { return };
        if let Some(project) = &design.project {
            if design.told_where == Told::No {
                design.told_where = Told::Soon;
            }
            project.update(cx, |project, cx| project.save(OnConflict::Stop, cx));
            audio::play(Sound::Save, cx);
            return;
        }
        match &design.filing {
            Filing::Nowhere => self.save_as(window, cx),
            Filing::Sample => {
                inform("This is a sample to try things on, so it is not saved.", window, cx);
            }
            // The project takes edits made meanwhile as soon as its file is there.
            Filing::Underway => inform("Its file is still being made. Save again in a moment.", window, cx),
            Filing::Loose { path, written } => {
                let (path, written) = (path.clone(), written.clone());
                self.write_loose(path, Some(written), true, window, cx);
            }
        }
    }
}

/// The files named on the command line, also those that are not there, so that this can be said.
/// What looks like an option is none.
pub fn files_named(arguments: impl Iterator<Item = OsString>) -> Vec<PathBuf> {
    let option = |path: &Path| path.as_os_str().as_encoded_bytes().starts_with(b"-");
    arguments
        .filter(|argument| !argument.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_file() || (!path.exists() && !option(path)))
        .map(|path| std::path::absolute(&path).unwrap_or(path))
        .collect()
}

/// Whether a design has something with this id that a person can go to.
pub(crate) fn holds(document: &Document, id: &Id) -> bool {
    let id = id.as_str();
    document.devices.contains(id)
        || document.racks.contains(id)
        || document.subnets.contains(id)
        || document.objects.contains(id)
        || document.links.contains(id)
        || document.services.contains(id)
        || document.people.contains(id)
}

/// What to do once a project is open.
#[derive(Clone)]
pub enum Then {
    Show,
    /// Select one object in it.
    Select(Id),
    /// Put an earlier version in place, as an edit.
    Restore(Id),
    /// Say where its file as it was has been kept.
    Say(SharedString),
}

/// Asks for the password of a protected file.
fn ask_password(
    wrong: bool,
    answer: impl Fn(&mut Shell, Zeroizing<String>, &mut Window, &mut Context<Shell>) + 'static,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    let answer = Rc::new(answer);
    let shell = cx.weak_entity();
    let input = cx.new(|cx| InputState::new(window, cx).masked(true).placeholder("Password"));
    input.update(cx, |input, cx| input.focus(window, cx));
    window.open_dialog(cx, move |dialog, _, cx| {
        let open = {
            let (shell, input, answer) = (shell.clone(), input.clone(), answer.clone());
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                let password = Zeroizing::new(input.read(cx).value().to_string());
                if password.is_empty() {
                    return false;
                }
                let _ = shell.update(cx, |shell, cx| answer(shell, password, window, cx));
                true
            }
        };
        dialog
            .title("This project is protected")
            .w(px(400.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .pt_2()
                    .child(Input::new(&input).mask_toggle().aria_label("Password"))
                    .when(wrong, |el| {
                        let bad = Tone::Bad.colour(cx);
                        el.child(div().text_sm().text_color(bad).child("That password does not open it."))
                    }),
            )
            .footer(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("password-cancel")
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(Button::new("password-open").primary().label("Open").on_click({
                        let open = open.clone();
                        move |event, window, cx| {
                            if open(event, window, cx) {
                                window.close_dialog(cx);
                            }
                        }
                    })),
            )
            .on_ok(open)
    });
}

/// Something runs on the devices that are to go, and is not to go without a word.
fn ask_going(
    session: Entity<Session>,
    gone: HashSet<Id>,
    words: &str,
    rules: bool,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    let document = session.read(cx).document();
    let title = match gone.iter().filter_map(|id| document.devices.get(id.as_str())).collect::<Vec<_>>() {
        all if all.len() == 1 => format!("Delete {}?", display_name(all[0])),
        all => format!("Delete {} devices?", all.len()),
    };
    let go = move |_: &mut Shell, cx: &mut Context<Shell>| {
        if session.update(cx, |session, cx| session.delete_gone(&gone, rules, cx)) {
            audio::play(Sound::Delete, cx);
        }
    };
    crate::running::plan::confirm(title, words.to_owned(), "Delete", go, window, cx);
}

/// The design is in no file, and leaving would lose it. That is only for the person to
/// decide.
fn unfiled(
    then: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    let (shell, then) = (cx.weak_entity(), Rc::new(then));
    window.open_dialog(cx, move |dialog, _, cx| {
        let (save, lose, then) = (shell.clone(), shell.clone(), then.clone());
        dialog
            .title("This work is not in a file")
            .w(px(440.))
            .child(
                div()
                    .pt_2()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Leaving now loses what you have changed. Save it first to keep it."),
            )
            .footer(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(Button::new("unfiled-lose").danger().label("Leave and lose it").on_click(
                        move |_, window, cx| {
                            window.close_dialog(cx);
                            let _ = lose.update(cx, |shell, cx| {
                                if let Stage::Design(design) = &mut shell.stage {
                                    let now = design.session.read(cx).document().clone();
                                    design.given_up = Some(Box::new(now));
                                }
                                then(shell, window, cx);
                            });
                        },
                    ))
                    .child(Button::new("unfiled-save").primary().label("Save it").on_click(
                        move |_, window, cx| {
                            window.close_dialog(cx);
                            let _ = save.update(cx, |shell, cx| shell.save(&Save, window, cx));
                        },
                    )),
            )
    });
}

/// The export and import windows, with what they ask of the shell.
pub(crate) fn transfers(window: &mut Window, cx: &mut Context<Shell>) -> Entity<Transfer> {
    let transfer = cx.new(|_| Transfer::new());
    cx.subscribe_in(&transfer, window, |this, _, event: &TransferEvent, window, cx| match event {
        TransferEvent::OpenProject(path) => this.open_path(path.clone(), window, cx),
        // They are seen where they are drawn.
        TransferEvent::Services(made) => {
            this.turn_to(Side::Services, window, cx);
            if let Some(running) = this.running() {
                running.update(cx, |running, cx| running.show_added(made, true, cx));
            }
        }
        TransferEvent::Compose(text) => {
            this.open_compose(None, None, window, cx);
            if let Some(view) = this.on_top::<ComposeView>() {
                view.update(cx, |view, cx| view.set_text(text.clone(), window, cx));
            }
        }
    })
    .detach();
    transfer
}

/// Names the window after the project, with a dot while there is unsaved work.
fn title(project: &Entity<Project>, window: &mut Window, cx: &App) {
    let project = project.read(cx);
    let unsaved = !matches!(project.state(), SaveState::Saved | SaveState::Saving);
    let name = &project.session.read(cx).document().project.name;
    window.set_window_title(&format!("{}{name} – NexMap", if unsaved { "● " } else { "" }));
    window.set_window_edited(unsaved);
}

/// Has the racks and the tasks of a design know of each other.
fn join_tasks(racks: &Entity<RackDesigner>, tasks: &Entity<Watcher>, cx: &mut App) {
    racks.update(cx, |designer, cx| designer.follow_tasks(tasks.clone(), cx));
    tasks.update(cx, |tasks, cx| tasks.follow_racks(racks, cx));
}

/// Adds a file to the library, on the person's word that it is a desktop project if
/// `ours`.
fn add(library: &mut Library, path: &Path, ours: bool) -> Result<Id, Error> {
    if ours { library.add_own_file(path) } else { library.add_file(path) }
}

/// Says where a file as it was has been kept.
fn tell_kept(words: SharedString, window: &mut Window, cx: &mut App) {
    notes::tell_until_read(Notification::info(words), window, cx);
}

fn inform(text: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    notes::tell(Notification::info(text), window, cx);
}

/// Says which files are not there. Those out of reach have a word of their own.
fn tell_gone(files: &[PathBuf], window: &mut Window, cx: &mut Context<Shell>) {
    if files.iter().any(|path| sandbox::hides(path)) {
        out_of_reach(window, cx);
    }
    for path in files.iter().filter(|path| !sandbox::hides(path)) {
        warn(Error::FileMissing { path: path.clone() }.to_string(), window, cx);
    }
}

/// Says that a closed-off NexMap may not read a file, with the button that can.
fn out_of_reach(window: &mut Window, cx: &mut Context<Shell>) {
    let shell = cx.weak_entity();
    let words = format!("{} Open a file.", sandbox::HIDDEN);
    let notice = Notification::warning(words).id::<OutOfReach>().autohide(false).action(move |_, _, _| {
        let shell = shell.clone();
        Button::new("reach-file").label("Open a file").on_click(move |_, window, cx| {
            window.remove_notification::<OutOfReach>(cx);
            let _ = shell.update(cx, |shell, cx| shell.open_file(window, cx));
        })
    });
    notes::tell(notice, window, cx);
}

/// Names the notice of a file that is out of reach.
struct OutOfReach;

/// Names the notice of a file that is no project.
struct NoProject;

/// A file that was to be opened, and the project it is a copy of.
struct Copied {
    path: PathBuf,
    original: Id,
    name: String,
    /// The project has work that is not in its file.
    unsaved: bool,
    password: Option<Zeroizing<String>>,
}

/// Asks whether the project or its copy is to be opened.
fn ask_which(copy: Rc<Copied>, window: &mut Window, cx: &mut Context<Shell>) {
    forget_copy(window, cx);
    let shell = cx.weak_entity();
    let file = copy.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    window.open_dialog(cx, move |dialog, _, cx| {
        let (have, own) = ((shell.clone(), copy.clone()), (shell.clone(), copy.clone()));
        dialog
            .title("Which one do you want to open?")
            .w(px(480.))
            .child(
                div()
                    .pt_2()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("This is a copy of {}, which you already have.", copy.name))
                    .when(copy.unsaved, |el| {
                        el.child(div().debug_selector(|| "copy-unsaved".into()).child(format!(
                            "{} has unsaved work. It stays with that project, and is not in this copy.",
                            copy.name
                        )))
                    })
                    .child(format!(
                        "To work on both, open {file} as its own project. It gets the name of its file."
                    )),
            )
            .footer(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap_2()
                    .child(Button::new("copy-own").outline().label("Open this as its own project").on_click(
                        move |_, window, cx| {
                            window.close_dialog(cx);
                            let (shell, copy) = &own;
                            let _ = shell.update(cx, |shell, cx| {
                                let (path, password) = (copy.path.clone(), copy.password.clone());
                                shell.separate(path, copy.original.clone(), password, window, cx);
                            });
                        },
                    ))
                    .child(Button::new("copy-have").primary().label("Open the one I have").on_click(
                        move |_, window, cx| {
                            window.close_dialog(cx);
                            let (shell, copy) = &have;
                            let _ = shell.update(cx, |shell, cx| {
                                shell.open_project(copy.original.clone(), Then::Show, window, cx);
                            });
                        },
                    )),
            )
    });
}

/// Says that a file which joins the library beside another is a copy of a project. The library
/// lists it too, with a button that puts it right, so this goes by itself, and at once when
/// something opens over it.
fn found_copy(error: &Error, window: &mut Window, cx: &mut App) {
    const STAY: Duration = Duration::from_secs(12);
    let said = Notification::warning(error.to_string()).id::<FoundCopy>().autohide(false);
    notes::tell(said, window, cx);
    let gone = window.spawn(cx, async move |cx| {
        cx.background_executor().timer(STAY).await;
        let _ = cx.update(forget_copy);
    });
    gone.detach();
}

/// Names the notice of a copy.
struct FoundCopy;

/// Takes the notice of a copy away.
pub(crate) fn forget_copy(window: &mut Window, cx: &mut App) {
    // A window that is only being made has said nothing yet.
    if window.root::<component::Root>().flatten().is_some() {
        window.remove_notification::<FoundCopy>(cx);
    }
}

/// Names of the notices about work that is not safe. Each goes when it is no longer true, and
/// none of them outlives the design it is about.
struct NotKept;
struct NotSaved;
struct Changed;
struct StillOpen;
/// Where the file is.
struct SavedWhere;

/// What to do with a PDF that was dropped.
struct PlanDropped;

/// Whether a file can be the plan of a floor and is nothing else that NexMap reads.
fn is_plan_only(path: &std::path::Path) -> bool {
    use std::io::Read;
    let mut start = Vec::new();
    let read = std::fs::File::open(path).and_then(|file| file.take(1024).read_to_end(&mut start));
    let is_svg = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"));
    read.is_ok() && (is_svg || nexmap_images::pdf::is_pdf(&start))
}

/// Says that the work could not be kept, or could not be saved to its file.
fn not_safe(reason: SharedString, unkept: bool, window: &mut Window, cx: &mut App) {
    let said = Notification::warning(reason).autohide(false);
    notes::tell(if unkept { said.id::<NotKept>() } else { said.id::<NotSaved>() }, window, cx);
}

fn forget_trouble(window: &mut Window, cx: &mut App) {
    if window.root::<component::Root>().flatten().is_some() {
        window.remove_notification::<NotKept>(cx);
        window.remove_notification::<NotSaved>(cx);
        window.remove_notification::<Changed>(cx);
        window.remove_notification::<StillOpen>(cx);
    }
}

/// Says what went wrong with what the person just did, or with the project they opened. It stays
/// until they close it, or open or make something else. That forgets it as it begins, so that what
/// is said on the way stays.
pub(crate) fn warn(text: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let key = NEXT.fetch_add(1, Ordering::Relaxed);
    notes::tell(Notification::warning(text).id1::<Passing>(key).autohide(false), window, cx);
}

/// Names the notices of [`warn`].
struct Passing;

/// Takes away what is no longer about what the person does.
fn forget_warnings(window: &mut Window, cx: &mut App) {
    if window.root::<component::Root>().flatten().is_some() {
        window.remove_notification::<Passing>(cx);
        window.remove_notification::<OutOfReach>(cx);
    }
}

/// Says something about all of NexMap. It stays until the person closes it, whatever they open.
fn warn_of_all(text: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    notes::tell(Notification::warning(text).autohide(false), window, cx);
}

/// Shown once, after a damaged catalogue has been replaced.
const REBUILT: &str = "The list of your projects was damaged, so it was made again from your files. \
    Every design is here. Folders, tags, tasks and versions from before could not be read, and the \
    damaged list was kept.";

/// Shown once, for a project with a password that was left unsaved in two lists.
fn two_drafts(name: &str) -> String {
    format!(
        "{name} has unsaved work here and in the NexMap you had before. The newer comes back when you \
         open it. The older can be read with the password only, so it is still where it was: open the \
         project in the NexMap from before to get it."
    )
}

/// Shown at each start until the newer version is back.
const NEWER_SETTINGS: &str = "Your settings are from a newer version of NexMap. This version uses \
    what it can read of them. What you change in the settings here lasts until you close NexMap. \
    Update NexMap to change them for good.";

/// After protecting a project: says that an older list from before is still readable,
/// and offers to delete it.
fn old_copies(window: &mut Window, cx: &mut App) {
    let text = "An older project list, kept when it was repaired or updated, is still on this computer, and may hold parts of this \
        project without a password. Deleting it also deletes any versions and unsaved work only it holds.";
    let notice = Notification::warning(text).title("Older copies are not protected").autohide(false).action(
        |_, _, _| {
            Button::new("delete-old-copies").danger().label("Delete the old list").on_click(
                |_, window, cx| {
                    let Some(store) = Store::global(cx) else { return };
                    let deleted = store.update(cx, |store, cx| store.write(cx, |l| l.delete_set_aside()));
                    window
                        .spawn(cx, async move |cx| {
                            let deleted = deleted.await;
                            let _ = cx.update(|window, cx| match deleted {
                                Ok(()) => inform("The old list is deleted.", window, cx),
                                Err(error) => warn(error.to_string(), window, cx),
                            });
                        })
                        .detach();
                },
            )
        },
    );
    notes::tell(notice, window, cx);
}

/// Says the file changed on disk, and offers to keep this version. The other one
/// is kept in the project's history.
///
/// It must not hold the project itself, whose file would then stay locked for as
/// long as the notice is up.
fn conflict(project: &Entity<Project>, reason: SharedString, window: &mut Window, cx: &mut App) {
    let project = project.downgrade();
    let notice =
        Notification::warning(reason).id::<Changed>().title("The file has changed").autohide(false).action(
            move |_, _, _| {
                let project = project.clone();
                Button::new("keep-mine").label("Save mine, keep the other in history").on_click(
                    move |_, _, cx| {
                        let _ = project.update(cx, |project, cx| project.save(OnConflict::Replace, cx));
                    },
                )
            },
        );
    notes::tell(notice, window, cx);
}

/// The last edits could not be stored, so closing would lose them. That is only
/// for the person to decide.
fn close_anyway(shell: WeakEntity<Shell>, error: Error, window: &mut Window, cx: &mut App) {
    let text = format!("Your latest changes could not be kept. {error}");
    let close = move |window: &mut Window, cx: &mut App| {
        let _ = shell.update(cx, |shell, cx| shell.leave(window, cx));
    };
    lose(text, "NexMap is still open", "Close and lose them", close, window, cx);
}

/// The same for leaving the design while NexMap stays open.
fn leave_anyway(
    then: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    let shell = cx.weak_entity();
    let leave = move |window: &mut Window, cx: &mut App| {
        let _ = shell.update(cx, |shell, cx| {
            if let Stage::Design(design) = &mut shell.stage {
                design.given_up = Some(Box::new(design.session.read(cx).document().clone()));
            }
            then(shell, window, cx);
        });
    };
    let text = "Your latest changes could not be kept, so leaving would lose them. NexMap goes on trying.";
    lose(text.into(), "This design is still open", "Leave and lose them", leave, window, cx);
}

/// Of a list that was typed and not added, which is kept nowhere.
fn leave_list(
    then: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
    window: &mut Window,
    cx: &mut Context<Shell>,
) {
    let shell = cx.weak_entity();
    let leave = move |window: &mut Window, cx: &mut App| {
        let _ = shell.update(cx, |shell, cx| {
            if let Stage::Design(design) = &shell.stage {
                forget_unfinished(&design.session, cx);
            }
            then(shell, window, cx);
        });
    };
    let text =
        "You typed a list and did not add it. Type in what there is still has it, and leaving would lose it.";
    lose(text.into(), "A list is not added yet", "Leave and lose it", leave, window, cx);
}

fn lose(
    text: String,
    title: &'static str,
    answer: &'static str,
    go: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let go = Rc::new(go);
    let notice =
        Notification::error(text).id::<StillOpen>().title(title).autohide(false).action(move |_, _, _| {
            let go = go.clone();
            Button::new("close-anyway").danger().label(answer).on_click(move |_, window, cx| go(window, cx))
        });
    notes::tell(notice, window, cx);
}

impl Shell {
    /// The middle of the title bar: which designer this is, and the way to the other.
    fn name_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let bar = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .justify_center()
            .gap_2()
            .text_xs()
            .text_color(muted);
        let alone = self.alone(cx);
        let (services, offered) = self.has_services(cx);
        let (floors, stands) = self.has_floors(cx);
        let design = match &mut self.stage {
            Stage::Design(design) => design,
            Stage::Home { .. } => return bar.child("NexMap"),
            // The opening introduces itself.
            Stage::Starting | Stage::Intro { .. } => return bar,
        };
        let document = design.session.read(cx).document().clone();
        let name = document.project.name.clone();
        let logo = design.logo.badge("title-logo", &document, cx.theme().title_bar, (84., 20.), window, cx);
        let design_showing = design.showing;
        let from = design.came.last().map(|left| left.side);
        let wide = f32::from(window.viewport_size().width);
        let most = (wide - 680.).clamp(90., 260.);
        let bar = bar.children(logo).child(div().min_w_0().max_w(px(most)).truncate().child(name));
        // The title bar would take a press for the start of a drag.
        let hold = |_: &MouseDownEvent, window: &mut Window, cx: &mut App| {
            window.prevent_default();
            cx.stop_propagation();
        };
        let glyph = |side: Side| match side {
            Side::Diagram => Icon::Topology,
            Side::Racks => Icon::Rack,
            Side::Services => Icon::Isometric,
            Side::Floors => Icon::Location,
        };
        let quiet =
            |id: &'static str, words: String, says: &'static str, other: Side, cx: &mut Context<Self>| {
                div()
                    .id(id)
                    .debug_selector(move || id.into())
                    .role(Role::Button)
                    .aria_label(words.clone())
                    .tab_index(0)
                    .occlude()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .h(px(22.))
                    .px_2()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(cx.theme().title_bar_border)
                    .cursor_pointer()
                    .hover(|el| el.bg(cx.theme().muted).text_color(cx.theme().foreground))
                    .focus_visible(|el| el.border_color(cx.theme().ring))
                    .relative()
                    .when(other == Side::Services, |el| el.child(crate::tour::mark("to-lifelines")))
                    .child(icon(Icon::Plus).size(px(11.)))
                    .child(words)
                    .tooltip(move |window, cx| component::tooltip::Tooltip::new(says).build(window, cx))
                    .on_mouse_down(MouseButton::Left, hold)
                    .on_click(cx.listener(move |this, _, window, cx| this.add_side(other, window, cx)))
            };
        // Where a link was followed, one may go back to where that was.
        let bar = bar.children(from.map(|side| {
            let wide = f32::from(window.viewport_size().width) >= 1080.;
            let words = format!("Back to {}", crate::between::called(side));
            let says = format!(
                "{words} ({})",
                if cfg!(target_os = "macos") { "Cmd Shift B" } else { "Ctrl Shift B" }
            );
            div()
                .id("go-back")
                .debug_selector(|| "go-back".into())
                .role(Role::Button)
                .aria_label(words.clone())
                .tab_index(0)
                .occlude()
                .flex()
                .flex_none()
                .items_center()
                .gap_1()
                .h(px(22.))
                .px_2()
                .rounded(px(4.))
                .border_1()
                .border_color(cx.theme().title_bar_border)
                .cursor_pointer()
                .hover(|el| el.bg(cx.theme().muted).text_color(cx.theme().foreground))
                .focus_visible(|el| el.border_color(cx.theme().ring))
                .child(icon(Icon::ArrowLeft).size(px(12.)))
                .when(wide, |el| el.child(words))
                .tooltip(crate::home::pieces::tip(says))
                .on_mouse_down(MouseButton::Left, hold)
                .on_click(cx.listener(|this, _, window, cx| this.go_back(window, cx)))
        }));
        const STANDS: &str = "Draw the floors, and see where everything stands";
        const RUNS: &str = "Say what runs on these machines, and see what stops when one fails";
        // What the design has one of, and what it could have besides.
        let more = alone.map(|side| match side {
            Side::Racks => (
                Side::Diagram,
                "Add a network diagram",
                "Draw how this gear is connected, in the same project",
            ),
            _ => (Side::Racks, "Add racks", "Design the racks of this network, in the same project"),
        });
        if let (Some(side), false) = (alone, services || floors) {
            let bar = bar.child(
                div()
                    .id("designer-name")
                    .debug_selector(|| "designer-name".into())
                    .role(Role::Label)
                    .aria_label(side.label())
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1p5()
                    .text_color(cx.theme().foreground)
                    .font_weight(FontWeight::MEDIUM)
                    .child(icon(glyph(side)).size(px(13.)))
                    .child(side.label()),
            );
            let bar = match more {
                Some((other, words, says)) => bar.child(quiet("add-side", words.into(), says, other, cx)),
                None => bar,
            };
            let runs = offered
                .then(|| quiet("add-services", crate::running::name().into(), RUNS, Side::Services, cx));
            let stands =
                stands.then(|| quiet("add-floors", crate::ground::name().into(), STANDS, Side::Floors, cx));
            return bar.children(runs).children(stands);
        }
        let mut sides: Vec<(Side, &'static str, &'static str)> = match alone {
            Some(Side::Racks) => vec![(Side::Racks, "Racks", "side-racks")],
            Some(_) => vec![(Side::Diagram, "Diagram", "side-diagram")],
            None => vec![(Side::Diagram, "Diagram", "side-diagram"), (Side::Racks, "Racks", "side-racks")],
        };
        if offered {
            sides.push((Side::Services, crate::running::name(), "side-services"));
        }
        if stands {
            sides.push((Side::Floors, crate::ground::name(), "side-floors"));
        }
        let showing = design_showing;
        // In a very small window only the one that is showing has its name beside its sign. Before
        // that the name of the project gets shorter.
        let tight = sides.len() > 3 && f32::from(window.viewport_size().width) < 760.;
        // There is no room for a fourth thing in a small window. The menus have it too.
        let more = more.filter(|_| f32::from(window.viewport_size().width) >= 1000.);
        let more = more.map(|(other, words, says)| quiet("add-side", words.into(), says, other, cx));
        bar.child(
            div()
                .id("sides")
                .role(Role::RadioGroup)
                .aria_label("Designer")
                .occlude()
                .flex()
                .flex_none()
                .p(px(2.))
                .gap(px(2.))
                .rounded(px(5.))
                .bg(cx.theme().muted)
                .on_mouse_down(MouseButton::Left, hold)
                .children(sides.into_iter().map(|(side, words, id)| {
                    let on = showing == side;
                    let theme = cx.theme();
                    div()
                        .id(id)
                        .debug_selector(move || id.into())
                        .role(Role::RadioButton)
                        .aria_label(side.label())
                        .aria_selected(on)
                        .tab_index(0)
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .h(px(21.))
                        .px_2p5()
                        .rounded(px(3.))
                        .border_1()
                        .border_color(transparent_black())
                        .font_weight(FontWeight::MEDIUM)
                        .cursor_pointer()
                        .when(on, |el| {
                            el.bg(theme.background).border_color(theme.border).text_color(theme.foreground)
                        })
                        .hover(|el| el.text_color(theme.foreground))
                        .focus_visible(|el| el.border_color(theme.ring))
                        .relative()
                        .when(side == Side::Services, |el| el.child(crate::tour::mark("to-lifelines")))
                        .when(side == Side::Floors, |el| el.child(crate::tour::mark("to-floors")))
                        .child(icon(glyph(side)).size(px(13.)))
                        .map(|el| {
                            if on || !tight {
                                el.child(words)
                            } else {
                                el.tooltip(crate::home::pieces::tip(words))
                            }
                        })
                        .on_click(cx.listener(move |this, _, window, cx| this.turn_to(side, window, cx)))
                })),
        )
        .children(more)
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.show_menus(cx);
        let files = self.transfer.read(cx).has_news();
        notes::begin(files, window, cx);
        let tour = self.render_tour(window, cx);
        let presenting = self.presentation().is_some();
        let screen = match &self.stage {
            _ if presenting => div().size_full().children(self.presentation()).into_any_element(),
            Stage::Starting => div().into_any_element(),
            Stage::Intro { view, .. } => view.clone().into_any_element(),
            Stage::Home { view, .. } => view.clone().into_any_element(),
            Stage::Design(design) => match (design.showing, &design.racks, &design.running) {
                (Side::Racks, Some(racks), _) => racks.clone().into_any_element(),
                (Side::Services, _, Some(running)) => running.clone().into_any_element(),
                _ => match (&design.floors, design.showing) {
                    (Some(floors), Side::Floors) => floors.clone().into_any_element(),
                    _ => design.diagram.clone().into_any_element(),
                },
            },
        };
        // Only at the library, where it interrupts nothing.
        // It waits behind a window, whose buttons it would lie on.
        let clear = matches!(&self.stage, Stage::Home { view, .. } if !view.read(cx).has_window());
        let notice = clear.then(|| self.render_notice(cx)).flatten();
        let root = div().key_context("Shell").relative().size_full().flex().flex_col();
        self.listen(root, cx)
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .capture_action(|_: &gpui_kit::component::input::Paste, window, cx| {
                crate::clipboard::into_field(window, cx);
            })
            .on_action(cx.listener(Self::save))
            .on_action(cx.listener(Self::type_in))
            .on_action(cx.listener(Self::what_helps))
            .on_action(cx.listener(|this, _: &GoHome, window, cx| {
                if !this.is_behind(window, cx) {
                    this.go_home(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &crate::keys::GoBack, window, cx| this.go_back(window, cx)))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, window, cx| this.go_back(window, cx)),
            )
            .on_action(cx.listener(|this, _: &crate::keys::ShowOnFloor, window, cx| {
                this.show_on_floor(None, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowHistory, window, cx| this.show_history(window, cx)))
            .on_action(cx.listener(|this, _: &CompareFile, window, cx| {
                if !this.is_busy(window, cx) {
                    this.choose_to_compare(window, cx);
                }
            }))
            // The diagram hears these two first; from the racks they come here.
            .on_action(cx.listener(|this, _: &editor::Export, window, cx| {
                if !this.is_busy(window, cx) {
                    this.export(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &editor::Import, window, cx| {
                if !this.is_busy(window, cx) {
                    this.transfer.update(cx, |transfer, cx| transfer.import(None, window, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &SetPassword, window, cx| {
                this.transfer.update(cx, |transfer, cx| transfer.password(window, cx));
            }))
            .on_action(cx.listener(|this, _: &SafeCopy, window, cx| {
                let start = Start { kind: Some(transfer::Kind::SafeCopy), ..Start::default() };
                this.transfer.update(cx, |transfer, cx| transfer.export(start, window, cx));
            }))
            // After a key nothing counts as pointed at until the pointer moves, and a file that is
            // brought from another window moves none. The drop would go nowhere.
            .on_drag_move(|e: &DragMoveEvent<ExternalPaths>, window, cx| {
                if window.last_input_was_keyboard() {
                    let moved = e.event.clone();
                    window.defer(cx, |window, cx| {
                        window.dispatch_event(PlatformInput::MouseMove(moved), cx);
                    });
                }
            })
            .on_drop(
                cx.listener(|this, paths: &ExternalPaths, window, cx| {
                    this.dropped(paths.paths(), window, cx)
                }),
            )
            .when(!presenting, |el| {
                el.child(
                    TitleBar::new()
                        .on_close_window(cx.listener(|this, _, window, cx| this.close(window, cx)))
                        .child(self.name_bar(window, cx))
                        .children(self.render_chip(cx)),
                )
            })
            .child(div().flex_1().min_h_0().child(screen))
            .child(watch::hands())
            .children(notice)
            .children(self.front.over())
            .children(tour)
            .child(self.transfer.clone())
            .child(crate::motion::clears())
    }
}

/// A first drawing to suit what the person said they look after.
pub fn starter(place: Place) -> Document {
    let key = match place {
        Place::Home => "home",
        Place::Shop => "shop",
        Place::Office => "small-office",
        Place::Campus => "campus",
        Place::DataCentre => "leaf-spine",
        Place::Learning => "home",
    };
    let mut document = templates::build(key).unwrap_or_else(|| Document::new("My first network"));
    nexmap_ground::ready::add_floor(key, &mut document);
    document
}

/// Pictures of the dialogs the shell owns.
#[cfg(feature = "frames")]
pub fn shots() -> Vec<crate::frames::Shot> {
    use crate::frames::Shot;
    let over = |open: fn(&mut Window, &mut Context<Shell>)| {
        move |window: &mut Window, cx: &mut App| -> AnyView {
            let shell = cx.new(|cx| Shell::over(starter(Place::Office), window, cx));
            // Dialogs belong to the window's root, which exists from the next turn.
            let later = shell.clone();
            window.defer(cx, move |window, cx| later.update(cx, |_, cx| open(window, cx)));
            shell.into()
        }
    };
    let mut shots = Vec::new();
    shots.extend(Shot::both(
        "shell-password",
        1440.,
        900.,
        over(|window, cx| ask_password(true, |_, _, _, _| {}, window, cx)),
    ));
    shots.extend(Shot::both(
        "shell-unfiled",
        1440.,
        900.,
        over(|window, cx| unfiled(|_, _, _| {}, window, cx)),
    ));
    shots.extend(Shot::both(
        "shell-origin",
        1440.,
        900.,
        over(|window, cx| origin::ask(Path::new("Harbour office.nexmap"), |_, _, _| {}, window, cx)),
    ));
    shots.extend(Shot::both(
        "shell-origin-small",
        880.,
        600.,
        over(|window, cx| origin::ask(Path::new("Harbour office.nexmap"), |_, _, _| {}, window, cx)),
    ));
    for (name, width, height) in [("shell-copy", 1440., 900.), ("shell-copy-small", 880., 600.)] {
        shots.extend(Shot::both(
            name,
            width,
            height,
            over(|window, cx| {
                let copy = Copied {
                    path: "Harbour office (from Sam).nexmap".into(),
                    original: Id::new(),
                    name: "Harbour office".into(),
                    unsaved: true,
                    password: None,
                };
                ask_which(Rc::new(copy), window, cx);
            }),
        ));
    }
    shots.extend(Shot::both(
        "shell-refused",
        880.,
        600.,
        over(|window, cx| {
            let path = PathBuf::from("Harbour office.nexmap");
            warn(Error::FromWeb { path }.to_string(), window, cx);
        }),
    ));
    shots.extend(crate::history::shots());
    shots
}
