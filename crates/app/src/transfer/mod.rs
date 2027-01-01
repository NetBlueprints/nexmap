//! Taking a design out of NexMap and bringing things in: the export and import
//! windows, the project's password, and the jobs that outlive them.

pub(crate) mod addresses;
mod along;
pub(crate) mod bits;
mod export;
mod formats;
mod import;
mod kinds;
mod known;
#[cfg(test)]
mod names_off;
mod options;
mod password;
mod review;
mod rooms;
#[cfg(test)]
mod round_trip;
pub(crate) mod save;
#[cfg(feature = "frames")]
mod shots;
#[cfg(test)]
mod truth;
mod view;

#[cfg(test)]
pub(crate) use formats::{GROUPS as EXPORTS, Kind as ExportKind};

use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use gpui_kit::{
    component::{ActiveTheme as _, Sizable as _, WindowExt as _, button::Button},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_export::{Export, progress::Progress};
use nexmap_model::{Document, Id};

pub use export::{ExportEvent, ExportWindow, Job, Outcome, Start};
pub use formats::{Choices, Drawn, Kind, Picture, RackPicture, Reach, StockPick, View};
pub(crate) use formats::{Shown, preview};
pub use import::{ImportEvent, ImportWindow};
pub use password::{PasswordEvent, PasswordWindow};
use review::Trouble;
pub use review::{Controls, Input, Review};
pub(crate) use save::no_dialog;
pub(crate) use save::{guard, read as read_bytes, whole_place_of, with_ending, write as write_file};
#[cfg(feature = "frames")]
pub use shots::shots;

/// Makes the file that somebody has chosen.
pub fn make_as(design: &Document, choices: &Choices) -> Result<Export, String> {
    formats::make(design, choices)
}

/// Makes one kind of file with the usual choices.
pub fn make(design: &Document, kind: Kind) -> Result<Export, String> {
    formats::make(design, &formats::Choices { kind, ..Default::default() })
}

use crate::{
    assets::icon,
    audio::{self, Sound},
    editor::{Event, Session},
    keys,
    motion::{self, Beat, MotionExt as _},
    notes::{self, Whose},
    project::Project,
    rack::Schedule,
    store::Store,
    theme::Signal,
    ui::Tone,
};

actions!(transfer, [Close, Go, PasteHere, SetPassword, SafeCopy]);

/// Sets up the shortcuts of these windows. Call once, at start-up.
pub fn init(cx: &mut App) {
    keys::bind(cx, "Transfer", [("escape", Box::new(Close)), ("secondary-enter", Box::new(Go))]);
    keys::bind(cx, "TransferImport && !Input", [("secondary-v", Box::new(PasteHere))]);
    keys::bind(cx, "TransferPassword > Input", [("enter", Box::new(Go))]);
}

/// How long word of something finished stays up.
const STAY: Duration = Duration::from_secs(12);
/// Where files went last time.
const FOLDER: &str = "export-folder";
const MOST_CARDS: usize = 3;

/// What this asks of the shell.
pub enum TransferEvent {
    OpenProject(PathBuf),
    /// Services came in with a table.
    Services(Vec<Id>),
    /// A Docker Compose file came where lists and drawings do.
    Compose(String),
}

enum Open {
    Export(Entity<ExportWindow>),
    Import(Entity<ImportWindow>),
    Password(Entity<PasswordWindow>),
}

enum Card {
    /// A file still being made after its window closed.
    Working {
        what: SharedString,
        progress: Arc<Progress>,
    },
    /// It is made, and waits to be told where to go.
    Ready(Arc<Export>),
    Saved {
        path: PathBuf,
        /// What there is to know about the file. The window that said it has closed.
        notes: Vec<String>,
    },
    Failed {
        title: SharedString,
        why: SharedString,
        again: Option<Arc<Export>>,
    },
    Said {
        title: SharedString,
        detail: SharedString,
        /// The design as this left it. Undo is offered only while that is how it is.
        undo: Option<Box<Document>>,
        /// The design from before it is among the project's versions.
        kept: bool,
    },
}

struct Place {
    session: Entity<Session>,
    project: Option<Entity<Project>>,
}

/// Holds the open window, if there is one, and the cards of jobs under way.
pub struct Transfer {
    place: Option<Place>,
    open: Option<Open>,
    _heard: Option<Subscription>,
    /// What had the keyboard before a window opened.
    before: Option<FocusHandle>,
    cards: Vec<(usize, Card)>,
    next: usize,
    /// Whether the design is still as the import on its card left it.
    whole: bool,
    /// Files to import once the one being looked at is done with.
    queue: VecDeque<Input>,
    _edits: Option<Subscription>,
    _asked: Option<Subscription>,
}

impl EventEmitter<TransferEvent> for Transfer {}

impl Transfer {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self {
            place: None,
            open: None,
            _heard: None,
            before: None,
            cards: Vec::new(),
            next: 0,
            whole: false,
            queue: VecDeque::new(),
            _edits: None,
            _asked: None,
        }
    }

    /// Works on another design from here on. Files being made carry on.
    pub fn attach(
        &mut self,
        session: Entity<Session>,
        project: Option<Entity<Project>>,
        cx: &mut Context<Self>,
    ) {
        self.open = None;
        self.before = None;
        self.queue.clear();
        // Undo would act on a design that is no longer shown, and what was said of a file is about
        // that design as well.
        self.cards.retain(|(_, card)| !matches!(card, Card::Said { undo: Some(_), .. } | Card::Saved { .. }));
        // Whether a card can still offer it depends on what is done to the design.
        self._edits = Some(cx.subscribe(&session, |this, _, event: &Event, cx| {
            if matches!(event, Event::Edited) && !this.cards.is_empty() {
                this.drop_undone(cx);
                cx.notify();
            }
        }));
        // What was done is no news to somebody who asks the next thing, and would lie on the answer.
        self._asked = Some(cx.observe_global::<notes::Asked>(|this, cx| {
            this.cards.retain(|(_, card)| !matches!(card, Card::Said { .. } | Card::Saved { .. }));
            cx.notify();
        }));
        self.place = Some(Place { session, project });
        cx.notify();
    }

    /// The design being worked on has a file now.
    pub fn join(&mut self, project: Entity<Project>, cx: &mut Context<Self>) {
        if let Some(place) = &mut self.place {
            place.project = Some(project);
            cx.notify();
        }
    }

    /// The design has closed.
    pub fn detach(&mut self, cx: &mut Context<Self>) {
        self.open = None;
        self.before = None;
        self.queue.clear();
        self.cards.retain(|(_, card)| !matches!(card, Card::Said { undo: Some(_), .. }));
        (self.place, self._edits, self._asked) = (None, None, None);
        cx.notify();
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Where the keyboard belongs while one of the windows is open.
    pub fn front(&self, cx: &App) -> Option<FocusHandle> {
        self.open.as_ref().map(|open| match open {
            Open::Export(view) => view.focus_handle(cx),
            Open::Import(view) => view.focus_handle(cx),
            Open::Password(view) => view.focus_handle(cx),
        })
    }

    pub fn export_window(&self) -> Option<&Entity<ExportWindow>> {
        match &self.open {
            Some(Open::Export(view)) => Some(view),
            _ => None,
        }
    }

    pub fn import_window(&self) -> Option<&Entity<ImportWindow>> {
        match &self.open {
            Some(Open::Import(view)) => Some(view),
            _ => None,
        }
    }

    pub fn password_window(&self) -> Option<&Entity<PasswordWindow>> {
        match &self.open {
            Some(Open::Password(view)) => Some(view),
            _ => None,
        }
    }

    /// What was typed into the export window counts, also when it closes before anybody pressed
    /// Enter. Call it before the design is saved or left.
    pub(crate) fn keep_typed(&mut self, cx: &mut Context<Self>) {
        self.take_over(true, cx);
    }

    /// The same. A window that `stays` draws it, too.
    fn take_over(&mut self, stays: bool, cx: &mut Context<Self>) {
        let Some(view) = self.export_window().cloned() else { return };
        let typed = view.update(cx, |view, cx| {
            let typed = view.take_typed(cx)?;
            if stays {
                view.write(&typed, cx);
            }
            Some(typed)
        });
        if let Some((id, words)) = typed {
            self.write_help(&id, &words, cx);
        }
    }

    fn write_help(&self, id: &Id, words: &str, cx: &mut Context<Self>) {
        let Some(place) = &self.place else { return };
        place.session.update(cx, |s, cx| {
            s.edit("Write what to do", cx, |d| nexmap_export::onesheet::write_help(d, id, words))
        });
    }

    fn show(&mut self, open: Open, heard: Subscription, window: &mut Window, cx: &mut Context<Self>) {
        self.take_over(false, cx);
        if self.open.is_none() {
            self.before = window.focused(cx);
        }
        let focus = match &open {
            Open::Export(view) => view.focus_handle(cx),
            Open::Import(view) => view.focus_handle(cx),
            Open::Password(view) => view.focus_handle(cx),
        };
        focus.focus(window, cx);
        self.open = Some(open);
        self._heard = Some(heard);
        audio::play(Sound::Open, cx);
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.take_over(false, cx);
        if self.open.take().is_some() {
            if let Some(before) = self.before.take() {
                before.focus(window, cx);
            }
            audio::play(Sound::Close, cx);
            cx.notify();
        }
    }

    /// Opens the export window. What is selected becomes one of its choices.
    pub fn export(&mut self, mut start: Start, window: &mut Window, cx: &mut Context<Self>) {
        let Some(place) = &self.place else { return };
        let session = place.session.clone();
        // A field being typed in belongs to the design as well.
        session.update(cx, |session, cx| session.finish_typing(cx));
        let project = place.project.as_ref().map(|p| p.read(cx).id().clone());
        // The news of the last file would lie over the window.
        self.cards.retain(|(_, card)| !matches!(card, Card::Saved { .. }));
        let session = session.read(cx);
        if start.selection.is_empty() {
            start.selection.clone_from(session.selection());
        }
        start.there = session.there.clone();
        let design = session.document().clone();
        let view = cx.new(|cx| ExportWindow::new(design, project, start, cx));
        let heard =
            cx.subscribe_in(&view, window, |this, view, event: &ExportEvent, window, cx| match event {
                ExportEvent::Save { file, stay } => this.save(file.clone(), *stay, window, cx),
                ExportEvent::Copied(name) => {
                    this.say(
                        Card::Said {
                            title: "Copied".into(),
                            detail: format!("The config of {name} is on the clipboard.").into(),
                            undo: None,
                            kept: false,
                        },
                        cx,
                    );
                }
                ExportEvent::Password => this.password(window, cx),
                ExportEvent::WriteHelp(id, words) => {
                    this.write_help(id, words, cx);
                    audio::play(Sound::Success, cx);
                }
                ExportEvent::TakeOutExamples => {
                    let Some(place) = &this.place else { return };
                    place.session.update(cx, |s, cx| {
                        s.edit(
                            "Take the example's addresses out",
                            cx,
                            nexmap_plan::templates::take_out_examples,
                        )
                    });
                    audio::play(Sound::Success, cx);
                }
                ExportEvent::Close => {
                    let job = view.update(cx, |view, _| view.leave());
                    this.close(window, cx);
                    if let Some((what, job)) = job {
                        this.watch(what, job, cx);
                    }
                }
            });
        self.show(Open::Export(view), heard, window, cx);
    }

    /// Imports several files, one after another.
    pub fn import_all(&mut self, files: Vec<Input>, window: &mut Window, cx: &mut Context<Self>) {
        let mut files = files.into_iter();
        if self.import_window().is_some() {
            self.queue.extend(files);
            return self.count_later(cx);
        }
        let Some(first) = files.next() else { return };
        self.queue.extend(files);
        self.import(Some(first), window, cx);
    }

    /// Tells the window how many files come after the one it shows.
    fn count_later(&mut self, cx: &mut Context<Self>) {
        let later = self.queue.len();
        if let Some(view) = self.import_window().cloned() {
            view.update(cx, |view, cx| view.set_later(later, cx));
        }
    }

    /// Goes on to the next file, if there is one.
    fn import_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(next) = self.queue.pop_front() {
            self.import(Some(next), window, cx);
        }
    }

    /// Opens the import window, empty or already reading.
    pub fn import(&mut self, input: Option<Input>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.import_view(window, cx) else { return };
        if let Some(input) = input {
            view.update(cx, |view, cx| view.take(input, window, cx));
        }
    }

    fn import_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<ImportWindow>> {
        let session = self.place.as_ref()?.session.clone();
        session.update(cx, |session, cx| session.finish_typing(cx));
        let view = cx.new(|cx| ImportWindow::new(session, cx));
        let heard =
            cx.subscribe_in(&view, window, |this, view, event: &ImportEvent, window, cx| match event {
                ImportEvent::Close => {
                    this.queue.clear();
                    this.close(window, cx);
                }
                ImportEvent::Skip => {
                    this.close(window, cx);
                    this.import_next(window, cx);
                }
                ImportEvent::More(paths) => {
                    this.queue.extend(paths.iter().cloned().map(Input::File));
                    this.count_later(cx);
                }
                ImportEvent::Imported { shown, services, words } => {
                    this.close(window, cx);
                    let Some(place) = &this.place else { return };
                    if !shown.is_empty() {
                        let shown = shown.clone();
                        place.session.update(cx, |session, cx| session.reveal(shown, cx));
                    }
                    let kept = place.project.is_some() && !view.read(cx).into_blank();
                    let now = place.session.read(cx).document().clone();
                    audio::play(Sound::Success, cx);
                    let detail = words.replace("Adds", "Added").replace("Makes", "Made");
                    this.whole = true;
                    this.say(
                        Card::Said {
                            title: "Imported".into(),
                            detail: detail.into(),
                            undo: Some(Box::new(now)),
                            kept,
                        },
                        cx,
                    );
                    if !services.is_empty() {
                        cx.emit(TransferEvent::Services(services.clone()));
                    }
                    this.import_next(window, cx);
                }
                ImportEvent::OpenProject(path) => {
                    this.queue.clear();
                    this.close(window, cx);
                    cx.emit(TransferEvent::OpenProject(path.clone()));
                }
                ImportEvent::Compose(text) => {
                    this.close(window, cx);
                    cx.emit(TransferEvent::Compose(text.clone()));
                }
            });
        self.show(Open::Import(view.clone()), heard, window, cx);
        self.count_later(cx);
        Some(view)
    }

    /// Something other than a design was pasted on the canvas. If it can be
    /// imported, shows what it would add; if not, says so and changes nothing.
    pub fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(place), Some(input)) = (&self.place, import::copied(cx)) else { return };
        if self.is_open() {
            return;
        }
        // A long read is better watched than waited for.
        if !matches!(&input, Input::Text(text) if text.len() < import::LONG) {
            return self.import(Some(input), window, cx);
        }
        let session = place.session.clone();
        let (design, selected) = {
            let session = session.read(cx);
            let mut devices =
                session.selection().iter().filter(|id| session.document().devices.contains(id.as_str()));
            let only = devices.next().cloned().filter(|_| devices.next().is_none());
            (session.document().clone(), only)
        };
        let read =
            cx.background_spawn(async move { save::guard(|| Ok(review::look(input, &design, selected))) });
        cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            let _ = this.update_in(cx, |this, window, cx| match read {
                // The design may have closed, or something else opened, in the meantime.
                Ok(Ok(read)) if !this.is_open() => {
                    if let Some(view) = this.import_view(window, cx) {
                        view.update(cx, |view, cx| view.receive(Ok(read), window, cx));
                    }
                }
                Ok(Ok(_)) => {}
                Ok(Err(Trouble { compose: Some(text), .. })) if !this.is_open() => {
                    cx.emit(TransferEvent::Compose(text));
                }
                Ok(Err(_)) | Err(_) => session.update(cx, |session, cx| {
                    session.remark(
                        "That text is not a table or command output, so there is nothing to add.",
                        cx,
                    );
                }),
            });
        })
        .detach();
    }

    /// Opens the project's password. A design without a file cannot have one.
    pub fn password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.place.as_ref().and_then(|p| p.project.clone()) else {
            self.say(
                Card::Failed {
                    title: "Not in a file yet".into(),
                    why: "This design has no file to protect.".into(),
                    again: None,
                },
                cx,
            );
            return;
        };
        let view = cx.new(|cx| PasswordWindow::new(project, window, cx));
        let heard =
            cx.subscribe_in(&view, window, |this, _, event: &PasswordEvent, window, cx| match event {
                PasswordEvent::Close => this.close(window, cx),
                PasswordEvent::Done(words) => {
                    this.close(window, cx);
                    audio::play(Sound::Save, cx);
                    this.say(
                        Card::Said {
                            title: "Saved".into(),
                            detail: (*words).into(),
                            undo: None,
                            kept: false,
                        },
                        cx,
                    );
                }
            });
        self.show(Open::Password(view), heard, window, cx);
    }

    /// Carries on with a file after its window has closed.
    fn watch(&mut self, what: SharedString, job: Job, cx: &mut Context<Self>) {
        let id = self.say(Card::Working { what: what.clone(), progress: job.progress.clone() }, cx);
        cx.spawn(async move |this, cx| {
            // Shows how far along it is, for as long as the card is there.
            loop {
                cx.background_executor().timer(export::GLANCE).await;
                let going = this.update(cx, |this, cx| {
                    cx.notify();
                    this.cards.iter().any(|(n, card)| *n == id && matches!(card, Card::Working { .. }))
                });
                if !going.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let made = job.made.await;
            let _ = this.update(cx, |this, cx| {
                // Without its card, the job was called off.
                let Some((_, card)) = this.cards.iter_mut().find(|(n, _)| *n == id) else { return };
                *card = match made {
                    Ok(file) => Card::Ready(file),
                    Err(why) => {
                        Card::Failed { title: format!("{what} could not be made").into(), why, again: None }
                    }
                };
                audio::play(Sound::Success, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Asks where a file should go, and writes it there.
    fn save(&mut self, file: Arc<Export>, stay: bool, window: &mut Window, cx: &mut Context<Self>) {
        let last = Store::global(cx).map(|store| store.read(cx).read(cx, |l| l.setting(FOLDER)));
        cx.spawn_in(window, async move |this, cx| {
            let last = match last {
                Some(last) => last.await.ok().flatten(),
                None => None,
            };
            let folder = last
                .and_then(|v| v.as_str().map(PathBuf::from))
                .filter(|p| p.is_dir())
                .unwrap_or_else(first_folder);
            let Ok(asked) = cx.update(|_, cx| cx.prompt_for_new_path(&folder, Some(&file.file_name))) else {
                return;
            };
            let path = match asked.await {
                Ok(Ok(Some(path))) => path,
                // Called off. The window is still there to try again from, or the card, which
                // says no more why it did not work the last time.
                Ok(Ok(None)) | Err(_) => {
                    let _ = this.update(cx, |this, cx| {
                        for (_, card) in &mut this.cards {
                            if matches!(card, Card::Failed { again: Some(f), .. } if is_same(f, &file)) {
                                *card = Card::Ready(file.clone());
                            }
                        }
                        cx.notify();
                    });
                    return;
                }
                Ok(Err(error)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.failed(save::no_dialog(&error), file, cx);
                    });
                    return;
                }
            };
            let (written, target) = {
                let file = file.clone();
                cx.background_spawn(async move {
                    let (path, renamed) = save::with_ending(path, &file.file_name);
                    // The system asked about the name it returned, and about no other.
                    let replace = !renamed && path.exists();
                    (save::write(&path, &file.bytes, replace), path)
                })
                .await
            };
            let _ = this.update_in(cx, |this, window, cx| match written {
                Ok(()) => {
                    if let (Some(store), Some(folder)) =
                        (Store::global(cx), target.parent().and_then(Path::to_str))
                    {
                        let folder = serde_json::Value::from(folder);
                        store
                            .update(cx, |store, cx| store.write(cx, move |l| l.set_setting(FOLDER, &folder)))
                            .detach();
                    }
                    if !stay && this.export_window().is_some() {
                        this.close(window, cx);
                    }
                    this.cards.retain(|(_, card)| {
                        !matches!(card, Card::Ready(f) | Card::Failed { again: Some(f), .. } if is_same(f, &file))
                    });
                    audio::play(Sound::Save, cx);
                    this.say(Card::Saved { path: target, notes: file.notes.clone() }, cx);
                }
                Err(why) => this.failed(why, file, cx),
            });
        })
        .detach();
    }

    fn failed(&mut self, why: String, file: Arc<Export>, cx: &mut Context<Self>) {
        audio::play(Sound::Error, cx);
        self.cards.retain(|(_, c)| !matches!(c, Card::Failed { .. }));
        self.say(
            Card::Failed {
                title: format!("{} was not saved", file.file_name).into(),
                why: why.into(),
                again: Some(file),
            },
            cx,
        );
    }

    fn say(&mut self, card: Card, cx: &mut Context<Self>) -> usize
    where
        Self: Sized,
    {
        self.next += 1;
        let id = self.next;
        let passing = matches!(card, Card::Saved { .. } | Card::Said { .. });
        // Nobody reads against the clock what there is to know about a file.
        let stays = matches!(&card, Card::Saved { notes, .. } if !notes.is_empty());
        if passing {
            // One piece of news at a time. Work under way keeps its place.
            self.cards.retain(|(_, c)| !matches!(c, Card::Saved { .. } | Card::Said { .. }));
        }
        if passing && !stays {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(STAY).await;
                let _ = this.update(cx, |this, cx| this.dismiss(id, cx));
            })
            .detach();
        }
        self.cards.push((id, card));
        cx.notify();
        id
    }

    fn dismiss(&mut self, id: usize, cx: &mut Context<Self>) {
        self.cards.retain(|(n, _)| *n != id);
        cx.notify();
    }

    /// The cards on screen. A file that waits to be saved gives way to the window that exports,
    /// and is there again when that closes, unless it was saved from there.
    fn shown(&self) -> Vec<&(usize, Card)> {
        let exports = self.export_window().is_some();
        self.cards.iter().filter(|(_, card)| !(exports && matches!(card, Card::Ready(_)))).collect()
    }

    pub(crate) fn has_news(&self) -> bool {
        !self.shown().is_empty()
    }

    /// Shows one card of each kind in turn, with as much on it as there may be, for tests.
    #[doc(hidden)]
    pub fn say_one(&mut self, kind: usize, cx: &mut Context<Self>) -> bool {
        let long = "The disk may be full, or NexMap may not write there. ".repeat(9);
        let file = || {
            let notes = vec!["2 link labels were left out for lack of room.".to_owned(); 4];
            Arc::new(Export {
                file_name: "Home network.pdf".into(),
                media_type: "application/pdf",
                bytes: vec![0; 9],
                notes,
            })
        };
        let card = match kind {
            0 => Card::Working { what: "Handoff package".into(), progress: Arc::default() },
            1 => Card::Ready(file()),
            2 => Card::Saved { path: PathBuf::from("/files/Home network.pdf"), notes: file().notes.clone() },
            3 => Card::Failed {
                title: "Home network.pdf was not saved".into(),
                why: long.into(),
                again: Some(file()),
            },
            4 => Card::Said { title: "Imported".into(), detail: long.into(), undo: None, kept: true },
            _ => return false,
        };
        self.cards.clear();
        self.say(card, cx);
        true
    }

    /// What the cards say, for tests.
    pub fn news(&self) -> Vec<String> {
        self.shown()
            .into_iter()
            .map(|(_, card)| match card {
                Card::Working { what, .. } => format!("Making {what}"),
                Card::Ready(file) => format!("Ready {}", file.file_name),
                Card::Saved { path, notes } => format!("Saved {} {}", path.display(), notes.join(" ")),
                Card::Failed { title, why, .. } => format!("{title}. {why}"),
                Card::Said { title, detail, .. } => format!("{title}. {detail}"),
            })
            .collect()
    }

    /// Whether undoing would take back what left the design like this, and nothing else.
    fn can_undo(&self, left: &Document, cx: &App) -> bool {
        self.place.as_ref().is_some_and(|place| {
            let editor = place.session.read(cx).editor();
            editor.document() == left && editor.undo_label() == Some("Import")
        })
    }

    /// An import that has been taken back, from wherever, has nothing left to say.
    fn drop_undone(&mut self, cx: &mut Context<Self>) {
        let is_whole =
            |card: &Card| matches!(card, Card::Said { undo: Some(left), .. } if self.can_undo(left, cx));
        let whole = self.cards.iter().any(|(_, card)| is_whole(card));
        let step = self.place.as_ref().and_then(|p| p.session.read(cx).editor().redo_label());
        if self.whole && !whole && step == Some("Import") {
            self.cards.retain(|(_, card)| !matches!(card, Card::Said { undo: Some(_), .. }));
        }
        self.whole = whole;
    }

    fn undo_import(&mut self, id: usize, cx: &mut Context<Self>) {
        let left = self.cards.iter().find_map(|(n, card)| match card {
            Card::Said { undo: Some(left), .. } if *n == id => Some(left),
            _ => None,
        });
        if let (Some(place), true) = (&self.place, left.is_some_and(|left| self.can_undo(left, cx))) {
            place.session.update(cx, |session, cx| session.undo(cx));
            self.dismiss(id, cx);
        }
    }

    fn render_card(&self, id: usize, card: &Card, below: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (glyph, tone, title, detail): (Icon, Tone, SharedString, SharedString) = match card {
            Card::Working { what, progress } => (
                Icon::Export,
                Tone::Info,
                format!("Making the {}", what.to_lowercase()).into(),
                format!("{:.0}% done. You can carry on, and it will wait here.", progress.share() * 100.)
                    .into(),
            ),
            Card::Ready(file) => {
                let said = std::iter::once(save::size(file.bytes.len())).chain(file.notes.iter().cloned());
                let said = said.collect::<Vec<_>>().join("\n");
                (Icon::Success, Tone::Good, format!("{} is ready", file.file_name).into(), said.into())
            }
            Card::Saved { path, notes } => {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let said = std::iter::once(save::place_of(path)).chain(notes.iter().cloned());
                let said = said.collect::<Vec<_>>().join("\n");
                (Icon::Success, Tone::Good, format!("Saved {name}").into(), said.into())
            }
            Card::Failed { title, why, .. } => (Icon::Error, Tone::Bad, title.clone(), why.clone()),
            Card::Said { title, detail, undo, kept } => {
                let detail = match undo {
                    Some(left) if !self.can_undo(left, cx) => {
                        let kept = if *kept {
                            " The one from before the import is in its version history."
                        } else {
                            ""
                        };
                        format!("{detail} The design has changed since.{kept}").into()
                    }
                    _ => detail.clone(),
                };
                (Icon::Success, Tone::Good, title.clone(), detail)
            }
        };
        let colour = tone.colour(cx);
        let button = |name: &'static str, label: &'static str| {
            Button::new((name, id)).outline().small().label(label).flex_none()
        };
        let action = match card {
            Card::Working { progress, .. } => {
                let progress = progress.clone();
                Some(button("card-stop", "Stop").on_click(cx.listener(move |this, _, _, cx| {
                    progress.stop();
                    this.dismiss(id, cx);
                })))
            }
            Card::Ready(file) | Card::Failed { again: Some(file), .. } => {
                let file = file.clone();
                Some(button("card-save", "Save as…").on_click(cx.listener(move |this, _, window, cx| {
                    this.save(file.clone(), true, window, cx);
                })))
            }
            Card::Saved { path, .. } => {
                let path = path.clone();
                Some(button("card-show", "Show in folder").on_click(move |_, _, cx| cx.reveal_path(&path)))
            }
            Card::Said { undo: Some(left), .. } if self.can_undo(left, cx) => Some(
                button("card-undo", "Undo")
                    .on_click(cx.listener(move |this, _, _, cx| this.undo_import(id, cx))),
            ),
            _ => None,
        };
        let body = div()
            .id(("transfer-card", id))
            .debug_selector(|| "transfer-card".into())
            .role(if tone == Tone::Bad { Role::Alert } else { Role::Status })
            .aria_label(format!("{title}. {detail}"))
            .occlude()
            .relative()
            .overflow_hidden()
            .w(px(if below { 600. } else { 440. }))
            .child(notes::measured(Whose::Files))
            .px_3p5()
            .py_3()
            .flex()
            .items_center()
            .gap_3()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(if matches!(card, Card::Working { .. }) {
                theme.border
            } else {
                colour.opacity(0.55)
            })
            .bg(theme.popover)
            .shadow_lg()
            .child(icon(glyph).size(px(18.)).flex_none().text_color(colour))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().font_weight(FontWeight::MEDIUM).truncate().child(title))
                    .child(
                        // Never cut short. Under a window there is less room, and the rest is a
                        // turn of the wheel away.
                        div()
                            .id(("card-words", id))
                            .debug_selector(|| "card-words".into())
                            .max_h(px(if below { 59. } else { 161. }))
                            .overflow_y_scroll()
                            .child(bits::quiet(detail, cx).debug_selector(|| "card-all".into()).pr_2()),
                    ),
            )
            .children(action)
            .when(!matches!(card, Card::Working { .. }), |el| {
                el.child(
                    bits::icon_button(("card-close", id), Icon::Close, "Close")
                        .on_click(cx.listener(move |this, _, _, cx| this.dismiss(id, cx))),
                )
            })
            .when_some(
                match card {
                    Card::Working { progress, .. } => Some(progress.share()),
                    _ => None,
                },
                |el, share| {
                    el.child(div().absolute().left_0().right_0().bottom_0().child(bits::filling(share, cx)))
                },
            );
        body.comes(("transfer-card-arrives", id), Beat::Open, |el, way| {
            motion::clear(el, way.clear).mb(px(-6. * way.left))
        })
        .into_any_element()
    }
}

