//! Every task in every project, under when it is due.

use std::sync::Arc;

use gpui_kit::{
    component::{ActiveTheme as _, Selectable as _, button::Button},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Icon, Scene};
use nexmap_library::{Priority, Task, TaskState};

use super::{
    data::{TaskRow, When, due_words},
    drawer::Tab,
    pieces::{dot, focus_ring, icon_button, key, mono, nothing, panel, priority_tone, quiet, scrolls, tick},
    view::{Home, HomeEvent},
};
use crate::{
    assets::icon,
    theme::Signal,
    ui::{badge, eyebrow},
    watch,
};

const ROW: f32 = 45.;

impl Home {
    pub(super) fn render_tasks(
        &mut self,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        if self.data.tasks.is_empty() || self.task_rows.is_empty() {
            return self.render_no_tasks(cx).into_any_element();
        }
        let rows = self.task_rows.len();
        let list = uniform_list(
            "tasks",
            rows,
            cx.processor(|this: &mut Self, range: std::ops::Range<usize>, window, cx| {
                let narrow = Self::room(window, cx) < 760.;
                let rows = this.task_rows.clone();
                range
                    .filter_map(|i| Some((i, rows.get(i)?)))
                    .map(|(i, row)| match row {
                        TaskRow::Heading(when, n) => this.render_when(i, *when, *n, cx).into_any_element(),
                        TaskRow::Task(task, when) => {
                            this.render_task(task, *when, narrow, cx).into_any_element()
                        }
                    })
                    .collect()
            }),
        );
        let done = self.data.tasks.iter().filter(|t| t.state == TaskState::Done).count();
        div()
            .size_full()
            .p_6()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div().flex().flex_none().child(
                    Button::new("show-done")
                        .icon(icon(Icon::Success).size(px(14.)))
                        .label(if self.show_done {
                            "Hide finished".into()
                        } else {
                            format!("Show {done} finished")
                        })
                        .selected(self.show_done)
                        .on_click(cx.listener(|this, _, _, cx| this.show_finished(!this.show_done, cx))),
                ),
            )
            .child(
                div().flex_1().min_h_0().child(
                    panel(cx)
                        .max_h_full()
                        .h(crate::settings::row(ROW, cx) * rows as f32 + px(2.))
                        .overflow_hidden()
                        .child(scrolls(list, &self.task_scroll)),
                ),
            )
            .into_any_element()
    }

    pub(super) fn show_finished(&mut self, show: bool, cx: &mut Context<Self>) {
        self.show_done = show;
        self.arrange();
        cx.notify();
    }

    fn render_no_tasks(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let finished = !self.data.tasks.is_empty();
        let (scene, title, hint) = if finished {
            (Scene::AllClear, "Everything is done", "No task is open in any project.")
        } else {
            (
                Scene::NoMatches,
                "No tasks yet",
                "Add them in a project's details, or right-click a device in a drawing. They gather here, sorted by when they are due.",
            )
        };
        div().size_full().p_6().flex().items_center().justify_center().child(
            panel(cx).w(px(440.)).items_center().child(nothing(scene, title, hint, cx).child(
                div().mt_5().child(if finished {
                    Button::new("tasks-finished")
                        .label("Show finished tasks")
                        .on_click(cx.listener(|this, _, _, cx| this.show_finished(true, cx)))
                } else {
                    Button::new("tasks-projects").label("Choose a project").on_click(
                        cx.listener(|this, _, window, cx| this.show(super::Page::Projects, window, cx)),
                    )
                }),
            )),
        )
    }

    fn render_when(&self, i: usize, when: When, n: usize, cx: &App) -> impl IntoElement + use<> {
        let signal = Signal::of(cx);
        let colour = match when {
            When::Overdue => signal.bad,
            When::Today => signal.warning,
            When::Done => signal.good,
            _ => cx.theme().muted_foreground,
        };
        div()
            .id(("when", i))
            .role(gpui_kit::Role::Heading)
            .aria_label(format!("{}, {n}", when.label()))
            .h(crate::settings::row(ROW, cx))
            .w_full()
            .px_4()
            .pb_2()
            .flex()
            .items_end()
            .gap_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(div().h(px(15.)).flex().items_center().child(dot(colour, 6.)))
            .child(eyebrow(when.label(), cx).text_color(cx.theme().foreground))
            .child(eyebrow(n.to_string(), cx))
    }

    fn render_task(
        &self,
        task: &Arc<Task>,
        when: When,
        narrow: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let done = task.state == TaskState::Done;
        let signal = Signal::of(cx);
        let muted = cx.theme().muted_foreground;
        let name = self.data.project(&task.project).map(|p| p.name.clone()).unwrap_or_default();
        let (project, group) = (task.project.clone(), key("task-row", &task.id));
        let words = task.due.map(|d| due_words(d, self.clock.today));
        let object = task.object.clone();
        let about = object.as_ref().and_then(|o| self.data.about.get(&(task.project.clone(), o.clone())));
        let about = about.filter(|_| !narrow).cloned();
        let ticked = task.clone();
        let looked = self.data.project(&task.project).and_then(|project| project.opened_at);
        let sign = watch::sign(task, looked, &self.clock, cx);
        div()
            .id(key("task", &task.id))
            .debug_selector(|| format!("task-{}", task.title))
            .group(group.clone())
            .role(gpui_kit::Role::Button)
            .aria_label(format!("{}, {name}", task.title))
            .tab_index(0)
            .h(crate::settings::row(ROW, cx))
            .w_full()
            .px_4()
            .flex()
            .items_center()
            .gap_3()
            .border_1()
            .border_color(cx.theme().popover)
            .border_b_1()
            .hover(|s| s.bg(cx.theme().table_hover))
            .focus_visible(|s| focus_ring(s, cx))
            .child(tick(key("tick", &task.id), &task.title, done, cx).on_click(cx.listener(
                move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.tick(&ticked, cx);
                },
            )))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .when(done, |el| el.line_through().text_color(muted))
                    .child(task.title.clone()),
            )
            .when(task.priority >= Priority::High && !done, |el| {
                el.child(badge(priority_tone(task.priority), task.priority.label(), cx))
            })
            .children(watch::question(task).map(|words| {
                let words = if narrow { "Still to do?".into() } else { words };
                quiet(words, cx).flex_none()
            }))
            .children(sign)
            .when_some(about, |el, about| el.child(quiet(about, cx).max_w(px(170.)).flex_none().truncate()))
            .when_some(object, |el, object| {
                let project = task.project.clone();
                el.child(icon_button(key("at", &task.id), Icon::Focus, "Show it in the design").on_click(
                    cx.listener(move |_, _, _, cx| {
                        cx.stop_propagation();
                        cx.emit(HomeEvent::OpenAt { project: project.clone(), object: object.clone() });
                    }),
                ))
            })
            .child(quiet(name, cx).w(px(if narrow { 118. } else { 170. })).flex_none().truncate())
            .child(div().w(px(104.)).flex_none().flex().justify_end().children(words.map(|words| {
                mono(words).text_color(match when {
                    When::Overdue => signal.bad,
                    When::Today => signal.warning,
                    _ => muted,
                })
            })))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.show_details(project.clone(), Tab::Tasks, window, cx);
            }))
    }
}
