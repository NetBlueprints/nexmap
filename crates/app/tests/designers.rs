//! The two designers: starting something for either, opening each project on the side it
//! is about, and leaving the other side out of it. With real key and pointer events, over
//! a library on disk.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui_kit::{
    AppContext as _, Bounds, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext, component::Root,
    px, size, test::TestWindowExt as _,
};
use nexmap_app::{
    editor::{self, Session},
    home,
    palette::commands::Command,
    present::Step,
    rack::{self, RackDesigner},
    shell::{self, Shell, Side, Then},
    store::Store,
    transfer::{self, Kind as ExportKind},
};
use nexmap_library::{Library, NewProject, NewTask, Places};
use nexmap_model::{Device, DeviceType, Document, Id};
use nexmap_plan::templates;
use nexmap_rack::rooms;
use serde_json::{Value, json};

struct Bench {
    shell: Entity<Shell>,
    store: Entity<Store>,
    folder: tempfile::TempDir,
}

/// Opens the app over a library that `fill` prepares. Without a profile it is a first start.
fn open_as(
    cx: &mut TestAppContext,
    profile: bool,
    fill: impl FnOnce(&mut Library),
) -> (Bench, &mut VisualTestContext) {
    let folder = tempfile::tempdir().unwrap();
    let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
    let (mut library, _) = Library::open(places.clone()).unwrap();
    if profile {
        library
            .set_setting("profile", &json!({ "look": "dark", "name": "Robin", "place": "office" }))
            .unwrap();
        // This version has run before, so nothing is new.
        library.set_setting("updates", &json!({ "ran": env!("CARGO_PKG_VERSION") })).unwrap();
    }
    fill(&mut library);
    drop(library);
    let store = cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::theme::init(gpui_kit::component::ThemeMode::Dark, cx);
        cx.set_reduce_motion(true);
        editor::init(cx);
        home::init(cx);
        rack::init(cx);
        shell::init(cx);
        transfer::init(cx);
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
    (Bench { shell, store, folder }, cx)
}

fn open(cx: &mut TestAppContext, fill: impl FnOnce(&mut Library)) -> (Bench, &mut VisualTestContext) {
    open_as(cx, true, fill)
}

fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

/// Presses and lets go, which is what a card that has the keyboard waits for.
fn enter(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("enter");
    cx.simulate_event(gpui_kit::KeyUpEvent { keystroke: gpui_kit::Keystroke::parse("enter").unwrap() });
    settle(cx);
}

fn type_in(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    cx.executor().advance_clock(Duration::from_millis(200));
    settle(cx);
}

fn bounds(cx: &mut VisualTestContext, name: &str) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(Box::leak(name.to_owned().into_boxed_str()))
}

fn shown(cx: &mut VisualTestContext, name: &str) -> bool {
    bounds(cx, name).is_some()
}

fn click(cx: &mut VisualTestContext, name: &str) {
    let at = bounds(cx, name).unwrap_or_else(|| panic!("{name} is not on screen")).center();
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

fn button(cx: &mut VisualTestContext, id: &'static str) {
    cx.update(|window, cx| window.click(id, cx));
    settle(cx);
}

impl Bench {
    fn showing(&self, cx: &mut VisualTestContext) -> Option<Side> {
        settle(cx);
        self.shell.read_with(cx, |shell, _| shell.showing())
    }

    fn alone(&self, cx: &mut VisualTestContext) -> Option<Side> {
        self.shell.read_with(cx, |shell, cx| shell.alone(cx))
    }

    fn session(&self, cx: &mut VisualTestContext) -> Entity<Session> {
        settle(cx);
        let project = self.shell.read_with(cx, |shell, _| shell.project().cloned()).expect("an open project");
        project.read_with(cx, |project, _| project.session.clone())
    }

    fn document(&self, cx: &mut VisualTestContext) -> Document {
        self.session(cx).read_with(cx, |session, _| session.document().clone())
    }

    fn racks(&self, cx: &mut VisualTestContext) -> Entity<RackDesigner> {
        self.shell.read_with(cx, |shell, _| shell.racks()).expect("the rack designer")
    }

    fn go(&self, id: &Id, then: Then, cx: &mut VisualTestContext) {
        cx.update(|window, cx| self.shell.update(cx, |s, cx| s.open_project(id.clone(), then, window, cx)));
        settle(cx);
        settle(cx);
    }

    fn home(&self, cx: &mut VisualTestContext) {
        cx.update(|window, cx| self.shell.update(cx, |s, cx| s.go_home(window, cx)));
        settle(cx);
        settle(cx);
    }

    fn stored(&self, key: &'static str, cx: &mut VisualTestContext) -> Option<Value> {
        settle(cx);
        self.store.read_with(cx, |store, _| store.now(|library| library.setting(key))).unwrap()
    }

    fn listed(&self, id: &Id, cx: &mut VisualTestContext) -> nexmap_library::Project {
        settle(cx);
        self.store.read_with(cx, |store, _| store.now(|library| library.project(id))).unwrap()
    }
}

fn server_room() -> Document {
    rooms::room("server-room").unwrap().document(Default::default())
}

fn office() -> Document {
    templates::build("small-office").unwrap()
}

fn add(library: &mut Library, document: Document) -> Id {
    library.create_project(document, &NewProject::default()).unwrap().project.id().clone()
}

// ---------- starting ----------

#[gpui_kit::test]
fn new_project_asks_what_to_make_and_then_where_to_begin(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    button(cx, "new-project");
    for choice in ["make-network", "make-racks", "make-both"] {
        assert!(shown(cx, choice), "{choice}");
    }
    click(cx, "make-racks");
    assert!(!shown(cx, "make-racks") && shown(cx, "start-server-room") && shown(cx, "start-std-42u"));
    // A second thought costs one press.
    click(cx, "starts-back");
    click(cx, "make-network");
    assert!(shown(cx, "start-blank") && shown(cx, "start-small-office"));
    click(cx, "starts-back");
    click(cx, "make-racks");
    click(cx, "start-server-room");
    assert_eq!(bench.showing(cx), Some(Side::Racks));
    let made = bench.document(cx);
    assert_eq!((made.racks.len(), made.project.name.as_str()), (1, "Server room rack"));
    assert!(!made.is_drawn() && made.links.is_empty());
}

#[gpui_kit::test]
fn whoever_has_lifelines_off_is_not_offered_it_for_something_new(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |l| l.set_setting("start", &json!({ "making": "services" })).unwrap());
    let switch = |on: bool, cx: &mut VisualTestContext| {
        cx.update(|_, cx| nexmap_app::settings::change(cx, |s| s.services = on));
        settle(cx);
    };
    switch(false, cx);
    press(cx, "secondary-n");
    assert!(!shown(cx, "make-services") && shown(cx, "make-both") && shown(cx, "start-guided"));
    // The arrow keys go down to the last one that is there. What was made last is gone, so they
    // begin at the first.
    for _ in 0..4 {
        press(cx, "down");
    }
    enter(cx);
    assert_eq!(bench.showing(cx), Some(Side::Diagram));
    // Neither the palette nor the menu has a word of it, unless the design has services.
    let found = |cx: &mut VisualTestContext| {
        ["new project of what runs", "go to what runs here"].map(|title| {
            press(cx, "secondary-k");
            type_in(cx, title);
            let found = shown(cx, "choice-0");
            press(cx, "escape");
            found
        })
    };
    assert_eq!(found(cx), [false, false]);
    bench.session(cx).update(cx, |s, cx| {
        s.edit("Add", cx, |d| drop(d.services.insert(nexmap_model::Service::new("Films"))));
    });
    settle(cx);
    assert_eq!(found(cx), [false, true], "what is there can be gone to, and nothing new is begun");
    switch(true, cx);
    press(cx, "secondary-n");
    assert!(shown(cx, "make-services"));
}

