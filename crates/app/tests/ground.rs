//! Where things stand on the floors, with real key and pointer events, over a library on disk.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, path::PathBuf, rc::Rc};

use gpui_kit::{
    AppContext as _, Bounds, Entity, ExternalPaths, FileDropEvent, Modifiers, MouseButton, Pixels, Point,
    TestAppContext, VisualTestContext, component::Root, px, size, test::TestWindowExt as _,
};
use nexmap_app::{
    editor,
    ground::{Floors, Look, Tool},
    home,
    present::Step,
    rack,
    settings::{self, CableLengths as Lengths},
    shell::{self, Shell, Side, Then},
    store::Store,
    transfer::{self, Kind},
};
use nexmap_ground::{plans, samples};
use nexmap_images::worker;
use nexmap_library::{Library, NewProject, Places};
use nexmap_model::{Document, Id, SpotThing};
use nexmap_running::plan::Key;
use serde_json::json;

struct Bench {
    shell: Entity<Shell>,
    _folder: tempfile::TempDir,
}

/// Opens a design as somebody finds it in their library, on the floors.
fn open(cx: &mut TestAppContext, design: Document) -> (Bench, &mut VisualTestContext) {
    // Pictures are read by another process, which the clock of a test knows nothing of.
    worker::use_program(env!("CARGO_BIN_EXE_nexmap").into());
    cx.executor().allow_parking();
    let folder = tempfile::tempdir().unwrap();
    let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
    let (mut library, _) = Library::open(places.clone()).unwrap();
    library.set_setting("profile", &json!({ "look": "dark", "name": "Robin", "place": "office" })).unwrap();
    library.set_setting("updates", &json!({ "ran": env!("CARGO_PKG_VERSION") })).unwrap();
    let id = library.create_project(design, &NewProject::default()).unwrap().project.id().clone();
    drop(library);
    cx.update(|cx| {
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
    shell.update_in(cx, |shell, window, cx| shell.open_project(id, Then::Show, window, cx));
    settle(cx);
    settle(cx);
    press(cx, "secondary-shift-w");
    let bench = Bench { shell, _folder: folder };
    assert_eq!(bench.shell.read_with(cx, |s, _| s.showing()), Some(Side::Floors));
    (bench, cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
    }
    cx.run_until_parked();
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn type_in(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    settle(cx);
}

fn bounds(cx: &mut VisualTestContext, name: &str) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(Box::leak(name.to_owned().into_boxed_str()))
}

fn click(cx: &mut VisualTestContext, name: &str) {
    let at = bounds(cx, name).unwrap_or_else(|| panic!("{name} is not on screen")).center();
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for t in [0.1, 0.4, 0.8, 1.] {
        cx.simulate_mouse_move(from + (to - from) * t, MouseButton::Left, Modifiers::default());
        settle(cx);
    }
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    settle(cx);
}

/// The office before anybody drew it.
fn undrawn() -> Document {
    let mut doc = samples::office();
    doc.remove_floor_plan(&"plan".into());
    doc
}

/// Two floors, and both on one page, drawn by us.
const PAGES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/plans/office.pdf");

fn drop_on(cx: &mut VisualTestContext, file: impl Into<PathBuf>) {
    let position = gpui_kit::point(px(700.), px(450.));
    let paths = ExternalPaths(vec![file.into()].into());
    cx.simulate_event(FileDropEvent::Entered { position, paths });
    cx.run_until_parked();
    cx.simulate_event(FileDropEvent::Submit { position });
    settle(cx);
}

/// Waits for a file to be read.
fn wait_for(cx: &mut VisualTestContext, what: &str, is: impl Fn(&mut VisualTestContext) -> bool) {
    for _ in 0..400 {
        settle(cx);
        if is(cx) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    panic!("{what} did not come");
}

fn wait_to_see(cx: &mut VisualTestContext, name: &'static str) {
    wait_for(cx, name, |cx| bounds(cx, name).is_some());
}

fn device(id: &str) -> SpotThing {
    SpotThing::device(id.into())
}

impl Bench {
    fn floors(&self, cx: &mut VisualTestContext) -> Entity<Floors> {
        self.shell.read_with(cx, |shell, _| shell.floors()).expect("the floors")
    }

    fn document(&self, cx: &mut VisualTestContext) -> Document {
        let project = self.shell.read_with(cx, |shell, _| shell.project().cloned()).expect("an open project");
        project.read_with(cx, |project, cx| project.session.read(cx).document().clone())
    }

    /// Where a point of the open floor is in the window.
    fn at(&self, cx: &mut VisualTestContext, x: f64, y: f64) -> Point<Pixels> {
        self.floors(cx).read_with(cx, |f, _| f.window_at(nexmap_model::Point { x, y }))
    }

    fn click_at(&self, cx: &mut VisualTestContext, x: f64, y: f64) {
        let at = self.at(cx, x, y);
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.simulate_click(at, Modifiers::default());
        settle(cx);
    }

    fn undo(&self, cx: &mut VisualTestContext) {
        press(cx, "secondary-z");
    }

    fn words(&self, cx: &mut VisualTestContext) -> String {
        self.floors(cx).read_with(cx, |f, _| f.words().map(|w| w.to_string()).unwrap_or_default())
    }
}

#[gpui_kit::test]
fn an_empty_floor_is_begun_drawn_and_filled(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, undrawn());
    assert!(bounds(cx, "floor-first").is_some() && bounds(cx, "floor-tools").is_none());
    click(cx, "floor-begin");
    let begun = bench.document(cx);
    assert_eq!((begun.floor_plans.len(), begun.room_outlines.len()), (1, 0));
    assert!(bounds(cx, "floor-first").is_none());
    let many = begun.devices.len() >= 12;
    assert_eq!(bounds(cx, "floor-import").is_none(), many, "a list is asked for while there are few");

    // A rectangle, from one corner to the other. Escape goes back without a room.
    press(cx, "r");
    let (from, to) = (bench.at(cx, 100., 100.), bench.at(cx, 900., 620.));
    drag(cx, from, to);
    assert!(bounds(cx, "room-naming").is_some());
    press(cx, "escape");
    assert!(bounds(cx, "room-naming").is_none());
    assert_eq!(bench.document(cx).room_outlines.len(), 0);

    // The best guess is the first, and Enter takes it.
    press(cx, "escape");
    press(cx, "r");
    drag(cx, from, to);
    press(cx, "enter");
    let doc = bench.document(cx);
    assert_eq!(doc.room_outlines.len(), 1);
    let room = doc.room_outlines.at(0).unwrap();
    let place = doc.locations.get(room.location_id.as_ref().unwrap().as_str()).unwrap();
    assert_eq!(place.parent_id, Some("ground".into()), "one that is on this floor");
    let b = room.bounds().unwrap();
    assert!((b.width - 800.).abs() < 12. && (b.height - 520.).abs() < 12., "{b:?}");
    // One step back for the walls, and one for the floor.
    bench.undo(cx);
    assert_eq!(bench.document(cx).room_outlines.len(), 0);
    bench.undo(cx);
    assert_eq!(bench.document(cx).floor_plans.len(), 0);
    assert!(bounds(cx, "floor-first").is_some());
}

#[gpui_kit::test]
fn a_room_is_drawn_corner_by_corner_and_called_something_new(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, undrawn());
    click(cx, "floor-begin");
    let places = bench.document(cx).locations.len();
    click(cx, "floor-room");
    let hint = |cx: &mut VisualTestContext| bench.floors(cx).read_with(cx, |f, _| f.hinted());
    let mut told = Vec::new();
    for (x, y) in [(200., 200.), (900., 200.), (900., 700.), (500., 900.)] {
        bench.click_at(cx, x, y);
        told.push(hint(cx).unwrap_or_default());
    }
    assert!(told[0].contains("next corner") && told[2].contains("first corner"), "{told:?}");
    // The last corner back, and another in its place.
    press(cx, "backspace");
    bench.click_at(cx, 200., 700.);
    press(cx, "enter");
    assert!(bounds(cx, "room-naming").is_some());
    type_in(cx, "Workshop");
    press(cx, "enter");
    let doc = bench.document(cx);
    let room = doc.room_outlines.at(0).unwrap();
    assert_eq!((room.corners.len(), doc.locations.len()), (4, places + 1));
    let place = doc.locations.get(room.location_id.as_ref().unwrap().as_str()).unwrap();
    assert_eq!(place.name, "Workshop");
    assert_eq!(place.parent_id, doc.floor_plans.at(0).unwrap().location_id);
    // The room and its walls are one step.
    bench.undo(cx);
    let back = bench.document(cx);
    assert_eq!((back.room_outlines.len(), back.locations.len()), (0, places));
}

#[gpui_kit::test]
fn things_are_put_down_by_click_drag_and_key(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::office());
    // Clicked in the list, and then on the plan.
    click(cx, "waiting-spare");
    let floors = bench.floors(cx);
    assert_eq!(floors.read_with(cx, |f, _| f.holding().cloned()), Some(device("spare")));
    bench.click_at(cx, 1680., 1000.);
    let doc = bench.document(cx);
    let spot = doc.spot_of(&device("spare")).unwrap();
    assert!((spot.x - 1680.).abs() < 2. && (spot.y - 1000.).abs() < 2., "{spot:?}");
    // Its room is offered, and nothing is written before it is taken.
    assert_eq!(doc.devices.get("spare").unwrap().location_id, None);
    assert!(bounds(cx, "floor-offer").is_some());
    press(cx, "escape");
    click(cx, "offer-take");
    assert_eq!(bench.document(cx).devices.get("spare").unwrap().location_id, Some("kitchen".into()));
    assert!(bounds(cx, "floor-offer").is_none());

    // Dragged from the list.
    let from = bounds(cx, "waiting-screen").unwrap().center();
    let to = bench.at(cx, 500., 560.);
    drag(cx, from, to);
    let doc = bench.document(cx);
    let spot = doc.spot_of(&device("screen")).expect("the screen is on the plan");
    assert!((spot.x - 500.).abs() < 2. && (spot.y - 560.).abs() < 2., "{spot:?}");
    // It is where it belongs, so there is nothing to ask.
    assert!(bounds(cx, "floor-offer").is_none());

    // With the keyboard alone: search, take the first, move it and put it down.
    press(cx, "escape");
    press(cx, "secondary-f");
    type_in(cx, "tablet");
    press(cx, "enter");
    assert_eq!(floors.read_with(cx, |f, _| f.holding().cloned()), Some(device("tablet")));
    press(cx, "right right down enter");
    let doc = bench.document(cx);
    let spot = doc.spot_of(&device("tablet")).expect("the tablet is on the plan");
    assert_eq!(doc.outline_at(&"plan".into(), spot.at()).unwrap().location_id, Some("meeting".into()));
}

#[gpui_kit::test]
fn all_of_a_room_is_put_there_at_once(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::office());
    bench.click_at(cx, 600., 600.);
    let floors = bench.floors(cx);
    assert_eq!(floors.read_with(cx, |f, _| f.chosen_room().cloned()), Some("outline-meeting".into()));
    let before = bench.document(cx).spots.len();
    click(cx, "room-put-all");
    assert_eq!(bench.document(cx).spots.len(), before + 4);
    assert_eq!(floors.read_with(cx, |f, _| f.picked().len()), 4);
    assert!(bench.words(cx).starts_with("Put 4 things into Meeting room"), "{}", bench.words(cx));
    bench.undo(cx);
    assert_eq!(bench.document(cx).spots.len(), before);
}

