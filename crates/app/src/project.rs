//! The project that is open: keeps its file, its crash recovery and what the
//! person sees in step.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, SharedString, Subscription, Task, TaskExt as _,
};
use nexmap_library::{Draft, Error, Library, Mode, OnConflict, OpenProject, Opened, Version, VersionReason};
use nexmap_model::{Document, Id};
use zeroize::Zeroizing;

use crate::{
    editor::{Event, Session, is_blank},
    store::Store,
};

/// Unsaved work is kept this long after the last edit…
const QUIET: Duration = Duration::from_secs(1);
/// …and at least this often while editing goes on without a pause.
const LONGEST: Duration = Duration::from_secs(10);
/// How long until it is tried again when the work could not be kept.
const AGAIN: Duration = Duration::from_secs(10);
/// How often an automatic version is kept while the design is being changed.
const VERSION_EVERY: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Debug, Default, PartialEq)]
pub enum SaveState {
    #[default]
    Saved,
    Unsaved,
    Saving,
    /// Nothing was written. The reason can be shown as it is.
    Failed(SharedString),
    /// The file changed on disk since it was opened. Nothing was overwritten.
    Conflict(SharedString),
}

/// The save state changed.
pub struct StateChanged;

/// The project is protected now, but damaged catalogues from before may still hold
/// some of it unprotected.
pub struct OldCopies;

/// Work that could not be kept is safe now.
pub struct Kept;

/// The file was in an older format, or was repaired to open. As it was, it is kept here.
pub struct OriginalKept(pub PathBuf);

/// Opens a project so that nothing in it can be lost by what happens next.
///
/// Unsaved work from last time goes into the history as well: it may not be put
/// back, or it may be undone, and either would otherwise be the end of it.
/// `named` keeps it for good, for when it will not be shown.
pub fn open(
    library: &mut Library,
    id: &Id,
    password: Option<&str>,
    replacing: bool,
) -> Result<Opened, Error> {
    let mut opened = library.open_project(id, password, Mode::Edit)?;
    let hidden = |draft: &Draft| replacing || draft.file_changed;
    if let Some(draft) = &opened.draft {
        if hidden(draft) {
            library.keep_unsaved_work(&opened.project, &draft.document)?;
            library.discard_draft(opened.project.id())?;
        } else {
            library.add_version(&opened.project, &draft.document, VersionReason::Auto, None)?;
        }
    }
    if replacing {
        opened.draft = None;
    }
    Ok(opened)
}

pub struct Project {
    pub session: Entity<Session>,
    store: Entity<Store>,
    id: Id,
    file: Arc<Mutex<OpenProject>>,
    state: SaveState,
    /// Unsaved work from last time was put back when this was opened.
    pub recovered: bool,
    pub repairs: Option<String>,
    unkept_since: Option<Instant>,
    /// The last try to keep the work where a crash cannot lose it came to nothing.
    unkept: bool,
    keeping: Task<()>,
    last_version: Instant,
    /// The design as its file had it, until the first save here has kept it.
    opened: Option<Document>,
    _edits: Subscription,
    _release: Subscription,
    _quit: Subscription,
}

impl EventEmitter<StateChanged> for Project {}
impl EventEmitter<OldCopies> for Project {}
impl EventEmitter<OriginalKept> for Project {}
impl EventEmitter<Kept> for Project {}

impl Project {
    /// Takes over a project opened with [`open`]. Work that was not saved last time
    /// is put back as an edit, so one undo returns to the saved file.
    pub fn new(opened: Opened, store: Entity<Store>, cx: &mut App) -> Entity<Self> {
        let session = cx.new(|_| Session::new(opened.document.clone()));
        Self::attach(opened, session, store, cx)
    }

