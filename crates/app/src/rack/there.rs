//! Which part of a design is there already, for the lists of what to buy: nothing of it, what is
//! not planned, or what a version with a name had.

use gpui_kit::{
    component::{
        Sizable as _,
        button::Button,
        menu::{DropdownMenu as _, PopupMenuItem},
    },
    *,
};
use nexmap_model::Id;
use nexmap_rack::buying::There;

use crate::store::Store;

/// A version that somebody has named.
#[derive(Clone, Debug, PartialEq)]
pub struct Named {
    pub id: Id,
    pub name: SharedString,
}

/// What can be chosen.
#[derive(Clone, Debug, PartialEq)]
pub enum Pick {
    Nothing,
    Marked,
    Version(Named),
}

/// The versions of a project with a name, the newest first. One kept under a password that is not
/// known here cannot be looked into.
pub fn versions(project: &Id, cx: &App) -> Task<Vec<Named>> {
    let Some(store) = Store::global(cx) else { return Task::ready(Vec::new()) };
    let project = project.clone();
    let found = store.read(cx).read(cx, move |library| library.versions(&project));
    cx.background_spawn(async move {
        let mut all = found.await.unwrap_or_default();
        all.retain(|v| !v.locked);
        all.sort_by_key(|v| std::cmp::Reverse(v.created_at));
        let named = all.into_iter().filter_map(|v| Some(Named { id: v.id, name: v.name?.into() }));
        named.filter(|v| !v.name.trim().is_empty()).collect()
    })
}

/// Gets what was picked ready. `None` if the version cannot be read.
pub fn read(pick: Pick, project: Option<&Id>, cx: &App) -> Task<Option<There>> {
    let Named { id, name } = match pick {
        Pick::Nothing => return Task::ready(Some(There::Nothing)),
        Pick::Marked => return Task::ready(Some(There::Marked)),
        Pick::Version(named) => named,
    };
    let Some((store, project)) = Store::global(cx).zip(project.cloned()) else { return Task::ready(None) };
    let version = id.clone();
    let design = store.read(cx).read(cx, move |library| library.load_version(&project, &version));
    cx.background_spawn(async move {
        let design = design.await.ok()?.into();
        Some(There::Version { id, name: name.to_string(), design })
    })
}

/// "As found", or "Nothing".
fn words(there: &There) -> SharedString {
    match there {
        There::Nothing => "Nothing".into(),
        There::Marked => "What is not planned".into(),
        There::Version { name, .. } => name.clone().into(),
    }
}

/// The button that says what counts as there, with all there is to choose from.
pub fn button(
    there: &There,
    versions: &[Named],
    choose: impl Fn(Pick, &mut Window, &mut App) + Clone + 'static,
) -> impl IntoElement {
    let now = match there {
        There::Nothing => Pick::Nothing,
        There::Marked => Pick::Marked,
        There::Version { id, name, .. } => Pick::Version(Named { id: id.clone(), name: name.clone().into() }),
    };
    let mut picks = vec![
        (Pick::Nothing, "Nothing, all of it is to be bought".into()),
        (Pick::Marked, "What is not planned: every device but those set to Planned".into()),
    ];
    let named = |v: &Named| (Pick::Version(v.clone()), format!("What the version “{}” had", v.name));
    picks.extend(versions.iter().map(named));
    Button::new("there-already")
        .debug_selector(|| "there-already".into())
        .outline()
        .small()
        .label(format!("There already: {}", words(there)))
        .dropdown_caret(true)
        .tooltip("What does not have to be bought")
        .dropdown_menu(move |menu, _, _| {
            let menu = menu.max_w(px(460.));
            picks.iter().fold(menu, |menu, (pick, name): &(Pick, String)| {
                let (choose, own) = (choose.clone(), pick.clone());
                let item = PopupMenuItem::new(name.clone()).checked(*pick == now);
                menu.item(item.on_click(move |_, window, cx| choose(own.clone(), window, cx)))
            })
        })
}
