//! The dialog for a project's logo.

use std::path::PathBuf;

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
    home::pieces::{focus_ring, icon_button, quiet},
    overlay::{self, Dismissed},
    pictures,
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

/// The logo is to be this now. Each is one step to undo.
pub struct LogoChanged {
    pub label: &'static str,
    pub logos: Logos,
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
    /// The one that a picture pasted goes to.
    at: LogoSide,
    others: Others,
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
        let at = if logos.light.is_some() && logos.dark.is_none() { LogoSide::Dark } else { LogoSide::Light };
        Self {
            whose,
            logos,
            organisation,
            said: [None, None],
            round: [0; 2],
            busy: [None, None],
            at,
            others: Others::Closed,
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

    fn change(&mut self, label: &'static str, change: impl FnOnce(&mut Logos), cx: &mut Context<Self>) {
        let before = self.logos.clone();
        change(&mut self.logos);
        if let Some(why) = (self.room)(&self.logos) {
            self.logos = before;
            self.said[index(self.at)] = Some((Tone::Bad, why));
            return cx.notify();
        }
        if self.logos != before {
            cx.emit(LogoChanged { label, logos: self.logos.clone() });
        }
        cx.notify();
    }

    /// Takes over the name that was typed.
    fn name(&mut self, cx: &mut Context<Self>) {
        let typed = self.typed(cx);
        self.change(NAMED, |logos| logos.organisation = typed, cx);
    }

    /// A name that was typed and not taken over yet, for when this closes.
    pub fn last_change(&mut self, cx: &App) -> Option<LogoChanged> {
        let typed = self.typed(cx);
        (typed != self.logos.organisation).then(|| {
            self.logos.organisation = typed;
            LogoChanged { label: NAMED, logos: self.logos.clone() }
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
        (self.busy[n], self.said[n], self.at) = (Some(cancel.clone()), None, side);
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
                        this.change(label, |logos| logos.set(side, Some(picture)), cx);
                        // The next one pasted is most likely the other.
                        if this.logos.get(side.other()).is_none() {
                            this.at = side.other();
                        }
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
        self.at = side;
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
                    let _ = this.update(cx, |this, cx| this.read_file(side, path, cx));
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

    /// Files dropped or pasted: the first for this side, and a second for the other.
    pub fn dropped(&mut self, side: LogoSide, paths: &[PathBuf], cx: &mut Context<Self>) {
        for (side, path) in [side, side.other()].into_iter().zip(paths) {
            self.read_file(side, path.clone(), cx);
        }
    }

    fn paste(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(item) = cx.read_from_clipboard() else { return false };
        let side = self.at;
        for entry in item.entries() {
            match entry {
                ClipboardEntry::Image(image) => {
                    self.take(side, Source::Bytes(image.bytes.clone()), cx);
                    return true;
                }
                ClipboardEntry::ExternalPaths(paths) => {
                    self.dropped(side, paths.paths(), cx);
                    return true;
                }
                // A drawing copied as its text.
                ClipboardEntry::String(text) if text.text().trim_start().starts_with('<') => {
                    self.take(side, Source::Bytes(text.text().clone().into_bytes()), cx);
                    return true;
                }
                ClipboardEntry::String(_) => {}
            }
        }
        self.said[index(side)] =
            Some((Tone::Warning, "There is no picture on the clipboard. Copy the logo first.".into()));
        cx.notify();
        true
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
        self.change("Remove a logo", |logos| logos.set(side, None), cx);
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
        self.change("Logo of another project", |own| *own = logos, cx);
        self.organisation.update(cx, |input, cx| input.set_value(name, window, cx));
    }

    fn render_side(&mut self, side: LogoSide, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let n = index(side);
        let own = self.logos.get(side).is_some();
        let dark = side == LogoSide::Dark;
        let paper = rgb(if dark { DARK } else { LIGHT });
        let small = look(&self.logos, paper.into(), (200., 72.), window, cx);
        let plate = small.as_ref().is_some_and(|(small, _)| small.has_plate());
        let faint = rgb(if dark { 0x9a9a9a } else { 0x6b6b6b });
        let (ring, border) = (cx.theme().ring, cx.theme().border);
        let caption = match (&small, plate) {
            (Some((_, true)), true) => "Uses the other one, on a plate so that it is seen.",
            (Some((_, true)), false) => "Uses the other one.",
            (Some(_), true) => "It would hardly be seen here, so it gets a plate.",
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
                .child("Choose, drop or paste")
                .into_any_element()
        };
        div()
            .flex_1()
            .min_w(px(200.))
            .flex()
            .flex_col()
            .gap_2()
            .child(eyebrow(words(side), cx))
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
                    .focus_visible(|el| focus_ring(el, cx))
                    .drag_over::<ExternalPaths>(move |el, _, _, _| el.border_color(ring))
                    .on_drop(cx.listener(move |this, paths: &ExternalPaths, _, cx| {
                        cx.stop_propagation();
                        this.dropped(side, paths.paths(), cx);
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.choose(side, cx)))
                    .on_hover(cx.listener(move |this, over: &bool, _, _| {
                        if *over {
                            this.at = side;
                        }
                    }))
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
                                .on_click(cx.listener(move |this, _, _, cx| this.remove(side, cx))),
                        )
                    }),
            )
            .when(!caption.is_empty(), |el| el.child(quiet(caption, cx)))
            .children(self.said[n].clone().map(|(tone, words)| {
                div()
                    .id(("logo-said", n))
                    .role(if tone == Tone::Bad { Role::Alert } else { Role::Note })
                    .aria_label(words.clone())
                    .text_xs()
                    .line_height(px(17.))
                    .text_color(tone.colour(cx))
                    .child(words)
            }))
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
        let sides = LogoSide::ALL.map(|side| self.render_side(side, window, cx));
        let others = self.render_others(window, cx);
        let border = cx.theme().border;
        let is_usual = !self.logos.is_empty() && usual(cx) == self.logos;
        let another = !is_usual && !usual(cx).is_empty();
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
        let usual_row = div()
            .flex()
            .items_center()
            .gap_3()
            .child(div().flex_1().min_w_0().child("Use for new projects").child(quiet(
                match (is_usual, another, self.whose.protected) {
                    (true, _, _) => "Every project you start on this computer gets this logo.",
                    (_, _, true) => "It is then kept on this computer outside the password of this project.",
                    (_, true, _) => "New projects get another logo now. This one would take its place.",
                    _ => "Kept on this computer only.",
                },
                cx,
            )))
            .child(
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
        let open = !matches!(self.others, Others::Closed);
        let body = div()
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            .child(div().flex().flex_wrap().gap_4().children(sides))
            .child(quiet("One is enough. PNG, JPG, WebP or SVG. Use a logo you have the right to use.", cx))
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
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                cx.stop_propagation();
                this.dropped(this.at, paths.paths(), cx);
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
                div().flex_none().px_5().py_3().flex().justify_end().border_t_1().border_color(border).child(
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
                if !(writing && is_text) && this.paste(cx) {
                    cx.stop_propagation();
                }
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let writing = this.organisation.focus_handle(cx).is_focused(window);
                if !writing && event.keystroke.key == "v" && event.keystroke.modifiers.secondary(cx) {
                    this.paste(cx);
                    cx.stop_propagation();
                }
            }))
            .child(veil)
    }
}
