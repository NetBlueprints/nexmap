//! Areas and walls in the rack designer, with real pointer and key events.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Entity, Focusable as _, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels,
    Point as ScreenPoint, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px, size,
};
use nexmap_app::{
    editor::Session,
    rack::{RackDesigner, RackEvent, Schedule},
};
use nexmap_engine::LengthUnit;
use nexmap_model::{Document, Id, Location, LocationKind, Point, PostType, Rack};
use nexmap_rack::{
    areas, cabling::connect, catalogue::gear, mounting, placement::Slot, placement::mount_new,
};

type View = Entity<RackDesigner>;
type Events = Rc<RefCell<Vec<RackEvent>>>;

fn mount(document: &mut Document, rack: &str, name: &str, key: &str, ru: i32) -> Id {
    let made = mount_new(document, gear(key).unwrap(), rack, &Slot::new(ru, 1)).unwrap();
    document.devices.update(made.as_str(), |d| d.name = name.into());
    made
}

/// Racks a and b in the server room, w on the wall at reception, and x nowhere. A cable
/// joins a and b.
fn office() -> Document {
    let mut d = Document::new("Test");
    for (id, name) in [("server", "Server room"), ("reception", "Reception")] {
        d.locations.insert(Location { id: id.into(), ..Location::new(name, LocationKind::Room) });
    }
    let racks = [
        ("a", 24, Some("server"), None),
        ("b", 24, Some("server"), None),
        ("w", 6, Some("reception"), Some(PostType::Wall)),
        ("x", 12, None, None),
    ];
    for (i, (id, height, place, posts)) in racks.into_iter().enumerate() {
        d.racks.insert(Rack {
            id: id.into(),
            order: Some(i as f64),
            location_id: place.map(Into::into),
            post_type: posts,
            ..Rack::new(id, height)
        });
    }
    let (one, two) = (mount(&mut d, "a", "sw-a", "sw-24", 10), mount(&mut d, "b", "sw-b", "sw-24", 10));
    mount(&mut d, "w", "sw-w", "sw-8", 5);
    let port = |d: &Document, id: &Id| nexmap_model::PortRef {
        device_id: id.clone(),
        iface_id: d.devices.get(id.as_str()).unwrap().interfaces[0].id.clone(),
    };
    let (from, to) = (port(&d, &one), port(&d, &two));
    connect(&mut d, from, to, "#2563eb", LengthUnit::Metres).unwrap();
    d
}

fn open(
    document: Document,
    cx: &mut TestAppContext,
) -> (Entity<Session>, View, Events, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::rack::init(cx);
        cx.set_reduce_motion(true);
    });
    let session = cx.new(|_| Session::new(document));
    let shared = session.clone();
    let (view, cx) = cx.add_window_view(|window, cx| RackDesigner::new(shared, window, cx));
    cx.simulate_resize(size(px(1440.), px(900.)));
    let events = Events::default();
    let heard = events.clone();
    cx.update(|window, cx| {
        cx.subscribe(&view, move |_, event: &RackEvent, _| heard.borrow_mut().push(event.clone())).detach();
        view.focus_handle(cx).focus(window, cx);
    });
    settle(cx);
    (session, view, events, cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..2 {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
    }
    cx.run_until_parked();
}

fn at(view: &View, p: Point, cx: &mut VisualTestContext) -> ScreenPoint<Pixels> {
    view.read_with(cx, |v, _| v.window_point(p))
}

fn plate(view: &View, rack: &str, cx: &mut VisualTestContext) -> ScreenPoint<Pixels> {
    let p = view.read_with(cx, |v, _| v.plate_point(rack)).unwrap();
    at(view, p, cx)
}

fn head(view: &View, area: Option<&str>, cx: &mut VisualTestContext) -> ScreenPoint<Pixels> {
    let p = view.read_with(cx, |v, _| v.area_point(area)).unwrap();
    at(view, p, cx)
}

fn drag(cx: &mut VisualTestContext, from: ScreenPoint<Pixels>, to: ScreenPoint<Pixels>) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for step in 1..=8 {
        let t = step as f32 / 8.;
        let at = point(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
    }
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    settle(cx);
}

fn click(cx: &mut VisualTestContext, at: ScreenPoint<Pixels>, times: usize) {
    for click_count in 1..=times {
        let (position, button, modifiers) = (at, MouseButton::Left, Modifiers::default());
        cx.simulate_event(MouseDownEvent { position, button, modifiers, click_count, first_mouse: false });
        cx.simulate_event(MouseUpEvent { position, button, modifiers, click_count });
    }
    settle(cx);
}