#[gpui_kit::test]
fn a_thing_is_moved_turned_and_taken_off_the_plan(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::office());
    let at = |doc: &Document| doc.spot_of(&device("phone")).map(|s| (s.x, s.y, s.turn));
    let phone = at(&bench.document(cx)).unwrap();
    let (from, to) = (bench.at(cx, phone.0, phone.1), bench.at(cx, 300., 950.));
    drag(cx, from, to);
    let moved = at(&bench.document(cx)).unwrap();
    assert!((moved.0 - 300.).abs() < 2. && (moved.1 - 950.).abs() < 2., "{moved:?}");
    // The details are of the device, and it is still there on the diagram.
    assert!(bounds(cx, "spot-show").is_some());
    press(cx, "t t");
    assert_eq!(at(&bench.document(cx)).unwrap().2, Some(45.));
    press(cx, "right");
    let nudged = at(&bench.document(cx)).unwrap();
    assert!(nudged.0 > moved.0 && nudged.0 < moved.0 + 12.);
    press(cx, "delete");
    let doc = bench.document(cx);
    assert!(at(&doc).is_none() && doc.devices.contains("phone"));
    assert!(bounds(cx, "waiting-phone").is_some());
    for _ in 0..4 {
        bench.undo(cx);
    }
    let back = at(&bench.document(cx)).unwrap();
    assert!((back.0 - moved.0).abs() < 1e-9 && back.2.is_none(), "{back:?}");
}

#[gpui_kit::test]
fn walls_are_dragged_and_a_room_said_to_be_another(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::office());
    let kitchen = |doc: &Document| doc.room_outlines.get("outline-kitchen").unwrap().clone();
    let before = kitchen(&bench.document(cx)).bounds().unwrap();
    bench.click_at(cx, before.x + 60., before.y + 300.);
    let corner = bench.at(cx, before.x + before.width, before.y + before.height);
    let to = bench.at(cx, before.x + before.width - 100., before.y + before.height - 80.);
    drag(cx, corner, to);
    let after = kitchen(&bench.document(cx));
    assert!(after.area() < before.width * before.height, "{after:?}");
    press(cx, "f2");
    assert!(bounds(cx, "room-naming").is_some());
    type_in(cx, "Archive");
    press(cx, "enter");
    let doc = bench.document(cx);
    let place = kitchen(&doc).location_id.unwrap();
    assert_eq!(doc.locations.get(place.as_str()).unwrap().name, "Archive");
}

#[gpui_kit::test]
fn floors_are_gone_through_and_put_in_order(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::large());
    let floors = bench.floors(cx);
    let open = |cx: &mut VisualTestContext| floors.read_with(cx, |f, _| f.floor().cloned()).unwrap();
    let order = |doc: &Document| plans::in_order(doc).iter().map(|p| p.id.clone()).collect::<Vec<Id>>();
    let all = order(&bench.document(cx));
    assert_eq!(open(cx), all[0]);
    press(cx, "pagedown");
    assert_eq!(open(cx), all[1]);
    click(cx, &format!("floor-{}", all[3]));
    assert_eq!(open(cx), all[3]);
    let (from, to) = (bounds(cx, &format!("floor-{}", all[0])), bounds(cx, &format!("floor-{}", all[2])));
    drag(cx, from.unwrap().center(), to.unwrap().center());
    let now = order(&bench.document(cx));
    assert_eq!(now[..3], [all[1].clone(), all[2].clone(), all[0].clone()]);
}

#[gpui_kit::test]
fn a_chosen_device_is_renamed_with_the_same_key(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::office());
    let start = bench.document(cx);
    let at = start.spot_of(&device("printer")).map(|s| (s.x, s.y)).unwrap();
    bench.click_at(cx, at.0, at.1);
    press(cx, "f2");
    settle(cx);
    assert!(bounds(cx, "spot-name").is_some());
    press(cx, "secondary-a");
    type_in(cx, "Copier");
    press(cx, "enter");
    assert_eq!(bench.document(cx).devices.get("printer").unwrap().name, "Copier");
    // Escape leaves the old name, and an empty one is none.
    press(cx, "f2 secondary-a");
    type_in(cx, "Something");
    press(cx, "escape");
    press(cx, "f2 secondary-a backspace enter");
    assert!(bounds(cx, "spot-name").is_none());
    assert_eq!(bench.document(cx).devices.get("printer").unwrap().name, "Copier");

    // A rack is renamed the same way, with a double click or from its menu, each in one step.
    let rack = start.spots.iter().find(|s| s.what.id.as_str() == "rack-1").map(|s| (s.x, s.y)).unwrap();
    let at = bench.at(cx, rack.0, rack.1);
    double(cx, at);
    assert!(bounds(cx, "spot-name").is_some());
    press(cx, "secondary-a");
    type_in(cx, "Cabinet A");
    press(cx, "enter");
    assert_eq!(bench.document(cx).racks.get("rack-1").unwrap().name, "Cabinet A");
    bench.undo(cx);
    assert_eq!(bench.document(cx).racks.get("rack-1").unwrap().name, "Rack 1");
}

fn double(cx: &mut VisualTestContext, at: Point<Pixels>) {
    for click_count in [1, 2] {
        second(cx, at, click_count);
    }
}

fn second(cx: &mut VisualTestContext, position: Point<Pixels>, click_count: usize) {
    let (button, modifiers) = (MouseButton::Left, Modifiers::default());
    cx.simulate_event(gpui_kit::MouseDownEvent {
        button,
        position,
        modifiers,
        click_count,
        first_mouse: false,
    });
    cx.simulate_event(gpui_kit::MouseUpEvent { button, position, modifiers, click_count });
    settle(cx);
}

/// A double click on a project opens it, and its second half is not for the floor.
#[gpui_kit::test]
fn the_click_that_opened_a_project_adds_nothing(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::office());
    let at = bench.at(cx, 30., 30.);
    second(cx, at, 2);
    assert!(bounds(cx, "floor-kinds").is_none());
    double(cx, at);
    assert!(bounds(cx, "floor-kinds").is_some(), "a whole one does");
}

/// From a device without a cable to the racks, and back with it still chosen.
#[gpui_kit::test]
fn a_device_without_a_cable_leads_to_where_it_gets_one(cx: &mut TestAppContext) {
    let mut design = samples::office();
    design.rack_cables.retain(|_| false);
    design.links.retain(|_| false);
    let at = design.spot_of(&device("printer")).map(|s| (s.x, s.y)).unwrap();
    let rack = design.spots.iter().find(|s| s.what.id.as_str() == "rack-1").map(|s| (s.x, s.y)).unwrap();
    let (bench, cx) = open(cx, design);
    bench.click_at(cx, rack.0, rack.1);
    assert!(bounds(cx, "spot-connect").is_none());
    bench.click_at(cx, at.0, at.1);
    assert!(bounds(cx, "no-cable").is_some());
    click(cx, "spot-connect");
    assert_eq!(bench.shell.read_with(cx, |s, _| s.showing()), Some(Side::Racks));
    // The cable has begun, and it says what comes next.
    let racks = bench.shell.read_with(cx, |s, _| s.racks()).unwrap();
    let name = bench.document(cx).devices.get("printer").unwrap().name.clone();
    let words = racks.read_with(cx, |racks, _| racks.next_words());
    assert_eq!(words, Some(format!("Click the port for {name}")));
    assert!(bounds(cx, "rack-hand").is_some());
    // Pressing the button there as well takes nothing away.
    click(cx, "rack-plug-outside");
    assert_eq!(racks.read_with(cx, |racks, _| racks.next_words()), words);
    press(cx, "secondary-shift-b");
    assert_eq!(bench.shell.read_with(cx, |s, _| s.showing()), Some(Side::Floors));
    let floors = bench.floors(cx);
    let spot = bench.document(cx).spot_of(&device("printer")).unwrap().id.clone();
    assert_eq!(floors.read_with(cx, |f, _| f.picked().to_vec()), [spot]);
}

/// Where no port is left in any rack it stays on the floor and says so.
#[gpui_kit::test]
fn a_device_that_no_port_is_left_for_leads_nowhere(cx: &mut TestAppContext) {
    let mut design = samples::office();
    design.rack_cables.retain(|_| false);
    design.links.retain(|_| false);
    let at = design.spot_of(&device("printer")).map(|s| (s.x, s.y)).unwrap();
    design.devices.retain(|d| d.rack_id.is_none());
    let (bench, cx) = open(cx, design);
    bench.click_at(cx, at.0, at.1);
    click(cx, "spot-connect");
    assert_eq!(bench.shell.read_with(cx, |s, _| s.showing()), Some(Side::Floors));
    let said = bench.floors(cx).read_with(cx, |f, _| f.words()).unwrap();
    assert!(said.contains("No rack has a free port"), "{said}");
}

/// A picture is only lined up with rooms where there are some.
#[gpui_kit::test]
fn lining_up_with_the_rooms_needs_rooms(cx: &mut TestAppContext) {
    let mut design = samples::drawn();
    design.room_outlines.retain(|_| false);
    let (bench, cx) = open(cx, design);
    assert!(bounds(cx, "floor-crop").is_some());
    assert!(bounds(cx, "picture-line-up").is_none());
    press(cx, "secondary-k");
    type_in(cx, "Line up the picture with the rooms");
    press(cx, "enter");
    let floors = bench.floors(cx);
    assert_eq!(floors.read_with(cx, |f, _| f.tool()), Tool::Select);
    let said = floors.read_with(cx, |f, _| f.words()).unwrap();
    assert!(said.contains("no rooms yet"), "{said}");
}

/// A drawing of another shape is lined up, said to lie right, put off, or not taken at all.
#[gpui_kit::test]
fn a_new_drawing_of_another_shape_never_lies_wrong_in_silence(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::drawn());
    let before = bench.document(cx);
    let new = tempfile::tempdir().unwrap();
    let file = new.path().join("New.svg");
    let page = samples::page(&before, "plan", "Another shape");
    let long = page
        .replace(r#"height="297mm" viewBox="0 0 2100 1485""#, r#"height="380mm" viewBox="0 0 2100 1900""#);
    assert_ne!(page, long);
    std::fs::write(&file, long).unwrap();
    let floors = bench.floors(cx);
    let unsure = |cx: &mut VisualTestContext| plans::is_unsure(&plan_of(&bench.document(cx), 0));
    let bring = |cx: &mut VisualTestContext| {
        drop_on(cx, &file);
        click(cx, "adding-under");
        wait_to_see(cx, "task-old");
        assert!(bounds(cx, "task-leave").is_none(), "nothing says just Cancel");
    };
    bring(cx);
    assert!(unsure(cx) && bounds(cx, "floor-unsure").is_some());
    click(cx, "task-old");
    let same = |cx: &mut VisualTestContext| {
        let now = bench.document(cx);
        (now.floor_plans == before.floor_plans, now.spots == before.spots)
    };
    assert_eq!(same(cx), (true, true));
    assert!(bounds(cx, "floor-unsure").is_none() && bounds(cx, "floor-task").is_none());

    // Something else has been done since, so that stays, and the drawing goes back all the same.
    bring(cx);
    bench.shell.update(cx, |shell, cx| {
        let session = shell.project().unwrap().read(cx).session.clone();
        session.update(cx, |s, cx| {
            s.attempt("Rename", cx, |d| {
                d.devices.update("printer", |x| x.name = "Copier".into());
            });
        });
    });
    settle(cx);
    click(cx, "task-old");
    assert_eq!(same(cx), (true, true));
    assert_eq!(bench.document(cx).devices.get("printer").unwrap().name, "Copier");

    // Later is a choice too, and Escape means the same. The mark stays by the floor.
    bring(cx);
    click(cx, "task-later");
    assert_eq!(floors.read_with(cx, |f, _| f.tool()), Tool::Select);
    assert!(unsure(cx) && bounds(cx, "floor-unsure").is_some() && bounds(cx, "picture-unsure").is_some());
    click(cx, "unsure-line-up");
    assert_eq!(floors.read_with(cx, |f, _| f.tool()), Tool::LineUp);
    press(cx, "escape");
    assert!(unsure(cx));
    click(cx, "unsure-right");
    assert!(!unsure(cx) && bounds(cx, "floor-unsure").is_none() && bounds(cx, "picture-unsure").is_none());
}

