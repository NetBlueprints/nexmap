//! Drives the canvas with real pointer and key events.

#![allow(clippy::unwrap_used)]

use std::collections::HashSet;

use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    AppContext as _, Entity, Focusable as _, InputEvent as _, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point as ScreenPoint, TestAppContext, VisualTestContext, point, px,
    size,
};
use nexmap_app::editor::{Canvas, Event, Plane, Session, Tab, Tool, Viewport, Workbench};
use nexmap_model::{Device, DeviceType, Document, Id, Link, ObjectContent, RuleKind, Subnet};

/// Two devices, 200 apart. The canvas fits them, so positions come from the view.
fn design() -> Document {
    let mut document = Document::new("Test");
    let layer = document.layers.at(0).unwrap().id.clone();
    for (id, x) in [("a", 0.), ("b", 200.)] {
        let device = Device::new(DeviceType::Switch, x, 0., layer.clone());
        document.devices.insert(Device { id: id.into(), ..device });
    }
    document
}

/// The whole editor on a design, at a size where every panel has room.
fn bench(document: Document, cx: &mut TestAppContext) -> (Entity<Workbench>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::editor::init(cx);
        // Views move at once, so positions can be read straight away.
        cx.set_reduce_motion(true);
    });
    let session = cx.new(|_| Session::new(document));
    let (bench, cx) = cx.add_window_view(|window, cx| Workbench::new(session, window, cx));
    cx.simulate_resize(size(px(1440.), px(900.)));
    cx.update(|window, cx| bench.focus_handle(cx).focus(window, cx));
    settle(cx);
    (bench, cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
    }
    cx.run_until_parked();
}

fn session_of(bench: &Entity<Workbench>, cx: &mut VisualTestContext) -> Entity<Session> {
    bench.read_with(cx, |bench, _| bench.session().clone())
}

fn position(bench: &Entity<Workbench>, id: &str, cx: &mut VisualTestContext) -> ScreenPoint<Pixels> {
    bench.read_with(cx, |bench, cx| bench.canvas().read(cx).position_of(&id.into()).unwrap())
}

fn click(cx: &mut VisualTestContext, at: ScreenPoint<Pixels>) {
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

fn double_click(cx: &mut VisualTestContext, at: ScreenPoint<Pixels>) {
    for count in 1..=2 {
        cx.simulate_event(MouseDownEvent {
            position: at,
            button: MouseButton::Left,
            click_count: count,
            ..Default::default()
        });
        cx.simulate_event(MouseUpEvent {
            position: at,
            button: MouseButton::Left,
            click_count: count,
            ..Default::default()
        });
    }
    settle(cx);
}

fn name(session: &Entity<Session>, id: &str, cx: &mut VisualTestContext) -> String {
    session.read_with(cx, |s, _| s.document().devices.get(id).unwrap().name.clone())
}

fn open(cx: &mut TestAppContext) -> (Entity<Session>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::editor::init(cx);
    });
    let session = cx.new(|_| Session::new(design()));
    let (canvas, cx) = cx.add_window_view(|_, cx| Canvas::new(session.clone(), cx));
    cx.update(|window, cx| canvas.focus_handle(cx).focus(window, cx));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    (session, cx)
}

/// Where the middle of a device is in the window, by the same fit the canvas uses.
fn on_screen(session: &Entity<Session>, id: &str, cx: &mut VisualTestContext) -> ScreenPoint<Pixels> {
    let size = cx.update(|window, _| window.viewport_size());
    session.read_with(cx, |session, _| {
        let fitted = nexmap_app::editor::Viewport::fit(
            session.bounds().unwrap(),
            size.width.into(),
            size.height.into(),
        );
        let p = fitted.to_screen(session.document().devices.get(id).unwrap().bounds().center());
        point(px(p.x as f32), px(p.y as f32))
    })
}

fn drag(cx: &mut VisualTestContext, from: ScreenPoint<Pixels>, to: ScreenPoint<Pixels>) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for step in 1..=10 {
        let t = step as f32 / 10.;
        let at = point(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
    }
}

fn x(session: &Entity<Session>, id: &str, cx: &mut VisualTestContext) -> f64 {
    session.read_with(cx, |s, _| s.document().devices.get(id).unwrap().x)
}

fn selected(session: &Entity<Session>, cx: &mut VisualTestContext) -> HashSet<Id> {
    session.read_with(cx, |s, _| s.selection().clone())
}

#[gpui_kit::test]
fn dragging_a_device_moves_only_it_and_undoes_in_one_step(cx: &mut TestAppContext) {
    let (session, cx) = open(cx);
    let a = on_screen(&session, "a", cx);
    drag(cx, a, point(a.x, a.y + px(150.)));
    cx.simulate_mouse_up(point(a.x, a.y + px(150.)), MouseButton::Left, Modifiers::default());

    let y = session.read_with(cx, |s, _| s.document().devices.get("a").unwrap().y);
    assert!((y - 100.).abs() < 0.5, "150 pixels at 1.5x is 100 units, not {y}");
    assert_eq!(x(&session, "b", cx), 200.);

    cx.simulate_keystrokes("secondary-z");
    session.read_with(cx, |s, _| {
        assert_eq!(s.document().devices.get("a").unwrap().y, 0.);
        assert_eq!(s.editor().undo_label(), None);
    });
}

#[gpui_kit::test]
fn escape_during_a_drag_puts_everything_back(cx: &mut TestAppContext) {
    let (session, cx) = open(cx);
    let a = on_screen(&session, "a", cx);
    drag(cx, a, point(a.x + px(90.), a.y));
    assert!(x(&session, "a", cx) > 50.);
    cx.simulate_keystrokes("escape");
    assert_eq!(x(&session, "a", cx), 0.);
    session.read_with(cx, |s, _| assert_eq!(s.editor().undo_label(), None));
}

#[gpui_kit::test]
fn a_small_wobble_while_clicking_does_not_move_anything(cx: &mut TestAppContext) {
    let (session, cx) = open(cx);
    let a = on_screen(&session, "a", cx);
    drag(cx, a, point(a.x + px(2.), a.y + px(1.)));
    cx.simulate_mouse_up(a, MouseButton::Left, Modifiers::default());
    assert_eq!(x(&session, "a", cx), 0.);
    assert_eq!(selected(&session, cx), HashSet::from(["a".into()]));
}