/// The same switch for the floors. It hides that side and touches nothing.
#[gpui_kit::test]
fn whoever_has_the_floors_off_sees_them_only_where_there_are_some(cx: &mut TestAppContext) {
    let mut kept = None;
    let (bench, cx) = open(cx, |l| {
        l.set_setting("settings", &json!({ "floors": false })).unwrap();
        kept = Some(add(l, office()));
    });
    bench.go(&kept.unwrap(), Then::Show, cx);
    assert!(!shown(cx, "side-floors") && !shown(cx, "add-floors"));
    press(cx, "secondary-shift-w");
    assert_eq!(bench.showing(cx), Some(Side::Diagram));
    assert!(!listed_for("go to the floors", cx));
    // Nor do the shortcuts have a word of it, in the settings or in their own window.
    let offered = |name: &str, cx: &mut VisualTestContext| {
        cx.update(|_, cx| Command::offered(cx).any(|c| c.name() == name))
    };
    for name in ["app::OpenFloors", "app::ShowOnFloor", "app::NewFloors"] {
        assert!(!offered(name, cx), "{name}");
    }
    assert!(offered("app::OpenServices", cx));
    bench.session(cx).update(cx, |s, cx| {
        s.edit("Add", cx, |d| drop(d.floor_plans.insert(nexmap_model::FloorPlan::new(None, 100., 100.))));
    });
    settle(cx);
    assert!(listed_for("go to the floors", cx));
    assert!(offered("app::OpenFloors", cx) && !offered("app::NewFloors", cx));
    press(cx, "secondary-shift-w");
    assert_eq!(bench.showing(cx), Some(Side::Floors));
    let floors = bench.session(cx).read_with(cx, |s, _| s.document().floor_plans.len());
    assert_eq!(floors, 1);
}

/// What stands in the list for these words.
fn listed_for(words: &str, cx: &mut VisualTestContext) -> bool {
    press(cx, "secondary-k");
    type_in(cx, words);
    let found = shown(cx, "choice-0");
    press(cx, "escape");
    press(cx, "escape");
    found
}

fn lifelines_off(library: &mut Library) {
    library.set_setting("settings", &json!({ "services": false })).unwrap();
}

#[gpui_kit::test]
fn on_the_home_screen_nothing_new_of_lifelines_is_offered_while_it_is_off(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |l| {
        lifelines_off(l);
        add(l, office());
    });
    bench.home(cx);
    assert_eq!(bench.showing(cx), None);
    for words in ["lifelines", "new project of what runs", "create services docker", "containers lifelines"] {
        assert!(!listed_for(words, cx), "{words}");
    }
    assert!(listed_for("new network diagram", cx));
    cx.update(|_, cx| nexmap_app::settings::change(cx, |s| s.services = true));
    assert!(listed_for("lifelines", cx));
}

/// Each command there is, in the library, in a diagram and in racks. Whatever it does, it leads
/// neither to that side nor to what a project of it begins with.
#[gpui_kit::test]
fn with_lifelines_off_no_command_leads_there(cx: &mut TestAppContext) {
    /// These leave the window, or ask the system for a file or a website.
    const ELSEWHERE: [&str; 7] = [
        "Quit",
        "Open a file",
        "Save settings to a file",
        "Read settings from a file",
        "Read the guide",
        "Compare with a file",
        "Full screen",
    ];
    let mut kept = None;
    let (bench, cx) = open(cx, |l| {
        lifelines_off(l);
        kept = Some(add(l, office()));
    });
    let kept = kept.unwrap();
    let mut tried = 0;
    for place in [None, Some(Side::Diagram), Some(Side::Racks)] {
        for command in Command::all().filter(|c| !ELSEWHERE.contains(&c.title)) {
            match place {
                None => bench.home(cx),
                Some(side) => {
                    bench.go(&kept, Then::Show, cx);
                    cx.update(|window, cx| bench.shell.update(cx, |s, cx| s.turn_to(side, window, cx)));
                    settle(cx);
                }
            }
            if !bench.shell.read_with(cx, |shell, _| shell.is_open()) && place.is_some() {
                panic!("the project is not open for {}", command.title);
            }
            cx.update(|window, cx| window.dispatch_action((command.action)(), cx));
            settle(cx);
            let what = format!("{} at {place:?}", command.title);
            assert_ne!(bench.showing(cx), Some(Side::Services), "{what}");
            for id in ["make-services", "start-runs-home", "side-services", "add-services"] {
                assert!(!shown(cx, id), "{what}: {id}");
            }
            assert!(!cx.update(|_, cx| nexmap_app::settings::get(cx).services), "{what}");
            tried += 1;
            for _ in 0..3 {
                press(cx, "escape");
            }
        }
    }
    assert!(tried > 300, "{tried}");
}