fn press(cx: &mut VisualTestContext, id: &'static str) {
    let bounds = cx.debug_bounds(id).unwrap_or_else(|| panic!("no {id}"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
}

fn row(session: &Entity<Session>, cx: &mut VisualTestContext) -> Vec<(String, String)> {
    session.read_with(cx, |s, _| {
        areas::area_rows(s.document())
            .into_iter()
            .map(|r| (r.name, r.racks.iter().map(|id| id.as_str()).collect::<Vec<_>>().join(" ")))
            .collect()
    })
}

fn is_row(session: &Entity<Session>, wanted: &[(&str, &str)], cx: &mut VisualTestContext) {
    let found = row(session, cx);
    let found: Vec<_> = found.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    assert_eq!(found, wanted);
}

const ADD: &str = "Add a rack to this room";
const MORE: &str = "More for this room";

/// Presses one of the buttons in the head of a room.
fn use_tool(view: &View, room: &str, tool: &str, cx: &mut VisualTestContext) {
    let at = view.read_with(cx, |v, _| v.room_tool(Some(room), tool));
    click(cx, at.unwrap_or_else(|| panic!("no {tool} on {room}")), 1);
}

/// Looks at one room, and leaves it chosen.
fn look_alone(view: &View, room: &str, cx: &mut VisualTestContext) {
    let name = head(view, Some(room), cx);
    click(cx, name, 1);
    keys(cx, "g");
}

fn keys(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn document(session: &Entity<Session>, cx: &mut VisualTestContext) -> Document {
    session.read_with(cx, |s, _| s.document().clone())
}

/// The design as it is after it was saved, closed and opened again.
fn reopened(session: &Entity<Session>, cx: &mut VisualTestContext) -> Document {
    let text = nexmap_model::to_json(&document(session, cx)).unwrap();
    nexmap_model::load(text.as_bytes()).unwrap().document
}

/// Everything here is undone in one step, comes back, and is the same once it is reopened.
fn is_one_step(session: &Entity<Session>, before: &Document, cx: &mut VisualTestContext) {
    let after = document(session, cx);
    assert!(after != *before, "nothing changed");
    assert!(reopened(session, cx) == after, "saved and opened again");
    keys(cx, "secondary-z");
    assert!(document(session, cx) == *before, "one undo takes it all back");
    keys(cx, "secondary-shift-z");
    assert!(document(session, cx) == after, "and redo brings it back");
}

fn with_spare() -> Document {
    let mut d = office();
    d.locations.insert(Location { id: "spare".into(), ..Location::new("Spare", LocationKind::Room) });
    d
}

#[gpui_kit::test]
fn the_wheel_takes_the_hint_along_and_the_name_of_a_room_lies_on_its_racks(cx: &mut TestAppContext) {
    let (_, view, _, cx) = open(office(), cx);
    let gear = at(&view, view.read_with(cx, |v, _| v.unit_point("a", 10)).unwrap(), cx);
    cx.simulate_mouse_move(gear, None, Modifiers::default());
    settle(cx);
    assert!(cx.debug_bounds("rack-tip").is_some());
    let wheel = |cx: &mut VisualTestContext, at, by: f32, control| {
        let modifiers = Modifiers { control, ..Modifiers::default() };
        let delta = ScrollDelta::Pixels(point(px(0.), px(by)));
        cx.simulate_event(ScrollEvent { position: at, delta, modifiers, ..Default::default() });
        settle(cx);
    };
    wheel(cx, gear, 3000., false);
    assert!(cx.debug_bounds("rack-tip").is_none(), "no gear is under the pointer any more");
    wheel(cx, gear, -3000., false);
    assert!(cx.debug_bounds("rack-tip").is_some());
    // So close that the racks are taller than the stage. The name stays, and can be pressed.
    for _ in 0..4 {
        wheel(cx, gear, 200., true);
    }
    let name = head(&view, Some("server"), cx);
    let on_rack = point(plate(&view, "a", cx).x, name.y);
    assert!(on_rack.y > plate(&view, "a", cx).y, "the rack goes on above it");
    click(cx, on_rack, 1);
    let chosen = view.read_with(cx, |v, _| v.chosen_area().cloned());
    assert_eq!(chosen, Some(Some("server".into())));
}

#[gpui_kit::test]
fn a_rack_is_dragged_into_an_area_and_its_estimate_goes(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(office(), cx);
    is_row(&session, &[("Server room", "a b"), ("Reception", "w"), ("No room yet", "x")], cx);
    let length = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.document().rack_cables.at(0).unwrap().length_ft)
    };
    assert!(length(cx).is_some());

    let (from, to) = (plate(&view, "b", cx), plate(&view, "w", cx));
    drag(cx, from, point(to.x + px(40.), to.y));
    is_row(&session, &[("Server room", "a"), ("Reception", "w b"), ("No room yet", "x")], cx);
    assert_eq!(length(cx), None, "nobody can estimate it any more");
    let said = view.read_with(cx, |v, _| v.notice_words()).unwrap();
    assert_eq!(said.matches("so its length is not known").count(), 1, "{said}");
    // It is one step, length and all.
    cx.simulate_keystrokes("secondary-z");
    settle(cx);
    is_row(&session, &[("Server room", "a b"), ("Reception", "w"), ("No room yet", "x")], cx);
    assert!(length(cx).is_some());

    // In front of the rack it is dropped before, and out of any area.
    let (from, to) = (plate(&view, "x", cx), plate(&view, "a", cx));
    drag(cx, from, point(to.x - px(20.), to.y));
    is_row(&session, &[("Server room", "x a b"), ("Reception", "w")], cx);
}

#[gpui_kit::test]
fn a_rack_let_go_where_it_was_changes_nothing(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(office(), cx);
    let before = session.read_with(cx, |s, _| s.document().clone());
    let from = plate(&view, "a", cx);
    drag(cx, from, point(from.x + px(12.), from.y + px(12.)));
    session.read_with(cx, |s, _| assert!(*s.document() == before && s.editor().undo_label().is_none()));
    // Escape calls a drag off.
    let to = plate(&view, "w", cx);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    settle(cx);
    session.read_with(cx, |s, _| assert!(*s.document() == before));
}

#[gpui_kit::test]
fn a_whole_area_is_dragged_past_another(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(office(), cx);
    let (from, to) = (head(&view, Some("reception"), cx), head(&view, Some("server"), cx));
    drag(cx, from, point(to.x - px(20.), to.y));
    is_row(&session, &[("Reception", "w"), ("Server room", "a b"), ("No room yet", "x")], cx);
}

#[gpui_kit::test]
fn an_area_is_closed_opened_and_looked_at_alone(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(office(), cx);
    let before = session.read_with(cx, |s, _| s.document().clone());
    let shows = |rack: &str, cx: &mut VisualTestContext| {
        let rack = rack.to_owned();
        view.read_with(cx, |v, _| v.plate_point(&rack).is_some())
    };
    let name = head(&view, Some("server"), cx);
    // The mark before the name.
    click(cx, point(name.x - px(48.), name.y), 1);
    assert!(!shows("a", cx) && shows("w", cx));
    // Going to a rack in a closed area opens it.
    view.update(cx, |v, cx| v.show_rack("b".into(), cx));
    settle(cx);
    assert!(shows("a", cx));

    look_alone(&view, "reception", cx);
    let alone = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.area_in_view().cloned());
    assert_eq!(alone(cx), Some(Some("reception".into())));
    assert_eq!(view.read_with(cx, |v, _| v.current_rack().cloned()), Some("w".into()));
    let name = head(&view, Some("reception"), cx);
    click(cx, name, 1);
    // Escape first lets go of what is chosen, then shows all again.
    cx.simulate_keystrokes("escape escape");
    settle(cx);
    assert_eq!(alone(cx), None);
    cx.simulate_keystrokes("g");
    assert_eq!(alone(cx), Some(Some("reception".into())));
    cx.simulate_keystrokes("g t");
    settle(cx);
    assert!(!shows("w", cx));
    // All of it is a way of looking. The design is as it was.
    session.read_with(cx, |s, _| assert!(*s.document() == before));
}

