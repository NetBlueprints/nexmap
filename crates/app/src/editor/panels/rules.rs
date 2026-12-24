//! Promises the design keeps.

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::Button,
        input::{Input, InputEvent, InputState},
        switch::Switch,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::rules::{
    BuiltIn, Suggested, Violation, explain, find_restated, has_minimum, is_checkable, parse_rule, rule_label,
};
use nexmap_model::{Document, Id};

use super::Panel;
use crate::{
    audio::{self, Sound},
    editor::fields::icon_button,
    ui::{Tone, badge, eyebrow},
};

pub struct State {
    typed: Entity<InputState>,
    /// The broken rule whose reasons are shown.
    opened: Option<String>,
    _typing: Subscription,
}

impl State {
    pub fn new(window: &mut Window, cx: &mut Context<Panel>) -> Self {
        let typed = cx.new(|cx| InputState::new(window, cx).placeholder("Every camera lives in CCTV"));
        let typing = cx.subscribe_in(&typed, window, |this: &mut Panel, _, event, window, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => this.add_typed_rule(window, cx),
            _ => {}
        });
        Self { typed, opened: None, _typing: typing }
    }
}

/// Whether breaking the rule is refused.
fn is_enforced(document: &Document, id: &str) -> bool {
    document.enforced_rules.as_ref().is_some_and(|r| r.iter().any(|r| r == id))
}

fn enforce(document: &mut Document, id: &str, on: bool) {
    let rules = document.enforced_rules.get_or_insert_default();
    rules.retain(|r| r != id);
    if on {
        rules.push(id.to_owned());
    }
    if rules.is_empty() {
        document.enforced_rules = None;
    }
}

