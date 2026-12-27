//! Whether what is exported shows the address of each device. The first time it does as the
//! screen does, and after that as it was chosen last.

use gpui_kit::*;
use serde_json::{Value, json};

use crate::{settings, store::Store};

/// Where the library keeps what was chosen for exports.
pub(crate) const KEPT: &str = "export";

/// `None` until it has been chosen.
struct Chosen(Option<bool>);

impl Global for Chosen {}

/// Takes over what the library remembers.
pub(crate) fn adopt(stored: Option<&Value>, cx: &mut App) {
    cx.set_global(Chosen(stored.and_then(|v| v["addresses"].as_bool())));
}

pub(super) fn shown(cx: &App) -> bool {
    let chosen = cx.try_global::<Chosen>().and_then(|chosen| chosen.0);
    chosen.unwrap_or_else(|| settings::with(cx, |s| s.show_addresses))
}

pub(super) fn keep(on: bool, cx: &mut App) {
    cx.set_global(Chosen(Some(on)));
    if let Some(store) = Store::global(cx) {
        let work = move |l: &mut nexmap_library::Library| {
            // Words a later version put there stay.
            let mut stored = l.setting(KEPT)?.filter(Value::is_object).unwrap_or_else(|| json!({}));
            stored["addresses"] = on.into();
            l.set_setting(KEPT, &stored)
        };
        store.read(cx).read(cx, work).detach_and_log_err(cx);
    }
}