#[gpui_kit::test]
fn the_overview_has_a_card_for_each_area(cx: &mut TestAppContext) {
    let (_, view, _, cx) = open(office(), cx);
    cx.simulate_keystrokes("o");
    settle(cx);
    assert!(cx.debug_bounds("overview-No room yet").is_some());
    press(cx, "overview-Reception");
    view.read_with(cx, |v, _| assert_eq!(v.area_in_view(), Some(&Some("reception".into()))));
    assert!(cx.debug_bounds("overview-Reception").is_none());
}

#[gpui_kit::test]
fn a_new_area_is_made_with_the_keyboard_alone(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(office(), cx);
    view.update(cx, |v, cx| v.show_rack("x".into(), cx));
    settle(cx);
    cx.simulate_keystrokes("shift-g");
    settle(cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    is_row(&session, &[("Server room", "a b"), ("Reception", "w"), ("No room yet", "x")], cx);
    cx.simulate_input("Warehouse");
    cx.simulate_keystrokes("enter");
    settle(cx);
    is_row(&session, &[("Server room", "a b"), ("Reception", "w"), ("Warehouse", "x")], cx);
    session.read_with(cx, |s, _| {
        assert_eq!(s.editor().undo_label(), Some("New room"));
        let made = s.document().locations.iter().find(|l| l.name == "Warehouse").unwrap();
        assert_eq!((&made.kind, &made.parent_id, &made.color), (&LocationKind::Room, &None, &None));
    });
}

#[gpui_kit::test]
fn an_empty_area_waits_for_a_rack(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(office(), cx);
    cx.update(|window, cx| view.update(cx, |v, cx| v.open_new_area(window, cx)));
    settle(cx);
    cx.simulate_input("Loading bay");
    cx.simulate_keystrokes("enter");
    settle(cx);
    let id = session.read_with(cx, |s, _| {
        s.document().locations.iter().find(|l| l.name == "Loading bay").unwrap().id.to_string()
    });
    // Brings the end of the row into view.
    view.update(cx, |v, cx| v.show_rack("x".into(), cx));
    settle(cx);
    let (from, to) = (plate(&view, "x", cx), head(&view, Some(&id), cx));
    drag(cx, from, point(to.x, to.y + px(200.)));
    is_row(&session, &[("Server room", "a b"), ("Reception", "w"), ("Loading bay", "x")], cx);
}

#[gpui_kit::test]
fn floor_or_wall_is_one_press_and_the_height_is_typed(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(office(), cx);
    view.update(cx, |v, cx| v.show_rack("x".into(), cx));
    settle(cx);
    let rack = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.document().racks.get("x").unwrap().clone())
    };
    let low = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.unit_point("x", 1)).unwrap().y;
    let floor = low(cx);
    press(cx, "rack-stands-On a wall");
    assert_eq!((rack(cx).post_type, rack(cx).floor_mm), (Some(PostType::Wall), None));
    let up = floor - low(cx);
    assert!((up - mounting::lift(&rack(cx))).abs() < 1., "it hangs {up} mm higher");
    press(cx, "rack-built-Swings out");
    assert_eq!(rack(cx).post_type, Some(PostType::WallSwing));

    let type_height = |text: &str, cx: &mut VisualTestContext| {
        let text = text.to_owned();
        cx.update(|window, cx| view.update(cx, |v, cx| v.type_height(&text, window, cx)));
        settle(cx);
    };
    type_height("900", cx);
    assert_eq!(rack(cx).floor_mm, Some(900.));
    type_height("90000", cx);
    assert_eq!(rack(cx).floor_mm, Some(900.), "higher than any ceiling");
    type_height("", cx);
    assert_eq!(rack(cx).floor_mm, None);
    type_height("1200", cx);
    press(cx, "rack-stands-On the floor");
    assert_eq!((rack(cx).post_type, rack(cx).floor_mm), (Some(PostType::FourPost), None));
}

