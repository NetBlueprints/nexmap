//! The import window: choose, see what would change, then change it.

use std::{path::PathBuf, sync::Arc};

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{Input as TextField, InputEvent, InputState},
        scroll::ScrollableElement as _,
        tooltip::Tooltip,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Icon, Scene};
use nexmap_engine::fit::{Between, Case};
use nexmap_import::{
    Asked, Field, Group, Meant, Offer, Picture, Preview, Question, Source, StencilChoice, Table, TableKind,
    Target, Totals, limits::MAX_INPUT_BYTES,
};
use nexmap_library::VersionReason;
use nexmap_model::{CanvasObject, DeviceType, Document, Id, ObjectContent, Point, Rect};

use nexmap_rack::joining::{link_questions, settle_new_cables, settle_new_links};

use super::{
    Close, Go, PasteHere,
    bits::{Frame, key, menu, mono, notes, nothing, quiet, scene, scrolls, segments, toggle, working},
    review::{Controls, Found, Input, Map, Read, Review, Trouble, landed, look, summary, zones},
    save::{count, guard, no_dialog},
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    editor::{self, Event, Notice, Session},
    motion,
    motion::{Mark, MarkLook},
    secrets, settings,
    theme::Signal,
    ui::{Tone, eyebrow, tick_box},
    ways,
};

const ROW: f32 = 34.;
/// Devices of command output that are listed for matching.
const SPEAKERS: usize = 200;
/// Devices offered while looking for one by name.
const OFFERED: usize = 8;
/// Names that are asked about at a time.
const ASKED: usize = 25;
/// Everything a name could be is in its menu up to this many. More are found by typing.
const LISTED: usize = 40;

pub enum ImportEvent {
    Close,
    Imported {
        /// What to look at afterwards.
        shown: Vec<Id>,
        /// Those that came with a table of them.
        services: Vec<Id>,
        words: SharedString,
    },
    /// Leave this file out, and go on to the next.
    Skip,
    /// More files to import after this one.
    More(Vec<PathBuf>),
    /// The file is a project. Open it instead.
    OpenProject(PathBuf),
    /// The text is a Docker Compose file, which has a window of its own.
    Compose(String),
}

enum Step {
    Start,
    Reading,
    Failed(Trouble),
    Review,
    Picture(Placing),
}

/// What goes in between the ports of new links: each case is asked once, before anything is
/// added.
struct Asking {
    /// With how many links each has.
    cases: Vec<(Between, usize)>,
    chosen: usize,
    answers: Vec<(Case, String)>,
}

impl Asking {
    fn now(&self) -> Option<&(Between, usize)> {
        self.cases.get(self.answers.len())
    }
}

/// A picture about to be added, and how.
struct Placing {
    picture: Picture,
    image: Option<Arc<RenderImage>>,
    /// In hundredths.
    strength: u8,
    locked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Show {
    All,
    Only(Group),
}

/// A line of the list: the name of a section, or a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Section(usize),
    Row(usize),
}

/// Something that is chosen by typing its name.
#[derive(Clone)]
enum Fit {
    Device(Id),
    Meant(Meant),
}

/// Looking for the device that some output came from, or for what a name in a table means.
struct Matching {
    key: String,
    input: Entity<InputState>,
    _typed: Subscription,
}

type Adjust = Box<dyn FnOnce(&mut Preview) + Send>;

pub struct ImportWindow {
    session: Entity<Session>,
    /// The design as it was when this opened, and its revision.
    design: Document,
    revision: u64,
    step: Step,
    /// What was chosen, in the person's words.
    name: SharedString,
    path: Option<PathBuf>,
    /// Away while it is being worked on.
    preview: Option<Preview>,
    review: Option<Review>,
    maps: Arc<Vec<Map>>,
    /// Changes made while the preview was away.
    waiting: Vec<Adjust>,
    applying: bool,
    asking: Option<Asking>,
    ask_focus: FocusHandle,
    /// The keyboard goes to the question at the next drawing.
    attend: bool,
    problem: Option<SharedString>,
    show: Show,
    lines: Arc<Vec<Line>>,
    cursor: usize,
    matching: Option<Matching>,
    /// Files waiting for their turn after this one.
    later: usize,
    /// Counts readings, so that one called off is ignored.
    round: u64,
    focus: FocusHandle,
    first: FocusHandle,
    list_focus: FocusHandle,
    list: UniformListScrollHandle,
    _notices: Subscription,
}

impl EventEmitter<ImportEvent> for ImportWindow {}

impl Focusable for ImportWindow {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        match self.step {
            // Without a line there is no list, and what is not there hears no key.
            Step::Review if !self.lines.is_empty() && self.asking.is_none() => self.list_focus.clone(),
            Step::Review => self.focus.clone(),
            Step::Picture(_) => self.focus.clone(),
            _ => self.first.clone(),
        }
    }
}

