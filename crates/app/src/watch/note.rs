//! The word about a task that was made, ticked or opened again. It stands at the top right of
//! the drawing, below the tools: the lists that are being worked through stay free.

use std::time::{Duration, Instant};

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_library::{Task as ToDo, Turn};

use super::{News, Watcher};
use crate::{
    assets::icon,
    motion::{self, Beat, Motion, MotionExt as _, Run, ticks_off},
    theme::Signal,
};

/// How long it stays, unless the pointer rests on it.
const STAYS: Duration = Duration::from_secs(7);
/// What comes within this joins what is there.
const JOINS: Duration = Duration::from_secs(1);
/// More titles than these are only counted.
const NAMED: usize = 3;
const WIDTH: f32 = 264.;

type Made = (ToDo, Option<ToDo>);

#[derive(Default)]
struct Said {
    made: Vec<Made>,
    done: Vec<ToDo>,
    back: Vec<ToDo>,
}

impl Said {
    fn is_empty(&self) -> bool {
        self.made.is_empty() && self.done.is_empty() && self.back.is_empty()
    }
}

pub struct Note {
    watcher: WeakEntity<Watcher>,
    said: Said,
    /// When something was added last.
    at: Option<Instant>,
    /// Counts the cards, so that each comes once.
    card: usize,
    /// What the last one said, while it fades.
    gone: Option<(Said, Run)>,
    held: bool,
    going: Task<()>,
    _news: Subscription,
}

impl Note {
    pub fn new(watcher: &Entity<Watcher>, cx: &mut Context<Self>) -> Self {
        let news = cx.subscribe(watcher, |this, _, news: &News, cx| match news {
            News::Made { task, before } => {
                let made = ((**task).clone(), before.as_deref().cloned());
                this.add(|said| said.made.push(made), cx);
            }
            News::Turned(turned) => this.add(
                |said| {
                    for (task, turn) in turned {
                        // What was said of it before is not true any more.
                        said.done.retain(|other| other.id != task.id);
                        said.back.retain(|other| other.id != task.id);
                        match turn {
                            Turn::Done => said.done.push(task.clone()),
                            Turn::Back => said.back.push(task.clone()),
                        }
                    }
                },
                cx,
            ),
            News::Show(_) | News::Failed(_) => {}
        });
        Self {
            watcher: watcher.downgrade(),
            said: Said::default(),
            at: None,
            card: 0,
            gone: None,
            held: false,
            going: Task::ready(()),
            _news: news,
        }
    }

    fn add(&mut self, add: impl FnOnce(&mut Said), cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        if self.at.is_none_or(|at| now.duration_since(at) > JOINS) {
            self.said = Said::default();
        }
        if self.said.is_empty() {
            (self.card, self.gone) = (self.card + 1, None);
        }
        add(&mut self.said);
        self.at = Some(now);
        self.leave(cx);
        cx.notify();
    }

    /// Goes by itself after a while.
    fn leave(&mut self, cx: &mut Context<Self>) {
        self.going = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STAYS).await;
            let _ = this.update(cx, |this, cx| {
                if !this.held {
                    this.close(cx);
                }
            });
        });
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        let said = std::mem::take(&mut self.said);
        if !said.is_empty() {
            self.gone = Some((said, Run::new(Beat::Close, cx.background_executor().now())));
        }
        (self.at, self.held) = (None, false);
        cx.notify();
    }

    fn part(&self, sign: AnyElement, head: String, tasks: Vec<&ToDo>, cx: &App) -> Div {
        let muted = cx.theme().muted_foreground;
        let more = tasks.len().saturating_sub(NAMED);
        // One is said in full, and of many as much as fits.
        let alone = tasks.len() == 1;
        div().flex().gap_2().child(div().mt(px(2.)).flex_none().child(sign)).child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().font_weight(FontWeight::MEDIUM).child(head))
                .children(tasks.into_iter().take(NAMED).map(|task| {
                    let line = div().text_color(muted).child(task.title.clone());
                    if alone { line } else { line.truncate() }
                }))
                .when(more > 0, |el| el.child(div().text_color(muted).child(format!("And {more} more")))),
        )
    }
}

fn heading(n: usize, one: &str, many: &str) -> String {
    if n == 1 { one.to_owned() } else { format!("{n} {many}") }
}

