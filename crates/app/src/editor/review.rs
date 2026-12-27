//! Showing what a change will do before it is made: putting rules right, fixing what
//! is safe, loading rules, and deleting what rules rest on.
//!
//! Each is worked out on another thread from a copy of the design. If the design has
//! changed by the time it is accepted, it is worked out again and shown again.

use std::{
    collections::HashSet,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use gpui_kit::{
    base::FocusTrapElement as _,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::{
    rules::{DeleteStake, delete_stakes},
    topology::display_name,
};
use nexmap_library::VersionReason;
use nexmap_model::{Document, Id, Link, Routing};
use nexmap_plan::{
    detour::{Drawn, Obstacle, plan_detours},
    repair::{Change, Repair, repair_all, repair_device, repair_rule},
    rules_file::{self, RulesFile},
    sites,
};

use super::{
    fields::icon_button,
    fixes,
    scene::{Plane, Scene, covers},
    session::{Notice, Outcome, delete, stop_enforcing},
    sites as by_site,
    workbench::Workbench,
};
use crate::{
    audio::{self, Sound},
    motion::{MotionExt as _, dims},
    overlay,
    transfer::{first_folder, save},
    ui::{Tone, badge, eyebrow},
};

/// What to work out.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Put one rule right.
    Rule(String),
    /// Put right what one device breaks.
    Device {
        rule: String,
        device: Id,
    },
    AllRules,
    /// Everything the checks can fix without a decision.
    Safe,
    /// Delete the selection.
    Delete,
    /// Add the rules in a file, by its name.
    Load(String, RulesFile),
    /// Tidy by site.
    Sites(sites::Plan),
    /// Take these links round the devices they run through. None means all of them.
    Route(Vec<Id>),
}

/// What came of it.
enum Answer {
    /// It was called off, and nobody waits for it.
    None,
    /// Changes to look at. Several are a choice.
    Offer(Vec<Repair>),
    Delete(Vec<DeleteStake>),
    /// Needs no looking at: the change, and what to say.
    Make(Box<Repair>, String),
}

pub(super) struct Review {
    ask: Ask,
    /// The design it was worked out for.
    before: Document,
    gone: HashSet<Id>,
    /// `None` while it is still being worked out.
    answer: Option<Answer>,
    /// Shown only when working it out takes long enough to notice.
    shown: bool,
    /// Lines of a long list that are shown.
    listed: usize,
    focus: FocusHandle,
    /// Where the keyboard was.
    back_to: Option<FocusHandle>,
    _work: [Task<()>; 2],
    _stop: Stop,
}

/// Longer lists show this many, and as many again each time the rest is asked for.
const LISTED: usize = 100;
/// Work that takes less than this shows nothing until it is done.
const SOON: Duration = Duration::from_millis(250);

/// Tells the work to stop once nobody waits for it any more.
struct Stop(Arc<AtomicBool>);

impl Drop for Stop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

fn work_out(
    ask: &Ask,
    document: &Document,
    gone: &HashSet<Id>,
    pattern: &Link,
    go_on: impl Fn() -> bool,
) -> Answer {
    match ask {
        Ask::Sites(plan) => match by_site::tidy(document, *plan, go_on) {
            Some((after, said)) => {
                let title = format!("Tidy by {}", plan.level.one());
                let repair = Repair { title, changes: Vec::new(), left: Vec::new(), document: after };
                Answer::Make(Box::new(repair), said)
            }
            None => Answer::None,
        },
        Ask::Rule(rule) => Answer::Offer(vec![repair_rule(document, rule, pattern)]),
        Ask::Device { rule, device } => Answer::Offer(repair_device(document, rule, device, pattern)),
        Ask::AllRules => Answer::Offer(vec![repair_all(document, pattern)]),
        Ask::Safe => Answer::Offer(vec![fixes::plan_safe(document)]),
        Ask::Delete => Answer::Delete(delete_stakes(document, gone)),
        Ask::Load(name, file) => {
            let mut after = document.clone();
            let merged = rules_file::merge(&mut after, file);
            let left = match merged.same {
                0 => Vec::new(),
                1 => vec!["One rule is here already.".to_owned()],
                n => vec![format!("{n} rules are here already.")],
            };
            let changes = merged.changes.into_iter().map(|text| Change { objects: Vec::new(), text });
            Answer::Offer(vec![Repair {
                title: format!("Rules from {name}"),
                changes: changes.collect(),
                left,
                document: after,
            }])
        }
        Ask::Route(links) => route(document, links),
    }
}

/// Bends links so that they go round the devices in their way. Returns how many were bent,
/// and how many cannot get round. Nothing named means all of them.
pub(crate) fn route_round(document: &mut Document, only: &[Id]) -> (usize, usize) {
    let scene = Scene::new(document, Plane::Flat);
    let locked = |link: &Link| document.layers.get(link.layer_id.as_str()).is_some_and(|l| l.locked);
    let drawn: Vec<Drawn> = scene
        .wires
        .iter()
        .filter(|w| only.is_empty() || only.contains(&w.id))
        .filter_map(|w| {
            let link = document.links.get(w.id.as_str()).filter(|l| !locked(l))?;
            Some(Drawn {
                id: w.id.clone(),
                ends: [link.source_id.clone(), link.target_id.clone()],
                path: w.path.clone(),
                right_angled: link.routing == Some(Routing::Orthogonal),
            })
        })
        .collect();
    let obstacles: Vec<Obstacle> = scene
        .nodes
        .iter()
        .filter_map(|n| {
            let device = document.devices.get(n.id.as_str())?;
            Some(Obstacle { id: n.id.clone(), body: n.tile, with_name: covers(device) })
        })
        .collect();
    let plan = plan_detours(&drawn, &obstacles);
    for (id, bends) in &plan.bends {
        document.links.update(id.as_str(), |l| l.waypoints = Some(bends.clone()));
    }
    (plan.bends.len(), plan.stuck.len())
}

/// Takes links round the devices they run through, as they are drawn now.
fn route(document: &Document, only: &[Id]) -> Answer {
    let mut after = document.clone();
    let (moved, stuck) = route_round(&mut after, only);
    let links = |n: usize| if n == 1 { "One link".to_owned() } else { format!("{n} links") };
    let said = match (moved, stuck) {
        (0, 0) => "No link runs through a device.".to_owned(),
        (0, n) => format!("{} cannot get round. Move the devices apart.", links(n)),
        (n, 0) => format!("{} now {} round the devices in the way.", links(n), goes(n)),
        (n, m) => {
            format!("{} now {} round. {} cannot. Move the devices apart.", links(n), goes(n), links(m))
        }
    };
    let title = "Route links round devices".to_owned();
    Answer::Make(Box::new(Repair { title, changes: Vec::new(), left: Vec::new(), document: after }), said)
}

fn goes(n: usize) -> &'static str {
    if n == 1 { "goes" } else { "go" }
}

