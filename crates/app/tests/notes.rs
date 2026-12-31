//! Notes such as "Saved" keep out of the way of windows. Each window the app can open is
//! opened, at three sizes, with every kind of note.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, collections::BTreeSet, rc::Rc, time::Duration};

use gpui_kit::{
    AppContext as _, Bounds, Entity, Pixels, TestAppContext, VisualTestContext,
    component::{Root, WindowExt as _, button::Button, notification::Notification},
    px, size,
    test::TestWindowExt as _,
};
use nexmap_app::{
    editor, home, keys, notes,
    palette::commands::Command,
    rack, settings,
    shell::{self, Shell},
    store::Store,
};
use nexmap_library::{Library, NewProject, Places};
use nexmap_model::{DeviceType, Document, Location, LocationKind};
use nexmap_plan::templates;
use serde_json::json;

struct Bench {
    shell: Entity<Shell>,
    _folder: tempfile::TempDir,
}

/// The names of everything that opens over the rest of the window. "dialog-0" is a question.
const WINDOWS: [&str; 24] = [
    "by-site",
    "compose",
    "dialog",
    "dialog-0",
    "drawer",
    "export-window",
    "help",
    "history",
    "import-window",
    "logo",
    "onto-diagram",
    "outline",
    "palette",
    "parts-editor",
    "password-window",
    "rack-changes",
    "rack-dialog",
    "report",
    "review",
    "settings",
    "starts",
    "typing",
    "updates",
    "whats-new",
];

/// The lowest button of a window, where it has a row of them.
const LOWEST: [&str; 22] = [
    "by-site-go",
    "compose-add",
    "confirm-go",
    "dialog-submit",
    "drawer-open",
    "export-save",
    "import-cancel",
    "logo-done",
    "onto-add",
    "origin-ours",
    "outline-copy",
    "password-submit",
    "rack-changes-copy",
    "rack-dialog-cancel",
    "report-open",
    "review-accept",
    "review-cancel",
    "typing-add",
    "updates-install",
    "updates-later",
    "whats-new-done",
    "copy-own",
];

const SIZES: [(f32, f32); 3] = [(880., 600.), (1264., 832.), (1920., 1080.)];

fn open(cx: &mut TestAppContext) -> (Bench, &mut VisualTestContext) {
    let folder = tempfile::tempdir().unwrap();
    let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
    let (mut library, _) = Library::open(places.clone()).unwrap();
    library.set_setting("profile", &json!({ "look": "dark", "name": "Robin", "place": "office" })).unwrap();
    library.set_setting("updates", &json!({ "ran": env!("CARGO_PKG_VERSION") })).unwrap();
    library.create_project(Document::new("Harbour"), &NewProject::default()).unwrap();
    drop(library);
    cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::theme::init(gpui_kit::component::ThemeMode::Dark, cx);
        editor::init(cx);
        home::init(cx);
        rack::init(cx);
        shell::init(cx);
        nexmap_app::transfer::init(cx);
        cx.set_reduce_motion(true);
        Store::init(places, cx).unwrap()
    });
    let slot = Rc::new(RefCell::new(None));
    let inside = slot.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let shell = cx.new(|cx| Shell::start(window, cx));
        *inside.borrow_mut() = Some(shell.clone());
        Root::new(shell, window, cx)
    });
    cx.simulate_resize(size(px(1440.), px(900.)));
    let shell = slot.borrow().clone().unwrap();
    settle(cx);
    settle(cx);
    cx.update(|_, cx| settings::change(cx, |s| s.motion = settings::Motion::Off));
    settle(cx);
    (Bench { shell, _folder: folder }, cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..2 {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
    }
    cx.run_until_parked();
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

/// The window that is open, by its name.
fn window(cx: &mut VisualTestContext) -> Option<(&'static str, Bounds<Pixels>)> {
    WINDOWS.iter().find_map(|name| Some((*name, cx.debug_bounds(name)?)))
}

impl Bench {
    fn draw(&self, design: Document, cx: &mut VisualTestContext) -> Entity<editor::Session> {
        cx.update(|window, cx| self.shell.update(cx, |shell, cx| shell.create(design, window, cx)));
        settle(cx);
        settle(cx);
        let project = self.shell.read_with(cx, |shell, _| shell.project().cloned()).unwrap();
        project.read_with(cx, |project, _| project.session.clone())
    }
}

/// One that stays until it is read has a button to take it away, and not only a cross that shows up
/// under the mouse.
#[gpui_kit::test]
fn where_the_file_as_it_was_is_kept_can_be_closed(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx);
    bench.draw(Document::new("Harbour office"), cx);
    let project = bench.shell.read_with(cx, |shell, _| shell.project().cloned()).unwrap();
    project.update(cx, |_, cx| {
        cx.emit(nexmap_app::project::OriginalKept("Harbour office (before repair).nexmap".into()));
    });
    settle(cx);
    cx.executor().advance_clock(Duration::from_secs(60));
    settle(cx);
    let button = cx.debug_bounds("note-read").expect("it stays until it is read");
    cx.simulate_click(button.center(), Default::default());
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    assert!(cx.debug_bounds("note-read").is_none());
}