/// The first project can be a floor plan. The system's own window asks for the file.
#[gpui_kit::test]
fn the_first_start_offers_a_floor_plan(cx: &mut TestAppContext) {
    let (bench, cx) = open_as(cx, false, |_| {});
    click(cx, "intro-option-4");
    // Motion is reduced here, which is the one thing that is asked as well.
    button(cx, "intro-next");
    assert!(cx.did_prompt_for_paths(), "for the plan");
    cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
    assert_eq!(bench.showing(cx), Some(Side::Floors), "it can begin with an empty floor too");
    assert!(bench.document(cx).devices.is_empty());
    assert_eq!(bench.stored("start", cx), Some(json!({ "making": "floors" })));
}

/// The welcome comes again to somebody whose profile is gone. What they had set stands.
#[gpui_kit::test]
fn the_welcome_leaves_the_settings_there_are(cx: &mut TestAppContext) {
    let (bench, cx) = open_as(cx, false, |l| {
        l.set_setting("settings", &json!({ "services": false, "minimap": false })).unwrap();
    });
    assert!(shown(cx, "intro-option-3") && !shown(cx, "intro-option-4"), "Lifelines is not offered");
    press(cx, "escape");
    // Whoever skips it finds the library, and no project in it that they did not make.
    assert!(bench.shell.read_with(cx, |shell, _| shell.is_home()));
    assert!(
        bench.stored("start", cx).is_none()
            && std::fs::read_dir(bench.folder.path().join("designs")).map_or(0, Iterator::count) == 0
    );
    let now = cx.update(|_, cx| nexmap_app::settings::get(cx));
    assert!(!now.services && !now.minimap);
    let stored = bench.stored("settings", cx).unwrap();
    assert_eq!((&stored["services"], &stored["minimap"]), (&json!(false), &json!(false)));
    assert!(!listed_for("lifelines", cx));
}

#[gpui_kit::test]
fn everything_can_be_started_from_the_keyboard_and_the_last_choice_comes_first(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    press(cx, "secondary-n");
    // To the racks, to the row below and back, and in.
    press(cx, "right");
    press(cx, "down");
    press(cx, "up");
    enter(cx);
    assert!(shown(cx, "start-empty-room"));
    press(cx, "backspace");
    assert!(shown(cx, "make-racks"), "back to the question");
    enter(cx);
    // The first is an empty floor cabinet, and the end of the row is a room of them.
    enter(cx);
    assert_eq!(bench.showing(cx), Some(Side::Racks));
    let made = bench.document(cx);
    assert_eq!((made.racks.len(), made.devices.len()), (1, 0));
    assert_eq!(bench.stored("start", cx), Some(json!({ "making": "racks" })));

    // Asked again, not skipped, with the last answer under the keyboard.
    press(cx, "secondary-n");
    assert!(shown(cx, "make-network"));
    enter(cx);
    assert!(shown(cx, "start-empty-room"));
    press(cx, "escape");
    assert!(!shown(cx, "starts"));
    assert_eq!(bench.showing(cx), Some(Side::Racks), "the design behind it is still there");
}

#[gpui_kit::test]
fn the_last_choice_is_known_the_next_time_the_app_starts(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, |l| l.set_setting("start", &json!({ "making": "both" })).unwrap());
    press(cx, "secondary-n");
    enter(cx);
    assert!(shown(cx, "start-blank") && !shown(cx, "start-std-42u"));
}

#[gpui_kit::test]
fn the_palette_and_the_menu_have_a_command_for_each(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    press(cx, "secondary-k");
    type_in(cx, "new rack design");
    enter(cx);
    assert!(shown(cx, "start-server-room") && !shown(cx, "make-racks"));
    click(cx, "start-empty-room");
    assert_eq!(bench.showing(cx), Some(Side::Racks));
    assert_eq!(bench.document(cx).racks.len(), rooms::EMPTY_ROOM);
    // Over an open design as well.
    press(cx, "secondary-k");
    type_in(cx, "new network diagram");
    enter(cx);
    click(cx, "start-small-office");
    assert_eq!(bench.showing(cx), Some(Side::Diagram));
    assert!(bench.document(cx).is_drawn());

    for name in ["app::NewDiagram", "app::NewRackDesign"] {
        let command = Command::named(name).unwrap();
        for scope in [nexmap_app::palette::commands::Scope::Home, nexmap_app::palette::commands::Scope::Racks]
        {
            let menus = nexmap_app::menus::menus(scope, true, nexmap_app::menus::Offered::ALL);
            let file = menus.iter().find(|m| m.name == "File").unwrap();
            let action = (command.action)();
            let listed = file.items.iter().any(|item| {
                matches!(item, gpui_kit::MenuItem::Action { action: a, .. } if a.partial_eq(action.as_ref()))
            });
            assert!(listed, "{name} is not in the File menu");
        }
    }
}

#[gpui_kit::test]
fn an_empty_library_offers_both_designers(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    assert!(shown(cx, "start-network"));
    click(cx, "start-racks");
    assert!(shown(cx, "start-home-lab") && !shown(cx, "make-racks"));
    click(cx, "start-home-lab");
    assert_eq!(bench.showing(cx), Some(Side::Racks));
}

#[gpui_kit::test]
fn the_first_start_asks_too(cx: &mut TestAppContext) {
    let (bench, cx) = open_as(cx, false, |_| {});
    // Motion is reduced, so the questions are there at once: what, where, and how much may
    // move. A press on an answer goes on.
    click(cx, "intro-option-1");
    button(cx, "intro-next");
    button(cx, "intro-next");
    assert_eq!(bench.showing(cx), Some(Side::Racks));
    let made = bench.document(cx);
    assert!(!made.racks.is_empty() && !made.is_drawn());
    assert_eq!(bench.stored("start", cx), Some(json!({ "making": "racks" })));
}

#[gpui_kit::test]
fn both_together_is_one_project_with_two_sides(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    press(cx, "secondary-n");
    click(cx, "make-both");
    click(cx, "start-office-wall");
    assert_eq!((bench.showing(cx), bench.alone(cx)), (Some(Side::Diagram), None));
    let made = bench.document(cx);
    assert!(made.is_drawn() && !made.links.is_empty() && made.racks.len() == 1);
    assert!(shown(cx, "side-racks") && !shown(cx, "add-side"));
    // A blank one of both knows of both sides as well.
    press(cx, "secondary-n");
    click(cx, "make-both");
    click(cx, "start-blank");
    assert_eq!((bench.showing(cx), bench.alone(cx)), (Some(Side::Diagram), None));
}