impl ImportWindow {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        // An enforced rule may take the import back. Its reason belongs here, not
        // behind this window.
        let notices = cx.subscribe(&session, |this: &mut Self, _, event: &Event, cx| {
            if let Event::Notice(Notice { text, refused: true, .. }) = event {
                this.problem = Some(text.clone());
                cx.notify();
            }
        });
        let (design, revision) = {
            let session = session.read(cx);
            (session.document().clone(), session.editor().revision())
        };
        Self {
            session,
            design,
            revision,
            step: Step::Start,
            name: SharedString::default(),
            path: None,
            preview: None,
            review: None,
            maps: Arc::default(),
            waiting: Vec::new(),
            applying: false,
            asking: None,
            ask_focus: cx.focus_handle().tab_stop(true),
            attend: false,
            problem: None,
            show: Show::All,
            lines: Arc::default(),
            cursor: 0,
            matching: None,
            later: 0,
            round: 0,
            focus: cx.focus_handle(),
            first: cx.focus_handle().tab_stop(true),
            list_focus: cx.focus_handle().tab_stop(true),
            list: UniformListScrollHandle::new(),
            _notices: notices,
        }
    }

    /// The picture about to be added, if that is what was read.
    pub fn picture(&self) -> Option<&Picture> {
        match &self.step {
            Step::Picture(placing) => Some(&placing.picture),
            _ => None,
        }
    }

    /// Whether the design had nothing in it when this opened.
    pub fn into_blank(&self) -> bool {
        editor::is_blank(&self.design)
    }

    /// Says how many files wait for their turn.
    pub fn set_later(&mut self, later: usize, cx: &mut Context<Self>) {
        self.later = later;
        cx.notify();
    }

    pub fn review(&self) -> Option<&Review> {
        self.review.as_ref()
    }

    /// Why nothing could be read, if it could not.
    pub fn trouble(&self) -> Option<SharedString> {
        match &self.step {
            Step::Failed(trouble) => Some(trouble.why.clone()),
            _ => self.problem.clone(),
        }
    }

    /// Reads a file or some text, and shows what is in it.
    pub fn take(&mut self, input: Input, window: &mut Window, cx: &mut Context<Self>) {
        (self.name, self.path) = match &input {
            Input::File(path) => {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
                (name.unwrap_or_default().into(), Some(path.clone()))
            }
            Input::Text(_) => ("Pasted text".into(), None),
        };
        self.round += 1;
        (self.preview, self.review, self.problem, self.matching) = (None, None, None, None);
        self.asking = None;
        self.waiting.clear();
        self.step = Step::Reading;
        self.focus.focus(window, cx);
        let (design, selected, round) = (self.design.clone(), self.selected(cx), self.round);
        let read = cx.background_spawn(async move {
            // A fault while reading is trouble like any other.
            guard(|| Ok(look(input, &design, selected))).unwrap_or_else(|why| Err(Trouble::new(why)))
        });
        cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.round == round {
                    this.receive(read, window, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Shows what was read.
    pub fn receive(&mut self, read: Result<Found, Trouble>, window: &mut Window, cx: &mut Context<Self>) {
        match read {
            Ok(Found::Changes(read)) => {
                let Read { preview, review, maps } = *read;
                (self.preview, self.maps) = (Some(preview), maps);
                self.step = Step::Review;
                (self.show, self.cursor) = (Show::All, 0);
                if self.name.is_empty() {
                    self.name = "Pasted text".into();
                }
                self.look_at(review);
                self.focus_handle(cx).focus(window, cx);
                audio::play(Sound::Open, cx);
            }
            Ok(Found::Picture(picture, image)) => {
                self.step = Step::Picture(Placing { picture, image, strength: 100, locked: true });
                self.focus.focus(window, cx);
                audio::play(Sound::Open, cx);
            }
            // With more files to come, these are not dropped for it.
            Err(Trouble { compose: Some(text), .. }) if self.later == 0 => {
                cx.emit(ImportEvent::Compose(text));
            }
            Err(trouble) => {
                self.step = Step::Failed(trouble);
                self.first.focus(window, cx);
                audio::play(Sound::Error, cx);
            }
        }
        cx.notify();
    }

    fn look_at(&mut self, review: Review) {
        self.review = Some(review);
        self.arrange();
    }

    /// Lays the lines out again for the group being shown.
    fn arrange(&mut self) {
        let Some(review) = &self.review else { return };
        let mut lines = Vec::with_capacity(review.rows.len());
        let mut section = usize::MAX;
        for (i, row) in review.rows.iter().enumerate() {
            if let Show::Only(group) = self.show
                && row.group != group
            {
                continue;
            }
            if row.section != section {
                section = row.section;
                lines.push(Line::Section(section));
            }
            lines.push(Line::Row(i));
        }
        self.lines = Arc::new(lines);
        self.cursor = self.cursor.min(self.lines.len().saturating_sub(1));
        if matches!(self.lines.get(self.cursor), Some(Line::Section(_))) {
            self.cursor += 1;
        }
    }

    /// The device the person had selected, when it is only one.
    fn selected(&self, cx: &App) -> Option<Id> {
        let selection = self.session.read(cx).selection();
        let mut devices = selection.iter().filter(|id| self.design.devices.contains(id.as_str()));
        devices.next().cloned().filter(|_| devices.next().is_none())
    }

    pub fn start_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.round += 1;
        self.step = Step::Start;
        (self.preview, self.review, self.problem, self.matching) = (None, None, None, None);
        self.asking = None;
        self.first.focus(window, cx);
        cx.notify();
    }

    fn choose_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Import".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update_in(cx, |this, window, cx| match chosen {
                Ok(Ok(Some(paths))) => this.take_files(paths, window, cx),
                Ok(Err(error)) => {
                    this.problem = Some(no_dialog(&error).into());
                    cx.notify();
                }
                Ok(Ok(None)) | Err(_) => {}
            });
        })
        .detach();
    }

    /// Reads the first of some files, and leaves the rest for afterwards.
    fn take_files(&mut self, mut paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        let first = paths.remove(0);
        if !paths.is_empty() {
            cx.emit(ImportEvent::More(paths));
        }
        self.take(Input::File(first), window, cx);
    }

    /// Reads what was copied. It never goes through a text field, which a very
    /// large paste could hold up.
    pub fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match copied(cx) {
            Some(input) => self.take(input, window, cx),
            None => {
                self.problem =
                    Some("There is no text to paste. Copy some rows or command output first.".into());
                audio::play(Sound::Error, cx);
                cx.notify();
            }
        }
    }

    /// Changes how the source is understood, and works out the outcome again.
    pub fn adjust(&mut self, change: impl FnOnce(&mut Preview) + Send + 'static, cx: &mut Context<Self>) {
        self.waiting.push(Box::new(change));
        self.work(cx);
        cx.notify();
    }

    fn work(&mut self, cx: &mut Context<Self>) {
        if self.waiting.is_empty() || self.applying {
            return;
        }
        // Whoever has the preview now sees to the rest when it comes back.
        let Some(mut preview) = self.preview.take() else { return };
        let changes = std::mem::take(&mut self.waiting);
        let (design, round) = (self.design.clone(), self.round);
        let worked = cx.background_spawn(async move {
            guard(|| {
                for change in changes {
                    change(&mut preview);
                }
                preview.refresh(&design);
                let review = Review::new(&preview, &design);
                Ok((preview, review))
            })
        });
        cx.spawn(async move |this, cx| {
            let worked = worked.await;
            let _ = this.update(cx, |this, cx| {
                if this.round != round {
                    return;
                }
                match worked {
                    Ok((preview, review)) => {
                        this.preview = Some(preview);
                        this.look_at(review);
                        this.work(cx);
                    }
                    Err(why) => this.step = Step::Failed(Trouble::new(why)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Ticks or unticks a row, with the devices it cannot do without.
    pub fn tick(&mut self, row: usize, on: bool, cx: &mut Context<Self>) {
        let Some(review) = &self.review else { return };
        let rows = review.with_needs(row, on);
        self.tick_all(rows, on, cx);
    }

    fn tick_all(&mut self, rows: Vec<usize>, on: bool, cx: &mut Context<Self>) {
        self.problem = None;
        let Some(review) = &mut self.review else { return };
        let mut ids = std::collections::HashSet::new();
        for row in rows {
            if let Some(row) = review.rows.get_mut(row) {
                row.on = on;
                ids.insert(row.id.clone());
            }
        }
        review.settle();
        let change = move |preview: &mut Preview| {
            for change in preview.changes.iter_mut().filter(|c| ids.contains(&c.id)) {
                change.on = on;
            }
        };
        match &mut self.preview {
            Some(preview) => {
                change(preview);
                review.totals = preview.totals();
                review.zones = zones(preview, &self.design);
            }
            None => self.waiting.push(Box::new(change)),
        }
        audio::play(Sound::Toggle, cx);
        cx.notify();
    }

    /// Changes how the picture will be added.
    fn place(&mut self, change: impl FnOnce(&mut Placing), cx: &mut Context<Self>) {
        if let Step::Picture(placing) = &mut self.step {
            change(placing);
            audio::play(Sound::Toggle, cx);
            cx.notify();
        }
    }

    /// Puts the picture under the drawing, in the middle of what is there.
    fn add_picture(&mut self, cx: &mut Context<Self>) {
        let Step::Picture(placing) = &self.step else { return };
        let (width, height) = placing.picture.on_canvas();
        let (strength, locked) = (f64::from(placing.strength) / 100., placing.locked);
        let href = placing.picture.href.clone();
        self.problem = None;
        let added = self.session.update(cx, |session, cx| {
            let middle = session
                .bounds()
                .map_or(Point::default(), |b| Point { x: b.x + b.width / 2., y: b.y + b.height / 2. });
            let area = Rect { x: middle.x - width / 2., y: middle.y - height / 2., width, height };
            let mut object = CanvasObject::image(area, href, Id::from(""))?;
            object.locked = locked.then_some(true);
            if let ObjectContent::Image { opacity, .. } = &mut object.content {
                *opacity = (strength < 1.).then_some(strength);
            }
            object.layer_id = session.open_layer()?;
            let id = object.id.clone();
            session
                .edit_large(VersionReason::BeforeImport, "Import", cx, |design| {
                    design.objects.insert(object);
                })
                .then_some(id)
        });
        match added {
            Some(id) => {
                let words = format!("Added {}, under your drawing.", self.name);
                cx.emit(ImportEvent::Imported { shown: vec![id], services: Vec::new(), words: words.into() });
            }
            None => {
                self.problem.get_or_insert("The picture could not be added.".into());
                cx.notify();
            }
        }
    }

    /// Makes the ticked changes, as one step to undo.
    pub fn apply(&mut self, cx: &mut Context<Self>) {
        self.apply_with(None, cx);
    }

    /// Whether it asks what goes in between, and of how many links. Used by tests.
    pub fn asks_for(&self) -> Option<usize> {
        self.asking.as_ref()?.now().map(|(_, count)| *count)
    }

    pub fn choose_way(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(asking) = &mut self.asking {
            asking.chosen = at;
            audio::play(Sound::Select, cx);
            cx.notify();
        }
    }

    /// Takes the answer for this case, and goes on to the next or to the import itself.
    pub fn answer(&mut self, cx: &mut Context<Self>) {
        let Some(mut asking) = self.asking.take() else { return };
        let Some((between, _)) = asking.now() else { return };
        let answers = ways::answers(between);
        let Some(answer) = answers.get(asking.chosen) else { return };
        let given = (between.case, answer.key.to_owned());
        asking.answers.push(given);
        asking.chosen = 0;
        if asking.now().is_some() {
            self.asking = Some(asking);
            audio::play(Sound::Select, cx);
            cx.notify();
        } else {
            self.apply_with(Some(asking.answers), cx);
        }
    }

    fn ask_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some((between, _)) = self.asking.as_ref().and_then(Asking::now) else { return };
        let last = ways::answers(between).len() - 1;
        let chosen = self.asking.as_ref().map_or(0, |a| a.chosen);
        match event.keystroke.key.as_str() {
            "down" | "right" => self.choose_way(if chosen == last { 0 } else { chosen + 1 }, cx),
            "up" | "left" => self.choose_way(chosen.checked_sub(1).unwrap_or(last), cx),
            "enter" if self.ask_focus.is_focused(window) => self.answer(cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// `answers` is what goes in between, once somebody has said.
    fn apply_with(&mut self, answers: Option<Vec<(Case, String)>>, cx: &mut Context<Self>) {
        if matches!(self.step, Step::Picture(_)) {
            return self.add_picture(cx);
        }
        if self.applying || !self.waiting.is_empty() || self.is_idle() {
            return;
        }
        let Some(preview) = self.preview.take() else { return };
        self.applying = true;
        self.problem = None;
        let (design, round) = (self.design.clone(), self.round);
        let unit = settings::length_unit(cx);
        let colours = settings::with(cx, |s| s.cable_colours());
        let paint = colours.clone();
        let applied = cx.background_spawn(async move {
            guard(|| {
                let mut changed = design.clone();
                let applied = preview.apply(&mut changed);
                let cases = match &answers {
                    None => link_questions(&design, &changed),
                    Some(_) => Vec::new(),
                };
                if cases.is_empty() {
                    let answers = answers.as_deref().unwrap_or_default();
                    editor::with_room(&mut changed, |d| {
                        settle_new_links(&design, d, answers);
                        settle_new_cables(&design, d, answers, &applied.plain_cables, &paint, unit);
                    });
                    // A list says nothing of where things stand, as a drawing does.
                    if matches!(preview.source, Source::Table(_))
                        && let Some(next) = editor::in_order(&design, &changed, &applied.devices)
                    {
                        changed = next;
                    }
                }
                Ok((preview, changed, applied, cases, answers.unwrap_or_default()))
            })
        });
        cx.spawn(async move |this, cx| {
            let applied = applied.await;
            let _ = this.update(cx, |this, cx| {
                this.applying = false;
                if this.round != round {
                    return;
                }
                match applied {
                    Ok((preview, _, _, cases, _)) if !cases.is_empty() => {
                        this.preview = Some(preview);
                        this.asking = Some(Asking { cases, chosen: 0, answers: Vec::new() });
                        audio::play(Sound::Open, cx);
                        this.attend = true;
                    }
                    Ok((preview, changed, applied, _, answers)) => {
                        let same = this.session.read(cx).editor().revision() == this.revision;
                        let (mut shown, mut services, mut came) =
                            (Vec::new(), Vec::new(), Default::default());
                        let mut lengths = None;
                        let done = this.session.update(cx, |session, cx| {
                            session.edit_large(VersionReason::BeforeImport, "Import", cx, |design| {
                                let before = design.clone();
                                let mut applied = applied;
                                if same {
                                    *design = changed;
                                } else {
                                    // The design moved on, so the changes are made to it as it is now.
                                    applied = preview.apply(design);
                                    editor::with_room(design, |d| {
                                        settle_new_links(&before, d, &answers);
                                        let plain = &applied.plain_cables;
                                        settle_new_cables(&before, d, &answers, plain, &colours, unit);
                                    });
                                }
                                came = landed(&before, design, applied.updates);
                                lengths = applied.lengths.words();
                                (shown, services) = (applied.devices, applied.services);
                            })
                        });
                        if done {
                            let mut words = summary(&came.0, came.1, true);
                            let open = this.session.read(cx).document().open_names().len();
                            if open > 0
                                && (!services.is_empty() || matches!(preview.source, Source::Table(_)))
                            {
                                let names = super::save::count(open, "name is", "names are");
                                words += &format!(" {names} still open. Lifelines lists them.");
                            }
                            if let Some(lengths) = lengths {
                                words = format!("{words} {lengths}");
                            }
                            let words = words.into();
                            cx.emit(ImportEvent::Imported { shown, services, words });
                        } else {
                            this.problem.get_or_insert("The design already holds all of this.".into());
                            this.preview = Some(preview);
                        }
                    }
                    Err(why) => this.step = Step::Failed(Trouble::new(why)),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn is_idle(&self) -> bool {
        self.review.as_ref().is_none_or(|r| r.totals == Totals::default())
    }

    fn move_cursor(&mut self, by: isize, cx: &mut Context<Self>) {
        let last = self.lines.len().saturating_sub(1);
        let mut to = self.cursor.saturating_add_signed(by).min(last);
        if matches!(self.lines.get(to), Some(Line::Section(_))) {
            // A heading is stepped over, the way the cursor was going.
            to = if by < 0 && to > 0 { to - 1 } else { to + 1 };
        }
        self.cursor = to.min(last);
        self.list.scroll_to_item(self.cursor, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn list_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "up" => self.move_cursor(-1, cx),
            "down" => self.move_cursor(1, cx),
            "pageup" => self.move_cursor(-12, cx),
            "pagedown" => self.move_cursor(12, cx),
            "home" => self.move_cursor(isize::MIN, cx),
            "end" => self.move_cursor(isize::MAX, cx),
            "space" => {
                if let (Some(Line::Row(row)), Some(review)) = (self.lines.get(self.cursor), &self.review) {
                    let (row, on) = (*row, review.rows.get(*row).is_some_and(|r| r.on));
                    self.tick(row, !on, cx);
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Shows only what disagrees with the design.
    pub fn show_conflicts(&mut self, cx: &mut Context<Self>) {
        self.show_only(Show::Only(Group::Conflict), cx);
    }

    fn show_only(&mut self, show: Show, cx: &mut Context<Self>) {
        (self.show, self.cursor) = (show, 0);
        self.arrange();
        self.list.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    pub(super) fn look_for(&mut self, key: String, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Type a device's name"));
        let typed = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => {
                if let Some((fit, _)) = this.offers(cx).0.into_iter().next() {
                    this.settle_match(fit, window, cx);
                }
            }
            _ => {}
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        self.matching = Some(Matching { key, input, _typed: typed });
        cx.notify();
    }

    fn settle_match(&mut self, fit: Fit, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(matching) = self.matching.take() {
            self.list_focus.focus(window, cx);
            match fit {
                Fit::Device(id) => self.match_to(matching.key, Target::Existing(id), cx),
                Fit::Meant(meant) => self.settle_name(matching.key, Some(meant), cx),
            }
        }
    }

    /// Says what a name in a table of services means, everywhere it stands.
    pub fn settle_name(&mut self, key: String, meant: Option<Meant>, cx: &mut Context<Self>) {
        self.with_table(move |table| table.services.answer(&key, meant), cx);
    }

    fn with_table(&mut self, change: impl FnOnce(&mut Table) + Send + 'static, cx: &mut Context<Self>) {
        let change = |preview: &mut Preview| {
            if let Source::Table(table) = &mut preview.source {
                change(table);
            }
        };
        self.adjust(change, cx);
    }

    /// Says which device of the design some output came from.
    pub fn match_to(&mut self, key: String, target: Target, cx: &mut Context<Self>) {
        self.adjust(
            move |preview| {
                if let Source::Output(output) = &mut preview.source {
                    output.choose(&key, target);
                }
            },
            cx,
        );
    }

    /// What fits the words that are typed, and how many there are.
    fn offers(&self, cx: &App) -> (Vec<(Fit, SharedString)>, usize) {
        let Some(matching) = &self.matching else { return (Vec::new(), 0) };
        let typed = matching.input.read(cx).value().trim().to_lowercase();
        if let Some(question) = self.questions().iter().find(|q| q.key == matching.key) {
            let fits = question.offers.iter().filter(|o| o.name.to_lowercase().contains(&typed));
            let all = fits.clone().count();
            let fits = fits.take(OFFERED).map(|o| (Fit::Meant(o.meant.clone()), offered(o)));
            return (fits.collect(), all);
        }
        let named = self.design.devices.iter().filter_map(|d| {
            let name = nexmap_engine::topology::display_name(d);
            let found = typed.is_empty()
                || name.to_lowercase().contains(&typed)
                || d.management_ip.as_deref().is_some_and(|ip| ip.starts_with(&typed));
            found.then(|| (Fit::Device(d.id.clone()), SharedString::from(name.to_owned())))
        });
        let mut named: Vec<_> = named.collect();
        let all = named.len();
        named.truncate(OFFERED);
        (named, all)
    }

    /// Whether Escape was for something inside this window.
    fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.asking.take().is_some() {
            self.list_focus.focus(window, cx);
            cx.notify();
            return true;
        }
        if self.matching.take().is_some() {
            self.list_focus.focus(window, cx);
            cx.notify();
            return true;
        }
        false
    }

    fn render_start(&self, trouble: Option<&Trouble>, window: &Window, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let spark = Signal::of(cx).spark;
        let roomy = window.viewport_size().height > px(700.);
        let ask: [(&str, &str); 6] = [
            ("Neighbours and links", "show cdp neighbors detail"),
            ("Ports, VLANs and speeds", "show interfaces status"),
            ("VLAN names", "show vlan brief"),
            ("Addresses", "show ip interface brief"),
            ("Models and serial numbers", "show inventory"),
            ("All of it", "show running-config"),
        ];
        let reads: [(&str, &str); 6] = [
            ("Spreadsheet", "Excel .xlsx, CSV or TSV: devices, links, ports, cables, services"),
            ("Drawing", "Visio .vsdx, draw.io, GraphML"),
            ("Scan or export", "Nmap XML, NetBox JSON, topology JSON"),
            ("Picture", "PNG, JPG, WebP, GIF or SVG, to draw over"),
            ("Command output", "A .txt or .log from a switch or router"),
            ("Size", "Up to 20 MB"),
        ];
        let table = |title: &'static str, rows: Vec<(&'static str, &'static str)>, code: bool| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().pb_1p5().child(eyebrow(title, cx)))
                .children(rows.into_iter().map(|(name, about)| {
                    div()
                        .flex()
                        .gap_3()
                        .py_1()
                        .border_t_1()
                        .border_color(theme.table_row_border)
                        .text_xs()
                        .line_height(px(18.))
                        .child(div().w(relative(0.42)).flex_none().child(name))
                        .child(if code {
                            mono(about).flex_1().min_w_0()
                        } else {
                            quiet(about, cx).flex_1().min_w_0()
                        })
                }))
        };
        let problem = trouble.map(|t| t.why.clone()).or(self.problem.clone());
        let project = trouble.is_some_and(|t| t.project).then(|| self.path.clone()).flatten();
        let title = if trouble.is_some() { "That could not be imported" } else { "Drop files here" };
        div()
            .size_full()
            .p_5()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .id("import-drop")
                    .debug_selector(|| "import-drop".into())
                    .flex_1()
                    .min_h(px(200.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .border_1()
                    .border_dashed()
                    .border_color(theme.muted_foreground.opacity(0.45))
                    .rounded(theme.radius)
                    .drag_over::<ExternalPaths>(move |el, _, _, _| {
                        el.border_color(spark).bg(spark.opacity(0.06))
                    })
                    .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                        this.take_files(paths.paths().to_vec(), window, cx);
                        cx.stop_propagation();
                    }))
                    .when(roomy || trouble.is_none(), |el| {
                        let picture = if trouble.is_some() { Scene::PathBlocked } else { Scene::DropFile };
                        el.child(scene(picture, if roomy { 170. } else { 110. }, cx))
                    })
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                    .children(problem.map(|why| {
                        div()
                            .id("import-problem")
                            .debug_selector(|| "import-problem".into())
                            .role(Role::Alert)
                            .aria_label(why.clone())
                            .max_w(px(480.))
                            .text_center()
                            .text_sm()
                            .text_color(if trouble.is_some() {
                                theme.muted_foreground
                            } else {
                                Tone::Bad.colour(cx)
                            })
                            .child(why)
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .children(project.map(|path| {
                                Button::new("import-open-project")
                                    .primary()
                                    .label("Open the project")
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.emit(ImportEvent::OpenProject(path.clone()));
                                    }))
                            }))
                            .child(
                                Button::new("import-choose")
                                    .track_focus(&self.first)
                                    .map(|b| {
                                        if trouble.is_some_and(|t| t.project) {
                                            b.outline()
                                        } else {
                                            b.primary()
                                        }
                                    })
                                    .icon(icon(Icon::FolderOpen).size(px(15.)))
                                    .label(if trouble.is_some() {
                                        "Choose another file"
                                    } else {
                                        "Choose a file"
                                    })
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.choose_file(window, cx)),
                                    ),
                            )
                            .child(
                                Button::new("import-paste")
                                    .outline()
                                    .icon(icon(Icon::Paste).size(px(15.)))
                                    .label("Paste what you copied")
                                    .on_click(cx.listener(|this, _, window, cx| this.paste(window, cx))),
                            ),
                    )
                    .child(quiet(
                        "Nothing in your design changes until you have seen what would be added.",
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap_8()
                    .child(table("What it reads", reads.to_vec(), false))
                    .child(table("Ask a switch, then paste", ask.to_vec(), true)),
            )
    }

    fn render_controls(&self, cx: &mut Context<Self>) -> Div {
        let Some(review) = &self.review else { return div() };
        let mut out = div().p_4().flex().flex_col().gap_5();
        out = out.child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(icon(source_icon(review.format)).size(px(18.)).flex_none())
                .child(
                    div()
                        .min_w_0()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .truncate()
                                .child(self.name.clone()),
                        )
                        .child(quiet(review.format.label(), cx)),
                ),
        );
        // Said at the top, as whoever misses a column has to match it before the import.
        if let Controls::Table { unused, .. } = &review.controls
            && !unused.is_empty()
        {
            let named: Vec<&str> = unused.iter().take(12).map(String::as_str).collect();
            let words = format!("{}: {}", not_used(unused.len()), named.join(", "));
            out = out.child(div().debug_selector(|| "import-unused".into()).child(notes(
                Tone::Warning,
                [SharedString::from(words)],
                cx,
            )));
        }
        let questions = self.questions();
        if !questions.is_empty() {
            out = out.child(self.render_questions(questions, cx));
        }
        // A row that brings another number than it asks for is said before anything else.
        if review.amounts > 0 {
            out = out.child(self.render_notes(review, cx));
        }
        out = match &review.controls {
            Controls::None => out,
            Controls::Table {
                kind,
                sheets,
                sheet,
                first,
                heading_row,
                headings,
                columns,
                blank_repeats,
                ..
            } => {
                let kinds = [
                    (TableKind::Devices, "Devices"),
                    (TableKind::Links, "Links"),
                    (TableKind::Ports, "Ports"),
                    (TableKind::Cables, "Cables"),
                    (TableKind::Subnets, "Subnets"),
                    (TableKind::Vlans, "VLANs"),
                    (TableKind::Services, "Services"),
                ];
                let this = cx.entity().downgrade();
                let choose = move |kind: TableKind, _: &mut Window, cx: &mut App| {
                    let _ = this.update(cx, |this, cx| this.read_as(kind, cx));
                };
                out.child(
                    div().flex().flex_col().gap_1p5().child(eyebrow("Each row is one of your", cx)).child(
                        segments("import-kind", "What the rows are", &kinds, *kind, cx, choose).flex_wrap(),
                    ),
                )
                .when(sheets.len() > 1, |el| el.child(self.render_sheets(sheets, *sheet, cx)))
                .child(self.render_heading_row(first, *heading_row, cx))
                .child(self.render_columns(headings, columns, cx))
                .children(blank_repeats.map(|on| self.render_blanks(on, cx)))
            }
            Controls::Drawing { pages, stencils, with_notes } => {
                let this = cx.entity().downgrade();
                out.child(self.render_pages(pages, cx)).child(self.render_stencils(stencils, cx)).child(
                    toggle("import-notes", "Frames and loose text", *with_notes, cx, move |on, _, cx| {
                        let _ = this.update(cx, |this, cx| {
                            this.adjust(
                                move |preview| {
                                    if let Source::Drawing(drawing) = &mut preview.source {
                                        drawing.with_notes = on;
                                    }
                                },
                                cx,
                            );
                        });
                    }),
                )
            }
            Controls::Output { commands, speakers } => out
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(eyebrow("Found", cx))
                        .child(quiet(first_capital(&commands.join(", ")), cx)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(eyebrow("Which device is which", cx))
                        .children(speakers.iter().take(SPEAKERS).map(|s| self.render_speaker(s, cx)))
                        .when(speakers.len() > SPEAKERS, |el| {
                            let more = count(speakers.len() - SPEAKERS, "more device", "more devices");
                            el.child(quiet(format!("And {more}, matched by name."), cx))
                        }),
                ),
        };
        if !review.withheld.is_empty() {
            let this = cx.entity().downgrade();
            out = out.child(secrets::list(&review.withheld, cx, move |id, keep, _, cx| {
                let id = id.to_owned();
                let _ = this.update(cx, |this, cx| this.keep_secret(id, keep, cx));
            }));
        }
        if review.amounts > 0 { out } else { out.child(self.render_notes(review, cx)) }
    }

    fn render_notes(&self, review: &Review, cx: &mut Context<Self>) -> Div {
        let left_out = match review.skipped {
            0 => "Left out".to_owned(),
            n => format!("Left out ({n})"),
        };
        let part = |title: String, about: Div, cx: &App| {
            div().flex().flex_col().gap_2().child(eyebrow(title, cx)).child(about)
        };
        let listed = |all: &[SharedString], cx: &App| notes(Tone::Warning, all.iter().take(100).cloned(), cx);
        let is_plain = review.left_out.is_empty() && review.notes.is_empty();
        div()
            .flex()
            .flex_col()
            .gap_5()
            .when(is_plain, |el| {
                el.child(part(left_out.clone(), quiet("None. Everything in it was read.", cx), cx))
            })
            .when(!review.left_out.is_empty(), |el| {
                let ports = review.missing_ports.is_some() && !review.rows.is_empty();
                let part = part(left_out, listed(&review.left_out, cx), cx);
                el.child(part.when(ports, |el| el.child(self.ways_to_ports(cx))))
            })
            .when(!review.notes.is_empty(), |el| {
                el.child(part("Worth knowing".into(), listed(&review.notes, cx), cx))
            })
    }

    /// Lets in what looks like a password, or leaves it out again.
    pub fn keep_secret(&mut self, id: String, keep: bool, cx: &mut Context<Self>) {
        audio::play(Sound::Toggle, cx);
        self.adjust(move |preview| preview.keep(&id, keep), cx);
    }

    /// Takes the rows of the table to be something else.
    pub fn read_as(&mut self, kind: TableKind, cx: &mut Context<Self>) {
        self.adjust(
            move |preview| {
                if let Source::Table(table) = &mut preview.source {
                    table.set_kind(kind);
                }
            },
            cx,
        );
    }

    /// Takes another of the first rows for the headings.
    pub fn set_heading_row(&mut self, row: usize, cx: &mut Context<Self>) {
        self.adjust(
            move |preview| {
                if let Source::Table(table) = &mut preview.source {
                    table.set_heading_row(row);
                }
            },
            cx,
        );
    }

    /// Reads another sheet of the workbook.
    pub fn set_sheet(&mut self, sheet: usize, cx: &mut Context<Self>) {
        self.with_table(move |table| table.set_sheet(sheet), cx);
    }

    fn render_sheets(&self, sheets: &[SharedString], sheet: usize, cx: &Context<Self>) -> Div {
        let picks: Vec<(usize, SharedString)> = sheets.iter().cloned().enumerate().collect();
        let this = cx.entity().downgrade();
        let choose = move |sheet: usize, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| this.set_sheet(sheet, cx));
        };
        div().flex().flex_col().gap_1p5().child(eyebrow("The sheet", cx)).child(menu(
            "import-sheet",
            "The sheet that is read",
            &sheet,
            picks,
            choose,
        ))
    }

    /// Takes a blank "Runs on" for that of the row above, or for not known.
    pub fn repeat_blanks(&mut self, on: bool, cx: &mut Context<Self>) {
        self.with_table(move |table| table.services.blank_repeats = on, cx);
    }

    fn render_blanks(&self, on: bool, cx: &Context<Self>) -> Div {
        let this = cx.entity().downgrade();
        let change = move |on, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| this.repeat_blanks(on, cx));
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(toggle("import-blanks", "Blank means as above", on, cx, change))
            .child(quiet("Some rows do not say what the service runs on.", cx))
    }

    pub fn questions(&self) -> &[Question] {
        match self.review.as_ref().map(|r| &r.controls) {
            Some(Controls::Table { questions, .. }) => questions,
            _ => &[],
        }
    }

    /// What only the person knows. Nothing waits for it: until then a name stays a name.
    fn render_questions(&self, questions: &[Question], cx: &mut Context<Self>) -> Div {
        let open = questions.iter().filter(|q| q.answer.is_none()).count();
        let words = match open {
            0 => "All of it has an answer.".to_owned(),
            _ => "Answer what you know. What stays open comes in by its name, and Lifelines lists it for later."
                .to_owned(),
        };
        let title = match open {
            0 => "What only you know".to_owned(),
            n => format!("What only you know ({n} open)"),
        };
        div()
            .debug_selector(|| "import-questions".into())
            .flex()
            .flex_col()
            .gap_3()
            .child(div().flex().flex_col().gap_1().child(eyebrow(title, cx)).child(quiet(words, cx)))
            .children(questions.iter().take(ASKED).map(|q| self.render_question(q, cx)))
            .when(questions.len() > ASKED, |el| {
                el.child(quiet(format!("And {} more after these.", questions.len() - ASKED), cx))
            })
    }

    fn render_question(&self, question: &Question, cx: &mut Context<Self>) -> Div {
        #[derive(Clone, PartialEq)]
        enum To {
            Meant(Option<Meant>),
            Search,
        }
        let mut picks: Vec<(To, SharedString)> = Vec::new();
        let mut pick = |meant: Meant, words: SharedString| picks.push((To::Meant(Some(meant)), words));
        let (near, others) = question.offers.split_at(question.near.min(question.offers.len()));
        let is_short = others.len() <= LISTED;
        if question.asked == Asked::Together {
            pick(Meant::Both, "Both are needed".into());
            pick(Meant::OneIsEnough, "One of them is enough".into());
        } else if matches!(question.asked, Asked::Scale | Asked::Step) {
            for offer in near {
                pick(offer.meant.clone(), offered(offer));
            }
            pick(Meant::LeaveOut, "No order, only the words".into());
        } else {
            for offer in near {
                pick(offer.meant.clone(), offered(offer));
            }
            if question.asked == Asked::Need {
                pick(Meant::NewService, "A new service".into());
            }
            pick(Meant::NewMachine, "A new machine".into());
            pick(Meant::LeaveOut, "Leave it out".into());
            // One that was found by typing is shown as well.
            let chosen = |o: &&Offer| is_short || question.answer.as_ref() == Some(&o.meant);
            for offer in others.iter().filter(chosen) {
                pick(offer.meant.clone(), offered(offer));
            }
            if !is_short {
                picks.push((To::Search, "Find something else…".into()));
            }
        }
        // Words such as "high" say it by themselves, so there is nothing to ask again.
        if question.answer.is_some() && question.asked != Asked::Scale {
            picks.push((To::Meant(None), "Ask again".into()));
        }
        let (this, own) = (cx.entity().downgrade(), question.key.clone());
        let choose = move |to: To, window: &mut Window, cx: &mut App| {
            let own = own.clone();
            let _ = this.update(cx, |this, cx| match to {
                To::Meant(meant) => this.settle_name(own, meant, cx),
                To::Search => this.look_for(own, window, cx),
            });
        };
        let name = match question.asked {
            Asked::Together => format!("{} and the like", question.name),
            _ => question.name.clone(),
        };
        // The likeliest is one press away, and is never taken without it.
        let is_open = question.answer.is_none();
        let is_two = question.asked == Asked::Together;
        let likely: Vec<(Meant, SharedString, SharedString)> = match (is_open, is_two) {
            (false, _) => Vec::new(),
            (true, true) => vec![
                (Meant::Both, "Both are needed".into(), "Each of them, wherever it is written so".into()),
                (Meant::OneIsEnough, "One is enough".into(), "Either, wherever it is written so".into()),
            ],
            (true, false) => {
                let one = |o: &Offer| (o.meant.clone(), o.name.clone().into(), offered(o));
                near.iter().take(if question.asked == Asked::Step { 3 } else { 2 }).map(one).collect()
            }
        };
        let likely = likely.into_iter().map(|(meant, name, about)| {
            let own = question.key.clone();
            let id = format!("{own} {name}");
            Button::new(key("likely", &id))
                .debug_selector(move || format!("likely-{id}"))
                .outline()
                .small()
                .max_w_full()
                .label(name)
                .tooltip(about)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settle_name(own.clone(), Some(meant.clone()), cx);
                }))
        });
        let place = match question.asked {
            Asked::Scale => "Priority, after a power cut".to_owned(),
            Asked::Step => format!("{}, after a power cut", question.place()),
            _ => question.place(),
        };
        let others = (!is_open || !is_two).then(|| {
            div().flex_1().min_w(px(120.)).child(menu(
                key("question", &question.key),
                format!("{name} is"),
                &To::Meant(question.answer.clone()),
                picks,
                choose,
            ))
        });
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap_2()
                    .child(mono(name.clone()).min_w_0().truncate())
                    .child(quiet(place, cx).flex_none()),
            )
            .child(div().flex().flex_wrap().gap_1p5().children(likely).children(others))
            .children(self.render_search(&question.key, cx))
    }

    fn render_heading_row(&self, first: &[(usize, SharedString)], row: usize, cx: &Context<Self>) -> Div {
        let picks = first.to_vec();
        let this = cx.entity().downgrade();
        let choose = move |row: usize, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| this.set_heading_row(row, cx));
        };
        let above = match row {
            0 => None,
            1 => Some("The line above it is left out.".to_owned()),
            n => Some(format!("The {n} lines above it are left out.")),
        };
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(eyebrow("The names of the columns are in", cx))
            .child(menu("import-heading-row", "The line with the names of the columns", &row, picks, choose))
            .children(above.map(|words| quiet(words, cx)))
    }

    /// Reads a field from another column, or from none.
    pub fn set_column(&mut self, field: Field, column: Option<usize>, cx: &mut Context<Self>) {
        self.adjust(
            move |preview| {
                if let Source::Table(table) = &mut preview.source {
                    table.set_column(field, column);
                }
            },
            cx,
        );
    }

    fn render_columns(
        &self,
        headings: &[SharedString],
        columns: &[super::review::Column],
        cx: &Context<Self>,
    ) -> Div {
        let bad = Tone::Bad.colour(cx);
        div().flex().flex_col().gap_2().child(eyebrow("Match the columns", cx)).children(columns.iter().map(
            |column| {
                let mut picks: Vec<(Option<usize>, SharedString)> = vec![(None, "None".into())];
                picks.extend(headings.iter().enumerate().map(|(i, h)| (Some(i), h.clone())));
                let (this, field) = (cx.entity().downgrade(), column.field);
                let choose = move |to: Option<usize>, _: &mut Window, cx: &mut App| {
                    let _ = this.update(cx, |this, cx| this.set_column(field, to, cx));
                };
                div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .child(
                        div()
                            .w(px(92.))
                            .flex_none()
                            .pt(px(4.))
                            .text_xs()
                            .when(column.missing, |el| el.text_color(bad))
                            .child(column.field.label()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(menu(
                                key("column", column.field.label()),
                                format!("Column for {}", column.field.label()),
                                &column.column,
                                picks,
                                choose,
                            ))
                            .when(!column.sample.is_empty(), |el| {
                                el.child(
                                    mono(column.sample.clone())
                                        .pt(px(2.))
                                        .text_size(px(10.5))
                                        .truncate()
                                        .text_color(cx.theme().muted_foreground),
                                )
                            })
                            .when(column.missing, |el| {
                                el.child(
                                    div().pt(px(2.)).text_xs().text_color(bad).child("Every row needs this."),
                                )
                            }),
                    )
            },
        ))
    }

    fn render_pages(&self, pages: &[super::review::PageCard], cx: &Context<Self>) -> Div {
        let theme = cx.theme();
        let (ink, edge, ring) = (theme.foreground, theme.muted_foreground, theme.ring);
        div().flex().flex_col().gap_2().child(eyebrow("Pages", cx)).child(
            div().flex().flex_wrap().gap_2().children(pages.iter().enumerate().map(|(i, page)| {
                let (on, map) = (page.on, self.maps.get(i).cloned());
                let about = format!(
                    "{}, {}",
                    count(page.shapes, "shape", "shapes"),
                    count(page.links, "link", "links")
                );
                div()
                    .id(("import-page", i))
                    .debug_selector(move || format!("import-page-{i}"))
                    .role(Role::CheckBox)
                    .aria_label(format!("{}, {about}", page.name))
                    .aria_toggled(if on { Toggled::True } else { Toggled::False })
                    .tab_index(0)
                    .w(px(120.))
                    .p_2()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .rounded(theme.radius)
                    .border_1()
                    .border_color(if on { ink } else { theme.border })
                    .cursor_pointer()
                    .hover(|el| el.bg(theme.muted))
                    .focus_visible(|el| el.border_color(ring).border_2())
                    .children(map.map(|map| {
                        canvas(
                            |_, _, _| (),
                            move |bounds, (), window, _| paint_map(&map, on, ink, edge, bounds, window),
                        )
                        .w_full()
                        .h(px(64.))
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(tick_box(on, cx))
                            .child(div().min_w_0().truncate().text_xs().child(page.name.clone())),
                    )
                    .child(quiet(about, cx).text_size(px(10.5)))
                    .on_click(cx.listener(move |this, _, _, cx| this.choose_page(i, !on, cx)))
            })),
        )
    }

    /// Brings a page of a drawing in, or leaves it out.
    pub fn choose_page(&mut self, page: usize, on: bool, cx: &mut Context<Self>) {
        self.adjust(
            move |preview| {
                if let Source::Drawing(drawing) = &mut preview.source {
                    if on {
                        drawing.chosen_pages.insert(page);
                    } else {
                        drawing.chosen_pages.remove(&page);
                    }
                }
            },
            cx,
        );
    }

    fn render_stencils(&self, stencils: &[super::review::Stencil], cx: &Context<Self>) -> Div {
        let list = div().flex().flex_col().gap_2().child(eyebrow("What the shapes are", cx));
        if stencils.is_empty() {
            return list.child(quiet("Tick a page to see what is on it.", cx));
        }
        list.children(stencils.iter().take(200).map(|stencil| {
            let mut picks: Vec<(Option<StencilChoice>, SharedString)> = vec![
                (None, if stencil.guess.is_empty() { "As it looks".into() } else { stencil.guess.clone() }),
                (Some(StencilChoice::LeaveOut), "Leave out".into()),
            ];
            picks.extend(
                DeviceType::ALL.iter().map(|t| (Some(StencilChoice::As(t.clone())), t.label().into())),
            );
            let (this, name) = (cx.entity().downgrade(), stencil.key.clone());
            let choose = move |to: Option<StencilChoice>, _: &mut Window, cx: &mut App| {
                let name = name.clone();
                let _ = this.update(cx, |this, cx| {
                    this.adjust(
                        move |preview| {
                            if let Source::Drawing(drawing) = &mut preview.source {
                                match to {
                                    Some(choice) => drawing.stencils.insert(name, choice),
                                    None => drawing.stencils.remove(&name),
                                };
                            }
                        },
                        cx,
                    );
                });
            };
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1p5()
                                .when(!stencil.known, |el| {
                                    el.child(
                                        div()
                                            .size(px(5.))
                                            .flex_none()
                                            .rounded_full()
                                            .bg(Tone::Warning.colour(cx)),
                                    )
                                })
                                .child(div().min_w_0().truncate().text_xs().child(stencil.name.clone())),
                        )
                        .child(quiet(stencil.about.clone(), cx).truncate()),
                )
                .child(div().w(px(112.)).flex_none().child(menu(
                    key("stencil", &stencil.key),
                    format!("{} is", stencil.name),
                    &stencil.choice,
                    picks,
                    choose,
                )))
        }))
    }

    fn render_speaker(&self, speaker: &super::review::Speaker, cx: &mut Context<Self>) -> Div {
        #[derive(Clone, PartialEq)]
        enum To {
            Device(Target),
            Search,
        }
        let theme = cx.theme();
        let unclear = speaker.found.is_unclear();
        let mut picks: Vec<(To, SharedString)> = Vec::new();
        if unclear {
            picks.push((To::Device(Target::LeaveOut), "Choose a device".into()));
        }
        picks.extend(
            speaker
                .candidates
                .iter()
                .map(|(id, name)| (To::Device(Target::Existing(id.clone())), name.clone())),
        );
        picks.push((To::Device(Target::New), "A new device".into()));
        if !unclear {
            picks.push((To::Device(Target::LeaveOut), "Leave out".into()));
        }
        if !self.design.devices.is_empty() {
            picks.push((To::Search, "Find another device…".into()));
        }
        let (this, name) = (cx.entity().downgrade(), speaker.key.clone());
        let choose = move |to: To, window: &mut Window, cx: &mut App| {
            let name = name.clone();
            let _ = this.update(cx, |this, cx| match to {
                To::Device(target) => this.match_to(name, target, cx),
                To::Search => this.look_for(name, window, cx),
            });
        };
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(mono(speaker.name.clone()).flex_1().min_w_0().truncate())
                    .child(icon(Icon::ArrowRight).size(px(12.)).text_color(theme.muted_foreground))
                    .child(div().w(px(136.)).flex_none().child(menu(
                        key("speaker", &speaker.key),
                        format!("{} is", speaker.name),
                        &To::Device(speaker.found.target.clone()),
                        picks,
                        choose,
                    ))),
            )
            .child(quiet(speaker.how, cx).when(unclear, |el| el.text_color(Tone::Warning.colour(cx))))
            .children(self.render_search(&speaker.key, cx))
    }

    /// Where something is looked for by name, under what it is looked for.
    fn render_search(&self, own: &str, cx: &mut Context<Self>) -> Option<Div> {
        let matching = self.matching.as_ref().filter(|m| m.key == own)?;
        let theme = cx.theme();
        let (offered, all) = self.offers(cx);
        let more = crate::ui::cut_short(offered.len(), all);
        Some(
            div()
                .p_2()
                .flex()
                .flex_col()
                .gap_1()
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .child(TextField::new(&matching.input).small().aria_label("Find it by its name"))
                .children(offered.into_iter().enumerate().map(|(i, (fit, name))| {
                    div()
                        .id(("offer", i))
                        .role(Role::Button)
                        .aria_label(name.clone())
                        .tab_index(0)
                        .px_2()
                        .py_1()
                        .rounded(px(3.))
                        .border_1()
                        .border_color(transparent_black())
                        .cursor_pointer()
                        .hover(|el| el.bg(theme.muted))
                        .focus_visible(|el| el.border_color(theme.ring))
                        .child(mono(name))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.settle_match(fit.clone(), window, cx);
                        }))
                }))
                .children(more.map(|words| quiet(words, cx).px_2())),
        )
    }

    fn render_list(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let Some(review) = &self.review else { return div() };
        let theme = cx.theme();
        let ring = self.list_focus.is_focused(window) && window.last_input_was_keyboard();
        let groups = [
            (Show::All, "All", review.rows.len()),
            (Show::Only(Group::New), "New", review.count(Group::New)),
            (Show::Only(Group::Changed), "Changed", review.count(Group::Changed)),
            (Show::Only(Group::Conflict), "Conflicts", review.count(Group::Conflict)),
        ];
        let mark = Mark::new("mark");
        let look = MarkLook { corners: px(4.), ..MarkLook::line(theme.muted) };
        let tabs = groups.into_iter().map(|(show, name, many)| {
            let on = self.show == show;
            div()
                .id(key("import-show", name))
                .debug_selector(move || format!("import-show-{name}"))
                .role(Role::Tab)
                .aria_label(format!("{name}, {many}"))
                .aria_selected(on)
                .tab_index(0)
                .flex()
                .items_center()
                .gap_1p5()
                .h(px(28.))
                .px_2()
                .rounded(px(4.))
                .border_1()
                .border_color(transparent_black())
                .cursor_pointer()
                .text_sm()
                .text_color(if on { theme.foreground } else { theme.muted_foreground })
                .when(on, |el| el.font_weight(FontWeight::MEDIUM))
                .hover(|el| el.text_color(theme.foreground))
                .focus_visible(|el| el.border_color(theme.ring))
                .children(on.then(|| mark.here(name)))
                .child(name)
                .child(mono(many.to_string()).text_color(theme.muted_foreground))
                .on_click(cx.listener(move |this, _, _, cx| this.show_only(show, cx)))
        });
        // A conflict replaces something that was typed, so it is never ticked along
        // with the rest: only where conflicts are all that is showing.
        let shown: Vec<usize> = self
            .lines
            .iter()
            .filter_map(|l| if let Line::Row(i) = l { Some(*i) } else { None })
            .filter(|i| self.show != Show::All || review.rows[*i].group != Group::Conflict)
            .collect();
        let every = !shown.is_empty() && shown.iter().all(|i| review.rows[*i].on);
        let head = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .h(px(44.))
            .px_3()
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .id("import-groups")
                    .role(Role::TabList)
                    .flex()
                    .gap_1()
                    .child(mark.under(look))
                    .children(tabs),
            )
            .child(div().flex_1())
            .child(
                Button::new("import-all")
                    .ghost()
                    .small()
                    .label(if every { "Untick all" } else { "Tick all" })
                    .disabled(shown.is_empty())
                    .on_click(cx.listener(move |this, _, _, cx| this.tick_all(shown.clone(), !every, cx))),
            );
        if self.lines.is_empty() {
            if let Some(missing) = review.missing_ports.filter(|_| self.show == Show::All) {
                return div().size_full().flex().flex_col().child(head).child(self.offer_ports(missing, cx));
            }
            let unmatched = matches!(&review.controls, Controls::Table { columns, .. } if columns.iter().any(|c| c.missing));
            let (picture, title, hint): (_, _, SharedString) =
                match (self.show, review.left_out.first().or(review.notes.first())) {
                    (Show::All, _) if unmatched => (
                        Scene::NoLinks,
                        "Match the columns first",
                        "Say on the left which column holds what.".into(),
                    ),
                    (Show::All, Some(note)) => (Scene::NoMatches, "Nothing to add", note.clone()),
                    (Show::All, None) => (
                        Scene::AllClear,
                        "Nothing new in it",
                        "Your design already holds all of this.".into(),
                    ),
                    (Show::Only(Group::Conflict), _) => {
                        (Scene::AllClear, "No conflicts", "Nothing in it disagrees with your design.".into())
                    }
                    (Show::Only(_), _) => {
                        (Scene::NoMatches, "None of these", "Look under another heading.".into())
                    }
                };
            return div()
                .size_full()
                .flex()
                .flex_col()
                .child(head)
                .child(nothing(picture, title, hint, cx).flex_1());
        }
        let warn = self.show == Show::Only(Group::Conflict);
        let additions =
            review.rows.iter().any(|r| r.group == Group::Conflict && r.about.is_some() && r.from.is_none());
        let this = cx.entity().downgrade();
        let lines = self.lines.clone();
        let list = uniform_list("import-rows", lines.len(), move |range, window, cx| {
            let wide = window.viewport_size().width >= px(1000.);
            let Some(this) = this.upgrade() else { return Vec::new() };
            let view = this.read(cx);
            let Some(review) = &view.review else { return Vec::new() };
            range
                .filter_map(|at| {
                    Some(render_line(at, *lines.get(at)?, review, at == view.cursor && ring, wide, &this, cx))
                })
                .collect()
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(head)
            .when(warn, |el| {
                el.child(
                    div().flex_none().px_4().py_2().border_b_1().border_color(theme.border).child(quiet(
                        if additions {
                            "Your design has a device of that name already. Tick one to add it as a second one."
                        } else {
                            "Your design says something else. Tick one to replace what is there."
                        },
                        cx,
                    )),
                )
            })
            .child(
                div()
                    .id("import-list")
                    .debug_selector(|| "import-list".into())
                    .role(Role::ListBox)
                    .aria_label("Changes. Arrow keys move, space ticks.")
                    .track_focus(&self.list_focus)
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| this.list_key(event, cx)))
                    .flex_1()
                    .min_h_0()
                    .child(scrolls(list, &self.list)),
            )
    }

    /// A list of cables names ports that the devices do not have.
    fn offer_ports(&self, missing: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let cables = count(missing, "cable goes", "cables go");
        nothing(
            Scene::NoLinks,
            "The ports are not there yet",
            format!(
                "{cables} to ports that your devices do not have yet. Links are lines on the diagram and keep \
                 the numbers of the ports. Cables are for racks, and need the ports."
            ),
            cx,
        )
        .flex_1()
        .child(self.ways_to_ports(cx).pt_4())
    }

    /// Both ways out, in one press each. What suits the design comes first.
    fn ways_to_ports(&self, cx: &mut Context<Self>) -> Div {
        let racked = self.design.devices.iter().any(|d| d.rack_id.is_some());
        let ports = Button::new("import-make-ports")
            .debug_selector(|| "import-make-ports".into())
            .small()
            .map(|b| if racked { b.primary() } else { b.outline() })
            .label("Make the ports")
            .on_click(cx.listener(|this, _, window, cx| {
                this.list_focus.focus(window, cx);
                this.make_ports(cx);
            }));
        let links = Button::new("import-as-links")
            .debug_selector(|| "import-as-links".into())
            .small()
            .map(|b| if racked { b.outline() } else { b.primary() })
            .label("Take them as links")
            .on_click(cx.listener(|this, _, window, cx| {
                this.list_focus.focus(window, cx);
                this.read_as(TableKind::Links, cx);
            }));
        let ways = if racked { [ports, links] } else { [links, ports] };
        div().flex().flex_wrap().gap_2().children(ways)
    }

    /// Makes the ports that a list of cables names.
    pub fn make_ports(&mut self, cx: &mut Context<Self>) {
        self.adjust(
            |preview| {
                if let Source::Table(table) = &mut preview.source {
                    table.make_ports = true;
                }
            },
            cx,
        );
    }

    fn render_picture(&self, placing: &Placing, window: &Window, cx: &mut Context<Self>) -> Div {
        let wide = window.viewport_size().width >= px(1000.);
        let picture = &placing.picture;
        let (width, height) = picture.on_canvas();
        let (this, lock) = (cx.entity().downgrade(), cx.entity().downgrade());
        let strengths = [(25, "Faint"), (50, "Half"), (75, "Strong"), (100, "Solid")];
        let choose = move |strength: u8, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| this.place(|p| p.strength = strength, cx));
        };
        let fact = |name: &'static str, value: String| {
            div().flex().justify_between().gap_3().child(quiet(name, cx)).child(mono(value))
        };
        let controls = div()
            .p_4()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div().flex().items_center().gap_3().child(icon(Icon::Image).size(px(18.)).flex_none()).child(
                    div()
                        .min_w_0()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .truncate()
                                .child(self.name.clone()),
                        )
                        .child(quiet("A picture to draw over", cx)),
                ),
            )
            .child(div().flex().flex_col().gap_1p5().child(eyebrow("Strength", cx)).child(segments(
                "picture-strength",
                "Strength",
                &strengths,
                placing.strength,
                cx,
                choose,
            )))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(toggle(
                        "picture-lock",
                        "Lock it in place",
                        placing.locked,
                        cx,
                        move |on, _, cx| {
                            let _ = lock.update(cx, |this, cx| this.place(|p| p.locked = on, cx));
                        },
                    ))
                    .child(quiet("A locked picture stays put while you draw over it.", cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(eyebrow("Size", cx))
                    .child(fact("Picture", format!("{:.0} × {:.0}", picture.width, picture.height)))
                    .child(fact("On the drawing", format!("{width:.0} × {height:.0}"))),
            )
            .when(!picture.notes.is_empty(), |el| {
                el.child(notes(Tone::Info, picture.notes.iter().map(|n| SharedString::from(n.clone())), cx))
            });
        div()
            .size_full()
            .flex()
            .child(
                div()
                    .id("picture-controls")
                    .w(px(if wide { 316. } else { 276. }))
                    .flex_none()
                    .h_full()
                    .border_r_1()
                    .border_color(cx.theme().border)
                    .child(div().size_full().overflow_y_scrollbar().child(controls)),
            )
            .child(
                div()
                    .id("picture-preview")
                    .debug_selector(|| "picture-preview".into())
                    .role(Role::Image)
                    .aria_label(self.name.clone())
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .p_6()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(cx.theme().muted)
                    .children(placing.image.clone().map(|image| {
                        img(image)
                            .size_full()
                            .object_fit(ObjectFit::Contain)
                            .opacity(f32::from(placing.strength) / 100.)
                    })),
            )
    }

    /// The question: why, how many links it is about, and the answers.
    fn render_asking(&self, asking: &Asking, cx: &mut Context<Self>) -> Option<Div> {
        let (between, count) = asking.now()?;
        let this = cx.entity().downgrade();
        let choose = move |at: usize, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| this.choose_way(at, cx));
        };
        let cables = self.review.as_ref().is_some_and(|r| r.totals.cables > 0);
        let (one, many) = if cables { ("cable", "cables") } else { ("link", "links") };
        let about = match count {
            1 => format!("One new {one} takes something in between."),
            n => format!("{n} new {many} take something in between. The answer is for all of them."),
        };
        let step = (asking.cases.len() > 1)
            .then(|| format!("Question {} of {}", asking.answers.len() + 1, asking.cases.len()));
        let card = div()
            .id("import-question")
            .track_focus(&self.ask_focus)
            .on_key_down(cx.listener(Self::ask_key))
            .w_full()
            .max_w(px(520.))
            .flex()
            .flex_col()
            .gap_3()
            .children(step.map(|step| eyebrow(step, cx)))
            .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(about))
            .child(div().text_sm().child(between.why()))
            .child(ways::list("import-way", &ways::answers(between), asking.chosen, choose, cx))
            .child(quiet(
                format!("You can change it for each {one} later. The checks list what is left as it is."),
                cx,
            ));
        Some(
            div().size_full().child(
                div()
                    .size_full()
                    .overflow_y_scrollbar()
                    .child(div().w_full().p_6().flex().justify_center().child(card)),
            ),
        )
    }

    fn render_footer(&self, cx: &mut Context<Self>) -> Div {
        let row = div().w_full().flex().items_center().gap_2();
        if let Some(asking) = &self.asking {
            let last = asking.answers.len() + 1 >= asking.cases.len();
            return row
                .child(div().flex_1())
                .child(
                    Button::new("import-question-back")
                        .debug_selector(|| "import-question-back".into())
                        .outline()
                        .label("Back")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.step_back(window, cx);
                        })),
                )
                .child(
                    Button::new("import-question-go")
                        .debug_selector(|| "import-question-go".into())
                        .primary()
                        .label(if last { "Import" } else { "Next" })
                        .on_click(cx.listener(|this, _, _, cx| this.answer(cx))),
                );
        }
        let placing = matches!(self.step, Step::Picture(_));
        let reviewing = placing || matches!(self.step, Step::Review);
        let words = match (&self.problem, &self.review) {
            _ if self.applying => quiet("Making the changes", cx),
            (Some(problem), Some(_)) => quiet(problem.clone(), cx).text_color(Tone::Bad.colour(cx)),
            (Some(problem), None) if self.picture().is_some() => {
                quiet(problem.clone(), cx).text_color(Tone::Bad.colour(cx))
            }
            (_, Some(review)) if review.rows.is_empty() => quiet("There is nothing to import.", cx),
            (_, Some(review)) => {
                let mut sum = summary(&review.totals, review.zones, false);
                if let Controls::Table { unused, .. } = &review.controls
                    && !unused.is_empty()
                {
                    sum += &format!(" {}.", not_used(unused.len()));
                }
                let open = self.questions().iter().filter(|q| q.answer.is_none()).count();
                if open > 0 {
                    let open = super::save::count(open, "question is", "questions are");
                    sum += &format!(" {open} still open.");
                }
                let words = review.doubles().map_or(sum.clone(), |doubles| format!("{sum} {doubles}"));
                quiet(words, cx).text_color(cx.theme().foreground)
            }
            _ => quiet("", cx),
        };
        let busy = self.applying || self.preview.is_none();
        row.child(
            div()
                .id("import-summary")
                .debug_selector(|| "import-summary".into())
                .role(Role::Status)
                .flex_1()
                .min_w_0()
                .child(words.text_sm()),
        )
        .when(self.later > 0 && !self.applying, |el| {
            el.child(
                Button::new("import-skip")
                    .ghost()
                    .label("Skip this file")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ImportEvent::Skip))),
            )
        })
        .when(reviewing && self.later == 0, |el| {
            el.child(
                Button::new("import-again")
                    .ghost()
                    .label("Choose another")
                    .on_click(cx.listener(|this, _, window, cx| this.start_again(window, cx))),
            )
        })
        .child(
            Button::new("import-cancel")
                .outline()
                .label("Cancel")
                .on_click(cx.listener(|_, _, _, cx| cx.emit(ImportEvent::Close))),
        )
        .when(reviewing, |el| {
            el.child(
                Button::new("import-apply")
                    .primary()
                    .disabled(!placing && (busy || self.is_idle()))
                    .map(|b| {
                        motion::at_work(b, if placing { "Add picture" } else { "Import" }, self.applying, cx)
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.apply(cx))),
            )
        })
    }
}

