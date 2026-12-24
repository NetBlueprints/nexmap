//! Projects as cards in a column for each status.

use std::sync::Arc;

use gpui_kit::{
    component::{ActiveTheme as _, scroll::ScrollableElement as _},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_library::{Project, Status};

use super::{
    data::count,
    pieces::{dot, key, mono, panel, quiet, scrolls, status_tone},
    view::{Dragged, Home},
};
use crate::{assets::icon, theme::Signal};

const COLUMN: f32 = 216.;
const CARD: f32 = 96.;

impl Home {
    pub(super) fn render_board(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let gaps = 12. * (Status::ALL.len() - 1) as f32;
        let width = ((Self::room(window) - gaps) / Status::ALL.len() as f32).max(COLUMN);
        let columns: Vec<_> =
            Status::ALL.iter().enumerate().map(|(i, s)| self.render_column(i, *s, width, cx)).collect();
        div()
            .size_full()
            .child(
                div()
                    .id("board")
                    .size_full()
                    .overflow_x_scroll()
                    .track_scroll(&self.board_scroll)
                    .px_6()
                    .pb_6()
                    .flex()
                    .gap_3()
                    .children(columns),
            )
            .horizontal_scrollbar(&self.board_scroll)
    }

    fn render_column(
        &self,
        index: usize,
        status: Status,
        width: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let cards = self.columns.get(index).map_or(0, Vec::len);
        let list = uniform_list(
            ("column", index),
            cards,
            cx.processor(move |this: &mut Self, range: std::ops::Range<usize>, window, cx| {
                let columns = this.columns.clone();
                range
                    .filter_map(|i| columns.get(index)?.get(i))
                    .map(|project| {
                        div()
                            .px_2()
                            .pb_2()
                            .h(px(CARD + 8.))
                            .child(this.render_board_card(project, window, cx))
                    })
                    .collect()
            }),
        );
        panel(cx)
            .id(("status", index))
            .debug_selector(move || format!("column-{}", status.word()))
            .role(gpui_kit::Role::Group)
            .aria_label(format!("{}, {}", status.label(), count(cards, "project")))
            .w(px(width))
            .flex_none()
            .h_full()
            .bg(cx.theme().background)
            .overflow_hidden()
            .drag_over::<Dragged>(|s, _, _, cx| {
                s.border_color(Signal::of(cx).spark).bg(Signal::of(cx).spark.opacity(0.06))
            })
            .on_drop(cx.listener(move |this, dragged: &Dragged, _, cx| {
                this.set_status(dragged.0.clone(), status, cx);
            }))
            .child(
                div()
                    .h(px(40.))
                    .flex_none()
                    .px_3()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(dot(status_tone(status).colour(cx), 7.))
                    .child(div().flex_1().text_xs().font_weight(FontWeight::SEMIBOLD).child(status.label()))
                    .child(mono(cards.to_string()).text_color(cx.theme().muted_foreground)),
            )
            .child(div().flex_1().min_h_0().child(if cards == 0 {
                div()
                    .mx_2()
                    .h(px(CARD))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_dashed()
                    .border_color(cx.theme().border)
                    .child(quiet("Drag a project here", cx))
                    .into_any_element()
            } else {
                scrolls(list, &self.column_scroll[index]).into_any_element()
            }))
    }

    fn render_board_card(
        &mut self,
        project: &Arc<Project>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let chosen = self.selected.contains(&project.id);
        let ring = self.ringed(&project.id, window);
        let signal = Signal::of(cx);
        let muted = cx.theme().muted_foreground;
        let under = match () {
            () if project.missing => quiet("File not found", cx).text_color(signal.bad),
            () if project.has_draft => quiet("Unsaved work", cx).text_color(signal.warning),
            () => quiet(
                project.client.clone().unwrap_or_else(|| {
                    project.counts.map_or("Protected".into(), |c| count(c.devices as usize, "device"))
                }),
                cx,
            ),
        };
        let el = div()
            .id(key("project", &project.id))
            .h_full()
            .p_3()
            .flex()
            .flex_col()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().popover)
            .hover(|s| s.border_color(muted.opacity(0.55)))
            .when(chosen, |el| el.border_color(cx.theme().foreground))
            .when(ring, |el| el.border_color(cx.theme().ring))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(project.name.clone()),
                    )
                    .when(project.protected, |el| el.child(icon(Icon::Lock).size(px(12.)).text_color(muted)))
                    .when(project.pinned, |el| {
                        el.child(icon(Icon::Pin).size(px(12.)).text_color(signal.spark))
                    }),
            )
            .child(under.truncate())
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.tag_dots(project, cx))
                    .when(project.tasks > 0, |el| {
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .text_color(muted)
                                .child(icon(Icon::Tasks).size(px(12.)))
                                .child(mono(format!(
                                    "{}/{}",
                                    project.tasks - project.open_tasks,
                                    project.tasks
                                ))),
                        )
                    })
                    .when_some(project.open_issues.filter(|n| *n > 0), |el, n| {
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .text_color(signal.bad)
                                .child(icon(Icon::Warning).size(px(12.)))
                                .child(mono(n.to_string())),
                        )
                    })
                    .child(div().flex_1())
                    .children(self.due(project, false, cx)),
            );
        self.wire(project, el, cx)
    }
}
