//! What the main window says about new versions, and what it does when asked to.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        notification::Notification,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_library::Library;
use nexmap_model::Id;
use nexmap_update::DOWNLOADS;
use serde_json::{Value, json};

use super::{Notice, UpdatesEvent, UpdatesView, WhatsNew, WhatsNewEvent, existing, of};
use crate::{
    help::HelpPage,
    home::clock::Clock,
    home::pieces::{KitScale, dot, framed, icon_button, quiet},
    keys::CheckForUpdates,
    motion::{self, Beat, MotionExt as _},
    notes,
    project::Project,
    report::{Facts, Report},
    shell::{Shell, warn},
    store::Store,
    theme::{SANS, Signal},
    ui::Tone,
};

/// What to open at the next start, and since when.
const REOPEN: &str = "reopen";
/// An installer that took longer than this was given up, and nobody expects the project any more.
const EXPECTED: i64 = 60 * 60 * 1000;

struct Outrun;

/// The project that was open when a new version was installed a moment ago. It is asked for once.
pub(crate) fn to_reopen(library: &mut Library) -> Option<Id> {
    let kept = library.setting(REOPEN).ok()??;
    library.set_setting(REOPEN, &Value::Null).ok()?;
    let since = Clock::read().now - kept["at"].as_i64()?;
    (0..EXPECTED).contains(&since).then(|| kept["project"].as_str().map(Id::from))?
}