#[gpui_kit::test]
fn a_box_selects_what_it_touches_and_delete_removes_it(cx: &mut TestAppContext) {
    let (session, cx) = open(cx);
    let (a, b) = (on_screen(&session, "a", cx), on_screen(&session, "b", cx));
    let (from, to) = (point(a.x - px(80.), a.y - px(80.)), point(b.x, b.y + px(80.)));
    drag(cx, from, to);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    assert_eq!(selected(&session, cx).len(), 2);
    cx.simulate_keystrokes("delete");
    session.read_with(cx, |s, _| assert!(s.document().devices.is_empty()));
    assert!(selected(&session, cx).is_empty());
}

#[gpui_kit::test]
fn the_connect_tool_links_two_devices(cx: &mut TestAppContext) {
    let (session, cx) = open(cx);
    cx.simulate_keystrokes("c");
    session.read_with(cx, |s, _| assert_eq!(s.tool, Tool::Connect));
    let (a, b) = (on_screen(&session, "a", cx), on_screen(&session, "b", cx));
    drag(cx, a, b);
    cx.simulate_mouse_up(b, MouseButton::Left, Modifiers::default());
    session.read_with(cx, |s, _| {
        let link = s.document().links.at(0).expect("a link");
        assert_eq!((link.source_id.as_str(), link.target_id.as_str()), ("a", "b"));
    });

    // Letting go over nothing, or over the same device, makes no link.
    drag(cx, a, point(a.x, a.y + px(200.)));
    cx.simulate_mouse_up(point(a.x, a.y + px(200.)), MouseButton::Left, Modifiers::default());
    session.read_with(cx, |s, _| assert_eq!(s.document().links.len(), 1));
}

#[gpui_kit::test]
fn locked_devices_stay_put(cx: &mut TestAppContext) {
    let (session, cx) = open(cx);
    session.update(cx, |s, cx| {
        s.edit("Lock", cx, |d| {
            d.devices.update("a", |d| d.locked = Some(true));
        })
    });
    let a = on_screen(&session, "a", cx);
    drag(cx, a, point(a.x + px(90.), a.y));
    cx.simulate_mouse_up(a, MouseButton::Left, Modifiers::default());
    cx.simulate_keystrokes("delete");
    assert_eq!(x(&session, "a", cx), 0.);
}

/// Two linked devices, "a" and "b".
fn linked() -> Document {
    let mut document = design();
    let layer = document.layers.at(0).unwrap().id.clone();
    let link = Link::new("a".into(), "b".into(), layer);
    document.links.insert(Link { id: "ab".into(), ..link });
    for id in ["a", "b"] {
        document.devices.update(id, |d| d.name = format!("SW-{}", if id == "a" { 1 } else { 2 }));
    }
    document
}

#[gpui_kit::test]
fn a_name_is_edited_where_it_is_drawn_and_its_letters_are_not_shortcuts(cx: &mut TestAppContext) {
    let (bench, cx) = bench(linked(), cx);
    let session = session_of(&bench, cx);
    let at = position(&bench, "a", cx);
    double_click(cx, at);
    // Each of these letters is a shortcut on the canvas.
    cx.simulate_input("vchtr");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(name(&session, "a", cx), "vchtr");
    session.read_with(cx, |s, _| assert_eq!(s.tool, Tool::Select));
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(name(&session, "a", cx), "SW-1");
}

#[gpui_kit::test]
fn escape_leaves_a_name_as_it_was(cx: &mut TestAppContext) {
    let (bench, cx) = bench(linked(), cx);
    let session = session_of(&bench, cx);
    let at = position(&bench, "a", cx);
    double_click(cx, at);
    cx.simulate_input("Nope");
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert_eq!(name(&session, "a", cx), "SW-1");
    session.read_with(cx, |s, _| assert_eq!(s.editor().undo_label(), None));
}

/// One click opens a project from its card, and many people click twice.
#[gpui_kit::test]
fn the_second_click_on_a_project_does_nothing_in_the_design_it_opened(cx: &mut TestAppContext) {
    let (bench, cx) = bench(linked(), cx);
    let a = position(&bench, "a", cx);
    let at = point(a.x, a.y + px(220.));
    let press = |click_count| MouseDownEvent {
        position: at,
        button: MouseButton::Left,
        click_count,
        ..Default::default()
    };
    let release = |click_count| MouseUpEvent {
        position: at,
        button: MouseButton::Left,
        click_count,
        ..Default::default()
    };
    cx.simulate_event(press(2));
    cx.simulate_event(release(2));
    settle(cx);
    cx.simulate_input("firew");
    cx.simulate_keystrokes("enter");
    settle(cx);
    let count =
        |cx: &mut VisualTestContext| session_of(&bench, cx).read_with(cx, |s, _| s.document().devices.len());
    assert_eq!(count(cx), 2, "nothing was added");
}

#[gpui_kit::test]
fn double_clicking_nothing_adds_the_device_that_is_typed(cx: &mut TestAppContext) {
    let (bench, cx) = bench(linked(), cx);
    let session = session_of(&bench, cx);
    let a = position(&bench, "a", cx);
    let at = point(a.x, a.y + px(220.));
    double_click(cx, at);
    cx.simulate_input("firew");
    cx.simulate_keystrokes("enter");
    settle(cx);
    let id = session.read_with(cx, |s, _| {
        let device = s.document().devices.at(2).unwrap();
        assert_eq!(device.device_type, DeviceType::Firewall);
        device.id.clone()
    });
    let there = position(&bench, id.as_str(), cx);
    assert!((there.x - at.x).abs() < px(1.) && (there.y - at.y).abs() < px(1.), "{there:?} is not {at:?}");
}

