//! Tasks of the open project that go with its design: made from a finding at one press,
//! ticked when the finding is gone and opened again when it is back.
//!
//! Nothing is checked for this. It reads what the checks have found anyway, once the design
//! has been left alone for a moment and the answers are about the design as it is.

mod look;
mod note;
#[cfg(test)]
mod tests;
mod view;
mod words;

use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{
    AnyWindowHandle, App, Context, Entity, EventEmitter, Global, IntoElement, KeyContext, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, SharedString, Styled as _, Subscription, Task, WeakEntity, Window, canvas,
};
pub use look::{Index, Seen, Wish};
use look::{meant, meant_in_racks};
use nexmap_library::{Error, Library, NewTask, Sight, Subject, Task as ToDo, TaskState, Turn};
use nexmap_model::Id;
pub use note::{Note, over_the_drawing};
pub use view::{Offer, answer, ask, button, finding_menu, list, progress_words, question, says, sign};

use crate::{
    audio::{self, Sound},
    editor::{Analysis, Event, Session},
    home::clock::Clock,
    project::{Project, SaveState, StateChanged},
    rack::RackDesigner,
    store::{Changed, Store},
};

/// A design has to be left alone this long before a task is ticked, so that what is only
/// half done counts for nothing.
const HOLDS: Duration = Duration::from_secs(2);
/// The same while somebody is in the middle of a field.
const HOLDS_TYPING: Duration = Duration::from_secs(6);
/// The checks are asked again after this, when they were not ready.
const AGAIN: Duration = Duration::from_millis(250);

/// Something to tell the person.
pub enum News {
    /// A task was made, or an earlier one opened again.
    Made {
        task: Box<ToDo>,
        before: Option<Box<ToDo>>,
    },
    /// The person wants to see one and what it is about, or the list of them.
    Show(Option<Box<ToDo>>),
    /// The design has put these right, or has brought them back.
    Turned(Vec<(ToDo, Turn)>),
    Failed(SharedString),
}

/// Where the tasks are.
enum Keep {
    Library {
        project: Id,
        store: Entity<Store>,
    },
    /// Those of a sample, which are thrown away with it.
    Here(Vec<ToDo>),
}

/// Something to do to the tasks.
enum Change {
    Add(Id, Box<NewTask>),
    Alter(Box<[ToDo; 2]>),
    Remove(Id),
    See(Vec<(Id, Sight)>),
}

type Turned = Vec<(ToDo, Turn)>;

impl Change {
    fn alter(before: &ToDo, after: ToDo) -> Self {
        Self::Alter(Box::new([before.clone(), after]))
    }

    fn in_library(self, library: &mut Library, project: &Id) -> Result<Turned, Error> {
        match self {
            Self::Add(id, new) => library.add_task_as(&id, project, &new)?,
            Self::Alter(both) => library.change_task(&both[0], &both[1])?,
            Self::Remove(id) => library.delete_task(project, &id)?,
            Self::See(seen) => return library.see_tasks(project, &seen),
        }
        Ok(Turned::new())
    }

    fn here(self, tasks: &mut Vec<ToDo>) -> Turned {
        let mut turned = Turned::new();
        match self {
            Self::Add(id, new) => tasks.push(made(id, &new)),
            Self::Alter(both) => {
                let [_, after] = *both;
                tasks.iter_mut().filter(|task| task.id == after.id).for_each(|task| *task = after.clone());
            }
            Self::Remove(id) => tasks.retain(|task| task.id != id),
            Self::See(seen) => {
                let now = Clock::read().now;
                for (id, sight) in seen {
                    let Some(task) = tasks.iter_mut().find(|task| task.id == id) else { continue };
                    let Some((after, turn)) = task.seen(sight, now) else { continue };
                    *task = ToDo { done_at: (after.state == TaskState::Done).then_some(now), ..after };
                    turned.extend(turn.map(|turn| (task.clone(), turn)));
                }
            }
        }
        turned
    }
}