#[gpui_kit::test]
fn gear_goes_into_a_wall_rack_in_the_flat_view_and_in_3d(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(office(), cx);
    let placed = |ru: i32, cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| {
            let mut all = s.document().devices.iter();
            all.any(|d| d.rack_id.as_ref().is_some_and(|r| r.as_str() == "w") && d.ru == Some(ru))
        })
    };
    for (ru, room) in [(3, false), (2, true)] {
        view.update(cx, |v, cx| v.show_in_3d(room, cx));
        settle(cx);
        view.update(cx, |v, cx| v.pick_gear("sw-4", cx));
        let spot = view.read_with(cx, |v, _| v.unit_point("w", ru)).unwrap();
        let spot = at(&view, spot, cx);
        cx.simulate_mouse_move(spot, None, Modifiers::default());
        cx.simulate_click(spot, Modifiers::default());
        settle(cx);
        assert!(placed(ru, cx), "U{ru}, in 3D: {room}");
    }
}

#[gpui_kit::test]
fn a_cable_between_areas_asks_for_its_length(cx: &mut TestAppContext) {
    let (session, view, events, cx) = open(office(), cx);
    let port = |name: &str, index: usize, cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| {
            let d = s.document().devices.iter().find(|d| d.name == name).unwrap();
            nexmap_model::PortRef { device_id: d.id.clone(), iface_id: d.interfaces[index].id.clone() }
        })
    };
    let (from, to) = (port("sw-a", 3, cx), port("sw-w", 3, cx));
    let cable = view.update(cx, |v, cx| v.connect(from, to, cx)).unwrap();
    settle(cx);
    let length = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.document().rack_cables.get(cable.as_str()).unwrap().length_ft)
    };
    assert_eq!(length(cx), None);
    view.update(cx, |v, cx| v.estimate_lengths(cx));
    settle(cx);
    assert_eq!(length(cx), None, "an estimate would be a guess");
    view.update(cx, |v, cx| v.show_schedule(Some(Schedule::Between), cx));
    settle(cx);
    let words = view.read_with(cx, |v, _| v.schedule_words());
    assert_eq!(words.len(), 1);
    assert!(words[0].contains("Server room") && words[0].contains("Reception"), "{words:?}");
    assert!(words[0].ends_with("not known"), "{words:?}");
    assert!(events.borrow().is_empty());
}

#[gpui_kit::test]
fn an_older_design_is_shown_and_left_as_it_is(cx: &mut TestAppContext) {
    let mut design = office();
    design.locations.retain(|_| false);
    for id in ["a", "b", "w"] {
        design.racks.update(id, |r| r.location_id = None);
    }
    let before = design.clone();
    let (session, view, _, cx) = open(design, cx);
    // A wall cabinet hangs at once, and there are no areas to speak of.
    let (floor, wall) =
        view.read_with(cx, |v, _| (v.unit_point("a", 1).unwrap().y, v.unit_point("w", 1).unwrap().y));
    assert!(floor - wall > 1000.);
    assert!(view.read_with(cx, |v, _| v.area_point(None).is_none()));
    for keys in ["g", "t", "o", "o", "3", "3", "f", "v", "v"] {
        cx.simulate_keystrokes(keys);
        settle(cx);
    }
    session.read_with(cx, |s, _| assert!(*s.document() == before && s.editor().undo_label().is_none()));
}

#[gpui_kit::test]
fn an_empty_room_stays_until_it_is_deleted(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(with_spare(), cx);
    let there = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.area_point(Some("spare")).is_some());
    assert!(there(cx), "it shows in a design that was just opened");
    let before = document(&session, cx);
    let name = head(&view, Some("spare"), cx);
    click(cx, name, 1);
    keys(cx, "delete");
    assert!(!there(cx), "there was nothing in it to ask about");
    is_one_step(&session, &before, cx);
    // The last rack leaves another empty, and that stays too.
    view.update(cx, |v, cx| v.show_rack("w".into(), cx));
    settle(cx);
    let plate = plate(&view, "w", cx);
    click(cx, plate, 1);
    keys(cx, "delete");
    is_row(&session, &[("Server room", "a b"), ("Reception", ""), ("No room yet", "x")], cx);
    assert!(view.read_with(cx, |v, _| v.area_point(Some("reception")).is_some()));
}

#[gpui_kit::test]
fn what_was_said_of_a_change_goes_when_it_is_undone(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(with_spare(), cx);
    let name = head(&view, Some("server"), cx);
    click(cx, name, 1);
    keys(cx, "delete enter");
    let after_one = document(&session, cx);
    let name = head(&view, Some("spare"), cx);
    click(cx, name, 1);
    keys(cx, "delete");
    assert!(cx.debug_bounds("rack-notice-undo").is_some());
    keys(cx, "secondary-z");
    assert!(cx.debug_bounds("rack-notice-undo").is_none(), "it would undo the step before");
    assert!(document(&session, cx) == after_one);
}

#[gpui_kit::test]
fn a_room_is_deleted_and_its_racks_stay_move_or_go(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(office(), cx);
    // High enough for the last button beside a room.
    cx.simulate_resize(size(px(1440.), px(1000.)));
    settle(cx);
    let before = document(&session, cx);
    // Up from the top of the menu is its last line, which deletes.
    use_tool(&view, "server", MORE, cx);
    assert!(view.read_with(cx, |v, _| v.has_menu()));
    keys(cx, "up enter");
    assert!(cx.debug_bounds("room-fate-0").is_some(), "it asks what happens to the racks");
    keys(cx, "enter");
    is_row(&session, &[("Reception", "w"), ("No room yet", "x a b")], cx);
    assert_eq!(document(&session, cx).rack_cables.len(), 1);
    is_one_step(&session, &before, cx);
    keys(cx, "secondary-z");

    let name = head(&view, Some("server"), cx);
    click(cx, name, 1);
    keys(cx, "delete down enter");
    is_row(&session, &[("Reception", "w a b"), ("No room yet", "x")], cx);
    is_one_step(&session, &before, cx);
    keys(cx, "secondary-z");

    let name = head(&view, Some("server"), cx);
    click(cx, name, 1);
    keys(cx, "delete");
    press(cx, "room-fate-2");
    keys(cx, "escape");
    assert!(document(&session, cx) == before, "Escape calls it off");
    press(cx, "area-delete");
    press(cx, "room-fate-2");
    view.update_in(cx, |v, window, cx| v.confirm_delete(window, cx));
    settle(cx);
    is_row(&session, &[("Reception", "w"), ("No room yet", "x")], cx);
    let after = document(&session, cx);
    assert_eq!((after.devices.len(), after.rack_cables.len()), (1, 0));
    is_one_step(&session, &before, cx);
}

