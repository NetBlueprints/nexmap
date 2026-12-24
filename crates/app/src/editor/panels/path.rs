//! Whether one device can reach another, hop by hop.

use gpui_kit::{
    component::{ActiveTheme as _, Disableable as _, Sizable as _, button::Button},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Icon, Scene};
use nexmap_plan::reach::{Level, SCOPE_NOTE, Verdict};

use super::{Panel, Slot, bar, nothing};
use crate::{
    assets::icon,
    editor::{fields::icon_button, library::art},
    theme::MONO,
    ui::{Tone, badge, eyebrow},
};

impl Panel {
    pub(super) fn path_check(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let route = self.analysis.read(cx).path.clone();
        let pair = self.session.read(cx).selected_devices().count() == 2;
        let header = bar(cx)
            .child(self.device_slot(Slot::PathFrom, "From", self.path.0.as_ref(), cx))
            .child(self.device_slot(Slot::PathTo, "To", self.path.1.as_ref(), cx))
            .child(
                icon_button("swap", Icon::Refresh, "Swap the two")
                    .disabled(self.path.0.is_none() && self.path.1.is_none())
                    .on_click(cx.listener(|this, _, _, cx| {
                        let (a, b) = std::mem::take(&mut this.path);
                        this.path = (b, a);
                        this.tab_shown(cx);
                        cx.notify();
                    })),
            )
            .child(
                Button::new("use-selection")
                    .outline()
                    .small()
                    .label("Use selection")
                    .tooltip("Select two devices on the drawing first")
                    .disabled(!pair)
                    .on_click(cx.listener(|this, _, _, cx| this.path_from_selection(cx))),
            );
        let theme = cx.theme();
        let (muted, border, hover, ring) = (theme.muted_foreground, theme.border, theme.accent, theme.ring);
        let body = match route {
            None => nothing(
                Scene::PathBlocked,
                "Can one device reach another?",
                "Choose both ends. NexMap follows the links, addresses and VLANs you drew, and shows the way on the drawing.",
                None,
                cx,
            ),
            Some(route) => {
                let tone = match route.verdict {
                    Verdict::Reachable => Tone::Good,
                    Verdict::Likely => Tone::Warning,
                    Verdict::Blocked | Verdict::NoPath => Tone::Bad,
                };
                let all: Vec<_> =
                    route.hops.iter().map(|h| h.device.clone()).chain(route.links.iter().cloned()).collect();
                let hops = route.hops.iter().enumerate().map(|(i, hop)| {
                    let id = hop.device.clone();
                    let port = |p: &Option<String>| p.clone().unwrap_or_default();
                    let way = match (port(&hop.out_port), port(&hop.in_port)) {
                        (a, b) if a.is_empty() && b.is_empty() => String::new(),
                        (a, b) if a.is_empty() => format!("into {b}"),
                        (a, b) if b.is_empty() => format!("out of {a}"),
                        (a, b) => format!("{a} to {b}"),
                    };
                    div()
                        .id(ElementId::Name(format!("hop-{i}").into()))
                        .tab_index(0)
                        .role(Role::Button)
                        .aria_label(format!("Hop {}, {}", i + 1, hop.name))
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .h(px(30.))
                        .px_2()
                        .rounded(px(3.))
                        .border_1()
                        .border_color(transparent_black())
                        .cursor_pointer()
                        .hover(|el| el.bg(hover))
                        .focus_visible(|el| el.border_color(ring))
                        .child(
                            div()
                                .w(px(18.))
                                .flex_none()
                                .font_family(MONO)
                                .text_xs()
                                .text_color(muted)
                                .child((i + 1).to_string()),
                        )
                        .child(icon(art(&hop.device_type).icon()).small().text_color(muted))
                        .child(div().truncate().text_sm().child(hop.name.clone()))
                        .when(hop.routes, |el| el.child(div().text_xs().text_color(muted).child("routes")))
                        .child(
                            div()
                                .ml_auto()
                                .flex_none()
                                .font_family(MONO)
                                .text_xs()
                                .text_color(muted)
                                .child(way),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.reveal(vec![id.clone()], cx)))
                });
                let checks = route.checks.iter().enumerate().map(|(i, check)| {
                    let (glyph, tone) = match check.level {
                        Level::Ok => (Icon::Success, Tone::Good),
                        Level::Info => (Icon::Info, Tone::Info),
                        Level::Warning => (Icon::Warning, Tone::Warning),
                        Level::Fail => (Icon::Error, Tone::Bad),
                    };
                    let about = check.objects.clone();
                    div()
                        .id(ElementId::Name(format!("check-{i}").into()))
                        .flex()
                        .items_start()
                        .gap_2p5()
                        .px_2()
                        .py_1()
                        .rounded(px(3.))
                        .when(!about.is_empty(), |el| {
                            el.cursor_pointer()
                                .hover(|el| el.bg(hover))
                                .on_click(cx.listener(move |this, _, _, cx| this.go_to(&about, cx)))
                        })
                        .child(div().pt(px(2.)).child(icon(glyph).small().text_color(tone.colour(cx))))
                        .child(div().flex_1().min_w_0().text_sm().child(check.text.clone()))
                });
                let paths = match route.separate_paths {
                    0 => None,
                    1 => Some("There is no second way round. One failed link would part them.".to_owned()),
                    n => Some(format!("{n} separate paths, so one failed link would not part them.")),
                };
                let column = |name: &'static str| {
                    div()
                        .id(name)
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_y_scroll()
                        .p_2()
                        .child(div().px_2().py_1().child(eyebrow(name, cx)))
                };
                div()
                    .flex()
                    .size_full()
                    .child(
                        div()
                            .id("verdict")
                            .role(Role::Status)
                            .aria_label(format!("{}. {}", route.verdict.label(), route.headline))
                            .flex()
                            .flex_col()
                            .flex_none()
                            .items_start()
                            .gap_2()
                            .w(px(250.))
                            .h_full()
                            .overflow_y_scroll()
                            .p_4()
                            .border_r_1()
                            .border_color(border)
                            .child(badge(tone, route.verdict.label(), cx))
                            .child(div().text_sm().child(route.headline.clone()))
                            .children(paths.map(|p| div().text_xs().text_color(muted).child(p)))
                            .when(!all.is_empty(), |el| {
                                el.child(
                                    Button::new("select-route")
                                        .outline()
                                        .xsmall()
                                        .label("Select the route")
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| this.reveal(all.clone(), cx)),
                                        ),
                                )
                            })
                            .child(div().text_xs().text_color(muted).child(SCOPE_NOTE)),
                    )
                    .child(column("The way there").border_r_1().border_color(border).children(hops))
                    .child(column("What was checked").children(checks))
                    .into_any_element()
            }
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(div().flex_1().min_h_0().child(body))
            .into_any_element()
    }
}