#[gpui_kit::test]
fn copies_keep_their_links_and_get_the_next_names(cx: &mut TestAppContext) {
    let (bench, cx) = bench(linked(), cx);
    let session = session_of(&bench, cx);
    cx.simulate_keystrokes("secondary-a secondary-d");
    session.read_with(cx, |s, _| {
        assert_eq!((s.document().devices.len(), s.document().links.len()), (4, 2));
        let names: HashSet<&str> = s.document().devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, HashSet::from(["SW-1", "SW-2", "SW-3", "SW-4"]));
        assert_eq!(s.selection().len(), 2, "the copies are selected");
    });
    cx.simulate_keystrokes("secondary-c secondary-v");
    session.read_with(cx, |s, _| assert_eq!(s.document().devices.len(), 6));
    cx.simulate_keystrokes("secondary-x");
    session.read_with(cx, |s, _| assert_eq!(s.document().devices.len(), 4));
}

#[gpui_kit::test]
fn a_link_can_be_selected_bent_and_put_back(cx: &mut TestAppContext) {
    let (bench, cx) = bench(linked(), cx);
    let session = session_of(&bench, cx);
    let middle = position(&bench, "ab", cx);
    click(cx, middle);
    assert_eq!(selected(&session, cx), HashSet::from(["ab".into()]));
    let to = point(middle.x, middle.y + px(120.));
    drag(cx, middle, to);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    session.read_with(cx, |s, _| {
        let bends = s.document().links.get("ab").unwrap().waypoints.clone().unwrap();
        assert_eq!(bends.len(), 1);
        assert!(bends[0].y > 60., "{bends:?}");
    });
    cx.simulate_keystrokes("secondary-z");
    session.read_with(cx, |s, _| assert_eq!(s.document().links.get("ab").unwrap().waypoints, None));
}

#[gpui_kit::test]
fn a_lasso_takes_only_what_it_goes_round(cx: &mut TestAppContext) {
    let (session, cx) = open(cx);
    cx.simulate_keystrokes("q");
    let a = on_screen(&session, "a", cx);
    let r = px(90.);
    let corners = [(-r, -r), (r, -r), (r, r), (-r, r)].map(|(x, y)| point(a.x + x, a.y + y));
    cx.simulate_mouse_down(corners[0], MouseButton::Left, Modifiers::default());
    for corner in corners {
        cx.simulate_mouse_move(corner, MouseButton::Left, Modifiers::default());
    }
    cx.simulate_mouse_up(corners[3], MouseButton::Left, Modifiers::default());
    assert_eq!(selected(&session, cx), HashSet::from(["a".into()]));
}

#[gpui_kit::test]
fn grouped_devices_move_together(cx: &mut TestAppContext) {
    let (session, cx) = open(cx);
    cx.simulate_keystrokes("secondary-a secondary-g escape");
    let a = on_screen(&session, "a", cx);
    drag(cx, a, point(a.x, a.y + px(150.)));
    cx.simulate_mouse_up(a, MouseButton::Left, Modifiers::default());
    session.read_with(cx, |s, _| {
        let y = |id: &str| s.document().devices.get(id).unwrap().y;
        assert!(y("a") > 50. && y("a") == y("b"));
    });
}

#[gpui_kit::test]
fn a_dragged_device_catches_on_its_neighbours_line(cx: &mut TestAppContext) {
    let mut document = design();
    document.devices.update("a", |d| d.y = 40.);
    let (bench, cx) = bench(document, cx);
    let session = session_of(&bench, cx);
    let scale = bench.read_with(cx, |b, cx| b.canvas().read(cx).scale());
    let from = position(&bench, "a", cx);
    // To within three pixels of level with the other device.
    let to = point(from.x, from.y - px((40. * scale) as f32 - 3.));
    drag(cx, from, to);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    let y = session.read_with(cx, |s, _| s.document().devices.get("a").unwrap().y);
    assert_eq!(y, 0., "it should be exactly level");
}

#[gpui_kit::test]
fn a_note_holds_what_is_typed_and_an_empty_one_goes(cx: &mut TestAppContext) {
    let (bench, cx) = bench(linked(), cx);
    let session = session_of(&bench, cx);
    let a = position(&bench, "a", cx);
    let at = point(a.x, a.y + px(200.));
    cx.simulate_keystrokes("t");
    click(cx, at);
    cx.simulate_input("Order a spare");
    // Clicking away keeps it.
    click(cx, point(a.x, a.y - px(200.)));
    session.read_with(cx, |s, _| {
        let note = s.document().objects.at(0).expect("a note");
        let ObjectContent::Text { blocks, .. } = &note.content else { panic!("not a note") };
        assert!(format!("{blocks:?}").contains("Order a spare"));
        assert_eq!(s.tool, Tool::Select);
    });
    cx.simulate_keystrokes("t");
    click(cx, point(a.x + px(300.), a.y + px(200.)));
    click(cx, point(a.x, a.y - px(200.)));
    session.read_with(cx, |s, _| assert_eq!(s.document().objects.len(), 1));
}

#[gpui_kit::test]
fn a_zone_is_drawn_and_then_named(cx: &mut TestAppContext) {
    let (bench, cx) = bench(linked(), cx);
    let session = session_of(&bench, cx);
    let (a, b) = (position(&bench, "a", cx), position(&bench, "b", cx));
    cx.simulate_keystrokes("r");
    let (from, to) = (point(a.x - px(90.), a.y - px(90.)), point(b.x + px(90.), b.y + px(110.)));
    drag(cx, from, to);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    settle(cx);
    cx.simulate_input("Server room");
    cx.simulate_keystrokes("enter");
    settle(cx);
    session.read_with(cx, |s, _| {
        let zone = s.document().objects.at(0).expect("a zone");
        let ObjectContent::Shape { label, .. } = &zone.content else { panic!("not a zone") };
        assert_eq!(label.as_deref(), Some("Server room"));
        assert!(zone.bounds().contains(s.document().devices.get("b").unwrap().bounds().center()));
    });
}

#[gpui_kit::test]
fn the_keyboard_walks_the_devices_and_can_leave(cx: &mut TestAppContext) {
    let (bench, cx) = bench(linked(), cx);
    let session = session_of(&bench, cx);
    cx.simulate_keystrokes("tab enter");
    assert_eq!(selected(&session, cx), HashSet::from(["a".into()]));
    cx.simulate_keystrokes("tab enter");
    assert_eq!(selected(&session, cx), HashSet::from(["a".into(), "b".into()]));
    // After the last device, Tab goes on to the next control.
    cx.simulate_keystrokes("tab");
    settle(cx);
    let inside = cx.update(|window, cx| bench.focus_handle(cx).is_focused(window));
    assert!(!inside, "the keyboard is trapped on the canvas");
}

