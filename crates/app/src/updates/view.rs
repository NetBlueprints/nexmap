//! The window about new versions: looking, what a new one brings, and installing it.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        scroll::ScrollableElement as _,
        spinner::Spinner,
        switch::Switch,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_update::{DOWNLOADS, Install, install::Who};

use super::{Newer, State, Updates, draw_news, of};
use crate::{
    assets::icon,
    home::{
        clock::{Clock, from_civil},
        data::{ago, day},
        pieces::{framed, icon_button, mark_tile, mono, progress, quiet},
    },
    overlay::{self, Dismissed},
    settings::{self, Updates as Choice},
    ui::{Tone, eyebrow},
};

/// Windows and macOS do not ask for a password here, and Linux may.
const INSTALLING: &str = if cfg!(target_os = "linux") {
    "Installing. Your system may ask for your password. If it is installing something else, this waits."
} else if cfg!(windows) {
    "Installing. NexMap closes, and opens again by itself. That can take half a minute."
} else {
    "Installing. NexMap closes, and opens again by itself."
};

pub enum UpdatesEvent {
    /// Keep everything, install the new version and open it.
    Install,
}

pub struct UpdatesView {
    updates: Entity<Updates>,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

impl EventEmitter<Dismissed> for UpdatesView {}
impl EventEmitter<UpdatesEvent> for UpdatesView {}

impl Focusable for UpdatesView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// "24 MB".
fn megabytes(bytes: u64) -> String {
    let tenths = bytes.div_ceil(100_000);
    if tenths < 100 { format!("{}.{} MB", tenths / 10, tenths % 10) } else { format!("{} MB", tenths / 10) }
}

/// Shows the Store where it says which apps have new versions.
fn store_button() -> Button {
    Button::new("updates-store")
        .outline()
        .icon(icon(Icon::External))
        .label("Open the Microsoft Store")
        .on_click(|_, _, cx| cx.open_url("ms-windows-store://downloadsandupdates"))
}

fn page_button(id: &'static str) -> Button {
    Button::new(id)
        .outline()
        .icon(icon(Icon::External))
        .label("Open the download page")
        .on_click(|_, _, cx| cx.open_url(DOWNLOADS))
}

impl UpdatesView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let updates = of(cx);
        cx.observe(&updates, |_, _, cx| cx.notify()).detach();
        settings::observe(cx, |_, _| {});
        Self { updates, focus: cx.focus_handle(), scroll: ScrollHandle::new() }
    }

    /// A plain word on how things stand, in the middle.
    fn said(
        &self,
        glyph: AnyElement,
        title: impl Into<SharedString>,
        text: impl Into<SharedString>,
        cx: &App,
    ) -> Div {
        let title = title.into();
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .text_center()
            .p_6()
            .child(glyph)
            .child(
                div()
                    .id("updates-said")
                    .role(gpui_kit::Role::Status)
                    .aria_label(title.clone())
                    .mt_4()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(quiet(text, cx).mt_1().max_w(px(400.)).line_height(relative(1.55)))
    }

    fn render_newer(&self, newer: &Newer, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let updates = self.updates.read(cx);
        let clock = Clock::read();
        let made = newer.manifest.date.parse().ok().map(|date| day(from_civil(date), clock.today));
        let size = newer.file.as_ref().ok().map(|file| megabytes(file.size));
        let facts = [Some(format!("You have {}", updates.version())), made, size];
        let facts: Vec<String> = facts.into_iter().flatten().collect();
        let several = newer.news.len() > 1;
        let head = div()
            .flex_none()
            .px_6()
            .py_5()
            .flex()
            .items_center()
            .gap_4()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(mark_tile(44., cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("NexMap {}", newer.manifest.version)),
                    )
                    .child(mono(facts.join(" · ")).mt_0p5().text_color(muted)),
            );
        let notes = div()
            .px_6()
            .pt_4()
            .pb_6()
            .flex()
            .flex_col()
            .gap_5()
            .children(newer.news.iter().map(|news| {
                div()
                    .when(several, |el| {
                        el.child(
                            div()
                                .pb_1p5()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(news.version.clone()),
                        )
                    })
                    .child(draw_news(news, cx))
            }))
            .when(newer.news.is_empty(), |el| {
                el.child(quiet("There are no notes for this version. The download page may say more.", cx))
            });
        div().size_full().flex().flex_col().child(head).child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(
                    div()
                        .id("updates-notes")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .child(notes),
                )
                .vertical_scrollbar(&self.scroll),
        )
    }

    /// What can be done about a new version: words on the left, buttons on the right.
    fn render_steps(&self, newer: &Newer, cx: &mut Context<Self>) -> Div {
        let updates = self.updates.read(cx);
        let state = updates.state.clone();
        let by_hand = updates.install_kind().and_then(Install::by_hand);
        let asks_password = matches!(updates.install_kind(), Some(Install::Package(_)))
            || matches!(updates.install_kind(), Some(Install::Setup { who: Who::Everyone, .. }));
        let row = || div().flex().items_center().gap_3();
        let words =
            |text: SharedString, cx: &App| quiet(text, cx).flex_1().min_w_0().line_height(relative(1.5));
        let later = || {
            Button::new("updates-later")
                .ghost()
                .label("Later")
                .on_click(cx.listener(|_, _, _, cx| cx.emit(Dismissed)))
        };
        match state {
            State::Fetching(have) => {
                let size = newer.file.as_ref().map_or(0, |file| file.size);
                let share = updates.percent(have);
                row()
                    .child(
                        div()
                            .id("updates-progress")
                            .role(gpui_kit::Role::ProgressIndicator)
                            .aria_label(format!("Downloading, {share}%"))
                            .flex_1()
                            .min_w_0()
                            .child(progress(share as f32 / 100., cx))
                            .child(
                                mono(format!("{} of {}", megabytes(have), megabytes(size)))
                                    .mt_1p5()
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    )
                    .child(Button::new("updates-stop").outline().label("Stop").on_click(cx.listener(
                        |this, _, _, cx| this.updates.update(cx, |updates, cx| updates.stop(cx)),
                    )))
            }
            State::Ready(_) => row()
                .child(words(
                    if asks_password {
                        "Your work is kept. Your system asks for a password, then NexMap closes and opens again."
                    } else {
                        "Your work is kept. NexMap closes, and opens again as the new version."
                    }
                    .into(),
                    cx,
                ))
                .child(later())
                .child(
                    Button::new("updates-install")
                        .primary()
                        .label("Install and reopen")
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(UpdatesEvent::Install))),
                ),
            State::Installing => row()
                .child(Spinner::new().small())
                .child(words(INSTALLING.into(), cx)),
            State::ByHand { words: said, command, show } => div()
                .flex()
                .flex_col()
                .gap_3()
                .child(words(said, cx).flex_none())
                .when_some(command, |el, command| {
                    let text = command.to_string();
                    el.child(
                        row()
                            .px_3()
                            .py_2()
                            .rounded(cx.theme().radius)
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().muted)
                            .child(mono(command).flex_1().min_w_0())
                            .child(icon_button("updates-copy", Icon::Copy, "Copy the command").on_click(
                                move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                                },
                            )),
                    )
                    .child(
                        // The password may only have been mistyped. The download is still there.
                        row().justify_end().child(
                            Button::new("updates-again").outline().label("Try again").on_click(cx.listener(
                                |this, _, _, cx| this.updates.update(cx, |updates, cx| updates.fetch(cx)),
                            )),
                        ),
                    )
                })
                .when_some(show, |el, path| {
                    el.child(
                        row().justify_end().child(
                            Button::new("updates-show")
                                .primary()
                                .icon(icon(Icon::FolderOpen))
                                .label("Show the file")
                                .on_click(move |_, _, cx| cx.reveal_path(&path)),
                        ),
                    )
                }),
            State::Failed { words: said, page } => row()
                .child(icon(Icon::Warning).size(px(16.)).flex_none().text_color(Tone::Warning.colour(cx)))
                .child(words(said, cx).text_color(cx.theme().foreground))
                .when(page, |el| el.child(page_button("updates-page")))
                .child(
                    Button::new("updates-again")
                        .map(|b| if page { b.ghost() } else { b.primary() })
                        .label("Try again")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.updates.update(cx, |updates, cx| updates.fetch(cx));
                        })),
                ),
            _ => match (&newer.file, by_hand) {
                (_, Some(why)) => row().child(words(why.into(), cx)).child(page_button("updates-page")),
                (Err(why), None) => {
                    row().child(words(why.clone(), cx)).child(page_button("updates-page"))
                }
                (Ok(_), None) => row()
                    .child(words("It is checked before it is used. You say when to install it.".into(), cx))
                    .child(later())
                    .child(Button::new("updates-fetch").primary().label("Download").on_click(cx.listener(
                        |this, _, _, cx| this.updates.update(cx, |updates, cx| updates.fetch(cx)),
                    ))),
            },
        }
    }
}

