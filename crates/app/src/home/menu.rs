//! Menus of what can be done with projects.

use gpui_kit::{
    component::menu::{PopupMenu, PopupMenuItem},
    *,
};
use nexmap_art::Icon;
use nexmap_library::Status;
use nexmap_model::Id;

use super::{
    drawer::Tab,
    pieces::{dot, status_tone, tag_colour},
    view::Home,
};
use crate::assets::icon;

/// An item that runs something on the library screen.
pub fn item(
    label: impl Into<SharedString>,
    home: &WeakEntity<Home>,
    act: impl Fn(&mut Home, &mut Window, &mut Context<Home>) + 'static,
) -> PopupMenuItem {
    let home = home.clone();
    PopupMenuItem::new(label).on_click(move |_, window, cx| {
        let _ = home.update(cx, |home, cx| act(home, window, cx));
    })
}

/// An item with a coloured dot before its name.
fn dotted(
    label: SharedString,
    colour: impl Fn(&App) -> Hsla + 'static,
    home: &WeakEntity<Home>,
    act: impl Fn(&mut Home, &mut Window, &mut Context<Home>) + 'static,
) -> PopupMenuItem {
    let (home, name) = (home.clone(), label.clone());
    PopupMenuItem::element(move |_, cx| {
        div().flex().items_center().gap_2().child(dot(colour(cx), 7.)).child(label.clone())
    })
    .accessibility_label(name)
    .on_click(move |_, window, cx| {
        let _ = home.update(cx, |home, cx| act(home, window, cx));
    })
}

/// The statuses, with the one every project has ticked.
pub fn statuses(mut menu: PopupMenu, ids: &[Id], home: &WeakEntity<Home>, cx: &App) -> PopupMenu {
    let now: Vec<Status> = home
        .upgrade()
        .map(|home| {
            let home = home.read(cx);
            ids.iter().filter_map(|id| Some(home.data.project(id)?.status)).collect()
        })
        .unwrap_or_default();
    for status in Status::ALL {
        let (status, ids) = (*status, ids.to_vec());
        menu = menu.item(
            dotted(
                status.label().into(),
                move |cx| status_tone(status).colour(cx),
                home,
                move |home, _, cx| home.set_status(ids.clone(), status, cx),
            )
            .checked(!now.is_empty() && now.iter().all(|s| *s == status)),
        );
    }
    menu
}

pub fn folders(mut menu: PopupMenu, ids: &[Id], home: &WeakEntity<Home>, cx: &App) -> PopupMenu {
    let Some(view) = home.upgrade() else { return menu };
    let data = view.read(cx).data.clone();
    let now = match ids {
        [id] => data.project(id).and_then(|p| p.folder.clone()),
        _ => None,
    };
    for branch in data.tree(&Default::default()) {
        let (ids, to) = (ids.to_vec(), branch.folder.id.clone());
        let label = format!("{}{}", "\u{2003}".repeat(branch.depth), branch.folder.name);
        menu = menu.item(
            item(label, home, move |home, _, cx| home.move_to(ids.clone(), Some(to.clone()), cx))
                .checked(now.as_ref() == Some(&branch.folder.id)),
        );
    }
    if !data.folders.is_empty() {
        let ids = ids.to_vec();
        menu = menu
            .separator()
            .item(item("No folder", home, move |home, _, cx| home.move_to(ids.clone(), None, cx)));
    }
    menu.item(item("New folder\u{2026}", home, |home, window, cx| home.ask_folder(None, window, cx)))
        .max_h(px(360.))
        .scrollable(true)
}

