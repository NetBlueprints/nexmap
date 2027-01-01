//! What NexMap found wrong, and how well the design would cope with a failure.

use std::{ops::Range, rc::Rc};

use gpui_kit::{
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Icon, Scene};
use nexmap_engine::{Code, Issue, Severity, topology::display_name};
use nexmap_model::Id;
use nexmap_plan::resilience;

use super::{Panel, PanelEvent, Slot, Tab, bar, nothing};
use crate::{
    assets::icon,
    audio::{self, Sound},
    editor::{analysis::Soundness, fields::Field, fixes, inspector::tone_of, review::Ask, spots::spot},
    theme::MONO,
    ui::{Tone, badge, eyebrow},
    watch::{self, Wish},
};

#[derive(Default)]
pub struct State {
    /// Only findings this serious.
    only: Option<Severity>,
    at: usize,
    scroll: UniformListScrollHandle,
    /// The finding last gone to, and which of the things it is about.
    turn: Option<(Issue, usize)>,
}

const ROW: f32 = 34.;

/// How the score is made, in the words of docs/guide/health-and-tests.md.
pub(crate) const SCORE_EXPLAINED: &str = "The score starts at 100. A device that cuts off all others when it fails takes 25, and one that cuts off half of them takes half that. A service that stops with it counts like a device. A port channel that disagrees takes 5, and separate pieces take 10.";

impl Panel {
    /// Goes to some things: a row in a table, or on the drawing.
    pub(super) fn go_to(&mut self, objects: &[Id], cx: &mut Context<Self>) {
        let document = self.session.read(cx).document();
        let Some(first) = objects.first() else { return };
        let tab = if document.subnets.contains(first.as_str()) {
            (Tab::IpPlan, Field::SubnetRange)
        } else if document.vlans.contains(first.as_str()) {
            (Tab::Vlans, Field::VlanNumber)
        } else {
            return self.reveal(objects.to_vec(), cx);
        };
        self.mark(tab, first.clone(), cx);
    }

    /// Opens a table with one of its fields marked.
    fn mark(&mut self, (tab, field): (Tab, Field), id: Id, cx: &mut Context<Self>) {
        self.tables.marked = Some((id, field));
        self.tables.fresh = true;
        self.calculator.open = false;
        self.open(tab, cx);
    }

    /// Goes to what a finding is about: a row in a table, a place in the tree, or the
    /// very field in the inspector. Going there again goes to the next thing it is about.
    fn go_to_finding(&mut self, issue: &Issue, cx: &mut Context<Self>) {
        let document = self.session.read(cx).document().clone();
        let count = issue.objects.len();
        self.checks.turn = match self.checks.turn.take() {
            Some((last, turn)) if last == *issue => Some((last, (turn + 1) % count.max(1))),
            _ => Some((issue.clone(), 0)),
        };
        let turn = self.checks.turn.as_ref().map_or(0, |(_, turn)| *turn);
        let Some(id) = issue.objects.get(turn).or(issue.objects.first()).cloned() else {
            let text = "This is about the design as a whole, so there is nothing to go to.";
            return self.session.update(cx, |session, cx| session.remark(text, cx));
        };
        let at = id.as_str();
        let table = if document.subnets.contains(at) {
            let gateway = matches!(
                issue.code,
                Code::SubnetNoGateway | Code::GatewayInvalid | Code::GatewayOutside | Code::GatewayUnusable
            );
            Some((Tab::IpPlan, if gateway { Field::SubnetGateway } else { Field::SubnetRange }))
        } else if document.vlans.contains(at) {
            Some((Tab::Vlans, Field::VlanNumber))
        } else {
            None
        };
        if let Some(table) = table {
            return self.mark(table, id, cx);
        }
        if document.locations.contains(at) {
            self.places.at = Some(id);
            return self.open(Tab::Places, cx);
        }
        if document.racks.contains(at) {
            self.open(Tab::Racks, cx);
            return self.show_row(&id, cx);
        }
        match spot(&document, issue, &id) {
            Some(spot) => {
                self.reveal(vec![id], cx);
                cx.emit(PanelEvent::PointOut(spot));
            }
            None => self.reveal(issue.objects.clone(), cx),
        }
    }

    fn fix(&mut self, issue: &Issue, label: &'static str, cx: &mut Context<Self>) {
        let done = self.session.update(cx, |session, cx| {
            session.edit_or_say(label, "There is nothing left to put right here.", cx, |document| {
                fixes::apply(document, issue);
            })
        });
        if done {
            audio::play(Sound::Success, cx);
        }
    }

