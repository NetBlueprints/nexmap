//! What goes in between two ports, as a list to choose from. The racks and the diagram ask
//! in the same words.

use gpui_kit::{component::ActiveTheme as _, prelude::FluentBuilder as _, *};
use nexmap_engine::fit::{Between, Way};
use nexmap_rack::joining::AS_IS;

use crate::theme::Signal;

/// One answer: its key in files, what it is, and one line on what it means.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub key: &'static str,
    pub title: SharedString,
    pub says: SharedString,
}

/// Every answer for a question, best first. Joining the two as they are is the last, and
/// only there where something is missing.
pub fn answers(between: &Between) -> Vec<Answer> {
    let one =
        |way: &Way| Answer { key: way.key, title: way.title.clone().into(), says: way.says.clone().into() };
    let mut out: Vec<Answer> = between.ways.iter().map(one).collect();
    out.push(match between.case.is_needed() {
        true => Answer {
            key: AS_IS,
            title: "Connect as it is".into(),
            says: "Nothing is added. The cable is marked, and the checks go on naming it.".into(),
        },
        false => Answer {
            key: AS_IS,
            title: "Decide later".into(),
            says: "Only the cable is drawn. NexMap takes it for the usual kind.".into(),
        },
    });
    out
}

/// The answers as a list where one is chosen.
pub fn list(
    id: &'static str,
    answers: &[Answer],
    chosen: usize,
    choose: impl Fn(usize, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    let (border, muted, accent, hover) = (theme.border, theme.muted_foreground, theme.accent, theme.muted);
    let spark = Signal::of(cx).spark;
    div().id(id).role(Role::RadioGroup).aria_label("What goes in between").flex().flex_col().gap_1().children(
        answers.iter().enumerate().map(|(i, answer)| {
            let on = i == chosen;
            let choose = choose.clone();
            let key = answer.key;
            div()
                .id(ElementId::Name(format!("{id}-{key}").into()))
                .debug_selector(move || format!("{id}-{key}"))
                .role(Role::RadioButton)
                .aria_label(format!("{}. {}", answer.title, answer.says))
                .aria_selected(on)
                .cursor_pointer()
                .flex()
                .items_start()
                .gap_2()
                .px_2()
                .py_1p5()
                .rounded(px(4.))
                .border_1()
                .border_color(if on { spark } else { border.opacity(0.7) })
                .when(on, |el| el.bg(accent))
                .when(!on, |el| el.hover(|el| el.bg(hover)))
                .child(
                    div()
                        .mt(px(3.))
                        .size(px(12.))
                        .flex_none()
                        .rounded_full()
                        .border_1()
                        .border_color(if on { spark } else { muted })
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(on, |el| el.child(div().size(px(6.)).rounded_full().bg(spark))),
                )
                .child(
                    div()
                        .min_w_0()
                        .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(answer.title.clone()))
                        .child(
                            div().text_xs().line_height(px(16.)).text_color(muted).child(answer.says.clone()),
                        ),
                )
                .on_click(move |_, window, cx| choose(i, window, cx))
        }),
    )
}
