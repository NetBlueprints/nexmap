//! What is said where something looks like a password. What a person types stays as it is, and
//! gets a quiet line under it. What is pasted or imported is left out until it is ticked.

use std::{
    collections::HashSet,
    hash::{DefaultHasher, Hash as _, Hasher as _},
    rc::Rc,
};

use gpui_kit::{
    component::{ActiveTheme as _, Sizable as _, button::Button},
    prelude::FluentBuilder as _,
    *,
};
use nexmap_art::Icon;
use nexmap_model::{Care, Secret, left_out, secrets, without};

use crate::{assets::icon, theme::MONO};

/// Rows that are named one by one.
const NAMED: usize = 40;

/// Lines that somebody has left in a field, by their hashes. Nothing here can be read back.
#[derive(Default)]
struct Lines {
    /// To be told under the field.
    waits: HashSet<u64>,
    /// Told once, which is enough.
    told: HashSet<u64>,
}

impl Global for Lines {}

fn mark(text: &str, secret: &Secret) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.split('\n').nth(secret.line).unwrap_or_default().trim().hash(&mut hasher);
    hasher.finish()
}

/// A field with this text was left. It is judged now, and never while somebody types.
pub fn left_field(text: &str, cx: &mut App) {
    let found = secrets(text, Care::Plain);
    if found.is_empty() {
        return;
    }
    let lines = cx.default_global::<Lines>();
    for own in &found {
        let own = mark(text, own);
        if lines.waits.remove(&own) {
            lines.told.insert(own);
        } else if !lines.told.contains(&own) {
            lines.waits.insert(own);
        }
    }
}

/// What is to be told of this text.
pub fn waiting(text: &str, cx: &App) -> Vec<Secret> {
    let Some(lines) = cx.try_global::<Lines>().filter(|l| !l.waits.is_empty()) else { return Vec::new() };
    let mut found = secrets(text, Care::Plain);
    found.retain(|own| lines.waits.contains(&mark(text, own)));
    found
}

/// The quiet line under a field. `take` gets the text without what looks like a password.
pub fn hint(
    id: impl Into<ElementId>,
    text: &str,
    cx: &App,
    take: impl Fn(String, &mut Window, &mut App) + 'static,
) -> Option<Div> {
    let found = waiting(text, cx);
    if found.is_empty() {
        return None;
    }
    let text = text.to_owned();
    Some(line(id, cx, move |window, cx| {
        // It may have changed since it was drawn.
        take(without(&text, &found), window, cx);
    }))
}

/// The same for text that is taken out in some other way.
pub fn line(id: impl Into<ElementId>, cx: &App, take: impl Fn(&mut Window, &mut App) + 'static) -> Div {
    const WORDS: &str = "That looks like a password. A project file is no safe place for one.";
    div()
        .debug_selector(|| "secret-hint".into())
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x_1p5()
        .text_xs()
        .line_height(px(16.))
        .text_color(cx.theme().muted_foreground)
        .child(div().id("secret-words").role(Role::Status).aria_label(WORDS).min_w_0().child(WORDS))
        .child(
            Button::new(id)
                .debug_selector(|| "secret-take-out".into())
                .outline()
                .xsmall()
                .label("Take it out")
                .on_click(move |_, window, cx| take(window, cx)),
        )
}

/// Several lines that were pasted into a note, and what of them was left out.
#[derive(Clone, Debug)]
pub struct Pasted {
    pub whole: String,
    pub clean: String,
    /// "line 3: DB_PASSWORD=…"
    pub words: Vec<SharedString>,
}

/// Looks through what is pasted. One line is as if it was typed, and stays.
pub fn look_through(text: &str) -> Option<Pasted> {
    let whole = text.replace("\r\n", "\n");
    if !whole.trim_end().contains('\n') {
        return None;
    }
    let found = secrets(&whole, Care::Strict);
    if found.is_empty() {
        return None;
    }
    let words = found.iter().map(|s| format!("line {}: {}", s.line + 1, s.begins).into()).collect();
    Some(Pasted { clean: without(&whole, &found), whole, words })
}

/// What was left out of something pasted, and the way to have it all the same.
pub fn pasted(own: &Pasted, cx: &App, put_back: impl Fn(&mut Window, &mut App) + 'static) -> Div {
    let words = left_out(own.words.len());
    div()
        .debug_selector(|| "secret-pasted".into())
        .flex()
        .flex_col()
        .items_start()
        .gap_1()
        .text_xs()
        .line_height(px(16.))
        .text_color(cx.theme().muted_foreground)
        .child(div().id("secret-words").role(Role::Status).aria_label(words.clone()).child(words))
        .children(own.words.iter().take(6).map(|w| div().font_family(MONO).child(w.clone())))
        .when(own.words.len() > 6, |el| el.child(format!("And {} more.", own.words.len() - 6)))
        .child(
            Button::new("secret-put-back")
                .debug_selector(|| "secret-put-back".into())
                .outline()
                .xsmall()
                .label("Put them back")
                .on_click(move |_, window, cx| put_back(window, cx)),
        )
}

/// One thing that is left out unless its box is ticked.
#[derive(Clone, Debug)]
pub struct Row {
    pub key: String,
    /// "Line 14, DB_PASSWORD=…". Never the password.
    pub words: SharedString,
    pub keep: bool,
}

/// All that was found in what somebody pasted or chose, each with a box to keep it.
pub fn list(rows: &[Row], cx: &App, tick: impl Fn(&str, bool, &mut Window, &mut App) + 'static) -> Div {
    let theme = cx.theme();
    let out = rows.iter().filter(|r| !r.keep).count();
    let words = match out {
        0 => "All of them come in, passwords too.".to_owned(),
        n => left_out(n),
    };
    let tick = Rc::new(tick);
    div()
        .debug_selector(|| "secrets".into())
        .flex()
        .flex_col()
        .gap_1()
        .p_2()
        .rounded(theme.radius)
        .bg(theme.muted)
        .child(
            div()
                .id("secret-words")
                .role(Role::Status)
                .aria_label(words.clone())
                .text_xs()
                .line_height(px(16.))
                .child(words),
        )
        .children(rows.iter().take(NAMED).enumerate().map(|(n, row)| {
            let (tick, key, keep) = (tick.clone(), row.key.clone(), row.keep);
            div()
                .id(("secret-row", n))
                .debug_selector(move || format!("secret-row-{n}"))
                .role(Role::CheckBox)
                .aria_label(format!("Keep {}", row.words))
                .aria_toggled(if keep { Toggled::True } else { Toggled::False })
                .tab_index(0)
                .flex()
                .items_start()
                .gap_1p5()
                .px_1()
                .py(px(2.))
                .rounded(px(3.))
                .border_1()
                .border_color(transparent_black())
                .cursor_pointer()
                .hover(|el| el.bg(theme.accent))
                .focus_visible(|el| el.border_color(theme.ring))
                .child(crate::ui::tick_box(keep, cx).mt(px(1.)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(MONO)
                        .text_size(px(11.))
                        .line_height(px(16.))
                        .child(row.words.clone()),
                )
                .on_click(move |_, window, cx| tick(&key, !keep, window, cx))
        }))
        .when(rows.len() > NAMED, |el| {
            el.child(div().text_xs().child(format!("And {} more.", rows.len() - NAMED)))
        })
        .child(
            div()
                .flex()
                .gap_1p5()
                .text_xs()
                .line_height(px(16.))
                .text_color(theme.muted_foreground)
                .child(icon(Icon::Info).size(px(13.)).flex_none().mt(px(1.5)))
                .child("Tick a line to keep it."),
        )
}