/// Floors of one name are told apart, and the project says so once somebody looks at one.
#[gpui_kit::test]
fn floors_of_one_name_are_told_apart(cx: &mut TestAppContext) {
    let mut design = samples::office();
    let plan = design.floor_plans.at(0).unwrap().clone();
    let floor = design.locations.get(plan.location_id.as_ref().unwrap().as_str()).unwrap().clone();
    design.locations.insert(nexmap_model::Location { id: "twin".into(), ..floor });
    design.floor_plans.insert(nexmap_model::FloorPlan {
        id: "above".into(),
        location_id: Some("twin".into()),
        order: Some(9.),
        ..plan
    });
    let (bench, cx) = open(cx, design);
    let doc = bench.document(cx);
    let names: Vec<_> = plans::in_order(&doc).into_iter().map(|p| plans::told_apart(&doc, p)).collect();
    assert!(names[0].ends_with(", plan 1") && names[1].ends_with(", plan 2"), "{names:?}");
    assert!(bounds(cx, "floor-twin").is_some());
    press(cx, "f2 secondary-a");
    type_in(cx, "Attic");
    press(cx, "enter");
    let doc = bench.document(cx);
    assert!(doc.floor_plans.iter().all(|p| !plans::told_apart(&doc, p).contains("plan")));
    assert!(bounds(cx, "floor-twin").is_none());
}

#[gpui_kit::test]
fn a_floor_is_renamed_and_moved_where_its_name_is(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::large());
    let order = |doc: &Document| plans::in_order(doc).iter().map(|p| p.id.clone()).collect::<Vec<Id>>();
    let name = |doc: &Document, id: &Id| plans::name(doc, doc.floor_plans.get(id.as_str()).unwrap());
    let start = bench.document(cx);
    let all = order(&start);
    // Twice on the name, and the old one is there to be written over.
    let at = bounds(cx, &format!("floor-{}", all[1])).unwrap().center();
    for clicks in [1, 2] {
        let (position, modifiers, button) = (at, Modifiers::default(), MouseButton::Left);
        cx.simulate_event(gpui_kit::MouseDownEvent {
            position,
            modifiers,
            button,
            click_count: clicks,
            first_mouse: false,
        });
        cx.simulate_event(gpui_kit::MouseUpEvent { position, modifiers, button, click_count: clicks });
        settle(cx);
    }
    assert!(bounds(cx, "floor-name").is_some());
    press(cx, "secondary-a");
    type_in(cx, "Tower, top");
    press(cx, "enter");
    let now = bench.document(cx);
    assert_eq!(name(&now, &all[1]), "Tower, top");
    assert!(bounds(cx, "floor-name").is_none());
    bench.undo(cx);
    assert_eq!(bench.document(cx), start, "one step");
    // With nothing chosen F2 is about the floor, and Esc leaves its name as it was.
    press(cx, "f2");
    assert!(bounds(cx, "floor-name").is_some());
    type_in(cx, "Nothing");
    press(cx, "escape");
    assert!(bounds(cx, "floor-name").is_none());
    assert_eq!(bench.document(cx), start);
    // One place up, and there is nothing over the first.
    press(cx, "alt-up");
    press(cx, "alt-up");
    assert_eq!(order(&bench.document(cx))[..2], [all[1].clone(), all[0].clone()]);
    press(cx, "alt-down");
    assert_eq!(order(&bench.document(cx)), all);
    // The menu has the same.
    let at = bounds(cx, &format!("floor-{}", all[2])).unwrap().center();
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    settle(cx);
    assert!(bounds(cx, "floor-menu").is_some());
    press(cx, "down enter");
    assert!(bounds(cx, "floor-name").is_some(), "its first line is to rename it");
    press(cx, "escape");
    let things = start.spots.iter().filter(|s| s.floor_plan_id == all[2]).count();
    click(cx, "floor-remove");
    assert!(bench.words(cx).contains(&format!("the places of {things} things")), "{}", bench.words(cx));
    click(cx, "floor-said-undo");
    assert_eq!(bench.document(cx).spots.len(), start.spots.len());
}

/// The keys go on working after a click on a floor in the list.
#[gpui_kit::test]
fn a_key_is_for_the_drawing_right_after_a_click_on_a_floor(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, peopled());
    click(cx, "floor-above");
    press(cx, "r");
    let floors = bench.floors(cx);
    let (floor, tool) = floors.read_with(cx, |f, _| (f.floor().cloned(), f.tool()));
    assert_eq!((floor, tool), (Some("above".into()), Tool::Room));
}

#[gpui_kit::test]
fn without_a_scale_nothing_has_a_length(cx: &mut TestAppContext) {
    let mut doc = samples::office();
    doc.floor_plans.update("plan", |p| p.metres_per_unit = None);
    let (bench, cx) = open(cx, doc);
    assert!(bounds(cx, "floor-size").is_none());
    press(cx, "m");
    let floors = bench.floors(cx);
    assert_eq!(floors.read_with(cx, |f, _| f.tool()), Tool::Select);
    let lengths = floors.read_with(cx, |f, _| f.laid().rooms.iter().any(|n| !n.after.is_empty()));
    assert!(!lengths, "a room says how large it is");
}

#[gpui_kit::test]
fn rooms_say_how_large_they_are_in_the_unit_of_now(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::office());
    let floors = bench.floors(cx);
    for (unit, word) in [(Lengths::Feet, "sq ft"), (Lengths::Metres, "m²"), (Lengths::Feet, "sq ft")] {
        cx.update(|_, cx| settings::change(cx, |s| s.cable_lengths = unit));
        settle(cx);
        let said: Vec<String> =
            floors.read_with(cx, |f, _| f.laid().rooms.iter().map(|n| n.after.clone()).collect());
        assert!(said.iter().any(|s| s.ends_with(word)), "{word}: {said:?}");
    }
}

#[gpui_kit::test]
fn everything_is_there_in_a_small_window(cx: &mut TestAppContext) {
    let (_bench, cx) = open(cx, samples::office());
    cx.simulate_resize(size(px(880.), px(600.)));
    settle(cx);
    let window = Bounds { origin: Point::default(), size: size(px(880.), px(600.)) };
    for name in [
        "side-diagram",
        "side-racks",
        "side-services",
        "side-floors",
        "floors-right",
        "floor-tools",
        "floor-corner",
    ] {
        let b = bounds(cx, name).unwrap_or_else(|| panic!("{name} is not on screen"));
        assert!(window.contains(&b.origin) && window.contains(&b.bottom_right()), "{name}: {b:?}");
    }
    // One panel at a time.
    assert!(bounds(cx, "waiting-spare").is_some());
    click(cx, "floors-right");
    assert!(bounds(cx, "waiting-spare").is_none());
    click(cx, "floors-left");
    assert!(bounds(cx, "waiting-spare").is_some());
}

#[gpui_kit::test]
fn what_is_chosen_is_shown_where_it_is_drawn(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::office());
    bench.click_at(cx, 1540., 260.);
    click(cx, "spot-show");
    assert_eq!(bench.shell.read_with(cx, |s, _| s.showing()), Some(Side::Racks));
    press(cx, "secondary-shift-w");
    bench.click_at(cx, 360., 1040.);
    cx.update(|window, cx| window.click("spot-show", cx));
    settle(cx);
    assert_eq!(bench.shell.read_with(cx, |s, _| s.showing()), Some(Side::Diagram));
    let shell = bench.shell.clone();
    let chosen =
        shell.read_with(cx, |s, cx| s.project().unwrap().read(cx).session.read(cx).selection().clone());
    assert_eq!(chosen, [Id::from("phone")].into());
}

fn plan_of(doc: &Document, n: usize) -> nexmap_model::FloorPlan {
    plans::in_order(doc)[n].clone()
}

#[gpui_kit::test]
fn a_page_of_a_pdf_becomes_a_floor_with_the_scale_it_names(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, undrawn());
    let before = bench.document(cx);
    assert!(bounds(cx, "floor-plan").is_some() && bounds(cx, "floor-begin").is_some());
    drop_on(cx, PAGES);
    wait_to_see(cx, "plan-page-3");
    // Nothing is in the project before a page is chosen.
    assert_eq!(bench.document(cx), before);
    click(cx, "plan-page-1");
    wait_to_see(cx, "floor-task");
    let doc = bench.document(cx);
    let plan = plan_of(&doc, 0);
    assert_eq!(plans::name(&doc, &plan), "Ground floor", "the lowest that has no plan");
    assert!(plan.picture.is_some() && plan.metres_per_unit.is_none());
    // The scale is offered, and taken only when somebody says so.
    let floors = bench.floors(cx);
    assert_eq!(floors.read_with(cx, |f, _| f.tool()), Tool::Scale);
    click(cx, "scale-offer-0");
    let sized = plans::size_of(&plan_of(&bench.document(cx), 0)).unwrap();
    assert!((sized.0 - 21.).abs() < 0.01 && (sized.1 - 14.85).abs() < 0.01, "{sized:?}");
    assert!(bounds(cx, "floor-task").is_none());
    // The scale is one step back, and the floor another.
    bench.undo(cx);
    assert!(plan_of(&bench.document(cx), 0).metres_per_unit.is_none());
    bench.undo(cx);
    assert_eq!(bench.document(cx).floor_plans.len(), 0);
}

/// The pages of one file mostly have one scale, so that of the first is offered for the next, and
/// not taken before somebody says so.
#[gpui_kit::test]
fn the_scale_of_one_page_is_offered_for_the_next(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, undrawn());
    let take = |cx: &mut VisualTestContext, page: &'static str| {
        drop_on(cx, PAGES);
        wait_to_see(cx, "adding-close");
        if bounds(cx, "adding-new").is_some() {
            click(cx, "adding-new");
        }
        wait_to_see(cx, page);
        click(cx, page);
        wait_to_see(cx, "floor-task");
    };
    take(cx, "plan-page-1");
    assert!(bounds(cx, "scale-same-0").is_none(), "there is no other page yet");
    let floors = bench.floors(cx);
    let first = floors.read_with(cx, |f, _| f.floor().cloned().unwrap());
    let doc = bench.document(cx);
    // A scale that no page names, so it can only come from the other floor.
    let metres = 17. / doc.floor_plans.get(first.as_str()).unwrap().width;
    let session = bench.shell.read_with(cx, |s, cx| s.project().unwrap().read(cx).session.clone());
    session.update(cx, |s, cx| {
        let set = |d: &mut Document| {
            let _ = d.floor_plans.update(first.as_str(), |p| p.metres_per_unit = Some(metres));
        };
        s.attempt("Set the scale", cx, set);
    });
    settle(cx);
    take(cx, "plan-page-2");
    let second = floors.read_with(cx, |f, _| f.floor().cloned().unwrap());
    assert_ne!(first, second);
    let scale = |cx: &mut VisualTestContext| {
        bench.document(cx).floor_plans.get(second.as_str()).unwrap().metres_per_unit
    };
    assert_eq!(scale(cx), None, "nothing is taken silently");
    click(cx, "scale-same-0");
    let doc = bench.document(cx);
    let ratio = |id: &Id| {
        let plan = doc.floor_plans.get(id.as_str()).unwrap();
        plan.metres_per_unit.unwrap() * plan.picture.as_ref().unwrap().scale
    };
    assert!((ratio(&first) / ratio(&second) - 1.).abs() < 1e-6);
    assert!(bounds(cx, "floor-task").is_none());
    bench.undo(cx);
    assert_eq!(scale(cx), None);
}

