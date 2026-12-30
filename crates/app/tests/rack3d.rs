//! Drives the racks in 3D with real pointer and key events.

#![allow(clippy::unwrap_used)]

use std::{collections::HashSet, f32::consts::PI, time::Duration};

use gpui_kit::{
    AppContext as _, Entity, Focusable as _, Modifiers, MouseButton, Pixels, Point as ScreenPoint,
    ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px, size,
};
use nexmap_app::{
    editor::Session,
    rack::{Lens, RackDesigner},
};
use nexmap_model::{Device, DeviceType, Document, Face, Id, Point, PortRef, Rack, RackCable};
use nexmap_rack::{Feed, Side, catalogue::gear, solid::Outlook};

type View = Entity<RackDesigner>;

fn device(document: &mut Document, id: &str, key: &str, rack: &str, ru: i32) {
    let gear = gear(key).unwrap();
    let layer = document.layers.at(0).unwrap().id.clone();
    let made = gear.device(id, layer);
    let ports = made
        .interfaces
        .iter()
        .enumerate()
        .map(|(i, p)| nexmap_model::Interface { id: format!("{id}-{i}").as_str().into(), ..p.clone() });
    document.devices.insert(Device {
        id: id.into(),
        interfaces: ports.collect(),
        rack_id: Some(rack.into()),
        ru: Some(ru),
        ..made
    });
}

/// Two racks of 12 units. The first has a switch in U10 and a server in U5.
fn design() -> Document {
    let mut document = Document::new("Test");
    for (i, id) in ["r1", "r2"].into_iter().enumerate() {
        document.racks.insert(Rack { id: id.into(), order: Some(i as f64), ..Rack::new(id, 12) });
    }
    device(&mut document, "sw", "sw-24", "r1", 10);
    device(&mut document, "srv", "server-1u", "r1", 5);
    document
}

/// The same with the ports of the server in front, as in designs from before units had a back.
fn with_front_ports(mut document: Document) -> Document {
    document.devices.update("srv", |d| {
        d.parts.clear();
        d.interfaces.truncate(2);
        d.interfaces.iter_mut().for_each(|p| (p.side, p.part_id) = (None, None));
    });
    document
}

/// Opens the racks in 3D, looking from a corner.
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
    cx.simulate_keystrokes("3");
    settle(cx);
    assert!(view.read_with(cx, |v, _| v.is_in_3d()));
    (session, view, cx)
}

fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn on_floor(view: &View, at: Point, cx: &mut VisualTestContext) -> ScreenPoint<Pixels> {
    view.read_with(cx, |v, _| v.window_point(at))
}

fn port(device: &str, index: usize) -> PortRef {
    PortRef { device_id: device.into(), iface_id: format!("{device}-{index}").as_str().into() }
}

fn at_port(view: &View, device: &str, index: usize, cx: &mut VisualTestContext) -> ScreenPoint<Pixels> {
    view.read_with(cx, |v, _| v.port_in_room(&port(device, index))).unwrap()
}

fn drag(cx: &mut VisualTestContext, from: ScreenPoint<Pixels>, to: ScreenPoint<Pixels>) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for step in 1..=8 {
        let t = step as f32 / 8.;
        let at = point(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
    }
}

fn drop_at(cx: &mut VisualTestContext, at: ScreenPoint<Pixels>) {
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    settle(cx);
}

fn slot(session: &Entity<Session>, id: &str, cx: &mut VisualTestContext) -> (String, i32) {
    session.read_with(cx, |s, _| {
        let d = s.document().devices.get(id).unwrap();
        (d.rack_id.as_ref().map(ToString::to_string).unwrap_or_default(), d.ru.unwrap_or(0))
    })
}

fn selected(session: &Entity<Session>, cx: &mut VisualTestContext) -> HashSet<Id> {
    session.read_with(cx, |s, _| s.selection().clone())
}

/// A place on the unit's front that is not one of its ports.
fn grip(view: &View, rack: &str, ru: i32, cx: &mut VisualTestContext) -> ScreenPoint<Pixels> {
    let at = view.read_with(cx, |v, _| v.unit_point(rack, ru)).unwrap();
    on_floor(view, Point { x: at.x - 205., ..at }, cx)
}

