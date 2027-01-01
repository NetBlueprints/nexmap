//! Health and what to do about it.

use std::sync::Arc;

use gpui_kit::{
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_library::{Task, VersionReason};
use nexmap_model::{DeviceType, Id};
use nexmap_rack::{
    RackReport,
    budget::{power_words, weight_words},
    health::Band,
    placement::Slot,
    suggestions::{self, Severity, Suggestion, apply_safe_fixes},
};

use super::{
    bits::{bars, meter, section},
    paint::Ghost,
    view::RackDesigner,
};
use crate::{
    audio::{self, Sound},
    helps::Proposed,
    motion::Motion,
    theme::MONO,
    ui::{Tone, eyebrow},
    watch::{self, Wish},
};

pub fn tone(band: Band) -> Tone {
    match band {
        Band::Good => Tone::Good,
        Band::Fair => Tone::Warning,
        Band::Poor => Tone::Bad,
    }
}

fn severity(severity: Severity) -> (Tone, &'static str) {
    match severity {
        Severity::Error => (Tone::Bad, "Fix first"),
        Severity::Warn => (Tone::Warning, "Worth fixing"),
        Severity::Info => (Tone::Info, "Good to know"),
        Severity::Good => (Tone::Good, "In good shape"),
    }
}

impl RackDesigner {
    /// The score, and what it is made of.
    pub(super) fn render_health(&self, report: &RackReport, cx: &App) -> Div {
        let health = &report.health;
        // A hundred for nothing at all is no praise.
        if report.budget.used == 0 {
            let words = "There is nothing in this rack yet, so there is nothing to judge.";
            return section("Health", cx).child(
                div()
                    .debug_selector(|| "rack-health-none".into())
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(words),
            );
        }
        let score = health.score.zip(health.band()).map(|(score, band)| {
            let tone_now = tone(band);
            div()
                .flex()
                .items_end()
                .gap_2()
                .child(
                    div()
                        .text_size(px(24.))
                        .line_height(px(26.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(score.to_string()),
                )
                .child(div().pb(px(1.)).text_color(cx.theme().muted_foreground).child("/ 100"))
                .child(div().ml_auto().pb(px(3.)).child(bars(score, tone_now, cx)))
        });
        section("Health", cx)
            .children(score)
            .child(div().text_sm().child(health.biggest_risk().to_owned()))
            .child(div().flex().flex_col().gap_2().pt_1().children(health.parts.iter().map(|part| {
                let percent = part.percent();
                let band = Band::of(percent);
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(meter(part.part.label(), format!("{percent}"), Some(part.score), tone(band), cx))
                    .when(part.score < 1., |el| {
                        el.child(
                            div().text_xs().text_color(cx.theme().muted_foreground).child(part.note.clone()),
                        )
                    })
            })))
            .children(
                health
                    .open_feed
                    .clone()
                    .filter(|open| open != health.biggest_risk())
                    .map(|open| div().text_sm().debug_selector(|| "rack-open-feed".into()).child(open)),
            )
            .when_some(health.unsure.clone(), |el, words| {
                el.child(div().text_xs().text_color(cx.theme().muted_foreground).child(words))
            })
            .when(health.untagged > 0, |el| {
                let who = match health.untagged {
                    1 => "1 device has".into(),
                    n => format!("{n} devices have"),
                };
                // Where there is no score there is nothing to lower.
                let score = if health.score.is_some() { " That does not lower the score." } else { "" };
                let words = format!("{who} no asset tag or model.{score}");
                el.child(div().text_xs().text_color(cx.theme().muted_foreground).child(words))
            })
    }

    pub(super) fn render_checks(&mut self, cx: &mut Context<Self>) -> Div {
        let Some(work) = self.work.clone() else {
            return div().p_4().text_sm().text_color(cx.theme().muted_foreground).child("Working it out…");
        };
        let report = self.rack.as_ref().and_then(|r| work.analysis.rack(r.as_str()));
        let suggestions = &work.analysis.suggestions;
        let safe = suggestions.iter().filter(|s| s.fix.as_ref().is_some_and(|f| f.is_safe())).count();
        let mut out = div().flex().flex_col();
        if self.helps.read(cx).is_open() {
            return out.pt_2().child(self.helps.clone());
        }
        let tasks = watch::list(self.tasks.as_ref(), None, cx);
        if !tasks.is_empty() {
            out = out.child(section("Tasks", cx).children(tasks));
        }
        if let Some(report) = report {
            out = out.child(self.render_health(report, cx));
        }
        out = out.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px_4()
                .pt_3()
                .child(eyebrow(format!("Suggestions · {}", suggestions.len()), cx))
                .child(
                    Button::new("rack-fix-safe")
                        .xsmall()
                        .map(|b| if safe > 0 { b.primary() } else { b.outline() })
                        .disabled(safe == 0)
                        .label(if safe > 0 {
                            format!("Fix all safe ({safe})")
                        } else {
                            "Fix all safe".into()
                        })
                        .tooltip("Fills in what can be worked out, and moves nothing")
                        .on_click(cx.listener(|this, _, _, cx| this.fix_safe(cx))),
                ),
        );
        // About the whole project, so it stands by itself, over what is wrong here and there.
        out = out.child(
            div().px_4().pt_2().child(
                Button::new("rack-what-helps")
                    .debug_selector(|| "rack-what-helps".into())
                    .outline()
                    .small()
                    .w_full()
                    .label("What helps most?")
                    .tooltip("The one thing to plug in or to add that keeps most on when a feed fails")
                    .on_click(cx.listener(|this, _, window, cx| this.ask_what_helps(window, cx))),
            ),
        );
        out = out.children(self.render_remembered(cx));
        if suggestions.is_empty() {
            return out.child(
                div()
                    .px_4()
                    .py_3()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("All clear. Nothing needs doing."),
            );
        }
        let mut last = None;
        for (i, suggestion) in suggestions.iter().enumerate().take(80) {
            let (tone, word) = severity(suggestion.severity);
            if last != Some(suggestion.severity) {
                last = Some(suggestion.severity);
                out = out.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_4()
                        .pt_4()
                        .pb_1()
                        .child(div().size(px(6.)).rounded_full().bg(tone.colour(cx)))
                        .child(div().text_xs().font_weight(FontWeight::MEDIUM).child(word)),
                );
            }
            out = out.child(self.suggestion(i, suggestion, cx));
        }
        out.pb_4()
    }

    fn suggestion(&self, i: usize, suggestion: &Suggestion, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let (objects, rack) = (suggestion.objects.clone(), suggestion.rack.clone());
        let ways: Vec<_> = suggestion.fix.iter().chain(&suggestion.ways).cloned().collect();
        let label: SharedString = suggestion.title.clone().into();
        let task = self.tasks.as_ref().filter(|_| suggestion.is_to_do()).and_then(|tasks| {
            let (session, about) = (self.session.clone(), suggestion.clone());
            let index = tasks.read(cx).index().clone();
            let made = index.for_suggestion(&suggestion.id);
            let wish = move |cx: &App| Wish::of_racks(session.read(cx).document(), &about);
            let id = ElementId::Name(format!("rack-task-{i}").into());
            watch::button(Some(tasks), id, &suggestion.title, made, wish, cx)
        });
        super::bits::row(("rack-suggestion", i), label, false, cx)
            .mx_2()
            .flex_col()
            .items_start()
            .gap_1()
            .py_2()
            .on_click(cx.listener(move |this, _, _, cx| this.show_objects(&objects, rack.as_ref(), cx)))
            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(suggestion.title.clone()))
            .child(div().text_xs().text_color(theme.muted_foreground).child(suggestion.detail.clone()))
            .child(
                div()
                    .mt_1()
                    .flex()
                    .items_center()
                    .gap_1()
                    .flex_wrap()
                    .children(ways.into_iter().enumerate().map(|(n, fix)| {
                        let words = fix.label();
                        let id = ElementId::NamedInteger(format!("rack-fix-{n}").into(), i as u64);
                        Button::new(id)
                            .debug_selector(|| format!("rack-fix-{words}"))
                            .xsmall()
                            .outline()
                            .label(words.clone())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                let (mut count, unit) = (0, this.unit);
                                let changed = this.edit(&words, cx, |d| count = fix.apply(d, unit));
                                if changed {
                                    audio::play(Sound::Success, cx);
                                    this.say_done(crate::helps::done(&words), cx);
                                } else if count == 0 {
                                    this.refuse("There is nothing left to change here.", cx);
                                }
                            }))
                    }))
                    .children(self.replace_way(i, suggestion, cx))
                    .children(self.way_on(i, &suggestion.id, cx))
                    .children(task),
            )
    }

    /// For a switch that gives no power: another one in its place.
    fn replace_way(&self, i: usize, about: &Suggestion, cx: &mut Context<Self>) -> Option<Button> {
        let on = about.objects.last().filter(|_| about.id.starts_with("cable-power-"))?.clone();
        let is_switch = self.floor.device(&on).is_some_and(|d| d.device_type == DeviceType::Switch);
        (is_switch && self.can_replace(&on)).then(|| {
            Button::new(("rack-replace-switch", i))
                .debug_selector(|| "rack-replace-switch".into())
                .xsmall()
                .outline()
                .label("Replace by a PoE switch\u{2026}")
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.open_replace(&on, true, window, cx);
                }))
        })
    }

    /// A button for what has more to it than a fix.
    fn way_on(&self, i: usize, id: &str, cx: &mut Context<Self>) -> Option<Button> {
        let patch = match id {
            suggestions::UNCABLED => true,
            suggestions::LOOSE | suggestions::OTHER_PORTS | suggestions::OTHER_DEVICES => false,
            _ => return None,
        };
        let button = Button::new(("rack-way-on", i)).xsmall().outline();
        Some(if patch {
            button.debug_selector(|| "rack-patch-links".into()).label("Patch from the diagram").on_click(
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.open_patch(window, cx);
                }),
            )
        } else {
            button.label("Show them").on_click(cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.show_schedule(Some(super::view::Schedule::Compare), cx);
            }))
        })
    }

    /// Opens the list of what would help most, beside the suggestions.
    pub fn ask_what_helps(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = super::view::Tab::Checks;
        self.inspector_open = Some(true);
        if f32::from(self.root.get().size.width) < super::screen::WIDE {
            self.library_open = Some(false);
        }
        // A feed that has failed would cover what the list shows.
        if self.failure.is_some() {
            self.fail_feed(None, cx);
        }
        self.helps.update(cx, |helps, cx| helps.ask(window, cx));
        cx.notify();
    }

    /// Shows a change on the racks as it would be, or no longer.
    pub(super) fn propose(&mut self, proposed: Option<Arc<Proposed>>, bring: bool, cx: &mut Context<Self>) {
        if let Some(shown) = proposed.as_ref().filter(|_| bring && self.shows_helps())
            && let Some(rack) = shown.rack.clone()
        {
            self.go_to_rack(rack, cx);
            let slot = shown.device.as_ref().map(Slot::of);
            // A strip stands at the back as a rule, and is looked at from there.
            if let Some(side) = slot.map(|s| s.side).filter(|side| *side != self.side && !self.space.on) {
                self.show_side(side, cx);
            }
        }
        self.proposed.turn(proposed, cx.background_executor().now(), Motion::of(cx));
        cx.notify();
    }

    /// The list of what helps most is what one looks at. Beside the details it goes on, and shows
    /// nothing on the racks.
    pub(super) fn shows_helps(&self) -> bool {
        self.tab == super::view::Tab::Checks && self.inspector_open != Some(false)
    }

    /// Whether a strip that would help is shown on the racks. Used by tests.
    pub fn is_proposing(&self) -> bool {
        self.proposed_strip().is_some()
    }

    /// The strip that a proposed change would add, where it would stand.
    pub(super) fn proposed_strip(&self) -> Option<Ghost> {
        let shown = self.proposed.now().filter(|_| self.shows_helps())?;
        let device = shown.device.as_ref()?;
        Some(Ghost {
            rack: self.floor.place_of(shown.rack.as_ref()?)?,
            slot: Slot::of(device),
            fits: true,
            label: device.name.clone().into(),
            reason: None,
        })
    }

    /// Applies every fix that only fills in blanks.
    pub fn fix_safe(&mut self, cx: &mut Context<Self>) {
        let Some(work) = self.work.clone() else { return };
        let (mut count, unit) = (0, self.unit);
        let fixed = self.session.update(cx, |session, cx| {
            session.edit_large(VersionReason::BeforeFixes, "Fix all safe", cx, |d| {
                count = apply_safe_fixes(d, &work.analysis.suggestions, unit);
            })
        });
        if fixed {
            audio::play(Sound::Success, cx);
            let things = if count == 1 { "1 thing".into() } else { format!("{count} things") };
            self.say_done(format!("Filled in {things}."), cx);
        }
    }

    /// Looks at what a task is about, or at the list of them.
    pub fn show_task(&mut self, task: Option<&Task>, cx: &mut Context<Self>) {
        self.inspector_open = Some(true);
        self.tab = super::view::Tab::Checks;
        if let Some(device) =
            task.and_then(|task| task.object.clone()).filter(|id| self.floor.device(id).is_some())
        {
            self.reveal(&device, cx);
            self.tab = super::view::Tab::Details;
        }
        cx.notify();
    }

    /// Shows this gear, with what is suggested beside it.
    pub fn show_suggested(&mut self, gear: &[Id], cx: &mut Context<Self>) {
        self.inspector_open = Some(true);
        self.show_objects(gear, None, cx);
    }

    /// Selects what a suggestion is about, and looks at it.
    fn show_objects(&mut self, objects: &[Id], rack: Option<&Id>, cx: &mut Context<Self>) {
        let devices: Vec<Id> = objects.iter().filter(|id| self.floor.device(id).is_some()).cloned().collect();
        if let Some(first) = devices.first() {
            self.reveal(first, cx);
            self.session.update(cx, |s, cx| s.select(devices.iter().cloned().collect(), false, cx));
            // Stay on the list, so the next one is a press away. What is selected now is heard of
            // later, and turns to the details.
            let this = cx.entity();
            cx.defer(move |cx| {
                this.update(cx, |this, cx| {
                    this.tab = super::view::Tab::Checks;
                    cx.notify();
                });
            });
        } else if let Some(cable) = objects.iter().find(|c| self.document().rack_cables.contains(c.as_str()))
        {
            self.choose_cable(cable.clone(), cx);
            self.tab = super::view::Tab::Checks;
        } else if let Some(rack) = rack {
            self.go_to_rack(rack.clone(), cx);
        }
        cx.notify();
    }

    /// Selects the devices at both ends of a link, and looks at the first.
    pub(super) fn show_pair(&mut self, devices: &[Id], cx: &mut Context<Self>) {
        self.show_objects(devices, None, cx);
        self.tab = super::view::Tab::Details;
    }

    /// The racks added up, for the strip above the stage.
    pub(super) fn render_summary(&self, cx: &App) -> Option<Div> {
        let work = self.work.as_ref()?;
        let theme = cx.theme();
        let one = self.only().and_then(|i| work.analysis.rack(self.floor.racks.get(i)?.as_str()));
        let stat = |name: &'static str, value: String, bad: bool| {
            div().flex().flex_none().items_baseline().gap_1p5().child(eyebrow(name, cx)).child(
                div()
                    .font_family(MONO)
                    .text_xs()
                    .when(bad, |el| el.text_color(Tone::Bad.colour(cx)))
                    .child(value),
            )
        };
        let line = div().flex().items_center().gap_5().text_color(theme.foreground);
        Some(match one {
            Some(report) => {
                let budget = &report.budget;
                line.child(stat("Space", format!("{} of {}U", budget.used, budget.height), false))
                    .child(stat("Power", budget.power_words(), budget.over_watts()))
                    .child(stat("Weight", budget.weight_words(), budget.over_weight()))
            }
            None => {
                let fleet = &work.analysis.fleet;
                let racks = if fleet.racks == 1 { "1".into() } else { fleet.racks.to_string() };
                line.child(stat("Racks", racks, false))
                    .child(stat("Space", format!("{} of {}U", fleet.used, fleet.height), false))
                    .child(stat("Power", power_words(fleet.watts, fleet.gear, None), fleet.any_over))
                    .child(stat("Weight", weight_words(fleet.weight_kg, fleet.gear, None), fleet.any_over))
            }
        })
    }
}