#[gpui_kit::test]
fn the_isometric_view_moves_devices_along_the_floor(cx: &mut TestAppContext) {
    let (bench, cx) = bench(linked(), cx);
    let session = session_of(&bench, cx);
    bench.update(cx, |bench, cx| bench.canvas().clone().update(cx, |c, cx| c.set_plane(Plane::Iso, cx)));
    settle(cx);
    let scale = bench.read_with(cx, |b, cx| b.canvas().read(cx).scale());
    let a = position(&bench, "a", cx);
    // Straight along the drawing's own x axis, which runs down to the right.
    let to = point(a.x - px((100. * 0.866 * scale) as f32), a.y - px((100. * 0.5 * scale) as f32));
    cx.simulate_mouse_down(a, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers { alt: true, ..Default::default() });
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers { alt: true, ..Default::default() });
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    session.read_with(cx, |s, _| {
        let d = s.document().devices.get("a").unwrap();
        assert!((d.x + 100.).abs() < 1. && d.y.abs() < 1., "{}, {}", d.x, d.y);
    });
}

#[gpui_kit::test]
fn an_edit_that_breaks_an_enforced_rule_is_taken_back(cx: &mut TestAppContext) {
    let mut document = linked();
    let rule = nexmap_engine::rules::BuiltIn::EveryDeviceNamed.id().to_owned();
    document.invariants = vec![rule.clone()];
    document.enforced_rules = Some(vec![rule]);
    let (bench, cx) = bench(document, cx);
    let session = session_of(&bench, cx);
    let told = std::rc::Rc::new(std::cell::Cell::new(false));
    let heard = told.clone();
    let _watch = cx.update(|_, cx| {
        cx.subscribe(&session, move |_, event, _| {
            if matches!(event, Event::Notice(n) if n.refused) {
                heard.set(true);
            }
        })
    });
    // A field may be empty while it is typed in, but not when it is left.
    session.update(cx, |s, cx| {
        s.type_in("name", "Name", cx, |d| {
            d.devices.update("a", |d| d.name.clear());
        });
    });
    assert_eq!(name(&session, "a", cx), "");
    session.update(cx, |s, cx| s.finish_typing(cx));
    assert_eq!(name(&session, "a", cx), "SW-1");
    assert!(told.get(), "the person should be told why");
    session.update(cx, |s, cx| assert!(!s.redo(cx), "and it cannot come back by redoing"));
    assert_eq!(name(&session, "a", cx), "SW-1");
}

#[gpui_kit::test]
fn typing_in_a_field_is_one_step(cx: &mut TestAppContext) {
    let (bench, cx) = bench(linked(), cx);
    let session = session_of(&bench, cx);
    let at = position(&bench, "a", cx);
    click(cx, at);
    let field = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find_by_label("Management address").bounds().center()
    });
    click(cx, field);
    cx.simulate_input("10.0.0.7");
    let ip = |s: &Session| s.document().devices.get("a").unwrap().management_ip.clone();
    session.read_with(cx, |s, _| assert_eq!(ip(s).as_deref(), Some("10.0.0.7")));
    // Selecting something else ends the typing.
    let b = position(&bench, "b", cx);
    click(cx, b);
    cx.simulate_keystrokes("secondary-z");
    session.read_with(cx, |s, _| {
        assert_eq!(ip(s), None);
        assert_eq!(s.editor().undo_label(), None);
    });
}

#[gpui_kit::test]
fn a_device_from_the_library_lands_on_the_drawing(cx: &mut TestAppContext) {
    let (bench, cx) = bench(linked(), cx);
    let session = session_of(&bench, cx);
    let search = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find_by_label("Search devices").bounds()
    });
    click(cx, search.center());
    cx.simulate_input("firewall");
    settle(cx);
    // The one device found is just under the search field.
    let tile = point(search.left() + px(20.), search.bottom() + px(40.));
    click(cx, tile);
    session.read_with(cx, |s, _| {
        assert_eq!(s.document().devices.at(2).unwrap().device_type, DeviceType::Firewall);
    });
    // Dragged out, it is put where it is let go.
    let a = position(&bench, "a", cx);
    let to = point(a.x, a.y + px(180.));
    drag(cx, tile, to);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    settle(cx);
    let id = session.read_with(cx, |s, _| s.document().devices.at(3).expect("a second one").id.clone());
    let there = position(&bench, id.as_str(), cx);
    assert!((there.x - to.x).abs() < px(2.) && (there.y - to.y).abs() < px(2.), "{there:?} is not {to:?}");
}

