//! Vertical wall brackets in the rack designer, with real pointer and key events.

#![allow(clippy::unwrap_used)]

use gpui_kit::{
    AppContext as _, Entity, Focusable as _, Modifiers, MouseButton, Pixels, Point as ScreenPoint,
    TestAppContext, VisualTestContext, point, px, size,
};
use nexmap_app::{editor::Session, rack::RackDesigner};
use nexmap_model::{Device, Document, PortRef, PostType, Rack};
use nexmap_rack::{catalogue::gear, catalogue::rack_kind, layout::frame_height, solid::Outlook};

type View = Entity<RackDesigner>;

fn add(document: &mut Document, id: &str, key: &str, rack: &str, ru: i32) {
    let layer = document.layers.at(0).unwrap().id.clone();
    let mut device: Device = gear(key).unwrap().device(id, layer);
    for (i, port) in device.interfaces.iter_mut().enumerate() {
        port.id = format!("{id}-{i}").as_str().into();
    }
    (device.id, device.rack_id, device.ru) = (id.into(), Some(rack.into()), Some(ru));
    document.devices.insert(device);
}

/// A wall cabinet of 9 units with a panel and a switch.
fn design() -> Document {
    let mut d = Document::new("Test");
    d.racks.insert(Rack { id: "w".into(), ..rack_kind("wall-9u").unwrap().rack("Counter") });
    add(&mut d, "panel", "patch-24", "w", 4);
    add(&mut d, "sw", "sw-24", "w", 2);
    d
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..2 {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
    }
    cx.run_until_parked();
}

fn open(document: Document, cx: &mut TestAppContext) -> (Entity<Session>, View, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::rack::init(cx);
        cx.set_reduce_motion(true);
    });
    let session = cx.new(|_| Session::new(document));
    let shared = session.clone();
    let (view, cx) = cx.add_window_view(|window, cx| RackDesigner::new(shared, window, cx));
    cx.simulate_resize(size(px(1440.), px(900.)));
    settle(cx);
    cx.update(|window, cx| view.focus_handle(cx).focus(window, cx));
    settle(cx);
    (session, view, cx)
}