impl Panel {
    fn add_typed_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.rules.typed.read(cx).value();
        let document = self.session.read(cx).document();
        let Some(rule) = parse_rule(document, &text) else { return };
        let same = find_restated(document, &rule).map(|r| r.id.clone());
        self.edit("Add rule", cx, |document| {
            // Said again with another number, it changes the rule already there.
            match same {
                Some(id) => drop(document.custom_rules.update(id.as_str(), |r| r.min = rule.min)),
                None => drop(document.custom_rules.insert(rule)),
            }
        });
        self.rules.typed.update(cx, |input, cx| input.set_value("", window, cx));
        audio::play(Sound::Success, cx);
    }

    /// One rule: whether it is kept, what breaks it, and whether it is enforced.
    #[allow(clippy::too_many_arguments)]
    fn rule_row(
        &self,
        id: String,
        label: SharedString,
        lead: AnyElement,
        declared: bool,
        checkable: bool,
        broken: Option<&Violation>,
        document: &Document,
        tail: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let (muted, border, hover, ring) = (theme.muted_foreground, theme.border, theme.accent, theme.ring);
        let status = match (declared, checkable, broken) {
            (false, ..) => None,
            (_, false, _) => Some(badge(Tone::Neutral, "Not checked", cx)),
            (_, _, Some(v)) => Some(badge(Tone::Bad, v.todo(), cx)),
            _ => Some(badge(Tone::Good, "Kept", cx)),
        };
        let opened = self.rules.opened.as_ref() == Some(&id);
        let reasons = broken.filter(|_| opened).map(|v| explain(document, v)).unwrap_or_default();
        let on = is_enforced(document, &id);
        let (key, switch) = (id.clone(), id.clone());
        div()
            .flex()
            .flex_col()
            .border_b_1()
            .border_color(border.opacity(0.7))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .min_h(px(36.))
                    .px_4()
                    .child(div().flex_none().w(px(30.)).child(lead))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .when(!declared, |el| el.text_color(muted))
                            .child(label.clone()),
                    )
                    .children(tail)
                    .children(status)
                    .when(broken.is_some_and(|v| !v.objects.is_empty()), |el| {
                        el.child(
                            Button::new(ElementId::Name(format!("why-{id}").into()))
                                .outline()
                                .xsmall()
                                .label(if opened { "Hide" } else { "Why" })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.rules.opened = (!opened).then(|| key.clone());
                                    cx.notify();
                                })),
                        )
                    })
                    .when(declared, |el| {
                        el.child(
                            Switch::new(ElementId::Name(format!("enforce-{switch}").into()))
                                .small()
                                .checked(on)
                                .label("Enforce")
                                .tooltip("Take back any edit that would break this rule")
                                .on_change(cx.listener(move |this, on: &bool, _, cx| {
                                    let (id, on) = (switch.clone(), *on);
                                    this.edit("Enforce rule", cx, |document| enforce(document, &id, on));
                                    audio::play(Sound::Toggle, cx);
                                })),
                        )
                    }),
            )
            .when(!reasons.is_empty(), |el| {
                el.child(div().flex().flex_col().pl(px(48.)).pb_2().children(
                    reasons.into_iter().take(40).map(|o| {
                        let target = o.id.clone();
                        div()
                            .id(ElementId::Name(format!("offender-{id}-{}", o.id).into()))
                            .tab_index(0)
                            .role(Role::Button)
                            .aria_label(format!("{}: {}", o.name, o.reason))
                            .flex()
                            .gap_2()
                            .px_2()
                            .py_0p5()
                            .text_xs()
                            .rounded(px(3.))
                            .border_1()
                            .border_color(transparent_black())
                            .cursor_pointer()
                            .hover(|el| el.bg(hover))
                            .focus_visible(|el| el.border_color(ring))
                            .child(div().font_weight(FontWeight::MEDIUM).child(o.name))
                            .child(div().text_color(muted).child(o.reason))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.go_to(std::slice::from_ref(&target), cx)
                            }))
                    }),
                ))
            })
            .into_any_element()
    }

    pub(super) fn rules(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let document = self.session.read(cx).document().clone();
        let analysis = self.analysis.read(cx);
        let (violations, suggestions) = (analysis.violations.clone(), analysis.suggestions.clone());
        let broken = |id: &str| violations.iter().find(|v| v.rule == id);
        let mut rows = Vec::new();
        for rule in BuiltIn::ALL {
            let id = rule.id();
            let declared = document.invariants.iter().any(|r| r == id);
            let lead = Switch::new(id)
                .small()
                .checked(declared)
                .accessibility_label(rule.label())
                .tooltip(rule.description())
                .on_change(cx.listener(move |this, on: &bool, _, cx| {
                    let on = *on;
                    this.edit("Rule", cx, |document| {
                        document.invariants.retain(|r| r != id);
                        if on {
                            document.invariants.push(id.to_owned());
                        } else {
                            enforce(document, id, false);
                        }
                    });
                    audio::play(Sound::Toggle, cx);
                }))
                .into_any_element();
            rows.push(self.rule_row(
                id.to_owned(),
                rule.label().into(),
                lead,
                declared,
                true,
                broken(id),
                &document,
                None,
                cx,
            ));
        }
        for rule in document.custom_rules.iter() {
            let (id, less, more) = (rule.id.clone(), rule.id.clone(), rule.id.clone());
            let lead =
                icon_button(ElementId::Name(format!("drop-{id}").into()), Icon::Close, "Remove this rule")
                    .xsmall()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit("Remove rule", cx, |document| {
                            document.custom_rules.remove(id.as_str());
                            enforce(document, id.as_str(), false);
                        });
                    }))
                    .into_any_element();
            let step = |id: Id, by: f64| {
                move |this: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    let id = id.clone();
                    this.edit("Rule minimum", cx, |document| {
                        document.custom_rules.update(id.as_str(), |r| r.min = (r.min + by).clamp(1., 500.));
                    });
                }
            };
            let tail = has_minimum(&rule.kind).then(|| {
                div()
                    .flex()
                    .child(
                        icon_button(
                            ElementId::Name(format!("less-{less}").into()),
                            Icon::Minus,
                            "Ask for one fewer",
                        )
                        .xsmall()
                        .disabled(rule.min <= 1.)
                        .on_click(cx.listener(step(less, -1.))),
                    )
                    .child(
                        icon_button(
                            ElementId::Name(format!("more-{more}").into()),
                            Icon::Plus,
                            "Ask for one more",
                        )
                        .xsmall()
                        .on_click(cx.listener(step(more, 1.))),
                    )
                    .into_any_element()
            });
            rows.push(self.rule_row(
                rule.id.to_string(),
                rule_label(rule).into(),
                lead,
                true,
                is_checkable(rule),
                broken(rule.id.as_str()),
                &document,
                tail,
                cx,
            ));
        }

        let typed = self.rules.typed.read(cx).value();
        let read = parse_rule(&document, &typed);
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let echo = match (&read, typed.trim().is_empty()) {
            (Some(rule), _) => format!("Adds: {}", rule_label(rule)),
            (_, true) => "Name devices by role, or by type when they have no role.".into(),
            _ => "Try: every access switch connects to at least 2 core switches.".into(),
        };
        let ideas: Vec<AnyElement> = suggestions
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let rule = s.rule.clone();
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .py_1()
                    .child(div().flex_1().min_w_0().text_xs().child(s.label.clone()))
                    .child(
                        Button::new(ElementId::Name(format!("adopt-{i}").into()))
                            .outline()
                            .xsmall()
                            .label("Keep it")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let rule = rule.clone();
                                this.edit("Add rule", cx, |document| match rule {
                                    Suggested::BuiltIn(b) => document.invariants.push(b.id().to_owned()),
                                    Suggested::Custom(r) => drop(document.custom_rules.insert(*r)),
                                });
                                audio::play(Sound::Success, cx);
                            })),
                    )
                    .into_any_element()
            })
            .collect();
        let quiet = ideas.is_empty();
        div()
            .id("rules")
            .size_full()
            .overflow_x_scroll()
            .child(
                div()
                    .flex()
                    .h_full()
                    .min_w(px(760.))
                    .child(
                        div().id("rule-list").flex_1().min_w_0().h_full().overflow_y_scroll().children(rows),
                    )
                    .child(
                        div()
                            .id("new-rule")
                            .flex_none()
                            .w(px(310.))
                            .h_full()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .p_4()
                            .border_l_1()
                            .border_color(border)
                            .child(eyebrow("Say it in plain words", cx))
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .child(
                                        div().flex_1().child(
                                            Input::new(&self.rules.typed)
                                                .small()
                                                .aria_label("A rule in plain words"),
                                        ),
                                    )
                                    .child(
                                        Button::new("add-rule")
                                            .outline()
                                            .small()
                                            .label("Add")
                                            .disabled(read.is_none())
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.add_typed_rule(window, cx)
                                            })),
                                    ),
                            )
                            .child(div().text_xs().text_color(muted).child(echo))
                            .child(div().pt_2().child(eyebrow("Already true of this design", cx)))
                            .when(quiet, |el| {
                                el.child(div().text_xs().text_color(muted).child("Nothing to suggest yet."))
                            })
                            .children(ideas),
                    ),
            )
            .into_any_element()
    }
}