#[gpui_kit::test]
fn a_scale_is_set_by_two_points_or_left_for_later(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, undrawn());
    drop_on(cx, PAGES);
    wait_to_see(cx, "plan-page-1");
    click(cx, "plan-page-1");
    wait_to_see(cx, "floor-task");
    click(cx, "task-leave");
    let floors = bench.floors(cx);
    assert_eq!(floors.read_with(cx, |f, _| f.tool()), Tool::Select);
    // The page that is in use says so.
    drop_on(cx, PAGES);
    click(cx, "adding-new");
    wait_to_see(cx, "plan-page-1");
    assert!(bounds(cx, "plan-page-1-used").is_some() && bounds(cx, "plan-page-2-used").is_none());
    press(cx, "escape");
    assert!(plan_of(&bench.document(cx), 0).metres_per_unit.is_none());
    click(cx, "floor-scale");
    // The upper wall of the large office is 13.60 long: from 22 to 294 of the 420 mm.
    let wide = plan_of(&bench.document(cx), 0).width;
    let at = |mm: f64| mm / 420. * wide;
    let end = |cx: &mut VisualTestContext| {
        let place = nexmap_model::Point { x: at(294.), y: at(22.) };
        floors.read_with(cx, |f, _| f.window_at(place))
    };
    let before = end(cx);
    bench.click_at(cx, at(22.), at(22.));
    assert!(bounds(cx, "scale-length").is_none());
    assert_eq!(end(cx), before, "the other end stays where it was aimed at");
    // The second one lands far beside it, and is drawn to where it belongs.
    bench.click_at(cx, at(250.), at(40.));
    assert!(bounds(cx, "scale-length").is_some());
    assert_eq!(end(cx), before, "and nothing moves for the length either");
    let [from, to] = [(250., 40.), (294., 22.)].map(|(x, y)| bench.at(cx, at(x), at(y)));
    drag(cx, from, to);
    // A click on it is no new measurement, and leaves the keyboard in the field.
    bench.click_at(cx, at(294.), at(22.));
    assert!(bounds(cx, "scale-length").is_some());
    type_in(cx, "a lot");
    press(cx, "enter");
    assert!(plan_of(&bench.document(cx), 0).metres_per_unit.is_none());
    // A point that was left out makes a town of it, so that is asked about once.
    press(cx, "secondary-a");
    type_in(cx, "1360");
    press(cx, "enter");
    assert!(plan_of(&bench.document(cx), 0).metres_per_unit.is_none());
    press(cx, "enter");
    assert!(plan_of(&bench.document(cx), 0).metres_per_unit.is_some(), "it may be that large");
    bench.undo(cx);
    click(cx, "floor-scale");
    bench.click_at(cx, at(22.), at(22.));
    bench.click_at(cx, at(294.), at(22.));
    type_in(cx, "13.6 m");
    press(cx, "enter");
    let sized = plans::size_of(&plan_of(&bench.document(cx), 0)).unwrap();
    assert!((sized.0 - 21.).abs() < 0.1, "{sized:?}");
    assert!(bounds(cx, "floor-task").is_none());
    assert!(!bench.words(cx).contains("leans"), "{}", bench.words(cx));
    // A wall that leans a little is offered to be made straight.
    click(cx, "floor-scale");
    bench.click_at(cx, at(22.), at(22.));
    bench.click_at(cx, at(294.), at(30.));
    type_in(cx, "13.6 m");
    press(cx, "enter");
    assert!(bench.words(cx).contains("leans by 1.7 degrees"), "{}", bench.words(cx));
    click(cx, "floor-said-then");
    assert!(bench.words(cx).contains("turned by 1.7 degrees"), "{}", bench.words(cx));
}

/// Whoever has come closer to look at a wall keeps that part in sight, and a point that is let go
/// of half way is where it was.
#[gpui_kit::test]
fn a_task_leaves_the_plan_where_it_is(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::drawn());
    let floors = bench.floors(cx);
    let start = bench.document(cx);
    let corner = |cx: &mut VisualTestContext| {
        floors.read_with(cx, |f, _| f.window_at(nexmap_model::Point { x: 110., y: 110. }))
    };
    for closer in [false, true] {
        if closer {
            press(cx, "+");
        }
        let before = corner(cx);
        for task in ["floor-straighten", "floor-scale"] {
            click(cx, task);
            // There is no strip of tools beside a task.
            assert!(bounds(cx, "floor-tools").is_none() && bounds(cx, "floor-task").is_some());
            if closer || task == "floor-straighten" {
                assert_eq!(corner(cx), before, "{task}, closer: {closer}");
            }
            press(cx, "escape");
            assert_eq!(corner(cx), before);
        }
    }
    press(cx, "f");
    click(cx, "floor-straighten");
    bench.click_at(cx, 400., 500.);
    let (from, to) = (bench.at(cx, 400., 500.), bench.at(cx, 110., 110.));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    settle(cx);
    press(cx, "escape");
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    settle(cx);
    drag(cx, from, to);
    bench.click_at(cx, 1470., 130.);
    assert!(bench.words(cx).contains("0.8 degrees"), "{}", bench.words(cx));
    bench.undo(cx);
    assert_eq!(bench.document(cx), start);
}

#[gpui_kit::test]
fn a_file_dropped_on_a_floor_is_for_that_one_or_another(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::drawn());
    let before = bench.document(cx);
    let new = tempfile::tempdir().unwrap();
    let file = new.path().join("Ground floor, new.svg");
    // The new edition says something else in its corner.
    std::fs::write(&file, samples::page(&before, "plan", "Ground floor, second edition")).unwrap();
    drop_on(cx, &file);
    assert!(bounds(cx, "adding-new").is_some());
    press(cx, "escape");
    assert!(bounds(cx, "floor-adding").is_none());
    drop_on(cx, &file);
    click(cx, "adding-under");
    let id = |doc: &Document| plan_of(doc, 0).picture.unwrap().picture_id;
    wait_for(cx, "the new picture", |cx| id(&bench.document(cx)) != id(&before));
    let after = bench.document(cx);
    // Everything on it stayed, and it lies where the one before lay.
    assert_eq!((&after.spots, &after.room_outlines), (&before.spots, &before.room_outlines));
    let corners = |doc: &Document| plans::picture_corners(doc, &plan_of(doc, 0)).unwrap();
    let near = |a: nexmap_model::Point, b: nexmap_model::Point| (a.x - b.x).hypot(a.y - b.y) < 2.;
    assert!(corners(&after).iter().zip(corners(&before)).all(|(a, b)| near(*a, b)));
    assert_eq!((after.floor_plans.len(), after.assets.len()), (1, 2));
    // Another floor from the same page shows the old one still, until somebody says otherwise.
    let floors = bench.floors(cx);
    let twice = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| floors.update(cx, |f, cx| f.another_part(cx)));
        settle(cx);
        press(cx, "escape");
    };
    twice(cx);
    let third = new.path().join("Ground floor, newer.svg");
    std::fs::write(&third, samples::page(&before, "plan", "Ground floor, third edition")).unwrap();
    drop_on(cx, &third);
    click(cx, "adding-under");
    wait_to_see(cx, "also-take");
    let ids = |doc: &Document| {
        doc.floor_plans.iter().map(|p| p.picture.clone().unwrap().picture_id).collect::<Vec<_>>()
    };
    let now = ids(&bench.document(cx));
    assert_ne!(now[0], now[1]);
    click(cx, "also-take");
    let now = ids(&bench.document(cx));
    assert!(now[0] == now[1] && now[0] != id(&after), "{}", bench.words(cx));
    bench.undo(cx);
    bench.undo(cx);
    bench.undo(cx);
    assert_eq!(bench.document(cx).floor_plans.len(), 1);

    drop_on(cx, &file);
    click(cx, "adding-new");
    wait_for(cx, "a second floor", |cx| bench.document(cx).floor_plans.len() == 2);
}

#[gpui_kit::test]
fn a_file_that_will_not_do_says_why_and_changes_nothing(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, undrawn());
    let before = bench.document(cx);
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("Broken.pdf");
    std::fs::write(&file, b"%PDF-1.7\nnot one at all").unwrap();
    drop_on(cx, &file);
    wait_to_see(cx, "adding-failed");
    assert!(bounds(cx, "adding-other").is_some());
    click(cx, "adding-close");
    assert!(bounds(cx, "floor-adding").is_none() && bounds(cx, "floor-first").is_some());
    // And one that somebody no longer wants while it is read.
    let floors = bench.floors(cx);
    floors.update_in(cx, |f, window, cx| {
        f.read_plan(PAGES.as_ref(), nexmap_app::ground::Goal::New, window, cx);
        assert!(f.is_adding());
    });
    cx.update(|window, _| window.refresh());
    press(cx, "escape");
    std::thread::sleep(std::time::Duration::from_millis(300));
    settle(cx);
    assert!(!floors.read_with(cx, |f, _| f.is_adding()));
    assert_eq!(bench.document(cx), before);
}

#[gpui_kit::test]
fn a_part_of_a_page_is_a_floor_and_the_rest_another(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, undrawn());
    drop_on(cx, PAGES);
    wait_to_see(cx, "plan-page-3");
    click(cx, "plan-page-3");
    wait_to_see(cx, "floor-task");
    // The page says 1:100, and it holds for both.
    click(cx, "scale-offer-0");
    let whole = plan_of(&bench.document(cx), 0);
    let (w, h) = (whole.width, whole.height);
    click(cx, "floor-crop");
    let (from, to) = (bench.at(cx, 0.01 * w, 0.2 * h), bench.at(cx, 0.495 * w, 0.8 * h));
    drag(cx, from, to);
    let left = plan_of(&bench.document(cx), 0);
    assert!((left.width / w - 0.485).abs() < 0.01 && (left.height / h - 0.6).abs() < 0.01);
    click(cx, "floor-another");
    let doc = bench.document(cx);
    assert_eq!((doc.floor_plans.len(), doc.assets.len()), (2, 1));
    let other = plan_of(&doc, 1);
    assert_eq!((other.metres_per_unit, other.width), (left.metres_per_unit, w));
    assert_eq!(plans::name(&doc, &other), "First floor");
    let floors = bench.floors(cx);
    assert_eq!(floors.read_with(cx, |f, _| f.tool()), Tool::Crop);
    press(cx, "escape");
    // And all of the page is there again when it is wanted.
    click(cx, &format!("floor-{}", left.id));
    click(cx, "floor-whole");
    let back = plan_of(&bench.document(cx), 0);
    assert!((back.width - w).abs() < 1. && (back.height - h).abs() < 1.);
    assert!(bounds(cx, "floor-whole").is_none());
}

