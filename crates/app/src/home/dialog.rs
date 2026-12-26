//! What appears over the screen: short questions, warnings, dates, and what just happened.

use std::{
    rc::Rc,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration as Wait,
};

use gpui_kit::{
    base::FocusTrapElement as _,
    component::{
        ActiveTheme as _, Disableable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        calendar::{Calendar, CalendarEvent, CalendarState},
        input::{Input, InputState},
    },
    prelude::FluentBuilder as _,
    *,
};
use jiff::civil::Weekday;
use nexmap_art::Icon;
use time::{Date, Duration};
use zeroize::Zeroizing;

use super::{
    Submit,
    clock::{from_civil, to_civil},
    data::day,
    pieces::{arrive, icon_button, mono},
    view::{Home, Page},
};
use crate::{
    assets::icon,
    audio::{self, Sound},
    shell::FoundCopy,
    theme::Signal,
    ui::{Tone, eyebrow},
};

/// How long word of a change stays up.
const STAY: Wait = Wait::from_secs(7);
/// Files named in a warning before the rest are only counted.
const NAMED: usize = 5;

/// Something to be typed.
pub struct Ask {
    pub title: SharedString,
    pub hint: SharedString,
    /// Empty when only the password is wanted.
    pub label: &'static str,
    pub value: String,
    pub verb: &'static str,
    /// The project's file has to be opened to do this.
    pub password: bool,
}

/// What was typed.
pub struct Answer {
    pub text: String,
    /// Wiped when dropped. Pass it on to one piece of work and keep it nowhere else.
    pub password: Option<Zeroizing<String>>,
}

type OnAnswer = Rc<dyn Fn(&mut Home, Answer, &mut Context<Home>)>;
type OnConfirm = Rc<dyn Fn(&mut Home, &mut Context<Home>)>;
type OnDate = Rc<dyn Fn(&mut Home, Option<Date>, &mut Context<Home>)>;

enum Kind {
    Ask {
        label: &'static str,
        input: Entity<InputState>,
        password: Option<Entity<InputState>>,
        act: OnAnswer,
    },
    Confirm {
        lines: Vec<SharedString>,
        act: OnConfirm,
    },
    Date {
        calendar: Entity<CalendarState>,
        chosen: Option<Date>,
        act: OnDate,
    },
}

pub struct Dialog {
    title: SharedString,
    hint: SharedString,
    kind: Kind,
    verb: &'static str,
    pub error: Option<SharedString>,
    /// Waiting to hear whether it worked.
    pub busy: bool,
    focus: FocusHandle,
    before: Option<FocusHandle>,
    _events: Option<Subscription>,
}

/// Word of something that just happened.
pub struct Toast {
    id: usize,
    tone: Tone,
    title: SharedString,
    detail: SharedString,
    /// The last change can be put back from here.
    pub undo: bool,
    /// What was just undone can be done again from here.
    pub redo: bool,
    /// Too important to go by itself. It stays until it is closed.
    pub stays: bool,
}

impl Toast {
    pub fn new(tone: Tone, title: impl Into<SharedString>, detail: impl Into<SharedString>) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        Self { id, tone, title: title.into(), detail: detail.into(), undo: false, redo: false, stays: false }
    }
}

impl Home {
    /// What was said last, if it is still up, for tests.
    pub fn said(&self) -> Option<String> {
        self.toast.as_ref().map(|t| format!("{}. {}", t.title, t.detail))
    }

    /// Keeps good news back while a dialog of the window is in front: it would be said, and
    /// its Undo would go, where nobody can reach it.
    pub fn hold_toasts(&mut self) {
        self.held = Some(None);
    }

    pub fn let_toasts_go(&mut self, cx: &mut Context<Self>) {
        if let Some(Some(toast)) = self.held.take() {
            self.say(toast, cx);
        }
    }

