//! What is said where something looks like a password. What a person types stays as it is, and
//! gets a quiet line under it. What is pasted or imported is left out until it is ticked.

use std::{
    cell::RefCell,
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

/// Lines that somebody has left in a field, by their hashes. Nothing here can be read back.
#[derive(Default)]
struct Lines {
    /// To be told under the field.
    waits: HashSet<u64>,
    /// They stood under a field, for somebody to see.
    shown: RefCell<HashSet<u64>>,
    /// Seen, and then the field was gone back to. Once is enough.
    told: HashSet<u64>,
    /// They came with a paste, so a doubt counts as well.
    pasted: HashSet<u64>,
}

impl Global for Lines {}

fn mark(text: &str, secret: &Secret) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.split('\n').nth(secret.line).unwrap_or_default().trim().hash(&mut hasher);
    hasher.finish()
}

/// A field with this text was left. It is judged now, and never while somebody types. It may be
/// said more than once for the same leaving, as when a design is saved from within a note.
pub fn left_field(text: &str, cx: &mut App) {
    let has_pasted = cx.try_global::<Lines>().is_some_and(|l| !l.pasted.is_empty());
    let mut all: HashSet<u64> = secrets(text, Care::Plain).iter().map(|own| mark(text, own)).collect();
    if has_pasted {
        let lines = cx.default_global::<Lines>();
        let strict = secrets(text, Care::Strict).into_iter().map(|own| mark(text, &own));
        all.extend(strict.filter(|own| lines.pasted.contains(own)));
    }
    if all.is_empty() {
        return;
    }
    let lines = cx.default_global::<Lines>();
    for own in all {
        if !lines.told.contains(&own) {
            lines.waits.insert(own);
        }
    }
}

/// A field with this text is gone to. What stood under it has been seen, and is not said again.
pub fn came_to(text: &str, cx: &mut App) {
    if cx.try_global::<Lines>().is_none_or(|l| l.waits.is_empty()) {
        return;
    }
    let all: Vec<u64> = secrets(text, Care::Strict).iter().map(|own| mark(text, own)).collect();
    let lines = cx.default_global::<Lines>();
    for own in all {
        if lines.shown.borrow_mut().remove(&own) && lines.waits.remove(&own) {
            lines.told.insert(own);
        }
    }
}

/// What is to be told of this text, where it is now shown.
pub fn showing(text: &str, cx: &App) -> Vec<Secret> {
    let found = waiting(text, cx);
    if let Some(lines) = cx.try_global::<Lines>().filter(|_| !found.is_empty()) {
        lines.shown.borrow_mut().extend(found.iter().map(|own| mark(text, own)));
    }
    found
}

/// What is to be told of this text.
pub fn waiting(text: &str, cx: &App) -> Vec<Secret> {
    let Some(lines) = cx.try_global::<Lines>().filter(|l| !l.waits.is_empty()) else { return Vec::new() };
    let mut found = secrets(text, Care::Strict);
    found.retain(|own| lines.waits.contains(&mark(text, own)));
    found
}

/// "2 lines look like passwords. A project file is no safe place for them."
pub fn remark(count: usize) -> String {
    match count {
        1 => "That looks like a password. A project file is no safe place for one.".into(),
        n => format!("{n} lines look like passwords. A project file is no safe place for them."),
    }
}

/// The quiet line under a field. `take` gets the text without what looks like a password.
pub fn hint(
    id: impl Into<ElementId>,
    text: &str,
    cx: &App,
    take: impl Fn(String, &mut Window, &mut App) + 'static,
) -> Option<Div> {
    let found = showing(text, cx);
    if found.is_empty() {
        return None;
    }
    let (text, count) = (text.to_owned(), found.len());
    Some(line(id, count, cx, move |window, cx| {
        // It may have changed since it was drawn.
        take(without(&text, &found), window, cx);
    }))
}

/// The same for text that is taken out in some other way.
pub fn line(
    id: impl Into<ElementId>,
    count: usize,
    cx: &App,
    take: impl Fn(&mut Window, &mut App) + 'static,
) -> Div {
    let words = remark(count);
    div()
        .debug_selector(|| "secret-hint".into())
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x_1p5()
        .text_xs()
        .line_height(px(16.))
        .text_color(cx.theme().muted_foreground)
        .child(div().id("secret-words").role(Role::Status).aria_label(words.clone()).min_w_0().child(words))
        .child(
            Button::new(id)
                .debug_selector(|| "secret-take-out".into())
                .outline()
                .xsmall()
                .label(if count == 1 { "Take it out" } else { "Take them out" })
                .on_click(move |_, window, cx| take(window, cx)),
        )
}

/// Several lines were pasted into something of the person's own. All of them stay, and what
/// looks like a password in them is told as soon as the field is left.
pub fn pasted(cx: &mut App) {
    let Some(text) = crate::clipboard::read(cx).and_then(|c| c.text()) else { return };
    let text = text.replace("\r\n", "\n");
    if !text.trim_end().contains('\n') {
        return;
    }
    let found = secrets(&text, Care::Strict);
    let marks: Vec<u64> = found.iter().map(|own| mark(&text, own)).collect();
    cx.default_global::<Lines>().pasted.extend(marks);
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
        .when(rows.len() > 1, |el| {
            let (tick, all) = (tick.clone(), out == 0);
            let keys: Vec<String> = rows.iter().map(|r| r.key.clone()).collect();
            el.child(
                box_row("secret-all", format!("Keep all {}", rows.len()).into(), all, cx)
                    .on_click(move |_, window, cx| keys.iter().for_each(|key| tick(key, !all, window, cx))),
            )
        })
        .children(rows.iter().enumerate().map(|(n, row)| {
            let (tick, key, keep) = (tick.clone(), row.key.clone(), row.keep);
            box_row(format!("secret-row-{n}"), row.words.clone(), keep, cx)
                .on_click(move |_, window, cx| tick(&key, !keep, window, cx))
        }))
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

fn box_row(id: impl Into<SharedString>, words: SharedString, on: bool, cx: &App) -> Stateful<Div> {
    let (id, theme) = (id.into(), cx.theme());
    let name = id.clone();
    div()
        .id(ElementId::Name(id))
        .debug_selector(move || name.to_string())
        .role(Role::CheckBox)
        .aria_label(format!("Keep {words}"))
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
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
        .child(crate::ui::tick_box(on, cx).mt(px(1.)))
        .child(
            div().flex_1().min_w_0().font_family(MONO).text_size(px(11.)).line_height(px(16.)).child(words),
        )
}
