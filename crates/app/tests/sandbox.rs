//! A NexMap that may not read every folder, as in a Flatpak, and files from the others. Alone in its
//! file, because it goes for the whole program.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, fs, rc::Rc};

use gpui_kit::{
    AppContext as _, ClipboardItem, Entity, ExternalPaths, FileDropEvent, TestAppContext, VisualTestContext,
    component::{Root, WindowExt as _},
    px, size,
    test::TestWindowExt as _,
};
use nexmap_app::{sandbox, shell::Shell, store::Store};
use nexmap_library::{Library, Places};
use nexmap_model::{Document, LogoSide};

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..4 {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
    }
    cx.run_until_parked();
}

fn notices(cx: &mut VisualTestContext) -> usize {
    cx.update(|window, cx| window.notifications(cx).len())
}

#[gpui_kit::test]
fn a_file_that_may_not_be_read_says_so_and_offers_the_way(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let documents = folder.path().join("Documents");
    fs::create_dir(&documents).unwrap();
    // Nothing of this folder is to be seen from inside, so it is not even made.
    let elsewhere = folder.path().join("Pictures");
    sandbox::confine_to(vec![documents.clone()]);

    let places = Places { data: folder.path().join("data"), library: documents.join("NexMap") };
    let (mut library, _) = Library::open(places.clone()).unwrap();
    library.set_setting("profile", &serde_json::json!({ "look": "dark", "name": "Sam" })).unwrap();
    library.set_setting("updates", &serde_json::json!({ "ran": env!("CARGO_PKG_VERSION") })).unwrap();
    drop(library);
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::editor::init(cx);
        nexmap_app::home::init(cx);
        nexmap_app::transfer::init(cx);
        nexmap_app::shell::init(cx);
        cx.set_reduce_motion(true);
        Store::init(places, cx).unwrap();
    });
    let slot = Rc::new(RefCell::new(None));
    let inside = slot.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let shell = cx.new(|cx| Shell::start(window, cx));
        *inside.borrow_mut() = Some(shell.clone());
        Root::new(shell, window, cx)
    });
    cx.simulate_resize(size(px(1440.), px(1500.)));
    settle(cx);
    let shell: Entity<Shell> = slot.borrow().clone().unwrap();

    // A project.
    let mail = elsewhere.join("Branch.nexmap");
    cx.update(|w, cx| shell.update(cx, |s, cx| s.dropped(std::slice::from_ref(&mail), w, cx)));
    settle(cx);
    assert_eq!(notices(cx), 1);
    cx.update(|window, cx| window.click("reach-file", cx));
    settle(cx);
    assert!(cx.did_prompt_for_paths(), "the button opens the system's own window");

    // A logo.
    cx.update(|w, cx| shell.update(cx, |s, cx| s.create(Document::new("Office"), w, cx)));
    settle(cx);
    cx.dispatch_action(nexmap_app::keys::EditLogo);
    settle(cx);
    let view = shell.read_with(cx, |shell, _| shell.logo_view()).unwrap();
    // Copied in the file manager, which gives its name.
    let link = url::Url::from_file_path(elsewhere.join("logo.svg")).unwrap().to_string();
    cx.write_to_clipboard(ClipboardItem::new_string(link));
    cx.simulate_keystrokes("secondary-v");
    settle(cx);
    let said = view.read_with(cx, |v, _| v.said(LogoSide::Light).map(|s| s.to_string())).unwrap();
    assert_eq!(said, "NexMap may not read that folder. Use Choose a file.");
    // Dropped.
    let at = cx.debug_bounds("logo-light").unwrap().center();
    let paths = ExternalPaths([elsewhere.join("logo.svg")].into_iter().collect());
    cx.simulate_event(FileDropEvent::Entered { position: at, paths });
    cx.simulate_event(FileDropEvent::Submit { position: at });
    settle(cx);
    let said = view.read_with(cx, |v, _| v.said(LogoSide::Light).map(|s| s.to_string())).unwrap();
    assert_eq!(said, "NexMap may not read that folder. Use Choose a file.");
}