/// What is behind a window stays as it was, whatever key is pressed.
#[gpui_kit::test]
fn no_key_turns_to_another_side_behind_a_window(cx: &mut TestAppContext) {
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| {
        let mut both = office();
        let racks = server_room();
        both.racks = racks.racks;
        id = add(l, both);
    });
    bench.go(&id, Then::Show, cx);
    let all = ["secondary-shift-d", "secondary-shift-r", "secondary-shift-m", "secondary-shift-h"];
    for (key, side) in [("secondary-shift-d", Side::Diagram), ("secondary-shift-r", Side::Racks)] {
        press(cx, key);
        assert_eq!(bench.showing(cx), Some(side));
        // The settings, an export and a list of what is new are in front of it.
        for open in ["secondary-,", "secondary-e", "f1"] {
            press(cx, open);
            for key in all {
                press(cx, key);
                assert_eq!(bench.showing(cx), Some(side), "{key} behind {open}");
            }
            press(cx, "escape");
        }
    }
    // A window of the racks themselves.
    press(cx, "secondary-shift-r");
    let racks = bench.racks(cx);
    bench.session(cx).update(cx, |s, cx| s.edit("Name", cx, |d| d.project.name = "Another".into()));
    let before = bench.document(cx);
    cx.update(|window, cx| racks.update(cx, |racks, cx| racks.open_templates(window, cx)));
    settle(cx);
    assert!(shown(cx, "rack-dialog"));
    for key in all.into_iter().chain(["secondary-z", "secondary-0", "secondary-f"]) {
        press(cx, key);
        assert_eq!(bench.showing(cx), Some(Side::Racks), "{key} behind a window of the racks");
    }
    assert_eq!(bench.document(cx), before);
    press(cx, "escape");
    assert!(!shown(cx, "rack-dialog"));
    press(cx, "secondary-z");
    assert_ne!(bench.document(cx), before);
    press(cx, "secondary-shift-d");
    assert_eq!(bench.showing(cx), Some(Side::Diagram));
}

// ---------- opening ----------

#[gpui_kit::test]
fn a_project_opens_on_the_side_that_has_something_or_was_used_last(cx: &mut TestAppContext) {
    let (mut racks, mut network, mut both) = (Id::default(), Id::default(), Id::default());
    let (bench, cx) = open(cx, |l| {
        racks = add(l, server_room());
        network = add(l, office());
        let ready = rooms::Ready::Room(rooms::room("office-wall").unwrap());
        both = add(l, ready.on_both_sides(Default::default()).unwrap());
    });
    let opens_on = |id: &Id, cx: &mut VisualTestContext| {
        bench.go(id, Then::Show, cx);
        bench.showing(cx)
    };
    assert_eq!(opens_on(&racks, cx), Some(Side::Racks));
    assert_eq!(opens_on(&network, cx), Some(Side::Diagram));
    assert_eq!(opens_on(&both, cx), Some(Side::Diagram));
    click(cx, "side-racks");
    assert_eq!(bench.showing(cx), Some(Side::Racks));
    bench.home(cx);
    assert_eq!(opens_on(&both, cx), Some(Side::Racks), "where it was left");
    // Only a look at the empty side does not make it what the design is about.
    bench.go(&racks, Then::Show, cx);
    press(cx, "secondary-shift-d");
    assert_eq!(bench.showing(cx), Some(Side::Diagram));
    bench.home(cx);
    assert_eq!(opens_on(&racks, cx), Some(Side::Racks));
}

#[gpui_kit::test]
fn what_a_search_finds_opens_on_the_side_it_is_on(cx: &mut TestAppContext) {
    let ready = rooms::Ready::Room(rooms::room("office-wall").unwrap());
    let design = ready.on_both_sides(Default::default()).unwrap();
    let rack = design.racks.ids().next().cloned().unwrap();
    let panel = design.devices.iter().find(|d| d.name == "patch-01").unwrap().id.clone();
    let switch = design.devices.iter().find(|d| d.name == "access-01").unwrap().id.clone();
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| id = add(l, design));
    for (object, side) in [(&rack, Side::Racks), (&switch, Side::Diagram), (&panel, Side::Racks)] {
        bench.home(cx);
        bench.go(&id, Then::Select(object.clone()), cx);
        assert_eq!(bench.showing(cx), Some(side));
    }
    assert!(bench.session(cx).read_with(cx, |s, _| s.selection().contains(&panel)));
}

#[gpui_kit::test]
fn a_drawn_device_is_not_deleted_from_the_racks_without_a_word(cx: &mut TestAppContext) {
    let mut design = office();
    design.racks.insert(nexmap_model::Rack::new("Rack 1", 24));
    let links =
        |d: &Document, id: &Id| d.links.iter().filter(|l| l.source_id == *id || l.target_id == *id).count();
    let one = nexmap_rack::placement::unplaced(&design).into_iter().find(|d| links(&design, &d.id) > 1);
    let (device, name) = one.map(|d| (d.id.clone(), d.name.clone())).unwrap();
    let many = links(&design, &device);
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| id = add(l, design));
    bench.go(&id, Then::Show, cx);
    bench.shell.update_in(cx, |shell, window, cx| shell.turn_to(Side::Racks, window, cx));
    settle(cx);
    let now = |bench: &Bench, cx: &mut VisualTestContext| {
        bench.session(cx).read_with(cx, |s, _| s.document().clone())
    };
    let before = now(&bench, cx);
    let bin = format!("rack-waiting-delete-{device}");
    click(cx, &bin);
    assert_eq!(now(&bench, cx), before, "it asks first");
    click(cx, "confirm-cancel");
    assert_eq!(now(&bench, cx), before);
    click(cx, &bin);
    click(cx, "confirm-go");
    let after = now(&bench, cx);
    assert!(!after.devices.contains(device.as_str()));
    assert_eq!(after.links.len(), before.links.len() - many);
    let said = bench.racks(cx).read_with(cx, |r, _| r.notice_words()).unwrap();
    assert_eq!(said, format!("Deleted {name} and its {many} links."));
    bench.session(cx).update(cx, |session, cx| session.undo(cx));
    settle(cx);
    assert_eq!(now(&bench, cx).links, before.links);
}

