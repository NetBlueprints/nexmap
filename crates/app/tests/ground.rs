//! Where things stand on the floors, with real key and pointer events, over a library on disk.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Bounds, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext,
    VisualTestContext, component::Root, px, size, test::TestWindowExt as _,
};
use nexmap_app::{
    editor,
    ground::{Floors, Tool},
    home, rack,
    shell::{self, Shell, Side, Then},
    store::Store,
    transfer,
};
use nexmap_ground::{plans, samples};
use nexmap_library::{Library, NewProject, Places};
use nexmap_model::{Document, Id, SpotThing};
use serde_json::json;

struct Bench {
    shell: Entity<Shell>,
    _folder: tempfile::TempDir,
}

/// Opens a design as somebody finds it in their library, on the floors.
fn open(cx: &mut TestAppContext, design: Document) -> (Bench, &mut VisualTestContext) {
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
    assert_eq!(place.name, "Archive", "the one that is on this floor");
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
    for (x, y) in [(200., 200.), (900., 200.), (900., 700.), (500., 900.)] {
        bench.click_at(cx, x, y);
    }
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
    click(cx, "rack-open");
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