    /// Gives a design that is already being edited its file. Edits made while the
    /// file was being written are unsaved work of the new project.
    pub fn attach(
        opened: Opened,
        session: Entity<Session>,
        store: Entity<Store>,
        cx: &mut App,
    ) -> Entity<Self> {
        let id = opened.project.id().clone();
        let recovered = session.update(cx, |session, cx| {
            if session.document().project.id != id {
                session.edit("Save as a project", cx, |document| document.project.id = id.clone());
            }
            session.mark_saved(opened.document.clone(), cx);
            // One whose file has moved on is not put back unasked, because that could
            // undo someone's changes. `open` has kept it in the history.
            let draft = opened.draft.filter(|draft| !draft.file_changed);
            draft.is_some_and(|draft| {
                session.edit("Recover unsaved work", cx, |document| *document = draft.document)
            })
        });
        let unsaved = session.read(cx).has_unsaved_changes();
        let before = Some(opened.document).filter(|d| !is_blank(d));
        let project = cx.new(|cx| Self {
            id,
            file: Arc::new(Mutex::new(opened.project)),
            state: if unsaved { SaveState::Unsaved } else { SaveState::Saved },
            recovered,
            repairs: opened.repairs,
            unkept_since: (unsaved && !recovered).then(Instant::now),
            unkept: false,
            keeping: Task::ready(()),
            last_version: cx.background_executor().now(),
            opened: before,
            _edits: cx.subscribe(&session, |this: &mut Self, _, event: &Event, cx| match event {
                Event::Edited => this.edited(cx),
                Event::Outgrown => this.keep_earlier(cx),
                _ => {}
            }),
            _release: cx.on_release(|this: &mut Self, cx| {
                // However the project is let go of, its last edits are stored first.
                if this.unkept_since.is_some() {
                    this.kept(cx).detach_and_log_err(cx);
                }
            }),
            _quit: cx.on_app_quit(|this: &mut Self, cx| {
                let kept = this.kept(cx);
                async move {
                    let _ = kept.await;
                }
            }),
            session,
            store,
        });
        // From before the design had a file.
        project.update(cx, |project, cx| project.keep_earlier(cx));
        project
    }

    /// The design to write. Undo can bring back the id it had before it had a file,
    /// and the library would refuse it for that.
    fn design(&self, cx: &App) -> Document {
        let mut document = self.session.read(cx).document().clone();
        if document.project.id != self.id {
            document.project.id = self.id.clone();
        }
        document
    }

    /// Keeps the designs from before large changes, in the order they were made.
    fn keep_earlier(&mut self, cx: &mut Context<Self>) {
        for (reason, mut document) in self.session.update(cx, |session, _| session.take_earlier()) {
            document.project.id = self.id.clone();
            let file = self.file.clone();
            let kept = self.store.update(cx, |store, cx| {
                store.write(cx, move |library| {
                    let file = file.lock().unwrap_or_else(PoisonError::into_inner);
                    library.add_version(&file, &document, reason, None).map(drop)
                })
            });
            let session = self.session.downgrade();
            cx.spawn(async move |_, cx| {
                if let Err(error) = kept.await {
                    let text =
                        format!("The design from before this change could not be kept as a version. {error}");
                    let _ = session.update(cx, |session, cx| session.remark(text, cx));
                }
            })
            .detach();
        }
    }

    pub fn id(&self) -> &Id {
        &self.id
    }

    /// Whether its file has a password. Not known, and so false, in the moment that it is
    /// being saved.
    pub fn is_protected(&self) -> bool {
        self.file.try_lock().is_ok_and(|file| file.is_protected())
    }

    /// Whether the last changes are only in this window, and nowhere they are safe.
    pub fn is_unkept(&self) -> bool {
        self.unkept
    }

    /// Where its file is.
    pub fn path(&self) -> PathBuf {
        self.file.lock().unwrap_or_else(PoisonError::into_inner).path().to_owned()
    }

    pub fn state(&self) -> &SaveState {
        &self.state
    }

    fn set_state(&mut self, state: SaveState, cx: &mut Context<Self>) {
        if self.state != state {
            self.state = state;
            cx.emit(StateChanged);
            cx.notify();
        }
    }

