//! All the symbols on one page, to look them over.

use gpui_kit::{component::ActiveTheme as _, *};
use nexmap_art::service::symbols;

use nexmap_services::{Group, all, find};

use super::screen::symbol;
use crate::ui::eyebrow;

pub struct Symbols;

impl Render for Symbols {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let cell = |slug: &'static str, group: &'static str, name: SharedString, large: f32| {
            div()
                .w(px(84.))
                .py(px(5.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(5.))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap(px(8.))
                        .child(symbol(slug, group, large, cx))
                        .child(symbol(slug, group, 16., cx)),
                )
                .child(
                    div()
                        .w_full()
                        .text_center()
                        .text_size(px(9.))
                        .line_height(px(11.))
                        .truncate()
                        .child(name),
                )
        };
        let own = |group: Group| {
            symbols().iter().filter_map(move |s| find(s.slug)).filter(move |k| k.group == group)
        };
        let count = all().iter().filter(|k| symbols().iter().any(|s| s.slug == k.slug)).count();
        let row = |title: &'static str, cells: Vec<Div>| {
            div()
                .flex()
                .border_t_1()
                .border_color(cx.theme().border)
                .py(px(3.))
                .child(div().w(px(150.)).flex_none().pt(px(12.)).child(eyebrow(title, cx)))
                .child(div().flex_1().flex().flex_wrap().children(cells))
        };
        div()
            .size_full()
            .p_5()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .child(
                div()
                    .pb_3()
                    .flex()
                    .items_baseline()
                    .gap_3()
                    .child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child("What runs, drawn by us"))
                    .child(div().text_sm().text_color(muted).child(format!(
                        "{count} services with a symbol of their own, {} groups for the rest. Each shows what the thing does; none is anybody's logo.",
                        Group::ALL.len()
                    ))),
            )
            .child(row(
                "The groups",
                Group::ALL.iter().map(|g| cell(g.slug(), g.slug(), g.label().into(), 28.)).collect(),
            ))
            .children(Group::ALL.iter().map(|group| {
                row(group.label(), own(*group).map(|k| cell(k.slug, k.group.slug(), k.name.into(), 28.)).collect())
            }))
    }
}