/// Whether they are the same to whoever keeps one of them, also when it was made twice.
fn is_same(a: &Arc<Export>, b: &Arc<Export>) -> bool {
    Arc::ptr_eq(a, b) || (a.file_name == b.file_name && a.bytes == b.bytes)
}

/// Where the first file goes: documents, or failing that home.
pub(crate) fn first_folder() -> PathBuf {
    nexmap_library::documents().unwrap_or_default()
}

impl Render for Transfer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // This is drawn last, so any other window is known by now.
        let below = self.open.is_some() || notes::has_window(cx) || window.has_active_dialog(cx);
        if notes::settle(below, cx) {
            // What was just saved is no news to somebody who has gone on to something else.
            let before = self.cards.len();
            self.cards.retain(|(_, card)| !matches!(card, Card::Saved { .. }));
            if self.cards.len() != before {
                cx.notify();
            }
        }
        let spark = Signal::of(cx).spark;
        let shown = self.shown();
        let most = if below { 1 } else { MOST_CARDS };
        let from = shown.len().saturating_sub(most);
        let cards: Vec<AnyElement> =
            shown[from..].iter().map(|(id, card)| self.render_card(*id, card, below, cx)).collect();
        let open = self.open.as_ref().map(|open| match open {
            Open::Export(view) => view.clone().into_any_element(),
            Open::Import(view) => view.clone().into_any_element(),
            Open::Password(view) => view.clone().into_any_element(),
        });
        div()
            .absolute()
            .inset_0()
            // Only a file held over the window brings this out.
            .when(self.open.is_none() && self.place.is_some(), |el| {
                el.child(
                    div()
                        .id("transfer-drop")
                        .absolute()
                        .inset_0()
                        .border_2()
                        .border_color(transparent_black())
                        .drag_over::<ExternalPaths>(move |el, _, _, _| {
                            el.border_color(spark).bg(spark.opacity(0.06))
                        }),
                )
            })
            .children(open)
            .when(!cards.is_empty(), |el| {
                el.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        // Clear of the tools along the bottom of a drawing, and under a window.
                        .bottom(if below { notes::place(Whose::Files, cx) } else { px(104.) })
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_2()
                        .children(cards),
                )
            })
    }
}

/// What an export starts with, from the rack designer: the rack that is shown, and
/// the list that is open.
pub fn from_racks(rack: Option<Id>, list: Option<Schedule>) -> Start {
    let kind = match list {
        Some(Schedule::Cables) => Kind::Cables,
        Some(Schedule::Cords) => Kind::PowerCords,
        Some(Schedule::Sources) => Kind::PowerStrips,
        Some(Schedule::Materials) => Kind::PartsList,
        Some(Schedule::Areas) => Kind::RackDrawing,
        Some(Schedule::Between) => Kind::Cables,
        // The comparison is for settling here, and has no file of its own.
        Some(Schedule::Compare) | None => Kind::RackDrawing,
    };
    Start { kind: Some(kind), rack, ..Start::default() }
}

/// The same for the racks of one area, or those that have none.
pub fn from_area(place: Option<Id>, list: Option<Schedule>) -> Start {
    Start { area: Some(place), ..from_racks(None, list) }
}