fn press(cx: &mut VisualTestContext, id: &'static str) {
    let bounds = cx.debug_bounds(id).unwrap_or_else(|| panic!("no {id}"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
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

fn rack(session: &Entity<Session>, cx: &mut VisualTestContext) -> Rack {
    session.read_with(cx, |s, _| Rack::clone(s.document().racks.get("w").unwrap()))
}

fn at_unit(view: &View, ru: i32, cx: &mut VisualTestContext) -> ScreenPoint<Pixels> {
    // Beside the ports and the cables, where gear is taken hold of.
    view.read_with(cx, |v, _| {
        let at = v.unit_point("w", ru).unwrap();
        v.window_point(nexmap_model::Point { x: at.x + 205., ..at })
    })
}

fn port(device: &str, index: usize) -> PortRef {
    PortRef { device_id: device.into(), iface_id: format!("{device}-{index}").as_str().into() }
}

fn unit_of(session: &Entity<Session>, id: &str, cx: &mut VisualTestContext) -> Option<i32> {
    session.read_with(cx, |s, _| s.document().devices.get(id).and_then(|d| d.ru))
}

#[gpui_kit::test]
fn a_cabinet_becomes_a_bracket_in_one_step_and_turns(cx: &mut TestAppContext) {
    let (session, _, cx) = open(design(), cx);
    press(cx, "rack-built-Bracket");
    let now = rack(&session, cx);
    assert_eq!((now.post_type, now.ru_height, now.depth_mm), (Some(PostType::BracketUp), 6, Some(500.)));
    assert_eq!((unit_of(&session, "panel", cx), unit_of(&session, "sw", cx)), (Some(4), Some(2)));
    press(cx, "rack-faces-Left");
    assert_eq!(rack(&session, cx).post_type, Some(PostType::BracketLeft));
    cx.simulate_keystrokes("secondary-z secondary-z");
    settle(cx);
    let back = rack(&session, cx);
    assert_eq!((back.post_type, back.ru_height), (Some(PostType::Wall), 9));
}

#[gpui_kit::test]
fn what_cannot_hang_in_a_bracket_keeps_the_rack_as_it_is(cx: &mut TestAppContext) {
    let mut d = design();
    add(&mut d, "strip", "pdu", "w", 1);
    add(&mut d, "high", "sw-8", "w", 8);
    let (session, _, cx) = open(d, cx);
    let before = rack(&session, cx);
    press(cx, "rack-built-Bracket");
    assert_eq!(rack(&session, cx), before);
    session.read_with(cx, |s, _| assert_eq!(s.editor().undo_label(), None));
}

/// Placing, moving, cabling and deleting, in the flat view and in 3D.
#[gpui_kit::test]
fn gear_in_a_bracket_is_worked_on_as_in_any_rack(cx: &mut TestAppContext) {
    let mut d = design();
    nexmap_rack::mounting::build(&mut d, "w", PostType::BracketUp).unwrap();
    let (session, view, cx) = open(d, cx);
    for (room, new, to) in [(false, 5, 3), (true, 6, 2)] {
        view.update(cx, |v, cx| {
            v.show_in_3d(room, cx);
            if room {
                v.look_from(Outlook::Front, cx);
                // From over it, as somebody looks at ports that face up.
                v.turn_room(0.3, 0.9, cx);
            }
        });
        settle(cx);
        view.update(cx, |v, cx| v.pick_gear("sw-8", cx));
        let spot = at_unit(&view, new, cx);
        cx.simulate_mouse_move(spot, None, Modifiers::default());
        cx.simulate_click(spot, Modifiers::default());
        settle(cx);
        let made = session.read_with(cx, |s, _| s.selection().iter().next().cloned()).unwrap();
        assert_eq!(unit_of(&session, made.as_str(), cx), Some(new), "in 3D: {room}");

        let from = unit_of(&session, "sw", cx).unwrap();
        let (from, spot) = (at_unit(&view, from, cx), at_unit(&view, to, cx));
        drag(cx, from, spot);
        assert_eq!(unit_of(&session, "sw", cx), Some(to), "in 3D: {room}");

        let index = 3 + usize::from(room);
        let ends = [port("panel", index), port("sw", index)].map(|p| {
            view.read_with(cx, |v, _| match room {
                true => v.port_in_room(&p).unwrap(),
                false => v.window_point(v.port_point(&p).unwrap()),
            })
        });
        drag(cx, ends[0], ends[1]);
        let cables = session.read_with(cx, |s, _| s.document().rack_cables.len());
        assert_eq!(cables, 1 + usize::from(room), "in 3D: {room}");

        session.update(cx, |s, cx| s.select([made.clone()].into(), false, cx));
        settle(cx);
        cx.simulate_keystrokes("delete");
        settle(cx);
        assert!(session.read_with(cx, |s, _| s.document().devices.get(made.as_str()).is_none()));
    }
}

#[gpui_kit::test]
fn gear_is_chosen_by_what_hangs_too_and_strips_are_refused(cx: &mut TestAppContext) {
    let mut d = design();
    nexmap_rack::mounting::build(&mut d, "w", PostType::BracketDown).unwrap();
    let (session, view, cx) = open(d, cx);
    // The switch is 290 mm deep and points down, so it is at the lower end.
    let at = view.read_with(cx, |v, _| {
        let first = v.unit_point("w", 1).unwrap();
        let foot = first.y + 60. + 22. + 40.;
        v.window_point(nexmap_model::Point { x: first.x, y: foot + 400. })
    });
    assert!(frame_height(&rack(&session, cx)) > 0.);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    assert_eq!(session.read_with(cx, |s, _| s.selection().clone()), ["sw".into()].into());

    view.update(cx, |v, cx| v.pick_gear("pdu", cx));
    let spot = at_unit(&view, 2, cx);
    cx.simulate_mouse_move(spot, None, Modifiers::default());
    cx.simulate_click(spot, Modifiers::default());
    settle(cx);
    session.read_with(cx, |s, _| {
        assert_eq!((s.document().devices.len(), s.editor().undo_label()), (2, None));
    });
}