#[gpui_kit::test]
fn gear_from_the_racks_is_in_sight_on_a_diagram_that_was_never_shown(cx: &mut TestAppContext) {
    let mut design = server_room();
    let layer = design.layers.at(0).unwrap().id.clone();
    design.devices.insert(Device::new(DeviceType::Isp, 0., 0., layer));
    let rack = design.racks.at(0).unwrap().id.clone();
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| id = add(l, design));
    bench.go(&id, Then::Select(rack), cx);
    assert_eq!(bench.showing(cx), Some(Side::Racks));
    let parked = |d: &Document| -> Vec<Id> {
        let devices = d.devices.iter().filter(|d| nexmap_engine::topology::is_parked(d));
        devices.map(|d| d.id.clone()).collect()
    };
    let before = parked(&bench.document(cx));
    bench.shell.update_in(cx, |shell, window, cx| shell.add_rack_gear(window, cx));
    settle(cx);
    button(cx, "onto-add");
    settle(cx);
    assert_eq!(bench.showing(cx), Some(Side::Diagram));
    let after = parked(&bench.document(cx));
    let came: Vec<Id> = before.into_iter().filter(|id| !after.contains(id)).collect();
    assert!(came.len() > 2);
    let diagram = bench.shell.read_with(cx, |shell, _| shell.diagram()).unwrap();
    let document = bench.document(cx);
    diagram.read_with(cx, |diagram, cx| {
        let canvas = diagram.canvas().read(cx);
        let (width, height) = canvas.window_size();
        let shown = canvas.viewport().visible(width, height);
        assert!(canvas.scale() > 0.2, "{}", canvas.scale());
        for device in came.iter().filter_map(|id| document.devices.get(id.as_str())) {
            let at = nexmap_model::Point { x: device.x, y: device.y };
            assert!(shown.contains(at), "{} at {at:?} is not in {shown:?}", device.name);
        }
    });
}

#[gpui_kit::test]
fn a_new_project_does_not_claim_to_be_saved(cx: &mut TestAppContext) {
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| id = add(l, Document::new("New")));
    bench.go(&id, Then::Show, cx);
    let said = |cx: &mut VisualTestContext| {
        let diagram = bench.shell.read_with(cx, |shell, _| shell.diagram()).unwrap();
        diagram.read_with(cx, |diagram, cx| diagram.save_state(cx).1.to_string())
    };
    assert_eq!(said(cx), "Nothing to save yet");
    let device = Device::new(DeviceType::Switch, 0., 0., "l".into());
    let session = bench.session(cx);
    session.update(cx, |s, cx| s.edit("Add device", cx, |doc| drop(doc.devices.insert(device))));
    settle(cx);
    assert_eq!(said(cx), "Not saved yet");
}

#[gpui_kit::test]
fn undoing_gear_put_on_the_diagram_takes_its_note_along(cx: &mut TestAppContext) {
    let mut design = server_room();
    let layer = design.layers.at(0).unwrap().id.clone();
    design.devices.insert(Device::new(DeviceType::Isp, 0., 0., layer));
    let gear = nexmap_rack::onto_diagram::plan(&design).places[0].0.clone();
    let rack = design.racks.at(0).unwrap().id.clone();
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| id = add(l, design));
    bench.go(&id, Then::Select(rack), cx);
    bench.session(cx).update(cx, |session, cx| session.select([gear].into(), false, cx));
    settle(cx);
    // Tall enough to show all of the details, down to the button.
    cx.simulate_resize(size(px(1440.), px(3000.)));
    settle(cx);
    let said = |cx: &mut VisualTestContext| bench.racks(cx).read_with(cx, |r, _| r.notice_words());
    button(cx, "rack-put-diagram");
    assert!(said(cx).is_some());
    bench.session(cx).update(cx, |session, cx| session.undo(cx));
    settle(cx);
    assert_eq!(said(cx).as_deref(), Some("Taken back: Put on the diagram."));
}

// ---------- standing alone ----------

#[gpui_kit::test]
fn a_rack_design_says_nothing_of_a_diagram_until_it_is_asked_for(cx: &mut TestAppContext) {
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| id = add(l, server_room()));
    bench.go(&id, Then::Show, cx);
    assert_eq!(bench.alone(cx), Some(Side::Racks));
    assert!(shown(cx, "designer-name") && !shown(cx, "side-diagram") && !shown(cx, "rack-offer"));
    assert!(bench.racks(cx).read_with(cx, |r, _| r.is_alone()));
    // Nothing for the diagram among the commands either.
    press(cx, "secondary-k");
    type_in(cx, "patch from the diagram");
    enter(cx);
    press(cx, "escape");
    assert!(!shown(cx, "rack-dialog"));

    click(cx, "add-side");
    assert_eq!((bench.showing(cx), bench.alone(cx)), (Some(Side::Diagram), None));
    assert!(shown(cx, "side-racks"));
    // The gear can go straight on it, and going back is one press.
    click(cx, "welcome-gear");
    assert!(shown(cx, "onto-diagram"));
    press(cx, "escape");
    click(cx, "side-racks");
    assert_eq!(bench.showing(cx), Some(Side::Racks));
    assert!(shown(cx, "rack-offer"), "from now on the two sides know of each other");
}

#[gpui_kit::test]
fn drawing_something_joins_the_sides_and_undoing_it_parts_them(cx: &mut TestAppContext) {
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| id = add(l, server_room()));
    bench.go(&id, Then::Show, cx);
    let session = bench.session(cx);
    session.update(cx, |session, cx| {
        session.edit("Add device", cx, |d| {
            let layer = d.layers.at(0).unwrap().id.clone();
            d.devices.insert(Device::new(DeviceType::Router, 0., 0., layer));
        })
    });
    settle(cx);
    assert!(bench.alone(cx).is_none() && shown(cx, "side-diagram") && shown(cx, "rack-offer"));
    session.update(cx, |session, cx| session.undo(cx));
    settle(cx);
    assert_eq!(bench.alone(cx), Some(Side::Racks));
    assert!(!shown(cx, "rack-offer"));
}

#[gpui_kit::test]
fn a_network_diagram_says_nothing_of_racks_until_they_are_asked_for(cx: &mut TestAppContext) {
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| id = add(l, office()));
    bench.go(&id, Then::Show, cx);
    assert_eq!(bench.alone(cx), Some(Side::Diagram));
    assert!(!shown(cx, "side-racks") && !shown(cx, "rack-offer"));
    click(cx, "add-side");
    assert_eq!((bench.showing(cx), bench.alone(cx)), (Some(Side::Racks), None));
    assert!(shown(cx, "rack-template-home-lab-6u"));
    click(cx, "side-diagram");
    assert_eq!(bench.showing(cx), Some(Side::Diagram));
}