/// "Pi-hole, row 4", as names may be there twice.
fn offered(offer: &Offer) -> SharedString {
    format!("{}, {}", offer.name, offer.about).into()
}

fn not_used(columns: usize) -> String {
    format!("{} not used", super::save::count(columns, "column is", "columns are"))
}

/// What is on the clipboard that could be imported.
pub fn copied(cx: &App) -> Option<Input> {
    let item = crate::clipboard::read(cx)?;
    for entry in item.entries() {
        if let ClipboardEntry::ExternalPaths(paths) = entry
            && let Some(path) = paths.paths().first()
        {
            return Some(Input::File(path.clone()));
        }
    }
    item.text().filter(|t| !t.trim().is_empty()).map(Input::Text)
}

fn first_capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default() + letters.as_str()
}

fn source_icon(format: nexmap_import::Format) -> Icon {
    use nexmap_import::Format::*;
    match format {
        Table => Icon::Table,
        Visio | DrawIo | GraphMl => Icon::Topology,
        Nmap => Icon::Scan,
        NetBox | Topology => Icon::Inventory,
        CommandOutput => Icon::Terminal,
    }
}

/// Ticks everything of a section at once, as "none of these machines". Conflicts are left as they
/// are, like with the button for all.
fn all_of(section: usize, review: &Review, this: &Entity<ImportWindow>) -> Option<Button> {
    let own = review.rows.iter().enumerate();
    let own = own.filter(|(_, r)| r.section == section && r.group != Group::Conflict);
    let own: Vec<usize> = own.map(|(i, _)| i).collect();
    if own.len() < 2 || review.sections.len() < 2 {
        return None;
    }
    let every = own.iter().all(|i| review.rows[*i].on);
    let this = this.downgrade();
    let button = Button::new(("import-section", section))
        .debug_selector(move || format!("import-section-{section}"))
        .ghost()
        .xsmall()
        .label(if every { "Untick these" } else { "Tick these" })
        .on_click(move |_, _, cx| {
            let own = own.clone();
            let _ = this.update(cx, |this, cx| this.tick_all(own, !every, cx));
        });
    Some(button)
}