#[gpui_kit::test]
fn a_right_click_opens_a_menu_and_a_right_drag_moves_the_view(cx: &mut TestAppContext) {
    let (bench, cx) = bench(linked(), cx);
    let session = session_of(&bench, cx);
    let a = position(&bench, "a", cx);
    let to = point(a.x + px(60.), a.y + px(30.));
    cx.simulate_mouse_down(a, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Right, Modifiers::default());
    settle(cx);
    let moved = position(&bench, "a", cx);
    assert!((moved.x - to.x).abs() < px(1.), "the view follows the drag");

    cx.simulate_mouse_down(moved, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(moved, MouseButton::Right, Modifiers::default());
    settle(cx);
    assert_eq!(selected(&session, cx), HashSet::from(["a".into()]));
    // The first item is Rename.
    cx.simulate_keystrokes("down enter");
    settle(cx);
    cx.simulate_input("Edge");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(name(&session, "a", cx), "Edge");
}

#[gpui_kit::test]
fn a_stress_test_changes_nothing_in_the_design(cx: &mut TestAppContext) {
    let (bench, cx) = bench(linked(), cx);
    let session = session_of(&bench, cx);
    let canvas = bench.read_with(cx, |b, _| b.canvas().clone());
    canvas.update(cx, |c, cx| c.start_stress_test(cx));
    settle(cx);
    let a = position(&bench, "a", cx);
    click(cx, a);
    session.read_with(cx, |s, _| {
        assert!(s.selection().is_empty() && s.editor().undo_label().is_none());
    });
    // The first Escape leaves the test.
    cx.update(|window, cx| canvas.focus_handle(cx).focus(window, cx));
    cx.simulate_keystrokes("escape");
    canvas.read_with(cx, |c, _| assert!(!c.is_stress_testing()));
}

#[gpui_kit::test]
fn find_selects_what_it_finds(cx: &mut TestAppContext) {
    let (bench, cx) = bench(linked(), cx);
    let session = session_of(&bench, cx);
    cx.simulate_keystrokes("secondary-f");
    settle(cx);
    cx.simulate_input("sw-2");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(selected(&session, cx), HashSet::from(["b".into()]));
}

#[gpui_kit::test]
fn a_problem_is_fixed_with_one_click(cx: &mut TestAppContext) {
    let mut document = linked();
    document.subnets.insert(Subnet::new("10.0.0.0/24"));
    for id in ["a", "b"] {
        document.devices.update(id, |d| d.management_ip = Some("10.0.0.5".into()));
    }
    let (bench, cx) = bench(document, cx);
    let session = session_of(&bench, cx);
    bench.update(cx, |bench, cx| bench.open_tab(Tab::Checks, cx));
    settle(cx);
    let button = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find_by_label("Resolve").bounds().center()
    });
    click(cx, button);
    session.read_with(cx, |s, _| {
        let ip = |id: &str| s.document().devices.get(id).unwrap().management_ip.clone();
        assert_eq!(ip("a").as_deref(), Some("10.0.0.5"));
        assert_ne!(ip("b"), ip("a"));
    });
}

#[gpui_kit::test]
fn several_devices_are_edited_as_one_step(cx: &mut TestAppContext) {
    let (bench, cx) = bench(linked(), cx);
    let session = session_of(&bench, cx);
    cx.simulate_keystrokes("secondary-a");
    settle(cx);
    let field = cx.update(|window, cx| {
        window.render_frame(cx);
        window.find_by_label("Vendor").bounds().center()
    });
    click(cx, field);
    cx.simulate_input("Arista");
    session.read_with(cx, |s, _| {
        assert!(s.document().devices.iter().all(|d| d.vendor.as_deref() == Some("Arista")));
    });
    session.update(cx, |s, cx| s.undo(cx));
    session.read_with(cx, |s, _| assert!(s.document().devices.iter().all(|d| d.vendor.is_none())));
}

/// Prints how long a drag takes at the size the app promises to stay smooth at.
/// Run it with `--release -- --ignored --nocapture`.
#[gpui_kit::test]
#[ignore = "a measurement, which depends on the machine"]
fn time_dragging_in_a_large_design(cx: &mut TestAppContext) {
    let mut document = Document::new("Large");
    let layer = document.layers.at(0).unwrap().id.clone();
    for i in 0..5000 {
        let (x, y) = (f64::from(i % 100) * 130., f64::from(i / 100) * 110.);
        let device = Device::new(DeviceType::ALL[i as usize % 34].clone(), x, y, layer.clone());
        document.devices.insert(Device { id: format!("d{i}").into(), ..device });
    }
    for i in 0..10_000 {
        let (from, step) = (i % 4900, if i < 4900 { 1 } else { 100 });
        let link = Link::new(format!("d{from}").into(), format!("d{}", from + step).into(), layer.clone());
        document.links.insert(Link { name: Some(format!("Link {i}")), ..link });
    }
    // Thousands of devices carry a badge.
    use nexmap_engine::rules::make_rule;
    document.custom_rules.insert(make_rule(RuleKind::Naming, "switch", "SW-#", 0));
    document.custom_rules.insert(make_rule(RuleKind::Connectivity, "server", "switch", 1));
    let (bench, cx) = bench(document, cx);
    for (what, near) in [("whole design", false), ("close up", true)] {
        if near {
            bench.update(cx, |b, cx| {
                b.session().update(cx, |s, cx| s.select(["d2050".into()].into(), false, cx));
                b.canvas().clone().update(cx, |c, cx| c.zoom_to_selection(cx));
            });
            settle(cx);
        }
        let from = position(&bench, "d2050", cx);
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        let mut slowest = std::time::Duration::ZERO;
        let mut total = std::time::Duration::ZERO;
        for step in 1..=60 {
            let to = point(from.x + px(step as f32), from.y + px(step as f32 / 2.));
            let start = std::time::Instant::now();
            cx.update(|window, cx| {
                window.dispatch_event(
                    MouseMoveEvent {
                        position: to,
                        pressed_button: Some(MouseButton::Left),
                        modifiers: Modifiers::default(),
                    }
                    .to_platform_input(),
                    cx,
                );
            });
            // The test window draws as soon as something changed.
            let took = start.elapsed();
            slowest = slowest.max(took);
            total += took;
            cx.run_until_parked();
        }
        cx.simulate_mouse_up(from, MouseButton::Left, Modifiers::default());
        settle(cx);
        println!("dragging, {what}: slowest frame {slowest:.1?}, average {:.1?}", total / 60);
    }
    bench.update(cx, |b, cx| b.canvas().clone().update(cx, |c, cx| c.fit(cx)));
    settle(cx);
    let session = session_of(&bench, cx);
    let mut slowest = std::time::Duration::ZERO;
    for n in 0..30 {
        let start = std::time::Instant::now();
        session.update(cx, |s, cx| {
            s.type_in("name", "Name", cx, |d| {
                d.devices.update("d2050", |d| d.name = format!("Typed {n}"));
            })
        });
        slowest = slowest.max(start.elapsed());
        cx.run_until_parked();
    }
    println!("typing: slowest frame {slowest:.1?}");
}

/// Gives the element with a selector a click in its middle.
fn press(cx: &mut VisualTestContext, selector: &'static str) {
    let at = cx.debug_bounds(selector).unwrap_or_else(|| panic!("nothing is called {selector}")).center();
    click(cx, at);
}

