//! The window where a report is read, changed and handed over.

use gpui_kit::{
    component::{
        ActiveTheme as _,
        button::{Button, ButtonVariants as _},
        input::{Textarea, TextareaState},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;

use super::{Facts, Form};
use crate::{
    assets::icon,
    home::pieces::{icon_button, quiet},
    overlay::{self, Dismissed},
    ui::{Tone, tab_leaves},
};

pub struct Report {
    happened: Entity<TextareaState>,
    steps: Entity<TextareaState>,
    details: Entity<TextareaState>,
    after_crash: bool,
    /// What came of a button.
    said: Option<SharedString>,
    focus: FocusHandle,
}

impl EventEmitter<Dismissed> for Report {}

impl Focusable for Report {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.happened.focus_handle(cx)
    }
}

impl Report {
    /// `note` is what was written down when the app last stopped by itself.
    pub fn new(facts: &Facts, note: Option<&str>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut details = facts.text();
        if let Some(note) = note {
            details.push_str(&format!("\nWhat NexMap wrote down when it went wrong:\n{}\n", note.trim()));
        }
        let mut area = |hint: &'static str, text: String| {
            cx.new(|cx| TextareaState::new(window, cx).placeholder(hint).default_value(text))
        };
        let happened = if note.is_some() {
            "What were you doing just before it stopped?"
        } else {
            "Say what you saw, and what you thought would happen"
        };
        Self {
            happened: area(happened, String::new()),
            steps: area("1. Open\u{2026}", String::new()),
            details: area("", details.trim_end().to_owned()),
            after_crash: note.is_some(),
            said: None,
            focus: cx.focus_handle(),
        }
    }

    /// Exactly what the window shows.
    pub fn form(&self, cx: &App) -> Form {
        let value = |area: &Entity<TextareaState>| area.read(cx).value().to_string();
        Form { happened: value(&self.happened), steps: value(&self.steps), details: value(&self.details) }
    }

    pub fn write(&mut self, form: Form, window: &mut Window, cx: &mut Context<Self>) {
        for (area, text) in
            [(&self.happened, form.happened), (&self.steps, form.steps), (&self.details, form.details)]
        {
            area.update(cx, |area, cx| area.set_value(text, window, cx));
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(self.form(cx).text()));
        self.said = Some("Copied. Paste it wherever you like.".into());
        cx.notify();
    }

    /// Hands the report to the browser, where the person decides whether to post it.
    fn open(&mut self, cx: &mut Context<Self>) {
        let form = self.form(cx);
        let filled = form.fill();
        cx.open_url(&filled.url);
        self.said = Some(if filled.whole {
            "Your browser has it now. Nothing is posted until you send it there.".into()
        } else {
            cx.write_to_clipboard(ClipboardItem::new_string(form.text()));
            "Your browser has the first part, because not all of it fits. The whole report is copied, so you can paste it there.".into()
        });
        cx.notify();
    }
}

impl Render for Report {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let border = cx.theme().border;
        let field = |name: &'static str, hint: &'static str, area: &Entity<TextareaState>, height: f32| {
            div()
                .flex()
                .flex_col()
                .gap_1p5()
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap_2()
                        .child(div().font_weight(FontWeight::MEDIUM).child(name))
                        .child(quiet(hint, cx).min_w_0().truncate()),
                )
                .child(tab_leaves(Textarea::new(area).h(px(height)).aria_label(name).text_sm()))
        };
        let head = div()
            .h(px(57.))
            .flex_none()
            .pl_6()
            .pr_4()
            .flex()
            .items_center()
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .id("report-title")
                    .role(gpui_kit::Role::Heading)
                    .aria_label("Report a problem")
                    .flex_1()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Report a problem"),
            )
            .child(
                icon_button("report-close", Icon::Close, "Close")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Dismissed))),
            );
        let promise = div()
            .px_4()
            .py_3()
            .flex()
            .gap_3()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(border)
            .bg(cx.theme().muted)
            .child(
                icon(Icon::Show).size(px(16.)).mt(px(2.)).flex_none().text_color(cx.theme().muted_foreground),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_weight(FontWeight::MEDIUM).child(if self.after_crash {
                        "Sorry about that. This is all there is to send"
                    } else {
                        "This is all there is to send"
                    }))
                    .child(
                        quiet(
                            "NexMap sends nothing itself. Your browser opens a form with these words in it, and you decide there. Reports are public, so leave out real names and addresses.",
                            cx,
                        )
                        .mt_0p5()
                        .line_height(relative(1.5)),
                    ),
            );
        let body = div()
            .id("report-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_6()
            .flex()
            .flex_col()
            .gap_5()
            .child(promise)
            .child(field("What happened?", "And what did you expect?", &self.happened, 84.))
            .child(field("How can we make it happen?", "Step by step, if you know", &self.steps, 72.))
            .child(field(
                "About your computer",
                "Change or remove anything",
                &self.details,
                if self.after_crash { 280. } else { 166. },
            ));
        let foot = div()
            .flex_none()
            .px_6()
            .py_3()
            .flex()
            .items_center()
            .gap_2()
            .border_t_1()
            .border_color(border)
            .child(div().flex_1().min_w_0().when_some(self.said.clone(), |el, said| {
                el.child(
                    quiet(said.clone(), cx)
                        .id("report-said")
                        .role(gpui_kit::Role::Status)
                        .aria_label(said)
                        .text_color(Tone::Good.colour(cx)),
                )
            }))
            .child(
                Button::new("report-copy")
                    .outline()
                    .icon(icon(Icon::Copy))
                    .label("Copy the text")
                    .on_click(cx.listener(|this, _, _, cx| this.copy(cx))),
            )
            .child(
                Button::new("report-open")
                    .primary()
                    .icon(icon(Icon::External))
                    .label("Open in the browser")
                    .on_click(cx.listener(|this, _, _, cx| this.open(cx))),
            );
        let card = overlay::card("report", "Report a problem", cx)
            .w(px(680.))
            .h(px(700.))
            .flex()
            .flex_col()
            .child(head)
            .child(body)
            .child(foot);
        overlay::veil("report-veil", card, &self.focus, cx)
    }
}