/// A task as it is once it was added.
fn made(id: Id, new: &NewTask) -> ToDo {
    ToDo {
        id,
        project: Id::default(),
        title: new.title.clone(),
        notes: new.notes.clone(),
        state: new.state,
        priority: new.priority,
        due: new.due,
        object: new.object.clone(),
        watch: new.watch.clone(),
        created_at: Clock::read().now,
        done_at: None,
    }
}

pub struct Watcher {
    keep: Keep,
    session: Entity<Session>,
    analysis: Entity<Analysis>,
    racks: Option<WeakEntity<RackDesigner>>,
    index: Rc<Index>,
    /// Which open tasks each thing has, by their places in the index.
    things: HashMap<Id, Vec<usize>>,
    /// Those things, which have a dot on the drawing.
    marked: Rc<HashSet<Id>>,
    reading: Task<()>,
    waiting: Option<Task<()>>,
    /// Where the design is on screen, to see whether a menu is open there.
    window: Option<AnyWindowHandle>,
    /// When the design was changed last.
    edited: Instant,
    /// Nothing is said about the design as it was when it was put back after a crash. It may
    /// not be what the person wants.
    unasked: Option<u64>,
    /// Look as soon as the checks are ready.
    at_once: bool,
    /// Between a press and the library's answer, the same press again does nothing.
    making: bool,
    _events: Vec<Subscription>,
}

impl EventEmitter<News> for Watcher {}

impl Watcher {
    /// Follows the tasks of a project of the library.
    pub fn new(
        project: &Entity<Project>,
        analysis: Entity<Analysis>,
        store: Entity<Store>,
        cx: &mut Context<Self>,
    ) -> Self {
        let (id, session, recovered) =
            project.read_with(cx, |p, _| (p.id().clone(), p.session.clone(), p.recovered));
        load_dots(&store, cx);
        let mut this = Self::with(Keep::Library { project: id, store: store.clone() }, session, analysis, cx);
        this._events.extend([
            cx.subscribe(&store, |this, _, _: &Changed, cx| this.read(cx)),
            cx.subscribe(project, |this, project, _: &StateChanged, cx| {
                if *project.read(cx).state() == SaveState::Saved {
                    (this.unasked, this.at_once) = (None, true);
                    this.wait(Duration::ZERO, cx);
                }
            }),
        ]);
        this.unasked = recovered.then(|| this.session.read(cx).editor().revision());
        this.read(cx);
        this
    }

    /// Tasks for a design to try things on. They are kept nowhere.
    pub fn sample(session: Entity<Session>, analysis: Entity<Analysis>, cx: &mut Context<Self>) -> Self {
        Self::with(Keep::Here(Vec::new()), session, analysis, cx)
    }

    fn with(
        keep: Keep,
        session: Entity<Session>,
        analysis: Entity<Analysis>,
        cx: &mut Context<Self>,
    ) -> Self {
        let events = vec![
            cx.observe(&analysis, |this, _, cx| {
                this.mark(cx);
                // Lists show which findings have a task.
                cx.notify();
                if this.at_once {
                    this.wait(Duration::ZERO, cx);
                }
            }),
            cx.subscribe(&session, |this, _, event, cx| {
                if matches!(event, Event::Edited) {
                    (this.at_once, this.edited) = (false, cx.background_executor().now());
                    this.wait(HOLDS, cx);
                }
            }),
        ];
        Self {
            keep,
            session,
            analysis,
            racks: None,
            index: Rc::default(),
            things: HashMap::new(),
            marked: Rc::default(),
            reading: Task::ready(()),
            waiting: None,
            window: None,
            edited: cx.background_executor().now(),
            unasked: None,
            at_once: false,
            making: false,
            _events: events,
        }
    }

    /// Follows what is found in the racks too, from when they are first shown.
    pub fn follow_racks(&mut self, racks: &Entity<RackDesigner>, cx: &mut Context<Self>) {
        self.racks = Some(racks.downgrade());
        self._events.push(cx.observe(racks, {
            let mut last = None;
            move |this, racks, cx| {
                let now = racks.read(cx).thought_of();
                if std::mem::replace(&mut last, now) != now && now.is_some() {
                    this.wait(HOLDS, cx);
                }
            }
        }));
    }

