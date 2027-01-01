//! The library screen: what it holds, how it is moved through, and its frame.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use gpui_kit::{
    component::{
        ActiveTheme as _,
        input::{InputEvent, InputState},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Scene;
use nexmap_library::{Error, Library, MatchKind, Project, ProjectSort, SearchHit, Status};
use nexmap_model::{Id, Logos};
use serde_json::json;

use super::{
    clock::Clock,
    data::{Filter, Need, PREFERENCES, PROFILE, Snapshot, TaskRow, count, grouped, task_rows},
    dialog::{Dialog, Toast},
    drawer::{Drawer, Tab},
    pieces::{KitScale, dot_grid, ghost, header, nothing, panel, quiet},
    sketch::{self, Drawing, Sketch},
    *,
};
use crate::{
    audio::{self, Sound},
    intro::Look,
    motion, notes, overlay,
    palette::{Around, Choice, Palette, PaletteEvent, Recent, commands::Scope},
    rack::RackRow,
    settings,
    shell::forget_copy,
    start::Making,
    store::{Changed, Store},
    theme::SANS,
};

/// How long a call may take before the screen says it is still working.
const SLOW: Duration = Duration::from_millis(400);
/// Under this the rail gives up some of its width.
const NARROW: f32 = 1000.;

/// What the person asked the app to do.
#[derive(Clone, Debug, PartialEq)]
pub enum HomeEvent {
    /// This file may be from the web app. The person has to say.
    Unclear(PathBuf),
    /// Open this project. Unsaved work and passwords are for the opener to handle.
    Open(Id),
    /// Open this project and show one object in it: a device, rack or subnet.
    OpenAt { project: Id, object: Id },
    /// Open this project and put this earlier version in place, as an edit.
    Restore { project: Id, version: Id },
    /// Make this copy of a project one of its own, and open it.
    Separate { path: PathBuf, original: Id },
    /// Change the logo of this project, which is this now.
    Logo { project: Id, name: SharedString, logos: Logos },
    /// A change did not work. Why has been said.
    Refused,
    /// Start something new, and ask what.
    New,
    /// Start something new of this kind.
    Make(Making),
    /// Choose a file to open.
    OpenFile,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Overview,
    Projects,
    Tasks,
    Trash,
}

/// How the projects page lays its projects out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    #[default]
    Grid,
    Table,
    Board,
}

impl Layout {
    fn word(self) -> &'static str {
        match self {
            Self::Grid => "grid",
            Self::Table => "table",
            Self::Board => "board",
        }
    }

    fn from_word(word: &str) -> Self {
        [Self::Table, Self::Board].into_iter().find(|l| l.word() == word).unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Load {
    Waiting,
    Ready,
    /// Nothing can be shown, and why.
    Failed(SharedString),
}

/// What fills the picture on a project's card.
#[derive(Clone)]
pub enum Cover {
    Waiting,
    Picture(Arc<Image>),
    Drawn(Rc<Sketch>),
    /// The racks of a design that is only racks.
    Racks(Rc<RackRow>),
    /// The design is empty or cannot be read.
    Blank,
}

impl From<Drawing> for Cover {
    fn from(drawing: Drawing) -> Self {
        match drawing {
            Drawing::Diagram(sketch) => Self::Drawn(Rc::new(sketch)),
            Drawing::Racks(racks) => Self::Racks(Rc::new(RackRow::new(&racks, false))),
        }
    }
}

/// Projects under the pointer, on their way to a folder, a tag or a column.
#[derive(Clone)]
pub struct Dragged(pub Vec<Id>, pub SharedString);

/// A folder on its way into another.
#[derive(Clone)]
pub struct DraggedFolder(pub Id, pub SharedString);

/// What follows the pointer during a drag.
pub struct DragLabel(pub SharedString);

impl Render for DragLabel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1p5()
            .rounded(cx.theme().radius)
            .bg(cx.theme().primary)
            .text_color(cx.theme().primary_foreground)
            .font_family(SANS)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .shadow_md()
            .child(self.0.clone())
    }
}

pub struct Home {
    pub(super) store: Option<Entity<Store>>,
    pub(super) load: Load,
    pub(super) data: Rc<Snapshot>,
    pub(super) clock: Clock,
    /// The person's name from first launch, if they gave one.
    name: String,
    pub(super) look: Look,

    pub(super) page: Page,
    pub(super) layout: Layout,
    pub(super) filter: Filter,
    pub(super) words: Entity<InputState>,
    /// The projects the filter lets through, in order.
    pub(super) shown: Rc<Vec<Arc<Project>>>,
    pub(super) columns: Rc<Vec<Vec<Arc<Project>>>>,
    pub(super) task_rows: Rc<Vec<TaskRow>>,
    pub(super) show_done: bool,
    /// Folders whose contents are tucked away in the rail.
    pub(super) closed: HashSet<Id>,