fn bearing(view: &View, cx: &mut VisualTestContext) -> (f32, f32) {
    view.read_with(cx, |v, _| v.bearing())
}

/// Bare floor, far from the racks and from the tools.
const FLOOR: (f32, f32) = (290., 780.);

#[gpui_kit::test]
fn dragging_the_floor_turns_and_a_click_on_it_clears(cx: &mut TestAppContext) {
    let (session, view, cx) = open(design(), cx);
    session.update(cx, |s, cx| s.select(HashSet::from(["sw".into()]), false, cx));
    let before = bearing(&view, cx);
    let from = point(px(FLOOR.0), px(FLOOR.1));
    let to = from + point(px(120.), px(40.));
    drag(cx, from, to);
    drop_at(cx, to);
    let after = bearing(&view, cx);
    assert!(after.0 < before.0 - 0.4 && after.1 > before.1 + 0.1, "{before:?} {after:?}");
    assert_eq!(selected(&session, cx).len(), 1, "turning leaves the selection alone");
    cx.simulate_click(from, Modifiers::default());
    settle(cx);
    assert!(selected(&session, cx).is_empty());
    assert_eq!(bearing(&view, cx), after);
}

#[gpui_kit::test]
fn the_right_button_turns_even_on_top_of_gear(cx: &mut TestAppContext) {
    let (session, view, cx) = open(design(), cx);
    let before = bearing(&view, cx);
    let from = grip(&view, "r1", 5, cx);
    cx.simulate_mouse_down(from, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_move(from + point(px(80.), px(0.)), MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(from + point(px(80.), px(0.)), MouseButton::Right, Modifiers::default());
    settle(cx);
    assert!((bearing(&view, cx).0 - before.0).abs() > 0.3);
    assert_eq!(slot(&session, "srv", cx), ("r1".into(), 5));
}

#[gpui_kit::test]
fn a_device_moves_within_and_between_racks_in_one_step(cx: &mut TestAppContext) {
    let (session, view, cx) = open(design(), cx);
    let (from, to) = (grip(&view, "r1", 5, cx), grip(&view, "r1", 8, cx));
    drag(cx, from, to);
    drop_at(cx, to);
    assert_eq!(slot(&session, "srv", cx), ("r1".into(), 8));
    // Whoever meant to turn the view is told, with a way back.
    let said = view.read_with(cx, |v, _| v.notice_words()).unwrap();
    assert!(said.contains("to U8, front") && said.contains("turn the view"), "{said}");
    let (from, to) = (grip(&view, "r1", 8, cx), grip(&view, "r2", 2, cx));
    drag(cx, from, to);
    drop_at(cx, to);
    assert_eq!(slot(&session, "srv", cx), ("r2".into(), 2));
    cx.simulate_keystrokes("secondary-z");
    settle(cx);
    assert_eq!(slot(&session, "srv", cx), ("r1".into(), 8));
}

#[gpui_kit::test]
fn a_locked_device_stays_and_escape_puts_a_moving_one_back(cx: &mut TestAppContext) {
    let mut document = design();
    document.devices.update("srv", |d| d.locked = Some(true));
    let (session, view, cx) = open(document, cx);
    let (from, to) = (grip(&view, "r1", 5, cx), grip(&view, "r1", 8, cx));
    drag(cx, from, to);
    drop_at(cx, to);
    assert_eq!(slot(&session, "srv", cx), ("r1".into(), 5));

    let from = grip(&view, "r1", 10, cx);
    drag(cx, from, to);
    cx.simulate_keystrokes("escape");
    drop_at(cx, to);
    assert_eq!(slot(&session, "sw", cx), ("r1".into(), 10));
    session.read_with(cx, |s, _| assert_eq!(s.editor().undo_label(), None));
}

#[gpui_kit::test]
fn gear_from_the_library_goes_where_it_is_pointed(cx: &mut TestAppContext) {
    let (session, view, cx) = open(design(), cx);
    let from = cx.debug_bounds("rack-gear-sw-48").expect("the library").center();
    let to = grip(&view, "r2", 7, cx);
    drag(cx, from, to);
    drop_at(cx, to);
    let id = selected(&session, cx).into_iter().next().expect("what was placed is selected");
    assert_eq!(slot(&session, id.as_str(), cx), ("r2".into(), 7));

    // A power strip belongs at the back, so the view goes round to it.
    view.update(cx, |v, cx| v.pick_gear("pdu-full", cx));
    settle(cx);
    assert_eq!(view.read_with(cx, |v, _| v.side()), Side::Rear);
    assert!(bearing(&view, cx).0.cos() < 0.);
    let at = grip(&view, "r2", 4, cx);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    let id = selected(&session, cx).into_iter().next().unwrap();
    session.read_with(cx, |s, _| {
        assert_eq!(s.document().devices.get(id.as_str()).unwrap().side, Some(Face::Rear));
    });
}

#[gpui_kit::test]
fn ports_are_joined_by_dragging_and_a_cable_is_chosen_by_a_click(cx: &mut TestAppContext) {
    let (session, view, cx) = open(with_front_ports(design()), cx);
    let (from, to) = (at_port(&view, "sw", 3, cx), at_port(&view, "srv", 0, cx));
    drag(cx, from, to);
    drop_at(cx, to);
    session.read_with(cx, |s, _| {
        let cable = s.document().rack_cables.at(0).expect("a cable");
        assert_eq!((&cable.a_end, &cable.b_end), (&port("sw", 3), &port("srv", 0)));
    });
    let at = at_port(&view, "sw", 3, cx);
    cx.simulate_click(at, Modifiers::default());
    cx.simulate_keystrokes("delete");
    settle(cx);
    session.read_with(cx, |s, _| {
        assert!(s.document().rack_cables.is_empty());
        assert_eq!(s.document().devices.len(), 2);
    });
}

#[gpui_kit::test]
fn resting_on_a_port_lights_the_run(cx: &mut TestAppContext) {
    let mut document = design();
    let cable = RackCable::new(port("sw", 0), port("srv", 0), "#059669");
    document.rack_cables.insert(RackCable { id: "one".into(), ..cable });
    let (_, view, cx) = open(document, cx);
    let at = at_port(&view, "sw", 0, cx);
    cx.simulate_mouse_move(at, None, Modifiers::default());
    settle(cx);
    assert_eq!(view.read_with(cx, |v, _| v.lit_run().to_vec()), [Id::from("one")]);
    cx.simulate_mouse_move(point(px(FLOOR.0), px(FLOOR.1)), None, Modifiers::default());
    assert!(view.read_with(cx, |v, _| v.lit_run().is_empty()));
    // It is somewhere else once the view turns, also when the pointer rests.
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_keystrokes("secondary-right");
    assert!(view.read_with(cx, |v, _| v.lit_run().is_empty()));
}

#[gpui_kit::test]
fn the_keyboard_turns_tilts_and_goes_to_each_view(cx: &mut TestAppContext) {
    let (session, view, cx) = open(design(), cx);
    let views = [
        ("6", Outlook::Front, Side::Front),
        ("7", Outlook::Rear, Side::Rear),
        ("8", Outlook::Left, Side::Rear),
        ("9", Outlook::Right, Side::Rear),
        ("5", Outlook::Corner, Side::Front),
    ];
    for (key, outlook, side) in views {
        cx.simulate_keystrokes(key);
        settle(cx);
        let ((yaw, pitch), wanted) = (bearing(&view, cx), outlook.angles());
        assert!((yaw.cos() - wanted.0.cos()).abs() < 1e-3 && (pitch - wanted.1).abs() < 1e-3, "{key}");
        assert_eq!(view.read_with(cx, |v, _| v.side()), side, "{key}: from a side, the side worked on stays");
    }
    let before = bearing(&view, cx);
    cx.simulate_keystrokes("secondary-right secondary-right secondary-up");
    settle(cx);
    let after = bearing(&view, cx);
    assert!((after.0 - before.0 - PI / 6.).abs() < 1e-3 && after.1 > before.1);
    // The keys of the flat view still work on the gear.
    cx.simulate_keystrokes("down");
    assert_eq!(selected(&session, cx), HashSet::from(["sw".into()]));
    cx.simulate_keystrokes("alt-up f");
    settle(cx);
    assert_eq!(slot(&session, "sw", cx).1, 11);
    assert_eq!(view.read_with(cx, |v, _| v.side()), Side::Rear);
    cx.simulate_keystrokes("3");
    assert!(!view.read_with(cx, |v, _| v.is_in_3d()));
}

#[gpui_kit::test]
fn a_wheel_zooms_and_two_fingers_turn(cx: &mut TestAppContext) {
    let (_, view, cx) = open(design(), cx);
    let at = point(px(700.), px(500.));
    let width = |cx: &mut VisualTestContext| {
        let (a, b) = (grip(&view, "r1", 3, cx), grip(&view, "r1", 9, cx));
        f32::from(a.y - b.y).abs()
    };
    let (tall, before) = (width(cx), bearing(&view, cx));
    let scroll = |delta, cx: &mut VisualTestContext| {
        cx.simulate_event(ScrollEvent { position: at, delta, ..Default::default() });
        settle(cx);
    };
    scroll(ScrollDelta::Lines(point(0., 3.)), cx);
    assert!(width(cx) > tall * 1.1, "{} {tall}", width(cx));
    assert_eq!(bearing(&view, cx), before);
    scroll(ScrollDelta::Pixels(point(px(60.), px(0.))), cx);
    assert!((bearing(&view, cx).0 - before.0).abs() > 0.1);
}

#[gpui_kit::test]
fn turning_while_near_backs_off_from_the_sides_and_comes_back(cx: &mut TestAppContext) {
    let (_, view, cx) = open(design(), cx);
    cx.simulate_keystrokes("6");
    let (position, delta) = (point(px(700.), px(450.)), ScrollDelta::Lines(point(0., 5.)));
    (0..12).for_each(|_| cx.simulate_event(ScrollEvent { position, delta, ..Default::default() }));
    settle(cx);
    let near = view.read_with(cx, |v, _| v.room_scale());
    cx.simulate_keystrokes("secondary-right secondary-right secondary-right");
    settle(cx);
    let beside = view.read_with(cx, |v, _| v.room_scale());
    assert!(beside < near * 0.6, "{near} {beside}: plain metal would fill the view");
    // Once round, it stayed that far off before the front as well.
    (0..21).for_each(|_| cx.simulate_keystrokes("secondary-right"));
    settle(cx);
    let round = view.read_with(cx, |v, _| v.room_scale());
    assert!((round / near - 1.).abs() < 0.01, "{near} {round}: turned on, it is as near as before");
    // Somebody who zooms out beside it means that.
    (0..6).for_each(|_| cx.simulate_keystrokes("secondary-right"));
    let away = ScrollEvent { position, delta: ScrollDelta::Lines(point(0., -5.)), ..Default::default() };
    cx.simulate_event(away);
    settle(cx);
    let out = view.read_with(cx, |v, _| v.room_scale());
    (0..18).for_each(|_| cx.simulate_keystrokes("secondary-right"));
    settle(cx);
    let front = view.read_with(cx, |v, _| v.room_scale());
    assert!((front / out - 1.).abs() < 0.01, "{out} {front}");
}

#[gpui_kit::test]
fn views_change_smoothly_unless_motion_is_reduced(cx: &mut TestAppContext) {
    let (_, view, cx) = open(design(), cx);
    cx.update(|_, cx| cx.set_reduce_motion(false));
    let before = bearing(&view, cx).0;
    view.update(cx, |v, cx| v.look_from(Outlook::Front, cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!((bearing(&view, cx).0 - before).abs() < 0.2, "it sets off from where it was");
    cx.executor().advance_clock(Duration::from_millis(700));
    settle(cx);
    assert!(bearing(&view, cx).0.abs() < 1e-3);
    cx.update(|_, cx| cx.set_reduce_motion(true));
    view.update(cx, |v, cx| v.look_from(Outlook::Rear, cx));
    settle(cx);
    assert!(bearing(&view, cx).0.cos() < -0.99);
}

/// A damaged or odd file must never stop the screen from drawing.
#[gpui_kit::test]
fn odd_documents_draw_from_every_side(cx: &mut TestAppContext) {
    let mut document = design();
    document.racks.insert(Rack { ru_height: 1000, ..Rack { id: "tall".into(), ..Rack::new("", 1) } });
    document.devices.update("srv", |d| {
        d.ru = Some(i32::MAX);
        d.ru_span = Some(i32::MAX);
        d.name = "\u{0}\n😀 é".repeat(400);
        d.depth_mm = Some(f64::MAX);
    });
    let layer = document.layers.at(0).unwrap().id.clone();
    let lost =
        Device { rack_id: Some("gone".into()), ru: Some(-5), ..Device::new(DeviceType::Ups, 0., 0., layer) };
    document.devices.insert(lost);
    document.rack_cables.insert(RackCable::new(port("sw", 0), port("nobody", 9), "not a colour"));
    document.rack_cables.insert(RackCable::new(port("sw", 1), port("sw", 1), "#fff"));
    document.rack_cables.insert(RackCable::new(port("sw", 2), port("srv", 1), ""));
    let (session, view, cx) = open(document, cx);
    for single in [false, true] {
        for outlook in Outlook::ALL {
            view.update(cx, |v, cx| {
                v.show_single(single, cx);
                v.look_from(outlook, cx);
                v.toggle_doors(cx);
                v.toggle_sides(cx);
                v.colour_by(Lens::Feed, cx);
                v.fail_feed(Some(Feed::A), cx);
            });
            settle(cx);
        }
    }
    cx.simulate_keystrokes(
        "a right right down down alt-up n c v f s d secondary-= secondary-= secondary-shift-up",
    );
    session.update(cx, |s, cx| s.select_all(cx));
    for (w, h) in [(880., 600.), (40., 30.)] {
        cx.simulate_resize(size(px(w), px(h)));
        settle(cx);
    }
    session.update(cx, |s, cx| s.edit("Clear", cx, |d| *d = Document::new("Empty")));
    settle(cx);
}

#[gpui_kit::test]
fn what_is_kept_is_drawn_again_when_the_design_changes(cx: &mut TestAppContext) {
    // Unlike the other tests, this one does not ask for everything to be drawn.
    let settle = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    };
    let (session, _, cx) = open(design(), cx);
    session.update(cx, |s, cx| {
        s.edit("Rename", cx, |d| {
            d.devices.update("sw", |x| x.ru = Some(1));
        });
        s.select(HashSet::from(["sw".into()]), false, cx);
    });
    settle(cx);
    assert!(cx.debug_bounds("rack-inspector-1").is_some());
    session.update(cx, |s, cx| s.select(HashSet::new(), false, cx));
    settle(cx);
    assert!(cx.debug_bounds("rack-inspector-1").is_none());
}

#[gpui_kit::test]
fn a_new_note_is_written_on_the_flat_drawing(cx: &mut TestAppContext) {
    let (session, view, cx) = open(design(), cx);
    view.update_in(cx, |v, window, cx| v.add_note(window, cx));
    settle(cx);
    assert!(view.read_with(cx, |v, _| !v.is_in_3d() && v.is_single()), "notes are drawn there");
    cx.simulate_input("Swap on Friday");
    session.read_with(cx, |s, _| {
        assert!(format!("{:?}", s.document().objects.iter().next().unwrap()).contains("Swap on Friday"));
    });
}

#[gpui_kit::test]
fn ports_that_take_something_in_between_ask_in_3d_too(cx: &mut TestAppContext) {
    let mut document = with_front_ports(design());
    document.devices.update("sw", |d| {
        d.interfaces.iter_mut().for_each(|p| p.kind = Some("SFP+".into()));
    });
    document.devices.update("srv", |d| d.interfaces[0].kind = Some("RJ45".into()));
    let (session, view, cx) = open(document, cx);
    let (from, to) = (at_port(&view, "sw", 3, cx), at_port(&view, "srv", 0, cx));
    drag(cx, from, to);
    drop_at(cx, to);
    let made = session.read_with(cx, |s, _| s.document().rack_cables.len());
    assert!(view.read_with(cx, |v, _| v.is_asking()), "{made} cables");
    cx.simulate_keystrokes("enter");
    settle(cx);
    session.read_with(cx, |s, _| {
        assert_eq!(s.document().rack_cables.len(), 1);
        assert!(s.document().devices.get("sw").unwrap().interfaces[3].module.is_some());
    });
    cx.simulate_keystrokes("secondary-z");
    settle(cx);
    session.read_with(cx, |s, _| assert_eq!(s.document().rack_cables.len(), 0));
}