pub fn tags(mut menu: PopupMenu, ids: &[Id], home: &WeakEntity<Home>, cx: &App) -> PopupMenu {
    let Some(view) = home.upgrade() else { return menu };
    let data = view.read(cx).data.clone();
    for tag in &data.tags {
        let on = !ids.is_empty()
            && ids.iter().all(|id| data.project(id).is_some_and(|p| p.tags.contains(&tag.id)));
        let (ids, id, colour) = (ids.to_vec(), tag.id.clone(), tag.color.clone());
        menu = menu.item(
            dotted(
                tag.name.clone().into(),
                move |cx| tag_colour(&colour, cx),
                home,
                move |home, _, cx| home.set_tag(ids.clone(), id.clone(), !on, cx),
            )
            .checked(on),
        );
    }
    if !data.tags.is_empty() {
        menu = menu.separator();
    }
    let ids = ids.to_vec();
    menu.item(item("New tag\u{2026}", home, move |home, window, cx| home.ask_tag(ids.clone(), window, cx)))
        .max_h(px(360.))
        .scrollable(true)
}

/// Everything that can be done with these projects. The grid, table and board share it.
pub fn projects(
    mut menu: PopupMenu,
    ids: Vec<Id>,
    home: &WeakEntity<Home>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let Some(view) = home.upgrade() else { return menu };
    let data = view.read(cx).data.clone();
    let only = match ids.as_slice() {
        [id] => data.project(id).cloned(),
        _ => None,
    };
    if let Some(project) = &only {
        let (id, missing) = (project.id.clone(), project.missing);
        menu = menu.item(
            item(if missing { "Find the file\u{2026}" } else { "Open" }, home, {
                let id = id.clone();
                move |home, _, cx| home.open(&id, cx)
            })
            .icon(icon(if missing { Icon::Search } else { Icon::FolderOpen })),
        );
        menu = menu
            .item(
                item("Details", home, move |home, window, cx| {
                    home.show_details(id.clone(), Tab::About, window, cx);
                })
                .icon(icon(Icon::SidebarRight)),
            )
            .separator();
    }
    let pinned = ids.iter().all(|id| data.project(id).is_some_and(|p| p.pinned));
    let chosen = ids.clone();
    menu = menu.item(
        item(if pinned { "Unpin" } else { "Pin" }, home, move |home, _, cx| {
            home.toggle_pin(chosen.clone(), cx);
        })
        .icon(icon(if pinned { Icon::Unpin } else { Icon::Pin })),
    );
    type Fill = fn(PopupMenu, &[Id], &WeakEntity<Home>, &App) -> PopupMenu;
    for (glyph, label, fill) in [
        (Icon::Success, "Status", statuses as Fill),
        (Icon::Folder, "Move to", folders as Fill),
        (Icon::Tag, "Tags", tags as Fill),
    ] {
        let (ids, home) = (ids.clone(), home.clone());
        menu = menu.submenu_with_icon(Some(icon(glyph)), label, window, cx, move |menu, _, cx| {
            fill(menu, &ids, &home, cx)
        });
    }
    if let Some(project) = &only {
        let (one, two) = (project.id.clone(), project.id.clone());
        menu = menu
            .separator()
            .item(
                item("Rename\u{2026}", home, move |home, window, cx| home.ask_rename(&one, window, cx))
                    .icon(icon(Icon::Edit)),
            )
            .item(
                item("Duplicate", home, move |home, window, cx| home.duplicate(&two, window, cx))
                    .icon(icon(Icon::Duplicate)),
            );
        if project.has_draft {
            let id = project.id.clone();
            menu = menu.item(
                item("Throw away unsaved work\u{2026}", home, move |home, window, cx| {
                    home.confirm_discard(id.clone(), window, cx);
                })
                .icon(icon(Icon::Undo)),
            );
        }
        let path = project.path.clone();
        if !project.missing {
            menu = menu.item(
                PopupMenuItem::new("Show the file")
                    .icon(icon(Icon::External))
                    .on_click(move |_, _, cx| cx.reveal_path(&path)),
            );
        }
    }
    menu.separator().item(
        item("Move to the trash", home, move |home, _, cx| home.trash(ids.clone(), cx))
            .icon(icon(Icon::Trash))
            .danger(),
    )
}
