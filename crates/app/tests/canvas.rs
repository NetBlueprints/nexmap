//! Drives the canvas with real pointer and key events.

#![allow(clippy::unwrap_used)]

use std::collections::HashSet;

use gpui_kit::{
    AppContext as _, Entity, Focusable as _, Modifiers, MouseButton, Pixels, Point as ScreenPoint,
    TestAppContext, VisualTestContext, point, px,
};
use nexmap_app::editor::{Canvas, Session, Tool};
use nexmap_model::{Device, DeviceType, Document, Id};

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

#[gpui_kit::test]
fn the_opening_leads_to_a_project(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::editor::init(cx);
    });
    let (shell, cx) = cx.add_window_view(nexmap_app::shell::Shell::first_launch);
    cx.run_until_parked();
    // Wake the network, skip the scene, then answer three questions with Enter.
    for _ in 0..5 {
        assert!(!shell.read_with(cx, |shell, _| shell.is_open()));
        cx.simulate_keystrokes("enter");
    }
    assert!(shell.read_with(cx, |shell, _| shell.is_open()));
}

#[gpui_kit::test]
fn a_name_can_have_a_space_in_it(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (intro, cx) = cx.add_window_view(nexmap_app::intro::Intro::new);
    cx.run_until_parked();
    cx.simulate_keystrokes("enter enter");
    cx.simulate_input("Ada B");
    intro.read_with(cx, |intro, _| {
        assert_eq!((intro.choices().name.as_str(), intro.question()), ("Ada B", 0))
    });
    cx.simulate_keystrokes("enter");
    intro.read_with(cx, |intro, _| assert_eq!(intro.question(), 1));
}

#[test]
fn every_starter_is_a_connected_design() {
    use nexmap_app::intro::Place;
    for place in [Place::Home, Place::Office, Place::Campus, Place::DataCentre, Place::Learning] {
        let document = nexmap_app::shell::starter(place);
        assert_eq!(document.links.len(), document.devices.len() - 1, "{}", document.project.name);
    }
}
