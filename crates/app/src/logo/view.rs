//! The dialog for a project's logo.

use std::path::{Path, PathBuf};

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputEvent, InputState},
        scroll::ScrollableElement as _,
        spinner::Spinner,
        switch::Switch,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_images::{Cancel, Source};
use nexmap_library::ProjectFilter;
use nexmap_model::{Id, LogoSide, Logos};

use super::{look, of_file, set_usual, spoken, usual};
use crate::{
    assets::icon,
    audio::{self, Sound},
    home::pieces::{focus_ring, icon_button, keys, quiet, tip},
    overlay::{self, Dismissed},
    pictures, sandbox,
    store::Store,
    ui::{Tone, eyebrow},
};

/// Projects looked into for a logo to use here, those opened last first.
const MOST_PROJECTS: usize = 300;
/// Different logos that are offered.
const MOST_OFFERED: usize = 50;
/// What the exports have for a dark background.
const DARK: u32 = 0x0f0f0f;
const LIGHT: u32 = 0xffffff;

/// A file that a closed-off NexMap may not read, with the button that can.
fn out_of_reach() -> SharedString {
    format!("{} Choose a file.", sandbox::HIDDEN).into()
}

/// The step to undo for the name.
const NAMED: &str = "Organisation of the logo";

/// Whose logo it is.
#[derive(Clone, Debug)]
pub struct Whose {
    pub project: Option<Id>,
    pub name: SharedString,
    /// The project has a password.
    pub protected: bool,
}

/// How the logo came to be what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// It was changed. Each time is one step to undo.
    Made,
    /// The last step was put back.
    Undone,
    /// What was put back is made again.
    Redone,
}

/// The logo is to be this now.
pub struct LogoChanged {
    pub label: &'static str,
    pub logos: Logos,
    pub how: How,
}

enum Others {
    Closed,
    Looking,
    Found(Vec<(SharedString, Logos)>),
}

type Room = Box<dyn Fn(&Logos) -> Option<SharedString>>;

/// What there is to say about one of the two pictures.
type Said = Option<(Tone, SharedString)>;

pub struct LogoView {
    whose: Whose,
    logos: Logos,
    organisation: Entity<InputState>,
    said: [Said; 2],
    /// Counts what was chosen for each side, so that a slow one does not replace a later.
    round: [u64; 2],
    /// The way to stop what is being read.
    busy: [Option<Cancel>; 2],
    /// Hold the keyboard while it is on a picture or on its buttons.
    places: [FocusHandle; 2],
    others: Others,
    /// What was changed in this dialog, with the logo as it was before each.
    past: Vec<(&'static str, Logos)>,
    /// What was put back, with the logo as it was after each. The next one is last.
    future: Vec<(&'static str, Logos)>,
    /// Says why a logo does not fit into the design, if it does not.
    room: Room,
    focus: FocusHandle,
    scroll: ScrollHandle,
    _events: Vec<Subscription>,
}

impl EventEmitter<LogoChanged> for LogoView {}
impl EventEmitter<Dismissed> for LogoView {}

impl Drop for LogoView {
    /// Closed, it waits for nothing.
    fn drop(&mut self) {
        self.stop(0);
        self.stop(1);
    }
}

impl Focusable for LogoView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn index(side: LogoSide) -> usize {
    usize::from(side == LogoSide::Dark)
}

fn words(side: LogoSide) -> &'static str {
    match side {
        LogoSide::Light => "For light backgrounds",
        LogoSide::Dark => "For dark backgrounds",
    }
}

/// The files that a text names, one on each line, if that is all it does.
fn files_named(text: &str) -> Vec<PathBuf> {
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty()).take(3);
    let named = lines.map(|line| {
        let path = match line.starts_with("file://") {
            true => url::Url::parse(line).ok()?.to_file_path().ok()?,
            false => Path::new(line).to_owned(),
        };
        (path.is_absolute() && path.is_file()).then_some(path)
    });
    named.collect::<Option<_>>().unwrap_or_default()
}