#[gpui_kit::test]
fn a_type_opens_to_its_looks_and_the_last_one_chosen_is_offered_next(cx: &mut TestAppContext) {
    let (bench, cx) = bench(design(), cx);
    let session = session_of(&bench, cx);
    let newest = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| {
            let only = s.selected_devices().next().expect("what was added is selected").clone();
            (only.device_type, only.look, only.interfaces.len(), only.ru_span)
        })
    };
    assert!(cx.debug_bounds("library-switch-chassis").is_none(), "looks stay out of the way until asked for");
    press(cx, "looks-switch");
    press(cx, "library-switch-chassis");
    assert_eq!(newest(cx), (DeviceType::Switch, Some("chassis".into()), 0, None));
    press(cx, "looks-switch");
    assert!(cx.debug_bounds("library-switch-chassis").is_none());
    press(cx, "library-switch");
    assert_eq!(newest(cx).1.as_deref(), Some("chassis"), "the last look is where the next one starts");
}

#[gpui_kit::test]
fn the_looks_open_and_close_from_the_keyboard(cx: &mut TestAppContext) {
    let (bench, cx) = bench(design(), cx);
    cx.update(|window, cx| {
        bench.update(cx, |b, cx| b.show_looks(DeviceType::Switch, window, cx));
    });
    settle(cx);
    // The first look has the keyboard, so the next stop is the second.
    cx.update(|window, cx| window.focus_next(cx));
    settle(cx);
    cx.simulate_event(gpui_kit::KeyDownEvent {
        keystroke: gpui_kit::Keystroke::parse("enter").unwrap(),
        is_held: false,
        prefer_character_input: false,
    });
    cx.simulate_event(gpui_kit::KeyUpEvent { keystroke: gpui_kit::Keystroke::parse("enter").unwrap() });
    settle(cx);
    let session = session_of(&bench, cx);
    let look = session.read_with(cx, |s, _| s.selected_devices().next().and_then(|d| d.look.clone()));
    assert_eq!(look.as_deref(), Some("desktop"));
    cx.update(|window, cx| {
        bench.update(cx, |b, cx| b.show_looks(DeviceType::Router, window, cx));
    });
    settle(cx);
    assert!(cx.debug_bounds("library-router-chassis").is_some());
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(cx.debug_bounds("library-router-chassis").is_none());
}

#[gpui_kit::test]
fn a_look_changes_for_all_that_are_selected_and_loses_nothing(cx: &mut TestAppContext) {
    let mut document = design();
    document.devices.update("a", |d| {
        d.interfaces = vec![nexmap_model::Interface::new("Gi1/0/1")];
        d.ru_span = Some(2);
        d.look = Some("from-the-future".into());
    });
    let layer = document.layers.at(0).unwrap().id.clone();
    document.links.insert(Link::new("a".into(), "b".into(), layer));
    let before = document.clone();
    let (bench, cx) = bench(document, cx);
    let session = session_of(&bench, cx);
    session.update(cx, |s, cx| s.select(HashSet::from(["a".into(), "b".into()]), false, cx));
    settle(cx);
    press(cx, "look-stack");
    let after = session.read_with(cx, |s, _| s.document().clone());
    for id in ["a", "b"] {
        let (old, new) = (before.devices.get(id).unwrap(), after.devices.get(id).unwrap());
        assert_eq!(new.look.as_deref(), Some("stack"));
        assert_eq!(*new, Device { look: new.look.clone(), ..old.clone() }, "only the look differs");
    }
    assert_eq!(after.links, before.links);
    session.update(cx, |s, cx| s.undo(cx));
    let undone = session.read_with(cx, |s, _| s.document().devices.get("a").unwrap().look.clone());
    assert_eq!(undone.as_deref(), Some("from-the-future"), "a look nobody here knows is kept");
}

#[gpui_kit::test]
fn a_loose_picture_moves_and_a_locked_one_is_drawn_over(cx: &mut TestAppContext) {
    let mut document = design();
    let layer = document.layers.at(0).unwrap().id.clone();
    let area = nexmap_model::Rect { x: -100., y: -100., width: 500., height: 300. };
    let href = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let mut plan = nexmap_model::CanvasObject::image(area, href.into(), layer).unwrap();
    plan.id = "plan".into();
    plan.locked = Some(true);
    document.objects.insert(plan);
    let (bench, cx) = bench(document, cx);
    let session = session_of(&bench, cx);
    let place = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.document().objects.get("plan").map(|o| (o.x, o.y)).unwrap())
    };
    let (a, b) = (position(&bench, "a", cx), position(&bench, "b", cx));
    let across = b.x - a.x;
    // Above and left of both devices, on the picture alone.
    let from = point(a.x - across * 0.35, a.y - across * 0.35);
    let to = point(b.x + across * 0.4, b.y + across * 0.4);

    drag(cx, from, to);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    settle(cx);
    assert_eq!(place(cx), (-100., -100.));
    assert_eq!(selected(&session, cx), HashSet::from(["a".into(), "b".into()]));

    session.update(cx, |s, cx| {
        s.edit("Unlock", cx, |d| {
            let _ = d.objects.update("plan", |o| o.locked = None);
        });
    });
    settle(cx);
    let near = point(from.x + across * 0.3, from.y);
    drag(cx, from, near);
    cx.simulate_mouse_up(near, MouseButton::Left, Modifiers::default());
    settle(cx);
    assert!(place(cx).0 > -90., "{:?}", place(cx));
    assert_eq!(selected(&session, cx), HashSet::from(["plan".into()]));
    // What stands on it does not come along.
    assert_eq!(x(&session, "a", cx), 0.);
}

#[gpui_kit::test]
fn enter_in_the_search_adds_what_is_called_that(cx: &mut TestAppContext) {
    let (bench, cx) = bench(design(), cx);
    let session = session_of(&bench, cx);
    for (typed, kind, look) in
        [("tablet", DeviceType::Mobile, Some("tablet")), ("phone", DeviceType::IpPhone, None)]
    {
        bench.update_in(cx, |bench, window, cx| bench.search_library("", window, cx));
        cx.simulate_keystrokes("escape");
        let search = cx.debug_bounds("library-search").unwrap();
        click(cx, search.center());
        cx.simulate_input(typed);
        cx.simulate_keystrokes("enter");
        settle(cx);
        session.read_with(cx, |s, _| {
            let added = s.document().devices.iter().last().unwrap();
            assert_eq!((&added.device_type, added.look.as_deref()), (&kind, look), "{typed}");
        });
    }
}