impl Workbench {
    /// Works something out, and then shows what it would change.
    pub(super) fn propose(&mut self, ask: Ask, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.session().read(cx);
        let Some(pattern) = session.link_pattern(cx) else { return };
        let document = session.document().clone();
        let gone = if ask == Ask::Delete { session.deletable() } else { HashSet::new() };
        let stop = Stop(Arc::default());
        let work = cx.background_spawn({
            let (ask, document, gone) = (ask.clone(), document.clone(), gone.clone());
            let stopped = stop.0.clone();
            let go_on = move || !stopped.load(Ordering::Relaxed);
            async move { work_out(&ask, &document, &gone, &pattern, go_on) }
        });
        let work = cx.spawn_in(window, async move |this, cx| {
            let answer = work.await;
            let _ = this.update_in(cx, |this, window, cx| this.answered(answer, window, cx));
        });
        let slow = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SOON).await;
            let _ = this.update_in(cx, |this, window, cx| this.show_review(window, cx));
        });
        // Asking again for the same thing keeps the window that is open.
        let (shown, focus, back_to) = match self.review.take() {
            Some(old) => (old.shown, old.focus, old.back_to),
            None => (false, cx.focus_handle(), None),
        };
        let _work = [work, slow];
        self.review = Some(Review {
            ask,
            before: document,
            gone,
            answer: None,
            shown,
            listed: LISTED,
            focus,
            back_to,
            _work,
            _stop: stop,
        });
        cx.notify();
    }

    fn show_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = self.review.as_mut().filter(|r| !r.shown) else { return };
        review.shown = true;
        review.back_to = window.focused(cx);
        review.focus.focus(window, cx);
        audio::play(Sound::Open, cx);
        cx.notify();
    }

    fn answered(&mut self, answer: Answer, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = &mut self.review else { return };
        if *self.session.read(cx).document() != review.before {
            let ask = review.ask.clone();
            return self.propose(ask, window, cx);
        }
        let whole = matches!(review.ask, Ask::Sites(_));
        match answer {
            Answer::None => self.close_review(window, cx),
            Answer::Delete(stakes) if stakes.is_empty() => {
                self.close_review(window, cx);
                if self.session.update(cx, |session, cx| session.delete_selection(cx)) {
                    audio::play(Sound::Delete, cx);
                }
            }
            Answer::Make(repair, said) => {
                self.close_review(window, cx);
                let Repair { title, document, .. } = *repair;
                let outcome = self
                    .session
                    .update(cx, |session, cx| session.attempt(&title, cx, |current| *current = document));
                if outcome == Outcome::Changed && whole {
                    // Everything stands elsewhere now.
                    self.canvas().update(cx, |canvas, cx| canvas.fit(cx));
                }
                match outcome {
                    Outcome::Changed => self.say(Notice::done(said), cx),
                    Outcome::Same => self.say(Notice::remark(said), cx),
                    Outcome::Refused => {}
                }
            }
            answer => {
                review.answer = Some(answer);
                self.show_review(window, cx);
                cx.notify();
            }
        }
    }

    pub(super) fn close_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = self.review.take() else { return };
        if review.shown {
            match review.back_to {
                Some(focus) => focus.focus(window, cx),
                None => self.canvas().focus_handle(cx).focus(window, cx),
            }
        }
        cx.notify();
    }

    /// The titles and changes being shown, for tests.
    pub fn reviewed(&self) -> Vec<(String, Vec<String>)> {
        match self.review.as_ref().filter(|r| r.shown).and_then(|r| r.answer.as_ref()) {
            Some(Answer::Offer(repairs)) => {
                let lines = |r: &Repair| r.changes.iter().map(|c| c.text.clone()).collect();
                repairs.iter().map(|r| (r.title.clone(), lines(r))).collect()
            }
            Some(Answer::Delete(stakes)) => {
                stakes.iter().map(|s| (s.stake.label.clone(), vec![s.stake.detail.clone()])).collect()
            }
            _ => Vec::new(),
        }
    }

    /// Makes the changes that were shown.
    fn accept(&mut self, choice: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = &self.review else { return };
        if *self.session.read(cx).document() != review.before {
            let ask = review.ask.clone();
            let text = "The design changed, so this was worked out again.";
            self.say(Notice::remark(text), cx);
            return self.propose(ask, window, cx);
        }
        let Some(Answer::Offer(repairs)) = &review.answer else { return };
        let Some(repair) = repairs.get(choice).cloned() else { return };
        self.close_review(window, cx);
        let (count, Repair { title, document, .. }) = (repair.changes.len(), repair);
        // As the version history promises, the design before automatic fixes is kept.
        if self.session.update(cx, |session, cx| {
            session.edit_large(VersionReason::BeforeFixes, &title, cx, |current| *current = document)
        }) {
            let text = match count {
                1 => "One change was made. Undo takes it back.".to_owned(),
                n => format!("{n} changes were made. Undo takes them all back."),
            };
            self.say(Notice::done(text), cx);
        }
    }

    /// Deletes what was asked for, and stops enforcing the rules that would refuse it.
    fn accept_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = &self.review else { return };
        if *self.session.read(cx).document() != review.before {
            return self.propose(Ask::Delete, window, cx);
        }
        let Some(Answer::Delete(stakes)) = &review.answer else { return };
        let held = stakes.iter().filter(|s| s.stake.enforced);
        let held: Vec<String> = held.map(|s| s.stake.rule.clone()).collect();
        let gone = review.gone.clone();
        self.close_review(window, cx);
        let done = self.session.update(cx, |session, cx| {
            session.edit("Delete", cx, |document| {
                stop_enforcing(document, &held);
                delete(document, &gone);
            })
        });
        if done {
            audio::play(Sound::Delete, cx);
        }
    }

    pub(super) fn render_review(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let review = self.review.as_ref().filter(|r| r.shown)?;
        let (muted, border) = (cx.theme().muted_foreground, cx.theme().border);
        let size = overlay::space(window);
        let quiet = |text: &str| div().text_sm().text_color(muted).child(text.to_owned());
        let cancel = |label: &'static str, cx: &mut Context<Self>| {
            Button::new("review-cancel")
                .outline()
                .label(label)
                .on_click(cx.listener(|this, _, window, cx| this.close_review(window, cx)))
        };
        let (title, about, body, buttons): (SharedString, SharedString, AnyElement, Vec<Button>) =
            match &review.answer {
                None => (
                    "Working it out".into(),
                    match review.ask {
                        Ask::Sites(_) => "Finding a place for everything, and a way for every link.".into(),
                        _ => "Every change is tried against the rules first.".into(),
                    },
                    quiet("This takes a few seconds in a large design. Nothing has changed yet.")
                        .into_any_element(),
                    vec![cancel("Cancel", cx)],
                ),
                Some(Answer::Delete(stakes)) => {
                    let count = review.gone.len();
                    let document = self.session.read(cx).document();
                    let only = review.gone.iter().next().filter(|_| count == 1);
                    let what = match only.and_then(|id| document.devices.get(id.as_str())) {
                        Some(device) => display_name(device).to_owned(),
                        None if count == 1 => "this link".to_owned(),
                        None => format!("these {count} things"),
                    };
                    let enforced = stakes.iter().any(|s| s.stake.enforced);
                    let rules = if stakes.len() == 1 { "One rule" } else { "Some rules" };
                    let rests = if stakes.len() == 1 { "rests" } else { "rest" };
                    let on = if count == 1 { "it" } else { "them" };
                    let about = match enforced {
                        true => format!("{rules} {rests} on {on}, and enforcing would take the delete back."),
                        false => format!("{rules} {rests} on {on}. You can still delete, and undo it later."),
                    };
                    let rows = stakes.iter().map(|s| stake_row(s, cx));
                    let delete = Button::new("review-delete")
                        .danger()
                        .label(if enforced { "Stop enforcing and delete" } else { "Delete anyway" })
                        .on_click(cx.listener(|this, _, window, cx| this.accept_delete(window, cx)));
                    (
                        format!("Delete {what}?").into(),
                        about.into(),
                        div().flex().flex_col().children(rows).into_any_element(),
                        vec![cancel("Keep", cx), delete],
                    )
                }
                Some(Answer::Offer(repairs)) if repairs.len() > 1 => {
                    let options = repairs.iter().enumerate().map(|(i, repair)| {
                        let more = repair.changes.iter().skip(1).map(|c| c.text.clone());
                        let more: Vec<String> = more.chain(repair.left.iter().cloned()).collect();
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .px_3()
                            .py_2p5()
                            .border_1()
                            .border_color(border)
                            .rounded(px(4.))
                            .child(div().flex_1().min_w_0().text_sm().child(repair.title.clone()).children(
                                more.into_iter().map(|t| div().text_xs().text_color(muted).child(t)),
                            ))
                            .child(
                                Button::new(("review-choose", i))
                                    .outline()
                                    .small()
                                    .label("Do this")
                                    .accessibility_label(format!("Do this: {}", repair.title))
                                    .on_click(
                                        cx.listener(move |this, _, window, cx| this.accept(i, window, cx)),
                                    ),
                            )
                    });
                    (
                        "Choose one".into(),
                        "Any of these puts it right.".into(),
                        div().flex().flex_col().gap_2().children(options).into_any_element(),
                        vec![cancel("Cancel", cx)],
                    )
                }
                Some(Answer::Offer(repairs)) => {
                    let repair = repairs.first()?;
                    let count = repair.changes.len();
                    let about = match count {
                        0 => "There is nothing here that can be changed for you.",
                        1 => "This is what will change.",
                        _ => "This is what will change. It is one step to undo.",
                    };
                    let make = Button::new("review-accept")
                        .primary()
                        .label(match count {
                            0 | 1 => "Make the change".to_owned(),
                            n => format!("Make {n} changes"),
                        })
                        .disabled(count == 0)
                        .on_click(cx.listener(|this, _, window, cx| this.accept(0, window, cx)));
                    let buttons = match count {
                        0 => vec![cancel("Close", cx)],
                        _ => vec![cancel("Cancel", cx), make],
                    };
                    (
                        repair.title.clone().into(),
                        about.into(),
                        self.changes(repair, review.listed, cx).into_any_element(),
                        buttons,
                    )
                }
                Some(Answer::Make(..) | Answer::None) => return None,
            };
        let theme = cx.theme();
        let (radius, ground) = (theme.radius_lg, theme.popover);
        let card = div()
            .id("review")
            .debug_selector(|| "review".into())
            .role(Role::Dialog)
            .aria_label(title.clone())
            .flex()
            .flex_col()
            .w(px(540.).min(size.width - px(32.)))
            .max_h((size.height - px(32.)).min(px(620.)))
            .rounded(radius)
            .border_1()
            .border_color(border)
            .bg(ground)
            .shadow_xl()
            .overflow_hidden()
            .occlude()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_start()
                    .gap_4()
                    .px_5()
                    .py_4()
                    .border_b_1()
                    .border_color(border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(title))
                            .child(div().text_sm().text_color(muted).child(about)),
                    )
                    .child(
                        icon_button("review-close", Icon::Close, "Close")
                            .on_click(cx.listener(|this, _, window, cx| this.close_review(window, cx))),
                    ),
            )
            .child(div().id("review-body").flex_1().min_h_0().overflow_y_scroll().px_5().py_4().child(body))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .justify_end()
                    .gap_2()
                    .px_5()
                    .py_3()
                    .border_t_1()
                    .border_color(border)
                    .children(buttons),
            )
            .opens("review-arrives", 6.);
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.close_review(window, cx)),
                )
                .child(dims("review-dims", cx))
                .child(
                    div()
                        .track_focus(&review.focus)
                        .key_context("Review")
                        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                            // Enter on a button is for that button, and a delete is only
                            // ever confirmed on its own.
                            let ready = this
                                .review
                                .as_ref()
                                .is_some_and(|r| r.focus.is_focused(window) && r.has_one_answer());
                            match event.keystroke.key.as_str() {
                                "escape" => this.close_review(window, cx),
                                "enter" if ready => this.accept(0, window, cx),
                                _ => return,
                            }
                            cx.stop_propagation();
                        }))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(card)
                        .focus_trap("review-trap", &review.focus),
                ),
        )
    }

    /// Asks for a file of rules, and shows what is in it.
    pub(super) fn choose_rules(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Load rules".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) | Err(_) => None,
                Ok(Err(error)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.fail(save::no_dialog(&error), cx);
                    });
                    None
                }
            };
            let Some(path) = path else { return };
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let read = cx.background_spawn(async move { read_rules(&path) }).await;
            let _ = this.update_in(cx, |this, window, cx| match read {
                Ok(file) => this.propose(Ask::Load(name, file), window, cx),
                Err(why) => this.fail(format!("The rules in {name} were not loaded. {why}"), cx),
            });
        })
        .detach();
    }

    /// Asks where the design's rules should go, and writes them there.
    pub(super) fn save_rules(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let document = self.session.read(cx).document().clone();
        if !nexmap_engine::rules::has_rules(&document) {
            return self.fail("There are no rules to save yet.", cx);
        }
        let name = rules_file::file_name(&document.project.name);
        let asked = cx.prompt_for_new_path(&first_folder(), Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let path = match asked.await {
                Ok(Ok(Some(path))) => path,
                Ok(Ok(None)) | Err(_) => return,
                Ok(Err(error)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.fail(save::no_dialog(&error), cx);
                    });
                    return;
                }
            };
            let written = cx.background_spawn(async move {
                let (path, renamed) = save::with_ending(path, &name);
                // The system asked about the name it gave back, and about no other.
                let replace = !renamed && path.exists();
                save::write(&path, rules_file::write(&document).as_bytes(), replace).map(|()| path)
            });
            let written = written.await;
            let _ = this.update(cx, |this, cx| match written {
                Ok(path) => {
                    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    let text = format!("The rules are saved as {name}.");
                    this.say(Notice::done(text), cx);
                }
                Err(why) => this.fail(why, cx),
            });
        })
        .detach();
    }

    fn fail(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.say(Notice::refused(text), cx);
    }
}

