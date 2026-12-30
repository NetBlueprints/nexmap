//! Pieces the export and import windows share.

use std::sync::Arc;

use gpui_kit::{
    base::FocusTrapElement as _,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        menu::{DropdownMenu as _, PopupMenuItem},
        scroll::ScrollableElement as _,
        switch::Switch,
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::{Icon, Scene, Theme as Ink, scene_svg};

use crate::{
    assets::icon,
    motion::{Mark, MarkLook, MotionExt as _, dims},
    notes, overlay,
    theme::{MONO, Signal},
    ui::{Tone, eyebrow},
};

pub fn key(list: &str, item: impl std::fmt::Display) -> ElementId {
    ElementId::Name(format!("{list}-{item}").into())
}

pub fn quiet(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_xs().line_height(px(17.)).text_color(cx.theme().muted_foreground).child(text.into())
}

pub fn mono(text: impl Into<SharedString>) -> Div {
    div().font_family(MONO).text_xs().child(text.into())
}

/// A window over the window: a heading, what is in it, and a row of buttons.
pub struct Frame {
    pub id: &'static str,
    pub title: SharedString,
    pub about: SharedString,
    pub width: f32,
    /// Fills the height it is allowed; without it the frame fits its content.
    pub height: Option<f32>,
}

impl Frame {
    pub fn render(
        self,
        focus: &FocusHandle,
        body: impl IntoElement,
        footer: impl IntoElement,
        window: &Window,
        cx: &App,
        close: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Div {
        let theme = cx.theme();
        let room = overlay::space(window, cx);
        let edge = if room.width < px(1000.) { 24. } else { 40. };
        let card = div()
            .id(self.id)
            .debug_selector(|| self.id.into())
            .role(Role::Dialog)
            .aria_label(self.title.clone())
            .flex()
            .flex_col()
            .w(px(self.width).min(room.width - px(edge)))
            .max_h(room.height - px(edge))
            .when_some(self.height, |el, height| el.h(px(height).min(room.height - px(edge))))
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_xl()
            .overflow_hidden()
            .occlude()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_4()
                    .h(px(56.))
                    .px_5()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(self.title.clone()),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child(self.about),
                            ),
                    )
                    .child(
                        icon_button("transfer-close", Icon::Close, "Close")
                            .on_click(move |_, window, cx| close(window, cx)),
                    ),
            )
            .child(body)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_5()
                    .py_3()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(footer),
            )
            .opens("transfer-arrives", 6.);
        notes::window_ground(cx)
            .flex()
            .items_center()
            .justify_center()
            .child(dims("transfer-dims", cx))
            .child(div().track_focus(focus).child(card).focus_trap("transfer-trap", focus))
    }
}

pub fn icon_button(id: impl Into<ElementId>, glyph: Icon, name: impl Into<SharedString>) -> Button {
    let name = name.into();
    Button::new(id)
        .ghost()
        .small()
        .icon(icon(glyph).size(px(15.)))
        .tooltip(name.clone())
        .accessibility_label(name)
}

/// A named setting.
pub fn field(name: &'static str, control: impl IntoElement, cx: &App) -> Div {
    div().flex().flex_col().gap_1p5().child(eyebrow(name, cx)).child(control)
}