#[gpui_kit::test]
fn racks_are_added_to_the_room_that_was_asked_for(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(office(), cx);
    let before = document(&session, cx);
    use_tool(&view, "reception", ADD, cx);
    press(cx, "add-more");
    press(cx, "add-more");
    press(cx, "rack-kind-wall-6u");
    let after = document(&session, cx);
    let rows = areas::area_rows(&after);
    let there = rows.iter().find(|r| r.name == "Reception").unwrap();
    let names: Vec<_> =
        there.racks.iter().map(|id| after.racks.get(id.as_str()).unwrap().name.as_str()).collect();
    assert_eq!(names, ["w", "Rack 1", "Rack 2", "Rack 3"]);
    assert_eq!(view.read_with(cx, |v, _| v.picked_racks().len()), 3, "they are chosen, to go on with");
    is_one_step(&session, &before, cx);

    // One room is looked at alone: a new rack goes there, and is seen.
    keys(cx, "secondary-z");
    look_alone(&view, "reception", cx);
    keys(cx, "shift-a");
    press(cx, "rack-template-home-lab-6u");
    let found = row(&session, cx);
    assert_eq!(found[1].1.split(' ').count(), 2, "{found:?}");
    let new = found[1].1.split(' ').next_back().unwrap().to_owned();
    assert!(view.read_with(cx, |v, _| v.plate_point(&new).is_some()));
    assert_eq!(view.read_with(cx, |v, _| v.area_in_view().cloned()), Some(Some("reception".into())));
}

#[gpui_kit::test]
fn a_design_can_begin_with_a_room(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(Document::new("Test"), cx);
    press(cx, "rack-empty-room");
    cx.simulate_input("Server room");
    keys(cx, "enter");
    is_row(&session, &[("Server room", "")], cx);
    let place = document(&session, cx).locations.ids().next().unwrap().to_string();
    assert!(view.read_with(cx, |v, _| v.area_point(Some(&place)).is_some()), "the room is on the stage");
    // It is there again after a restart, also in 3D, and takes a rack.
    let again = reopened(&session, cx);
    view.update(cx, |v, cx| v.show_in_3d(true, cx));
    settle(cx);
    view.update(cx, |v, cx| v.show_in_3d(false, cx));
    session.update(cx, |s, cx| s.edit("Same", cx, |d| *d = again));
    settle(cx);
    press(cx, "area-add");
    press(cx, "rack-kind-std-42u");
    let found = row(&session, cx);
    assert_eq!((found.len(), found[0].0.as_str()), (1, "Server room"));
    assert!(!found[0].1.is_empty());
}

#[gpui_kit::test]
fn gear_let_go_over_an_empty_room_offers_a_rack(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(with_spare(), cx);
    let before = document(&session, cx);
    let spot = head(&view, Some("spare"), cx);
    let spot = point(spot.x, spot.y + px(260.));
    view.update(cx, |v, cx| v.pick_gear("sw-24", cx));
    cx.simulate_mouse_move(spot, None, Modifiers::default());
    click(cx, spot, 1);
    press(cx, "rack-kind-wall-12u");
    let after = document(&session, cx);
    let rack = after.racks.iter().find(|r| r.location_id == Some("spare".into())).unwrap();
    let gear: Vec<_> = after.devices.iter().filter(|d| d.rack_id.as_ref() == Some(&rack.id)).collect();
    assert_eq!(gear.len(), 1, "the switch is in it");
    is_one_step(&session, &before, cx);
}

#[gpui_kit::test]
fn racks_chosen_together_move_together(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(office(), cx);
    let before = document(&session, cx);
    let picked = |cx: &mut VisualTestContext| {
        view.read_with(cx, |v, _| v.picked_racks().iter().map(|r| r.to_string()).collect::<Vec<_>>())
    };
    let (a, b) = (plate(&view, "a", cx), plate(&view, "b", cx));
    click(cx, a, 1);
    cx.simulate_click(b, Modifiers { shift: true, ..Modifiers::default() });
    settle(cx);
    assert_eq!(picked(cx), ["a", "b"]);
    let to = plate(&view, "w", cx);
    drag(cx, b, point(to.x + px(60.), to.y));
    is_row(&session, &[("Server room", ""), ("Reception", "w a b"), ("No room yet", "x")], cx);
    is_one_step(&session, &before, cx);
    keys(cx, "secondary-z");

    // Control takes one out again, and Escape lets go of them all.
    let (a, b) = (plate(&view, "a", cx), plate(&view, "b", cx));
    click(cx, a, 1);
    let more = cx.read(Modifiers::secondary_key);
    cx.simulate_click(b, more);
    settle(cx);
    assert_eq!(picked(cx), ["a", "b"]);
    let more = cx.read(Modifiers::secondary_key);
    cx.simulate_click(b, more);
    settle(cx);
    assert_eq!(picked(cx), ["a"]);
    keys(cx, "escape");
    assert!(picked(cx).is_empty());

    // A box from the ground with Shift held.
    let held = Modifiers { shift: true, ..Modifiers::default() };
    let first = head(&view, Some("server"), cx);
    let from = point(first.x - px(54.), first.y + px(120.));
    let last = plate(&view, "b", cx);
    let to = point(last.x, last.y + px(40.));
    cx.simulate_mouse_down(from, MouseButton::Left, held);
    cx.simulate_mouse_move(point(from.x + px(40.), from.y + px(10.)), MouseButton::Left, held);
    cx.simulate_mouse_move(to, MouseButton::Left, held);
    cx.simulate_mouse_up(to, MouseButton::Left, held);
    settle(cx);
    assert_eq!(picked(cx), ["a", "b"]);

    // A room of these.
    keys(cx, "shift-g");
    cx.simulate_input("Annexe");
    keys(cx, "enter");
    let split = [("Server room", ""), ("Reception", "w"), ("Annexe", "a b"), ("No room yet", "x")];
    is_row(&session, &split, cx);
    is_one_step(&session, &before, cx);
}

