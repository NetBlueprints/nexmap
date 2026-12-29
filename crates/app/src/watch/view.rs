//! The button beside a finding, its menu, and the tasks of one device in its panel.

use gpui_kit::{
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        input::{InputEvent, InputState},
        menu::{PopupMenu, PopupMenuItem},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_engine::Issue;
use nexmap_library::{Lost, Subject, Task, TaskState};
use nexmap_model::{Document, Id};

use super::{Watcher, Wish};
use crate::{
    assets::icon,
    home::{
        clock::Clock,
        data::day,
        pieces::{key, tick, tip},
    },
    theme::Signal,
};

/// What the button says where there is no task yet, and where there is one.
pub const MAKE: &str = "Make a task";
const MADE: &str = "In your tasks";
const WHY: &str = "NexMap ticks it when the design has put this right";

/// The one button beside a finding: makes a task of it, or leads to the task there is.
/// Nothing for a design that is in no project.
pub fn button(
    watcher: Option<&Entity<Watcher>>,
    id: impl Into<ElementId>,
    about: &str,
    task: Option<&Task>,
    wish: impl Fn(&App) -> Wish + 'static,
    cx: &App,
) -> Option<Button> {
    let watcher = watcher?.clone();
    let muted = cx.theme().muted_foreground;
    let task = task.filter(|task| task.state != TaskState::Done).cloned();
    let made = task.is_some();
    let label = if made { MADE } else { MAKE };
    Some(
        Button::new(id)
            .ghost()
            .xsmall()
            .flex_none()
            .label(label)
            .when(made, |b| b.icon(icon(Icon::Check)))
            // It is there at every finding, so it does not call out.
            .text_color(muted)
            .accessibility_label(format!("{label}: {about}"))
            .tooltip(if made { "Show the task" } else { WHY })
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                match &task {
                    Some(task) => watcher.update(cx, |watcher, cx| watcher.show(task, cx)),
                    None => {
                        let wish = wish(cx);
                        watcher.update(cx, |watcher, cx| watcher.make(wish, cx));
                    }
                }
            }),
    )
}

/// What the menu of a finding has about tasks. `alike` is how many findings there are of its
/// kind.
pub fn finding_menu(
    menu: PopupMenu,
    watcher: Option<&Entity<Watcher>>,
    document: &Document,
    issue: &Issue,
    alike: usize,
    cx: &App,
) -> PopupMenu {
    let Some(watcher) = watcher else { return menu };
    let state = watcher.read(cx);
    let task = state.index().for_issue(issue).filter(|task| task.state != TaskState::Done).cloned();
    let (one, all, code) = (watcher.clone(), watcher.clone(), issue.code);
    let covered = state.covers_all(code);
    let menu = match task {
        Some(task) => menu.item(
            PopupMenuItem::new("Show the task")
                .icon(icon(Icon::Tasks))
                .on_click(move |_, _, cx| one.update(cx, |watcher, cx| watcher.show(&task, cx))),
        ),
        None => {
            let wish = Wish::of(document, issue);
            menu.item(
                PopupMenuItem::new(MAKE)
                    .icon(icon(Icon::Tasks))
                    .on_click(move |_, _, cx| one.update(cx, |watcher, cx| watcher.make(wish.clone(), cx))),
            )
        }
    };
    if alike < 2 || covered {
        return menu;
    }
    menu.item(PopupMenuItem::new(format!("One task for all {alike} like this")).on_click(move |_, _, cx| {
        all.update(cx, |watcher, cx| watcher.make(Wish::of_all(code, alike), cx));
    }))
}

/// "4 left of 6", or that NexMap watches it, or when it was done.
pub fn progress_words(task: &Task, clock: &Clock) -> Option<String> {
    if task.is_done_by_design() {
        let at = task.done_at?;
        let when = match (clock.today - clock.date(at)).whole_days() {
            0 => "today".to_owned(),
            1 => "yesterday".to_owned(),
            _ => day(clock.date(at), clock.today),
        };
        return Some(format!("Done in the design, {when} at {}", clock.time(at)));
    }
    if task.state == TaskState::Done {
        return None;
    }
    task.left()
        .map(|(left, of)| if left == of { format!("{left} left") } else { format!("{left} of {of} left") })
}