#[gpui_kit::test]
fn a_picture_is_lined_up_turned_and_taken_away(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::drawn());
    let start = bench.document(cx);
    click(cx, "picture-line-up");
    // Two corners of the picture, each a little beside where it belongs.
    for (x, y) in [(150., 150.), (110., 110.), (1500., 1250.), (1470., 1290.)] {
        bench.click_at(cx, x, y);
    }
    let lined = bench.document(cx);
    assert_ne!(plan_of(&lined, 0).picture, plan_of(&start, 0).picture);
    let floors = bench.floors(cx);
    assert_eq!(floors.read_with(cx, |f, _| f.tool()), Tool::Select);
    bench.undo(cx);
    assert_eq!(bench.document(cx), start);

    click(cx, "floor-turn");
    let turned = plan_of(&bench.document(cx), 0);
    assert_eq!((turned.width, turned.height), (1485., 2100.));
    bench.undo(cx);
    click(cx, "floor-straighten");
    for (x, y) in [(110., 110.), (1470., 130.)] {
        bench.click_at(cx, x, y);
    }
    assert!(bench.words(cx).contains("0.8 degrees"), "{}", bench.words(cx));
    bench.undo(cx);

    click(cx, "picture-off");
    let bare = bench.document(cx);
    assert!(plan_of(&bare, 0).picture.is_none());
    assert_eq!((&bare.spots, &bare.room_outlines), (&start.spots, &start.room_outlines));
    assert!(bounds(cx, "picture-add").is_some());
}

#[gpui_kit::test]
fn a_plan_without_its_picture_still_works(cx: &mut TestAppContext) {
    let mut doc = samples::drawn();
    doc.assets = Default::default();
    let (bench, cx) = open(cx, doc);
    assert!(bounds(cx, "picture-missing").is_some() && bounds(cx, "picture-replace").is_some());
    bench.click_at(cx, 1590., 310.);
    assert_eq!(bench.floors(cx).read_with(cx, |f, _| f.picked().len()), 1);
}

#[gpui_kit::test]
fn a_pdf_on_the_diagram_asks_before_it_goes_to_the_floors(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, undrawn());
    press(cx, "secondary-shift-d");
    if bench.shell.read_with(cx, |s, _| s.showing()) != Some(Side::Diagram) {
        click(cx, "side-diagram");
    }
    drop_on(cx, PAGES);
    assert_eq!(bench.shell.read_with(cx, |s, _| s.showing()), Some(Side::Diagram));
    wait_to_see(cx, "take-plan");
    click(cx, "take-plan");
    assert_eq!(bench.shell.read_with(cx, |s, _| s.showing()), Some(Side::Floors));
    wait_to_see(cx, "plan-page-1");
}

#[gpui_kit::test]
fn a_plan_that_is_opened_like_a_project_starts_one(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, undrawn());
    press(cx, "secondary-s");
    press(cx, "secondary-shift-h");
    wait_for(cx, "the library", |cx| bench.shell.read_with(cx, |s, _| s.is_home()));
    let photo = bench._folder.path().join("photo.png");
    image::RgbImage::from_pixel(80, 60, image::Rgb([250; 3])).save(&photo).unwrap();
    // A photo may be of a drawing too, so both are offered, wherever it comes from.
    drop_on(cx, photo.clone());
    wait_to_see(cx, "import-instead");
    assert!(bounds(cx, "take-plan").is_some());
    bench.shell.update_in(cx, |s, window, cx| s.open_path(PAGES.into(), window, cx));
    wait_for(cx, "only the plan", |cx| {
        bounds(cx, "take-plan").is_some() && bounds(cx, "import-instead").is_none()
    });
    click(cx, "take-plan");
    wait_to_see(cx, "plan-page-1");
    let (showing, is_open) = bench.shell.read_with(cx, |s, _| (s.showing(), s.is_open()));
    assert_eq!((showing, is_open), (Some(Side::Floors), true));
}

#[gpui_kit::test]
fn a_scale_and_a_room_need_no_pointer(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, undrawn());
    drop_on(cx, PAGES);
    wait_to_see(cx, "plan-page-1");
    click(cx, "plan-page-1");
    wait_to_see(cx, "floor-task");
    let floors = bench.floors(cx);
    // The pointer is somewhere else altogether.
    cx.simulate_mouse_move(gpui_kit::point(px(4.), px(4.)), None, Modifiers::default());
    let cross = |cx: &mut VisualTestContext| floors.read_with(cx, |f, _| f.cross());
    assert_eq!(cross(cx), None);
    press(cx, "right");
    let first = cross(cx).expect("a cross");
    press(cx, "enter");
    press(cx, "shift-right shift-right shift-right shift-right enter");
    let second = cross(cx).unwrap();
    assert!(second.x > first.x + 40. && second.y == first.y, "{first:?} {second:?}");
    assert!(bounds(cx, "scale-length").is_some());
    type_in(cx, "4 m");
    press(cx, "enter");
    let plan = plan_of(&bench.document(cx), 0);
    let metres = plan.metres_per_unit.expect("a scale") * (second.x - first.x);
    assert!((metres - 4.).abs() < 0.01, "{metres}");
    assert!(bounds(cx, "floor-task").is_none());

    // A room, its last corner twice.
    press(cx, "r");
    press(cx, "down enter");
    press(cx, "shift-right shift-right shift-right enter");
    press(cx, "shift-down shift-down enter");
    press(cx, "shift-left shift-left shift-left enter");
    press(cx, "enter");
    assert!(bounds(cx, "room-naming").is_some());
    type_in(cx, "Store");
    press(cx, "enter");
    let doc = bench.document(cx);
    assert_eq!(doc.room_outlines.len(), 1);
    assert_eq!(doc.room_outlines.at(0).unwrap().corners.len(), 4);
    // Escape takes the cross away with the tool.
    press(cx, "escape");
    press(cx, "m right");
    // Coming closer goes to the cross, and the steps get smaller.
    let step = |cx: &mut VisualTestContext| {
        let from = cross(cx).unwrap();
        press(cx, "right");
        cross(cx).unwrap().x - from.x
    };
    let far = step(cx);
    let seen = |cx: &mut VisualTestContext| floors.read_with(cx, |f, _| f.window_at(f.cross().unwrap()));
    let was = seen(cx);
    press(cx, "+ + + + + + + + + + + +");
    let now = seen(cx);
    assert!((now.x - was.x).abs() < px(2.) && (now.y - was.y).abs() < px(2.), "{was:?} {now:?}");
    let near = step(cx);
    assert!(near > 0. && near < far * 0.6, "{near} of {far}");
    press(cx, "escape");
    assert_eq!((cross(cx), floors.read_with(cx, |f, _| f.tool())), (None, Tool::Select));
}

#[gpui_kit::test]
fn a_part_is_cut_out_with_the_keyboard_and_the_rest_thrown_away(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::drawn());
    let start = bench.document(cx);
    click(cx, "floor-crop");
    // From near the corner to the middle.
    press(cx, "right");
    for _ in 0..12 {
        press(cx, "shift-left shift-up");
    }
    press(cx, "enter");
    for _ in 0..8 {
        press(cx, "shift-right shift-down");
    }
    press(cx, "enter");
    let cropped = bench.document(cx);
    let (was, now) = (plan_of(&start, 0), plan_of(&cropped, 0));
    assert!(now.width < was.width * 0.95 && now.height < was.height * 0.95, "{now:?}");
    let picture = |doc: &Document| plan_of(doc, 0).picture.unwrap().picture_id;
    assert_eq!(picture(&cropped), picture(&start));
    let bytes = |doc: &Document| {
        nexmap_picture::embedded(&doc.picture_or_drawing(&picture(doc)).unwrap().href).unwrap().to_vec()
    };
    let said = |doc: &Document| String::from_utf8_lossy(&bytes(doc)).into_owned();

    // Asked first, and nothing happens when it is not wanted.
    click(cx, "floor-only");
    press(cx, "escape");
    assert_eq!(bench.document(cx), cropped);
    click(cx, "floor-only");
    click(cx, "confirm-go");
    wait_for(cx, "the cut", |cx| picture(&bench.document(cx)) != picture(&start));
    let cut = bench.document(cx);
    let page = |doc: &Document| doc.picture_or_drawing(&picture(doc)).unwrap();
    assert!(page(&cut).width < page(&start).width, "the page is smaller");
    assert!(!plan_of(&cut, 0).hides_some((page(&cut).width.into(), page(&cut).height.into())));
    // The title in the corner is words in the page, and in what is left of it there is no word.
    assert!(said(&start).contains("Ground floor") && !said(&cut).contains("Ground floor"));
    assert_eq!((plan_of(&cut, 0).width, &cut.spots), (now.width, &cropped.spots));
    settle(cx);
    assert!(bounds(cx, "floor-only").is_none() && bounds(cx, "floor-whole").is_none());
    bench.undo(cx);
    assert_eq!(bench.document(cx), cropped);
}

#[gpui_kit::test]
fn a_plan_lies_clear_of_what_a_task_says(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::drawn());
    // As large as the smallest window looks at 125 %.
    cx.simulate_resize(size(px(880.), px(600.)));
    settle(cx);
    for task in ["floor-scale", "floor-crop", "floor-straighten"] {
        if bounds(cx, task).is_none() {
            click(cx, "floors-right");
        }
        cx.update(|window, cx| window.click(task, cx));
        settle(cx);
        settle(cx);
        let card = bounds(cx, "floor-task").unwrap_or_else(|| panic!("{task}"));
        let plan = plan_of(&bench.document(cx), 0);
        let (top, end) = (bench.at(cx, 0., 0.), bench.at(cx, plan.width, plan.height));
        assert!(top.y >= card.bottom(), "{task}: {top:?} under {card:?}");
        assert!(end.y < px(600.) && end.y - top.y > px(110.), "{task}: {top:?} {end:?}");
        press(cx, "escape");
    }
}

/// The office with cables, somebody at a desk, and a second floor with one camera.
fn peopled() -> Document {
    use nexmap_model::{FloorPlan, Person, PersonKind, Point as Place, Spot};
    let mut doc = samples::cabled();
    let robin = Person::new("Robin Deskmoor", PersonKind::Person);
    doc.people.insert(Person { devices: vec!["desk-3".into()], ..robin });
    let plan = FloorPlan::new(Some("upper".into()), 2000., 1300.);
    doc.floor_plans.insert(FloorPlan {
        id: "above".into(),
        metres_per_unit: Some(0.01),
        order: Some(1.),
        ..plan
    });
    let spot = Spot::new("above".into(), device("camera-2"), Place { x: 1800., y: 200. });
    doc.spots.insert(Spot { id: "spot-camera-2".into(), ..spot });
    doc.devices.update("camera-2", |d| d.serial = Some("SN-7741".into()));
    doc
}

fn search(cx: &mut VisualTestContext, typed: &str) {
    press(cx, "secondary-f");
    type_in(cx, typed);
}

