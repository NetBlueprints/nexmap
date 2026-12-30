//! Bringing in the picture of a floor: from a file, or one page of a PDF.
//!
//! Reading is done aside and can be stopped. Nothing in the project changes before there is a
//! picture that can be shown, and then it is one step to undo.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        scroll::ScrollableElement as _,
    },
    prelude::FluentBuilder as _,
    *,
};
use image::Frame;
use nexmap_art::Icon;
use nexmap_ground::{
    picture,
    plans::{self, Lies},
};
use nexmap_images::{
    Cancel, Source,
    pdf::{self, Page, Pages, PdfError, PdfFile, Scale},
};
use nexmap_model::{FloorPlan, Id, Picture};

use super::view::{AlsoThere, Floors, FloorsEvent, Replaced, Tool};
use crate::{
    assets::icon,
    audio::{self, Sound},
    home::pieces::{icon_button, quiet},
    motion,
    running::plan::afloat,
    transfer::guard,
    ui::Tone,
};

/// Files that a person can choose here, in words.
const KINDS: &str = "PDF, PNG, JPG, WebP, GIF or SVG";
/// A file is kept for its other pages while it is no larger than this.
const KEPT: u64 = 40 * 1024 * 1024;

/// What a picture is for.
#[derive(Clone, Debug, PartialEq)]
pub enum Goal {
    /// A floor of its own.
    New,
    /// The floor that has this plan.
    Under(Id),
}

/// What a page says about how large it is.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Paper {
    /// Millimetres of paper to one pixel of the picture.
    pub mm: f64,
    /// The file it is from. Its pages are mostly drawn at one scale.
    pub file: PathBuf,
    /// Which page of it.
    pub page: u32,
    pub scales: Vec<Scale>,
}

/// A picture that was read, and is not in the project yet.
pub(super) struct Taken {
    picture: Picture,
    paper: Option<Paper>,
    notes: Vec<String>,
}

pub(super) enum Step {
    /// It was dropped on a floor, so it is not clear what for.
    Which(PathBuf),
    Reading(SharedString),
    Pages(Box<Choosing>),
    Failed(SharedString),
}

/// A PDF with several pages.
#[derive(Clone)]
pub(super) struct Choosing {
    file: PdfFile,
    path: PathBuf,
    /// How large the file is.
    bytes: u64,
    pages: Vec<Page>,
    count: u32,
    small: HashMap<u32, Arc<RenderImage>>,
    /// The first page that is not looked at yet.
    next: u32,
    loading: bool,
}

