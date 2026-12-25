//! Areas and walls in the rack designer, with real pointer and key events.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Entity, Focusable as _, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels,
    Point as ScreenPoint, TestAppContext, VisualTestContext, point, px, size,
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

#[gpui_kit::test]
fn a_rack_is_dragged_into_an_area_and_its_estimate_goes(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(office(), cx);
    is_row(&session, &[("Server room", "a b"), ("Reception", "w"), ("No area yet", "x")], cx);
    let length = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.document().rack_cables.at(0).unwrap().length_ft)
    };
    assert!(length(cx).is_some());

    let (from, to) = (plate(&view, "b", cx), plate(&view, "w", cx));
    drag(cx, from, point(to.x + px(40.), to.y));
    is_row(&session, &[("Server room", "a"), ("Reception", "w b"), ("No area yet", "x")], cx);
    assert_eq!(length(cx), None, "nobody can estimate it any more");
    // It is one step, length and all.
    cx.simulate_keystrokes("secondary-z");
    settle(cx);
    is_row(&session, &[("Server room", "a b"), ("Reception", "w"), ("No area yet", "x")], cx);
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
    is_row(&session, &[("Reception", "w"), ("Server room", "a b"), ("No area yet", "x")], cx);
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

    let name = head(&view, Some("reception"), cx);
    click(cx, name, 2);
    let alone = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.area_in_view().cloned());
    assert_eq!(alone(cx), Some(Some("reception".into())));
    assert_eq!(view.read_with(cx, |v, _| v.current_rack().cloned()), Some("w".into()));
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
    assert!(cx.debug_bounds("overview-No area yet").is_some());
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
    is_row(&session, &[("Server room", "a b"), ("Reception", "w"), ("No area yet", "x")], cx);
    cx.simulate_input("Warehouse");
    cx.simulate_keystrokes("enter");
    settle(cx);
    is_row(&session, &[("Server room", "a b"), ("Reception", "w"), ("Warehouse", "x")], cx);
    session.read_with(cx, |s, _| {
        assert_eq!(s.editor().undo_label(), Some("New area"));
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
