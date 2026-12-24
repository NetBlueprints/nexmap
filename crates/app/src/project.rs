//! The project that is open: keeps its file, its crash recovery and what the
//! person sees in step.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use gpui_kit::{App, AppContext as _, Context, Entity, EventEmitter, SharedString, Subscription, Task};
use nexmap_library::{Error, OnConflict, OpenProject, Opened, VersionReason};
use nexmap_model::Id;
use zeroize::Zeroizing;

use crate::{
    editor::{Event, Session},
    store::Store,
};

/// Unsaved work is kept this long after the last edit…
const QUIET: Duration = Duration::from_secs(1);
/// …and at least this often while editing goes on without a pause.
const LONGEST: Duration = Duration::from_secs(10);
/// How often an automatic version is kept while saving.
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

pub struct Project {
    pub session: Entity<Session>,
    store: Entity<Store>,
    id: Id,
    file: Arc<Mutex<OpenProject>>,
    state: SaveState,
    /// Unsaved work found when opening: when it dates from, and whether the file
    /// has changed since.
    pub recovered: bool,
    pub repairs: Option<String>,
    unkept_since: Option<Instant>,
    keeping: Task<()>,
    last_version: Instant,
    _edits: Subscription,
    _quit: Subscription,
}

impl EventEmitter<StateChanged> for Project {}

impl Project {
    /// Takes over a project the library has just opened. Work that was not saved
    /// last time is put back as an edit, so one undo returns to the saved file.
    pub fn new(opened: Opened, store: Entity<Store>, cx: &mut App) -> Entity<Self> {
        let session = cx.new(|_| Session::new(opened.document));
        // If the file moved on without this work, putting it back unasked could
        // undo someone's changes. The draft stays, and the library offers it.
        let recovered = opened.draft.filter(|draft| !draft.file_changed).is_some_and(|draft| {
            session.update(cx, |session, cx| {
                session.edit("Recover unsaved work", cx, |document| *document = draft.document)
            })
        });
        cx.new(|cx| Self {
            id: opened.project.id().clone(),
            file: Arc::new(Mutex::new(opened.project)),
            state: if recovered { SaveState::Unsaved } else { SaveState::Saved },
            recovered,
            repairs: opened.repairs,
            unkept_since: None,
            keeping: Task::ready(()),
            last_version: Instant::now(),
            _edits: cx.subscribe(&session, |this: &mut Self, _, event: &Event, cx| {
                if matches!(event, Event::Edited) {
                    this.edited(cx);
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
        })
    }

    pub fn id(&self) -> &Id {
        &self.id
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
        let kept = self.kept(cx);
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

    fn kept(&mut self, cx: &mut Context<Self>) -> Task<Result<(), Error>> {
        self.unkept_since = None;
        self.keeping = Task::ready(());
        let (file, document) = (self.file.clone(), self.session.read(cx).document().clone());
        let unsaved = self.session.read(cx).has_unsaved_changes();
        let id = self.id.clone();
        self.store.read(cx).read(cx, move |library| {
            if unsaved {
                library.save_draft(&file.lock().unwrap_or_else(PoisonError::into_inner), &document)
            } else {
                library.discard_draft(&id)
            }
        })
    }

    /// Writes the design to its file. `Replace` is only for when the person has
    /// seen the conflict and chosen their own version.
    pub fn save(&mut self, on_conflict: OnConflict, cx: &mut Context<Self>) {
        if self.state == SaveState::Saving {
            return;
        }
        let document = self.session.read(cx).document().clone();
        let version = self.last_version.elapsed() >= VERSION_EVERY;
        let (file, written) = (self.file.clone(), document.clone());
        let saved = self.store.update(cx, |store, cx| {
            store.write(cx, move |library| {
                let mut file = file.lock().unwrap_or_else(PoisonError::into_inner);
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
                    Ok(_) => {
                        if version {
                            this.last_version = Instant::now();
                        }
                        this.session.update(cx, |session, cx| session.mark_saved(document, cx));
                        let unsaved = this.session.read(cx).has_unsaved_changes();
                        if unsaved { SaveState::Unsaved } else { SaveState::Saved }
                    }
                    Err(error @ Error::Conflict { .. }) => SaveState::Conflict(error.to_string().into()),
                    Err(error) => SaveState::Failed(error.to_string().into()),
                };
                this.set_state(state, cx);
                // Saving clears the draft, so edits made meanwhile need a new one.
                if this.state == SaveState::Unsaved {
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
        let (file, written) = (self.file.clone(), document.clone());
        let set = self.store.update(cx, |store, cx| {
            store.write(cx, move |library| {
                let mut file = file.lock().unwrap_or_else(PoisonError::into_inner);
                let password = password.as_ref().map(|p| p.as_str());
                library.set_password(&mut file, &written, password).map(drop)
            })
        });
        cx.spawn(async move |this, cx| {
            set.await?;
            let _ = this.update(cx, |this, cx| {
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
}
