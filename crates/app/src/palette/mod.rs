//! One place to type what you want: actions, devices, templates, places and rules.

pub mod commands;
mod index;
#[cfg(feature = "frames")]
mod shots;
mod view;

use gpui_kit::{App, actions};
pub use index::{Around, Choice, Recent, template_name};
#[cfg(feature = "frames")]
pub use shots::shots;
pub use view::{Palette, PaletteEvent};

use crate::keys;

actions!(palette, [Previous, Next, PageUp, PageDown, Choose, Dismiss]);

/// Sets up the palette's own keys. Call once, at start-up.
pub fn init(cx: &mut App) {
    keys::bind(
        cx,
        "Palette > Input",
        [
            ("up", Box::new(Previous)),
            ("down", Box::new(Next)),
            ("tab", Box::new(Next)),
            ("shift-tab", Box::new(Previous)),
            ("pageup", Box::new(PageUp)),
            ("pagedown", Box::new(PageDown)),
            ("enter", Box::new(Choose)),
            ("escape", Box::new(Dismiss)),
        ],
    );
}