    /// For the tour: what its steps ask for, done for the person.
    pub(crate) fn make_task_of_first(&mut self, cx: &mut Context<Self>) {
        let issues = self.analysis.read(cx).issues.clone();
        if let (Some(issue), Some(tasks)) = (issues.first(), self.tasks.clone()) {
            let wish = Wish::of(self.session.read(cx).document(), issue);
            tasks.update(cx, |tasks, cx| tasks.make(wish, cx));
        }
    }

    pub(crate) fn fix_first(&mut self, cx: &mut Context<Self>) {
        let analysis = self.analysis.read(cx);
        let first = analysis.issues.first().cloned().zip(analysis.fixes.first().copied().flatten());
        if let Some((issue, label)) = first {
            self.fix(&issue, label, cx);
        }
    }

    /// The menu of the finding that is marked in the list.
    fn finding_menu(
        menu: PopupMenu,
        panel: &WeakEntity<Self>,
        listed: &(Rc<Vec<Issue>>, Rc<Vec<usize>>),
        cx: &App,
    ) -> PopupMenu {
        let Some(this) = panel.upgrade() else { return menu };
        let state = this.read(cx);
        let Some(at) = listed.1.get(state.checks.at).copied() else { return menu };
        let Some(issue) = listed.0.get(at).cloned() else { return menu };
        let fix = state.analysis.read(cx).fixes.get(at).copied().flatten();
        let alike = listed.0.iter().filter(|other| other.code == issue.code).count();
        let (go, mend) = (this.clone(), this.clone());
        let (one, two) = (issue.clone(), issue.clone());
        let menu = menu
            .min_w(px(210.))
            .when(!issue.objects.is_empty(), |menu| {
                menu.item(PopupMenuItem::new("Go to it").icon(icon(Icon::Focus)).on_click(move |_, _, cx| {
                    go.update(cx, |this, cx| this.go_to_finding(&one, cx));
                }))
            })
            .when_some(fix, |menu, label| {
                menu.item(PopupMenuItem::new(label).icon(icon(Icon::Check)).on_click(move |_, _, cx| {
                    mend.update(cx, |this, cx| this.fix(&two, label, cx));
                }))
            });
        let document = state.session.read(cx).document();
        watch::finding_menu(menu, state.tasks.as_ref(), document, &issue, alike, cx)
    }