fn render_line(
    at: usize,
    line: Line,
    review: &Review,
    here: bool,
    wide: bool,
    this: &Entity<ImportWindow>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let row = match line {
        Line::Section(section) => {
            let name = review.sections.get(section).cloned().unwrap_or_default();
            return div()
                .w_full()
                .h(px(ROW))
                .px_4()
                .flex()
                .items_end()
                .pb_1p5()
                .border_b_1()
                .border_color(theme.table_row_border)
                .child(eyebrow(name, cx).flex_1().min_w_0().truncate())
                .children(all_of(section, review, this))
                .into_any_element();
        }
        Line::Row(row) => row,
    };
    let Some(change) = review.rows.get(row) else { return div().h(px(ROW)).into_any_element() };
    let (on, used) = (change.on, review.used.get(row).copied().unwrap_or(false));
    let (tone, word) = match change.group {
        Group::New => (Tone::Good, "New"),
        Group::Changed => (Tone::Info, "Changed"),
        Group::Conflict => (Tone::Warning, "Conflict"),
    };
    let lacks = if on && !used { review.lacks(row) } else { None };
    let doubt = lacks.or_else(|| match (&change.about, &change.amount) {
        (Some(about), Some(amount)) => Some(format!("{about} · {amount}").into()),
        (about, amount) => about.clone().or(amount.clone()),
    });
    let said = match &change.from {
        Some(from) => format!("{word}: {}, from {from} to {}", change.label, change.to),
        None => format!("{word}: {}, {}", change.label, change.to),
    };
    let said = match &doubt {
        Some(doubt) => format!("{said}. {doubt}"),
        None => said,
    };
    let value = div()
        .flex()
        .items_center()
        .gap_2()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .when_some(change.from.clone(), |el, from| {
            el.child(mono(from).truncate().line_through().text_color(theme.muted_foreground))
                .child(icon(Icon::ArrowRight).size(px(11.)).flex_none().text_color(theme.muted_foreground))
        })
        .child(mono(change.to.clone()).min_w_0().truncate());
    let this = this.downgrade();
    div()
        .id(("import-row", row))
        .debug_selector({
            let label = change.label.clone();
            move || format!("import-row-{label}")
        })
        .role(Role::CheckBox)
        .aria_label(said)
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .w_full()
        .h(px(ROW))
        .px_4()
        .flex()
        .items_center()
        .gap_3()
        .border_b_1()
        .border_color(theme.table_row_border)
        .when(here, |el| el.bg(theme.muted))
        .cursor_pointer()
        .hover(|el| el.bg(theme.muted))
        .child(tick_box(on, cx))
        .child(
            div()
                .w(relative(if wide { 0.34 } else { 0.32 }))
                .flex_none()
                .truncate()
                .text_sm()
                .when(!used, |el| el.text_color(theme.muted_foreground))
                .child(change.label.clone()),
        )
        .child(value.when(!used, |el| el.opacity(0.65)))
        .children(doubt.clone().map(|text| {
            // What was there and what comes are not pushed out by it.
            quiet(text, cx)
                .min_w_0()
                .when(change.from.is_some(), |el| el.max_w(relative(0.3)))
                .truncate()
                .text_color(Tone::Warning.colour(cx))
        }))
        .when_some(doubt, |el, text| {
            el.tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx))
        })
        .children(
            change
                .source
                .clone()
                .filter(|_| wide)
                .map(|s| quiet(s, cx).flex_none().max_w(px(130.)).truncate()),
        )
        .child(
            div()
                .w(px(70.))
                .flex_none()
                .flex()
                .items_center()
                .gap_1p5()
                .text_xs()
                .text_color(tone.colour(cx))
                .child(div().size(px(5.)).rounded_full().bg(tone.colour(cx)))
                .child(word),
        )
        .on_click(move |_, window, cx| {
            let _ = this.update(cx, |this, cx| {
                this.list_focus.focus(window, cx);
                this.cursor = at;
                this.tick(row, !on, cx);
            });
        })
        .into_any_element()
}

