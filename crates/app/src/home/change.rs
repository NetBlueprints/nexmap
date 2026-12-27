//! Changes to the library: shown at once, made in the background, and undoable.

use std::{collections::HashSet, path::PathBuf, sync::Arc};

use gpui_kit::*;
use nexmap_library::{
    Error, FileFate, Library, NewTask, Priority, Project, ProjectDetails, Status, Task, TaskState, Version,
};
use nexmap_model::{Id, Logos};
use time::Date;
use zeroize::Zeroizing;

use super::{
    data::{Snapshot, count},
    dialog::{Answer, Ask, Toast},
    pieces::series_word,
    view::{Home, HomeEvent},
};
use crate::{
    audio::{self, Sound},
    logo::{How, LogoChanged},
    origin,
    shell::forget_copy,
    ui::Tone,
};

/// Steps kept for undo.
const STEPS: usize = 50;

type Work = Box<dyn FnOnce(&mut Library) -> Result<(), Error> + Send>;
/// Makes a change, as often as it is undone and wanted again.
type Again = Arc<dyn Fn(&mut Library) -> Result<Outcome, Error> + Send + Sync>;

/// How to put a change back.
pub struct Undo {
    /// What was done, as "Moved to Sites".
    what: SharedString,
    back: Back,
    /// Absent when it needed a password, which is never kept.
    again: Option<Again>,
}

/// A change that was put back, and how to make it again.
pub struct Redo {
    what: SharedString,
    again: Again,
}

enum Back {
    Work(Work),
    /// The project's file has to be opened again. Its password is asked for again:
    /// it is never kept here, where it would stay for as long as the step does.
    Asks(Arc<Asks>),
}

impl From<Work> for Back {
    fn from(work: Work) -> Self {
        Self::Work(work)
    }
}

/// Work that needs the project's password. It may be tried again after a wrong one.
type Unlocked = Box<dyn Fn(&mut Library, &str) -> Result<(), Error> + Send + Sync>;

struct Asks {
    project: String,
    work: Unlocked,
}

/// What came of a change.
#[derive(Default)]
pub struct Outcome {
    /// More to say about what was done.
    note: Option<String>,
    /// Things that could not be done, each with its reason.
    failed: Vec<String>,
    /// Absent when there is nothing to put back.
    back: Option<Back>,
    /// The step this put back, now that it has worked.
    undone: Option<Arc<Asks>>,
    /// It was made with a password, so it cannot be made again from here.
    secret: bool,
    /// How to make it again, when that is not simply doing the same.
    again: Option<Again>,
}

impl Outcome {
    /// Says where the file as it was has been kept, if it was.
    fn keeping(self, original: Option<PathBuf>) -> Self {
        Self { note: original.map(|path| origin::kept(&path)), ..self }
    }

    pub fn undone_by(back: impl FnOnce(&mut Library) -> Result<(), Error> + Send + 'static) -> Self {
        Self { back: Some(Back::Work(Box::new(back))), ..Self::default() }
    }
}

/// What to say once a change is made. Without a title nothing is said, though it
/// can still be undone.
#[derive(Default)]
pub struct Said {
    pub title: SharedString,
    pub detail: SharedString,
    pub quiet: bool,
    pub sound: Option<Sound>,
}

impl Said {
    pub fn new(title: impl Into<SharedString>, detail: impl Into<SharedString>) -> Self {
        Self { title: title.into(), detail: detail.into(), ..Default::default() }
    }

    pub fn quietly(title: impl Into<SharedString>) -> Self {
        Self { title: title.into(), quiet: true, ..Default::default() }
    }

    fn with(mut self, sound: Sound) -> Self {
        self.sound = Some(sound);
        self
    }
}

/// Does one thing to each project, and carries on past those that refuse.
fn each(
    library: &mut Library,
    projects: &[(Id, String)],
    mut act: impl FnMut(&mut Library, &Id) -> Result<(), Error>,
) -> (Vec<Id>, Vec<String>) {
    let (mut done, mut failed) = (Vec::new(), Vec::new());
    for (id, name) in projects {
        match act(library, id) {
            Ok(()) => done.push(id.clone()),
            Err(error) => failed.push(format!("{name}: {error}")),
        }
    }
    (done, failed)
}

/// A file named in the warning before deleting.
fn doomed(project: &Project) -> SharedString {
    let path = project.path.display();
    if project.missing { format!("{path} (not found)").into() } else { path.to_string().into() }
}

/// What to say when a project is gone but its file is not, or may not be.
fn file_left(fate: FileFate, known: bool) -> Option<String> {
    match fate {
        FileFate::Deleted => None,
        FileFate::NotFound(_) if known => None,
        FileFate::NotFound(path) => Some(format!(
            "The project is deleted, but there was no file at {}. If it is on a disk that is not connected, it is still there.",
            path.display()
        )),
        FileFate::Kept(path) => Some(format!(
            "The project is deleted, but {} now holds something else, so that file was left alone.",
            path.display()
        )),
    }
}

impl Home {
    /// Makes a change. `guess` shows it on screen straight away; the library's own
    /// answer replaces the guess when it comes.
    pub(super) fn change(
        &mut self,
        said: Said,
        guess: impl FnOnce(&mut Snapshot),
        work: impl Fn(&mut Library) -> Result<Outcome, Error> + Send + Sync + 'static,
        cx: &mut Context<Self>,
    ) {
        // What was undone before this no longer follows from how things are.
        self.redo.clear();
        self.changes += 1;
        self.run(said, guess, Arc::new(work), cx);
    }