#[gpui_kit::test]
fn a_rack_goes_to_another_room_by_the_keyboard_alone(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(office(), cx);
    let before = document(&session, cx);
    view.update(cx, |v, cx| v.show_rack("a".into(), cx));
    settle(cx);
    keys(cx, "m");
    cx.simulate_input("rec");
    settle(cx);
    keys(cx, "enter");
    is_row(&session, &[("Server room", "b"), ("Reception", "w a"), ("No room yet", "x")], cx);
    is_one_step(&session, &before, cx);
    // The second on the list, with the arrow keys.
    keys(cx, "m down enter");
    is_row(&session, &[("Server room", "b"), ("Reception", "w"), ("No room yet", "x a")], cx);
}

#[gpui_kit::test]
fn a_name_is_changed_where_it_stands(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(office(), cx);
    let before = document(&session, cx);
    let name = head(&view, Some("server"), cx);
    click(cx, name, 2);
    assert!(view.read_with(cx, |v, _| v.is_naming()));
    cx.simulate_input("Data hall");
    keys(cx, "enter");
    assert_eq!(document(&session, cx).locations.get("server").unwrap().name, "Data hall");
    is_one_step(&session, &before, cx);
    // Escape leaves the old one.
    keys(cx, "f2");
    cx.simulate_input("Nothing");
    keys(cx, "escape");
    assert_eq!(document(&session, cx).locations.get("server").unwrap().name, "Data hall");
    // So does a name of nothing.
    keys(cx, "f2 secondary-a backspace enter");
    assert_eq!(document(&session, cx).locations.get("server").unwrap().name, "Data hall");
    // Also while it is looked at alone, and for a rack.
    look_alone(&view, "server", cx);
    keys(cx, "f2");
    cx.simulate_input("Hall 1");
    keys(cx, "enter");
    assert_eq!(document(&session, cx).locations.get("server").unwrap().name, "Hall 1");
    assert_eq!(view.read_with(cx, |v, _| v.area_in_view().cloned()), Some(Some("server".into())));
    let at = plate(&view, "a", cx);
    click(cx, at, 1);
    keys(cx, "f2");
    cx.simulate_input("H1-01");
    keys(cx, "enter");
    assert_eq!(document(&session, cx).racks.get("a").unwrap().name, "H1-01");
}

#[gpui_kit::test]
fn rooms_are_merged_copied_and_put_in_order(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(office(), cx);
    let before = document(&session, cx);
    let name = head(&view, Some("server"), cx);
    click(cx, name, 1);
    // Add, choose, rename, alone, close, show on its floor, duplicate, then merge into.
    keys(cx, "shift-f10 down down down down down down down down right enter");
    is_row(&session, &[("Reception", "w a b"), ("No room yet", "x")], cx);
    is_one_step(&session, &before, cx);
    keys(cx, "secondary-z");

    let name = head(&view, Some("server"), cx);
    click(cx, name, 1);
    keys(cx, "secondary-d");
    let found = row(&session, cx);
    let names: Vec<_> = found.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["Server room", "Server room 2", "Reception", "No room yet"]);
    let after = document(&session, cx);
    assert_eq!((after.racks.len(), after.rack_cables.len()), (6, 2), "with the cable inside it");
    is_one_step(&session, &before, cx);
    keys(cx, "secondary-z");

    let name = head(&view, Some("server"), cx);
    click(cx, name, 1);
    keys(cx, "alt-right");
    is_row(&session, &[("Reception", "w"), ("Server room", "a b"), ("No room yet", "x")], cx);
    is_one_step(&session, &before, cx);
}

#[gpui_kit::test]
fn a_rack_is_pasted_into_the_room_that_is_chosen(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(office(), cx);
    let before = document(&session, cx);
    let at = plate(&view, "a", cx);
    click(cx, at, 1);
    keys(cx, "secondary-c");
    let name = head(&view, Some("reception"), cx);
    click(cx, name, 1);
    keys(cx, "secondary-v");
    let found = row(&session, cx);
    assert_eq!((found[0].1.as_str(), found[1].1.split(' ').count()), ("a b", 2), "{found:?}");
    is_one_step(&session, &before, cx);
}

#[gpui_kit::test]
fn a_rack_joins_the_row_it_is_let_go_in(cx: &mut TestAppContext) {
    let mut design = office();
    for name in ["ra", "rb"] {
        design.locations.insert(Location {
            id: name.into(),
            parent_id: Some("server".into()),
            ..Location::new(name, LocationKind::Row)
        });
    }
    design.racks.update("a", |r| r.location_id = Some("ra".into()));
    design.racks.update("b", |r| r.location_id = Some("rb".into()));
    let (session, view, _, cx) = open(design, cx);
    let before = document(&session, cx);
    let row_of = |rack: &str, cx: &mut VisualTestContext| {
        document(&session, cx).racks.get(rack).unwrap().location_id.as_ref().map(ToString::to_string)
    };
    let (from, to) = (plate(&view, "w", cx), plate(&view, "b", cx));
    drag(cx, from, point(to.x - px(20.), to.y));
    assert_eq!(row_of("w", cx).as_deref(), Some("rb"));
    is_row(&session, &[("Server room", "a w b"), ("Reception", ""), ("No room yet", "x")], cx);
    is_one_step(&session, &before, cx);
}