    /// The project the keyboard is on.
    pub(super) cursor: Option<Id>,
    /// Where a range being selected starts.
    anchor: Option<Id>,
    pub(super) selected: HashSet<Id>,
    /// Cards across, as of the last frame.
    pub(super) across: usize,
    pub(super) covers: HashMap<Id, (i64, Cover)>,
    /// The logos on the cards of projects that have one.
    pub(super) logos: HashMap<Id, Logos>,

    pub(super) drawer: Option<Entity<Drawer>>,
    pub(super) palette: Option<(Entity<Palette>, Option<FocusHandle>, Subscription)>,
    pub(super) dialog: Option<Dialog>,
    pub(super) toast: Option<Toast>,
    /// Set while a dialog is in front of the library, with what to say after it.
    pub(super) held: Option<Option<Toast>>,
    pub(super) undo: Vec<super::change::Undo>,
    /// What was undone, the last of it last. A new change clears it.
    pub(super) redo: Vec<super::change::Redo>,
    /// Counts changes, so that an undo knows whether another came after it.
    pub(super) changes: usize,

    reading: bool,
    /// Something changed while a read was under way, so read again after it.
    stale: bool,
    /// Changes the library has not finished yet.
    pub(super) writing: usize,
    slow: bool,
    /// Keeps what the screen shows now, whatever the library says. For pictures.
    pub(super) still: bool,

    pub(super) list: FocusHandle,
    pub(super) list_scroll: UniformListScrollHandle,
    pub(super) column_scroll: Vec<UniformListScrollHandle>,
    pub(super) board_scroll: ScrollHandle,
    pub(super) task_scroll: UniformListScrollHandle,
    pub(super) trash_scroll: UniformListScrollHandle,
    pub(super) overview_scroll: ScrollHandle,
    _events: Vec<Subscription>,
}

impl EventEmitter<HomeEvent> for Home {}

impl Focusable for Home {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.list.clone()
    }
}