    pub(super) fn checks(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let analysis = self.analysis.read(cx);
        let (issues, fixes, ready) = (analysis.issues.clone(), analysis.fixes.clone(), analysis.ready);
        if !ready {
            return div().p_4().text_sm().child("Checking the design.").into_any_element();
        }
        if let Some(words) = analysis.no_power_words().filter(|_| issues.is_empty()) {
            let show = Button::new("show-no-power")
                .debug_selector(|| "show-no-power".into())
                .outline()
                .xsmall()
                .label("Show them")
                .on_click(cx.listener(|_, _, _, cx| cx.emit(super::PanelEvent::WithoutPower)));
            return nothing(
                Scene::AllClear,
                "The diagram is clear",
                format!("{words}, though. Suggestions beside the racks say what they need."),
                Some(show.into_any_element()),
                cx,
            );
        }
        if issues.is_empty() {
            return nothing(
                Scene::AllClear,
                "All clear",
                "Addresses, subnets, VLANs, links and racks are checked as you work. Nothing needs putting right.",
                None,
                cx,
            );
        }
        let count = |s: Severity| issues.iter().filter(|i| i.severity() == s).count();
        let chip = |id: &'static str,
                    label: &'static str,
                    only: Option<Severity>,
                    n: usize,
                    cx: &mut Context<Self>| {
            Button::new(id)
                .outline()
                .xsmall()
                .selected(self.checks.only == only)
                .label(format!("{label} {n}"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.checks.only = only;
                    this.checks.at = 0;
                    cx.notify();
                }))
        };
        let safe = issues.iter().zip(fixes.iter()).any(|(i, fix)| fix.is_some() && fixes::is_safe(i.code));
        let header = bar(cx)
            .child(chip("all", "All", None, issues.len(), cx))
            .child(chip("errors", "Errors", Some(Severity::Error), count(Severity::Error), cx))
            .child(chip("warnings", "Warnings", Some(Severity::Warning), count(Severity::Warning), cx))
            .child(chip("notes", "For information", Some(Severity::Info), count(Severity::Info), cx))
            .child(div().flex_1())
            .when(safe, |el| {
                el.child(
                    Button::new("fix-all")
                        .outline()
                        .small()
                        .label("Fix what is safe")
                        .tooltip("Shows every change first. One undo takes them all back.")
                        .on_click(cx.listener(|this, _, _, cx| this.propose(Ask::Safe, cx))),
                )
            });
        let only = self.checks.only;
        let shown: Rc<Vec<usize>> = Rc::new(
            issues
                .iter()
                .enumerate()
                .filter(|(_, i)| only.is_none_or(|s| i.severity() == s))
                .map(|(n, _)| n)
                .collect(),
        );
        let total = shown.len();
        self.checks.at = self.checks.at.min(total.saturating_sub(1));
        let theme = cx.theme();
        let (hover, edge, ring, muted) =
            (theme.table_hover, theme.border.opacity(0.7), theme.ring, theme.muted_foreground);
        let (rows, keys) = ((issues.clone(), shown.clone()), (issues, shown));
        let (listed, panel) = (keys.clone(), cx.weak_entity());
        let list = uniform_list(
            "issues",
            total,
            cx.processor(move |this, range: Range<usize>, _, cx| {
                let tasks = this.tasks.clone();
                let index = tasks.as_ref().map(|tasks| tasks.read(cx).index().clone());
                range
                    .filter_map(|i| {
                        let place = *rows.1.get(i)?;
                        let issue = rows.0.get(place)?.clone();
                        let tone = tone_of(issue.severity());
                        let word = match issue.severity() {
                            Severity::Error => "Error",
                            Severity::Warning => "Warning",
                            Severity::Info => "Note",
                        };
                        let fix = fixes.get(place).copied().flatten();
                        let (go, mend) = (issue.clone(), issue.clone());
                        let task = {
                            let (session, about) = (this.session.clone(), issue.clone());
                            let made = index.as_ref().and_then(|index| index.for_issue(&issue));
                            let id = ElementId::Name(format!("task-{i}").into());
                            let wish = move |cx: &App| Wish::of(session.read(cx).document(), &about);
                            watch::button(tasks.as_ref(), id, &issue.message, made, wish, cx)
                        };
                        Some(
                            div()
                                .id(i)
                                .relative()
                                .child(crate::tour::mark(format!("finding-{i}")))
                                .role(Role::Row)
                                .aria_label(format!("{word}. {}", issue.message))
                                .flex()
                                .items_center()
                                .gap_3()
                                .h(crate::settings::row(ROW, cx))
                                .w_full()
                                .px_3()
                                .border_b_1()
                                .border_color(edge)
                                .when(this.checks.at == i, |el| el.bg(hover))
                                .when(!issue.objects.is_empty(), |el| el.cursor_pointer())
                                .hover(|el| el.bg(hover))
                                .child(
                                    div()
                                        .flex()
                                        .flex_none()
                                        .items_center()
                                        .gap_2()
                                        .w(px(74.))
                                        .text_xs()
                                        .text_color(tone.colour(cx))
                                        .child(div().size(px(6.)).rounded_full().bg(tone.colour(cx)))
                                        .child(word),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_sm()
                                        .child(issue.message.clone()),
                                )
                                .children(fix.map(|label| {
                                    Button::new(ElementId::Name(format!("fix-{i}").into()))
                                        .outline()
                                        .xsmall()
                                        .label(label)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.fix(&mend, label, cx);
                                        }))
                                }))
                                .children(
                                    task.map(|b| b.relative().child(crate::tour::mark(format!("task-{i}")))),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.checks.at = i;
                                    this.go_to_finding(&go, cx);
                                }))
                                // The menu of the list is about the row that is marked.
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |this, _, _, cx| {
                                        this.checks.at = i;
                                        cx.notify();
                                    }),
                                ),
                        )
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.checks.scroll)
        .size_full();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .id("issue-list")
                    .role(Role::Table)
                    .aria_label("Findings")
                    .tab_index(0)
                    .flex_1()
                    .min_h_0()
                    .border_1()
                    .border_color(transparent_black())
                    .focus_visible(|el| el.border_color(ring))
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                        let last = total.saturating_sub(1);
                        match event.keystroke.key.as_str() {
                            "down" => this.checks.at = (this.checks.at + 1).min(last),
                            "up" => this.checks.at = this.checks.at.saturating_sub(1),
                            "enter" => {
                                let issue = keys.1.get(this.checks.at).and_then(|n| keys.0.get(*n)).cloned();
                                if let Some(issue) = issue {
                                    this.go_to_finding(&issue, cx);
                                }
                            }
                            _ => return,
                        }
                        this.checks.scroll.scroll_to_item(this.checks.at, ScrollStrategy::Nearest);
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .when(total == 0, |el| {
                        el.child(div().p_4().text_sm().text_color(muted).child("None of these."))
                    })
                    .child(list)
                    .context_menu(move |menu, _, cx| Self::finding_menu(menu, &panel, &listed, cx)),
            )
            .into_any_element()
    }

    fn ask_button(&self, cx: &mut Context<Self>) -> Div {
        let ask = Button::new("what-helps")
            .primary()
            .xsmall()
            .label("What helps most?")
            .tooltip("The one thing to add or to plug in that keeps most going when something fails")
            .on_click(cx.listener(|this, _, window, cx| this.ask_what_helps(window, cx)));
        crate::tour::marked("what-helps", ask)
    }

    pub(super) fn health(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let analysis = self.analysis.read(cx);
        let (health, redundancy) = (analysis.health.clone(), analysis.redundancy.clone());
        let Soundness { tone, word, says, early, at_home } = analysis.soundness;
        let document = self.session.read(cx).document().clone();
        // The list takes the room of all of it: there is enough to read in it.
        if self.helps.read(cx).is_open() {
            return div().flex().size_full().child(self.helps.clone()).into_any_element();
        }
        if document.links.is_empty() {
            // Without links there can still be racks with power to think of.
            let ask = (!document.racks.is_empty()).then(|| self.ask_button(cx).into_any_element());
            // What Lifelines knows of services, power and cables is no less true without a link.
            let alone = health.single_points.len();
            if alone > 0 {
                let words = [health.granted.as_slice(), &health.open].concat().join(" ");
                let title = if alone == 1 {
                    "1 single point of failure, and no links to score".to_owned()
                } else {
                    format!("{alone} single points of failure, and no links to score")
                };
                return nothing(Scene::NoLinks, title, words, ask, cx);
            }
            // What nobody has written down is no less open without a link.
            if !health.open.is_empty() {
                return nothing(Scene::NoLinks, "No links to score", health.open.join(" "), ask, cx);
            }
            return nothing(
                Scene::NoLinks,
                "Nothing to measure yet",
                "Connect some devices, and NexMap works out what a single failure would cut off.",
                ask,
                cx,
            );
        }
        let theme = cx.theme();
        let (muted, border, hover, ring) = (theme.muted_foreground, theme.border, theme.accent, theme.ring);

        let colour = tone.colour(cx);
        let bars = div().flex().items_end().gap(px(3.)).children((1..=5).map(|i| {
            let on = u32::from(health.score) >= i * 20 - 10;
            div().w(px(5.)).h(px(6. + 4. * i as f32)).rounded(px(1.)).bg(if on { colour } else { border })
        }));
        // Where something is left open, none is only what is known.
        let points = match health.single_points.len() {
            0 if !health.open.is_empty() => "None known".to_owned(),
            n => n.to_string(),
        };
        let fact = |name: &'static str, said: String| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_xs()
                .text_color(muted)
                .child(name)
                .child(div().font_family(MONO).text_color(cx.theme().foreground).child(said))
        };
        let score = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(190.))
            .gap_2()
            .p_4()
            .border_r_1()
            .border_color(border)
            .child(eyebrow("Topology soundness", cx))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap_2p5()
                    .when(!early, |el| {
                        let number = div()
                            .text_size(px(28.))
                            .line_height(px(30.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colour)
                            .child(health.score.to_string());
                        el.child(number).child(bars)
                    })
                    .child(div().text_sm().text_color(colour).child(word)),
            )
            .children(says.map(|says| div().text_xs().text_color(muted).child(says)))
            .child(fact("Single points of failure", points))
            .child(fact("Links with no backup", health.critical_links.len().to_string()))
            .child(fact("Separate pieces", health.segments.to_string()));

        let index = self.tasks.as_ref().map(|tasks| tasks.read(cx).index().clone());
        let twins = nexmap_advice::Twins::new(&document);
        let risks: Vec<AnyElement> = health
            .issues
            .iter()
            .take(200)
            .enumerate()
            .map(|(i, issue)| {
                let about = issue.clone();
                let backup = (issue.code == Code::SinglePointOfFailure && !at_home)
                    .then(|| issue.objects.first().filter(|id| twins.help(id)))
                    .flatten()
                    .cloned();
                div()
                    .id(ElementId::Name(format!("risk-{i}").into()))
                    .tab_index(0)
                    .role(Role::Button)
                    .aria_label(issue.message.clone())
                    .flex()
                    // In a narrow window the buttons go below the words.
                    .flex_wrap()
                    .items_center()
                    .gap_x_2p5()
                    .px_2()
                    .min_h(px(32.))
                    .rounded(px(3.))
                    .border_1()
                    .border_color(transparent_black())
                    .cursor_pointer()
                    .hover(|el| el.bg(hover))
                    .focus_visible(|el| el.border_color(ring))
                    .child(
                        div()
                            .size(px(6.))
                            .flex_none()
                            .rounded_full()
                            .bg(tone_of(issue.severity()).colour(cx)),
                    )
                    .child(div().flex_1().min_w(px(170.)).text_sm().child(issue.message.clone()))
                    .children(watch::button(
                        self.tasks.as_ref(),
                        ElementId::Name(format!("risk-task-{i}").into()),
                        &issue.message,
                        index.as_ref().and_then(|index| index.for_issue(issue)),
                        {
                            let (session, about) = (self.session.clone(), issue.clone());
                            move |cx: &App| Wish::of(session.read(cx).document(), &about)
                        },
                        cx,
                    ))
                    .children(backup.map(|id| {
                        Button::new(ElementId::Name(format!("twin-{i}").into()))
                            .outline()
                            .xsmall()
                            .label("Add a backup")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.session.update(cx, |session, cx| session.add_twin(&id, cx));
                            }))
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.go_to_finding(&about, cx)))
                    .into_any_element()
            })
            .collect();
        let clear = risks.is_empty();
        let mut plan = resilience::plan_hardening(&document);
        plan.retain(|twin| twins.help(&twin.device));
        let risks = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .h(px(38.))
                    .px_4()
                    .child(eyebrow("What lowers it", cx))
                    .child(div().flex_1())
                    .child(self.ask_button(cx)),
            )
            .child(div().flex_none().px_4().pb_2().text_xs().text_color(muted).child(SCORE_EXPLAINED))
            // What the numbers take for granted, once beside all of them.
            .children(health.granted.iter().chain(&health.open).map(|words| {
                div().flex_none().px_4().pb_2().text_xs().text_color(muted).child(words.clone())
            }))
            .child(
                div()
                    .id("risks")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_2()
                    .pb_2()
                    .when(clear && !health.not_known, |el| {
                        el.child(div().px_2().flex().child(badge(Tone::Good, "Nothing lowers the score", cx)))
                    })
                    .children(risks)
                    .when(plan.len() > 1 && !at_home, |el| {
                        el.child(
                            div().flex().px_2().pt_2().child(
                                Button::new("harden")
                                    .outline()
                                    .xsmall()
                                    .label(format!("Add all {} backups", plan.len()))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let twins = plan.clone();
                                        this.edit("Add backups", cx, |document| {
                                            resilience::add_twins(document, &twins);
                                        });
                                    })),
                            ),
                        )
                    }),
            );

        let name =
            |id: &Id| document.devices.get(id.as_str()).map_or("Missing", |d| display_name(d)).to_owned();
        let answer = redundancy.map(|r| {
            let (tone, title, detail) = match r.paths {
                0 => (Tone::Bad, "No path", "These two are not connected.".to_owned()),
                1 => {
                    let ends = r.critical_links.first().and_then(|id| document.links.get(id.as_str()));
                    let which = ends.map_or_else(
                        || "One failure would part them.".to_owned(),
                        |l| {
                            format!(
                                "Losing the link from {} to {} would part them.",
                                name(&l.source_id),
                                name(&l.target_id)
                            )
                        },
                    );
                    (Tone::Warning, "One path", which)
                }
                n => (Tone::Good, "Has a backup", format!("{n} paths that share no link.")),
            };
            let links = r.critical_links.clone();
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap_2()
                .pt_1()
                .child(badge(tone, title, cx))
                .child(div().text_xs().text_color(muted).child(detail))
                .when(!links.is_empty(), |el| {
                    el.child(
                        Button::new("show-critical")
                            .outline()
                            .xsmall()
                            .label("Show on the drawing")
                            .on_click(cx.listener(move |this, _, _, cx| this.reveal(links.clone(), cx))),
                    )
                })
        });
        let pair = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(250.))
            .gap_2()
            .p_4()
            .border_l_1()
            .border_color(border)
            .child(eyebrow("If one cable fails, can these still talk?", cx))
            .child(self.device_slot(Slot::PairFrom, "From", self.pair.0.as_ref(), cx))
            .child(self.device_slot(Slot::PairTo, "To", self.pair.1.as_ref(), cx))
            .children(answer);
        div()
            .id("health")
            .size_full()
            .overflow_x_scroll()
            .child(div().flex().h_full().min_w(px(640.)).child(score).child(risks).child(pair))
            .into_any_element()
    }
}
