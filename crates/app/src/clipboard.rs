//! What is on the clipboard. A spreadsheet offers the cells that were copied as text and as a
//! picture of them. On X11 the toolkit takes the picture and leaves the text out, so nothing
//! arrived in a text field. Here the text is asked for as well.

use gpui_kit::{
    App, ClipboardItem, Window,
    component::{WindowExt as _, input::AnyInputState},
};

#[cfg(target_os = "linux")]
mod x11;

/// All of it: a picture, files, and any text that comes with them.
pub fn read(cx: &App) -> Option<ClipboardItem> {
    let item = cx.read_from_clipboard()?;
    #[cfg(target_os = "linux")]
    if item.text().is_none() && cx.compositor_name() == "X11" {
        let text = x11::text().filter(|text| !text.is_empty());
        let text = text.iter().flat_map(|text| ClipboardItem::new_string(text.clone()).into_entries());
        return Some(ClipboardItem { entries: item.into_entries().chain(text).collect() });
    }
    Some(item)
}

/// Pastes text into the field in use, where the toolkit has seen only a picture and does nothing.
pub fn into_field(window: &mut Window, cx: &mut App) {
    if cx.read_from_clipboard().is_none_or(|item| item.text().is_some()) {
        return;
    }
    let Some(field) = window.focused_input(cx) else { return };
    let Some(text) = read(cx).and_then(|item| item.text()) else { return };
    match field {
        AnyInputState::Input(field) => field.update(cx, |field, cx| {
            if field.is_editable() {
                // On one line, as the toolkit does with other text, but without a space for the last end.
                field.replace(text.trim_end().replace("\r\n", " ").replace(['\r', '\n'], " "), window, cx);
            }
        }),
        AnyInputState::Textarea(field) => field.update(cx, |field, cx| {
            if field.is_editable() {
                field.replace(text, window, cx);
            }
        }),
        AnyInputState::Editor(_) | AnyInputState::Otp(_) => {}
    }
}