#[gpui_kit::test]
fn a_design_that_hangs_on_one_box_says_what_would_help_and_does_it(cx: &mut TestAppContext) {
    let mut document = design();
    let layer = document.layers.at(0).unwrap().id.clone();
    for id in ["c", "d", "e"] {
        let device = Device::new(DeviceType::EndUser, 100., 200., layer.clone());
        document.devices.insert(Device { id: id.into(), ..device });
        document.links.insert(Link::new("a".into(), id.into(), layer.clone()));
    }
    document.links.insert(Link::new("b".into(), "a".into(), layer));
    let (bench, cx) = bench(document, cx);
    assert!(cx.debug_bounds("advice-0").is_some() && cx.debug_bounds("advice-1").is_none());
    let backup = cx.debug_bounds("raise-0").unwrap();
    click(cx, backup.center());
    let session = session_of(&bench, cx);
    session.read_with(cx, |s, _| {
        assert_eq!(s.document().devices.len(), 6);
        assert!(s.document().links.len() > 4, "the backup is joined to the same neighbours");
    });
}

/// "What helps most?" says that a second router rarely pays at home, and so does the panel.
#[gpui_kit::test]
fn nobody_is_offered_a_second_router_at_home(cx: &mut TestAppContext) {
    let mut home = Document::new("Home");
    let layer = home.layers.at(0).unwrap().id.clone();
    for (id, kind) in [
        ("router", DeviceType::Router),
        ("tv", DeviceType::Tv),
        ("pc", DeviceType::EndUser),
        ("wifi", DeviceType::AccessPoint),
    ] {
        home.devices.insert(Device { id: id.into(), ..Device::new(kind, 100., 100., layer.clone()) });
        if id != "router" {
            home.links.insert(Link::new("router".into(), id.into(), layer.clone()));
        }
    }
    let (_, cx) = bench(home, cx);
    assert!(cx.debug_bounds("advice-0").is_some(), "what it hangs on is still said");
    assert!(cx.debug_bounds("raise-0").is_none());
}

/// A box thinner than a dot of the screen can be rounded to nothing, and the drawing then
/// says that two devices are not joined.
#[gpui_kit::test]
fn links_straight_up_and_across_show_at_every_zoom(cx: &mut TestAppContext) {
    let mut document = design();
    let layer = document.layers.at(0).unwrap().id.clone();
    let below = Device::new(DeviceType::Router, 0., 200., layer.clone());
    document.devices.insert(Device { id: "c".into(), ..below });
    for (id, to) in [("across", "b"), ("up", "c")] {
        let link = Link::new("a".into(), to.into(), layer.clone());
        document.links.insert(Link { id: id.into(), ..link });
    }
    let (bench, cx) = bench(document, cx);
    // An ordinary screen. On a sharper one the lines are thick enough by themselves.
    let window = cx.update(|window, _| window.window_handle());
    cx.simulate_window_scale_factor_change(window, 1.);
    settle(cx);
    let canvas = bench.read_with(cx, |bench, _| bench.canvas().clone());
    for scale in [0.2, 0.35, 0.5, 0.65, 0.8, 1.] {
        for step in 0..8 {
            let by = f64::from(step) / 8.;
            let offset = nexmap_model::Point { x: 300. + by, y: 300. + by };
            let view = Viewport { offset, scale };
            canvas.update(cx, |canvas, cx| canvas.set_viewport(view, cx));
            settle(cx);
            let [a, b, c] = ["a", "b", "c"].map(|id| position(&bench, id, cx));
            // What is drawn halfway between two devices, and is no dot of the ground.
            let between = |from: ScreenPoint<Pixels>, to: ScreenPoint<Pixels>, cx: &mut VisualTestContext| {
                let middle = point((from.x + to.x) / 2., (from.y + to.y) / 2.);
                cx.update(|window, _| {
                    let dots = window.scale_factor();
                    let (x, y) = (f32::from(middle.x) * dots, f32::from(middle.y) * dots);
                    let quads = window.painted_quads().into_iter().map(|q| q.bounds);
                    quads
                        .filter(|q| {
                            let (left, top) = (q.origin.x.0, q.origin.y.0);
                            let (width, height) = (q.size.width.0, q.size.height.0);
                            (left - 1. ..=left + width + 1.).contains(&x)
                                && (top - 1. ..=top + height + 1.).contains(&y)
                                && width.min(height) <= 4.
                                && width.max(height) >= 8.
                        })
                        .map(|q| q.size.width.0.min(q.size.height.0))
                        .fold(None::<f32>, |most, thick| Some(most.map_or(thick, |m| m.max(thick))))
                })
            };
            for (which, to) in [("across", b), ("up", c)] {
                let thick = between(a, to, cx);
                assert!(thick.is_some_and(|t| t >= 1.), "{which}, at {scale} and {by}: {thick:?}");
            }
        }
    }
}

#[gpui_kit::test]
fn a_device_can_be_pressed_and_dragged_while_undo_still_brings_it_back(cx: &mut TestAppContext) {
    let (bench, cx) = bench(design(), cx);
    let session = session_of(&bench, cx);
    session.update(cx, |s, cx| {
        s.edit("Move", cx, |d| {
            d.devices.update("a", |d| d.y = 150.);
        })
    });
    settle(cx);
    cx.update(|_, cx| cx.set_reduce_motion(false));
    session.update(cx, |s, cx| s.undo(cx));
    cx.run_until_parked();
    let asked = cx.update(|window, cx| window.simulate_next_frame(cx));
    assert!(asked > 0, "its picture is on the way");
    let y = |session: &Entity<Session>, cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.document().devices.get("a").unwrap().y)
    };
    assert_eq!(y(&session, cx), 0., "and the design is not");
    let at = position(&bench, "a", cx);
    drag(cx, at, point(at.x, at.y - px(120.)));
    cx.simulate_mouse_up(point(at.x, at.y - px(120.)), MouseButton::Left, Modifiers::default());
    settle(cx);
    assert_eq!(selected(&session, cx), HashSet::from(["a".into()]));
    assert!(y(&session, cx) < -20.);
    // In the middle of a glide, saving would see the design as it is.
    session.update(cx, |s, cx| s.undo(cx));
    cx.executor().advance_clock(std::time::Duration::from_millis(60));
    settle(cx);
    assert_eq!(y(&session, cx), 0.);
}