impl Render for UpdatesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let border = cx.theme().border;
        let updates = self.updates.read(cx);
        let (state, newer) = (updates.state.clone(), updates.newer.clone());
        let (version, looked, why_not) = (updates.version().clone(), updates.looked, updates.why_not());
        let looks = why_not.is_none();
        let from_store = updates.is_from_store();
        let body = match (&newer, why_not, state) {
            (Some(newer), ..) => self.render_newer(newer, cx),
            (None, Some(why), _) => self
                .said(
                    framed(Icon::Info, 52., None, cx).into_any_element(),
                    format!("You have NexMap {version}"),
                    why,
                    cx,
                )
                .child(div().mt_5().child(if from_store {
                    store_button()
                } else {
                    page_button("updates-page")
                })),
            (None, None, State::Failed { words, page }) => self
                .said(
                    framed(Icon::Warning, 52., Some(Tone::Warning), cx).into_any_element(),
                    "NexMap could not look for a new version",
                    words,
                    cx,
                )
                .child(
                    div().mt_5().flex().gap_2().when(page, |el| el.child(page_button("updates-page"))).child(
                        Button::new("updates-again").primary().label("Try again").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.updates.update(cx, |updates, cx| updates.look(cx));
                            },
                        )),
                    ),
                ),
            (None, None, State::Newest) => {
                let when = looked.map(|at| ago(at, &Clock::read()).to_lowercase()).unwrap_or_default();
                self.said(
                    framed(Icon::Check, 52., Some(Tone::Good), cx).into_any_element(),
                    "You have the newest version",
                    format!("NexMap {version}. Looked {when}."),
                    cx,
                )
            }
            _ => self.said(
                div()
                    .size(px(52.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Spinner::new())
                    .into_any_element(),
                "Asking GitHub",
                "This takes a moment.",
                cx,
            ),
        };
        let daily = settings::with(cx, |s| s.updates) == Choice::Automatic;
        let foot = match &newer {
            Some(newer) => Some(self.render_steps(newer, cx)),
            None if looks => Some(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().font_weight(FontWeight::MEDIUM).child("Look once a day"))
                            .child(quiet("Nothing about you or your designs is sent.", cx).mt_0p5()),
                    )
                    .child(
                        div().debug_selector(|| "updates-daily".into()).child(
                            Switch::new("updates-daily")
                                .checked(daily)
                                .accessibility_label("Look for new versions once a day")
                                .on_change(cx.listener(|_, on: &bool, _, cx| {
                                    let choice = if *on { Choice::Automatic } else { Choice::Manual };
                                    settings::change(cx, |s| s.updates = choice);
                                })),
                        ),
                    ),
            ),
            None => None,
        };
        let height = if newer.is_some() { 600. } else { 420. };
        let card =
            overlay::card("updates", "New versions", cx)
                .w(px(620.))
                .h(px(height))
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(px(49.))
                        .flex_none()
                        .pl_6()
                        .pr_4()
                        .flex()
                        .items_center()
                        .border_b_1()
                        .border_color(border)
                        .child(div().flex_1().child(eyebrow(
                            if newer.is_some() { "A new version is out" } else { "New versions" },
                            cx,
                        )))
                        .child(
                            icon_button("updates-close", Icon::Close, "Close")
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(Dismissed))),
                        ),
                )
                .child(div().flex_1().min_h_0().child(body))
                .children(foot.map(|foot| {
                    div().flex_none().px_6().py_4().border_t_1().border_color(border).child(foot)
                }));
        overlay::veil("updates-veil", card, &self.focus, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::megabytes;

    #[test]
    fn sizes_are_short() {
        assert_eq!(megabytes(0), "0.0 MB");
        assert_eq!(megabytes(2_340_000), "2.4 MB");
        assert_eq!(megabytes(24_000_001), "24 MB");
    }
}