impl Render for Note {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (now, motion) = (cx.background_executor().now(), Motion::of(cx));
        self.gone.take_if(|(_, run)| run.is_over(now, motion));
        // One that goes is only a picture of itself: nothing in it can be pressed.
        let (said, left) = match &self.gone {
            _ if !self.said.is_empty() => (&self.said, None),
            Some((said, run)) => (said, Some(1. - run.way(now, motion))),
            None => return Empty.into_any_element(),
        };
        if left.is_some() {
            motion::go_on(window);
        }
        let signal = Signal::of(cx);
        let (good, spark) = (signal.good, signal.spark);
        let Said { made, done, back } = said;
        let again = made.iter().all(|(_, before)| before.is_some());
        let made_words = match (made.len(), again) {
            (1, true) => "Open again".into(),
            (n, _) => heading(n, "Task made", "tasks made"),
        };
        let part = |glyph: Icon, colour: Hsla, head, tasks: Vec<&ToDo>, cx: &App| {
            let sign = if glyph == Icon::Success {
                let ring = div().size(px(14.)).rounded_full().border_1().border_color(colour);
                let ring = ring.flex().items_center().justify_center();
                ring.child(ticks_off(("task-tick", self.card), colour, 9.)).into_any_element()
            } else {
                icon(glyph).size(px(14.)).text_color(colour).into_any_element()
            };
            (!tasks.is_empty()).then(|| self.part(sign, head, tasks, cx))
        };
        let parts = [
            part(Icon::Tasks, spark, made_words, made.iter().map(|(task, _)| task).collect(), cx),
            part(
                Icon::Success,
                good,
                heading(done.len(), "Done in the design", "tasks done in the design"),
                done.iter().collect(),
                cx,
            ),
            part(
                Icon::Undo,
                spark,
                heading(back.len(), "Open again, it is back", "tasks open again"),
                back.iter().collect(),
                cx,
            ),
        ];
        let room = (!made.is_empty() && left.is_some()).then(|| div().h(px(22.)));
        let buttons = (!made.is_empty() && left.is_none()).then(|| {
            let undo = Button::new("task-undo").outline().xsmall().label("Undo").on_click(cx.listener(
                |this, _, _, cx| {
                    let made = this.said.made.clone();
                    this.close(cx);
                    let _ = this.watcher.update(cx, |watcher, cx| watcher.unmake(made, cx));
                },
            ));
            let show = Button::new("task-show").outline().xsmall().label("Show").on_click(cx.listener(
                |this, _, _, cx| {
                    let made = this.said.made.clone();
                    let one = <[Made; 1]>::try_from(made).ok().map(|[(task, _)]| Box::new(task));
                    let _ = this.watcher.update(cx, |_, cx| cx.emit(News::Show(one)));
                    this.close(cx);
                },
            ));
            div().pl(px(22.)).flex().gap_2().child(undo).child(show)
        });
        let theme = cx.theme();
        let card = div()
            .w(px(WIDTH))
            .max_w_full()
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_md()
            .text_xs()
            .children(parts.into_iter().flatten())
            .children(room)
            .children(buttons);
        if let Some(left) = left {
            return motion::clear(card, left).into_any_element();
        }
        card.id("task-note")
            .debug_selector(|| "task-note".into())
            .role(Role::Status)
            .occlude()
            .group("task-note")
            .child(
                div()
                    .absolute()
                    .top_1()
                    .right_1()
                    .invisible()
                    .group_hover("task-note", |el| el.visible())
                    .child(
                        Button::new("task-note-close")
                            .ghost()
                            .xsmall()
                            .icon(icon(Icon::Close))
                            .accessibility_label("Close")
                            .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
                    ),
            )
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                this.held = *over;
                if !over {
                    this.leave(cx);
                }
            }))
            // Below the tools, as if from them.
            .comes(("task-note-comes", self.card), Beat::Open, |el, way| {
                motion::clear(el, way.clear).mt(px(-6. * way.left))
            })
            .into_any_element()
    }
}

/// Where the word stands over a drawing: below its tools, at the right.
pub fn over_the_drawing(note: Option<&Entity<Note>>) -> Option<Div> {
    // The tools are at 10 pixels, and 30 high.
    Some(div().absolute().top(px(52.)).right_3().left_3().flex().justify_end().child(note?.clone()))
}
