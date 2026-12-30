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

/// Pastes text into the field in use, where the toolkit has seen only a picture and does nothing,
/// and cells into a field of one line, where nobody would see the tab between them.
pub fn into_field(window: &mut Window, cx: &mut App) {
    let Some(item) = cx.read_from_clipboard() else { return };
    let Some(field) = window.focused_input(cx) else { return };
    let seen = item.text();
    let is_cells = seen.as_ref().is_some_and(|text| text.contains('\t'));
    if seen.is_some() && !(is_cells && matches!(field, AnyInputState::Input(_))) {
        return;
    }
    let Some(text) = seen.or_else(|| read(cx)?.text()) else { return };
    // The toolkit would paste it once more.
    cx.stop_propagation();
    match field {
        AnyInputState::Input(field) => field.update(cx, |field, cx| {
            if field.is_editable() {
                // On one line, as the toolkit does with other text, but without a space for the last end.
                let text = text.trim_end().replace("\r\n", " ").replace(['\r', '\n', '\t'], " ");
                field.replace(text, window, cx);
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