impl Review {
    fn has_one_answer(&self) -> bool {
        matches!(&self.answer, Some(Answer::Offer(repairs)) if repairs.len() == 1 && !repairs[0].changes.is_empty())
    }
}

fn read_rules(path: &Path) -> Result<RulesFile, String> {
    let bytes = save::read(path)?;
    let text = String::from_utf8(bytes).map_err(|_| rules_file::RulesFileError::NotRules.to_string())?;
    rules_file::read(&text).map_err(|error| error.to_string())
}

fn line(text: impl Into<SharedString>, tone: Tone, cx: &App) -> Div {
    div()
        .flex()
        .gap_2p5()
        .py_1()
        .text_sm()
        .child(div().mt(px(7.)).size(px(6.)).flex_none().rounded_full().bg(tone.colour(cx)))
        .child(div().flex_1().min_w_0().child(text.into()))
}

impl Workbench {
    /// What a repair changes, and what it leaves. Nothing is left out unsaid: what is
    /// not shown may be another kind of change.
    fn changes(&self, repair: &Repair, listed: usize, cx: &mut Context<Self>) -> Div {
        let count = repair.changes.len();
        let more = count.max(repair.left.len()).saturating_sub(listed);
        div()
            .flex()
            .flex_col()
            .children(repair.changes.iter().take(listed).map(|c| line(c.text.clone(), Tone::Neutral, cx)))
            .when(count > listed, |el| {
                el.child(line(format!("{} more changes are not shown", count - listed), Tone::Info, cx))
            })
            .when(!repair.left.is_empty(), |el| {
                el.child(div().when(count > 0, |el| el.pt_3()).pb_1().child(eyebrow("Left as it is", cx)))
                    .children(repair.left.iter().take(listed).map(|t| line(t.clone(), Tone::Warning, cx)))
            })
            .when(more > 0, |el| {
                let button = Button::new("review-more")
                    .ghost()
                    .small()
                    .label(format!("Show {} more", more.min(LISTED)));
                el.child(div().flex().pt_2().child(button.on_click(cx.listener(|this, _, _, cx| {
                    if let Some(review) = &mut this.review {
                        review.listed += LISTED;
                    }
                    cx.notify();
                }))))
            })
            .when(count == 0 && repair.left.is_empty(), |el| {
                el.child(line("It has been put right already.", Tone::Good, cx))
            })
    }
}