pub(super) struct Adding {
    pub goal: Goal,
    /// What the file is called.
    name: SharedString,
    pub step: Step,
    cancel: Cancel,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

enum Opened {
    Pages(PdfFile, u64, Pages),
    Taken(Box<Taken>),
}

/// Reads a file. It waits for that, so call it aside.
fn open(path: &Path, cancel: &Cancel) -> Result<Opened, SharedString> {
    let ends = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if path.is_dir() {
        return Err("That is a folder. Choose the file with the plan in it.".into());
    }
    if matches!(ends.as_str(), "dwg" | "dxf" | "rvt" | "skp" | "vsdx" | "vsd" | "ifc") {
        return Err(format!(
            "NexMap cannot read .{ends} files here. Save the plan as a PDF in the program it was drawn with, and choose that."
        )
        .into());
    }
    match PdfFile::open(Source::File(path.to_owned())) {
        Ok(file) => {
            let all = file.pages(1, cancel).map_err(words)?;
            match all.pages.as_slice() {
                [one] if all.count == 1 => {
                    page(&file, path, one.number, cancel).map(|t| Opened::Taken(Box::new(t)))
                }
                _ => Ok(Opened::Pages(file, std::fs::metadata(path).map_or(u64::MAX, |m| m.len()), all)),
            }
        }
        Err(PdfError::NotAPdf) => {
            let bytes = std::fs::read(path).map_err(|why| why.to_string())?;
            if !nexmap_picture::is_picture(&bytes) {
                return Err(
                    format!("NexMap reads floor plans as {KINDS}. This file is none of these.").into()
                );
            }
            let read = nexmap_picture::read(&bytes).map_err(|why| why.to_string())?;
            let picture = picture::keep(&read.href, read.width, read.height).ok_or(KINDLESS)?;
            Ok(Opened::Taken(Box::new(Taken { picture, paper: None, notes: read.notes })))
        }
        Err(why) => Err(words(why)),
    }
}

const KINDLESS: &str = "There is nothing in this file that could be shown.";

fn words(why: PdfError) -> SharedString {
    why.to_string().into()
}

/// Reads one page.
fn page(file: &PdfFile, path: &Path, number: u32, cancel: &Cancel) -> Result<Taken, SharedString> {
    let plan = file.page(number, cancel).map_err(words)?;
    let (width, height) = match &plan.drawing {
        // Hundredths of a millimetre.
        pdf::Drawing::Shapes(_) => ((plan.width_mm * 100.).round(), (plan.height_mm * 100.).round()),
        pdf::Drawing::Pixels { width, height, .. } => (f64::from(*width), f64::from(*height)),
    };
    let picture = picture::keep(&plan.drawing.href(), width, height).ok_or(KINDLESS)?;
    let paper =
        Some(Paper { mm: plan.width_mm / width, file: path.to_owned(), page: number, scales: plan.scales });
    Ok(Taken { picture, paper, notes: plan.notes })
}

fn small(page: &Page) -> Option<(u32, Arc<RenderImage>)> {
    let mut pixels = page.small.clone()?;
    pixels.pixels_mut().for_each(|p| p.0.swap(0, 2));
    Some((page.number, Arc::new(RenderImage::new(vec![Frame::new(pixels)]))))
}

impl Choosing {
    fn new(file: PdfFile, path: PathBuf, bytes: u64, all: Pages) -> Self {
        let mut this = Self {
            file,
            path,
            bytes,
            pages: Vec::new(),
            count: all.count,
            small: HashMap::new(),
            next: 1,
            loading: false,
        };
        this.take(all);
        this
    }

    fn take(&mut self, mut all: Pages) {
        self.small.extend(all.pages.iter().filter_map(small));
        all.pages.iter_mut().for_each(|p| p.small = None);
        self.pages = all.pages;
        self.next += pdf::SMALL_AT_ONCE as u32;
        self.loading = false;
    }