impl Home {
    /// What stands in a field counts, also when nobody has left it yet.
    pub fn keep_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(drawer) = &self.drawer {
            drawer.update(cx, |drawer, cx| drawer.keep_typed(window, cx));
        }
    }

    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self::bare(window, cx);
        match this.store.clone() {
            Some(store) => {
                this._events.push(cx.subscribe(&store, |this, _, _: &Changed, cx| this.reload(cx)));
                this.read_preferences(&store, window, cx);
                this.reload(cx);
                this.look_for_files(cx);
                store.update(cx, |store, cx| store.count_issues(cx));
                this.follow_the_day(cx);
            }
            None => {
                this.load = Load::Failed(
                    "The project library could not be opened. You can still open a file, or start something new."
                        .into(),
                );
            }
        }
        this
    }

    /// The screen before it has read anything.
    pub(super) fn bare(window: &mut Window, cx: &mut Context<Self>) -> Self {
        settings::observe(cx, |this, cx| {
            settings::with(cx, |s| (this.look, this.name) = (s.look, s.name.clone()));
        });
        let words = cx.new(|cx| InputState::new(window, cx).placeholder("Filter by name or client"));
        let events = vec![
            cx.subscribe(&words, |this, words, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.filter.words = words.read(cx).value().to_string();
                    this.arrange();
                    cx.notify();
                }
            }),
            // Coming back to the window tomorrow, "today" has moved on.
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() && !this.still {
                    this.turn_to(Clock::read(), cx);
                }
            }),
        ];
        Self {
            store: Store::global(cx),
            load: Load::Waiting,
            data: Rc::default(),
            clock: Clock::read(),
            name: String::new(),
            look: if cx.theme().is_dark() { Look::Dark } else { Look::Light },
            page: Page::default(),
            layout: Layout::default(),
            filter: Filter::default(),
            words,
            shown: Rc::default(),
            columns: Rc::default(),
            task_rows: Rc::default(),
            show_done: false,
            closed: HashSet::new(),
            cursor: None,
            anchor: None,
            selected: HashSet::new(),
            across: 1,
            covers: HashMap::new(),
            logos: HashMap::new(),
            drawer: None,
            palette: None,
            dialog: None,
            toast: None,
            held: None,
            undo: Vec::new(),
            redo: Vec::new(),
            changes: 0,
            reading: false,
            stale: false,
            writing: 0,
            slow: false,
            still: false,
            list: cx.focus_handle().tab_stop(true),
            list_scroll: UniformListScrollHandle::new(),
            column_scroll: Status::ALL.iter().map(|_| UniformListScrollHandle::new()).collect(),
            board_scroll: ScrollHandle::new(),
            task_scroll: UniformListScrollHandle::new(),
            trash_scroll: UniformListScrollHandle::new(),
            overview_scroll: ScrollHandle::new(),
            _events: events,
        }
    }

    /// Moves the clock on. On another day other things are due, and what was put away is back.
    pub(super) fn turn_to(&mut self, clock: Clock, cx: &mut Context<Self>) {
        let before = std::mem::replace(&mut self.clock, clock);
        self.arrange();
        if before.today != self.clock.today {
            self.reload(cx);
        }
        cx.notify();
    }

    /// Turns the page at midnight for a window that is left open. It looks at each full hour
    /// and not only then: while a computer sleeps, the wait stands still.
    fn follow_the_day(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Clock::read().until_full_hour()).await;
                let turned = this.update(cx, |this, cx| {
                    let now = Clock::read();
                    // Nothing is drawn for an hour that is like the last.
                    if now.today != this.clock.today && !this.still {
                        this.turn_to(now, cx);
                    }
                });
                if turned.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    // ---------- reading ----------

    /// Reads everything again. While one read is under way, others wait for it.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(store) = self.store.clone().filter(|_| !self.still) else { return };
        if self.reading {
            self.stale = true;
            return;
        }
        self.reading = true;
        let read = store.read(cx).read(cx, |library| Snapshot::read(library, &Clock::read()));
        cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                this.reading = false;
                match read {
                    // Older than a change made since, which is already on screen.
                    Ok(_) if this.writing > 0 => this.stale = true,
                    Ok(data) => {
                        this.data = Rc::new(data);
                        this.load = Load::Ready;
                        this.clock = Clock::read();
                        this.arrange();
                    }
                    Err(error) if this.load == Load::Ready => this.complain(error.to_string(), cx),
                    Err(error) => this.load = Load::Failed(error.to_string().into()),
                }
                if this.writing == 0 && std::mem::take(&mut this.stale) {
                    this.reload(cx);
                }
                cx.notify();
            });
        })
        .detach();
        self.watch_for_delay(cx);
    }

    /// Catches up with files that were added, moved or lost outside the app.
    fn look_for_files(&mut self, cx: &mut Context<Self>) {
        let Some(store) = self.store.clone() else { return };
        store.update(cx, |store, cx| store.write(cx, |l| l.rescan().map(drop))).detach();
    }

    /// Says so when a call has not come back after a moment.
    pub(super) fn watch_for_delay(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SLOW).await;
            let _ = this.update(cx, |this, cx| {
                this.slow = this.reading || this.writing > 0;
                cx.notify();
            });
        })
        .detach();
    }

    fn read_preferences(&mut self, store: &Entity<Store>, window: &mut Window, cx: &mut Context<Self>) {
        let read = store.read(cx).read(cx, |l| Ok((l.setting(PREFERENCES)?, l.setting(PROFILE)?)));
        cx.spawn_in(window, async move |this, cx| {
            // Without them the screen opens as it does the first time.
            let Ok((view, profile)) = read.await else { return };
            let _ = this.update(cx, |this, cx| {
                if let Some(view) = view {
                    this.layout = Layout::from_word(view["layout"].as_str().unwrap_or_default());
                    this.filter.sort = ProjectSort::from_word(view["sort"].as_str().unwrap_or_default());
                }
                if let Some(profile) = profile {
                    this.name = profile["name"].as_str().unwrap_or_default().to_owned();
                    this.look = profile["look"].as_str().map_or(this.look, Look::from_word);
                }
                this.arrange();
                cx.notify();
            });
        })
        .detach();
    }

    /// Runs a call whose failure does not matter, without disturbing the lists.
    fn remember(
        &self,
        work: impl FnOnce(&mut Library) -> Result<(), Error> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        if let Some(store) = &self.store {
            store.read(cx).read(cx, work).detach();
        }
    }

    fn remember_view(&self, cx: &mut Context<Self>) {
        let view = json!({ "layout": self.layout.word(), "sort": self.filter.sort.word() });
        self.remember(move |l| l.set_setting(PREFERENCES, &view), cx);
    }

    /// Changes the theme. The settings keep it.
    pub(super) fn set_look(&mut self, look: Look, cx: &mut Context<Self>) {
        self.look = look;
        settings::change(cx, |settings| settings.look = look);
        audio::play(Sound::Toggle, cx);
        cx.notify();
    }

    /// Works out what the lists show. Call after changing the data or the filter.
    pub(super) fn arrange(&mut self) {
        if self.filter.folder.as_ref().is_some_and(|f| self.data.folder(f).is_none()) {
            self.filter.folder = None;
        }
        if self.filter.tag.as_ref().is_some_and(|t| self.data.tag(t).is_none()) {
            self.filter.tag = None;
        }
        let is_open = |line: &next::Line| next::is_still(line, &self.data);
        if !self.data.next.lines.iter().all(is_open) {
            let data = Rc::make_mut(&mut self.data);
            let mut next = data.next.clone();
            Arc::make_mut(&mut next).drop_done(data);
            data.next = next;
        }
        self.shown = Rc::new(self.filter.apply(&self.data, self.clock.today));
        let mut columns: Vec<Vec<Arc<Project>>> = Status::ALL.iter().map(|_| Vec::new()).collect();
        for project in self.shown.iter() {
            if let Some(i) = Status::ALL.iter().position(|s| *s == project.status) {
                columns[i].push(project.clone());
            }
        }
        self.columns = Rc::new(columns);
        self.task_rows = Rc::new(task_rows(&self.data.tasks, self.clock.today, self.show_done));
        let visible: HashSet<&Id> = self.shown.iter().map(|p| &p.id).collect();
        self.selected.retain(|id| visible.contains(id));
        if self.cursor.as_ref().is_some_and(|id| !visible.contains(id)) {
            self.cursor = None;
        }
        self.covers.retain(|id, _| self.data.project(id).is_some());
    }

    /// The cover for a project, drawing it in the background the first time.
    /// Keeps the logo of a project for its card. The same picture on many cards is kept once.
    pub(super) fn keep_logo(&mut self, id: Id, mut logos: Logos) {
        self.logos.remove(&id);
        if !logos.has_picture() {
            return;
        }
        for picture in [&mut logos.light, &mut logos.dark].into_iter().flatten() {
            let known = self.logos.values().flat_map(|l| [&l.light, &l.dark]).flatten();
            if let Some(same) = known.into_iter().find(|other| *other == picture) {
                *picture = same.clone();
            }
        }
        self.logos.insert(id, logos);
    }

    pub(super) fn cover(&mut self, project: &Project, cx: &mut Context<Self>) -> Cover {
        if project.locked || project.missing {
            return Cover::Blank;
        }
        match self.covers.get(&project.id) {
            Some((at, cover)) if *at == project.modified_at => return cover.clone(),
            // The old one stays until the new one is ready.
            Some((_, cover)) => {
                let cover = cover.clone();
                self.covers.insert(project.id.clone(), (project.modified_at, cover));
            }
            None => {
                self.covers.insert(project.id.clone(), (project.modified_at, Cover::Waiting));
            }
        }
        let (id, path, at) = (project.id.clone(), project.path.clone(), project.modified_at);
        let picture = self.store.as_ref().filter(|_| project.has_cover).map(|store| {
            let id = id.clone();
            store.read(cx).read(cx, move |l| l.cover(&id))
        });
        cx.spawn(async move |this, cx| {
            let picture = match picture {
                Some(read) => read.await.ok().flatten().and_then(image),
                None => None,
            };
            // A protected file cannot be read here, so its logo never is.
            let (drawn, logo) = cx.background_spawn(async move { sketch::read(&path) }).await;
            let cover = match picture {
                Some(picture) => Cover::Picture(picture),
                None => drawn.map_or(Cover::Blank, Cover::from),
            };
            let _ = this.update(cx, |this, cx| {
                this.keep_logo(id.clone(), logo);
                this.covers.insert(id, (at, cover));
                cx.notify();
            });
        })
        .detach();
        self.covers.get(&project.id).map_or(Cover::Waiting, |(_, cover)| cover.clone())
    }

    // ---------- moving about ----------

    pub fn page(&self) -> Page {
        self.page
    }

    pub fn show(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        self.selected.clear();
        self.list.focus(window, cx);
        cx.notify();
    }

    pub fn set_layout(&mut self, layout: Layout, window: &mut Window, cx: &mut Context<Self>) {
        self.layout = layout;
        self.show(Page::Projects, window, cx);
        self.remember_view(cx);
    }

    pub(super) fn set_sort(&mut self, sort: ProjectSort, cx: &mut Context<Self>) {
        self.filter.sort = sort;
        self.arrange();
        self.remember_view(cx);
        cx.notify();
    }

    /// Changes which projects are listed, and shows the list.
    pub(super) fn narrow(
        &mut self,
        change: impl FnOnce(&mut Filter),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        change(&mut self.filter);
        let words = self.filter.words.clone();
        if *self.words.read(cx).value() != *words {
            self.words.update(cx, |input, cx| input.set_value(words, window, cx));
        }
        self.arrange();
        self.list_scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.show(Page::Projects, window, cx);
    }

    /// Lists the projects that need one thing, from the whole library.
    pub(super) fn show_need(&mut self, need: Need, window: &mut Window, cx: &mut Context<Self>) {
        self.narrow(|f| *f = Filter { need: Some(need), sort: f.sort, ..Default::default() }, window, cx);
    }

    /// Projects currently chosen, in the order they are listed.
    pub(super) fn chosen(&self) -> Vec<Id> {
        self.shown.iter().map(|p| &p.id).filter(|id| self.selected.contains(*id)).cloned().collect()
    }

    pub(super) fn click(&mut self, id: &Id, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.list.focus(window, cx);
        let modifiers = event.modifiers();
        if modifiers.shift {
            self.cursor = Some(id.clone());
            self.select_range();
        } else if modifiers.secondary(cx) {
            self.toggle(id, cx);
        } else {
            self.select_only(id.clone());
            if event.click_count() == 2 {
                self.open(id, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn toggle(&mut self, id: &Id, cx: &mut Context<Self>) {
        if !self.selected.remove(id) {
            self.selected.insert(id.clone());
        }
        self.cursor = Some(id.clone());
        self.anchor = Some(id.clone());
        audio::play(Sound::Select, cx);
        cx.notify();
    }

    pub(super) fn select_only(&mut self, id: Id) {
        self.selected = HashSet::from([id.clone()]);
        self.anchor = Some(id.clone());
        self.cursor = Some(id);
    }

    /// Projects in the order the arrow keys meet them.
    fn walk(&self) -> Vec<Id> {
        match self.layout {
            Layout::Board => self.columns.iter().flatten().map(|p| p.id.clone()).collect(),
            _ => self.shown.iter().map(|p| p.id.clone()).collect(),
        }
    }

    fn select_range(&mut self) {
        let order = self.walk();
        let place = |id: &Option<Id>| id.as_ref().and_then(|id| order.iter().position(|o| o == id));
        let Some(to) = place(&self.cursor) else { return };
        let from = place(&self.anchor).unwrap_or(to);
        self.selected = order[from.min(to)..=from.max(to)].iter().cloned().collect();
    }

    fn step(&mut self, right: isize, down: isize, extend: bool, cx: &mut Context<Self>) {
        let next = if self.layout == Layout::Board {
            self.step_on_board(right, down)
        } else {
            let across = if self.layout == Layout::Grid { self.across as isize } else { 1 };
            let at = self.cursor.as_ref().and_then(|c| self.shown.iter().position(|p| p.id == *c));
            let last = self.shown.len() as isize - 1;
            let sideways = if self.layout == Layout::Grid { right } else { 0 };
            let to = match at {
                None => 0,
                Some(at) => (at as isize).saturating_add(sideways + down * across).clamp(0, last.max(0)),
            };
            self.shown.get(to as usize).map(|p| p.id.clone())
        };
        let Some(next) = next else { return };
        if extend {
            self.anchor = self.anchor.take().or_else(|| self.cursor.clone());
            self.cursor = Some(next);
            self.select_range();
        } else {
            self.select_only(next);
        }
        self.reveal();
        cx.notify();
    }

    fn step_on_board(&self, right: isize, down: isize) -> Option<Id> {
        let place = self.cursor.as_ref().and_then(|c| {
            self.columns
                .iter()
                .enumerate()
                .find_map(|(x, col)| col.iter().position(|p| p.id == *c).map(|y| (x, y)))
        });
        let Some((x, y)) = place else {
            return self.columns.iter().flatten().next().map(|p| p.id.clone());
        };
        if right == 0 {
            let to = (y as isize + down).clamp(0, self.columns[x].len() as isize - 1);
            return Some(self.columns[x][to as usize].id.clone());
        }
        // Empty columns are passed over.
        let mut to = x as isize + right;
        while let Some(column) = usize::try_from(to).ok().and_then(|to| self.columns.get(to)) {
            if let Some(project) = column.get(y.min(column.len().saturating_sub(1))) {
                return Some(project.id.clone());
            }
            to += right;
        }
        Some(self.columns[x][y].id.clone())
    }

    /// Scrolls so the keyboard's project is in view.
    fn reveal(&self) {
        let Some(cursor) = &self.cursor else { return };
        if self.layout == Layout::Board {
            for (x, column) in self.columns.iter().enumerate() {
                if let Some(y) = column.iter().position(|p| p.id == *cursor) {
                    self.column_scroll[x].scroll_to_item(y, ScrollStrategy::Nearest);
                    self.board_scroll.scroll_to_item(x);
                }
            }
        } else if let Some(at) = self.shown.iter().position(|p| p.id == *cursor) {
            let row = if self.layout == Layout::Grid { at / self.across.max(1) } else { at };
            self.list_scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
    }

    pub(super) fn open(&mut self, id: &Id, cx: &mut Context<Self>) {
        match self.data.project(id) {
            Some(project) if project.missing => self.find_file(id.clone(), cx),
            Some(_) => cx.emit(HomeEvent::Open(id.clone())),
            None => {}
        }
    }

    pub fn show_details(&mut self, id: Id, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.data.project(&id).cloned() else { return };
        forget_copy(window, cx);
        self.palette = None;
        let home = cx.weak_entity();
        let before = self.drawer.take().map_or_else(|| window.focused(cx), |d| d.read(cx).before.clone());
        let drawer = cx.new(|cx| Drawer::new(project, tab, home, before, window, cx));
        self.drawer = Some(drawer);
        audio::play(Sound::Open, cx);
        cx.notify();
    }

    pub(super) fn close_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drawer) = self.drawer.take() else { return };
        drawer.update(cx, |drawer, cx| drawer.keep_words(cx));
        self.refocus(drawer.read(cx).before.clone(), window, cx);
        audio::play(Sound::Close, cx);
        cx.notify();
    }

    /// Gives the keyboard back to whatever had it before something opened over it.
    pub(super) fn refocus(&self, before: Option<FocusHandle>, window: &mut Window, cx: &mut Context<Self>) {
        before.unwrap_or_else(|| self.list.clone()).focus(window, cx);
    }

    pub fn search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            return;
        }
        forget_copy(window, cx);
        if self.palette.is_none() {
            let before = window.focused(cx);
            let around = Around {
                projects: Recent::list(self.data.projects.iter().map(Arc::as_ref)),
                sealed: self.data.projects.iter().filter(|p| p.locked).count(),
                ..Around::new(Scope::Home)
            };
            let palette = cx.new(|cx| Palette::new(around, window, cx));
            let heard = cx.subscribe_in(&palette, window, |this, _, event: &PaletteEvent, window, cx| {
                this.close_palette(window, cx);
                if let PaletteEvent::Chosen(choice) = event {
                    this.take(choice.clone(), window, cx);
                }
            });
            self.palette = Some((palette, before, heard));
        }
        cx.notify();
    }

    pub(super) fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, before, _)) = self.palette.take() {
            self.refocus(before, window, cx);
            cx.notify();
        }
    }

    /// Does what was chosen in the palette.
    fn take(&mut self, choice: Choice, window: &mut Window, cx: &mut Context<Self>) {
        match choice {
            Choice::Command(command) => {
                self.list.focus(window, cx);
                window.dispatch_action((command.action)(), cx);
            }
            Choice::Project(id) => self.open(&id, cx),
            Choice::Hit(hit) => self.follow(hit, window, cx),
            // Only offered over an open design.
            _ => {}
        }
    }

    /// Goes to what a search found.
    fn follow(&mut self, hit: SearchHit, window: &mut Window, cx: &mut Context<Self>) {
        match (hit.kind, hit.object) {
            (
                MatchKind::Device
                | MatchKind::Rack
                | MatchKind::Subnet
                | MatchKind::Service
                | MatchKind::Person,
                Some(object),
            ) => {
                cx.emit(HomeEvent::OpenAt { project: hit.project, object });
            }
            (MatchKind::Tag, Some(tag)) => {
                self.narrow(
                    |f| *f = Filter { tag: Some(tag), sort: f.sort, ..Default::default() },
                    window,
                    cx,
                );
            }
            (MatchKind::Task, _) => self.show_details(hit.project, Tab::Tasks, window, cx),
            (MatchKind::Notes, _) => self.show_details(hit.project, Tab::About, window, cx),
            _ => self.open(&hit.project, cx),
        }
    }

    /// Steps back out of whatever is on top.
    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            self.close_dialog(window, cx);
        } else if self.palette.is_some() {
            self.close_palette(window, cx);
        } else if self.drawer.clone().is_some_and(|d| d.update(cx, |d, cx| d.stop_renaming(cx))) {
            // The keyboard was in the field that is gone.
            self.list.focus(window, cx);
        } else if self.drawer.is_some() {
            self.close_drawer(window, cx);
        } else if self.toast.is_some() {
            self.toast = None;
        } else if !self.selected.is_empty() {
            self.selected.clear();
        } else if self.page == Page::Projects && self.filter.narrows() {
            self.narrow(
                |f| {
                    *f = Filter {
                        folder: f.folder.take(),
                        tag: f.tag.take(),
                        sort: f.sort,
                        ..Default::default()
                    }
                },
                window,
                cx,
            );
        }
        cx.notify();
    }

    /// Runs `act` when exactly one project is chosen.
    fn with_one(&mut self, act: impl FnOnce(&mut Self, Id)) {
        if let [id] = self.chosen().as_slice() {
            act(self, id.clone());
        }
    }

    /// Nothing is open over the lists.
    fn clear_of_overlays(&self) -> bool {
        !self.has_window()
    }

    /// Whether something is open over the library that belongs to it.
    pub fn has_window(&self) -> bool {
        self.dialog.is_some() || self.palette.is_some() || self.drawer.is_some()
    }

    // ---------- drawing ----------

    pub(super) fn rail_width(window: &Window) -> f32 {
        if f32::from(window.viewport_size().width) < NARROW { 212. } else { 256. }
    }

    /// Room for a page's contents, inside its margins.
    pub(super) fn room(window: &Window, cx: &App) -> f32 {
        f32::from(overlay::space(window, cx).width) - Self::rail_width(window) - 48.
    }

    fn render_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let greeting = || {
            let part = match self.clock.hour() {
                5..12 => "Good morning",
                12..18 => "Good afternoon",
                _ => "Good evening",
            };
            match self.name.split_whitespace().next() {
                Some(name) => format!("{part}, {name}"),
                None => part.to_owned(),
            }
        };
        let (name, title, hint) = match self.page {
            Page::Overview => {
                ("overview", greeting(), "What needs doing, and where things stand.".to_owned())
            }
            Page::Projects => {
                let place = match (&self.filter.folder, &self.filter.tag) {
                    (Some(folder), _) => self.data.folder(folder).map(|f| f.name.clone()),
                    (_, Some(tag)) => self.data.tag(tag).map(|t| t.name.clone()),
                    _ => None,
                };
                let hint = match (&self.load, self.filter.narrows()) {
                    (Load::Ready, true) => {
                        format!("{} shown", count(self.shown.len(), "project"))
                    }
                    (Load::Ready, false) => count(self.shown.len(), "project"),
                    _ => "Every design in the library".into(),
                };
                ("projects", place.unwrap_or_else(|| "All projects".into()), hint)
            }
            Page::Tasks => {
                let open = self.data.tasks.iter().filter(|t| t.done_at.is_none()).count();
                let hint = if self.load == Load::Ready {
                    format!("{} open, across every project", grouped(open))
                } else {
                    "Across every project".into()
                };
                ("tasks", "Tasks".into(), hint)
            }
            Page::Trash => (
                "trash",
                "Trash".into(),
                "Files stay where they are until you delete them for good.".to_owned(),
            ),
        };
        let actions = self.render_actions(window, cx);
        let body = match self.load.clone() {
            Load::Waiting => self.render_waiting(cx).into_any_element(),
            Load::Failed(reason) => self.render_failed(reason, cx).into_any_element(),
            Load::Ready => match self.page {
                Page::Overview => self.render_overview(window, cx).into_any_element(),
                Page::Projects => self.render_projects(window, cx).into_any_element(),
                Page::Tasks => self.render_tasks(window, cx).into_any_element(),
                Page::Trash => self.render_trash(cx).into_any_element(),
            },
        };
        // The projects page puts the keyboard on its list alone.
        let holds_focus = self.page != Page::Projects || self.load != Load::Ready;
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .when(holds_focus, |el| el.track_focus(&self.list))
            .child(header(name, title, hint, actions, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(dot_grid(cx))
                    .child(div().relative().flex_1().min_h_0().flex().flex_col().child(body)),
            )
            .into_any_element()
    }

    fn render_actions(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        use gpui_kit::component::button::{Button, ButtonVariants as _};
        let trash = self.page == Page::Trash;
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .when(self.slow && (self.reading || self.writing > 0), |el| {
                el.child(
                    div()
                        .mr_2()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_color(cx.theme().muted_foreground)
                        .children(motion::waits(None, cx))
                        .child(quiet("Still working", cx)),
                )
            })
            .when(trash && !self.data.trashed.is_empty(), |el| {
                el.child(
                    Button::new("empty-trash")
                        .label("Empty the trash")
                        .on_click(cx.listener(|this, _, window, cx| this.confirm_empty_trash(window, cx))),
                )
            })
            .when(!trash, |el| {
                el.child(
                    Button::new("open-file")
                        .label("Open a file")
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(HomeEvent::OpenFile))),
                )
                .child(
                    Button::new("new-project")
                        .primary()
                        .label("New project")
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(HomeEvent::New))),
                )
            })
    }

    fn render_waiting(&self, cx: &App) -> impl IntoElement + use<> {
        let row = |i: usize| {
            div()
                .h(px(52.))
                .px_4()
                .flex()
                .items_center()
                .gap_4()
                .when(i > 0, |el| el.border_t_1().border_color(cx.theme().border))
                .child(ghost(relative(0.32), 14., cx))
                .child(ghost(relative(0.14), 14., cx))
                .child(ghost(relative(0.2), 14., cx))
                .child(ghost(relative(0.18), 14., cx))
        };
        div()
            .id("waiting")
            .role(gpui_kit::Role::Status)
            .aria_label("Reading the library")
            .p_6()
            .flex()
            .flex_col()
            .gap_6()
            .child(div().flex().gap_3().children((0..4).map(|i| {
                panel(cx)
                    .id(i)
                    .flex_1()
                    .h(px(94.))
                    .p_4()
                    .gap_3()
                    .child(ghost(relative(0.5), 10., cx))
                    .child(ghost(relative(0.35), 22., cx))
            })))
            .child(panel(cx).children((0..6).map(|i| row(i).id(i))))
    }

    fn render_failed(&self, reason: SharedString, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        use gpui_kit::component::button::{Button, ButtonVariants as _};
        let retry = self.store.is_some();
        div().size_full().p_6().flex().items_center().justify_center().child(
            panel(cx).id("failed").role(gpui_kit::Role::Alert).w(px(460.)).items_center().child(
                nothing(Scene::PathBlocked, "The library did not open", reason, cx).child(
                    div()
                        .mt_5()
                        .flex()
                        .gap_2()
                        .when(retry, |el| {
                            el.child(Button::new("retry").primary().label("Try again").on_click(cx.listener(
                                |this, _, _, cx| {
                                    this.load = Load::Waiting;
                                    this.reload(cx);
                                    cx.notify();
                                },
                            )))
                        })
                        .child(
                            Button::new("failed-open")
                                .label("Open a file")
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(HomeEvent::OpenFile))),
                        ),
                ),
            ),
        )
    }
}