    pub fn in_window(&mut self, window: &Window) {
        self.window = Some(window.window_handle());
    }

    pub fn index(&self) -> &Rc<Index> {
        &self.index
    }

    pub fn marked(&self) -> &Rc<HashSet<Id>> {
        &self.marked
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let Keep::Library { project, store } = &self.keep else { return };
        let id = project.clone();
        let tasks = store.read(cx).read(cx, move |library| Ok(Index::new(library.tasks(&id)?)));
        self.reading = cx.spawn(async move |this, cx| {
            // A project that was locked or deleted meanwhile keeps what was known.
            let Ok(index) = tasks.await else { return };
            let _ = this.update(cx, |this, cx| this.adopt(index, cx));
        });
    }

    fn adopt(&mut self, index: Index, cx: &mut Context<Self>) {
        self.index = Rc::new(index);
        self.mark(cx);
        self.wait(HOLDS, cx);
        cx.notify();
    }

    /// Works out which things have tasks, from what the checks have found.
    fn mark(&mut self, cx: &App) {
        let analysis = self.analysis.read(cx);
        self.things = self.index.by_thing(analysis.issues.iter().chain(&analysis.health.issues));
        if self.marked.len() != self.things.len() || self.things.keys().any(|id| !self.marked.contains(id)) {
            self.marked = Rc::new(self.things.keys().cloned().collect());
        }
    }

    /// The tasks about one thing that are not done.
    pub fn open_about(&self, id: &Id) -> impl ExactSizeIterator<Item = &ToDo> {
        self.things.get(id).map_or(&[][..], Vec::as_slice).iter().map(|i| &self.index.tasks[*i])
    }

    /// Makes a change where the tasks are.
    fn perform(&mut self, change: Change, cx: &mut Context<Self>) -> Task<Result<Turned, Error>> {
        match &mut self.keep {
            Keep::Library { project, store } => {
                let project = project.clone();
                store.update(cx, |store, cx| {
                    store.write(cx, move |library| change.in_library(library, &project))
                })
            }
            Keep::Here(tasks) => {
                let turned = change.here(tasks);
                let index = Index::new(tasks.clone());
                self.adopt(index, cx);
                Task::ready(Ok(turned))
            }
        }
    }

    // ---------- looking ----------

