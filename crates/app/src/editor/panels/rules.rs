//! Promises the design keeps.

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        input::{Input, InputEvent, InputState},
        switch::Switch,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::rules::{
    BuiltIn, Offender, Suggested, Violation, find_restated, has_minimum, has_rules, is_checkable, parse_rule,
    rule_label,
};
use nexmap_model::{CustomRule, Document, Id};

use super::{Panel, bar};
use crate::{
    assets::icon,
    audio::{self, Sound},
    editor::{
        actions::{LoadRules, SaveRules},
        fields::icon_button,
        review::Ask,
        session::{Notice, Session},
    },
    ui::{Tone, badge, eyebrow},
    watch::{self, Wish},
};

pub struct State {
    typed: Entity<InputState>,
    /// The rule whose reasons are shown.
    opened: Option<String>,
    list: ScrollHandle,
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
        Self { typed, opened: None, list: ScrollHandle::new(), _typing: typing }
    }
}

/// Whether breaking the rule is refused.
fn is_enforced(document: &Document, id: &str) -> bool {
    document.enforced_rules.as_ref().is_some_and(|r| r.iter().any(|r| r == id))
}

/// Which row of the list a rule has.
fn place_of(document: &Document, id: &str) -> Option<usize> {
    let own = || document.custom_rules.iter().position(|r| r.id.as_str() == id);
    let built_in = BuiltIn::ALL.iter().position(|r| r.id() == id);
    built_in.or_else(|| own().map(|at| BuiltIn::ALL.len() + at))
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

/// What becomes of a rule that is there already, and by which name when it has another.
pub fn already_here(document: &Document, rule: &CustomRule) -> Option<String> {
    let same = find_restated(document, rule)?;
    let now = rule_label(&CustomRule { min: rule.min, ..same.clone() });
    Some(match (same.min == rule.min, now == rule_label(rule)) {
        (true, true) => "Already a rule here".into(),
        (true, false) => format!("Already here as: {now}"),
        (false, true) => "Changes the rule you have".into(),
        (false, false) => format!("Changes the rule you have to: {now}"),
    })
}

/// Adds a rule and says so. Said again with another number, it changes the rule that is there
/// already, and one that is there under another name is named. Nothing when a rule refused it,
/// which has been said.
pub fn declare(session: &mut Session, rule: CustomRule, cx: &mut Context<Session>) -> Option<Notice> {
    let label = rule_label(&rule);
    let Some(same) = find_restated(session.document(), &rule).cloned() else {
        let added = session.edit("Add rule", cx, |document| drop(document.custom_rules.insert(rule)));
        return added.then(|| Notice::done(format!("Added: {label}")));
    };
    let now = rule_label(&CustomRule { min: rule.min, ..same.clone() });
    if has_minimum(&rule.kind) && same.min != rule.min {
        let change = |document: &mut Document| {
            document.custom_rules.update(same.id.as_str(), |r| r.min = rule.min);
        };
        return session.edit("Change rule", cx, change).then(|| Notice::done(format!("Changed to: {now}")));
    }
    Some(Notice::remark(match now == label {
        true => "That rule is already here.".to_owned(),
        false => format!("That rule is already here as: {now}"),
    }))
}

impl Panel {
    fn add_typed_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.rules.typed.read(cx).value();
        let document = self.session.read(cx).document();
        let Some(rule) = parse_rule(document, &text) else { return };
        // A new one is seen in the list. What became of one that was there needs words.
        let is_new = find_restated(document, &rule).is_none();
        self.session.update(cx, |session, cx| match declare(session, rule, cx) {
            Some(_) if is_new => audio::play(Sound::Success, cx),
            Some(notice) => session.tell(notice, cx),
            None => {}
        });
        self.rules.typed.update(cx, |input, cx| input.set_value("", window, cx));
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
        let analysis = self.analysis.read(cx);
        let unmatched = analysis.unmatched.iter().find(|u| declared && u.rule == id).cloned();
        let status = match (declared, checkable, broken, &unmatched) {
            (false, ..) => None,
            (_, false, ..) => Some((Tone::Neutral, "Not checked".to_owned())),
            (_, _, Some(v), _) => Some((Tone::Bad, v.todo())),
            (_, _, _, Some(nothing)) => Some((Tone::Neutral, nothing.word.to_owned())),
            _ => Some((Tone::Good, "Kept".to_owned())),
        };
        let status = status.map(|(tone, word)| {
            let seen = word.clone();
            badge(tone, word, cx).debug_selector(move || format!("rule-is-{seen}"))
        });
        let opened = self.rules.opened.as_ref() == Some(&id);
        // Worked out with the rest of the checks. Devices that are gone since are left out.
        let mut reasons = Vec::new();
        if opened && let Some(found) = self.analysis.read(cx).reasons.get(&id) {
            reasons.extend(found.iter().filter(|o| {
                document.devices.contains(o.id.as_str()) || document.subnets.contains(o.id.as_str())
            }));
        }
        let reasons: Vec<Offender> = reasons.into_iter().cloned().collect();
        let more = broken.map_or(0, |v| v.objects.len()).saturating_sub(reasons.len());
        let on = is_enforced(document, &id);
        let (key, switch) = (id.clone(), id.clone());
        let controls = div()
            .debug_selector(|| format!("rule-controls-{id}"))
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x_3()
            .gap_y_1()
            .py_1()
            .children(tail)
            .children(status)
            .when(unmatched.is_some() || broken.is_some_and(|v| !v.objects.is_empty()), |el| {
                el.child(
                    Button::new(ElementId::Name(format!("why-{id}").into()))
                        .outline()
                        .xsmall()
                        .label(if opened { "Hide" } else { "Why" })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.rules.opened = (!opened).then(|| key.clone());
                            // What it says stands below the row, which may be the last one in view.
                            if !opened {
                                let own = place_of(this.session.read(cx).document(), &key);
                                own.into_iter().for_each(|row| this.rules.list.scroll_to_item(row));
                            }
                            cx.notify();
                        })),
                )
            })
            .children(broken.and_then(|broken| {
                let index = self.tasks.as_ref()?.read(cx).index().clone();
                let button_id = ElementId::Name(format!("task-{id}").into());
                let (about, made) = (broken.clone(), index.for_rule(&id));
                let session = self.session.clone();
                let wish = move |cx: &App| Wish::of_rule(session.read(cx).document(), &about);
                watch::button(self.tasks.as_ref(), button_id, &label, made, wish, cx)
            }))
            .children(broken.map(|_| {
                let ask = Ask::Rule(id.clone());
                Button::new(ElementId::Name(format!("fix-{id}").into()))
                    .outline()
                    .xsmall()
                    .label("Fix")
                    .accessibility_label(format!("Fix: {label}"))
                    .tooltip("Shows what would change first")
                    .on_click(cx.listener(move |this, _, _, cx| this.propose(ask.clone(), cx)))
            }))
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
            });
        div()
            .flex()
            .flex_col()
            .border_b_1()
            .border_color(border.opacity(0.7))
            .child(
                div()
                    .flex()
                    .gap_3()
                    .px_4()
                    .py_0p5()
                    .child(div().flex_none().w(px(30.)).h(px(32.)).flex().items_center().child(lead))
                    .child(
                        // The name keeps its width. What does not fit beside it goes below.
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_x_3()
                            .child(
                                div()
                                    .debug_selector(|| format!("rule-name-{id}"))
                                    .flex_auto()
                                    .min_w_0()
                                    .py_1p5()
                                    .text_sm()
                                    .when(!declared, |el| el.text_color(muted))
                                    .child(label.clone()),
                            )
                            .child(controls),
                    ),
            )
            .children(unmatched.filter(|_| opened && broken.is_none()).map(|nothing| {
                // Under the name.
                div()
                    .debug_selector(|| format!("rule-why-{id}"))
                    .flex()
                    .gap_3()
                    .px_4()
                    .pb_2()
                    .text_xs()
                    .text_color(muted)
                    .child(div().flex_none().w(px(30.)))
                    .child(div().flex_1().min_w_0().child(nothing.why))
            }))
            .when(!reasons.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .pl(px(48.))
                        .pb_2()
                        .children(reasons.into_iter().map(|o| {
                            let target = o.id.clone();
                            let ask = Ask::Device { rule: id.clone(), device: o.id.clone() };
                            let mend = format!("mend-{id}-{}", o.id);
                            let fixable = document.devices.contains(o.id.as_str());
                            let named = format!("Fix {}", o.name);
                            let row = div()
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
                                }));
                            div().flex().items_center().gap_2().child(row).when(fixable, |el| {
                                el.child(
                                    Button::new(ElementId::Name(mend.into()))
                                        .ghost()
                                        .xsmall()
                                        .label("Fix")
                                        .accessibility_label(named)
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| this.propose(ask.clone(), cx)),
                                        ),
                                )
                            })
                        }))
                        .when(more > 0, |el| {
                            el.child(
                                div().px_2().text_xs().text_color(muted).child(format!("And {more} more.")),
                            )
                        }),
                )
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
            (Some(rule), _) => {
                already_here(&document, rule).unwrap_or_else(|| format!("Adds: {}", rule_label(rule)))
            }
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
        let said = match (violations.len(), has_rules(&document)) {
            (_, false) => "Turn on a rule, or say one in plain words.",
            (0, _) => self.analysis.read(cx).none_broken(&document),
            (1, _) => "One rule is not kept.",
            _ => "Some rules are not kept.",
        };
        let header = bar(cx)
            .child(
                div()
                    .debug_selector(|| format!("rules-say-{said}"))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(muted)
                    .child(said),
            )
            .child(
                Button::new("load-rules")
                    .outline()
                    .xsmall()
                    .icon(icon(Icon::Import))
                    .label("Load rules")
                    .tooltip("From a rules file, or from another design")
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(LoadRules), cx)),
            )
            .child(
                Button::new("save-rules")
                    .outline()
                    .xsmall()
                    .icon(icon(Icon::Export))
                    .label("Save rules")
                    .tooltip("As a file, to use in other designs")
                    .disabled(!has_rules(&document))
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(SaveRules), cx)),
            )
            .when(violations.len() > 1, |el| {
                el.child(
                    Button::new("fix-rules")
                        .outline()
                        .xsmall()
                        .label("Fix all")
                        .tooltip("Shows what would change first")
                        .on_click(cx.listener(|this, _, _, cx| this.propose(Ask::AllRules, cx))),
                )
            });
        let body = div().id("rules").flex_1().min_h_0().w_full().overflow_x_scroll().child(
            div()
                .flex()
                .h_full()
                .min_w(px(560.))
                .child(
                    div()
                        .id("rule-list")
                        .debug_selector(|| "rule-list".into())
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.rules.list)
                        .children(rows),
                )
                .child(
                    div()
                        .id("new-rule")
                        .flex_none()
                        // In a narrow window it gives way with the rest, and is never cut off.
                        .w(relative(0.44))
                        .max_w(px(310.))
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
                                .child(div().flex_1().debug_selector(|| "rule-typed".into()).child(
                                    Input::new(&self.rules.typed).small().aria_label("A rule in plain words"),
                                ))
                                .child(
                                    Button::new("add-rule")
                                        .outline()
                                        .small()
                                        .label("Add")
                                        .disabled(read.is_none())
                                        .on_click(
                                            cx.listener(|this, _, window, cx| {
                                                this.add_typed_rule(window, cx)
                                            }),
                                        ),
                                ),
                        )
                        .child(div().text_xs().text_color(muted).child(echo))
                        .child(div().pt_2().child(eyebrow("Already true of this design", cx)))
                        .when(quiet, |el| {
                            el.child(div().text_xs().text_color(muted).child("Nothing to suggest yet."))
                        })
                        .children(ideas),
                ),
        );
        div().size_full().flex().flex_col().child(header).child(body).into_any_element()
    }
}