/// What NexMap last knew, for the words that show when the pointer rests on the sign.
fn watch_words(task: &Task, looked: Option<nexmap_library::Millis>, clock: &Clock) -> Option<String> {
    let watch = task.watch.as_ref()?;
    let base = "NexMap watches this, and ticks it when the design has put it right";
    let looked = looked.unwrap_or_default().max(watch.at);
    Some(format!(
        "{base}. It looked last on {} at {}.",
        day(clock.date(looked), clock.today),
        clock.time(looked)
    ))
}

/// The sign that NexMap watches a task, with how far it is, for the lists of the library.
/// `looked` is when the project was open last, which is when it looked if it wrote nothing.
pub fn sign(
    task: &Task,
    looked: Option<nexmap_library::Millis>,
    clock: &Clock,
    cx: &App,
) -> Option<AnyElement> {
    let words = progress_words(task, clock);
    if task.state == TaskState::Done && words.is_none() {
        return None;
    }
    let says = watch_words(task, looked, clock)?;
    let done = task.is_done_by_design();
    Some(
        div()
            .id(key("task-sign", &task.id))
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .aria_label(words.clone().unwrap_or_else(|| "NexMap watches this".into()))
            .when(!done, |el| el.child(icon(Icon::Show).size(px(13.))))
            .children(words)
            .tooltip(tip(says))
            .into_any_element(),
    )
}

/// What was wrong, in the words of the finding, for the line below what to do. Nothing once
/// that is over, or when there is something to ask.
pub fn says(task: &Task) -> Option<String> {
    let watch = task.watch.as_ref()?;
    let open = task.state != TaskState::Done && task.question().is_none();
    (open && !watch.says.is_empty()).then(|| watch.says.clone())
}

/// The question about a task whose subject is gone.
pub fn question(task: &Task) -> Option<String> {
    let why = match task.question()? {
        Lost::RuleOff => "The rule checks nothing any more.".to_owned(),
        Lost::Gone => {
            let subject = task.watch.as_ref().map(|w| &w.subject);
            let code = subject.map(|s| s.code.as_str()).unwrap_or_default();
            let what = match subject.is_some_and(|s| s.kind == Subject::HOLDS) {
                true => Some("device"),
                false => nexmap_engine::Code::from_text(code).and_then(nexmap_engine::Code::subject),
            };
            format!("The {} is gone.", what.unwrap_or("rack or its gear"))
        }
    };
    Some(format!("{why} Is this still to do?"))
}