    /// Looks at the design once it has been left alone.
    fn wait(&mut self, holds: Duration, cx: &mut Context<Self>) {
        if !self.index.is_watching() {
            self.waiting = None;
            return;
        }
        // Once saved it does not wait, whatever else comes in meanwhile.
        let holds = if self.at_once { holds.min(AGAIN) } else { holds };
        self.waiting = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(holds).await;
            let window = this.read_with(cx, |this, _| this.window).ok().flatten();
            // The keyboard is in a menu for as long as it is open.
            let menu = window.and_then(|window| {
                let is_menu = |context: &KeyContext| context.contains("PopupMenu");
                window.update(cx, |_, window, _| window.context_stack().iter().any(is_menu)).ok()
            });
            let _ = this.update(cx, |this, cx| this.look(menu.unwrap_or(false), cx));
        }));
    }

    /// Ticks what has been put right and opens what is back, if the checks have an answer
    /// about the design as it is now. If not, it asks again.
    fn look(&mut self, menu: bool, cx: &mut Context<Self>) {
        self.waiting = None;
        if !self.index.is_watching() {
            return;
        }
        let session = self.session.read(cx);
        let revision = session.editor().revision();
        if self.unasked == Some(revision) {
            return;
        }
        if menu || is_pressed(cx) {
            // Something is held or open, so nobody has left anything alone. The two seconds
            // begin once it is over.
            return self.wait(if self.at_once { AGAIN } else { HOLDS }, cx);
        }
        if session.is_typing() && !self.at_once && !self.held_long(cx) {
            return self.wait(HOLDS_TYPING - HOLDS, cx);
        }
        let analysis = self.analysis.read(cx);
        if analysis.answered() != Some(revision) {
            return self.wait(AGAIN, cx);
        }
        self.at_once = false;
        let racks = self.racks.as_ref().and_then(|racks| racks.upgrade());
        let work = racks.and_then(|racks| racks.read(cx).found_at(revision));
        let seen = self.index.look(&Seen {
            document: session.document(),
            issues: [&analysis.issues, &analysis.health.issues],
            violations: &analysis.violations,
            racks: work.as_ref().map(|work| &work.analysis),
        });
        if seen.is_empty() {
            return;
        }
        let turned = self.perform(Change::See(seen), cx);
        cx.spawn(async move |this, cx| {
            // What could not be written is found again at the next look.
            let Ok(turned) = turned.await else { return };
            let _ = this.update(cx, |_, cx| {
                if turned.iter().any(|(_, turn)| *turn == Turn::Done) {
                    audio::play(Sound::Success, cx);
                }
                if !turned.is_empty() {
                    cx.emit(News::Turned(turned));
                }
            });
        })
        .detach();
    }

    /// What some words about a device mean, if that is certain: what NexMap says about it,
    /// and what to watch.
    pub fn meant(&self, words: &str, device: &Id, cx: &App) -> Option<(String, Wish)> {
        let session = self.session.read(cx);
        let (document, revision) = (session.document(), session.editor().revision());
        let analysis = self.analysis.read(cx);
        let issues = analysis.issues.iter().chain(&analysis.health.issues);
        if let Some(issue) = meant(words, device, issues) {
            return Some((issue.message.clone(), Wish::of(document, issue)));
        }
        let racks = self.racks.as_ref()?.upgrade()?.read(cx).found_at(revision)?;
        let name = &document.devices.get(device.as_str())?.name;
        meant_in_racks(words, device, &racks.analysis).map(|subject| {
            let left = 1;
            let title = words.to_owned();
            let says = format!("{name} is on one power feed.");
            let wish = Wish { title, says, object: Some(device.clone()), subject, left };
            (format!("{name} is on one power feed."), wish)
        })
    }

    /// Whether a field has been left as it is for long enough to mean it.
    fn held_long(&self, cx: &App) -> bool {
        cx.background_executor().now().duration_since(self.edited) >= HOLDS_TYPING
    }

    // ---------- making ----------

    /// Makes a task, or opens the one there was before for the same thing.
    pub fn make(&mut self, wish: Wish, cx: &mut Context<Self>) {
        let watch = wish.watch();
        let before = self.index.same_as(&watch.subject).cloned();
        if let Some(task) = before.as_ref().filter(|task| task.state != TaskState::Done) {
            return cx.emit(News::Show(Some(Box::new(task.clone()))));
        }
        if std::mem::replace(&mut self.making, true) {
            return;
        }
        let (task, change) = match &before {
            Some(before) => {
                let after = ToDo { state: TaskState::ToDo, watch: Some(watch), ..before.clone() };
                (after.clone(), Change::alter(before, after))
            }
            None => {
                let (id, watch) = (Id::new(), Some(watch));
                let new = NewTask { title: wish.title, object: wish.object, watch, ..NewTask::default() };
                (made(id.clone(), &new), Change::Add(id, Box::new(new)))
            }
        };
        let done = self.perform(change, cx);
        cx.spawn(async move |this, cx| {
            let done = done.await;
            let _ = this.update(cx, |this, cx| {
                this.making = false;
                match done {
                    Ok(_) => {
                        audio::play(Sound::Success, cx);
                        cx.emit(News::Made { task: Box::new(task), before: before.map(Box::new) });
                    }
                    Err(error) => {
                        cx.emit(News::Failed(format!("The task was not added. {error}").into()));
                    }
                }
            });
        })
        .detach();
    }

    /// Takes back what [`Self::make`] did: each task, and as it was before if there was one.
    pub fn unmake(&mut self, made: Vec<(ToDo, Option<ToDo>)>, cx: &mut Context<Self>) {
        audio::play(Sound::Undo, cx);
        for (task, before) in made {
            let change = match before {
                Some(before) => Change::alter(&task, before),
                None => Change::Remove(task.id),
            };
            self.do_quietly(change, cx);
        }
    }

    /// Ticks a task by hand, or opens it again.
    pub fn tick(&mut self, task: &ToDo, cx: &mut Context<Self>) {
        let done = task.state != TaskState::Done;
        audio::play(if done { Sound::Success } else { Sound::Undo }, cx);
        let state = if done { TaskState::Done } else { TaskState::ToDo };
        self.do_quietly(Change::alter(task, ToDo { state, ..task.clone() }), cx);
    }

    /// Lets a task stand whose subject was deleted.
    pub fn keep(&mut self, task: &ToDo, cx: &mut Context<Self>) {
        self.do_quietly(Change::alter(task, kept(task)), cx);
    }

    fn do_quietly(&mut self, change: Change, cx: &mut Context<Self>) {
        let done = self.perform(change, cx);
        cx.spawn(async move |this, cx| {
            if let Err(error) = done.await {
                let _ = this.update(cx, |_, cx| cx.emit(News::Failed(error.to_string().into())));
            }
        })
        .detach();
    }

    pub fn show(&mut self, task: &ToDo, cx: &mut Context<Self>) {
        cx.emit(News::Show(Some(Box::new(task.clone()))));
    }

    /// Asks for all of a kind in one task.
    pub fn covers_all(&self, code: nexmap_engine::Code) -> bool {
        let subject =
            Subject { kind: Subject::ALIKE.into(), code: code.as_str().into(), ..Subject::default() };
        self.index.same_as(&subject).is_some_and(|task| task.state != TaskState::Done)
    }
}