    pub(super) fn say(&mut self, toast: Toast, cx: &mut Context<Self>) {
        match &mut self.held {
            Some(held) if toast.tone == Tone::Good => {
                *held = Some(toast);
                return;
            }
            // What went wrong is said at once, and what went well before it no more.
            Some(held) => *held = None,
            None => {}
        }
        let (id, goes) = (toast.id, !toast.stays);
        self.toast = Some(toast);
        if goes && !self.still {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(STAY).await;
                let _ = this.update(cx, |this, cx| {
                    if this.toast.as_ref().is_some_and(|t| t.id == id) {
                        this.toast = None;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        cx.notify();
    }

    fn open_dialog(&mut self, dialog: Dialog, window: &mut Window, cx: &mut Context<Self>) {
        window.remove_notification::<FoundCopy>(cx);
        match &dialog.kind {
            Kind::Ask { label, input, password, .. } => {
                let first = if label.is_empty() { password.as_ref().unwrap_or(input) } else { input };
                first.update(cx, |input, cx| input.focus(window, cx));
                if !label.is_empty() {
                    window.dispatch_action(Box::new(gpui_kit::component::input::SelectAll), cx);
                }
            }
            _ => dialog.focus.focus(window, cx),
        }
        self.dialog = Some(dialog);
        cx.notify();
    }

    pub(super) fn ask(
        &mut self,
        ask: Ask,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, Answer, &mut Context<Self>) + 'static,
    ) {
        let before = window.focused(cx);
        let input = cx.new(|cx| InputState::new(window, cx).default_value(ask.value));
        let password = ask.password.then(|| {
            cx.new(|cx| InputState::new(window, cx).masked(true).placeholder("The project's password"))
        });
        let dialog = Dialog {
            title: ask.title,
            hint: ask.hint,
            kind: Kind::Ask { label: ask.label, input, password, act: Rc::new(act) },
            verb: ask.verb,
            error: None,
            busy: false,
            focus: cx.focus_handle(),
            before,
            _events: None,
        };
        self.open_dialog(dialog, window, cx);
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn confirm(
        &mut self,
        title: String,
        hint: &'static str,
        lines: Vec<SharedString>,
        verb: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) {
        audio::play(Sound::Warning, cx);
        let dialog = Dialog {
            title: title.into(),
            hint: hint.into(),
            kind: Kind::Confirm { lines, act: Rc::new(act) },
            verb,
            error: None,
            busy: false,
            focus: cx.focus_handle(),
            before: window.focused(cx),
            _events: None,
        };
        self.open_dialog(dialog, window, cx);
    }

    pub(super) fn ask_date(
        &mut self,
        title: impl Into<SharedString>,
        chosen: Option<Date>,
        window: &mut Window,
        cx: &mut Context<Self>,
        act: impl Fn(&mut Self, Option<Date>, &mut Context<Self>) + 'static,
    ) {
        let calendar = cx.new(|cx| {
            let mut state = CalendarState::new(window, cx);
            if let Some(date) = chosen.and_then(to_civil) {
                state.set_date(date, window, cx);
            }
            state
        });
        let events = cx.subscribe_in(&calendar, window, |this, _, event: &CalendarEvent, window, cx| {
            let CalendarEvent::Selected(date) = event;
            if let Some(date) = date.start() {
                this.pick(Some(from_civil(date)), window, cx);
            }
        });
        let dialog = Dialog {
            title: title.into(),
            hint: SharedString::default(),
            kind: Kind::Date { calendar, chosen, act: Rc::new(act) },
            verb: "",
            error: None,
            busy: false,
            focus: cx.focus_handle(),
            before: window.focused(cx),
            _events: Some(events),
        };
        self.open_dialog(dialog, window, cx);
    }

    fn pick(&mut self, date: Option<Date>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Dialog { kind: Kind::Date { act, .. }, .. }) = &self.dialog {
            let act = act.clone();
            self.close_dialog(window, cx);
            act(self, date, cx);
        }
    }

    pub(super) fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = self.dialog.take() {
            self.refocus(dialog.before, window, cx);
            cx.notify();
        }
    }

    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialog.as_mut().filter(|d| !d.busy) else { return };
        match &dialog.kind {
            Kind::Ask { label, input, password, act } => {
                let text = input.read(cx).value().trim().to_owned();
                if !label.is_empty() && text.is_empty() {
                    dialog.error = Some("Enter a name.".into());
                    return cx.notify();
                }
                let password = password.as_ref().map(|p| Zeroizing::new(p.read(cx).value().to_string()));
                if password.as_ref().is_some_and(|p| p.is_empty()) {
                    dialog.error = Some("Enter the password.".into());
                    return cx.notify();
                }
                let act = act.clone();
                dialog.error = None;
                dialog.busy = true;
                act(self, Answer { text, password }, cx);
            }
            Kind::Confirm { act, .. } => {
                let act = act.clone();
                self.close_dialog(window, cx);
                act(self, cx);
            }
            Kind::Date { .. } => {}
        }
        cx.notify();
    }

    pub(super) fn render_dialog(
        &self,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let dialog = self.dialog.as_ref()?;
        let danger = matches!(dialog.kind, Kind::Confirm { .. });
        let body = match &dialog.kind {
            Kind::Ask { label, input, password, .. } => div()
                .flex()
                .flex_col()
                .gap_3()
                .when(!label.is_empty(), |el| {
                    el.child(field(label, Input::new(input).aria_label(*label), cx))
                })
                .when_some(password.as_ref(), |el, password| {
                    el.child(field("Password", Input::new(password).mask_toggle().aria_label("Password"), cx))
                })
                .into_any_element(),
            Kind::Confirm { lines, .. } => div()
                .flex()
                .flex_col()
                .gap_3()
                .when(!lines.is_empty(), |el| {
                    let more = lines.len().saturating_sub(NAMED);
                    el.child(
                        div()
                            .p_3()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().muted)
                            .children(lines.iter().take(NAMED).map(|line| mono(line.clone())))
                            .when(more > 0, |el| {
                                el.child(
                                    mono(format!("and {more} more")).text_color(cx.theme().muted_foreground),
                                )
                            }),
                    )
                })
                .child({
                    let warning = Signal::of(cx).warning;
                    div()
                        .px_3()
                        .py_2()
                        .rounded(cx.theme().radius)
                        .bg(warning.opacity(0.12))
                        .text_xs()
                        .text_color(warning)
                        .child("This cannot be undone.")
                })
                .into_any_element(),
            Kind::Date { calendar, chosen, .. } => {
                self.render_dates(calendar, *chosen, cx).into_any_element()
            }
        };
        let footer = (!matches!(dialog.kind, Kind::Date { .. })).then(|| {
            let yes = Button::new("dialog-submit")
                .label(dialog.verb)
                .loading(dialog.busy)
                .disabled(dialog.busy)
                .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)));
            div()
                .mt_1()
                .pt_4()
                .border_t_1()
                .border_color(cx.theme().border)
                .flex()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("dialog-cancel")
                        .label("Cancel")
                        .on_click(cx.listener(|this, _, window, cx| this.close_dialog(window, cx))),
                )
                // The kit's danger is a solid fill, where gpui-kit's is a tint.
                .child(if danger {
                    yes.danger()
                        .bg(rgb(0xe11d48))
                        .text_color(rgb(0xffffff))
                        .icon(icon(Icon::Trash).size(px(15.)))
                } else {
                    yes.primary()
                })
        });
        let card = div()
            .id("dialog-card")
            .role(gpui_kit::Role::Dialog)
            .aria_label(dialog.title.clone())
            .occlude()
            .w(px(if matches!(dialog.kind, Kind::Date { .. }) { 476. } else { 448. }))
            .flex()
            .flex_col()
            .bg(cx.theme().popover)
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius_lg)
            .shadow_xl()
            .child(
                div()
                    .h(px(56.))
                    .px_5()
                    .flex()
                    .items_center()
                    .gap_3()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(dialog.title.clone()),
                    )
                    .child(
                        icon_button("dialog-close", Icon::Close, "Close")
                            .on_click(cx.listener(|this, _, window, cx| this.close_dialog(window, cx))),
                    ),
            )
            .child(
                div()
                    .p_5()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .when(!dialog.hint.is_empty(), |el| el.child(div().child(dialog.hint.clone())))
                    .child(body)
                    .when_some(dialog.error.clone(), |el, error| {
                        el.child(
                            div()
                                .id("dialog-error")
                                .role(gpui_kit::Role::Alert)
                                .aria_label(error.clone())
                                .text_xs()
                                .text_color(Signal::of(cx).bad)
                                .child(error),
                        )
                    })
                    .children(footer),
            )
            .with_animation(
                "dialog-arrives",
                Animation::new(Wait::from_millis(320)).with_easing(arrive),
                |el, t| el.opacity(t).mt(px(8. * (1. - t))),
            );
        Some(
            div()
                .track_focus(&dialog.focus)
                .key_context("HomeDialog")
                .on_action(cx.listener(|this, _: &Submit, window, cx| this.submit(window, cx)))
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(cx.theme().overlay)
                .child(card)
                .focus_trap("dialog", &dialog.focus),
        )
    }

    fn render_dates(
        &self,
        calendar: &Entity<CalendarState>,
        chosen: Option<Date>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let today = self.clock.today;
        let monday = 7 - i64::from(today.weekday().number_days_from_monday());
        let presets = [
            ("Today", Some(0)),
            ("Tomorrow", Some(1)),
            ("Next Monday", Some(monday)),
            ("In two weeks", Some(14)),
            ("In 30 days", Some(30)),
            ("No date", None),
        ];
        div()
            .flex()
            .gap_4()
            .child(div().w(px(158.)).flex_none().flex().flex_col().gap_0p5().children(
                presets.into_iter().filter(|(_, d)| d.is_some() || chosen.is_some()).map(|(label, days)| {
                    let date = days.map(|d| today + Duration::days(d));
                    div()
                        .id(label)
                        .role(gpui_kit::Role::Button)
                        .aria_label(label)
                        .tab_index(0)
                        .h(px(30.))
                        .px_2()
                        .flex()
                        .items_center()
                        .justify_between()
                        .border_1()
                        .border_color(cx.theme().popover)
                        .rounded(cx.theme().radius)
                        .hover(|s| s.bg(cx.theme().muted))
                        .focus_visible(|s| s.border_color(cx.theme().ring))
                        .text_xs()
                        .child(label)
                        .when_some(date, |el, date| {
                            el.child(
                                mono(day(date, today))
                                    .text_size(px(10.5))
                                    .text_color(cx.theme().muted_foreground),
                            )
                        })
                        .on_click(cx.listener(move |this, _, window, cx| this.pick(date, window, cx)))
                }),
            ))
            .child(div().w(px(1.)).bg(cx.theme().border))
            .child(Calendar::new(calendar).first_day_of_week(Weekday::Monday).p_0().border_0())
    }

    pub(super) fn render_toast(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let toast = self.toast.as_ref()?;
        let colour = toast.tone.colour(cx);
        let glyph = match toast.tone {
            Tone::Bad => Icon::Error,
            Tone::Warning => Icon::Warning,
            _ => Icon::Success,
        };
        let words = format!("{}. {}", toast.title, toast.detail);
        let still = self.still || cx.reduce_motion() || toast.stays;
        let fuse = div().absolute().left_0().bottom_0().h(px(2.)).bg(colour);
        let fuse = if still {
            fuse.w(relative(0.62)).into_any_element()
        } else {
            fuse.with_animation(("fuse", toast.id), Animation::new(STAY).with_max_fps(30.), |el, t| {
                el.w(relative(1. - t))
            })
            .into_any_element()
        };
        let card = div()
            .id("toast")
            .role(gpui_kit::Role::Status)
            .aria_label(words)
            .occlude()
            .relative()
            .overflow_hidden()
            .w(px(384.))
            .p_3p5()
            .flex()
            .items_start()
            .gap_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(colour.opacity(0.55))
            .bg(cx.theme().popover)
            .shadow_lg()
            .child(div().flex_none().mt(px(1.)).text_color(colour).child(icon(glyph).size(px(18.))))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_weight(FontWeight::MEDIUM).child(toast.title.clone()))
                    .when(!toast.detail.is_empty(), |el| {
                        el.child(
                            div()
                                .mt_0p5()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .line_clamp(if toast.stays { 8 } else { 3 })
                                .child(toast.detail.clone()),
                        )
                    }),
            )
            .when(toast.undo, |el| {
                el.child(
                    Button::new("toast-undo")
                        .h(px(28.))
                        .label("Undo")
                        .on_click(cx.listener(|this, _, _, cx| this.undo_last(cx))),
                )
            })
            .when(toast.redo, |el| {
                el.child(
                    Button::new("toast-redo")
                        .h(px(28.))
                        .label("Redo")
                        .on_click(cx.listener(|this, _, _, cx| this.redo_last(cx))),
                )
            })
            .child(icon_button("toast-close", Icon::Close, "Close").on_click(cx.listener(
                |this, _, _, cx| {
                    this.toast = None;
                    cx.notify();
                },
            )))
            .children((!toast.stays).then_some(fuse))
            .with_animation(
                ("toast", toast.id),
                Animation::new(Wait::from_millis(320)).with_easing(arrive),
                |el, t| el.opacity(t).mb(px(-8. * (1. - t))),
            );
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(if self.page == Page::Projects && !self.selected.is_empty() { 76. } else { 28. }))
                .flex()
                .justify_center()
                .child(card),
        )
    }
}

/// A named field.
pub fn field(label: &str, input: impl IntoElement, cx: &App) -> Div {
    div().flex().flex_col().gap_1p5().child(eyebrow(label.to_owned(), cx)).child(input)
}
