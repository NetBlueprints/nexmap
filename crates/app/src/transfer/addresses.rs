//! What is remembered of the exports, on this computer: whether they show the address of each device,
//! and which columns lists go without. The first time addresses are as on the screen, and after that
//! as they were chosen last. A safe
//! copy goes without what a copy of the same project has gone without before. What puts names or addresses into a page without names is chosen for
//! each file, so it is not here.

use std::collections::BTreeMap;

use gpui_kit::*;
use nexmap_export::csv::Group;
use nexmap_model::Id;
use nexmap_rack::kinds::Kinds;
use serde_json::{Value, json};

use crate::{settings, store::Store};

/// Where the library keeps what was chosen for exports.
pub(crate) const KEPT: &str = "export";

/// The same for safe copies, by project.
const COPIES: &str = "safeCopyWithout";

/// What safe copies of a project went without.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Without {
    pub kinds: Kinds,
    pub makers: bool,
    /// The last one had the floor plans, which the next one only has when somebody says so.
    pub had_floors: bool,
}

impl Without {
    fn read(stored: &Value) -> Self {
        let kinds = stored["kinds"].as_array().into_iter().flatten();
        Self {
            kinds: kinds.filter_map(|k| k.as_str().map(str::to_owned)).collect(),
            makers: stored["makers"] == true,
            had_floors: stored["hadFloors"] == true,
        }
    }
}

/// `None` until it has been chosen.
#[derive(Clone, Default)]
struct Chosen {
    addresses: Option<bool>,
    no_columns: Vec<Group>,
    copies: BTreeMap<String, Without>,
}

impl Global for Chosen {}

/// Takes over what the library remembers.
pub(crate) fn adopt(stored: Option<&Value>, cx: &mut App) {
    let said = |word: &str| stored.and_then(|v| v[word].as_bool());
    let no_columns = Group::ALL.into_iter().filter(|g| said(word_of(*g)) == Some(false)).collect();
    let copies = stored.and_then(|v| v[COPIES].as_object()).into_iter().flatten();
    let copies = copies.map(|(project, own)| (project.clone(), Without::read(own))).collect();
    cx.set_global(Chosen { addresses: said("addresses"), no_columns, copies });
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
    store(word_of(group), on.into(), cx);
}

/// What the safe copies of this project went without so far.
pub(super) fn copies_without(project: &Id, cx: &App) -> Without {
    chosen(cx).copies.remove(project.as_str()).unwrap_or_default()
}

/// Remembers it for the next copy. What one of them has all the same is not remembered, as nobody
/// would notice it in the one after that.
pub(super) fn keep_copies_without(project: &Id, without: Without, cx: &mut App) {
    let mut own = chosen(cx);
    let all = own.copies.entry(project.as_str().to_owned()).or_default();
    let before = all.clone();
    all.kinds.extend(without.kinds);
    all.makers |= without.makers;
    all.had_floors = without.had_floors;
    if *all != before {
        let one = |(project, own): (&String, &Without)| {
            let mut stored = json!({ "kinds": own.kinds, "makers": own.makers });
            if own.had_floors {
                stored["hadFloors"] = true.into();
            }
            (project.clone(), stored)
        };
        let copies = Value::Object(own.copies.iter().map(one).collect());
        cx.set_global(own);
        store(COPIES, copies, cx);
    }
}

fn chosen(cx: &App) -> Chosen {
    cx.try_global::<Chosen>().cloned().unwrap_or_default()
}

pub(super) fn shown(cx: &App) -> bool {
    chosen(cx).addresses.unwrap_or_else(|| settings::with(cx, |s| s.show_addresses))
}

pub(super) fn keep(on: bool, cx: &mut App) {
    cx.set_global(Chosen { addresses: Some(on), ..chosen(cx) });
    store("addresses", on.into(), cx);
}

fn store(word: &'static str, value: Value, cx: &mut App) {
    if let Some(store) = Store::global(cx) {
        let work = move |l: &mut nexmap_library::Library| {
            // Words a later version put there stay.
            let mut stored = l.setting(KEPT)?.filter(Value::is_object).unwrap_or_else(|| json!({}));
            stored[word] = value;
            l.set_setting(KEPT, &stored)
        };
        store.read(cx).read(cx, work).detach_and_log_err(cx);
    }
}