/// The start page for racks came up with the keys, and nothing on it led back.
#[gpui_kit::test]
fn from_the_empty_racks_the_title_bar_and_escape_lead_back(cx: &mut TestAppContext) {
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| id = add(l, office()));
    bench.go(&id, Then::Show, cx);
    press(cx, "secondary-shift-r");
    assert_eq!(bench.showing(cx), Some(Side::Racks));
    click(cx, "side-diagram");
    assert_eq!((bench.showing(cx), bench.alone(cx)), (Some(Side::Diagram), Some(Side::Diagram)));
    press(cx, "secondary-shift-r");
    press(cx, "escape");
    assert_eq!((bench.showing(cx), bench.alone(cx)), (Some(Side::Diagram), Some(Side::Diagram)));
    assert!(!shown(cx, "side-racks"), "just looking is no reason to speak of racks from now on");
}

/// With nothing drawn yet the racks took themselves for all there is, and Esc did nothing.
#[gpui_kit::test]
fn from_the_empty_racks_of_a_new_project_escape_leads_back_to_its_diagram(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |_| {});
    button(cx, "new-project");
    click(cx, "make-network");
    click(cx, "start-blank");
    assert_eq!((bench.showing(cx), bench.alone(cx)), (Some(Side::Diagram), Some(Side::Diagram)));
    press(cx, "secondary-shift-r");
    assert_eq!(bench.showing(cx), Some(Side::Racks));
    assert!(shown(cx, "side-diagram"), "the title bar leads back as well");
    press(cx, "escape");
    assert_eq!((bench.showing(cx), bench.alone(cx)), (Some(Side::Diagram), Some(Side::Diagram)));
}

#[gpui_kit::test]
fn a_project_begun_with_racks_has_no_diagram_to_go_back_to(cx: &mut TestAppContext) {
    let mut empty = Document::new("Racks");
    empty.racks.insert(nexmap_model::Rack::new("Rack 1", 24));
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| id = add(l, empty));
    bench.go(&id, Then::Show, cx);
    bench.session(cx).update(cx, |s, cx| s.edit("Delete rack", cx, |d| d.racks = Default::default()));
    settle(cx);
    assert_eq!((bench.showing(cx), bench.alone(cx)), (Some(Side::Racks), Some(Side::Racks)));
    press(cx, "escape");
    assert_eq!(bench.showing(cx), Some(Side::Racks));
}

/// Two cells of a spreadsheet ran into one word: "ItemQty".
#[gpui_kit::test]
fn cells_pasted_in_a_field_of_one_line_keep_a_space_between_them(cx: &mut TestAppContext) {
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| id = add(l, server_room()));
    bench.go(&id, Then::Show, cx);
    press(cx, "secondary-f");
    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("Item\tQty\r\n".into()));
    cx.dispatch_action(gpui_kit::component::input::Paste);
    settle(cx);
    let field = cx.update(gpui_kit::component::WindowExt::focused_input).unwrap();
    let gpui_kit::component::input::AnyInputState::Input(field) = field else {
        panic!("a field of one line")
    };
    assert_eq!(field.read_with(cx, |field, _| field.value().to_string()), "Item Qty");
}

#[gpui_kit::test]
fn a_rack_design_is_renamed_saved_exported_and_shown_as_racks(cx: &mut TestAppContext) {
    let mut design = server_room();
    let rack = design.racks.ids().next().cloned().unwrap();
    // A note on the rack's own drawing is not on the diagram.
    nexmap_rack::notes::add(&mut design, rack.as_str(), None, "Mind the step", "");
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| id = add(l, design));
    bench.go(&id, Then::Show, cx);
    bench.session(cx).update(cx, |s, cx| {
        s.edit("Rename", cx, |d| d.project.name = "Harbour racks".into());
    });
    settle(cx);
    click(cx, "rack-save");
    settle(cx);
    assert_eq!(bench.listed(&id, cx).name, "Harbour racks");

    press(cx, "secondary-e");
    let transfer = bench.shell.read_with(cx, |shell, _| shell.transfer().clone());
    let kind = transfer.read_with(cx, |t, cx| t.export_window().map(|e| e.read(cx).choices().kind));
    assert_eq!(kind, Some(ExportKind::RackDrawing));
    press(cx, "escape");
    settle(cx);

    press(cx, "f5");
    let showing = bench.shell.read_with(cx, |shell, _| shell.presentation()).unwrap();
    showing.read_with(cx, |show, _| assert_eq!(show.steps(), [Step::Rack(0)]));
}

#[gpui_kit::test]
fn comparing_a_rack_design_stays_with_the_racks(cx: &mut TestAppContext) {
    let design = server_room();
    let switch = design.devices.iter().find(|d| d.name == "core-01").unwrap().id.clone();
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| id = add(l, design));
    bench.go(&id, Then::Show, cx);
    bench.session(cx).update(cx, |s, cx| {
        s.edit("Set model", cx, |d| {
            d.devices.update(switch.as_str(), |d| d.model = Some("N900".into()));
        });
    });
    press(cx, "secondary-s");
    settle(cx);
    cx.update(|window, cx| bench.shell.update(cx, |s, cx| s.show_history(window, cx)));
    settle(cx);
    click(cx, "history-compare");
    assert!(shown(cx, "rack-changes"));
    assert_eq!(bench.showing(cx), Some(Side::Racks));
    click(cx, "rack-change-core-01");
    assert!(!shown(cx, "rack-changes"));
    assert!(bench.session(cx).read_with(cx, |s, _| s.selection().contains(&switch)));
}

