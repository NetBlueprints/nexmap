//! What is added without a place of its own finds room, driven with real pointer and key
//! events.

#![allow(clippy::unwrap_used)]

use gpui_kit::{
    AppContext as _, Entity, Focusable as _, Modifiers, MouseButton, Pixels, Point as ScreenPoint,
    TestAppContext, VisualTestContext, point, px, size,
};
use nexmap_app::editor::{Plane, Session, Workbench};
use nexmap_model::{Device, DeviceType, Document, Id, Rect};

type Bench = (Entity<Workbench>, Entity<Session>);

fn bench(document: Document, cx: &mut TestAppContext) -> (Bench, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::editor::init(cx);
        cx.set_reduce_motion(true);
    });
    let session = cx.new(|_| Session::new(document));
    let (bench, cx) = cx.add_window_view(|window, cx| Workbench::new(session.clone(), window, cx));
    cx.simulate_resize(size(px(1440.), px(900.)));
    cx.update(|window, cx| bench.focus_handle(cx).focus(window, cx));
    settle(cx);
    ((bench, session), cx)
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

fn centre(cx: &mut VisualTestContext, name: &'static str) -> ScreenPoint<Pixels> {
    cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not on screen")).center()
}

fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = centre(cx, name);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

/// One device in the middle of the view, with a long name under it.
fn one() -> Document {
    let mut document = Document::new("Test");
    let layer = document.layers.at(0).unwrap().id.clone();
    let device = Device::new(DeviceType::Switch, 0., 0., layer);
    let (id, name) = ("first".into(), "Distribution switch 14".into());
    document.devices.insert(Device { id, name, management_ip: Some("192.0.2.14".into()), ..device });
    document
}

/// A device with its name, about as it is drawn.
fn covers(d: &Device) -> Rect {
    let (c, w) = (d.bounds().center(), d.width.max(d.height) * 1.2);
    let wide = w.max(d.name.chars().count().min(28) as f64 * 6.6);
    let high = w + if d.management_ip.is_some() { 35. } else { 21. };
    Rect { x: c.x - wide / 2., y: c.y - w / 2., width: wide, height: high }
}

fn devices(session: &Entity<Session>, cx: &mut VisualTestContext) -> Vec<Device> {
    session.read_with(cx, |s, _| s.document().devices.iter().cloned().collect())
}

/// Nothing covers anything, and all of it is in sight.
fn clear_and_in_sight((bench, session): &Bench, cx: &mut VisualTestContext) {
    let all = devices(session, cx);
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            assert!(!covers(a).intersects(&covers(b)), "{} covers {}", b.name, a.name);
        }
    }
    let (view, (width, height)) = bench.read_with(cx, |b, cx| {
        let canvas = b.canvas().read(cx);
        (canvas.viewport(), canvas.window_size())
    });
    for d in &all {
        let c = view.to_screen(d.bounds().center());
        assert!(c.x > 0. && c.y > 0. && c.x < width && c.y < height, "{} is out of sight", d.name);
    }
}

fn undone_one_by_one((_, session): &Bench, to: usize, cx: &mut VisualTestContext) {
    let count = devices(session, cx).len();
    for left in (to..count).rev() {
        press(cx, "secondary-z");
        assert_eq!(devices(session, cx).len(), left, "one step each");
    }
}

#[gpui_kit::test]
fn five_clicks_in_the_library_give_five_devices_side_by_side(cx: &mut TestAppContext) {
    let (bench, cx) = bench(one(), cx);
    let before = bench.0.read_with(cx, |b, cx| b.canvas().read(cx).viewport());
    for _ in 0..5 {
        click(cx, "library-server");
    }
    let all = devices(&bench.1, cx);
    assert_eq!(all.len(), 6);
    clear_and_in_sight(&bench, cx);
    let row = all.iter().filter(|d| (d.y - all[1].y).abs() < 1.).count();
    assert!(row >= 4, "they stand in a row: {:?}", all.iter().map(|d| (d.x, d.y)).collect::<Vec<_>>());
    assert_eq!(bench.0.read_with(cx, |b, cx| b.canvas().read(cx).viewport()), before, "the view stays");
    cx.update(|window, cx| bench.0.focus_handle(cx).focus(window, cx));
    undone_one_by_one(&bench, 1, cx);
}

#[gpui_kit::test]
fn the_key_a_and_the_command_search_find_room_too(cx: &mut TestAppContext) {
    let (bench, cx) = bench(one(), cx);
    for _ in 0..3 {
        press(cx, "a");
        cx.simulate_input("server");
        press(cx, "enter");
    }
    assert_eq!(devices(&bench.1, cx).len(), 4);
    clear_and_in_sight(&bench, cx);
    // As the command search does: joined to the one that is selected, or by itself.
    for _ in 0..3 {
        bench.0.update(cx, |b, cx| b.add_kind(DeviceType::Printer, cx));
        settle(cx);
    }
    bench.1.update(cx, |s, cx| s.select(Default::default(), false, cx));
    bench.0.update(cx, |b, cx| b.add_kind(DeviceType::Printer, cx));
    settle(cx);
    assert_eq!(devices(&bench.1, cx).len(), 8);
    clear_and_in_sight(&bench, cx);
    undone_one_by_one(&bench, 1, cx);
}

