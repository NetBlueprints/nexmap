//! What the rules say about whatever is selected: which it breaks, and which would
//! break without it. Shown in the inspector.

use std::collections::HashSet;

use gpui_kit::{
    component::{ActiveTheme as _, Sizable as _, button::Button},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_engine::rules::{DeleteStake, Stake, delete_stakes, device_stakes, has_rules};
use nexmap_model::{Document, Id};

use super::{
    analysis::Analysis,
    review::Ask,
    session::{Event, Session},
};
use crate::ui::{Tone, badge, eyebrow};

#[derive(Default)]
struct Found {
    breaks: Vec<Stake>,
    holds: Vec<DeleteStake>,
}

pub struct RuleNotes {
    session: Entity<Session>,
    /// What was found, and the things it was found for.
    found: Option<(HashSet<Id>, Found)>,
    working: Option<Task<()>>,
    /// Something changed while working, so the answer on its way is old.
    stale: bool,
    _subscriptions: [Subscription; 2],
}

impl RuleNotes {
    pub fn new(session: Entity<Session>, analysis: Entity<Analysis>, cx: &mut Context<Self>) -> Self {
        let selected = cx.subscribe(&session, |this, _, event, cx| {
            if matches!(event, Event::SelectionChanged) {
                this.refresh(cx);
            }
        });
        // Once for each time the design has been checked, not for each edit.
        let checked = cx.observe(&analysis, |this, _, cx| this.refresh(cx));
        Self { session, found: None, working: None, stale: false, _subscriptions: [selected, checked] }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        let document = session.document();
        let on_drawing =
            |id: &&Id| document.devices.contains(id.as_str()) || document.links.contains(id.as_str());
        let chosen: HashSet<Id> = session.selection().iter().filter(on_drawing).cloned().collect();
        if chosen.is_empty() || !has_rules(document) {
            self.stale = false;
            if self.found.take().is_some() {
                cx.notify();
            }
            return;
        }
        if self.working.is_some() {
            self.stale = true;
            return;
        }
        self.stale = false;
        let document = document.clone();
        let work = cx.background_spawn(async move {
            let found = look(&document, &chosen);
            (chosen, found)
        });
        self.working = Some(cx.spawn(async move |this, cx| {
            let found = work.await;
            let _ = this.update(cx, |this, cx| {
                this.working = None;
                this.found = Some(found);
                if this.stale {
                    this.refresh(cx);
                }
                cx.notify();
            });
        }));
    }

    fn row(&self, stake: &Stake, detail: String, tone: Tone, fix: Option<Ask>, cx: &App) -> Div {
        let muted = cx.theme().muted_foreground;
        let session = self.session.clone();
        let label = stake.label.clone();
        div()
            .flex()
            .items_start()
            .gap_2()
            .text_xs()
            .child(div().mt(px(5.)).size(px(6.)).flex_none().rounded_full().bg(tone.colour(cx)))
            .child(div().flex_1().min_w_0().child(label.clone()).child(div().text_color(muted).child(detail)))
            .when(stake.enforced, |el| el.child(badge(Tone::Neutral, "Enforced", cx)))
            .children(fix.map(|ask| {
                Button::new(ElementId::Name(format!("fix-{}", stake.rule).into()))
                    .outline()
                    .xsmall()
                    .label("Fix")
                    .accessibility_label(format!("Fix: {label}"))
                    .on_click(move |_, _, cx| {
                        session.update(cx, |_, cx| cx.emit(Event::Propose(ask.clone())));
                    })
            }))
    }
}

fn look(document: &Document, chosen: &HashSet<Id>) -> Found {
    if let Some(device) =
        chosen.iter().next().filter(|id| chosen.len() == 1 && document.devices.contains(id.as_str()))
    {
        let stakes = device_stakes(document, device);
        let alone = |stake| DeleteStake { stake, together: false };
        return Found { breaks: stakes.breaks, holds: stakes.holds_up.into_iter().map(alone).collect() };
    }
    Found { breaks: Vec::new(), holds: delete_stakes(document, chosen) }
}

impl Render for RuleNotes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session = self.session.read(cx);
        let current = self.found.as_ref().filter(|(ids, _)| {
            // Notes and zones have no part in the rules, so they do not count here.
            ids.is_subset(session.selection())
        });
        let Some((ids, found)) = current else { return Empty.into_any_element() };
        let muted = cx.theme().muted_foreground;
        let device = ids.iter().next().filter(|_| ids.len() == 1);
        let quiet = found.breaks.is_empty() && found.holds.is_empty();
        let group = |name: &'static str, rows: Vec<Div>| {
            (!rows.is_empty()).then(|| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(div().text_xs().text_color(muted).child(name))
                    .children(rows)
            })
        };
        let breaks = found.breaks.iter().map(|stake| {
            let ask = device.map(|id| Ask::Device { rule: stake.rule.clone(), device: id.clone() });
            self.row(stake, stake.detail.clone(), Tone::Warning, ask, cx)
        });
        let breaks = group("Breaks", breaks.collect());
        let holds = found.holds.iter().map(|held| {
            let together = if held.together { ", because these go together" } else { "" };
            let detail = format!(
                "Without {}: {}{together}",
                if ids.len() == 1 { "it" } else { "them" },
                held.stake.detail
            );
            self.row(&held.stake, detail, Tone::Neutral, None, cx)
        });
        let holds = group("Holds up", holds.collect());
        div()
            .id("rule-notes")
            .role(Role::Group)
            .aria_label("Rules")
            .flex()
            .flex_col()
            .gap_2p5()
            .px_3()
            .py_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(eyebrow("Rules", cx))
            .children(breaks)
            .children(holds)
            .when(quiet, |el| {
                let text = if ids.len() == 1 {
                    "Breaks no rule, and none depends on it."
                } else {
                    "No rule depends on these."
                };
                el.child(div().text_xs().text_color(muted).child(text))
            })
            .into_any_element()
    }
}