/// A row of choices where one is chosen.
pub fn segments<T: Copy + PartialEq + 'static>(
    id: &'static str,
    name: &'static str,
    options: &[(T, &'static str)],
    chosen: T,
    cx: &App,
    choose: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    let theme = cx.theme();
    let mark = Mark::new("mark");
    let look = MarkLook { ground: theme.background, edge: theme.border, corners: px(3.) };
    div()
        .id(id)
        .role(Role::RadioGroup)
        .aria_label(name)
        .flex()
        .p(px(2.))
        .gap(px(2.))
        .rounded(px(4.))
        .bg(theme.muted)
        .child(mark.under(look))
        .children(options.iter().map(|&(value, text)| {
            let (on, choose) = (chosen == value, choose.clone());
            let selector = format!("{id}-{text}");
            div()
                .id(key(id, text))
                .debug_selector(|| selector)
                .role(Role::RadioButton)
                .aria_label(text)
                .aria_selected(on)
                .tab_index(0)
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .h(px(24.))
                .px_1p5()
                .rounded(px(3.))
                .border_1()
                .border_color(transparent_black())
                .cursor_pointer()
                .text_xs()
                .whitespace_nowrap()
                .font_weight(FontWeight::MEDIUM)
                .text_color(if on { theme.foreground } else { theme.muted_foreground })
                .hover(|el| el.text_color(theme.foreground))
                .focus_visible(|el| el.border_color(theme.ring))
                .children(on.then(|| mark.here(text)))
                .child(text)
                .on_click(move |_, window, cx| choose(value, window, cx))
        }))
}

/// Something on or off, its name on the left.
pub fn toggle(
    id: impl Into<SharedString>,
    name: impl Into<SharedString>,
    on: bool,
    cx: &App,
    change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let (id, name) = (id.into(), name.into());
    let selector = id.to_string();
    div()
        .debug_selector(move || selector)
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .min_h(px(24.))
        .text_sm()
        .text_color(cx.theme().foreground)
        .child(div().min_w_0().child(name.clone()))
        .child(
            Switch::new(id)
                .small()
                .checked(on)
                .accessibility_label(name)
                .on_click(move |on, window, cx| change(*on, window, cx)),
        )
}

/// A switch that is off and cannot be used now.
pub fn resting(id: &'static str, name: &'static str, cx: &App) -> impl IntoElement {
    div()
        .debug_selector(|| id.into())
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .min_h(px(24.))
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(name)
        .child(Switch::new(id).small().checked(false).disabled(true).accessibility_label(name))
}

/// A button that opens a menu of choices.
pub fn menu<T: Clone + PartialEq + 'static>(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    now: &T,
    picks: Vec<(T, SharedString)>,
    choose: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let (name, now) = (name.into(), now.clone());
    let shown = picks.iter().find(|(v, _)| *v == now).map_or("Choose".into(), |(_, text)| text.clone());
    Button::new(id)
        .outline()
        .small()
        .w_full()
        .justify_between()
        .overflow_hidden()
        .child(div().flex_1().min_w_0().truncate().text_left().child(shown.clone()))
        .dropdown_caret(true)
        .accessibility_label(format!("{name}: {shown}"))
        .disabled(picks.is_empty())
        .dropdown_menu(move |menu, _, _| {
            let menu = menu.min_w(px(180.)).max_h(px(320.)).scrollable(picks.len() > 9);
            picks.iter().fold(menu, |menu, (value, text)| {
                let (choose, picked) = (choose.clone(), value.clone());
                menu.item(
                    PopupMenuItem::new(text.clone())
                        .checked(*value == now)
                        .on_click(move |_, window, cx| choose(picked.clone(), window, cx)),
                )
            })
        })
        .into_any_element()
}

/// A number that goes up and down by a step.
pub fn stepper(
    id: &'static str,
    name: &'static str,
    value: f64,
    (low, high, step): (f64, f64, f64),
    unit: &'static str,
    cx: &App,
    change: impl Fn(f64, &mut Window, &mut App) + Clone + 'static,
) -> impl IntoElement {
    let side = |word: &'static str, glyph, by: f64| {
        let next = ((value + by) / step).round() * step;
        let change = change.clone();
        Button::new(key(id, word))
            .debug_selector(move || format!("{id}-{word}"))
            .outline()
            .xsmall()
            .size(px(24.))
            .icon(icon(glyph).size(px(12.)))
            .accessibility_label(format!("{word} {name}"))
            .disabled(next < low - 1e-9 || next > high + 1e-9)
            .on_click(move |_, window, cx| change(next.clamp(low, high), window, cx))
    };
    let digits = if step.fract() == 0. { format!("{value:.0}") } else { format!("{value:.1}") };
    div()
        .id(id)
        .role(Role::Group)
        .aria_label(format!("{name}: {digits} {unit}"))
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .min_h(px(26.))
        .text_sm()
        .child(div().min_w_0().child(name))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_1()
                .child(side("less", Icon::Minus, -step))
                .child(
                    mono(if unit.is_empty() { digits } else { format!("{digits} {unit}") })
                        .w(px(56.))
                        .text_center()
                        .text_color(cx.theme().foreground),
                )
                .child(side("more", Icon::Plus, step)),
        )
}