#[gpui_kit::test]
fn all_rooms_are_managed_in_one_list(cx: &mut TestAppContext) {
    let mut design = office();
    for i in 1..=60 {
        areas::make(&mut design, &format!("Hall {i}"), None, None);
    }
    let (session, view, _, cx) = open(design, cx);
    let before = document(&session, cx);
    let listed = |cx: &mut VisualTestContext| view.read_with(cx, |v, cx| v.listed_rooms(cx));
    keys(cx, "r");
    assert_eq!(listed(cx).len(), 63, "with the racks that have none");
    cx.simulate_input("hall 42");
    settle(cx);
    assert_eq!(listed(cx), ["Hall 42"]);
    press(cx, "room-line-Hall 42");
    assert!(listed(cx).is_empty(), "it goes to the room");
    keys(cx, "delete");
    assert_eq!(document(&session, cx).locations.len(), before.locations.len() - 1);
    // A window that was opened from the list leads back to it.
    keys(cx, "r");
    press(cx, "rooms-new");
    cx.simulate_input("Annexe");
    keys(cx, "enter");
    assert!(listed(cx).contains(&"Annexe".to_owned()));
    keys(cx, "escape");
    assert!(listed(cx).is_empty());
}

#[gpui_kit::test]
fn a_room_is_put_in_a_building_that_is_made_for_it(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(office(), cx);
    let before = document(&session, cx);
    let name = head(&view, Some("server"), cx);
    click(cx, name, 1);
    press(cx, "area-home");
    press(cx, "room-new-home");
    press(cx, "room-home-kind-Floor");
    cx.simulate_input("Ground floor");
    press(cx, "room-home-keep");
    let after = document(&session, cx);
    let up = after.locations.get("server").unwrap().parent_id.clone().unwrap();
    let up = after.locations.get(up.as_str()).unwrap();
    assert_eq!((up.name.as_str(), &up.kind), ("Ground floor", &LocationKind::Floor));
    is_one_step(&session, &before, cx);
}

#[gpui_kit::test]
fn rooms_of_the_diagram_stay_out_of_the_way(cx: &mut TestAppContext) {
    let mut design = with_spare();
    let layer = design.layers.ids().next().cloned().unwrap_or_else(|| "l".into());
    let ap = nexmap_model::Device {
        location_id: Some("spare".into()),
        ..nexmap_model::Device::new(nexmap_model::DeviceType::AccessPoint, 0., 0., layer)
    };
    design.devices.insert(ap);
    let (_, view, _, cx) = open(design, cx);
    assert!(view.read_with(cx, |v, _| v.area_point(Some("spare")).is_none()));
    keys(cx, "r");
    let listed = view.read_with(cx, |v, cx| v.listed_rooms(cx));
    assert_eq!(listed.last().map(String::as_str), Some("Spare"), "but the list has them");
}

/// A room that is in no building is at least on the floor whose plan it is drawn on.
#[gpui_kit::test]
fn a_room_drawn_on_a_floor_is_listed_with_it(cx: &mut TestAppContext) {
    let mut design = with_spare();
    let floor = Location { id: "f1".into(), ..Location::new("Floor 1", LocationKind::Floor) };
    design.locations.insert(floor);
    let plan = nexmap_model::FloorPlan::new(Some("f1".into()), 100., 100.);
    let corners = [(0., 0.), (9., 0.), (9., 9.)].map(|(x, y)| Point { x, y });
    for room in ["spare", "server"] {
        let outline = nexmap_model::RoomOutline::new(plan.id.clone(), Some(room.into()), corners.to_vec());
        design.room_outlines.insert(outline);
    }
    design.floor_plans.insert(plan);
    design.locations.update("server", |l| l.parent_id = None);
    let (_, view, _, cx) = open(design, cx);
    keys(cx, "r");
    let places = view.read_with(cx, |v, cx| v.listed_places(cx));
    let of = |name: &str| places.iter().find(|(n, _)| n == name).map(|(_, within)| within.as_str());
    assert_eq!((of("Spare"), of("Server room")), (Some("Floor 1"), Some("Floor 1")));
    assert_eq!(of("Reception"), Some(""));
}

/// Its name is under a rack, in a row and alone, and a double click there changes it.
#[gpui_kit::test]
fn the_name_under_a_rack_is_changed_by_a_double_click(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(office(), cx);
    for (single, name) in [(false, "Core"), (true, "Cabinet A")] {
        view.update(cx, |v, cx| {
            v.show_rack("a".into(), cx);
            v.show_single(single, cx);
        });
        settle(cx);
        let before = document(&session, cx);
        let at = view.read_with(cx, |v, _| v.rack_name_point("a")).unwrap();
        click(cx, at, 1);
        assert!(!view.read_with(cx, |v, _| v.is_naming()));
        click(cx, at, 2);
        assert!(view.read_with(cx, |v, _| v.is_naming()), "alone: {single}");
        keys(cx, "secondary-a");
        cx.simulate_input(name);
        keys(cx, "enter");
        assert_eq!(document(&session, cx).racks.get("a").unwrap().name, name);
        is_one_step(&session, &before, cx);
        // Alone there is nowhere to drag it to.
        if single {
            let named = document(&session, cx);
            drag(cx, at, point(at.x + px(90.), at.y));
            assert_eq!(document(&session, cx), named);
        }
    }
}

