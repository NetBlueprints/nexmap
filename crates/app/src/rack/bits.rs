//! Small pieces this screen is built from.

use gpui_kit::{
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;

use crate::{
    assets::icon,
    motion::{self, Mark, MarkLook},
    theme::{MONO, Signal},
    tour::mark,
    ui::{Tone, eyebrow},
};

/// Names one element of a list after what it shows, so it keeps its state when
/// the list changes.
pub fn key(list: &str, item: impl AsRef<str>) -> ElementId {
    ElementId::Name(format!("{list}-{}", item.as_ref()).into())
}

/// A button that is only an icon. The label is its tooltip, and what a screen
/// reader says.
pub fn tool(id: impl Into<ElementId>, glyph: Icon, label: impl Into<SharedString>, on: bool) -> Button {
    let label = label.into();
    Button::new(id)
        .ghost()
        .small()
        .icon(icon(glyph))
        .selected(on)
        .toggled(on)
        .tooltip(label.clone())
        .accessibility_label(label)
}

/// A row of choices where one is chosen.
pub fn segments<T: Copy + PartialEq + 'static>(
    id: &'static str,
    label: &'static str,
    options: &[(T, &'static str)],
    chosen: Option<T>,
    cx: &App,
    choose: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    let theme = cx.theme();
    let slider = Mark::new("mark");
    let look = MarkLook { ground: theme.background, edge: theme.border, corners: px(3.) };
    let spark = Signal::of(cx).spark;
    div()
        .id(id)
        .role(Role::RadioGroup)
        .aria_label(label)
        .flex()
        .flex_none()
        .p(px(2.))
        .gap(px(2.))
        .rounded(px(4.))
        .bg(theme.muted)
        .child(slider.under(look))
        .children(options.iter().map(|&(value, text)| {
            let on = chosen == Some(value);
            let choose = choose.clone();
            div()
                .id(key(id, text))
                .relative()
                .child(mark(format!("{id}-{text}")))
                .role(Role::RadioButton)
                .aria_label(text)
                .aria_selected(on)
                .tab_index(0)
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .h(px(22.))
                .px_2()
                .rounded(px(3.))
                .border_1()
                .border_color(gpui_kit::transparent_black())
                .cursor_pointer()
                .text_xs()
                .whitespace_nowrap()
                .font_weight(FontWeight::MEDIUM)
                .text_color(if on { theme.foreground } else { theme.muted_foreground })
                .hover(|el| el.text_color(theme.foreground))
                .focus_visible(|el| el.border_color(spark))
                .children(on.then(|| slider.here(text)))
                .child(text)
                .on_click(move |_, window, cx| choose(value, window, cx))
        }))
}

/// A heading with a hairline above it, and what belongs under it.
pub fn section(title: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .px_4()
        .py_3()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(eyebrow(title, cx))
}

/// A name on the left and its value on the right.
pub fn fact(name: impl Into<SharedString>, value: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex()
        .justify_between()
        .gap_3()
        .text_sm()
        .child(div().flex_none().text_color(cx.theme().muted_foreground).child(name.into()))
        .child(
            div().min_w_0().truncate().font_family(MONO).text_xs().line_height(px(20.)).child(value.into()),
        )
}

/// How full something is, as a bar with a mark at its limit.
pub fn meter(
    name: &'static str,
    value: impl Into<SharedString>,
    share: Option<f64>,
    tone: Tone,
    cx: &App,
) -> Stateful<Div> {
    let value = value.into();
    let colour = if tone == Tone::Neutral { cx.theme().foreground } else { tone.colour(cx) };
    let ring = cx.theme().ring;
    div()
        .id(name)
        .role(Role::Meter)
        .aria_label(format!("{name}, {value}"))
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .flex()
                .justify_between()
                .text_xs()
                .child(div().text_color(cx.theme().muted_foreground).child(name))
                .child(motion::figure("value", value, move |text, glow| {
                    let ground = ring.opacity(0.28 * glow);
                    div().font_family(MONO).rounded(px(3.)).bg(ground).child(text).into_any_element()
                })),
        )
        .child(div().h(px(4.)).w_full().rounded(px(2.)).bg(cx.theme().muted).child(
            div().h_full().rounded(px(2.)).bg(colour).w(relative(share.unwrap_or(0.).clamp(0., 1.) as f32)),
        ))
}

/// A score as signal strength.
pub fn bars(score: u8, tone: Tone, cx: &App) -> Div {
    let filled = score.div_ceil(20);
    let (on, off) = (tone.colour(cx), cx.theme().border);
    div().flex().flex_none().items_end().gap(px(2.)).children(
        (0..5u8)
            .map(|i| div().w(px(3.)).h(px(4. + f32::from(i) * 2.5)).bg(if i < filled { on } else { off })),
    )
}

/// One line that can be pressed, for lists.
pub fn row(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let spark = Signal::of(cx).spark;
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .aria_selected(on)
        .tab_index(0)
        .cursor_pointer()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .rounded(px(3.))
        .border_1()
        .border_color(gpui_kit::transparent_black())
        .when(on, |el| el.bg(theme.accent).border_color(theme.border))
        .hover(|el| el.bg(theme.muted))
        .focus_visible(|el| el.border_color(spark))
}