/// Holds all kinds of notes against the window that is open, at every size.
fn hold(bench: &Bench, cx: &mut VisualTestContext) -> &'static str {
    let long = "The folder of this project is out of reach, so what you changed is kept here. ".repeat(4);
    let (name, _) = window(cx).unwrap();
    for (wide, high) in SIZES {
        cx.simulate_resize(size(px(wide), px(high)));
        for kind in 0..5 {
            for also in [false, true] {
                let transfer = bench.shell.read_with(cx, |shell, _| shell.transfer().clone());
                transfer.update(cx, |t, cx| assert!(t.say_one(kind, cx)));
                cx.update(|window, cx| {
                    window.clear_notifications(cx);
                });
                cx.executor().advance_clock(Duration::from_millis(500));
                settle(cx);
                if also {
                    cx.update(|window, cx| {
                        for words in ["Saved.", &long] {
                            let note = Notification::warning(words.to_owned()).autohide(false);
                            notes::tell(
                                note.title("Out of reach")
                                    .action(|_, _, _| Button::new("reach-file").label("Open")),
                                window,
                                cx,
                            );
                        }
                    });
                }
                settle(cx);
                cx.executor().advance_clock(Duration::from_millis(500));
                settle(cx);
                let at = format!("{name} at {wide}x{high}, card {kind}, with a note of the app: {also}");
                let (_, over) = window(cx).unwrap_or_else(|| panic!("{at} has gone"));
                assert!(over.size.height > px(80.), "{at}: {over:?}");
                // A file that waits gives way to the window that exports.
                let hidden = kind == 1 && name == "export-window";
                let card = cx.debug_bounds("transfer-card");
                assert_eq!(card.is_none(), hidden, "{at}: a note is seen all the same");
                let mut below = high;
                if also {
                    let words = cx.debug_bounds("app-note").expect("the note of the app");
                    let (top, bottom) = (f32::from(words.top()) - 14., f32::from(words.bottom()) + 14.);
                    assert!(bottom <= below, "{at}: {words:?}");
                    below = top;
                }
                if let Some(card) = card {
                    assert!(f32::from(card.bottom()) <= below, "{at}: {card:?} on the note at {below}");
                    below = f32::from(card.top());
                }
                assert!(f32::from(over.bottom()) <= below, "{at}: {over:?} goes on under what is at {below}");
                let lowest: Vec<_> =
                    cx.update(|window, _| LOWEST.iter().filter_map(|id| window.try_find(*id)).collect());
                for button in lowest {
                    let bounds = button.bounds();
                    assert!(bounds.bottom() <= over.bottom(), "{at}: {bounds:?} is cut off by {over:?}");
                }
            }
        }
    }
    cx.update(|window, cx| window.clear_notifications(cx));
    cx.simulate_resize(size(px(1440.), px(900.)));
    settle(cx);
    name
}

#[gpui_kit::test]
fn no_note_covers_a_window_over_the_library(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx);
    let home = bench.shell.read_with(cx, |shell, _| shell.home()).unwrap();
    let mut seen = BTreeSet::new();
    for id in ["new-folder", "new-tag"] {
        cx.update(|window, cx| {
            if window.try_find(id).is_some() {
                window.click(id, cx);
            }
        });
        settle(cx);
        if window(cx).is_some() {
            seen.insert(hold(&bench, cx));
        }
        press(cx, "escape");
    }
    press(cx, "secondary-k");
    seen.insert(hold(&bench, cx));
    press(cx, "escape");
    cx.update(|window, cx| home.update(cx, |home, cx| home.show(home::Page::Projects, window, cx)));
    settle(cx);
    press(cx, "right space");
    seen.insert(hold(&bench, cx));
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), ["dialog", "drawer", "palette"]);
}