#[gpui_kit::test]
fn a_search_goes_over_all_floors_and_says_what_is_not_placed(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, peopled());
    let floors = bench.floors(cx);
    let floor = |cx: &mut VisualTestContext| floors.read_with(cx, |f, _| f.floor().unwrap().to_string());
    let picked = |cx: &mut VisualTestContext| floors.read_with(cx, |f, _| f.picked().to_vec());
    let answers = |cx: &mut VisualTestContext| floors.read_with(cx, |f, _| f.answers());
    let before = bench.document(cx);
    assert_eq!(floor(cx), "plan");

    search(cx, "camera");
    let all = answers(cx);
    let all: Vec<(&str, bool)> = all.iter().map(|(name, placed)| (name.as_str(), *placed)).collect();
    assert_eq!(all, [("Camera 1", true), ("Camera 2", true), ("Camera 3", false)]);
    // The second is on the other floor.
    press(cx, "down enter");
    assert_eq!((floor(cx).as_str(), picked(cx)), ("above", vec!["spot-camera-2".into()]));
    assert!(floors.read_with(cx, |f, _| f.shows(&"spot-camera-2".into())));
    // The keyboard stays in the field, so that the next one is one step on.
    press(cx, "up enter");
    assert_eq!((floor(cx).as_str(), picked(cx)), ("plan", vec!["spot-camera".into()]));
    press(cx, "down down enter");
    assert!(floors.read_with(cx, |f, _| f.has_hands_full()), "what is on no floor is taken up");

    // By its serial number, by who sits there, and what is in a rack by the rack.
    press(cx, "escape");
    search(cx, "7741");
    press(cx, "enter");
    assert_eq!(picked(cx), ["spot-camera-2".into()]);
    search(cx, "robin");
    press(cx, "enter");
    assert_eq!((floor(cx).as_str(), picked(cx)), ("plan", vec!["spot-desk-3".into()]));
    search(cx, "switch 1");
    press(cx, "enter");
    assert_eq!(picked(cx), ["spot-rack-1".into()]);
    search(cx, "kitchen");
    press(cx, "enter");
    assert_eq!(floors.read_with(cx, |f, _| f.chosen_room().cloned()), Some("outline-kitchen".into()));
    // Nothing of all this has changed the design.
    assert_eq!(bench.document(cx), before);
}

#[gpui_kit::test]
fn a_line_to_a_panel_leads_to_the_switch_and_back(cx: &mut TestAppContext) {
    let mut design = samples::cabled();
    let layer = design.layers.at(0).unwrap().id.clone();
    let to_desk =
        |c: &nexmap_model::RackCable| [&c.a_end, &c.b_end].iter().any(|e| e.device_id.as_str() == "desk-1");
    let cable = design.rack_cables.iter().find(|c| to_desk(c)).unwrap().id.clone();
    design.rack_cables.remove(cable.as_str());
    let line = nexmap_model::Link::new("phone".into(), "panel".into(), layer);
    design.links.insert(nexmap_model::Link { target_iface_id: Some("back-1".into()), ..line });
    let (bench, cx) = open(cx, design);
    let floors = bench.floors(cx);
    floors.update(cx, |f, cx| f.choose(vec!["spot-phone".into()], cx));
    settle(cx);
    assert_eq!(floors.read_with(cx, |f, _| f.is_joined_to()), ["Switch 1 port 7"]);
    assert!(bounds(cx, "no-cable").is_none(), "the row says which piece has none");
    click(cx, "joined-0");
    assert_eq!(floors.read_with(cx, |f, _| f.picked().to_vec()), ["spot-rack-1".into()]);
    click(cx, "floor-led-back");
    assert_eq!(floors.read_with(cx, |f, _| f.picked().to_vec()), ["spot-phone".into()]);
}

#[gpui_kit::test]
fn a_device_says_what_it_is_joined_to(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, peopled());
    let floors = bench.floors(cx);
    let joined = |cx: &mut VisualTestContext| floors.read_with(cx, |f, _| f.is_joined_to());
    let choose = |cx: &mut VisualTestContext, spot: &str| {
        floors.update(cx, |f, cx| f.choose(vec![spot.into()], cx));
        settle(cx);
    };
    choose(cx, "spot-desk-1");
    assert_eq!(joined(cx), ["Switch 1 port 7"]);
    assert!(bounds(cx, "no-cable").is_none());
    // It leads to the rack that the switch is in.
    click(cx, "joined-0");
    assert_eq!(floors.read_with(cx, |f, _| f.picked().to_vec()), ["spot-rack-1".into()]);
    // And back to the desk, once.
    click(cx, "floor-led-back");
    assert_eq!(floors.read_with(cx, |f, _| f.picked().to_vec()), ["spot-desk-1".into()]);
    choose(cx, "spot-rack-1");
    assert!(bounds(cx, "floor-led-back").is_none());
    choose(cx, "spot-phone");
    assert!(joined(cx).is_empty() && bounds(cx, "no-cable").is_some());
    choose(cx, "spot-camera");
    assert!(bounds(cx, "no-cable").is_some() && bounds(cx, "joined-0").is_some(), "a line is no cable");
    // Nobody said at which port, and the line says that under the name.
    let bare = |cx: &mut VisualTestContext, row: &str| f64::from(bounds(cx, row).unwrap().size.height) > 30.;
    assert!(!bare(cx, "joined-0"), "the switch has a port for it");
    choose(cx, "spot-ap");
    assert!(!bare(cx, "joined-0") && bare(cx, "joined-1"), "after what is by Wi-Fi");
    choose(cx, "spot-desk-1");
    assert!(!bare(cx, "joined-0"));
}

/// The office with a service on a device, and somebody in the kitchen.
fn linked() -> Document {
    use nexmap_model::{Person, PersonKind, Service, Target};
    let mut doc = peopled();
    let service = Service::new("Door log");
    doc.services.insert(Service {
        id: "log".into(),
        runs_on: vec![Target::device("desk-1".into())],
        ..service
    });
    let kim = Person::new("Kim", PersonKind::Person);
    doc.people.insert(Person { id: "kim".into(), location_id: Some("kitchen".into()), ..kim });
    doc
}

#[gpui_kit::test]
fn a_link_leads_to_the_floor_from_every_side_and_back_again(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, linked());
    let floors = bench.floors(cx);
    let shell = bench.shell.clone();
    let showing = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.showing().unwrap());
    let from = |cx: &mut VisualTestContext| shell.read_with(cx, |s, _| s.came_from());
    let picked = |cx: &mut VisualTestContext| floors.read_with(cx, |f, _| f.picked().to_vec());
    let session = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |s, cx| s.project().unwrap().read(cx).session.clone())
    };
    let where_it_stands = |cx: &mut VisualTestContext| {
        cx.dispatch_action(nexmap_app::keys::ShowOnFloor);
        settle(cx);
    };
    let session = session(cx);

    // From a device on the diagram, and back with the key. It is still chosen there.
    press(cx, "secondary-shift-d");
    session.update(cx, |s, cx| s.reveal(vec!["camera-2".into()], cx));
    settle(cx);
    assert!(from(cx).is_none(), "a side that one goes to by oneself leads nowhere back");
    click(cx, "show-on-floor");
    assert_eq!((showing(cx), picked(cx)), (Side::Floors, vec!["spot-camera-2".into()]));
    assert_eq!(from(cx), Some(Side::Diagram));
    press(cx, "secondary-shift-b");
    assert_eq!((showing(cx), from(cx)), (Side::Diagram, None));
    assert_eq!(session.read_with(cx, |s, _| s.selection().clone()), [Id::from("camera-2")].into());

    // From a rack and a room in the racks, and back with the button.
    press(cx, "secondary-shift-r");
    let racks = shell.read_with(cx, |s, _| s.racks()).unwrap();
    racks.update(cx, |r, cx| r.show_rack("rack-2".into(), cx));
    settle(cx);
    where_it_stands(cx);
    assert_eq!(picked(cx), ["spot-rack-2".into()]);
    click(cx, "go-back");
    assert_eq!(showing(cx), Side::Racks);
    racks.update(cx, |r, cx| r.go_to_room(Some("server".into()), cx));
    settle(cx);
    click(cx, "area-show-floor");
    assert_eq!(floors.read_with(cx, |f, _| f.chosen_room().cloned()), Some("outline-server".into()));
    // On from there to another side, and both steps back.
    click(cx, "room-lifelines");
    assert_eq!((showing(cx), from(cx)), (Side::Services, Some(Side::Floors)));
    let running = shell.read_with(cx, |s, _| s.running()).unwrap();
    assert!(running.read_with(cx, |r, _| r.rooms().is_some()));
    press(cx, "secondary-shift-b");
    press(cx, "secondary-shift-b");
    assert_eq!((showing(cx), from(cx)), (Side::Racks, None));

    // Back on the floor it is chosen and in sight again, whatever was chosen elsewhere.
    press(cx, "secondary-shift-w");
    cx.update(|window, cx| {
        floors.update(cx, |f, cx| {
            f.reveal(&nexmap_ground::find::Target::Thing(device("desk-1")), window, cx);
        });
    });
    settle(cx);
    click(cx, "spot-show");
    assert_eq!((showing(cx), from(cx)), (Side::Diagram, Some(Side::Floors)));
    session.update(cx, |s, cx| s.choose_only(["camera-2".into()].into(), cx));
    cx.update(|_, cx| {
        floors.update(cx, |f, cx| {
            f.choose(vec!["spot-camera-2".into()], cx);
            f.look_from((9000., 9000.), cx);
        });
    });
    press(cx, "secondary-shift-b");
    assert_eq!((showing(cx), picked(cx)), (Side::Floors, vec!["spot-desk-1".into()]));
    assert!(floors.read_with(cx, |f, _| f.shows(&"spot-desk-1".into())));
    assert_eq!(session.read_with(cx, |s, _| s.selection().clone()), [Id::from("desk-1")].into());

    // A service stands where its machine does, and somebody in their room.
    let of = |cx: &mut VisualTestContext, key: Key| {
        press(cx, "secondary-shift-m");
        running.update(cx, |r, cx| r.reveal(&key, cx));
        settle(cx);
        where_it_stands(cx);
    };
    of(cx, Key::Service("log".into()));
    assert_eq!(picked(cx), ["spot-desk-1".into()]);
    click(cx, "spot-runs");
    assert_eq!(showing(cx), Side::Services);
    of(cx, Key::Person("kim".into()));
    assert_eq!(floors.read_with(cx, |f, _| f.chosen_room().cloned()), Some("outline-kitchen".into()));
    // From the rooms of Lifelines.
    press(cx, "secondary-shift-m");
    cx.update(|window, cx| running.update(cx, |r, cx| r.go_to_rooms(window, cx)));
    settle(cx);
    click(cx, "rooms-floor");
    assert_eq!(showing(cx), Side::Floors);
    assert!(floors.read_with(cx, |f, _| f.chosen_room().is_some()));

    // What is on no floor is taken up, and nothing has changed on the way.
    press(cx, "secondary-shift-d");
    session.update(cx, |s, cx| s.reveal(vec!["screen".into()], cx));
    settle(cx);
    where_it_stands(cx);
    assert_eq!(floors.read_with(cx, |f, _| f.holding().cloned()), Some(device("screen")));
    assert!(!session.read_with(cx, |s, _| s.has_unsaved_changes()));
}