/// Reads a cover picture. The kind is told from the bytes, not from any label.
fn image(bytes: Vec<u8>) -> Option<Arc<Image>> {
    let format = match bytes.get(..12)? {
        [0x89, b'P', b'N', b'G', ..] => ImageFormat::Png,
        [0xff, 0xd8, 0xff, ..] => ImageFormat::Jpeg,
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P'] => ImageFormat::Webp,
        _ => return None,
    };
    Some(Arc::new(Image::from_bytes(format, bytes)))
}

/// An element being given the shortcuts it answers to.
struct Wired<'a, 'b>(Stateful<Div>, &'a mut Context<'b, Home>);

impl Wired<'_, '_> {
    fn on<A: Action>(self, run: fn(&mut Home, &mut Window, &mut Context<Home>)) -> Self {
        let Self(el, cx) = self;
        Self(el.on_action(cx.listener(move |this, _: &A, window, cx| run(this, window, cx))), cx)
    }
}

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        notes::on_screen(self.toast.is_some() && self.has_window(), cx);
        let page = self.render_page(window, cx);
        let rail = self.render_rail(window, cx);
        let root = div()
            .id("home")
            .key_context("Home")
            .relative()
            .size_full()
            .flex()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .font_family(SANS)
            .text_sm();
        let mut wired = Wired(root, cx)
            .on::<Search>(|this, window, cx| this.search(window, cx))
            .on::<NewProject>(|_, _, cx| cx.emit(HomeEvent::New))
            .on::<OpenFile>(|_, _, cx| cx.emit(HomeEvent::OpenFile))
            .on::<Dismiss>(|this, window, cx| this.dismiss(window, cx));
        // Shortcuts for the lists rest while something is open over them.
        if self.clear_of_overlays() {
            wired = wired
                .on::<ShowOverview>(|this, window, cx| this.show(Page::Overview, window, cx))
                .on::<ShowProjects>(|this, window, cx| this.show(Page::Projects, window, cx))
                .on::<ShowTasks>(|this, window, cx| this.show(Page::Tasks, window, cx))
                .on::<ShowTrash>(|this, window, cx| this.show(Page::Trash, window, cx))
                .on::<ShowGrid>(|this, window, cx| this.set_layout(Layout::Grid, window, cx))
                .on::<ShowTable>(|this, window, cx| this.set_layout(Layout::Table, window, cx))
                .on::<ShowBoard>(|this, window, cx| this.set_layout(Layout::Board, window, cx))
                .on::<Refresh>(|this, _, cx| this.look_again(cx))
                .on::<Left>(|this, _, cx| this.step(-1, 0, false, cx))
                .on::<Right>(|this, _, cx| this.step(1, 0, false, cx))
                .on::<Up>(|this, _, cx| this.step(0, -1, false, cx))
                .on::<Down>(|this, _, cx| this.step(0, 1, false, cx))
                .on::<ExtendLeft>(|this, _, cx| this.step(-1, 0, true, cx))
                .on::<ExtendRight>(|this, _, cx| this.step(1, 0, true, cx))
                .on::<ExtendUp>(|this, _, cx| this.step(0, -1, true, cx))
                .on::<ExtendDown>(|this, _, cx| this.step(0, 1, true, cx))
                .on::<First>(|this, _, cx| this.step(0, -1_000_000, false, cx))
                .on::<Last>(|this, _, cx| this.step(0, 1_000_000, false, cx))
                .on::<PageUp>(|this, _, cx| this.step(0, -4, false, cx))
                .on::<PageDown>(|this, _, cx| this.step(0, 4, false, cx))
                .on::<SelectAll>(|this, _, cx| {
                    this.selected = this.shown.iter().map(|p| p.id.clone()).collect();
                    cx.notify();
                })
                .on::<Open>(|this, _, cx| this.with_one(|this, id| this.open(&id, cx)))
                .on::<Details>(|this, window, cx| {
                    this.with_one(|this, id| this.show_details(id, Tab::About, window, cx));
                })
                .on::<Pin>(|this, _, cx| this.toggle_pin(this.chosen(), cx))
                .on::<Rename>(|this, window, cx| this.with_one(|this, id| this.ask_rename(&id, window, cx)))
                .on::<Duplicate>(|this, window, cx| this.with_one(|this, id| this.duplicate(&id, window, cx)))
                .on::<Trash>(|this, _, cx| this.trash(this.chosen(), cx));
        }
        // The details of a project change things too, and what is said of it offers to undo it.
        if self.dialog.is_none() && self.palette.is_none() {
            wired = wired
                .on::<Undo>(|this, _, cx| this.undo_last(cx))
                .on::<Redo>(|this, _, cx| this.redo_last(cx));
        }
        let root = wired.0;
        KitScale(
            root.child(rail)
                .child(page)
                .children(self.drawer.clone())
                .children(self.palette.as_ref().map(|(palette, ..)| palette.clone()))
                .children(self.render_dialog(window, cx))
                .children(self.render_toast(cx))
                .into_any_element(),
        )
    }
}