/// A design whose picture is in one of the files that ask for far more than they show.
fn with_pictures(files: &[(&str, &str)]) -> Document {
    use base64::Engine as _;
    let mut document = design();
    let layer = document.layers.at(0).unwrap().id.clone();
    for (n, (file, kind)) in files.iter().enumerate() {
        let path = format!("{}/../picture/tests/pictures/{file}", env!("CARGO_MANIFEST_DIR"));
        let data = base64::engine::general_purpose::STANDARD.encode(std::fs::read(path).unwrap());
        let area = nexmap_model::Rect { x: 40. * n as f64, y: -300., width: 400., height: 250. };
        let href = format!("data:image/{kind};base64,{data}");
        let picture = nexmap_model::CanvasObject::image(area, href, layer.clone()).unwrap();
        document
            .objects
            .insert(nexmap_model::CanvasObject { id: format!("p{n}").as_str().into(), ..picture });
    }
    document
}

#[gpui_kit::test]
fn pictures_that_ask_for_too_much_do_no_harm_and_stay_in_the_design(cx: &mut TestAppContext) {
    let files = [
        ("far-corner.svg", "svg+xml"),
        ("large-tile.svg", "svg+xml"),
        ("long-arc.svg", "svg+xml"),
        ("flat-arc.svg", "svg+xml"),
        ("first-frame.gif", "gif"),
        ("second-frame.gif", "gif"),
    ];
    let document = with_pictures(&files);
    let began = std::time::Instant::now();
    let (bench, cx) = bench(document.clone(), cx);
    for _ in 0..files.len() {
        settle(cx);
    }
    assert!(began.elapsed().as_secs() < 30, "{:?}", began.elapsed());
    let refused = bench.read_with(cx, |bench, cx| bench.canvas().read(cx).refused_pictures());
    assert_eq!(refused, 5, "the last one has a sound first frame");
    let kept = session_of(&bench, cx).read_with(cx, |s, _| s.document().objects.clone());
    assert_eq!(kept, document.objects);
}

#[gpui_kit::test]
fn tidying_a_tangle_names_what_helps(cx: &mut TestAppContext) {
    let mut document = Document::new("Tangle");
    let layer = document.layers.at(0).unwrap().id.clone();
    let mut add = |id: &str, x: f64, y: f64| {
        let device = Device::new(DeviceType::Switch, x, y, layer.clone());
        document.devices.insert(Device { id: id.into(), ..device });
    };
    add("left", 200., 0.);
    add("right", 700., 0.);
    for (i, id) in ["r1", "r2", "r3", "l1", "l2", "l3"].iter().enumerate() {
        add(id, 150. * i as f64, 300.);
    }
    for i in 1..=3 {
        for (up, down) in [("left", "l"), ("right", "r")] {
            let link = Link::new(up.into(), format!("{down}{i}").as_str().into(), layer.clone());
            document.links.insert(link);
        }
    }
    let (bench, cx) = bench(document, cx);
    let session = session_of(&bench, cx);
    let said = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let _heard = cx.update(|_, cx| {
        let said = said.clone();
        cx.subscribe(&session, move |_, event: &Event, _| {
            if let Event::Notice(notice) = event {
                *said.borrow_mut() = notice.text.to_string();
            }
        })
    });
    cx.dispatch_action(nexmap_app::editor::TidyUp);
    settle(cx);
    assert!(said.borrow().contains("cross 9 times. Arrange in rows"), "{}", said.borrow());
    said.borrow_mut().clear();
    cx.dispatch_action(nexmap_app::editor::ArrangeInRows);
    settle(cx);
    cx.dispatch_action(nexmap_app::editor::TidyUp);
    settle(cx);
    assert!(!said.borrow().contains("cross"), "{}", said.borrow());
}

/// Tidying and arranging leave no link behind a device, and show all of it clear of the tools.
#[gpui_kit::test]
fn tidying_takes_links_round_devices_and_shows_the_whole_design(cx: &mut TestAppContext) {
    let mut document = design();
    let layer = document.layers.at(0).unwrap().id.clone();
    let far = Device::new(DeviceType::Router, 400., 0., layer.clone());
    document.devices.insert(Device { id: "c".into(), ..far });
    let link = Link::new("a".into(), "c".into(), layer);
    document.links.insert(Link { id: "past-b".into(), ..link });
    let (bench, cx) = bench(document, cx);
    let session = session_of(&bench, cx);
    let said = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let _heard = cx.update(|_, cx| {
        let said = said.clone();
        cx.subscribe(&session, move |_, event: &Event, _| {
            if let Event::Notice(notice) = event {
                said.borrow_mut().push(notice.text.to_string());
            }
        })
    });
    // Everything lines up, so only the link has to change.
    cx.dispatch_action(nexmap_app::editor::TidyUp);
    settle(cx);
    let bends = session.read_with(cx, |s, _| s.document().links.get("past-b").unwrap().waypoints.clone());
    assert!(bends.is_some_and(|bends| !bends.is_empty()), "the link still runs through b");
    cx.dispatch_action(nexmap_app::editor::TidyUp);
    settle(cx);
    assert_eq!(*said.borrow(), ["It is lined up already."]);

    let away = Viewport { offset: nexmap_model::Point { x: 5000., y: 5000. }, scale: 1. };
    bench.read_with(cx, |b, _| b.canvas().clone()).update(cx, |c, cx| c.set_viewport(away, cx));
    cx.dispatch_action(nexmap_app::editor::ArrangeInRows);
    settle(cx);
    let window = cx.update(|window, _| window.viewport_size());
    for id in ["a", "b", "c"] {
        let at = position(&bench, id, cx);
        assert!(at.y > px(150.) && at.y < window.height && at.x < window.width, "{id} at {at:?}");
    }
}