#[gpui_kit::test]
fn a_floor_is_exported_and_presented(cx: &mut TestAppContext) {
    let mut design = samples::office();
    let size = nexmap_ground::plans::Start::Sized { width: 20., height: 12. };
    let upper = nexmap_ground::plans::add(&mut design, Some(&"upper".into()), size).unwrap();
    let (bench, cx) = open(cx, design);
    let floors = bench.floors(cx);
    floors.update(cx, |f, cx| f.show_floor(&upper, cx));
    settle(cx);

    // It begins with the floor that is open, and says which is not in it.
    press(cx, "secondary-e");
    let transfer = bench.shell.read_with(cx, |s, _| s.transfer().clone());
    let window = transfer.read_with(cx, |t, _| t.export_window().cloned()).unwrap();
    let chosen = |cx: &mut VisualTestContext| {
        window.read_with(cx, |w, _| (w.choices().kind, w.choices().floor.clone()))
    };
    assert_eq!(chosen(cx), (Kind::Floor, Some(upper.clone())));
    wait_to_see(cx, "floors-left-out");
    click(cx, "export-all-floors");
    assert_eq!(chosen(cx), (Kind::Floor, None));
    assert!(bounds(cx, "floors-left-out").is_none());
    // What tells of the whole design says that they are not in it.
    window.update(cx, |w, cx| w.choose(Kind::Sheet, cx));
    settle(cx);
    click(cx, "export-floors");
    assert_eq!(chosen(cx).0, Kind::Floor);
    press(cx, "escape");
    assert!(transfer.read_with(cx, |t, _| t.export_window().is_none()));

    // The same floor comes first when it is shown to others, and the others are there too.
    press(cx, "f5");
    let shown = bench.shell.read_with(cx, |s, _| s.presentation()).unwrap();
    let step = |cx: &mut VisualTestContext| shown.read_with(cx, |p, _| p.step().cloned());
    assert_eq!(step(cx), Some(Step::Floor(upper)));
    press(cx, "left");
    assert_eq!(step(cx), Some(Step::Floor("plan".into())));
    let before = bench.document(cx);
    press(cx, "delete");
    press(cx, "escape");
    assert!(bench.shell.read_with(cx, |s, _| s.presentation()).is_none());
    assert_eq!(bench.document(cx), before);
}

/// Symbols without a line between them say nothing to somebody who sees them on the wall.
#[gpui_kit::test]
fn a_diagram_that_joins_nothing_is_shown_last(cx: &mut TestAppContext) {
    let mut design = samples::office();
    design.objects = Default::default();
    let ends: Vec<Id> = design.devices.ids().take(2).cloned().collect();
    let link = nexmap_model::Link::new(ends[0].clone(), ends[1].clone(), "".into());
    let (bench, cx) = open(cx, design);
    let steps = |cx: &mut VisualTestContext| {
        press(cx, "f5");
        let shown = bench.shell.read_with(cx, |s, _| s.presentation()).unwrap();
        let steps = shown.read_with(cx, |p, _| p.steps().to_vec());
        press(cx, "escape");
        steps
    };
    let last = steps(cx);
    assert!(last.len() > 1 && last.last() == Some(&Step::Diagram), "{last:?}");
    let session = bench.shell.read_with(cx, |s, cx| s.project().unwrap().read(cx).session.clone());
    session.update(cx, |s, cx| s.edit("Join", cx, |d| drop(d.links.insert(link))));
    settle(cx);
    let first = steps(cx);
    assert!(first.len() == last.len() && first[0] == Step::Diagram, "{first:?}");
}

#[gpui_kit::test]
fn several_things_are_chosen_with_the_keys_alone(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::office());
    let floors = bench.floors(cx);
    let picked = |cx: &mut VisualTestContext| floors.read_with(cx, |f, _| f.picked().to_vec());
    let all = bench.document(cx).spots.len();
    press(cx, "secondary-a");
    assert_eq!(picked(cx).len(), all);
    // Tab goes from one to the next and keeps them, and Enter lets go of one.
    press(cx, "tab enter");
    assert_eq!(picked(cx).len(), all - 1);
    press(cx, "enter");
    assert_eq!(picked(cx).len(), all);
    press(cx, "escape");
    assert!(picked(cx).is_empty());

    // Without Enter, Tab chooses the next instead of the last, as before.
    press(cx, "tab tab");
    let first = picked(cx);
    assert_eq!(first.len(), 1, "a room, and what stands first in it");
    press(cx, "tab");
    let second = picked(cx);
    assert!(second.len() == 1 && second != first);
    // With Enter it stays, and the next one is only added by another Enter.
    press(cx, "enter tab");
    assert_eq!(picked(cx), second);
    press(cx, "enter");
    let both = picked(cx);
    assert!(both.len() == 2 && both.starts_with(&second), "{both:?}");
    let before = bench.document(cx);
    press(cx, "right");
    let after = bench.document(cx);
    let moved: Vec<_> = after
        .spots
        .iter()
        .filter(|s| before.spots.get(s.id.as_str()) != Some(*s))
        .map(|s| s.id.clone())
        .collect();
    assert!(moved.len() == 2 && moved.iter().all(|id| both.contains(id)));
    bench.undo(cx);
    assert_eq!(bench.document(cx).spots, before.spots);
    // Past the last thing the keyboard goes on, and the choice stays.
    press(cx, &vec!["tab"; all + 1].join(" "));
    assert_eq!(picked(cx), both);

    // In a chosen room, all is what stands in it, and once more is the whole floor.
    let room = before.room_outlines.iter().next().unwrap().id.clone();
    press(cx, "escape");
    floors.update(cx, |f, cx| f.choose_room(Some(room.clone()), cx));
    settle(cx);
    press(cx, "secondary-a");
    let inside = picked(cx);
    assert!(!inside.is_empty() && inside.len() < all);
    let plan = before.room_outlines.iter().next().unwrap().floor_plan_id.clone();
    for id in &inside {
        let spot = before.spots.iter().find(|s| s.id == *id).unwrap();
        assert_eq!(before.outline_at(&plan, spot.at()).unwrap().id, room);
    }
    press(cx, "secondary-a");
    assert_eq!(picked(cx).len(), all);
}

#[gpui_kit::test]
fn several_things_are_lined_up_and_changed_together(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::office());
    let floors = bench.floors(cx);
    let picked = |cx: &mut VisualTestContext| floors.read_with(cx, |f, _| f.picked().len());
    let at = |doc: &Document, id: &str| doc.spot_of(&device(id)).map(|s| (s.x, s.y)).unwrap();
    let (from, to) = (bench.at(cx, 130., 90.), bench.at(cx, 470., 190.));
    let held = Modifiers { shift: true, ..Modifiers::default() };
    cx.simulate_mouse_down(from, MouseButton::Left, held);
    for t in [0.2, 0.6, 1.] {
        cx.simulate_mouse_move(from + (to - from) * t, MouseButton::Left, held);
        settle(cx);
    }
    cx.simulate_mouse_up(to, MouseButton::Left, held);
    settle(cx);
    assert_eq!(picked(cx), 2, "the frame takes both desks");
    let access = bench.at(cx, 740., 240.);
    cx.simulate_click(access, held);
    settle(cx);
    assert_eq!(picked(cx), 3);

    // One step each, and one undo each.
    let before = bench.document(cx);
    click(cx, "align-bottom");
    let doc = bench.document(cx);
    assert_eq!(["desk-1", "desk-2", "ap"].map(|id| at(&doc, id)), [(200., 240.), (380., 240.), (740., 240.)]);
    click(cx, "align-bottom");
    assert!(bench.words(cx).contains("lined up already"), "{}", bench.words(cx));
    click(cx, "space-across");
    assert_eq!(at(&bench.document(cx), "desk-2"), (470., 240.));
    bench.undo(cx);
    bench.undo(cx);
    assert_eq!(bench.document(cx).spots, before.spots);

    // What is written in the details goes to all of them.
    click(cx, "field-Owner");
    type_in(cx, "Facilities");
    press(cx, "enter");
    let doc = bench.document(cx);
    for id in ["desk-1", "desk-2", "ap"] {
        assert_eq!(doc.devices.get(id).unwrap().owner.as_deref(), Some("Facilities"), "{id}");
    }
    assert_eq!(doc.devices.get("desk-3").unwrap().owner, None);
    bench.undo(cx);
    assert!(bench.document(cx).devices.iter().all(|d| d.owner.is_none()));

    // Racks are lined up with them, and what is said of devices is not for racks.
    let spots = |ids: &[&str]| ids.iter().map(|id| Id::from(format!("spot-{id}"))).collect::<Vec<_>>();
    floors.update(cx, |f, cx| f.choose(spots(&["rack-1", "rack-2"]), cx));
    settle(cx);
    assert!(bounds(cx, "align-top").is_some() && bounds(cx, "field-Owner").is_none());
    // The only device among racks has its own details.
    floors.update(cx, |f, cx| f.choose(spots(&["rack-1", "rack-2", "ap"]), cx));
    settle(cx);
    assert!(bounds(cx, "align-top").is_some() && bounds(cx, "field-Name").is_some());
    let session = bench.shell.read_with(cx, |s, cx| s.project().unwrap().read(cx).session.clone());
    session.read_with(cx, |s, _| assert_eq!(*s.selection(), std::collections::HashSet::from(["ap".into()])));
    floors.update(cx, |f, cx| f.choose(spots(&["rack-1", "rack-2"]), cx));
    settle(cx);
    press(cx, "delete");
    let doc = bench.document(cx);
    assert!(doc.spot_of(&SpotThing::rack("rack-1".into())).is_none() && doc.racks.contains("rack-1"));
}

#[gpui_kit::test]
fn a_plan_is_there_from_the_first_moment_it_is_presented(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::drawn());
    let floors = bench.floors(cx);
    wait_for(cx, "the picture", |cx| floors.read_with(cx, |f, cx| f.below(cx) == Some(Look::Shown)));
    let shell = bench.shell.clone();
    let session = shell.read_with(cx, |s, cx| s.project().unwrap().read(cx).session.clone());
    cx.update(|window, cx| {
        let other = cx.new(|cx| Floors::to_show(session, window, cx));
        other.update(cx, |other, cx| {
            other.present(&"plan".into(), cx);
            assert_eq!(other.below(cx), Some(Look::Coming));
            other.begin_like(floors.read(cx));
            assert_eq!(other.below(cx), Some(Look::Shown));
        });
    });
}

/// Things on an empty floor, with rooms that a list only names.
fn listed() -> Document {
    let mut doc = Document::new("Office");
    let plan = plans::begin(&mut doc, (20., 12.)).unwrap();
    let layer = doc.layers.at(0).unwrap().id.clone();
    for (i, (id, words)) in
        [("Desk 1", "Open office"), ("Desk 2", "Open office"), ("Copier", "Copy room"), ("Phone", "")]
            .into_iter()
            .enumerate()
    {
        let x = i as f64 * 120.;
        let mut device = nexmap_model::Device::new(nexmap_model::DeviceType::EndUser, x, 0., layer.clone());
        (device.id, device.name) = (id.into(), id.into());
        device.location = (!words.is_empty()).then(|| words.into());
        doc.devices.insert(device);
        if id != "Desk 2" {
            let at = nexmap_model::Point { x: 200. + 200. * i as f64, y: 300. };
            nexmap_ground::placing::put(&mut doc, &plan, &device_of(id), at).unwrap();
        }
    }
    doc
}

fn device_of(id: &str) -> SpotThing {
    SpotThing::device(id.into())
}