/// Both windows that copy a change log leave prices out until somebody ticks them, and say so.
#[gpui_kit::test]
fn a_change_log_has_prices_only_when_they_are_ticked(cx: &mut TestAppContext) {
    let copied = |cx: &mut VisualTestContext| cx.read_from_clipboard().and_then(|c| c.text()).unwrap();
    let priced = |bench: &Bench, cx: &mut VisualTestContext| {
        bench.session(cx).update(cx, |s, cx| {
            let id = s.document().devices.at(0).unwrap().id.clone();
            s.edit("Set price", cx, |d| {
                d.devices
                    .update(id.as_str(), |d| (d.price_usd, d.model) = (Some(4321.), Some("CR-9".into())));
            });
        });
        press(cx, "secondary-s");
        settle(cx);
        cx.update(|window, cx| bench.shell.update(cx, |s, cx| s.show_history(window, cx)));
        settle(cx);
        click(cx, "history-compare");
    };
    let (mut racks, mut network) = (Id::default(), Id::default());
    let (bench, cx) = open(cx, |l| {
        racks = add(l, server_room());
        network = add(l, nexmap_plan::templates::build("small-office").unwrap());
    });
    for (id, copy) in [(&network, "copy-changes"), (&racks, "rack-changes-copy")] {
        bench.go(id, Then::Show, cx);
        priced(&bench, cx);
        cx.update(|window, cx| window.click(copy, cx));
        settle(cx);
        let text = copied(cx);
        assert!(text.contains("CR-9") && !text.contains("4321"), "{copy}: {text}");
        if copy == "rack-changes-copy" {
            // The window closes with the copy.
            cx.update(|window, cx| bench.shell.update(cx, |s, cx| s.show_history(window, cx)));
            settle(cx);
            click(cx, "history-compare");
        }
        click(cx, "log-prices");
        cx.update(|window, cx| window.click(copy, cx));
        settle(cx);
        assert!(copied(cx).contains("4321"), "{copy}");
    }
}

// ---------- the library ----------

#[gpui_kit::test]
fn the_library_shows_and_filters_rack_designs_as_such(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, |l| {
        add(l, server_room());
        add(l, office());
        let ready = rooms::Ready::Room(rooms::room("office-wall").unwrap());
        add(l, ready.on_both_sides(Default::default()).unwrap());
    });
    press(cx, "secondary-2");
    let names = ["Server room rack", "Small office", "Small office wall rack"];
    let seen = |cx: &mut VisualTestContext| names.map(|n| shown(cx, &format!("project-{n}")));
    assert_eq!(seen(cx), [true; 3]);
    for (down, wanted) in [(2, [false, true, false]), (3, [true, false, false]), (4, [false, false, true])] {
        button(cx, "filter-kind");
        for _ in 0..down {
            press(cx, "down");
        }
        enter(cx);
        assert_eq!(seen(cx), wanted, "after {down}");
    }
    let listed = bench.store.read_with(cx, |s, _| s.now(|l| l.projects(&Default::default()))).unwrap();
    let racks = listed.iter().find(|p| p.name == names[0]).unwrap();
    let work = nexmap_rack::budget::rack_budget;
    let design = server_room();
    let fleet = nexmap_rack::Fleet::new(&design);
    let rack = design.racks.iter().next().unwrap();
    let used = work(rack, fleet.gear_in(rack.id.as_str())).used;
    assert_eq!(racks.shape.unwrap().units, used as u32, "as the rack designer counts them");
}

// ---------- what is typed is kept ----------

/// The one design in the library, as its file has it.
fn in_the_file(bench: &Bench, cx: &mut VisualTestContext) -> Document {
    settle(cx);
    let designs = bench.folder.path().join("designs");
    let file = std::fs::read_dir(designs)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_some_and(|e| e == "nexmap"))
        .expect("a design on the disk");
    nexmap_library::read_file(&file, None).unwrap()
}

/// Opens the racks with the cursor in the name of a device.
fn in_a_name(bench: &Bench, project: &Id, cx: &mut VisualTestContext) -> Id {
    bench.go(project, Then::Show, cx);
    let device = bench.document(cx).devices.iter().find(|d| d.rack_id.is_some()).unwrap().id.clone();
    let racks = bench.racks(cx);
    racks.update(cx, |racks, cx| racks.reveal(&device, cx));
    settle(cx);
    cx.update(|window, cx| racks.update(cx, |racks, cx| racks.enter_name(window, cx)));
    settle(cx);
    press(cx, "secondary-a");
    device
}

fn name_in(document: &Document, device: &Id) -> String {
    document.devices.get(device.as_str()).unwrap().name.clone()
}

#[gpui_kit::test]
fn a_name_still_being_typed_in_the_racks_is_saved_with_the_rest(cx: &mut TestAppContext) {
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| id = add(l, server_room()));
    let device = in_a_name(&bench, &id, cx);
    cx.simulate_input("Core one");
    press(cx, "secondary-s");
    assert_eq!(name_in(&in_the_file(&bench, cx), &device), "Core one");
    // The cursor stays where it was, to go on typing.
    cx.simulate_input(" b");
    press(cx, "secondary-s");
    assert_eq!(name_in(&in_the_file(&bench, cx), &device), "Core one b");
}

#[gpui_kit::test]
fn a_name_still_being_typed_in_the_racks_outlives_leaving_the_design(cx: &mut TestAppContext) {
    let (mut id, mut other) = (Id::default(), Id::default());
    let (bench, cx) = open(cx, |l| {
        id = add(l, server_room());
        other = add(l, office());
    });
    for way in ["library", "another design"] {
        let device = in_a_name(&bench, &id, cx);
        cx.simulate_input(way);
        match way {
            "library" => bench.home(cx),
            _ => bench.go(&other, Then::Show, cx),
        }
        bench.go(&id, Then::Show, cx);
        assert_eq!(name_in(&bench.document(cx), &device), way);
    }
}

#[gpui_kit::test]
fn a_name_in_the_racks_is_stored_after_a_pause_without_disturbing_the_typing(cx: &mut TestAppContext) {
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| id = add(l, server_room()));
    let device = in_a_name(&bench, &id, cx);
    // A space at the end is on its way to the next word.
    cx.simulate_input("Core ");
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    assert_eq!(name_in(&bench.document(cx), &device), "Core");
    cx.simulate_input("two");
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    assert_eq!(name_in(&bench.document(cx), &device), "Core two");
}

#[gpui_kit::test]
fn a_name_still_being_typed_on_the_diagram_is_saved_with_the_rest(cx: &mut TestAppContext) {
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| id = add(l, office()));
    bench.go(&id, Then::Show, cx);
    let device = bench.document(cx).devices.ids().next().cloned().unwrap();
    let diagram = bench.shell.read_with(cx, |shell, _| shell.diagram()).unwrap();
    let canvas = diagram.read_with(cx, |diagram, _| diagram.canvas().clone());
    cx.update(|window, cx| canvas.update(cx, |canvas, cx| canvas.edit_text(&device, window, cx)));
    settle(cx);
    cx.simulate_input("Edge");
    press(cx, "secondary-s");
    assert_eq!(name_in(&in_the_file(&bench, cx), &device), "Edge");
}