    fn run(&mut self, said: Said, guess: impl FnOnce(&mut Snapshot), work: Again, cx: &mut Context<Self>) {
        let Some(store) = self.store.clone() else { return };
        guess(std::rc::Rc::make_mut(&mut self.data));
        self.arrange();
        if let Some(sound) = said.sound {
            audio::play(sound, cx);
        }
        self.writing += 1;
        let again = work.clone();
        let made = store.update(cx, |store, cx| store.write(cx, move |library| work(library)));
        cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| {
                this.writing -= 1;
                match made {
                    Ok(outcome) => this.settle(said, outcome, again, cx),
                    Err(error) => this.complain(error.to_string(), cx),
                }
                this.reload(cx);
                cx.notify();
            });
        })
        .detach();
        self.watch_for_delay(cx);
        cx.notify();
    }

    fn settle(&mut self, said: Said, outcome: Outcome, again: Again, cx: &mut Context<Self>) {
        self.dialog = self.dialog.take().filter(|d| !d.busy);
        if let Some(done) = outcome.undone {
            self.undo.retain(|u| !matches!(&u.back, Back::Asks(step) if Arc::ptr_eq(step, &done)));
        }
        let undoable = outcome.back.is_some();
        if let Some(back) = outcome.back {
            let again = (!outcome.secret).then(|| outcome.again.unwrap_or(again));
            self.undo.push(Undo { what: said.title.clone(), back, again });
            let extra = self.undo.len().saturating_sub(STEPS);
            self.undo.drain(..extra);
        }
        match outcome.failed.as_slice() {
            [] if said.quiet => {}
            [] => {
                let stays = outcome.note.is_some();
                let detail = match outcome.note {
                    Some(note) => format!("{}. {note}", said.detail).into(),
                    None => said.detail,
                };
                let mut toast = Toast::new(Tone::Good, said.title, detail);
                toast.stays = stays;
                toast.undo = undoable;
                self.say(toast, cx);
            }
            [only] => self.complain(only.clone(), cx),
            [first, rest @ ..] => {
                let more = count(rest.len(), "other");
                self.complain(format!("{first} And {more}."), cx);
            }
        }
    }

    /// Says that something did not work, in the dialog that asked if it is still open.
    pub(super) fn complain(&mut self, reason: String, cx: &mut Context<Self>) {
        audio::play(Sound::Error, cx);
        cx.emit(HomeEvent::Refused);
        if let Some(dialog) = self.dialog.as_mut().filter(|d| d.busy) {
            dialog.busy = false;
            dialog.error = Some(reason.into());
        } else {
            self.say(Toast::new(Tone::Bad, "That did not work", reason), cx);
        }
        cx.notify();
    }

    pub(super) fn undo_last(&mut self, cx: &mut Context<Self>) {
        if let Some(Undo { what, back: Back::Asks(step), .. }) = self.undo.last() {
            // The step stays until it has worked, so calling the question off loses nothing.
            let (what, step) = (what.clone(), step.clone());
            return self.ask_to_undo(what, step, cx);
        }
        let Some(Undo { what, back: Back::Work(back), again }) = self.undo.pop() else { return };
        let Some(store) = self.store.clone() else { return };
        self.toast = None;
        audio::play(Sound::Undo, cx);
        self.writing += 1;
        let changes = self.changes;
        let undone = store.update(cx, |store, cx| store.write(cx, back));
        cx.spawn(async move |this, cx| {
            let undone = undone.await;
            let _ = this.update(cx, |this, cx| {
                this.writing -= 1;
                match undone {
                    Ok(()) => {
                        // Something else may have been changed in the meantime.
                        if this.changes == changes {
                            match again {
                                Some(again) => this.redo.push(Redo { what: what.clone(), again }),
                                None => this.redo.clear(),
                            }
                        }
                        let mut toast = Toast::new(Tone::Good, "Undone", what);
                        toast.redo = !this.redo.is_empty();
                        this.say(toast, cx);
                    }
                    Err(error) => {
                        this.redo.clear();
                        this.complain(error.to_string(), cx);
                    }
                }
                this.reload(cx);
                cx.notify();
            });
        })
        .detach();
        self.watch_for_delay(cx);
        cx.notify();
    }

    /// Makes the change again that was last undone.
    pub(super) fn redo_last(&mut self, cx: &mut Context<Self>) {
        let Some(Redo { what, again }) = self.redo.pop() else { return };
        self.toast = None;
        self.run(Said::new(what, "").with(Sound::Place), |_| {}, again, cx);
    }

    /// Asks for the password that putting a change back needs.
    fn ask_to_undo(&mut self, what: SharedString, step: Arc<Asks>, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            return;
        }
        self.toast = None;
        cx.notify();
        let home = cx.weak_entity();
        // Undo is called without its window, and there is only one.
        cx.defer(move |cx| {
            let Some(window) = cx.active_window().or_else(|| cx.windows().into_iter().next()) else { return };
            let ask = Ask {
                title: "Undo the change?".into(),
                hint: format!("{} is protected. Enter its password to undo this: {what}.", step.project)
                    .into(),
                label: "",
                value: String::new(),
                verb: "Undo",
                password: true,
            };
            let act = move |this: &mut Self, answer: Answer, cx: &mut Context<Self>| {
                let Some(password) = answer.password else { return };
                let step = step.clone();
                this.change(
                    Said::new("Undone", what.clone()).with(Sound::Undo),
                    |_| {},
                    move |l| {
                        (step.work)(l, &password)?;
                        Ok(Outcome { undone: Some(step.clone()), ..Outcome::default() })
                    },
                    cx,
                );
            };
            let _ = window.update(cx, |_, window, cx| {
                home.update(cx, |this, cx| this.ask(ask, window, cx, act)).ok();
            });
        });
    }

    /// Ids with names, for work that has to say which one failed.
    fn named(&self, ids: &[Id]) -> Vec<(Id, String)> {
        ids.iter().filter_map(|id| Some((id.clone(), self.data.project(id)?.name.clone()))).collect()
    }

    /// "Harbour office", or "3 projects".
    pub(super) fn what(&self, ids: &[Id]) -> String {
        match ids {
            [id] => self.data.project(id).map_or_else(|| "1 project".into(), |p| p.name.clone()),
            _ => count(ids.len(), "project"),
        }
    }

    // ---------- projects ----------

    /// Pins the projects, or unpins them if every one is pinned already.
    pub(super) fn toggle_pin(&mut self, ids: Vec<Id>, cx: &mut Context<Self>) {
        let named = self.named(&ids);
        if named.is_empty() {
            return;
        }
        let pin = !ids.iter().all(|id| self.data.project(id).is_some_and(|p| p.pinned));
        let title = if pin { "Pinned" } else { "Unpinned" };
        self.change(
            Said::new(title, self.what(&ids)).with(Sound::Toggle),
            |data| data.update(&ids, |p| p.pinned = pin),
            move |l| {
                let (done, failed) = each(l, &named, |l, id| l.set_pinned(id, pin));
                let back: Work = Box::new(move |l| done.iter().try_for_each(|id| l.set_pinned(id, !pin)));
                Ok(Outcome { failed, back: Some(back.into()), ..Outcome::default() })
            },
            cx,
        );
    }

    pub(super) fn set_status(&mut self, ids: Vec<Id>, status: Status, cx: &mut Context<Self>) {
        let ids: Vec<Id> =
            ids.into_iter().filter(|id| self.data.project(id).is_some_and(|p| p.status != status)).collect();
        let named = self.named(&ids);
        if named.is_empty() {
            return;
        }
        let before: Vec<(Id, Status)> =
            ids.iter().filter_map(|id| Some((id.clone(), self.data.project(id)?.status))).collect();
        self.change(
            Said::new(format!("Marked {}", status.label().to_lowercase()), self.what(&ids)).with(Sound::Snap),
            |data| data.update(&ids, |p| p.status = status),
            move |l| {
                let (_, failed) = each(l, &named, |l, id| l.set_status(id, status));
                let before = before.clone();
                let back: Work =
                    Box::new(move |l| before.iter().try_for_each(|(id, s)| l.set_status(id, *s)));
                Ok(Outcome { failed, back: Some(back.into()), ..Outcome::default() })
            },
            cx,
        );
    }

    /// Files projects under a folder, or under none.
    pub(super) fn move_to(&mut self, ids: Vec<Id>, folder: Option<Id>, cx: &mut Context<Self>) {
        let ids: Vec<Id> =
            ids.into_iter().filter(|id| self.data.project(id).is_some_and(|p| p.folder != folder)).collect();
        let named = self.named(&ids);
        if named.is_empty() {
            return;
        }
        let title = match folder.as_ref().and_then(|f| self.data.folder(f)) {
            Some(folder) => format!("Moved to {}", folder.name),
            None => "Taken out of its folder".into(),
        };
        let before: Vec<(Id, Option<Id>)> =
            ids.iter().filter_map(|id| Some((id.clone(), self.data.project(id)?.folder.clone()))).collect();
        let to = folder.clone();
        self.change(
            Said::new(title, self.what(&ids)).with(Sound::Snap),
            |data| data.update(&ids, |p| p.folder.clone_from(&to)),
            move |l| {
                let (_, failed) = each(l, &named, |l, id| l.set_project_folder(id, folder.as_ref()));
                let before = before.clone();
                let back: Work = Box::new(move |l| {
                    before.iter().try_for_each(|(id, folder)| l.set_project_folder(id, folder.as_ref()))
                });
                Ok(Outcome { failed, back: Some(back.into()), ..Outcome::default() })
            },
            cx,
        );
    }

    /// Gives projects a tag, or takes it away.
    pub(super) fn set_tag(&mut self, ids: Vec<Id>, tag: Id, on: bool, cx: &mut Context<Self>) {
        let ids: Vec<Id> = ids
            .into_iter()
            .filter(|id| self.data.project(id).is_some_and(|p| p.tags.contains(&tag) != on))
            .collect();
        let named = self.named(&ids);
        let Some(name) = self.data.tag(&tag).map(|t| t.name.clone()).filter(|_| !named.is_empty()) else {
            return;
        };
        let before: Vec<(Id, Vec<Id>)> =
            ids.iter().filter_map(|id| Some((id.clone(), self.data.project(id)?.tags.clone()))).collect();
        let title = if on { format!("Tagged {name}") } else { format!("{name} removed") };
        let turn = move |tags: &mut Vec<Id>, tag: &Id| {
            tags.retain(|t| t != tag);
            if on {
                tags.push(tag.clone());
            }
        };
        let shown = tag.clone();
        self.change(
            Said::new(title, self.what(&ids)).with(Sound::Snap),
            |data| data.update(&ids, |p| turn(&mut p.tags, &shown)),
            move |l| {
                let (_, failed) = each(l, &named, |l, id| {
                    let mut tags = l.project(id)?.tags;
                    turn(&mut tags, &tag);
                    l.set_project_tags(id, &tags)
                });
                let before = before.clone();
                let back: Work =
                    Box::new(move |l| before.iter().try_for_each(|(id, tags)| l.set_project_tags(id, tags)));
                Ok(Outcome { failed, back: Some(back.into()), ..Outcome::default() })
            },
            cx,
        );
    }

    pub(super) fn set_due(&mut self, id: Id, due: Option<Date>, cx: &mut Context<Self>) {
        self.set_detail(id, "Due date changed", |p| p.due = due, move |d| d.due = due, cx);
    }

    /// Changes one of the details a person writes about a project. What they typed
    /// has an undo of its own, so nothing is said.
    pub(super) fn set_detail(
        &mut self,
        id: Id,
        what: &'static str,
        guess: impl Fn(&mut Project),
        change: impl Fn(&mut ProjectDetails) + Send + Sync + 'static,
        cx: &mut Context<Self>,
    ) {
        self.change(
            Said::quietly(what),
            |data| data.update(std::slice::from_ref(&id), guess),
            {
                let id = id.clone();
                move |l| {
                    let project = l.project(&id)?;
                    let before = ProjectDetails {
                        status: project.status,
                        client: project.client,
                        notes: project.notes,
                        due: project.due,
                    };
                    let mut after = before.clone();
                    change(&mut after);
                    if after == before {
                        return Ok(Outcome::default());
                    }
                    l.set_details(&id, &after)?;
                    let id = id.clone();
                    Ok(Outcome::undone_by(move |l| {
                        let status = l.project(&id)?.status;
                        l.set_details(&id, &ProjectDetails { status, ..before })
                    }))
                }
            },
            cx,
        );
    }

    pub(super) fn ask_rename(&mut self, id: &Id, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.data.project(id).cloned() else { return };
        if project.missing {
            return self.find_file(id.clone(), cx);
        }
        let ask = Ask {
            title: "Rename the project".into(),
            hint: "Its file keeps the name it has.".into(),
            label: "Name",
            value: project.name.clone(),
            verb: "Rename",
            password: project.protected,
        };
        let id = id.clone();
        self.ask(ask, window, cx, move |this, answer, cx| {
            let Answer { text, password } = answer;
            let (id, before, name) = (id.clone(), project.name.clone(), text.clone());
            this.change(
                Said::new("Renamed", format!("{before} is now {name}")),
                |_| {},
                move |l| {
                    let original = l.rename_project(&id, &text, password.as_ref().map(|p| p.as_str()))?;
                    let (id, before) = (id.clone(), before.clone());
                    if password.is_none() {
                        let back = move |l: &mut Library| l.rename_project(&id, &before, None).map(drop);
                        return Ok(Outcome::undone_by(back).keeping(original));
                    }
                    let work = move |l: &mut Library, password: &str| {
                        l.rename_project(&id, &before, Some(password)).map(drop)
                    };
                    let step = Asks { project: text.clone(), work: Box::new(work) };
                    let made = Outcome {
                        back: Some(Back::Asks(Arc::new(step))),
                        secret: true,
                        ..Outcome::default()
                    };
                    Ok(made.keeping(original))
                },
                cx,
            );
        });
    }

    /// Changes the logo of a project as its dialog says, which may be a step back.
    pub fn change_logo(&mut self, id: Id, changed: &LogoChanged, cx: &mut Context<Self>) {
        // While a change is still being written, the last step is not the one that is meant.
        let settled = self.writing == 0;
        let is_ours = |what: Option<&SharedString>| settled && what.is_some_and(|w| w == changed.label);
        match changed.how {
            How::Undone if is_ours(self.undo.last().map(|u| &u.what)) => self.undo_last(cx),
            How::Redone if is_ours(self.redo.last().map(|r| &r.what)) => self.redo_last(cx),
            _ => self.set_logo(id, changed.label, changed.logos.clone(), cx),
        }
    }

    /// Gives a project in the library another logo.
    pub fn set_logo(&mut self, id: Id, label: &'static str, logos: Logos, cx: &mut Context<Self>) {
        let Some(project) = self.data.project(&id) else { return };
        let said = Said { title: label.into(), detail: project.name.clone().into(), ..Said::default() };
        self.change(
            said,
            |_| {},
            move |l| {
                let (before, original) = l.set_logo(&id, &logos)?;
                let id = id.clone();
                let back = move |l: &mut Library| l.set_logo(&id, &before).map(drop);
                Ok(Outcome::undone_by(back).keeping(original))
            },
            cx,
        );
    }

    pub(super) fn duplicate(&mut self, id: &Id, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.data.project(id).cloned() else { return };
        if project.missing {
            return self.find_file(id.clone(), cx);
        }
        let name = format!("{} copy", project.name);
        let id = id.clone();
        if !project.protected {
            return self.copy(id, name, None, cx);
        }
        let ask = Ask {
            title: format!("Duplicate {}", project.name).into(),
            hint: "The copy will be protected by the same password.".into(),
            label: "Name of the copy",
            value: name,
            verb: "Duplicate",
            password: true,
        };
        self.ask(ask, window, cx, move |this, answer, cx| {
            this.copy(id.clone(), answer.text, answer.password, cx);
        });
    }

    fn copy(&mut self, id: Id, name: String, password: Option<Zeroizing<String>>, cx: &mut Context<Self>) {
        self.change(
            Said::new("Duplicated", name.clone()).with(Sound::Place),
            |_| {},
            move |l| {
                let made = l.duplicate_project(&id, &name, password.as_ref().map(|p| p.as_str()))?;
                // Doing it again brings this copy back rather than making another.
                let copy = made.clone();
                let again: Again = Arc::new(move |l| {
                    l.restore_project(&copy)?;
                    let copy = copy.clone();
                    Ok(Outcome::undone_by(move |l| l.trash_project(&copy)))
                });
                Ok(Outcome { again: Some(again), ..Outcome::undone_by(move |l| l.trash_project(&made)) })
            },
            cx,
        );
    }

    pub(super) fn trash(&mut self, ids: Vec<Id>, cx: &mut Context<Self>) {
        let named = self.named(&ids);
        if named.is_empty() {
            return;
        }
        self.selected.clear();
        let detail = match ids.as_slice() {
            [_] => format!("{}. Its file has not been touched.", self.what(&ids)),
            _ => format!("{}. Their files have not been touched.", self.what(&ids)),
        };
        self.change(
            Said::new("Moved to the trash", detail).with(Sound::Delete),
            |data| data.remove(&ids),
            move |l| {
                let (done, failed) = each(l, &named, |l, id| l.trash_project(id));
                let back = (!done.is_empty()).then(|| {
                    Back::Work(Box::new(move |l| done.iter().try_for_each(|id| l.restore_project(id))))
                });
                Ok(Outcome { failed, back, ..Outcome::default() })
            },
            cx,
        );
    }

    pub(super) fn restore(&mut self, id: Id, name: String, cx: &mut Context<Self>) {
        let gone = id.clone();
        self.change(
            Said::new("Restored", name).with(Sound::Success),
            move |data| data.trashed.retain(|p| p.id != gone),
            move |l| {
                l.restore_project(&id)?;
                let id = id.clone();
                Ok(Outcome::undone_by(move |l| l.trash_project(&id)))
            },
            cx,
        );
    }

    /// Asks before deleting files, and says which.
    pub(super) fn confirm_delete(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.data.trashed.iter().find(|p| p.id == id).cloned() else { return };
        let lines = vec![doomed(&project)];
        self.confirm(
            format!("Delete {} for good?", project.name),
            "This deletes the file below, and the project's tasks, notes and versions.",
            lines,
            "Delete for good",
            window,
            cx,
            move |this, cx| this.delete_all(vec![(id.clone(), project.name.clone())], cx),
        );
    }

    pub(super) fn confirm_empty_trash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let all: Vec<(Id, String)> =
            self.data.trashed.iter().map(|p| (p.id.clone(), p.name.clone())).collect();
        let lines = self.data.trashed.iter().map(|p| doomed(p)).collect();
        self.confirm(
            format!("Delete {} for good?", count(all.len(), "project")),
            "This deletes the files below, and every task, note and version that goes with them.",
            lines,
            "Delete for good",
            window,
            cx,
            move |this, cx| this.delete_all(all.clone(), cx),
        );
    }

    fn delete_all(&mut self, all: Vec<(Id, String)>, cx: &mut Context<Self>) {
        let detail = match all.as_slice() {
            [(_, name)] => name.clone(),
            _ => count(all.len(), "project"),
        };
        let gone: Vec<Id> = all.iter().map(|(id, _)| id.clone()).collect();
        // Those the question already said would not be found.
        let known: HashSet<Id> =
            self.data.trashed.iter().filter(|p| p.missing).map(|p| p.id.clone()).collect();
        self.change(
            Said::new("Deleted for good", detail).with(Sound::Delete),
            move |data| data.trashed.retain(|p| !gone.contains(&p.id)),
            move |l| {
                let mut left = Vec::new();
                let (_, mut failed) = each(l, &all, |l, id| {
                    left.extend(file_left(l.delete_forever(id)?, known.contains(id)));
                    Ok(())
                });
                failed.extend(left);
                Ok(Outcome { failed, ..Outcome::default() })
            },
            cx,
        );
    }

    pub(super) fn confirm_delete_version(
        &mut self,
        project: Id,
        version: Version,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = version.name.clone().unwrap_or_else(|| version.reason.label().into());
        self.confirm(
            "Delete this version?".into(),
            "It cannot be brought back. The project's file stays as it is.",
            vec![name.clone().into()],
            "Delete the version",
            window,
            cx,
            move |this, cx| {
                let (project, version) = (project.clone(), version.id.clone());
                this.change(
                    Said::new("Version deleted", name.clone()).with(Sound::Delete),
                    |_| {},
                    move |l| l.delete_version(&project, &version).map(|()| Outcome::default()),
                    cx,
                );
            },
        );
    }

    pub(super) fn confirm_discard(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.data.project(&id).map(|p| p.name.clone()) else { return };
        self.confirm(
            format!("Throw away the unsaved work in {name}?"),
            "The file stays as it was last saved.",
            Vec::new(),
            "Throw it away",
            window,
            cx,
            move |this, cx| {
                let id = id.clone();
                this.change(
                    Said::new("Unsaved work thrown away", name.clone()).with(Sound::Delete),
                    |_| {},
                    move |l| l.discard_draft(&id).map(|()| Outcome::default()),
                    cx,
                );
            },
        );
    }

    // ---------- files ----------

    /// Looks through the library folder again.
    pub(super) fn look_again(&mut self, cx: &mut Context<Self>) {
        let Some(store) = self.store.clone() else { return };
        let scan = store.update(cx, |store, cx| store.write(cx, |l| l.rescan()));
        cx.spawn(async move |this, cx| {
            let scan = scan.await;
            let _ = this.update(cx, |this, cx| match scan {
                Err(error) => this.complain(error.to_string(), cx),
                Ok(report) => {
                    let mut found = Vec::new();
                    for (n, what) in [
                        (report.added.len(), "added"),
                        (report.moved.len(), "found in a new place"),
                        (report.changed.len(), "changed"),
                        (report.missing.len(), "still missing"),
                    ] {
                        if n > 0 {
                            found.push(format!("{n} {what}"));
                        }
                    }
                    let left_out = origin::left_out(&report.left_out);
                    let toast = match report.problems.first() {
                        None if left_out.is_some() => {
                            let (title, detail) = left_out.unwrap_or_default();
                            Toast::new(Tone::Info, title, detail)
                        }
                        Some((path, reason)) => Toast::new(
                            Tone::Warning,
                            "Some files could not be read",
                            format!("{}: {reason}", path.display()),
                        ),
                        None if found.is_empty() => Toast::new(
                            Tone::Good,
                            "Everything is where it was",
                            "No file was added, moved or lost.",
                        ),
                        None => Toast::new(
                            Tone::Good,
                            "The library is up to date",
                            format!("{}.", found.join(", ")),
                        ),
                    };
                    this.say(toast, cx);
                }
            });
        })
        .detach();
        self.watch_for_delay(cx);
    }

    /// Asks where a project's file has gone.
    pub(super) fn find_file(&mut self, id: Id, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Use this file".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| this.use_file(id, path, cx));
        })
        .detach();
    }

    pub(super) fn use_file(&mut self, id: Id, path: PathBuf, cx: &mut Context<Self>) {
        let name = self.data.project(&id).map(|p| p.name.clone()).unwrap_or_default();
        let Some(store) = self.store.clone() else { return };
        let added = store.update(cx, |store, cx| store.write(cx, move |l| l.add_file(&path)));
        cx.spawn(async move |this, cx| {
            let added = added.await;
            let _ = this.update(cx, |this, cx| match added {
                Ok(found) if found == id => {
                    audio::play(Sound::Success, cx);
                    this.say(Toast::new(Tone::Good, "File found", name), cx);
                }
                Ok(_) => this.say(
                    Toast::new(
                        Tone::Warning,
                        "That file holds a different project",
                        format!("It was added to the library. {name} is still missing its own file."),
                    ),
                    cx,
                ),
                Err(Error::UnclearOrigin { path }) => cx.emit(HomeEvent::Unclear(path)),
                Err(error) => this.complain(error.to_string(), cx),
            });
        })
        .detach();
    }

    /// Makes a copied file a project of its own.
    pub(super) fn split_copy(
        &mut self,
        path: PathBuf,
        original: &Id,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        forget_copy(window, cx);
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let adopt = {
            let name = name.clone();
            move |this: &mut Self, password: Option<Zeroizing<String>>, cx: &mut Context<Self>| {
                let path = path.clone();
                this.change(
                    Said::new("Now a project of its own", name.clone()).with(Sound::Success),
                    |_| {},
                    move |l| {
                        let (_, original) = l.adopt_copy(&path, password.as_ref().map(|p| p.as_str()))?;
                        Ok(Outcome::default().keeping(original))
                    },
                    cx,
                );
            }
        };
        if !self.data.project(original).is_some_and(|p| p.protected) {
            return adopt(self, None, cx);
        }
        let ask = Ask {
            title: format!("Separate {name}").into(),
            hint: "This copy is protected. Enter its password to make it a project of its own.".into(),
            label: "",
            value: String::new(),
            verb: "Make it separate",
            password: true,
        };
        self.ask(ask, window, cx, move |this, answer, cx| adopt(this, answer.password, cx));
    }

    // ---------- folders and tags ----------

    pub(super) fn ask_folder(&mut self, parent: Option<Id>, window: &mut Window, cx: &mut Context<Self>) {
        let hint = match parent.as_ref().and_then(|p| self.data.folder(p)) {
            Some(parent) => format!("Inside {}.", parent.name),
            None => "Folders sort projects here. Files on disk do not move.".into(),
        };
        let ask = Ask {
            title: "New folder".into(),
            hint: hint.into(),
            label: "Name",
            value: String::new(),
            verb: "Create folder",
            password: false,
        };
        self.ask(ask, window, cx, move |this, answer, cx| {
            let (parent, made) = (parent.clone(), Id::new());
            this.change(
                Said::new("Folder created", answer.text.clone()).with(Sound::Place),
                |_| {},
                move |l| {
                    l.create_folder_as(&made, &answer.text, parent.as_ref())?;
                    let made = made.clone();
                    Ok(Outcome::undone_by(move |l| l.delete_folder(&made)))
                },
                cx,
            );
        });
    }

    pub(super) fn ask_rename_folder(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        let Some(before) = self.data.folder(&id).map(|f| f.name.clone()) else { return };
        let ask = Ask {
            title: "Rename the folder".into(),
            hint: "Files on disk do not move.".into(),
            label: "Name",
            value: before.clone(),
            verb: "Rename",
            password: false,
        };
        self.ask(ask, window, cx, move |this, answer, cx| {
            let (id, before) = (id.clone(), before.clone());
            this.change(
                Said::new("Renamed", format!("{before} is now {}", answer.text)),
                |_| {},
                move |l| {
                    l.rename_folder(&id, &answer.text)?;
                    let (id, before) = (id.clone(), before.clone());
                    Ok(Outcome::undone_by(move |l| l.rename_folder(&id, &before)))
                },
                cx,
            );
        });
    }

    pub(super) fn move_folder(&mut self, id: Id, parent: Option<Id>, cx: &mut Context<Self>) {
        let Some(folder) = self.data.folder(&id).cloned() else { return };
        if folder.parent == parent || parent.as_ref() == Some(&id) {
            return;
        }
        self.change(
            Said::new("Folder moved", folder.name.clone()).with(Sound::Snap),
            |_| {},
            move |l| {
                l.move_folder(&id, parent.as_ref())?;
                let (id, back) = (id.clone(), folder.parent.clone());
                Ok(Outcome::undone_by(move |l| l.move_folder(&id, back.as_ref())))
            },
            cx,
        );
    }

    /// Removes a folder. What was in it moves up, and undo puts it all back.
    pub(super) fn delete_folder(&mut self, id: Id, cx: &mut Context<Self>) {
        let Some(folder) = self.data.folder(&id).cloned() else { return };
        let inside: Vec<Id> = self
            .data
            .folders
            .iter()
            .filter(|f| f.parent.as_ref() == Some(&id))
            .map(|f| f.id.clone())
            .collect();
        let projects: Vec<Id> = self
            .data
            .projects
            .iter()
            .chain(&self.data.trashed)
            .filter(|p| p.folder.as_ref() == Some(&id))
            .map(|p| p.id.clone())
            .collect();
        let detail = if projects.is_empty() && inside.is_empty() {
            folder.name.clone()
        } else {
            format!("What was in {} has moved up a level.", folder.name)
        };
        self.change(
            Said::new("Folder removed", detail).with(Sound::Delete),
            |_| {},
            move |l| {
                l.delete_folder(&id)?;
                let (folder, inside, projects) = (folder.clone(), inside.clone(), projects.clone());
                Ok(Outcome::undone_by(move |l| {
                    l.create_folder_as(&folder.id, &folder.name, folder.parent.as_ref())?;
                    inside.iter().try_for_each(|f| l.move_folder(f, Some(&folder.id)))?;
                    projects.iter().try_for_each(|p| l.set_project_folder(p, Some(&folder.id)))
                }))
            },
            cx,
        );
    }

    /// Asks for a new tag's name, and gives the tag to these projects.
    pub(super) fn ask_tag(&mut self, ids: Vec<Id>, window: &mut Window, cx: &mut Context<Self>) {
        let ask = Ask {
            title: "New tag".into(),
            hint: match ids.as_slice() {
                [] => "Tags mark projects that have something in common.".into(),
                _ => format!("It will be added to {}.", self.what(&ids)).into(),
            },
            label: "Name",
            value: String::new(),
            verb: "Create tag",
            password: false,
        };
        self.ask(ask, window, cx, move |this, answer, cx| {
            let (ids, colour, own) = (ids.clone(), series_word(this.data.tags.len()), Id::new());
            this.change(
                Said::new("Tag created", answer.text.clone()).with(Sound::Place),
                |_| {},
                move |l| {
                    let known: Vec<Id> = l.tags()?.into_iter().map(|t| t.id).collect();
                    let tag = l.create_tag_as(&own, &answer.text, &colour)?;
                    for id in &ids {
                        let mut tags = l.project(id)?.tags;
                        if !tags.contains(&tag) {
                            tags.push(tag.clone());
                            l.set_project_tags(id, &tags)?;
                        }
                    }
                    // A tag that was already there is not ours to remove.
                    if known.contains(&tag) {
                        return Ok(Outcome::default());
                    }
                    Ok(Outcome::undone_by(move |l| l.delete_tag(&tag)))
                },
                cx,
            );
        });
    }

    pub(super) fn ask_rename_tag(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        let Some(before) = self.data.tag(&id).cloned() else { return };
        let ask = Ask {
            title: "Rename the tag".into(),
            hint: "It changes on every project that has it.".into(),
            label: "Name",
            value: before.name.clone(),
            verb: "Rename",
            password: false,
        };
        self.ask(ask, window, cx, move |this, answer, cx| {
            this.retag(before.clone(), answer.text, before.color.clone(), cx);
        });
    }

    pub(super) fn retag(
        &mut self,
        before: nexmap_library::Tag,
        name: String,
        colour: String,
        cx: &mut Context<Self>,
    ) {
        self.change(
            Said::new("Tag changed", name.clone()),
            |_| {},
            move |l| {
                l.update_tag(&before.id, &name, &colour)?;
                let before = before.clone();
                Ok(Outcome::undone_by(move |l| l.update_tag(&before.id, &before.name, &before.color)))
            },
            cx,
        );
    }

    pub(super) fn delete_tag(&mut self, id: Id, cx: &mut Context<Self>) {
        let Some(tag) = self.data.tag(&id).cloned() else { return };
        let holders: Vec<Id> = self
            .data
            .projects
            .iter()
            .chain(&self.data.trashed)
            .filter(|p| p.tags.contains(&id))
            .map(|p| p.id.clone())
            .collect();
        self.change(
            Said::new("Tag removed", tag.name.clone()).with(Sound::Delete),
            |_| {},
            move |l| {
                l.delete_tag(&id)?;
                let (tag, holders) = (tag.clone(), holders.clone());
                Ok(Outcome::undone_by(move |l| {
                    let again = l.create_tag_as(&tag.id, &tag.name, &tag.color)?;
                    for id in &holders {
                        let mut tags = l.project(id)?.tags;
                        tags.push(again.clone());
                        l.set_project_tags(id, &tags)?;
                    }
                    Ok(())
                }))
            },
            cx,
        );
    }

    // ---------- tasks and milestones ----------

    pub(super) fn add_task(&mut self, project: Id, title: String, cx: &mut Context<Self>) {
        let (new, made) = (NewTask { title, ..Default::default() }, Id::new());
        self.change(
            Said::quietly("Task added"),
            |_| {},
            move |l| {
                l.add_task_as(&made, &project, &new)?;
                let (project, made) = (project.clone(), made.clone());
                Ok(Outcome::undone_by(move |l| l.delete_task(&project, &made)))
            },
            cx,
        );
    }

    pub(super) fn tick(&mut self, task: &Task, cx: &mut Context<Self>) {
        let done = task.state != TaskState::Done;
        let mut after = task.clone();
        after.state = if done { TaskState::Done } else { TaskState::ToDo };
        let what = if done { "Done" } else { "Back on the list" };
        self.save_task(Said::new(what, task.title.clone()), task.clone(), after, cx);
        audio::play(if done { Sound::Success } else { Sound::Undo }, cx);
    }

    pub(super) fn save_task(&mut self, said: Said, before: Task, after: Task, cx: &mut Context<Self>) {
        if before == after {
            return;
        }
        let shown = after.clone();
        self.change(
            said,
            move |data| {
                if let Some(task) = data.tasks.iter_mut().find(|t| t.id == shown.id) {
                    *task = shown;
                }
            },
            move |l| {
                l.change_task(&before, &after)?;
                let (before, after) = (before.clone(), after.clone());
                Ok(Outcome::undone_by(move |l| l.change_task(&after, &before)))
            },
            cx,
        );
    }

    pub(super) fn set_task_due(&mut self, task: Task, due: Option<Date>, cx: &mut Context<Self>) {
        let after = Task { due, ..task.clone() };
        self.save_task(Said::quietly("Task date changed"), task, after, cx);
    }

    pub(super) fn set_priority(&mut self, task: Task, priority: Priority, cx: &mut Context<Self>) {
        let after = Task { priority, ..task.clone() };
        self.save_task(Said::quietly("Task priority changed"), task, after, cx);
    }

    pub(super) fn delete_task(&mut self, task: Task, order: Vec<Id>, cx: &mut Context<Self>) {
        let gone = task.id.clone();
        self.change(
            Said::new("Task removed", task.title.clone()).with(Sound::Delete),
            move |data| data.tasks.retain(|t| t.id != gone),
            move |l| {
                l.delete_task(&task.project, &task.id)?;
                let (task, order) = (task.clone(), order.clone());
                Ok(Outcome::undone_by(move |l| {
                    l.add_task_as(
                        &task.id,
                        &task.project,
                        &NewTask {
                            title: task.title,
                            notes: task.notes,
                            state: task.state,
                            priority: task.priority,
                            due: task.due,
                            object: task.object,
                            watch: task.watch,
                        },
                    )?;
                    l.order_tasks(&task.project, &order)
                }))
            },
            cx,
        );
    }

    pub(super) fn order_tasks(
        &mut self,
        project: Id,
        before: Vec<Id>,
        after: Vec<Id>,
        cx: &mut Context<Self>,
    ) {
        audio::play(Sound::Snap, cx);
        self.change(
            Said::quietly("Tasks put in order"),
            |_| {},
            move |l| {
                l.order_tasks(&project, &after)?;
                let (project, before) = (project.clone(), before.clone());
                Ok(Outcome::undone_by(move |l| l.order_tasks(&project, &before)))
            },
            cx,
        );
    }

    /// Runs a small change made in the drawer.
    pub(super) fn quietly(
        &mut self,
        what: &'static str,
        work: impl Fn(&mut Library) -> Result<(), Error> + Send + Sync + 'static,
        back: impl Fn(&mut Library) -> Result<(), Error> + Send + Sync + 'static,
        cx: &mut Context<Self>,
    ) {
        let back = Arc::new(back);
        self.change(
            Said::quietly(what),
            |_| {},
            move |l| {
                work(l)?;
                let back = back.clone();
                Ok(Outcome::undone_by(move |l| back(l)))
            },
            cx,
        );
    }
}