    fn has_more(&self) -> bool {
        self.pages.last().is_some_and(|p| p.number >= self.next)
    }
}

impl Floors {
    /// Asks for a file.
    pub fn choose_plan(&mut self, goal: Goal, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Use this plan".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update_in(cx, |this, window, cx| match chosen {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.first() {
                        this.read_plan(path, goal, window, cx);
                    }
                }
                Ok(Err(_)) => this.refuse(
                    "Your system could not show its file window. Drop the file on the drawing instead.",
                    cx,
                ),
                _ => {}
            });
        })
        .detach();
    }

    /// Takes a file that was dropped. On an open floor it may be for that one or for a new one.
    pub fn take_plan(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_plan().is_none() {
            return self.read_plan(path, Goal::New, window, cx);
        }
        self.start_adding(path, Goal::New, Step::Which(path.to_owned()), window, cx);
    }

    fn start_adding(
        &mut self,
        path: &Path,
        goal: Goal,
        step: Step,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.stop_adding(cx);
        self.leave_tools(cx);
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        self.adding = Some(Adding {
            goal,
            name: name.into(),
            step,
            cancel: Cancel::default(),
            focus,
            scroll: ScrollHandle::new(),
        });
        cx.notify();
    }

    /// Reads a file aside, and goes on with what is in it.
    pub fn read_plan(&mut self, path: &Path, goal: Goal, window: &mut Window, cx: &mut Context<Self>) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let step = Step::Reading(format!("Reading {name}").into());
        self.start_adding(path, goal, step, window, cx);
        let path = path.to_owned();
        let from = path.clone();
        self.aside(
            window,
            cx,
            move |cancel| open(&path, cancel),
            move |this, opened, window, cx| match opened {
                Opened::Taken(taken) => this.lay_below(*taken, window, cx),
                Opened::Pages(file, bytes, all) => {
                    if let Some(adding) = &mut this.adding {
                        adding.step = Step::Pages(Box::new(Choosing::new(file, from, bytes, all)));
                    }
                }
            },
        );
    }

    /// Does something slow on another thread, and goes on unless it was stopped meanwhile.
    fn aside<T: Send + 'static>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(&Cancel) -> Result<T, SharedString> + Send + 'static,
        then: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let Some(adding) = &mut self.adding else { return };
        let cancel = Cancel::default();
        std::mem::replace(&mut adding.cancel, cancel.clone()).stop();
        let own = cancel.clone();
        let work = cx.background_spawn(async move { guard(|| work(&own).map_err(String::from)) });
        cx.spawn_in(window, async move |this, cx| {
            let done = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                // Another file may have been chosen since, or none at all.
                if cancel.is_stopped() || this.adding.is_none() {
                    return;
                }
                match done {
                    Ok(done) => then(this, done, window, cx),
                    Err(why) => {
                        audio::play(Sound::Error, cx);
                        if let Some(adding) = &mut this.adding {
                            adding.step = Step::Failed(why);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Leaves it, also in the middle of reading.
    pub(super) fn stop_adding(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(adding) = self.adding.take() else { return false };
        adding.cancel.stop();
        self.keep_file(adding);
        cx.notify();
        true
    }

    pub(super) fn stop_adding_quietly(&mut self) {
        if let Some(adding) = self.adding.take() {
            adding.cancel.stop();
        }
    }

    /// Keeps a file with several pages, as the next floor is mostly on the next page.
    fn keep_file(&mut self, adding: Adding) {
        if let Step::Pages(choosing) = adding.step {
            self.last_file = Some((adding.name, choosing));
        }
    }

    fn take_page(&mut self, number: u32, window: &mut Window, cx: &mut Context<Self>) {
        let Some(adding) = &mut self.adding else { return };
        let Step::Pages(choosing) = &adding.step else { return };
        let (file, path) = (choosing.file.clone(), choosing.path.clone());
        let step = Step::Reading(format!("Reading page {number} of {}", adding.name).into());
        if let Step::Pages(choosing) = std::mem::replace(&mut adding.step, step) {
            self.last_file = Some((adding.name.clone(), choosing));
        }
        audio::play(Sound::Select, cx);
        self.aside(
            window,
            cx,
            move |cancel| page(&file, &path, number, cancel),
            |this, taken, window, cx| this.lay_below(taken, window, cx),
        );
        cx.notify();
    }

    fn more_pages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Adding { step: Step::Pages(choosing), .. }) = &mut self.adding else { return };
        if choosing.loading || !choosing.has_more() {
            return;
        }
        choosing.loading = true;
        let (file, from) = (choosing.file.clone(), choosing.next);
        // Without small pictures the pages can still be chosen by their number.
        self.aside(
            window,
            cx,
            move |cancel| Ok(file.pages(from, cancel).ok()),
            |this, all, _, _| {
                if let Some(Adding { step: Step::Pages(choosing), .. }) = &mut this.adding {
                    match all {
                        Some(all) => choosing.take(all),
                        None => {
                            choosing.next += pdf::SMALL_AT_ONCE as u32;
                            choosing.loading = false;
                        }
                    }
                }
            },
        );
        cx.notify();
    }

    /// Opens the pages of the file that was used last.
    pub(super) fn another_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((name, choosing)) = self.last_file.clone() else { return };
        self.start_adding(Path::new(name.as_ref()), Goal::New, Step::Pages(choosing), window, cx);
    }

    /// What the file is called whose other pages can be used.
    pub(super) fn last_name(&self) -> Option<SharedString> {
        let (name, choosing) = self.last_file.as_ref()?;
        (choosing.bytes <= KEPT).then(|| name.clone())
    }

    /// Puts a picture under a floor, and goes on with how large that is.
    fn lay_below(&mut self, taken: Taken, window: &mut Window, cx: &mut Context<Self>) {
        let Some(adding) = self.adding.take() else { return };
        let Taken { picture, paper, notes } = taken;
        if let Some(paper) = paper {
            self.papers.insert(picture.id.clone(), paper);
        }
        let notes = notes.into_iter().map(|n| format!(" {n}")).collect::<String>();
        self.focus.focus(window, cx);
        match adding.goal {
            Goal::New => {
                let twin = self
                    .doc
                    .floor_plans
                    .iter()
                    .find(|p| p.picture.as_ref().is_some_and(|lies| lies.picture_id == picture.id));
                let twin = twin.map(|p| {
                    format!(" It is the same picture as under {}.", plans::told_apart(&self.doc, p))
                });
                let twin = twin.unwrap_or_default();
                let Some(id) = self.change("Add floor plan", cx, |doc| plans::begin_over(doc, &picture))
                else {
                    return;
                };
                self.show_floor(&id, cx);
                self.panel_open = Some(true);
                let name = self.open_plan().map(|p| plans::name(&self.doc, p)).unwrap_or_default();
                self.use_tool(Tool::Scale, cx);
                self.say_done(format!("This is the plan of {name} now.{twin}{notes}"), cx);
            }
            Goal::Under(id) => {
                let before = self.doc.floor_plans.get(id.as_str()).and_then(|p| p.picture.as_ref());
                let before = before.map(|lies| lies.picture_id.clone());
                let first = before.is_none();
                let was = self.doc.floor_plans.get(id.as_str()).cloned();
                if before.as_ref() == Some(&picture.id) {
                    return self.say("That is the picture that was there already.", Tone::Info, cx);
                }
                // Two floors can be parts of one page, and then the new page is mostly for both.
                let others = before.as_ref().is_some_and(|b| !plans::showing(&self.doc, b, &id).is_empty());
                let also = before.filter(|_| others);
                let done = self.change("Change the picture of a floor", cx, |doc| {
                    plans::set_picture(doc, &id, &picture)
                });
                let Some(lies) = done else { return };
                self.show_floor(&id, cx);
                self.also = also.map(|old| AlsoThere { plan: id.clone(), old, by: picture.clone() });
                let revision = self.session.read(cx).editor().revision();
                self.replaced = was.filter(|_| lies == Lies::Check).map(|before| Replaced {
                    plan: id.clone(),
                    before,
                    by: picture.clone(),
                    revision,
                });
                // All of the new one is to be seen, unless nothing has changed its place.
                self.fits |= lies != Lies::Same;
                match lies {
                    Lies::Whole => self.use_tool(Tool::Scale, cx),
                    Lies::Same => {}
                    Lies::Check => self.use_tool(Tool::LineUp, cx),
                }
                let how = match lies {
                    Lies::Whole => "The picture is under this floor now.",
                    Lies::Same => {
                        "The new picture lies exactly where the one before was. Everything on it stayed."
                    }
                    Lies::Check if first => {
                        "The plan is under your rooms now. See whether it fits them. Everything on the floor stayed."
                    }
                    Lies::Check => {
                        "The new picture has another shape, so see whether it lies right. Everything on it stayed."
                    }
                };
                self.say_done(format!("{how}{notes}"), cx);
            }
        }
        audio::play(Sound::Place, cx);
    }

    /// Floors that still show the picture that was replaced here, while nobody has said whether they
    /// should.
    pub(super) fn others_to_replace(&self) -> Vec<&FloorPlan> {
        let Some(also) = &self.also else { return Vec::new() };
        let here = self.doc.floor_plans.get(also.plan.as_str()).and_then(|p| p.picture.as_ref());
        let is = here.is_some_and(|lies| lies.picture_id == also.by.id);
        if is { plans::showing(&self.doc, &also.old, &also.plan) } else { Vec::new() }
    }

    /// Lays the picture that is under one floor now under the others too, each as its old one lay.
    pub(super) fn replace_too(&mut self, cx: &mut Context<Self>) {
        let floors: Vec<Id> = self.others_to_replace().into_iter().map(|p| p.id.clone()).collect();
        let Some(also) = self.also.take() else { return };
        let done = self.change("Change the picture of a floor", cx, |doc| {
            floors.iter().map(|id| plans::set_picture(doc, id, &also.by)).collect::<Result<Vec<_>, _>>()
        });
        let Some(lies) = done else { return };
        audio::play(Sound::Place, cx);
        let names: Vec<String> = (floors.iter())
            .filter_map(|id| Some(plans::told_apart(&self.doc, self.doc.floor_plans.get(id.as_str())?)))
            .collect();
        let shows = if names.len() == 1 { "shows" } else { "show" };
        let names = names.join(" and ");
        let check = if lies.contains(&Lies::Check) {
            " It has another shape, so it is marked until it is lined up there."
        } else {
            ""
        };
        self.say_done(format!("{names} {shows} the new picture as well.{check}"), cx);
    }

    /// Leaves everything as it was before a picture was replaced.
    pub(super) fn keep_the_old(&mut self, cx: &mut Context<Self>) {
        let Some(Replaced { plan, before, by, revision }) = self.replaced.take() else { return };
        self.leave_tools(cx);
        self.also = None;
        let now = self.doc.floor_plans.get(plan.as_str()).and_then(|p| p.picture.as_ref());
        if now.is_none_or(|lies| lies.picture_id != by.id) {
            return cx.notify();
        }
        if self.session.read(cx).editor().revision() == revision {
            self.undo(cx);
        } else {
            self.change("Keep the old picture", cx, |doc| plans::put_back(doc, &plan, &before));
        }
        self.fits = true;
        let words = if before.picture.is_some() {
            "The old drawing is back, and everything on it is where it was."
        } else {
            "The drawing is taken away again. Everything on the floor is where it was."
        };
        self.say(words, Tone::Good, cx);
    }

    /// The new picture stays, with a mark by the floor until somebody lines it up.
    pub(super) fn line_up_later(&mut self, cx: &mut Context<Self>) {
        self.leave_tools(cx);
        self.say(
            "The drawing is not lined up yet, so lengths in it are not true. The floor is marked until it is.",
            Tone::Warning,
            cx,
        );
    }

    // ---- how it looks ---------------------------------------------------------------

    pub(super) fn adding_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let adding = self.adding.as_ref()?;
        let name = adding.name.clone();
        let (title, wide): (SharedString, f32) = match &adding.step {
            Step::Which(_) => (format!("What is {name} for?").into(), 430.),
            Step::Reading(words) => (words.clone(), 430.),
            Step::Pages(_) => ("Which page is the floor plan?".into(), 760.),
            Step::Failed(_) => (format!("{name} could not be used").into(), 430.),
        };
        let body = match &adding.step {
            Step::Which(path) => self.which(path, cx),
            Step::Reading(_) => div()
                .flex()
                .items_center()
                .gap_3()
                .children(motion::waits(None, cx))
                .child(quiet("Large plans take a few seconds.", cx).flex_1())
                .child(self.leave("adding-stop", "Cancel", cx)),
            Step::Pages(choosing) => self.pages(choosing, &adding.scroll, cx),
            Step::Failed(why) => self.failed(why.clone(), adding.goal.clone(), cx),
        };
        let card = afloat(cx)
            .id("floor-adding")
            .debug_selector(|| "floor-adding".into())
            .role(Role::Dialog)
            .aria_label(title.clone())
            .track_focus(&adding.focus)
            .tab_group()
            .w(px(wide))
            .max_w(px((self.size.0 - 24.).max(200.)))
            .max_h(px((self.size.1 - 24.).max(160.)))
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id("floor-adding-title")
                            .role(Role::Heading)
                            .aria_label(title.clone())
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        icon_button("adding-close", Icon::Close, "Close")
                            .debug_selector(|| "adding-close".into())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.stop_adding(cx);
                                this.focus.focus(window, cx);
                            })),
                    ),
            )
            .child(body);
        let veil = cx.theme().background.opacity(0.7);
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .on_drop(cx.listener(|_, paths: &ExternalPaths, _, cx| {
                    cx.emit(FloorsEvent::Dropped(paths.clone()));
                }))
                .bg(veil)
                .flex()
                .items_center()
                .justify_center()
                .child(card)
                .into_any_element(),
        )
    }

    fn leave(&self, id: &'static str, words: &'static str, cx: &mut Context<Self>) -> Button {
        Button::new(id).debug_selector(move || id.into()).outline().small().label(words).on_click(
            cx.listener(|this, _, window, cx| {
                this.stop_adding(cx);
                this.focus.focus(window, cx);
            }),
        )
    }

    fn which(&self, path: &Path, cx: &mut Context<Self>) -> Div {
        let Some(plan) = self.open_plan() else { return div() };
        let (id, floor) = (plan.id.clone(), plans::told_apart(&self.doc, plan));
        let other = if plan.picture.is_some() {
            format!("The new picture of {floor}")
        } else {
            format!("The picture under {floor}")
        };
        let (one, two) = (path.to_owned(), path.to_owned());
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                Button::new("adding-new")
                    .debug_selector(|| "adding-new".into())
                    .primary()
                    .icon(icon(Icon::Plus))
                    .label("A floor of its own")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.read_plan(&one, Goal::New, window, cx);
                    })),
            )
            .child(
                Button::new("adding-under")
                    .debug_selector(|| "adding-under".into())
                    .outline()
                    .icon(icon(Icon::Layers))
                    .label(other)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.read_plan(&two, Goal::Under(id.clone()), window, cx);
                    })),
            )
    }

    fn failed(&self, why: SharedString, goal: Goal, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(div().debug_selector(|| "adding-failed".into()).text_sm().child(why))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("adding-other")
                            .debug_selector(|| "adding-other".into())
                            .primary()
                            .small()
                            .label("Choose another file")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.stop_adding(cx);
                                this.choose_plan(goal.clone(), window, cx);
                            })),
                    )
                    // From a page that will not do there is a way back to the others.
                    .when(self.last_name().is_some_and(|name| name == self.file_name()), |el| {
                        el.child(
                            Button::new("adding-pages")
                                .debug_selector(|| "adding-pages".into())
                                .outline()
                                .small()
                                .label("Choose another page")
                                .on_click(cx.listener(|this, _, window, cx| this.another_page(window, cx))),
                        )
                    })
                    .child(self.leave("adding-leave", "Close", cx)),
            )
    }

    /// The floors that a page is under already, as far as it was read since the project was opened.
    fn floors_of_page(&self, file: &Path, page: u32) -> Option<String> {
        let is = |p: &&FloorPlan| {
            let paper = p.picture.as_ref().and_then(|lies| self.papers.get(&lies.picture_id));
            paper.is_some_and(|paper| paper.page == page && paper.file == file)
        };
        let names: Vec<String> = plans::in_order(&self.doc)
            .into_iter()
            .filter(is)
            .map(|p| plans::told_apart(&self.doc, p))
            .collect();
        (!names.is_empty()).then(|| names.join(", "))
    }

    fn pages(&self, choosing: &Choosing, scroll: &ScrollHandle, cx: &mut Context<Self>) -> Div {
        let good = crate::theme::Signal::of(cx).good;
        let theme = cx.theme();
        let (muted, border, ring, ground) =
            (theme.muted_foreground, theme.border, theme.ring, theme.muted.opacity(0.5));
        let known = choosing.pages.iter().filter(|p| p.number < choosing.next);
        let cards: Vec<_> = known
            .map(|page| {
                let number = page.number;
                let size = match page.paper() {
                    Some(paper) => paper.to_owned(),
                    None => format!("{:.0} \u{d7} {:.0} mm", page.width_mm, page.height_mm),
                };
                let picture = choosing.small.get(&number).cloned();
                let used = self.floors_of_page(&choosing.path, number);
                let spoken = used.as_ref().map(|n| format!(", in use for {n}")).unwrap_or_default();
                div()
                    .id(("plan-page", number))
                    .debug_selector(move || format!("plan-page-{number}"))
                    .role(Role::Button)
                    .aria_label(format!("Page {number}, {size}{spoken}"))
                    .tab_index(0)
                    .w(px(166.))
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .p_2()
                    .rounded(px(5.))
                    .border_1()
                    .border_color(border)
                    .cursor_pointer()
                    .hover(move |el| el.border_color(muted))
                    .focus_visible(move |el| el.border_color(ring).shadow_md())
                    .child(
                        div()
                            .h(px(116.))
                            .w_full()
                            .rounded(px(3.))
                            .bg(ground)
                            .flex()
                            .items_center()
                            .justify_center()
                            .map(|el| match picture {
                                Some(image) => el.child(
                                    img(image).max_w_full().max_h_full().object_fit(ObjectFit::Contain),
                                ),
                                None => el.child(quiet("No preview", cx)),
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_xs()
                            .child(div().font_weight(FontWeight::MEDIUM).child(format!("Page {number}")))
                            .child(div().text_color(muted).child(size)),
                    )
                    .children(used.map(|names| {
                        div()
                            .debug_selector(move || format!("plan-page-{number}-used"))
                            .flex()
                            .items_center()
                            .gap_1()
                            .text_xs()
                            .text_color(muted)
                            .child(icon(Icon::Check).size(px(11.)).text_color(good))
                            .child(div().min_w_0().truncate().child(names))
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| this.take_page(number, window, cx)))
            })
            .collect();
        let most = choosing.pages.len() as u32;
        let shown = cards.len() as u32;
        let words = if choosing.count > most {
            format!("{} has {} pages, and the first {most} can be chosen.", self.file_name(), choosing.count)
        } else if shown < most {
            format!("{shown} of {most} pages")
        } else {
            format!("{} has {most} pages. The others can be added after this one.", self.file_name())
        };
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .gap_3()
            .child(
                div()
                    .relative()
                    .min_h_0()
                    .child(
                        div()
                            .id("plan-pages")
                            .role(Role::List)
                            .aria_label("Pages")
                            .size_full()
                            .max_h(px((self.size.1 - 170.).max(150.)))
                            .overflow_y_scroll()
                            .track_scroll(scroll)
                            .flex()
                            .flex_wrap()
                            .gap_2p5()
                            .children(cards),
                    )
                    .vertical_scrollbar(scroll),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_3()
                    .child(quiet(words, cx).flex_1().min_w_0())
                    .when(choosing.has_more(), |el| {
                        el.child(
                            Button::new("plan-pages-more")
                                .debug_selector(|| "plan-pages-more".into())
                                .outline()
                                .small()
                                .map(|b| motion::at_work(b, "Show more pages", choosing.loading, cx))
                                .on_click(cx.listener(|this, _, window, cx| this.more_pages(window, cx))),
                        )
                    }),
            )
    }

    fn file_name(&self) -> SharedString {
        self.adding.as_ref().map(|a| a.name.clone()).unwrap_or_default()
    }

    /// Whether a file is being read or chosen from.
    pub fn is_adding(&self) -> bool {
        self.adding.is_some()
    }
}
