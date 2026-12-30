//! What is remembered of the exports, on this computer: whether they show the address of each device,
//! whether an interactive page says names when something is clicked, and which columns lists go
//! without. The first time addresses are
//! as on the screen, and after that as they were chosen last.

use gpui_kit::*;
use nexmap_export::csv::Group;
use serde_json::{Value, json};

use crate::{settings, store::Store};

/// Where the library keeps what was chosen for exports.
pub(crate) const KEPT: &str = "export";

/// `None` until it has been chosen.
#[derive(Clone, Default)]
struct Chosen {
    addresses: Option<bool>,
    names_on_click: Option<bool>,
    no_columns: Vec<Group>,
}

impl Global for Chosen {}

/// Takes over what the library remembers.
pub(crate) fn adopt(stored: Option<&Value>, cx: &mut App) {
    let said = |word: &str| stored.and_then(|v| v[word].as_bool());
    let no_columns = Group::ALL.into_iter().filter(|g| said(word_of(*g)) == Some(false)).collect();
    let names_on_click = said("namesOnClick");
    cx.set_global(Chosen { addresses: said("addresses"), names_on_click, no_columns });
}

fn word_of(group: Group) -> &'static str {
    match group {
        Group::People => "columnsOfPeople",
        Group::Purchase => "columnsOfPurchase",
        Group::Notes => "columnsOfNotes",
    }
}

pub(super) fn no_columns(cx: &App) -> Vec<Group> {
    chosen(cx).no_columns
}

pub(super) fn keep_columns(group: Group, on: bool, cx: &mut App) {
    let mut own = chosen(cx);
    own.no_columns.retain(|g| *g != group);
    if !on {
        own.no_columns.push(group);
    }
    cx.set_global(own);
    store(word_of(group), on, cx);
}

fn chosen(cx: &App) -> Chosen {
    cx.try_global::<Chosen>().cloned().unwrap_or_default()
}

pub(super) fn shown(cx: &App) -> bool {
    chosen(cx).addresses.unwrap_or_else(|| settings::with(cx, |s| s.show_addresses))
}

pub(super) fn names_on_click(cx: &App) -> bool {
    chosen(cx).names_on_click.unwrap_or_default()
}

pub(super) fn keep(on: bool, cx: &mut App) {
    cx.set_global(Chosen { addresses: Some(on), ..chosen(cx) });
    store("addresses", on, cx);
}

pub(super) fn keep_names_on_click(on: bool, cx: &mut App) {
    cx.set_global(Chosen { names_on_click: Some(on), ..chosen(cx) });
    store("namesOnClick", on, cx);
}

fn store(word: &'static str, on: bool, cx: &mut App) {
    if let Some(store) = Store::global(cx) {
        let work = move |l: &mut nexmap_library::Library| {
            // Words a later version put there stay.
            let mut stored = l.setting(KEPT)?.filter(Value::is_object).unwrap_or_else(|| json!({}));
            stored[word] = on.into();
            l.set_setting(KEPT, &stored)
        };
        store.read(cx).read(cx, work).detach_and_log_err(cx);
    }
}