#[gpui_kit::test]
fn a_drawn_room_is_the_one_that_the_list_names(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, listed());
    let floors = bench.floors(cx);
    assert_eq!(floors.read_with(cx, |f, _| f.offer_words()), None);
    press(cx, "r");
    let (from, to) = (bench.at(cx, 100., 100.), bench.at(cx, 900., 600.));
    drag(cx, from, to);
    // The rooms of the list are there to choose, with that of the most things here on top.
    assert!(bounds(cx, "room-choice-1").is_some());
    press(cx, "enter");
    let doc = bench.document(cx);
    let room = doc.locations.iter().find(|l| l.name == "Copy room" || l.name == "Open office").unwrap();
    assert_eq!(room.name, "Open office", "one thing of each stands here, and more belong to this one");
    let home = |id: &str| doc.devices.get(id).unwrap().location_id.clone();
    assert_eq!((home("Desk 1"), home("Desk 2")), (Some(room.id.clone()), Some(room.id.clone())));
    assert_eq!(home("Phone"), Some(room.id.clone()), "nothing was said about it");
    assert_eq!(home("Copier"), None);
    let asked = floors.read_with(cx, |f, _| f.offer_words()).unwrap();
    assert!(asked.contains("Copier stands in Open office") && asked.contains("Copy room"), "{asked}");
    // What else belongs there is one press away, and the room with all that was written is one step.
    click(cx, "floor-said-then");
    assert_eq!(bench.document(cx).spots.len(), 4);
    bench.undo(cx);
    bench.undo(cx);
    let doc = bench.document(cx);
    assert_eq!(
        (doc.room_outlines.len(), doc.locations.iter().filter(|l| l.name == "Open office").count()),
        (0, 0)
    );
    assert!(doc.devices.iter().all(|d| d.location_id.is_none()));
}

/// A rack that is added here is a real one: it asks how high, and is in Racks.
#[gpui_kit::test]
fn a_rack_is_added_where_it_stands_and_is_in_racks(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::office());
    let floors = bench.floors(cx);
    let before = bench.document(cx);
    press(cx, "a");
    type_in(cx, "rack");
    press(cx, "enter");
    assert!(bounds(cx, "floor-kinds").is_some(), "it asks how high");
    assert_eq!(bench.document(cx), before);
    type_in(cx, "wall 12");
    press(cx, "enter");
    let held = floors.read_with(cx, |f, _| f.in_hand().unwrap());
    let kitchen = nexmap_ground::shape::middle(before.room_outlines.get("outline-kitchen").unwrap());
    bench.click_at(cx, kitchen.x, kitchen.y);
    press(cx, "escape");
    let doc = bench.document(cx);
    assert_eq!((doc.racks.len(), doc.devices.len()), (before.racks.len() + 1, before.devices.len()));
    let new = doc.racks.iter().find(|r| !before.racks.contains(r.id.as_str())).unwrap();
    assert_eq!(
        (&new.name, new.ru_height, new.location_id.as_ref().map(Id::as_str)),
        (&held, 12, Some("kitchen"))
    );
    assert!(before.racks.iter().all(|r| r.name != new.name));
    let spot = doc.spot_of(&SpotThing::rack(new.id.clone())).unwrap();
    assert!((spot.x - kitchen.x).abs() < 5. && (spot.y - kitchen.y).abs() < 5., "{spot:?}");
    assert!(bench.words(cx).contains("in Racks as well"), "{}", bench.words(cx));
    // A number is the height, and not a part of the width.
    press(cx, "a");
    type_in(cx, "rack");
    press(cx, "enter");
    type_in(cx, "9");
    press(cx, "enter");
    bench.click_at(cx, kitchen.x, kitchen.y);
    press(cx, "escape");
    assert_eq!(bench.document(cx).racks.iter().filter(|r| r.ru_height == 9).count(), 1);
    bench.undo(cx);
    press(cx, "a");
    type_in(cx, "rack");
    press(cx, "enter");
    type_in(cx, "wall 12");
    press(cx, "enter");
    press(cx, "enter");
    press(cx, "escape");
    bench.undo(cx);
    assert_eq!(bench.document(cx), doc);
    press(cx, "a");
    type_in(cx, "rack");
    press(cx, "enter");
    press(cx, "enter");
    press(cx, "enter");
    press(cx, "escape");
    // Another is as high, and with the usual one a second Enter is enough.
    click(cx, "floor-said-then");
    press(cx, "enter");
    press(cx, "escape");
    press(cx, "a");
    press(cx, "enter");
    press(cx, "enter");
    press(cx, "enter");
    press(cx, "escape");
    let doc = bench.document(cx);
    let high = doc.racks.iter().filter(|r| r.ru_height == 12 && !before.racks.contains(r.id.as_str()));
    assert_eq!(high.count(), 4);
    for _ in 0..4 {
        bench.undo(cx);
    }
    assert_eq!(bench.document(cx), before, "one step for each");
}

#[gpui_kit::test]
fn gear_goes_into_a_rack_right_on_the_plan(cx: &mut TestAppContext) {
    let (bench, cx) = open(cx, samples::office());
    let before = bench.document(cx);
    let spot = before.spot_of(&SpotThing::rack("rack-1".into())).unwrap().at();
    bench.click_at(cx, spot.x, spot.y);
    click(cx, "rack-fill");
    type_in(cx, "24-port switch");
    press(cx, "enter");
    let held = |doc: &Document| {
        doc.devices.iter().filter(|d| d.rack_id.as_ref().is_some_and(|r| r.as_str() == "rack-1")).count()
    };
    let had = held(&before);
    let doc = bench.document(cx);
    assert_eq!(held(&doc), had + 1);
    let new = doc.devices.iter().find(|d| !before.devices.contains(d.id.as_str())).unwrap();
    let rack = doc.racks.get("rack-1").unwrap();
    assert!(new.ru.unwrap() > rack.ru_height / 2, "as high as there is room: {:?}", new.ru);
    assert!(bench.words(cx).contains(&format!("{} is in Rack 1 now", new.name)), "{}", bench.words(cx));
    click(cx, "floor-said-then");
    assert_eq!(held(&bench.document(cx)), had + 2);
    bench.undo(cx);
    bench.undo(cx);
    assert_eq!(bench.document(cx), before);
}

#[gpui_kit::test]
fn a_device_is_added_where_it_stands(cx: &mut TestAppContext) {
    let mut design = Document::new("School");
    plans::begin(&mut design, (20., 12.)).unwrap();
    let (bench, cx) = open(cx, design);
    let floors = bench.floors(cx);
    // The first of all is a button in the empty list.
    click(cx, "floor-device");
    assert!(bounds(cx, "floor-kinds").is_some());
    press(cx, "enter");
    let held = floors.read_with(cx, |f, _| f.in_hand().unwrap());
    assert_eq!(bench.document(cx).devices.len(), 0, "it is only in the hand");
    bench.click_at(cx, 300., 300.);
    bench.click_at(cx, 700., 300.);
    press(cx, "escape");
    bench.click_at(cx, 1100., 300.);
    let doc = bench.document(cx);
    assert_eq!((doc.devices.len(), doc.spots.len()), (2, 2));
    let first = doc.devices.at(0).unwrap();
    assert_eq!((&first.name, &first.device_type), (&held, &nexmap_model::DeviceType::AccessPoint));
    assert_ne!(first.name, doc.devices.at(1).unwrap().name);
    assert!(!first.bounds().intersects(&doc.devices.at(1).unwrap().bounds()), "each has its place there too");
    bench.undo(cx);
    assert_eq!(bench.document(cx).devices.len(), 1, "one step for each");
    // Twice on the plan: right there, and only one.
    let at = bench.at(cx, 1000., 700.);
    cx.simulate_event(gpui_kit::MouseDownEvent {
        position: at,
        button: MouseButton::Left,
        modifiers: Modifiers::default(),
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_event(gpui_kit::MouseUpEvent {
        position: at,
        button: MouseButton::Left,
        modifiers: Modifiers::default(),
        click_count: 2,
    });
    settle(cx);
    type_in(cx, "printer");
    press(cx, "enter");
    let doc = bench.document(cx);
    let printer = doc.devices.iter().find(|d| d.device_type == nexmap_model::DeviceType::Printer).unwrap();
    let spot = doc.spot_of(&SpotThing::device(printer.id.clone())).unwrap();
    assert!((spot.x - 1000.).abs() < 5. && (spot.y - 700.).abs() < 5., "{spot:?}");
    assert_eq!(floors.read_with(cx, |f, _| f.in_hand()), None);
    click(cx, "floor-said-then");
    assert!(floors.read_with(cx, |f, _| f.in_hand()).is_some(), "and another");
    // With the keyboard alone.
    press(cx, "escape");
    press(cx, "a");
    type_in(cx, "camera");
    press(cx, "enter");
    press(cx, "right");
    press(cx, "enter");
    press(cx, "enter");
    press(cx, "escape");
    let cameras =
        |d: &Document| d.devices.iter().filter(|d| d.device_type == nexmap_model::DeviceType::Camera).count();
    assert_eq!(cameras(&bench.document(cx)), 2);
}

#[gpui_kit::test]
fn a_rack_taken_to_another_room_says_which_lengths_went(cx: &mut TestAppContext) {
    let mut doc = samples::office();
    let gear = |doc: &mut Document, rack: &str| {
        let (gear, slot) =
            (nexmap_rack::catalogue::gear("sw-24").unwrap(), nexmap_rack::placement::Slot::new(5, 1));
        let id = nexmap_rack::placement::mount_new(doc, gear, rack, &slot).unwrap();
        let port = doc.devices.get(id.as_str()).unwrap().interfaces[0].id.clone();
        nexmap_model::PortRef { device_id: id, iface_id: port }
    };
    let (from, to) = (gear(&mut doc, "rack-1"), gear(&mut doc, "rack-2"));
    let unit = nexmap_engine::LengthUnit::Metres;
    let cable = nexmap_rack::cabling::connect(&mut doc, from, to, "#2563eb", unit).unwrap();
    let (bench, cx) = open(cx, doc);
    let length =
        |cx: &mut VisualTestContext| bench.document(cx).rack_cables.get(cable.as_str()).unwrap().length_ft;
    let (from, to) = (bench.at(cx, 1660., 260.), bench.at(cx, 1600., 1000.));
    drag(cx, from, to);
    let floors = bench.floors(cx);
    assert!(floors.read_with(cx, |f, _| f.offer_words()).is_some() && length(cx).is_some());
    floors.update(cx, |f, cx| f.take_offer(cx));
    settle(cx);
    assert_eq!(length(cx), None);
    assert_eq!(
        bench.words(cx),
        "Rack 2 is in Kitchen now. 1 cable now runs between rooms, so its length is not known."
    );
    bench.undo(cx);
    assert!(length(cx).is_some());
    assert_eq!(bench.words(cx), "Taken back: Set room.");
}

/// A cabinet is chosen with what is in it. What goes for both says so, and nothing is passed over.
#[gpui_kit::test]
fn changing_all_takes_what_is_in_a_chosen_cabinet_along(cx: &mut TestAppContext) {
    let mut design = samples::office();
    design.devices.ids().cloned().collect::<Vec<Id>>().iter().for_each(|id| {
        design.devices.update(id.as_str(), |d| d.status = None);
    });
    let racks: Vec<Id> = design.spots.iter().map(|s| s.what.id.clone()).collect();
    let inside: Vec<Id> = design
        .devices
        .iter()
        .filter(|d| d.rack_id.as_ref().is_some_and(|r| racks.contains(r)))
        .map(|d| d.id.clone())
        .collect();
    assert!(!inside.is_empty());
    let (bench, cx) = open(cx, design);
    press(cx, "secondary-a");
    assert!(bounds(cx, "change-inside").is_some());
    cx.update(|window, cx| window.click("status", cx));
    settle(cx);
    press(cx, "down down enter");
    let after = bench.document(cx);
    let planned =
        |id: &Id| after.devices.get(id.as_str()).unwrap().status == Some(nexmap_model::Lifecycle::Planned);
    assert!(inside.iter().all(planned));
    assert!(after.spots.iter().filter(|s| !racks.contains(&s.what.id)).all(|s| planned(&s.what.id)));
    bench.undo(cx);
    assert!(bench.document(cx).devices.iter().all(|d| d.status.is_none()), "one step");
}