/// A task that stays as it is, now that its subject was deleted.
pub fn kept(task: &ToDo) -> ToDo {
    let mut after = task.clone();
    if let Some(watch) = &mut after.watch {
        watch.keep();
    }
    after
}

// ---------- whether the design is left alone ----------

/// Whether a button of the mouse is down anywhere in the window.
struct Pressed(bool);

impl Global for Pressed {}

fn is_pressed(cx: &App) -> bool {
    cx.try_global::<Pressed>().is_some_and(|pressed| pressed.0) || cx.has_active_drag()
}

/// Notices presses wherever they are, for [`is_pressed`]. It takes no room and no
/// clicks. The window has it on every screen that shows a design.
pub fn hands() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |_, (), window, _| {
            window.on_mouse_event(|_: &MouseDownEvent, phase, _, cx| {
                if phase.capture() {
                    press(true, cx);
                }
            });
            window.on_mouse_event(|_: &MouseUpEvent, phase, _, cx| {
                if phase.capture() {
                    press(false, cx);
                }
            });
            // The button may have been let go of outside the window.
            window.on_mouse_event(|event: &MouseMoveEvent, phase, _, cx| {
                if phase.capture() {
                    press(event.pressed_button.is_some(), cx);
                }
            });
        },
    )
    .absolute()
    .size_0()
}

fn press(pressed: bool, cx: &mut App) {
    if cx.try_global::<Pressed>().is_some_and(|before| before.0) != pressed {
        cx.set_global(Pressed(pressed));
    }
}

// ---------- the dots on the drawing ----------

/// Where the library keeps whether devices with tasks have a dot.
const DOTS: &str = "taskDots";

struct Dots(bool);
impl Global for Dots {}

pub fn has_dots(cx: &App) -> bool {
    cx.try_global::<Dots>().is_none_or(|dots| dots.0)
}

pub fn set_dots(on: bool, cx: &mut App) {
    cx.set_global(Dots(on));
    if let Some(store) = Store::global(cx) {
        // Not knowing it costs one press, so a failure is not worth a word.
        store.read(cx).read(cx, move |library| library.set_setting(DOTS, &on.into())).detach();
    }
    cx.refresh_windows();
}

fn load_dots(store: &Entity<Store>, cx: &mut App) {
    if cx.has_global::<Dots>() {
        return;
    }
    let stored = store.read(cx).read(cx, |library| library.setting(DOTS));
    cx.spawn(async move |cx| {
        let on = stored.await.ok().flatten().and_then(|on| on.as_bool()).unwrap_or(true);
        cx.update(|cx| {
            cx.set_global(Dots(on));
            cx.refresh_windows();
        });
    })
    .detach();
}