impl LogoView {
    pub fn new(whose: Whose, logos: Logos, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let organisation = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Shown in the foot of pages and in documents")
                .default_value(logos.organisation.clone())
        });
        let events = vec![cx.subscribe(&organisation, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                this.name(cx);
            }
        })];
        Self {
            whose,
            logos,
            organisation,
            said: [None, None],
            round: [0; 2],
            busy: [None, None],
            places: [cx.focus_handle(), cx.focus_handle()],
            others: Others::Closed,
            past: Vec::new(),
            future: Vec::new(),
            room: Box::new(|_| None),
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            _events: events,
        }
    }

    /// Asks this before a logo is taken over.
    pub fn with_room(mut self, room: impl Fn(&Logos) -> Option<SharedString> + 'static) -> Self {
        self.room = Box::new(room);
        self
    }

    pub fn logos(&self) -> &Logos {
        &self.logos
    }

    /// What is said about a side now.
    pub fn said(&self, side: LogoSide) -> Option<&SharedString> {
        self.said[index(side)].as_ref().map(|(_, words)| words)
    }

    /// Changes the logo. What stands in the way is said beside the picture it is about.
    fn change(
        &mut self,
        label: &'static str,
        side: LogoSide,
        change: impl FnOnce(&mut Logos),
        cx: &mut Context<Self>,
    ) {
        let before = self.logos.clone();
        change(&mut self.logos);
        if let Some(why) = (self.room)(&self.logos) {
            self.logos = before;
            self.said[index(side)] = Some((Tone::Bad, why));
            return cx.notify();
        }
        if self.logos != before {
            self.past.push((label, before));
            self.future.clear();
            cx.emit(LogoChanged { label, logos: self.logos.clone(), how: How::Made });
        }
        cx.notify();
    }

    /// Goes one step back, or forward again, among the changes made in this dialog.
    fn turn_back(&mut self, how: How, window: &mut Window, cx: &mut Context<Self>) {
        // A name that was typed is a step of its own.
        self.name(cx);
        let (from, to) = match how {
            How::Redone => (&mut self.future, &mut self.past),
            _ => (&mut self.past, &mut self.future),
        };
        let Some((label, logos)) = from.pop() else { return };
        to.push((label, std::mem::replace(&mut self.logos, logos)));
        for n in [0, 1] {
            self.round[n] += 1;
            self.stop(n);
        }
        self.said = [None, None];
        audio::play(if how == How::Redone { Sound::Place } else { Sound::Undo }, cx);
        let name = self.logos.organisation.clone();
        self.organisation.update(cx, |input, cx| input.set_value(name, window, cx));
        cx.emit(LogoChanged { label, logos: self.logos.clone(), how });
        cx.notify();
    }

    /// The one that a picture pasted goes to: the first that is empty, and then the one that
    /// has the keyboard.
    fn target(&self, window: &Window, cx: &App) -> LogoSide {
        let empty = |side: &LogoSide| self.logos.get(*side).is_none() && self.busy[index(*side)].is_none();
        let held = |side: &LogoSide| self.places[index(*side)].contains_focused(window, cx);
        let first = LogoSide::ALL.into_iter().find(empty);
        first.or_else(|| LogoSide::ALL.into_iter().find(held)).unwrap_or(LogoSide::Light)
    }

    /// Takes over the name that was typed.
    fn name(&mut self, cx: &mut Context<Self>) {
        let typed = self.typed(cx);
        self.change(NAMED, LogoSide::Light, |logos| logos.organisation = typed, cx);
    }

    /// A name that was typed and not taken over yet, for when this closes.
    pub fn last_change(&mut self, cx: &App) -> Option<LogoChanged> {
        let typed = self.typed(cx);
        (typed != self.logos.organisation).then(|| {
            self.logos.organisation = typed;
            LogoChanged { label: NAMED, logos: self.logos.clone(), how: How::Made }
        })
    }

    fn typed(&self, cx: &App) -> String {
        self.organisation.read(cx).value().trim().chars().take(120).collect()
    }

    /// Puts a name in the field, as if it were typed.
    pub fn write_organisation(&mut self, name: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.organisation.update(cx, |input, cx| input.set_value(name, window, cx));
    }

    /// Reads a picture for one side, on another thread.
    pub fn take(&mut self, side: LogoSide, source: Source, cx: &mut Context<Self>) {
        let n = index(side);
        self.round[n] += 1;
        let round = self.round[n];
        self.stop(n);
        let cancel = Cancel::default();
        (self.busy[n], self.said[n]) = (Some(cancel.clone()), None);
        let made = cx.background_spawn(async move { pictures::take(source, &cancel) });
        cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| {
                if this.round[n] != round {
                    return;
                }
                this.busy[n] = None;
                match made {
                    Ok((picture, notes)) => {
                        audio::play(Sound::Place, cx);
                        if !notes.is_empty() {
                            this.said[n] = Some((Tone::Warning, notes.join(" ").into()));
                        }
                        let label = match side {
                            LogoSide::Light => "Logo for light backgrounds",
                            LogoSide::Dark => "Logo for dark backgrounds",
                        };
                        this.change(label, side, |logos| logos.set(side, Some(picture)), cx);
                    }
                    Err(why) => {
                        audio::play(Sound::Error, cx);
                        this.said[n] = Some((Tone::Bad, why));
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub fn read_file(&mut self, side: LogoSide, path: PathBuf, cx: &mut Context<Self>) {
        self.take(side, Source::File(path), cx);
    }

    fn choose(&mut self, side: LogoSide, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Use this logo".into()),
        });
        cx.spawn(async move |this, cx| {
            let said = match chosen.await {
                Ok(Ok(Some(paths))) => {
                    let Some(path) = paths.into_iter().next() else { return };
                    let _ = this.update(cx, |this, cx| this.dropped(side, &[path], cx));
                    return;
                }
                Ok(Err(_)) => "Your system could not show its file window. Drop the file here, or paste it.",
                _ => return,
            };
            let _ = this.update(cx, |this, cx| {
                this.said[index(side)] = Some((Tone::Bad, said.into()));
                cx.notify();
            });
        })
        .detach();
    }

    /// Files that were given: the first for this side, and a second for the other.
    pub fn dropped(&mut self, side: LogoSide, paths: &[PathBuf], cx: &mut Context<Self>) {
        // What was said before was about something else.
        self.said = [None, None];
        for (side, path) in [side, side.other()].into_iter().zip(paths) {
            if sandbox::hides(path) {
                self.said[index(side)] = Some((Tone::Bad, out_of_reach()));
                cx.notify();
                continue;
            }
            self.read_file(side, path.clone(), cx);
        }
    }

    /// Takes the picture on the clipboard, or says that there is none.
    fn paste(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.said = [None, None];
        let side = self.target(window, cx);
        for entry in cx.read_from_clipboard().iter().flat_map(ClipboardItem::entries) {
            match entry {
                ClipboardEntry::Image(image) => {
                    return self.take(side, Source::Bytes(image.bytes.clone()), cx);
                }
                ClipboardEntry::ExternalPaths(paths) if !paths.paths().is_empty() => {
                    return self.dropped(side, paths.paths(), cx);
                }
                // A drawing copied as its text.
                ClipboardEntry::String(text) if text.text().trim_start().starts_with('<') => {
                    return self.take(side, Source::Bytes(text.text().clone().into_bytes()), cx);
                }
                // Some file managers give the names of the files that were copied.
                ClipboardEntry::String(text) => {
                    let paths = files_named(text.text());
                    if !paths.is_empty() {
                        return self.dropped(side, &paths, cx);
                    }
                }
                ClipboardEntry::ExternalPaths(_) => {}
            }
        }
        // Where the system does not hand over a file that was copied, this is all there is.
        self.said[index(side)] = Some((
            Tone::Warning,
            "There is no picture on the clipboard. Drop the file here or choose it.".into(),
        ));
        cx.notify();
    }

    /// Stops reading a picture that is not wanted any more.
    fn stop(&mut self, n: usize) {
        if let Some(cancel) = self.busy[n].take() {
            cancel.stop();
        }
    }

    fn remove(&mut self, side: LogoSide, cx: &mut Context<Self>) {
        let n = index(side);
        self.round[n] += 1;
        self.stop(n);
        self.said[n] = None;
        audio::play(Sound::Delete, cx);
        self.change("Remove a logo", side, |logos| logos.set(side, None), cx);
    }

    /// Finds the logos of the other projects that can be read.
    pub fn look_for_others(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.others, Others::Closed) {
            self.others = Others::Closed;
            return cx.notify();
        }
        let Some(store) = Store::global(cx) else {
            self.others = Others::Found(Vec::new());
            return cx.notify();
        };
        self.others = Others::Looking;
        let own = self.whose.project.clone();
        let projects = store.read(cx).read(cx, |l| l.projects(&ProjectFilter::default()));
        cx.spawn(async move |this, cx| {
            let mut projects = projects.await.unwrap_or_default();
            // A protected project keeps its logo to itself.
            projects.retain(|p| !p.protected && !p.missing && Some(&p.id) != own.as_ref());
            projects.sort_by_key(|p| std::cmp::Reverse(p.opened_at));
            let found = cx.background_spawn(async move {
                let mut found: Vec<(String, Logos, usize)> = Vec::new();
                for project in projects.into_iter().take(MOST_PROJECTS) {
                    let logos = of_file(&project.path);
                    if logos.is_empty() {
                        continue;
                    }
                    match found.iter_mut().find(|(_, other, _)| *other == logos) {
                        Some((.., more)) => *more += 1,
                        None => found.push((project.name, logos, 0)),
                    }
                }
                let named = found.into_iter().map(|(name, logos, more)| {
                    let name = if more > 0 { format!("{name} and {more} more") } else { name };
                    (SharedString::from(name), logos)
                });
                named.collect::<Vec<_>>()
            });
            let found = found.await;
            let _ = this.update(cx, |this, cx| {
                if matches!(this.others, Others::Looking) {
                    this.others = Others::Found(found);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Says this of a side, whatever happened. For pictures.
    #[cfg(feature = "frames")]
    pub(super) fn pretend(&mut self, side: LogoSide, words: &'static str, cx: &mut Context<Self>) {
        self.said[index(side)] = Some((Tone::Bad, words.into()));
        cx.notify();
    }

    /// Offers these logos of other projects. For pictures.
    #[cfg(feature = "frames")]
    pub(super) fn offer(&mut self, others: Vec<(SharedString, Logos)>, cx: &mut Context<Self>) {
        self.others = Others::Found(others);
        cx.notify();
    }

    fn use_other(&mut self, logos: Logos, window: &mut Window, cx: &mut Context<Self>) {
        audio::play(Sound::Place, cx);
        self.said = [None, None];
        self.others = Others::Closed;
        let name = logos.organisation.clone();
        self.change("Logo of another project", LogoSide::Light, |own| *own = logos, cx);
        self.organisation.update(cx, |input, cx| input.set_value(name, window, cx));
    }

    fn render_side(
        &mut self,
        side: LogoSide,
        target: LogoSide,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let n = index(side);
        let own = self.logos.get(side).is_some();
        let dark = side == LogoSide::Dark;
        let paper = rgb(if dark { DARK } else { LIGHT });
        let small = look(&self.logos, paper.into(), (200., 72.), window, cx);
        let plate = small.as_ref().is_some_and(|(small, _)| small.has_plate());
        let faint = rgb(if dark { 0x9a9a9a } else { 0x6b6b6b });
        let (ring, border) = (cx.theme().ring, cx.theme().border);
        // On one line each, so that nothing moves when one comes or goes.
        let caption = match (&small, plate) {
            (Some((_, true)), true) => "The other one, on a plate to be seen",
            (Some((_, true)), false) => "The other one",
            (Some(_), true) => "On a plate, or it would be lost here",
            _ => "",
        };
        let spoken: SharedString = match own {
            true => format!("{}: {}. Replace it", words(side), spoken(&self.logos)).into(),
            false => format!("{}: no picture. Choose one", words(side)).into(),
        };
        let (id, replace, gone) = match side {
            LogoSide::Light => ("logo-light", "logo-light-choose", "logo-light-remove"),
            LogoSide::Dark => ("logo-dark", "logo-dark-choose", "logo-dark-remove"),
        };
        let inside = if self.busy[n].is_some() {
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_xs()
                .text_color(faint)
                .child(Spinner::new().small())
                .child("Reading it")
                .into_any_element()
        } else if let Some((small, _)) = &small {
            small.draw().into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_1p5()
                .text_xs()
                .text_color(faint)
                .child(icon(Icon::Image).size(px(20.)))
                .child(if side == target { "Choose, drop or paste" } else { "Choose or drop" })
                .into_any_element()
        };
        let halo = BoxShadow {
            color: ring.opacity(0.5),
            offset: point(px(0.), px(0.)),
            blur_radius: px(0.),
            spread_radius: px(3.),
            inset: false,
        };
        div()
            .flex_1()
            .min_w(px(200.))
            .track_focus(&self.places[n])
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .h(px(18.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(eyebrow(words(side), cx))
                    // Where a picture goes that is pasted.
                    .when(side == target, |el| {
                        el.child(
                            div()
                                .id(("logo-target", n))
                                .debug_selector(move || format!("logo-target-{n}"))
                                .opacity(0.75)
                                .tooltip(tip("A picture you paste goes here"))
                                .child(keys("secondary-v", cx)),
                        )
                    }),
            )
            .child(
                div()
                    .id(id)
                    .debug_selector(move || id.into())
                    .role(Role::Button)
                    .aria_label(spoken)
                    .tab_index(0)
                    .h(px(112.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(border)
                    .bg(paper)
                    .cursor_pointer()
                    .hover(|el| el.border_color(ring.opacity(0.6)))
                    .focus_visible(|el| focus_ring(el, cx).shadow(vec![halo]))
                    .drag_over::<ExternalPaths>(move |el, _, _, _| el.border_color(ring))
                    .on_drop(cx.listener(move |this, paths: &ExternalPaths, _, cx| {
                        cx.stop_propagation();
                        this.dropped(side, paths.paths(), cx);
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.choose(side, cx)))
                    .child(inside),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new(replace)
                            .outline()
                            .small()
                            .label(if own { "Replace" } else { "Choose a file" })
                            .accessibility_label(format!(
                                "{} the picture {}",
                                if own { "Replace" } else { "Choose" },
                                words(side).to_lowercase()
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| this.choose(side, cx))),
                    )
                    .when(own, |el| {
                        el.child(
                            Button::new(gone)
                                .ghost()
                                .small()
                                .label("Remove")
                                .accessibility_label(format!(
                                    "Remove the picture {}",
                                    words(side).to_lowercase()
                                ))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.remove(side, cx);
                                    // Its button has gone, and the keyboard stays where it was.
                                    this.places[n].focus(window, cx);
                                })),
                        )
                    }),
            )
            .child(div().h(px(17.)).child(quiet(caption, cx).truncate()))
    }

    /// What there is to say about the pictures. Room for two lines is kept.
    fn render_said(&self, cx: &mut Context<Self>) -> Div {
        let said = LogoSide::ALL.into_iter().filter_map(|side| {
            let (tone, said) = self.said[index(side)].clone()?;
            let way = said == out_of_reach();
            Some((side, tone, SharedString::from(format!("{}: {said}", words(side))), way))
        });
        let said: Vec<AnyElement> = said
            .map(|(side, tone, words, way)| {
                let line = div()
                    .id(("logo-said", index(side)))
                    .role(if tone == Tone::Bad { Role::Alert } else { Role::Note })
                    .aria_label(words.clone())
                    .text_xs()
                    .line_height(px(17.))
                    .text_color(tone.colour(cx))
                    .child(words);
                if !way {
                    return line.into_any_element();
                }
                let choose = Button::new(("logo-reach", index(side)))
                    .debug_selector(|| "logo-reach".into())
                    .outline()
                    .xsmall()
                    .label("Choose a file")
                    .on_click(cx.listener(move |this, _, _, cx| this.choose(side, cx)));
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(line)
                    .child(choose)
                    .into_any_element()
            })
            .collect();
        let room = div().min_h(px(36.)).line_height(px(17.)).flex().flex_col().gap_1();
        if said.is_empty() {
            let words = "One is enough. PNG, JPG, WebP or SVG. Use a logo you have the right to use.";
            return room.child(quiet(words, cx).line_height(px(17.)));
        }
        room.children(said)
    }

    /// The logo that new projects get, whatever this project has.
    fn render_usual(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let now = usual(cx);
        let is_usual = !self.logos.is_empty() && now == self.logos;
        let words = match (is_usual, self.whose.protected, self.logos.is_empty()) {
            (true, ..) => "Every project you start on this computer gets this logo.",
            (_, _, true) => "Give this project a logo first.",
            (_, true, _) => "It is then kept on this computer outside the password of this project.",
            _ if !now.is_empty() => "This logo would take the place of the one below.",
            _ => "Kept on this computer only.",
        };
        let on = cx.theme().popover;
        let small = look(&now, on, (96., 24.), window, cx);
        let organisation = now.organisation.clone();
        let has = match organisation.is_empty() {
            true => "New projects get this logo.".to_owned(),
            false => format!("New projects get the logo of {organisation}."),
        };
        let row = div().flex().items_center().gap_3();
        let switch =
            row.child(div().flex_1().min_w_0().child("Use for new projects").child(quiet(words, cx))).child(
                Switch::new("logo-usual")
                    .small()
                    .checked(is_usual)
                    .disabled(self.logos.is_empty())
                    .accessibility_label("Use for new projects")
                    .on_click(cx.listener(|this, on: &bool, _, cx| {
                        this.name(cx);
                        let logos = if *on { this.logos.clone() } else { Logos::default() };
                        audio::play(Sound::Toggle, cx);
                        set_usual(logos, cx);
                        cx.notify();
                    })),
            );
        let row = div().h(px(28.)).flex().items_center().gap_3();
        let kept = if now.is_empty() {
            row.child(quiet("New projects start without a logo.", cx))
        } else {
            row.children(small.map(|(small, _)| small.draw()))
                .child(quiet(has, cx).flex_1().min_w_0().truncate())
                .child(
                    Button::new("logo-usual-stop")
                        .debug_selector(|| "logo-usual-stop".into())
                        .outline()
                        .small()
                        .label("Stop using it")
                        .accessibility_label("Stop using it for new projects")
                        .on_click(cx.listener(|this, _, window, cx| {
                            audio::play(Sound::Toggle, cx);
                            set_usual(Logos::default(), cx);
                            this.focus.focus(window, cx);
                            cx.notify();
                        })),
                )
        };
        div().flex().flex_col().gap_2().child(switch).child(kept)
    }

    fn render_others(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let found = match &self.others {
            Others::Closed => return None,
            Others::Looking => {
                return Some(quiet("Looking through your projects", cx).into_any_element());
            }
            Others::Found(found) if found.is_empty() => {
                return Some(
                    quiet("No other project here has a logo. Those with a password are left out.", cx)
                        .into_any_element(),
                );
            }
            Others::Found(found) => found.clone(),
        };
        let on = cx.theme().popover;
        let (border, muted) = (cx.theme().border, cx.theme().muted);
        let rows: Vec<AnyElement> = found
            .into_iter()
            .take(MOST_OFFERED)
            .enumerate()
            .map(|(i, (name, logos))| {
                let small = look(&logos, on, (96., 26.), window, cx);
                let organisation = logos.organisation.clone();
                div()
                    .id(("logo-other", i))
                    .debug_selector(move || format!("logo-other-{i}"))
                    .role(Role::Button)
                    .aria_label(format!("Use the logo of {name}"))
                    .tab_index(0)
                    .min_h(px(42.))
                    .px_2p5()
                    .py_1p5()
                    .flex()
                    .items_center()
                    .gap_3()
                    .when(i > 0, |el| el.border_t_1())
                    .border_color(border)
                    .cursor_pointer()
                    .hover(move |el| el.bg(muted))
                    .focus_visible(|el| el.bg(muted))
                    .child(div().w(px(100.)).flex_none().flex().children(small.map(|(s, _)| s.draw())))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(name))
                            .when(!organisation.is_empty(), |el| {
                                el.child(quiet(organisation, cx).truncate())
                            }),
                    )
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.use_other(logos.clone(), window, cx)),
                    )
                    .into_any_element()
            })
            .collect();
        Some(
            div()
                .flex()
                .flex_col()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(border)
                .overflow_hidden()
                .children(rows)
                .into_any_element(),
        )
    }
}

impl Render for LogoView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let target = self.target(window, cx);
        let sides = LogoSide::ALL.map(|side| self.render_side(side, target, window, cx));
        let usual_row = self.render_usual(window, cx);
        let others = self.render_others(window, cx);
        let border = cx.theme().border;
        let head = div()
            .flex_none()
            .h(px(56.))
            .pl_5()
            .pr_3()
            .flex()
            .items_center()
            .gap_3()
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .id("logo-title")
                            .role(Role::Heading)
                            .aria_label("Logo")
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Logo"),
                    )
                    .child(quiet(self.whose.name.clone(), cx).truncate()),
            )
            .child(
                icon_button("logo-close", Icon::Close, "Close")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Dismissed))),
            );
        let open = !matches!(self.others, Others::Closed);
        let body = div()
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            .child(div().flex().flex_wrap().gap_4().children(sides))
            .child(self.render_said(cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(eyebrow("Organisation, if you like", cx))
                    .child(Input::new(&self.organisation).aria_label("Organisation")),
            )
            .child(div().h(px(1.)).bg(border))
            .child(usual_row)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div().flex().child(
                            Button::new("logo-others")
                                .outline()
                                .small()
                                .label("Use the logo of another project")
                                .icon(icon(if open { Icon::ChevronDown } else { Icon::ChevronRight }))
                                .on_click(cx.listener(|this, _, _, cx| this.look_for_others(cx))),
                        ),
                    )
                    .children(others),
            );
        let card = overlay::card("logo", "Logo", cx)
            .w(px(540.))
            .flex()
            .flex_col()
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                cx.stop_propagation();
                this.dropped(this.target(window, cx), paths.paths(), cx);
            }))
            .child(head)
            .child(
                div()
                    .relative()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .id("logo-body")
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .child(body),
                    )
                    .vertical_scrollbar(&self.scroll),
            )
            .child(
                div()
                    .flex_none()
                    .px_5()
                    .py_3()
                    .flex()
                    .items_center()
                    .gap_1()
                    .border_t_1()
                    .border_color(border)
                    .child(
                        icon_button("logo-undo", Icon::Undo, "Undo").disabled(self.past.is_empty()).on_click(
                            cx.listener(|this, _, window, cx| this.turn_back(How::Undone, window, cx)),
                        ),
                    )
                    .child(
                        icon_button("logo-redo", Icon::Redo, "Redo")
                            .disabled(self.future.is_empty())
                            .on_click(
                                cx.listener(|this, _, window, cx| this.turn_back(How::Redone, window, cx)),
                            ),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("logo-done")
                            .primary()
                            .label("Done")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Dismissed))),
                    ),
            );
        let veil = overlay::veil("logo-veil", card, &self.focus, cx);
        div()
            .absolute()
            .inset_0()
            // Not in the text field, where these keys paste text.
            .capture_action(cx.listener(|this, _: &component::input::Paste, window, cx| {
                let writing = this.organisation.focus_handle(cx).is_focused(window);
                let is_text =
                    cx.read_from_clipboard().is_some_and(|c| c.text().is_some_and(|t| !t.is_empty()));
                if !(writing && is_text) {
                    this.paste(window, cx);
                    cx.stop_propagation();
                }
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let pressed = &event.keystroke;
                // In the text field these are for the text.
                if this.organisation.focus_handle(cx).is_focused(window)
                    || !pressed.modifiers.secondary(cx)
                    || pressed.modifiers.alt
                {
                    return;
                }
                match (pressed.key.as_str(), pressed.modifiers.shift) {
                    ("v", _) => this.paste(window, cx),
                    ("z", false) => this.turn_back(How::Undone, window, cx),
                    ("z", true) | ("y", false) => this.turn_back(How::Redone, window, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(veil)
    }
}