#[gpui_kit::test]
fn the_name_of_a_rack_still_being_typed_is_saved_with_the_rest(cx: &mut TestAppContext) {
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| id = add(l, rooms::empty_room()));
    bench.go(&id, Then::Show, cx);
    let racks = bench.racks(cx);
    cx.update(|window, cx| racks.update(cx, |racks, cx| racks.rename(window, cx)));
    settle(cx);
    assert!(racks.read_with(cx, |racks, _| racks.is_naming()), "the field stands over the name");
    cx.simulate_input("Rack nine");
    press(cx, "secondary-s");
    let saved = in_the_file(&bench, cx);
    assert!(saved.racks.iter().any(|rack| rack.name == "Rack nine"));
}

/// The field takes no more letters than a name may have, and a longer one from a file is whole.
#[gpui_kit::test]
fn a_long_name_stops_while_it_is_typed_and_is_never_cut(cx: &mut TestAppContext) {
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| id = add(l, rooms::empty_room()));
    bench.go(&id, Then::Show, cx);
    let racks = bench.racks(cx);
    let first = |cx: &mut VisualTestContext| bench.document(cx).racks.at(0).unwrap().name.clone();
    let rename = |typed: &str, cx: &mut VisualTestContext| {
        cx.update(|window, cx| racks.update(cx, |racks, cx| racks.rename(window, cx)));
        settle(cx);
        cx.simulate_input(typed);
        press(cx, "enter");
    };
    // As a person types, a letter at a time.
    cx.update(|window, cx| racks.update(cx, |racks, cx| racks.rename(window, cx)));
    settle(cx);
    for _ in 0..130 {
        cx.simulate_input("n");
    }
    press(cx, "enter");
    assert_eq!(first(cx), "n".repeat(120));
    let long = "A very long name from a file, ".repeat(6).trim_end().to_owned();
    let rack = bench.document(cx).racks.ids().next().cloned().unwrap();
    let project = bench.shell.read_with(cx, |shell, _| shell.project().cloned()).unwrap();
    let session = project.read_with(cx, |project, _| project.session.clone());
    session.update(cx, |s, cx| {
        s.edit("Import", cx, |d| {
            d.racks.update(rack.as_str(), |r| r.name = long.clone());
        })
    });
    settle(cx);
    cx.update(|window, cx| racks.update(cx, |racks, cx| racks.rename(window, cx)));
    settle(cx);
    press(cx, "enter");
    assert_eq!(first(cx), long, "opened and left alone");
    rename("Short", cx);
    assert_eq!(first(cx), "Short");
}

#[gpui_kit::test]
fn a_task_still_being_renamed_keeps_its_new_name_when_the_library_is_left(cx: &mut TestAppContext) {
    let mut id = Id::default();
    let (bench, cx) = open(cx, |l| {
        id = add(l, office());
        l.add_task(&id, &NewTask { title: "Order parts".into(), ..Default::default() }).unwrap();
    });
    // Into the details of the only project, and to its tasks.
    let home = bench.shell.read_with(cx, |shell, _| shell.home()).unwrap();
    cx.update(|window, cx| {
        home.update(cx, |home, cx| {
            home.show(home::Page::Projects, window, cx);
            home.set_layout(home::Layout::Grid, window, cx);
        });
    });
    settle(cx);
    press(cx, "right");
    press(cx, "space");
    click(cx, "tab-tasks");
    let row = bounds(cx, "task-Order parts").expect("the task");
    cx.simulate_click(gpui_kit::point(row.left() + px(80.), row.center().y), Modifiers::default());
    settle(cx);
    press(cx, "secondary-a");
    cx.simulate_input("Order cables");
    bench.go(&id, Then::Show, cx);
    let tasks = bench.store.read_with(cx, |store, _| store.now(|l| l.tasks(&id))).unwrap();
    assert_eq!(tasks[0].title, "Order cables");
}

#[gpui_kit::test]
fn a_long_note_in_the_racks_is_kept_to_its_end_and_the_cursor_stays(cx: &mut TestAppContext) {
    let mut id = Id::default();
    let mut design = server_room();
    let device = design.devices.iter().find(|d| d.rack_id.is_some()).unwrap().id.clone();
    let long = "Ask at the desk for the key. ".repeat(60).trim_end().to_owned();
    design.devices.update(device.as_str(), |d| d.notes = Some(long.clone()));
    let (bench, cx) = open(cx, |l| id = add(l, design));
    bench.go(&id, Then::Show, cx);
    let racks = bench.racks(cx);
    racks.update(cx, |racks, cx| racks.reveal(&device, cx));
    settle(cx);
    cx.update(|window, cx| racks.update(cx, |racks, cx| racks.enter_notes(window, cx)));
    settle(cx);
    press(cx, "home");
    for word in ["Mind ", "the step. "] {
        cx.simulate_input(word);
        cx.executor().advance_clock(Duration::from_secs(1));
        settle(cx);
    }
    press(cx, "secondary-s");
    let saved = in_the_file(&bench, cx);
    let notes = saved.devices.get(device.as_str()).unwrap().notes.clone().unwrap();
    assert_eq!(notes, format!("Mind the step. {long}"));
}

/// A version that is named while the list of materials is open can be chosen in it at once.
#[gpui_kit::test]
async fn a_version_just_named_is_offered_in_the_open_list(cx: &mut TestAppContext) {
    let mut id = Id::default();
    let (bench, cx) = open(cx, |library| {
        let mut room = rooms::ROOMS[0].document(Default::default());
        // Lengths that are missing are spoken of first.
        let all: Vec<Id> = room.rack_cables.iter().map(|c| c.id.clone()).collect();
        for id in all {
            room.rack_cables.update(id.as_str(), |c| c.length_ft = Some(3.));
        }
        id = add(library, room);
    });
    bench.go(&id, Then::Show, cx);
    let racks = bench.racks(cx);
    racks.update(cx, |v, cx| {
        v.list_all_racks(cx);
        v.show_schedule(Some(rack::Schedule::Materials), cx);
    });
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    assert!(cx.debug_bounds("rack-there-newest").is_none());
    let project = bench.shell.read_with(cx, |shell, _| shell.project().cloned()).unwrap();
    let kept = project.update(cx, |p, cx| p.keep_version("As found".into(), cx));
    kept.await.unwrap();
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    assert!(cx.debug_bounds("rack-there-newest").is_some(), "the new version can be counted with");
}
