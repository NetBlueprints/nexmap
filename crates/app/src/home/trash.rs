//! Projects on their way out. Nothing here has lost its file yet.

use std::sync::Arc;

use gpui_kit::{
    component::{ActiveTheme as _, button::Button},
    *,
};
use nexmap_art::{Icon, Scene};
use nexmap_library::Project;

use super::{
    data::ago,
    pieces::{framed, icon_button, key, mono, nothing, panel, quiet, scrolls},
    view::{Home, Page},
};
use crate::{theme::Signal, ui::eyebrow};

const ROW: f32 = 61.;

impl Home {
    pub(super) fn render_trash(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        if self.data.trashed.is_empty() {
            return div()
                .size_full()
                .p_6()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    panel(cx).w(px(440.)).items_center().child(
                        nothing(
                            Scene::AllClear,
                            "The trash is empty",
                            "Projects you remove wait here until you delete them for good.",
                            cx,
                        )
                        .child(div().mt_5().child(
                            Button::new("trash-back").label("Back to projects").on_click(
                                cx.listener(|this, _, window, cx| this.show(Page::Projects, window, cx)),
                            ),
                        )),
                    ),
                )
                .into_any_element();
        }
        let rows = self.data.trashed.len();
        let list = uniform_list(
            "trash",
            rows,
            cx.processor(|this: &mut Self, range: std::ops::Range<usize>, _, cx| {
                let data = this.data.clone();
                range.filter_map(|i| data.trashed.get(i)).map(|p| this.render_gone(p, cx)).collect()
            }),
        );
        div()
            .size_full()
            .p_6()
            .child(
                panel(cx)
                    .max_h_full()
                    .h(px(rows as f32 * ROW + 39.))
                    .overflow_hidden()
                    .child(
                        div()
                            .h(px(37.))
                            .flex_none()
                            .px_4()
                            .flex()
                            .items_center()
                            .gap_4()
                            .border_b_1()
                            .border_color(cx.theme().border)
                            .child(eyebrow("Project", cx).flex_1())
                            .child(eyebrow("Removed", cx).w(px(110.)))
                            .child(div().w(px(120.))),
                    )
                    .child(div().flex_1().min_h_0().child(scrolls(list, &self.trash_scroll))),
            )
            .into_any_element()
    }

    fn render_gone(&self, project: &Arc<Project>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (back, gone, name) = (project.id.clone(), project.id.clone(), project.name.clone());
        let path = project.path.display().to_string();
        div()
            .id(key("gone", &project.id))
            .role(gpui_kit::Role::ListItem)
            .aria_label(project.name.clone())
            .h(px(ROW))
            .w_full()
            .px_4()
            .flex()
            .items_center()
            .gap_4()
            .border_b_1()
            .border_color(cx.theme().table_row_border)
            .hover(|s| s.bg(cx.theme().table_hover))
            .child(framed(Icon::File, 32., None, cx).text_color(cx.theme().muted_foreground))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_weight(FontWeight::MEDIUM).child(project.name.clone()))
                    .child(if project.missing {
                        quiet("The file is already gone", cx).text_color(Signal::of(cx).warning)
                    } else {
                        mono(path).truncate().text_color(cx.theme().muted_foreground)
                    }),
            )
            .child(
                mono(project.trashed_at.map(|at| ago(at, &self.clock)).unwrap_or_default())
                    .w(px(110.))
                    .text_color(cx.theme().muted_foreground),
            )
            .child(
                div()
                    .w(px(120.))
                    .flex()
                    .justify_end()
                    .items_center()
                    .gap_1()
                    .child(Button::new(key("restore", &project.id)).h(px(30.)).label("Restore").on_click(
                        cx.listener(move |this, _, _, cx| this.restore(back.clone(), name.clone(), cx)),
                    ))
                    .child(icon_button(key("delete", &project.id), Icon::Trash, "Delete for good").on_click(
                        cx.listener(move |this, _, window, cx| {
                            this.confirm_delete(gone.clone(), window, cx);
                        }),
                    )),
            )
    }
}