/// The tasks that are not done, each with a tick: those about one device, or all of them.
pub fn list(watcher: Option<&Entity<Watcher>>, device: Option<&Id>, cx: &App) -> Vec<AnyElement> {
    /// More than these are for the list in the library.
    const MOST: usize = 6;
    let Some(watcher) = watcher else { return Vec::new() };
    let state = watcher.read(cx);
    let tasks: Vec<&Task> = match device {
        Some(device) => state.open_about(device).take(MOST).collect(),
        None => state.index().open().take(MOST).collect(),
    };
    let count = device.map_or(state.index().open().len(), |device| state.open_about(device).len());
    let muted = cx.theme().muted_foreground;
    let spark = Signal::of(cx).spark;
    let clock = Clock::read();
    let mut rows: Vec<AnyElement> = tasks
        .into_iter()
        .map(|task| {
            let (one, two) = (watcher.clone(), watcher.clone());
            let (ticked, shown) = (task.clone(), task.clone());
            let ticks = tick(key("panel-tick", &task.id), &task.title, false, cx)
                .on_click(move |_, _, cx| one.update(cx, |watcher, cx| watcher.tick(&ticked, cx)));
            let name = div().id(key("panel-task", &task.id)).flex_1().min_w_0().child(task.title.clone());
            // In the panel of a device it would lead to where one is.
            let name = name.when(device.is_none() && task.object.is_some(), |el| {
                el.tab_index(0)
                    .role(Role::Button)
                    .aria_label(format!("Show what this is about: {}", task.title))
                    .cursor_pointer()
                    .hover(|el| el.text_color(spark))
                    .focus_visible(|el| el.text_color(spark))
                    .on_click(move |_, _, cx| two.update(cx, |watcher, cx| watcher.show(&shown, cx)))
            });
            div()
                .flex()
                .flex_col()
                .gap_1()
                .text_xs()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(ticks)
                        .child(name)
                        .children(sign(task, None, &clock, cx)),
                )
                // In the panel of a device the finding itself is just above.
                .children(
                    says(task)
                        .filter(|_| device.is_none())
                        .map(|words| div().pl(px(26.)).text_color(muted).line_clamp(2).child(words)),
                )
                .children(question(task).map(|words| {
                    let (done, keep) = (task.clone(), task.clone());
                    let (one, two) = (watcher.clone(), watcher.clone());
                    let done = answer("done", &task.id, "Done").on_click(move |_, _, cx| {
                        one.update(cx, |watcher, cx| watcher.tick(&done, cx));
                    });
                    let keep = answer("keep", &task.id, "Keep").on_click(move |_, _, cx| {
                        two.update(cx, |watcher, cx| watcher.keep(&keep, cx));
                    });
                    ask(&task.id, words, vec![done, keep], cx)
                }))
                .into_any_element()
        })
        .collect();
    if count > MOST {
        let words = format!("And {} more, in the library under Tasks.", count - MOST);
        rows.push(div().text_xs().text_color(muted).child(words).into_any_element());
    }
    rows
}

/// A line with a question under a task.
pub fn ask(task: &Id, words: String, answers: Vec<Button>, cx: &App) -> Stateful<Div> {
    div()
        .id(key("task-question", task))
        .pl(px(26.))
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(div().child(words))
        // Together, on a line of their own where there is no room beside the words.
        .when(!answers.is_empty(), |el| el.child(div().flex().flex_none().gap_2().children(answers)))
}

pub fn answer(what: &str, task: &Id, label: &'static str) -> Button {
    Button::new(key(&format!("task-{what}"), task)).outline().xsmall().label(label)
}

/// In the dialog for a new task about a device: once the words are certainly about something
/// that NexMap has found, it offers to watch it. Never without a press.
pub struct Offer {
    watcher: WeakEntity<Watcher>,
    device: Id,
    found: Option<(String, Wish)>,
    pub on: bool,
    _typing: Subscription,
}

impl Offer {
    pub fn new(
        input: &Entity<InputState>,
        watcher: WeakEntity<Watcher>,
        device: Id,
        cx: &mut Context<Self>,
    ) -> Self {
        let typing = cx.subscribe(input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let words = input.read(cx).value();
                let found = this.watcher.upgrade().and_then(|w| w.read(cx).meant(&words, &this.device, cx));
                if this.found != found {
                    this.on &= found.is_some();
                    this.found = found;
                    cx.notify();
                }
            }
        });
        Self { watcher, device, found: None, on: false, _typing: typing }
    }

    /// What to watch, if the person has said so.
    pub fn taken(&self) -> Option<&Wish> {
        self.found.as_ref().filter(|_| self.on).map(|(_, wish)| wish)
    }
}

impl Render for Offer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((words, _)) = &self.found else { return Empty.into_any_element() };
        div()
            .pt_2()
            .flex()
            .flex_col()
            .gap_0p5()
            .child(Checkbox::new("task-watch").checked(self.on).label("Watch this for me").on_click(
                cx.listener(|this, on: &bool, _, cx| {
                    this.on = *on;
                    cx.notify();
                }),
            ))
            .child(
                div()
                    .pl(px(24.))
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("{words} The task is ticked when that is put right.")),
            )
            .into_any_element()
    }
}