#[gpui_kit::test]
fn no_note_covers_a_window_that_a_command_opens(cx: &mut TestAppContext) {
    /// These leave the window, or ask the system for a file or a website.
    const ELSEWHERE: [&str; 6] = [
        "Quit",
        "Open a file",
        "Save settings to a file",
        "Read settings from a file",
        "Read the guide",
        "Compare with a file",
    ];
    let (bench, cx) = open(cx);
    let office = || templates::build("small-office").unwrap();
    let mut session = bench.draw(office(), cx);
    let mut seen = BTreeSet::new();
    for side in 0..3 {
        for command in Command::all().filter(|c| !ELSEWHERE.contains(&c.title)) {
            cx.dispatch_action(keys::OpenDiagram);
            match side {
                1 => cx.dispatch_action(keys::OpenRacks),
                2 => cx.dispatch_action(keys::OpenServices),
                _ => {}
            }
            session.update(cx, |s, cx| {
                let some = s.document().devices.ids().take(3).cloned().collect();
                s.select(some, false, cx);
            });
            settle(cx);
            cx.update(|window, cx| window.dispatch_action((command.action)(), cx));
            settle(cx);
            cx.executor().advance_clock(Duration::from_secs(1));
            settle(cx);
            match window(cx) {
                // Once is enough of each, but a window may show several things.
                Some((name, _)) if seen.insert((name, command.title)) => {
                    hold(&bench, cx);
                }
                Some(_) => {}
                None => assert!(!cx.update(|_, cx| notes::has_window(cx)), "{} opens one", command.title),
            }
            press(cx, "escape");
            press(cx, "escape");
            let gone = bench
                .shell
                .read_with(cx, |shell, cx| shell.project().is_none_or(|p| p.read(cx).session != session));
            if gone {
                session = bench.draw(office(), cx);
            }
        }
    }
    let names: BTreeSet<_> = seen.iter().map(|(name, _)| *name).collect();
    for name in [
        "compose",
        "export-window",
        "help",
        "history",
        "import-window",
        "logo",
        "onto-diagram",
        "outline",
        "password-window",
        "rack-dialog",
        "report",
        "review",
        "settings",
        "starts",
        "typing",
        "updates",
    ] {
        assert!(names.contains(name), "{name} was not among {names:?}");
    }
}

/// Those that take more than a command on a small office.
#[gpui_kit::test]
fn no_note_covers_the_other_windows(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx);
    let mut design = templates::build("small-office").unwrap();
    for (n, name) in ["Quay", "Mill"].into_iter().enumerate() {
        let site = Location::new(name, LocationKind::Site);
        for id in design.devices.ids().skip(n * 3).take(3).cloned().collect::<Vec<_>>() {
            design.devices.update(id.as_str(), |d| d.location_id = Some(site.id.clone()));
        }
        design.locations.insert(site);
    }
    let session = bench.draw(design, cx);
    cx.dispatch_action(editor::TidyBySite);
    settle(cx);
    assert_eq!(hold(&bench, cx), "by-site");
    press(cx, "escape");
    session.update(cx, |s, cx| {
        let switch = s.document().devices.iter().find(|d| d.device_type == DeviceType::Switch).unwrap();
        let switch = switch.id.clone();
        s.select([switch].into(), false, cx);
    });
    settle(cx);
    cx.dispatch_action(editor::EditPorts);
    settle(cx);
    assert_eq!(hold(&bench, cx), "parts-editor");
    press(cx, "escape");

    let room = nexmap_rack::rooms::room("server-room").unwrap().document(Default::default());
    let session = bench.draw(room, cx);
    session.update(cx, |s, cx| {
        let id = s.document().devices.at(0).unwrap().id.clone();
        s.edit("Set model", cx, |d| {
            d.devices.update(id.as_str(), |d| d.model = Some("N900".into()));
        });
    });
    press(cx, "secondary-s");
    settle(cx);
    cx.dispatch_action(keys::ShowHistory);
    settle(cx);
    cx.update(|window, cx| window.click("history-compare", cx));
    settle(cx);
    assert_eq!(hold(&bench, cx), "rack-changes");
    press(cx, "escape");

    // A question of the kit, about a design that is in no file.
    let (shell, loose) = (bench.shell.clone(), Document::new("Loose"));
    cx.update(|window, cx| shell.update(cx, |shell, cx| shell.show(loose, window, cx)));
    settle(cx);
    let diagram = shell.read_with(cx, |shell, _| shell.diagram()).unwrap();
    let session = diagram.read_with(cx, |diagram, _| diagram.session().clone());
    session.update(cx, |s, cx| s.edit("Describe", cx, |d| d.project.description = "Only here".into()));
    settle(cx);
    cx.update(|window, cx| shell.update(cx, |shell, cx| shell.go_home(window, cx)));
    settle(cx);
    assert_eq!(hold(&bench, cx), "dialog-0");
}

/// What dims the rest of the window is a window, and leaves room for the notes.
#[test]
fn every_window_stands_on_the_same_ground() {
    let mut files = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))];
    let mut windows = 0;
    while let Some(path) = files.pop() {
        if path.is_dir() {
            files.extend(std::fs::read_dir(&path).unwrap().map(|entry| entry.unwrap().path()));
        } else if !path.ends_with("motion.rs") && path.extension().is_some_and(|e| e == "rs") {
            let words = std::fs::read_to_string(&path).unwrap();
            let (dims, grounds) =
                (words.matches("(dims(\"").count(), words.matches("notes::window_ground(cx)").count());
            assert_eq!(dims, grounds, "{}", path.display());
            windows += dims;
        }
    }
    assert!(windows >= 7);
}