/// One of the kit's scenes.
pub fn scene(scene: Scene, width: f32, cx: &App) -> impl IntoElement {
    let ink = if cx.theme().is_dark() { Ink::Dark } else { Ink::Light };
    let drawn = Image::from_bytes(ImageFormat::Svg, scene_svg(scene, ink).into_bytes());
    img(Arc::new(drawn)).w(px(width)).flex_none()
}

/// What fills a space that has nothing else in it: what is so, and what to do.
pub fn nothing(
    picture: Scene,
    title: impl Into<SharedString>,
    hint: impl Into<SharedString>,
    cx: &App,
) -> Stateful<Div> {
    let (title, hint) = (title.into(), hint.into());
    div()
        .id("transfer-nothing")
        .role(Role::Status)
        .aria_label(format!("{title}. {hint}"))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .text_center()
        .p_6()
        .child(scene(picture, 150., cx))
        .child(div().mt_3().text_sm().font_weight(FontWeight::SEMIBOLD).child(title))
        .child(div().mt_1().max_w(px(380.)).child(quiet(hint, cx).text_sm().line_height(px(20.))))
}

/// Things worth knowing, one to a line, each with a mark in its colour.
pub fn notes(tone: Tone, lines: impl IntoIterator<Item = SharedString>, cx: &App) -> Div {
    div().flex().flex_col().gap_1().children(lines.into_iter().map(|line| {
        div()
            .flex()
            .items_start()
            .gap_2()
            .child(div().flex_none().mt(px(6.)).size(px(5.)).rounded_full().bg(tone.colour(cx)))
            .child(quiet(line, cx).min_w_0())
    }))
}

/// A boxed remark in a tone's colour.
pub fn remark(tone: Tone, text: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let (colour, text) = (tone.colour(cx), text.into());
    div()
        .id("transfer-remark")
        .role(if tone == Tone::Bad { Role::Alert } else { Role::Note })
        .aria_label(text.clone())
        .px_3()
        .py_2()
        .rounded(cx.theme().radius)
        .bg(colour.opacity(0.1))
        .text_xs()
        .line_height(px(17.))
        .text_color(colour)
        .child(text)
}

/// A bar that fills as something is made.
pub fn filling(share: f32, cx: &App) -> AnyElement {
    let share = share.clamp(0., 1.);
    div()
        .id("transfer-progress")
        .role(Role::ProgressIndicator)
        .aria_label(format!("{:.0}% done", share * 100.))
        .h(px(2.))
        .w_full()
        .bg(cx.theme().border)
        .child(div().h_full().w(relative(share)).bg(Signal::of(cx).spark))
        .into_any_element()
}

/// A bar that moves while something is read or drawn. Nobody can say how far along
/// it is, so it does not pretend to.
pub fn working(cx: &App) -> AnyElement {
    let spark = Signal::of(cx).spark;
    let track = div().relative().h(px(2.)).w_full().overflow_hidden().bg(cx.theme().border);
    let bar = div().absolute().top_0().h_full().w(relative(0.3)).bg(spark);
    let bar = bar.left(relative(0.35));
    let time = std::time::Duration::from_millis(1300);
    let bar = bar.lasts("transfer-working", time, true, cx, |el, t| el.left(relative(t * 1.3 - 0.3)));
    track.child(bar).into_any_element()
}

/// A long list with its scrollbar over the edge.
pub fn scrolls(list: UniformList, handle: &UniformListScrollHandle) -> Div {
    div().relative().size_full().child(list.track_scroll(handle).size_full()).vertical_scrollbar(handle)
}

/// The largest box of a given shape that fits in the middle of another.
pub fn fitted(room: Bounds<Pixels>, width: f32, height: f32) -> Bounds<Pixels> {
    let (w, h) = (f32::from(room.size.width), f32::from(room.size.height));
    let scale = (w / width.max(1.)).min(h / height.max(1.)).max(0.);
    let inside = size(px(width * scale), px(height * scale));
    let left = room.origin.x + (room.size.width - inside.width) / 2.;
    let top = room.origin.y + (room.size.height - inside.height) / 2.;
    Bounds::new(point(left, top), inside)
}