impl Shell {
    /// Shows where things stand with new versions, and looks for one.
    pub fn open_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_busy(window, cx) {
            return;
        }
        of(cx).update(cx, |updates, cx| updates.look_unless_busy(cx));
        let view = cx.new(UpdatesView::new);
        let events = vec![
            self.dismisses(&view, window, cx),
            cx.subscribe_in(&view, window, |this, _, UpdatesEvent::Install, window, cx| {
                this.install_update(window, cx);
            }),
        ];
        self.cover(view, events, window, cx);
    }

    /// The first time a new version runs, shows what it brought, over the library. If something
    /// else is in front, the notice in the corner waits instead.
    pub(crate) fn tell_news(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let updates = of(cx);
        let news = matches!(updates.read(cx).notice(), Some(Notice::News));
        // What is being opened would cover it.
        if !news || self.opening.is_some() || !self.is_home() || self.is_covered() || self.is_busy(window, cx)
        {
            return;
        }
        let view = cx.new(WhatsNew::new);
        if view.read(cx).is_empty() {
            return;
        }
        updates.update(cx, |updates, cx| updates.dismiss(cx));
        let events = vec![
            self.dismisses(&view, window, cx),
            cx.subscribe_in(&view, window, |this, _, event: &WhatsNewEvent, window, cx| match event {
                WhatsNewEvent::Everything => this.open_help(HelpPage::News, window, cx),
                WhatsNewEvent::ShowMe(tour) => this.take_tour(Some(tour), window, cx),
            }),
        ];
        self.cover(view, events, window, cx);
    }

    /// Opens a report to read and change. `note` is about the last time the app stopped
    /// by itself.
    pub fn open_report(&mut self, note: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_busy(window, cx) {
            return;
        }
        let updates = of(cx).read(cx);
        let facts = Facts::gather(updates.install_kind(), window, cx);
        let view = cx.new(|cx| Report::new(&facts, note.as_deref(), window, cx));
        let events = vec![self.dismisses(&view, window, cx)];
        self.cover(view, events, window, cx);
    }

    /// Keeps everything that has been drawn, puts the new version in place, and closes
    /// as the close button does. If something cannot be kept, nothing is installed.
    pub fn install_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_leave(window, cx, |this, window, cx| this.install_update(window, cx)) {
            return;
        }
        let kept = match self.project() {
            Some(project) => project.update(cx, Project::keep_now),
            None => Task::ready(Ok(())),
        };
        let store = Store::global(cx);
        cx.spawn_in(window, async move |this, cx| {
            let kept = kept.await;
            if let Some(store) = store {
                // Whatever else is on its way to the disk.
                store.read_with(cx, |store, cx| store.settled(cx)).await;
            }
            if let Err(error) = kept {
                let _ = this.update_in(cx, |_, window, cx| {
                    let words =
                        format!("Your latest changes could not be kept, so nothing was installed. {error}");
                    warn(words, window, cx);
                });
                return;
            }
            let Ok(done) = this.update(cx, |_, cx| of(cx).update(cx, |updates, cx| updates.install(cx)))
            else {
                return;
            };
            if done.await {
                // Anything changed in the meantime is kept by this in the usual way.
                let _ = this.update_in(cx, |this, window, cx| {
                    this.have_reopened(cx);
                    this.close(window, cx);
                });
            }
        })
        .detach();
    }

    /// The next NexMap to start opens the project that is on screen now.
    fn have_reopened(&self, cx: &App) {
        let (Some(store), Some(project)) = (Store::global(cx), self.project()) else { return };
        let value = json!({ "project": project.read(cx).id(), "at": Clock::read().now });
        store.read(cx).read(cx, move |library| library.set_setting(REOPEN, &value)).detach();
    }

    /// Says that a newer NexMap has run since this one was opened. It goes on working, and what the
    /// newer one saved is never written over, but it stays the old one until it is closed.
    pub(crate) fn tell_outrun(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(updates) = existing(cx) else { return };
        let newer = updates.update(cx, |updates, cx| updates.outrun(cx));
        cx.spawn_in(window, async move |_, cx| {
            let Some(newer) = newer.await else { return };
            let _ = cx.update(|window, cx| {
                let version = updates.read(cx).version();
                let words = format!("NexMap {newer} has been opened on this computer since. Save your work, close this window and open NexMap again.");
                let note = Notification::warning(words).title(format!("This window is still NexMap {version}"));
                notes::tell_until_read(note.id::<Outrun>(), window, cx);
            });
        })
        .detach();
    }

    /// A few words in the title bar while there is a new version.
    pub(crate) fn render_chip(&self, cx: &App) -> Option<AnyElement> {
        let words = existing(cx)?.read(cx).chip()?;
        let theme = cx.theme();
        Some(
            div()
                .id("update-chip")
                .debug_selector(|| "update-chip".into())
                .role(gpui_kit::Role::Button)
                .aria_label(words.clone())
                .tab_index(0)
                .occlude()
                .mr_2()
                .h(px(22.))
                .px_2()
                .flex()
                .flex_none()
                .items_center()
                .gap_1p5()
                .rounded_full()
                .border_1()
                .border_color(theme.border)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .hover(|el| el.bg(theme.muted))
                .focus_visible(|el| el.border_color(theme.ring))
                .child(dot(Signal::of(cx).spark, 6.))
                .child(words)
                // The title bar would take a press for the start of a drag.
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_click(|_, window, cx| window.dispatch_action(Box::new(CheckForUpdates), cx))
                .into_any_element(),
        )
    }

    /// The oldest thing there is to say, in a corner of the library.
    pub(crate) fn render_notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let updates = existing(cx)?;
        let (notice, version) = {
            let updates = updates.read(cx);
            (updates.notice()?.clone(), updates.version().to_string())
        };
        let done = cx.listener({
            let updates = updates.clone();
            move |_, _: &ClickEvent, _, cx| updates.update(cx, |updates, cx| updates.dismiss(cx))
        });
        let button = |id: &'static str, label: &'static str| Button::new(id).small().label(label);
        let no = |id: &'static str, label: &'static str, cx: &mut Context<Self>| {
            let updates = updates.clone();
            button(id, label)
                .ghost()
                .on_click(cx.listener(move |_, _, _, cx| updates.update(cx, |u, cx| u.answer(false, cx))))
        };
        let (glyph, tone, title, text, actions): (_, _, SharedString, SharedString, Vec<Button>) = match notice
        {
            Notice::Crash(note) => (
                Icon::Warning,
                Some(Tone::Warning),
                "Something went wrong last time".into(),
                "A report helps to put it right. You see all of it, and can change it, before you send anything.".into(),
                vec![button("notice-report", "See the report").primary().on_click(cx.listener({
                    let updates = updates.clone();
                    move |this, _, window, cx| {
                        updates.update(cx, |updates, cx| updates.dismiss(cx));
                        this.open_report(Some(note.clone()), window, cx);
                    }
                }))],
            ),
            Notice::NotInstalled(wanted) => (
                Icon::Warning,
                Some(Tone::Warning),
                format!("Version {wanted} was not installed").into(),
                format!("The installer did not finish, so you still have {version}. Nothing is lost. The disk may be full, or NexMap may not change the folder it is in.").into(),
                vec![button("notice-again", "Try again").primary().on_click(cx.listener({
                    let updates = updates.clone();
                    move |this, _, window, cx| {
                        updates.update(cx, |updates, cx| updates.dismiss(cx));
                        this.open_updates(window, cx);
                    }
                })), button("notice-page", "Open the download page").ghost().on_click(cx.listener({
                    let updates = updates.clone();
                    move |_, _, _, cx| {
                        updates.update(cx, |updates, cx| updates.dismiss(cx));
                        cx.open_url(DOWNLOADS);
                    }
                }))],
            ),
            Notice::WentBack(wanted) => {
                let note = format!("Version {wanted} did not show its window twice, so {version} was put back.");
                (
                    Icon::Undo,
                    Some(Tone::Warning),
                    format!("Version {wanted} did not open").into(),
                    format!(
                        "NexMap tried twice, then went back to {version}, which you have now. Your projects are as you left them."
                    )
                    .into(),
                    vec![button("notice-report", "Report it").primary().on_click(cx.listener({
                        let updates = updates.clone();
                        move |this, _, window, cx| {
                            updates.update(cx, |updates, cx| updates.dismiss(cx));
                            this.open_report(Some(note.clone()), window, cx);
                        }
                    }))],
                )
            }
            Notice::News => (
                Icon::Star,
                None,
                format!("You now have NexMap {version}").into(),
                "Your projects are as you left them.".into(),
                vec![button("notice-news", "See what's new").primary().on_click(cx.listener({
                    let updates = updates.clone();
                    move |this, _, window, cx| {
                        updates.update(cx, |updates, cx| updates.dismiss(cx));
                        this.open_help(HelpPage::News, window, cx);
                    }
                }))],
            ),
            Notice::Ask => (
                Icon::Refresh,
                None,
                "Look for new versions?".into(),
                "NexMap can ask GitHub once a day. Nothing about you or your designs is sent, and you can change this in Settings.".into(),
                vec![
                    button("notice-yes", "Once a day").primary().on_click(cx.listener({
                        let updates = updates.clone();
                        move |_, _, _, cx| updates.update(cx, |updates, cx| updates.answer(true, cx))
                    })),
                    no("notice-no", "Only when I ask", cx),
                ],
            ),
        };
        let asks = matches!(updates.read(cx).notice(), Some(Notice::Ask));
        let close = icon_button("notice-close", Icon::Close, "Close").map(|close| {
            // Closing the question answers it, or it would come back.
            let updates = updates.clone();
            if asks {
                close
                    .on_click(cx.listener(move |_, _, _, cx| updates.update(cx, |u, cx| u.answer(false, cx))))
            } else {
                close.on_click(done)
            }
        });
        let theme = cx.theme();
        let card = div()
            .id("notice")
            .debug_selector(|| "notice".into())
            .role(gpui_kit::Role::Status)
            .aria_label(title.clone())
            .occlude()
            .w(px(372.))
            .p_4()
            .flex()
            .gap_3()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_lg()
            .text_color(theme.foreground)
            .font_family(SANS)
            .text_sm()
            .child(framed(glyph, 34., tone, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .pt(px(2.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .child(close),
                    )
                    .child(quiet(text, cx).mt_1().line_height(relative(1.5)))
                    .child(div().mt_3().flex().items_center().gap_2().children(actions)),
            )
            .comes("notice-arrives", Beat::Open, |el, way| {
                motion::clear(el, way.clear).mt(px(6. * way.left))
            });
        Some(
            div()
                .absolute()
                .right(px(20.))
                .bottom(px(20.))
                .child(KitScale(card.into_any_element()))
                .into_any_element(),
        )
    }
}