    fn edited(&mut self, cx: &mut Context<Self>) {
        // A conflict stays in view until it is settled; editing does not settle it.
        if !matches!(self.state, SaveState::Conflict(_) | SaveState::Saving) {
            let unsaved = self.session.read(cx).has_unsaved_changes();
            self.set_state(if unsaved { SaveState::Unsaved } else { SaveState::Saved }, cx);
        }
        let since = *self.unkept_since.get_or_insert_with(Instant::now);
        let wait = QUIET.min(LONGEST.saturating_sub(since.elapsed()));
        self.keeping = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, cx| this.keep(cx));
        });
    }

    /// Stores the current design where a crash cannot lose it.
    pub fn keep(&mut self, cx: &mut Context<Self>) {
        let kept = self.keep_now(cx);
        cx.spawn(async move |this, cx| {
            if let Err(error) = kept.await {
                let _ = this.update(cx, |this, cx| {
                    let text = format!("Your latest changes are not protected against a crash. {error}");
                    this.set_state(SaveState::Failed(text.into()), cx);
                });
            }
        })
        .detach();
    }

    /// Stores the current design, and says when it is safe. If it cannot be, it is tried again
    /// after a while: the disk may have room by then.
    pub fn keep_now(&mut self, cx: &mut Context<Self>) -> Task<Result<(), Error>> {
        let kept = self.kept(cx);
        cx.spawn(async move |this, cx| {
            let kept = kept.await;
            let _ = this.update(cx, |this, cx| {
                let was = std::mem::replace(&mut this.unkept, kept.is_err());
                if this.unkept {
                    this.keeping = cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(AGAIN).await;
                        let _ = this.update(cx, |this, cx| this.keep(cx));
                    });
                } else if was {
                    if matches!(this.state, SaveState::Failed(_)) {
                        let unsaved = this.session.read(cx).has_unsaved_changes();
                        this.set_state(if unsaved { SaveState::Unsaved } else { SaveState::Saved }, cx);
                    }
                    cx.emit(Kept);
                }
            });
            kept
        })
    }

    fn kept(&mut self, cx: &App) -> Task<Result<(), Error>> {
        self.unkept_since = None;
        self.keeping = Task::ready(());
        let (file, document) = (self.file.clone(), self.design(cx));
        let unsaved = self.session.read(cx).has_unsaved_changes();
        let id = self.id.clone();
        let version = unsaved && self.version_due(cx);
        if version {
            self.last_version = cx.background_executor().now();
        }
        self.store.read(cx).read(cx, move |library| {
            if unsaved {
                let file = file.lock().unwrap_or_else(PoisonError::into_inner);
                library.save_draft(&file, &document)?;
                if version {
                    // The work is safe by now, so a missed version is no failure.
                    let _ = library.add_version(&file, &document, VersionReason::Auto, None);
                }
                Ok(())
            } else {
                library.discard_draft(&id)
            }
        })
    }

    fn version_due(&self, cx: &App) -> bool {
        cx.background_executor().now().duration_since(self.last_version) >= VERSION_EVERY
    }

    /// Writes the design to its file. `Replace` is only for when the person has
    /// seen the conflict and chosen their own version.
    pub fn save(&mut self, on_conflict: OnConflict, cx: &mut Context<Self>) {
        if self.state == SaveState::Saving {
            return;
        }
        let document = self.session.read(cx).document().clone();
        let version = self.version_due(cx);
        let (file, written) = (self.file.clone(), self.design(cx));
        let first = self.opened.take();
        let saved = self.store.update(cx, |store, cx| {
            store.write(cx, move |library| {
                let mut file = file.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(first) = first.filter(|first| *first != written) {
                    // The file is about to stop holding it. Failing to is no reason not to save.
                    let _ = library.add_version(&file, &first, VersionReason::Opened, None);
                }
                let saved = library.save(&mut file, &written, on_conflict)?;
                if version {
                    // The design is safe by now, so a missed version is no failure.
                    let _ = library.add_version(&file, &written, VersionReason::Auto, None);
                }
                Ok(saved)
            })
        });
        self.set_state(SaveState::Saving, cx);
        cx.spawn(async move |this, cx| {
            let result = saved.await;
            let _ = this.update(cx, |this, cx| {
                let state = match result {
                    Ok(saved) => {
                        if let Some(path) = saved.original {
                            cx.emit(OriginalKept(path));
                        }
                        if let Some(name) = saved.renamed.as_deref().and_then(|path| path.file_name()) {
                            let text = format!("The file is called {} now.", name.to_string_lossy());
                            this.session.update(cx, |session, cx| session.remark(text, cx));
                        }
                        if version {
                            this.last_version = cx.background_executor().now();
                        }
                        this.session.update(cx, |session, cx| session.mark_saved(document, cx));
                        let unsaved = this.session.read(cx).has_unsaved_changes();
                        if unsaved { SaveState::Unsaved } else { SaveState::Saved }
                    }
                    Err(error @ Error::Conflict { .. }) => SaveState::Conflict(error.to_string().into()),
                    Err(error) => SaveState::Failed(error.to_string().into()),
                };
                this.set_state(state, cx);
                // Edits made meanwhile need a draft of their own, and a draft written
                // meanwhile may no longer be needed.
                if matches!(this.state, SaveState::Saved | SaveState::Unsaved) {
                    this.keep(cx);
                }
            });
        })
        .detach();
    }

    /// Sets, changes or removes the password, saving the design as it is now.
    pub fn set_password(
        &mut self,
        password: Option<Zeroizing<String>>,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), Error>> {
        self.session.update(cx, |session, cx| session.finish_typing(cx));
        let document = self.session.read(cx).document().clone();
        let (file, written) = (self.file.clone(), self.design(cx));
        let set = self.store.update(cx, |store, cx| {
            store.write(cx, move |library| {
                let mut file = file.lock().unwrap_or_else(PoisonError::into_inner);
                let password = password.as_ref().map(|p| p.as_str());
                library.set_password(&mut file, &written, password)
            })
        });
        cx.spawn(async move |this, cx| {
            let saved = set.await?;
            let _ = this.update(cx, |this, cx| {
                if !saved.old_catalogues.is_empty() {
                    cx.emit(OldCopies);
                }
                if let Some(path) = saved.original {
                    cx.emit(OriginalKept(path));
                }
                this.session.update(cx, |session, cx| session.mark_saved(document, cx));
                let unsaved = this.session.read(cx).has_unsaved_changes();
                this.set_state(if unsaved { SaveState::Unsaved } else { SaveState::Saved }, cx);
                if unsaved {
                    this.keep(cx);
                }
            });
            Ok(())
        })
    }

    // ---------- versions ----------

    pub fn versions(&self, cx: &App) -> Task<Result<Vec<Version>, Error>> {
        let id = self.id.clone();
        self.store.read(cx).read(cx, move |library| library.versions(&id))
    }

    /// The design as a version holds it.
    pub fn version(&self, version: Id, cx: &App) -> Task<Result<Document, Error>> {
        let id = self.id.clone();
        self.store.read(cx).read(cx, move |library| library.load_version(&id, &version))
    }

    /// Keeps the design as it is now, for good, under a name.
    pub fn keep_version(&mut self, name: String, cx: &mut Context<Self>) -> Task<Result<(), Error>> {
        self.session.update(cx, |session, cx| session.finish_typing(cx));
        let (file, document) = (self.file.clone(), self.design(cx));
        self.store.update(cx, |store, cx| {
            store.write(cx, move |library| {
                let file = file.lock().unwrap_or_else(PoisonError::into_inner);
                library.add_version(&file, &document, VersionReason::Named, Some(&name)).map(drop)
            })
        })
    }

    /// Names a version, which keeps it for good.
    pub fn name_version(
        &mut self,
        version: Id,
        name: String,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), Error>> {
        let id = self.id.clone();
        self.store.update(cx, |store, cx| {
            store.write(cx, move |library| library.name_version(&id, &version, Some(&name)))
        })
    }

    pub fn delete_version(&mut self, version: Id, cx: &mut Context<Self>) -> Task<Result<(), Error>> {
        let id = self.id.clone();
        self.store
            .update(cx, |store, cx| store.write(cx, move |library| library.delete_version(&id, &version)))
    }

    /// Puts an earlier design in place, as an edit. The design as it is now becomes a
    /// version first. False if an enforced rule refused it.
    pub fn restore(&mut self, earlier: Document, cx: &mut Context<Self>) -> bool {
        self.session.update(cx, |session, cx| {
            session.edit_large(VersionReason::BeforeRestore, "Restore version", cx, |document| {
                *document = earlier;
            })
        })
    }

    /// Writes a design to a file of its own, protected by the project's password if
    /// it has one. `replace` is only for a file the person was asked about.
    pub fn save_copy(
        &mut self,
        document: Document,
        path: PathBuf,
        replace: bool,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), Error>> {
        let file = self.file.clone();
        self.store.read(cx).read(cx, move |library| {
            let file = file.lock().unwrap_or_else(PoisonError::into_inner);
            library.save_copy(&file, &document, &path, replace)
        })
    }
}