#[gpui_kit::test]
fn a_full_view_is_left_and_the_view_follows(cx: &mut TestAppContext) {
    let (bench, cx) = bench(one(), cx);
    // Close enough that a few devices fill it.
    let canvas = bench.0.read_with(cx, |b, _| b.canvas().clone());
    canvas.update(cx, |c, cx| c.zoom(3., cx));
    settle(cx);
    for _ in 0..12 {
        click(cx, "library-server");
        let last = devices(&bench.1, cx).pop().unwrap();
        let at = canvas.read_with(cx, |c, _| {
            let (at, (width, height)) = (c.viewport().to_screen(last.bounds().center()), c.window_size());
            at.x > 0. && at.y > 0. && at.x < width && at.y < height
        });
        assert!(at, "the one just added is in sight");
    }
    let all = devices(&bench.1, cx);
    for (i, a) in all.iter().enumerate() {
        assert!(all[i + 1..].iter().all(|b| !covers(a).intersects(&covers(b))));
    }
}

#[gpui_kit::test]
fn dragging_from_the_library_puts_it_exactly_where_it_is_let_go(cx: &mut TestAppContext) {
    let (bench, cx) = bench(one(), cx);
    let from = centre(cx, "library-server");
    let on_it = bench.0.read_with(cx, |b, cx| b.canvas().read(cx).position_of(&"first".into()).unwrap());
    let to = point(on_it.x + px(20.), on_it.y + px(10.));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for i in 1..=8 {
        let t = i as f32 / 8.;
        let at = point(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
        settle(cx);
    }
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    settle(cx);
    let id = devices(&bench.1, cx).pop().unwrap().id;
    let at = bench.0.read_with(cx, |b, cx| b.canvas().read(cx).position_of(&id).unwrap());
    assert!((at.x - to.x).abs() < px(1.) && (at.y - to.y).abs() < px(1.), "{at:?} and not {to:?}");
}

#[gpui_kit::test]
fn copies_cover_nothing(cx: &mut TestAppContext) {
    let (bench, cx) = bench(one(), cx);
    let select = |id: &str, cx: &mut VisualTestContext| {
        let id = Id::from(id);
        bench.1.update(cx, |s, cx| s.select([id].into(), false, cx));
        settle(cx);
    };
    // The same one, over and over.
    for _ in 0..3 {
        select("first", cx);
        press(cx, "secondary-d");
    }
    // Pasted with the pointer right over a device.
    select("first", cx);
    press(cx, "secondary-c");
    let on_it = bench.0.read_with(cx, |b, cx| b.canvas().read(cx).position_of(&"first".into()).unwrap());
    cx.simulate_mouse_move(on_it, None, Modifiers::default());
    press(cx, "secondary-v");
    press(cx, "secondary-v");
    assert_eq!(devices(&bench.1, cx).len(), 6);
    clear_and_in_sight(&bench, cx);
    undone_one_by_one(&bench, 1, cx);
}

#[gpui_kit::test]
fn it_works_on_the_floor_as_well(cx: &mut TestAppContext) {
    let (bench, cx) = bench(one(), cx);
    let canvas = bench.0.read_with(cx, |b, _| b.canvas().clone());
    canvas.update(cx, |c, cx| c.set_plane(Plane::Iso, cx));
    settle(cx);
    for _ in 0..4 {
        click(cx, "library-server");
    }
    let at: Vec<_> = devices(&bench.1, cx).iter().map(|d| Plane::Iso.project(d.bounds().center())).collect();
    for (i, a) in at.iter().enumerate() {
        assert!(at[i + 1..].iter().all(|b| (a.x - b.x).abs() > 60. || (a.y - b.y).abs() > 80.), "{at:?}");
    }
}

#[gpui_kit::test]
fn a_large_design_is_fitted_and_zoomed_back_to(cx: &mut TestAppContext) {
    let mut document = one();
    let layer = document.layers.at(0).unwrap().id.clone();
    document
        .devices
        .insert(Device { id: "far".into(), ..Device::new(DeviceType::Server, 200_000., 90_000., layer) });
    let (bench, cx) = bench(document, cx);
    let shown = |bench: &Bench, cx: &mut VisualTestContext| {
        bench.0.read_with(cx, |b, cx| {
            let canvas = b.canvas().read(cx);
            let (width, height) = canvas.window_size();
            let r = canvas.viewport().visible(width, height);
            r.contains(nexmap_model::Point { x: 0., y: 0. })
                && r.contains(nexmap_model::Point { x: 200_040., y: 90_040. })
        })
    };
    assert!(shown(&bench, cx), "it is all there to begin with");
    let canvas = bench.0.read_with(cx, |b, _| b.canvas().clone());
    let fitted = canvas.read_with(cx, |c, _| c.scale());
    canvas.update(cx, |c, cx| c.zoom(200., cx));
    settle(cx);
    assert!(!shown(&bench, cx));
    // With the wheel, as far out as it goes.
    let middle = canvas.read_with(cx, |c, _| c.position_of(&"first".into())).unwrap();
    let inside = if middle.x > px(300.) && middle.x < px(1000.) { middle } else { point(px(700.), px(400.)) };
    let held = cx.update(|_, cx| Modifiers::secondary_key(cx));
    for _ in 0..400 {
        cx.simulate_event(gpui_kit::ScrollEvent {
            position: inside,
            delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-120.))),
            modifiers: held,
            ..Default::default()
        });
    }
    settle(cx);
    let out = canvas.read_with(cx, |c, _| c.scale());
    assert!((out - fitted).abs() < fitted * 0.02, "{out} and not {fitted}");
    press(cx, "secondary-0");
    assert!(shown(&bench, cx));
}