fn paint_map(map: &Map, on: bool, ink: Hsla, edge: Hsla, bounds: Bounds<Pixels>, window: &mut Window) {
    let room = super::bits::fitted(
        Bounds::new(bounds.origin + point(px(6.), px(6.)), bounds.size - size(px(12.), px(12.))),
        1.6,
        1.,
    );
    let at = |[x, y]: [f32; 2]| room.origin + point(room.size.width * x, room.size.height * y);
    let faded = if on { 1. } else { 0.4 };
    for [a, b] in &map.lines {
        let (Some(a), Some(b)) = (map.dots.get(*a), map.dots.get(*b)) else { continue };
        let mut line = PathBuilder::stroke(px(1.));
        line.move_to(at(*a));
        line.line_to(at(*b));
        if let Ok(line) = line.build() {
            window.paint_path(line, edge.opacity(0.7 * faded));
        }
    }
    for dot in &map.dots {
        let square = Bounds::centered_at(at(*dot), size(px(5.), px(5.)));
        window.paint_quad(fill(square, ink.opacity(faded)).corner_radii(px(1.)));
    }
}

impl Render for ImportWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let away = matches!(self.step, Step::Review) && self.preview.is_none();
        if std::mem::take(&mut self.attend) {
            self.ask_focus.focus(window, cx);
        }
        let body = match &self.step {
            Step::Start => self.render_start(None, window, cx),
            Step::Failed(trouble) => {
                let trouble = trouble.clone();
                self.render_start(Some(&trouble), window, cx)
            }
            Step::Reading => div().size_full().flex().flex_col().child(working(cx)).child(
                div()
                    .id("import-reading")
                    .role(Role::Status)
                    .aria_label(format!("Reading {}", self.name))
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("Reading {}", self.name)))
                    .child(quiet("You can cancel at any time. Nothing has been changed.", cx)),
            ),
            Step::Picture(placing) => self.render_picture(placing, window, cx),
            Step::Review if self.asking.is_some() => {
                let asking = self.asking.as_ref();
                asking.and_then(|a| self.render_asking(a, cx)).unwrap_or_else(div)
            }
            Step::Review => {
                let wide = window.viewport_size().width >= px(1000.);
                div()
                    .size_full()
                    .flex()
                    .child(
                        div()
                            .id("import-controls")
                            .w(px(if wide { 316. } else { 276. }))
                            .flex_none()
                            .h_full()
                            .border_r_1()
                            .border_color(cx.theme().border)
                            .child(div().size_full().overflow_y_scrollbar().child(self.render_controls(cx))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .flex_col()
                            .child(div().flex_none().h(px(2.)).when(away, |el| el.child(working(cx))))
                            .child(div().flex_1().min_h_0().child(self.render_list(window, cx))),
                    )
            }
        };
        let close = cx.entity().downgrade();
        Frame {
            id: "import-window",
            title: "Import".into(),
            about: match self.later {
                0 => format!("into {}", self.design.project.name).into(),
                1 => format!("into {}. 1 more file after this one.", self.design.project.name).into(),
                n => format!("into {}. {n} more files after this one.", self.design.project.name).into(),
            },
            width: 1120.,
            height: Some(760.),
        }
        .render(
            &self.focus,
            div().flex_1().min_h_0().child(body),
            self.render_footer(cx),
            window,
            cx,
            move |_, cx| {
                let _ = close.update(cx, |_, cx| cx.emit(ImportEvent::Close));
            },
        )
        .key_context("Transfer TransferImport")
        .on_action(cx.listener(|this, _: &Close, window, cx| {
            if !this.step_back(window, cx) {
                cx.emit(ImportEvent::Close);
            }
        }))
        .on_action(cx.listener(|this, _: &Go, _, cx| this.apply(cx)))
        .on_action(cx.listener(|this, _: &PasteHere, window, cx| {
            if !matches!(this.step, Step::Review | Step::Picture(_)) {
                return this.paste(window, cx);
            }
            // What is ticked here is not thrown away for it.
            let way = if this.later == 0 { "press Choose another" } else { "cancel" };
            this.problem =
                Some(format!("One after the other: import this, or {way}, and then paste.").into());
            audio::play(Sound::Error, cx);
            cx.notify();
        }))
    }
}

/// Text this long is not looked over quietly first; its window opens at once.
pub const LONG: usize = 300_000;
const _: () = assert!(LONG < MAX_INPUT_BYTES);