/// A rule that a delete would break.
fn stake_row(stake: &DeleteStake, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    let mut detail = format!("It would be left {}", stake.stake.detail);
    if stake.together {
        detail += ", because they go together";
    }
    div()
        .flex()
        .items_center()
        .gap_3()
        .py_2()
        .border_b_1()
        .border_color(cx.theme().border.opacity(0.7))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().text_sm().child(stake.stake.label.clone()))
                .child(div().text_xs().text_color(muted).child(format!("{detail}."))),
        )
        .when(stake.stake.enforced, |el| el.child(badge(Tone::Bad, "Enforced", cx)))
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext as _, Entity, TestAppContext};
    use nexmap_plan::sites::{Level, Plan, example};

    use super::{Ask, Ordering, Workbench};
    use crate::editor::Session;

    #[gpui_kit::test]
    fn tidying_a_large_design_is_called_off_and_leaves_no_trace(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::editor::init(cx);
        });
        let before = example::many(50, 100);
        let session = cx.new(|_| Session::new(before.clone()));
        let (bench, cx) = cx.add_window_view(|window, cx| Workbench::new(session.clone(), window, cx));
        let ask = || Ask::Sites(Plan { level: Level::Site, zones: true });
        let now = |session: &Entity<Session>, cx: &mut gpui_kit::VisualTestContext| {
            session.read_with(cx, |s, _| s.document().clone())
        };
        let stopped = bench.update_in(cx, |bench, window, cx| {
            bench.propose(ask(), window, cx);
            let stopped = bench.review.as_ref().unwrap()._stop.0.clone();
            assert!(!stopped.load(Ordering::Relaxed));
            bench.close_review(window, cx);
            stopped
        });
        assert!(stopped.load(Ordering::Relaxed), "the work is told to stop");
        cx.run_until_parked();
        assert!(now(&session, cx) == before);
        // Left alone, it does go through.
        bench.update_in(cx, |bench, window, cx| bench.propose(ask(), window, cx));
        cx.run_until_parked();
        assert!(now(&session, cx) != before);
    }
}
