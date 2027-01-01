//! Small pieces shared by every screen, from the Signal design language.

use gpui_kit::{
    component::{
        ActiveTheme as _,
        input::{IndentInline, InputState, OutdentInline},
    },
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;

use crate::{
    assets::icon,
    theme::{MONO, Signal},
};

/// A text for one line of a drawing, where a line break has no place.
pub fn on_one_line(text: impl Into<SharedString>) -> SharedString {
    let text = text.into();
    if !text.contains(char::is_control) {
        return text;
    }
    text.replace(char::is_control, " ").into()
}

/// Round a field of several lines: Tab and Shift+Tab leave it, as they leave every other field, and
/// write no spaces into it.
pub fn tab_leaves(field: impl IntoElement) -> Div {
    div()
        .capture_action(|_: &IndentInline, window, cx| {
            cx.stop_propagation();
            window.focus_next(cx);
        })
        .capture_action(|_: &OutdentInline, window, cx| {
            cx.stop_propagation();
            window.focus_prev(cx);
        })
        .child(field)
}

/// Whether the processor draws this window, because there is no graphics card. Every frame
/// then costs many times as much, so nothing moves that need not. Windows does not call the
/// driver it uses without a card a software one, so the names are asked too.
pub fn draws_without_a_card(window: &Window) -> bool {
    window.gpu_specs().is_some_and(|gpu| {
        let name = format!("{} {}", gpu.device_name, gpu.driver_name).to_lowercase();
        let known = ["microsoft basic", "warp", "llvmpipe", "lavapipe", "swiftshader", "softpipe"];
        gpu.is_software_emulated || known.iter().any(|one| name.contains(one))
    })
}

/// How long the name of a room, a rack or an organisation may get while somebody types it.
pub const LONGEST_NAME: usize = 120;

fn fits(name: &str, _: &mut App) -> bool {
    name.chars().count() <= LONGEST_NAME
}

/// A field for such a name. It takes no more letters than fit, so that one sees where it ends. A
/// longer name from a file stays as it is.
pub fn name_field(field: InputState) -> InputState {
    field.validate(fits)
}

/// Puts a name there that nobody has typed, however long it is.
pub fn put_name(field: &Entity<InputState>, name: String, window: &mut Window, cx: &mut App) {
    field.update(cx, |field, cx| {
        field.set_validator(|_, _| true, cx);
        field.set_value(name, window, cx);
        field.set_validator(fits, cx);
    });
}

/// What a field held right after it was filled. A field of one line drops line breaks and tabs, so
/// it can hold something else than the design does. Only what somebody changes there is stored.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Held(SharedString);

impl Held {
    pub fn in_field(field: &Entity<InputState>, cx: &App) -> Self {
        Self(field.read(cx).value())
    }

    pub fn new(value: SharedString) -> Self {
        Self(value)
    }

    /// The text there now, or `None` if nobody has changed it.
    pub fn changed(&self, now: SharedString) -> Option<SharedString> {
        (now != self.0).then_some(now)
    }

    /// The same of a field.
    pub fn typed(&self, field: &Entity<InputState>, cx: &App) -> Option<SharedString> {
        self.changed(field.read(cx).value())
    }
}

/// Words that began a line, for the middle of a sentence: "Add PDU on feed A" as "add PDU on feed
/// A". What is written in capitals stays so.
pub fn mid_sentence(text: &str) -> String {
    let first = text.split_whitespace().next().unwrap_or_default();
    if first.chars().filter(|c| c.is_uppercase()).count() > 1 || first.contains(|c: char| c.is_numeric()) {
        return text.to_owned();
    }
    let mut letters = text.chars();
    let small = letters.next().map(|c| c.to_lowercase().to_string()).unwrap_or_default();
    small + letters.as_str()
}

/// The voice of the interface: names a section, column or field.
pub fn eyebrow(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .font_family(MONO)
        .text_size(px(10.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(cx.theme().muted_foreground)
        .child(text.into().to_uppercase())
}

/// Names, numbers and dates that should line up.
/// Beside a list that is cut short, so that nobody takes it for all there is.
pub fn cut_short(shown: usize, all: usize) -> Option<String> {
    (shown < all).then(|| format!("{shown} of {all}. Type more of the name to find the rest."))
}

pub fn figures(text: impl Into<SharedString>) -> Div {
    div().font_family(MONO).text_xs().child(text.into())
}

/// A shortcut, drawn as its keys.
pub fn key_cap(keys: &Keystroke, cx: &App) -> Div {
    div()
        .flex_none()
        .px_1p5()
        .py_0p5()
        .border_1()
        .border_color(cx.theme().input)
        .rounded(px(3.))
        .font_family(MONO)
        .text_size(px(10.))
        .text_color(cx.theme().muted_foreground)
        .child(component::kbd::Kbd::format(keys))
}

/// A flat panel with a hairline edge.
pub fn card(cx: &App) -> Div {
    div().border_1().border_color(cx.theme().border).bg(cx.theme().background).rounded(cx.theme().radius)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    Good,
    Fair,
    Warning,
    Bad,
    Info,
    #[default]
    Neutral,
}

impl Tone {
    pub fn colour(self, cx: &App) -> Hsla {
        let signal = Signal::of(cx);
        match self {
            Self::Good => signal.good,
            Self::Fair => signal.fair,
            Self::Warning => signal.warning,
            Self::Bad => signal.bad,
            Self::Info => signal.info,
            Self::Neutral => cx.theme().muted_foreground,
        }
    }
}

/// A status in a word, with a dot in its colour. Never colour alone.
pub fn badge(tone: Tone, text: impl Into<SharedString>, cx: &App) -> Div {
    let colour = tone.colour(cx);
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .px_2()
        .py_0p5()
        .rounded(px(3.))
        .border_1()
        .border_color(colour.opacity(0.25))
        .bg(colour.opacity(0.08))
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(colour)
        .child(div().size(px(6.)).rounded_full().bg(colour))
        .child(text.into())
}

/// What a screen shows when there is nothing in it: say what is missing, and
/// what to do. Add a button as a child.
pub fn empty_state(
    glyph: Icon,
    title: impl Into<SharedString>,
    hint: impl Into<SharedString>,
    cx: &App,
) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .p_8()
        .child(div().text_color(cx.theme().muted_foreground).child(icon(glyph).size(px(32.))))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title.into()))
        .child(div().text_sm().text_color(cx.theme().muted_foreground).child(hint.into()))
}

/// A box that is ticked or not.
pub fn tick_box(on: bool, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .flex_none()
        .size(px(15.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.))
        .border_1()
        .border_color(if on { theme.primary } else { theme.muted_foreground.opacity(0.6) })
        .when(on, |el| {
            el.bg(theme.primary).text_color(theme.primary_foreground).child(icon(Icon::Check).size(px(11.)))
        })
}
