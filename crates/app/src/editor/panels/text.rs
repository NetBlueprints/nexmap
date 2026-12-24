//! The design as text that can be edited and put back.

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{InputEvent, Textarea, TextareaState},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_library::VersionReason;
use nexmap_plan::nextext::{self, NexTextPlan, Parsed, Severity};

use super::{Panel, bar};
use crate::{
    audio::{self, Sound},
    theme::MONO,
    ui::{Tone, badge, eyebrow},
};

pub struct State {
    typed: Entity<TextareaState>,
    /// The text no longer says what the design does, because the design changed.
    pub stale: bool,
    /// The text as it was last written from the design.
    written: SharedString,
    parsed: Parsed,
    plan: Option<NexTextPlan>,
    /// The person has seen what will be lost.
    confirming: bool,
    _typing: Subscription,
}

impl State {
    pub fn new(window: &mut Window, cx: &mut Context<Panel>) -> Self {
        let typed = cx.new(|cx| {
            TextareaState::new(window, cx).placeholder(
                "router R1 vendor=Cisco\nswitch SW1\nR1 - SW1 vlan=10\nsubnet 10.0.0.0/24 name=Office",
            )
        });
        let typing = cx.subscribe(&typed, |this: &mut Panel, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.read_text(cx);
            }
        });
        Self {
            typed,
            stale: true,
            written: SharedString::default(),
            parsed: Parsed::default(),
            plan: None,
            confirming: false,
            _typing: typing,
        }
    }
}

impl Panel {
    fn read_text(&mut self, cx: &mut Context<Self>) {
        let text = self.text.typed.read(cx).value();
        self.text.parsed = nextext::parse(&text);
        self.text.confirming = false;
        self.text.plan = (!self.text.parsed.has_errors())
            .then(|| nextext::plan(self.session.read(cx).document(), &self.text.parsed));
        cx.notify();
    }

    /// Writes the design out, unless the person has text of their own.
    fn write_text(&mut self, force: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.text.stale = false;
        let untouched = self.text.typed.read(cx).value() == self.text.written;
        if untouched || force {
            let text: SharedString = nextext::serialise(self.session.read(cx).document()).into();
            self.text.written = text.clone();
            self.text.typed.update(cx, |input, cx| input.set_value(text, window, cx));
        }
        self.read_text(cx);
    }

    /// Puts text in the editor, as if it had been typed.
    pub fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.write_text(true, window, cx);
        self.text.typed.update(cx, |input, cx| input.set_value(text.to_owned(), window, cx));
        self.read_text(cx);
    }

    fn apply_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plan) = &self.text.plan else { return };
        if !plan.describe_losses().is_empty() && !self.text.confirming {
            self.text.confirming = true;
            cx.notify();
            return;
        }
        let parsed = self.text.parsed.clone();
        let applied = self.session.update(cx, |session, cx| {
            session.edit_large(VersionReason::BeforeNexText, "Apply text", cx, |document| {
                drop(nextext::apply(document, &parsed));
            })
        });
        if applied {
            audio::play(Sound::Success, cx);
            self.canvas.update(cx, |canvas, cx| canvas.fit(cx));
        }
        self.write_text(true, window, cx);
    }

    pub(super) fn next_text(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.text.stale {
            self.write_text(false, window, cx);
        }
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let state = &self.text;
        let losses = state.plan.as_ref().map(NexTextPlan::describe_losses).unwrap_or_default();
        let ready = state.plan.as_ref().is_some_and(|p| !p.is_empty());
        let (tone, summary) = match &state.plan {
            None => (Tone::Bad, "Some lines cannot be read".to_owned()),
            Some(plan) if plan.is_empty() => (Tone::Good, "The same as the drawing".to_owned()),
            Some(plan) => (Tone::Info, plan.summary()),
        };
        let problems = state.parsed.problems.iter().take(100).map(|p| {
            let tone = if p.severity == Severity::Error { Tone::Bad } else { Tone::Warning };
            div()
                .flex()
                .gap_2p5()
                .py_1()
                .text_xs()
                .child(
                    div()
                        .flex_none()
                        .w(px(48.))
                        .font_family(MONO)
                        .text_color(tone.colour(cx))
                        .child(if p.line == 0 { "Text".to_owned() } else { format!("Line {}", p.line) }),
                )
                .child(div().min_w_0().child(p.message.clone()))
        });
        let confirming = state.confirming && !losses.is_empty();
        let help = [
            ("switch SW1 vendor=Cisco", "adds a device"),
            ("R1 - SW1 vlan=10", "connects two"),
            ("subnet 10.0.0.0/24 name=Office", "adds a range"),
            ("vlan 10 name=Staff", "names a VLAN"),
        ];
        let side = div()
            .id("text-side")
            .flex()
            .flex_col()
            .flex_none()
            .w(px(330.))
            .h_full()
            .overflow_y_scroll()
            .p_4()
            .gap_2()
            .border_l_1()
            .border_color(border)
            .when(confirming, |el| {
                el.child(eyebrow("This removes", cx))
                    .children(losses.iter().take(60).map(|l| div().text_xs().child(l.clone())))
            })
            .when(!confirming && !state.parsed.problems.is_empty(), |el| {
                el.child(eyebrow("To put right", cx)).children(problems)
            })
            .when(!confirming && state.parsed.problems.is_empty(), |el| {
                el.child(eyebrow("One thing on each line", cx)).children(help.map(|(line, what)| {
                    div()
                        .flex()
                        .flex_col()
                        .text_xs()
                        .child(div().font_family(MONO).child(line))
                        .child(div().text_color(muted).child(what))
                }))
            });
        let label = match (confirming, losses.len()) {
            (true, _) => "Remove these and apply",
            _ => "Apply to the drawing",
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                bar(cx)
                    .child(badge(tone, summary, cx))
                    .child(div().flex_1())
                    .child(
                        Button::new("rewrite")
                            .ghost()
                            .small()
                            .label("Start again from the drawing")
                            .on_click(cx.listener(|this, _, window, cx| this.write_text(true, window, cx))),
                    )
                    .child(
                        Button::new("apply")
                            .small()
                            .map(|b| if confirming { b.danger() } else { b.primary() })
                            .label(label)
                            .disabled(!ready)
                            .on_click(cx.listener(|this, _, window, cx| this.apply_text(window, cx))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div().flex_1().min_w_0().h_full().p_2().child(
                            Textarea::new(&self.text.typed)
                                .h(relative(1.))
                                .font_family(MONO)
                                .text_xs()
                                .aria_label("The design as text"),
                        ),
                    )
                    .child(side),
            )
            .into_any_element()
    }
}