#[gpui_kit::test]
fn the_arrow_keys_reach_an_empty_room_and_the_right_button_has_a_menu(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(with_spare(), cx);
    let before = document(&session, cx);
    view.update(cx, |v, cx| v.show_rack("w".into(), cx));
    settle(cx);
    keys(cx, "right delete");
    assert!(!document(&session, cx).locations.contains("spare"));
    keys(cx, "secondary-z");

    let at = plate(&view, "a", cx);
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    settle(cx);
    assert!(view.read_with(cx, |v, _| v.has_menu()));
    keys(cx, "escape");
    assert!(!view.read_with(cx, |v, _| v.has_menu()));
    // A drag with it moves the view, and opens nothing.
    let place = plate(&view, "a", cx);
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_move(point(at.x + px(80.), at.y), MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(point(at.x + px(80.), at.y), MouseButton::Right, Modifiers::default());
    settle(cx);
    assert!(!view.read_with(cx, |v, _| v.has_menu()));
    let moved = plate(&view, "a", cx);
    assert!(moved.x > place.x);
    assert!(document(&session, cx) == before);
}

/// Everything in many orders, and all of it back again.
#[gpui_kit::test]
fn rooms_come_through_any_order_of_changes_and_undoing_them(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(with_spare(), cx);
    let before = document(&session, cx);
    let mut seen = vec![before.clone()];
    let mut dice = 7u64;
    for step in 0..60u32 {
        dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let roll = (dice >> 33) as usize;
        let now = document(&session, cx);
        let rooms: Vec<Id> = now.locations.ids().cloned().collect();
        let racks: Vec<Id> = now.racks.ids().cloned().collect();
        let room = rooms.get(roll % rooms.len().max(1)).cloned();
        let other = rooms.get(roll / 7 % rooms.len().max(1)).cloned();
        let rack = racks.get(roll / 11 % racks.len().max(1)).cloned();
        view.update_in(cx, |v, window, cx| match (step % 9, room, other) {
            (0, ..) => {
                v.open_new_area(window, cx);
                v.name_new_area(&format!("Room {step}"), window, cx);
                v.make_area(window, cx);
            }
            (1, Some(room), _) if racks.len() < 24 => v.duplicate_room(&room, cx),
            (2 | 7, Some(room), Some(other)) => v.merge_rooms(&room, &other, cx),
            (3 | 8, Some(room), _) => {
                v.delete_room(&room, window, cx);
                v.confirm_delete(window, cx);
            }
            (4, ..) => v.add_rack(nexmap_rack::catalogue::rack_kind("wall-6u").unwrap(), cx),
            (5, Some(room), _) => v.look_at_area(Some(Some(room)), cx),
            _ => {
                if let Some(rack) = rack {
                    v.show_rack(rack, cx);
                    v.delete_current_rack(cx);
                }
            }
        });
        settle(cx);
        let after = document(&session, cx);
        // Nothing points at a room that is gone, and it all survives a restart.
        let there = |id: &Option<Id>| id.as_ref().is_none_or(|id| after.locations.contains(id.as_str()));
        assert!(after.racks.iter().all(|r| there(&r.location_id)), "step {step}");
        assert!(after.devices.iter().all(|d| there(&d.location_id)), "step {step}");
        let again = reopened(&session, cx);
        assert_eq!(areas::area_rows(&again), areas::area_rows(&after), "step {step}");
        if after != *seen.last().unwrap() {
            seen.push(after);
        }
        view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
    }
    assert!(seen.len() > 25, "only {} changes", seen.len());
    for state in seen.iter().rev().skip(1) {
        keys(cx, "secondary-z");
        assert!(document(&session, cx) == *state);
    }
    for state in seen.iter().skip(1) {
        keys(cx, "secondary-shift-z");
        assert!(document(&session, cx) == *state);
    }
}

#[gpui_kit::test]
fn a_hall_wider_than_the_window_is_seen_when_it_is_looked_at_alone(cx: &mut TestAppContext) {
    let mut design = office();
    let kind = nexmap_rack::catalogue::rack_kind("std-42u").unwrap();
    let hall = areas::make(&mut design, "Hall", None, None);
    let names = (1..=30).map(|i| format!("H-{i:02}")).collect();
    let racks = areas::add_racks(&mut design, kind, names, Some(&hall), None);
    // Far along the tabs.
    areas::move_area(&mut design, &hall, 0);
    let end = areas::make(&mut design, "End", None, None);
    let (_, view, _, cx) = open(design, cx);
    view.update(cx, |v, cx| v.look_at_area(Some(Some(end)), cx));
    settle(cx);
    let tab = cx.debug_bounds("room-tab-End").unwrap();
    assert!(tab.right() <= px(960.), "its tab is at {tab:?}");
    view.update(cx, |v, cx| v.look_at_area(Some(Some(hall.clone())), cx));
    settle(cx);
    let first = plate(&view, racks[0].as_str(), cx);
    assert!(first.x > px(248.) && first.x < px(1140.), "the first rack is at {first:?}");
    let tab = cx.debug_bounds("room-tab-Hall").unwrap();
    assert!(tab.left() >= px(0.) && tab.right() <= px(960.), "its tab is at {tab:?}");
    // Its buttons stay on the stage, though its right edge is far off.
    let tool = view.read_with(cx, |v, _| v.room_tool(Some(hall.as_str()), ADD)).unwrap();
    assert!(tool.x < px(1140.));
    click(cx, tool, 1);
    assert!(cx.debug_bounds("add-room").is_some());
}
