//! Drives the rack designer with real pointer and key events.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, collections::HashSet, rc::Rc};

use gpui_kit::{
    AppContext as _, Entity, Focusable as _, Modifiers, MouseButton, Pixels, Point as ScreenPoint,
    TestAppContext, VisualTestContext, point, px, size, test::TestWindowExt as _,
};
use nexmap_app::{
    editor::Session,
    rack::{Lens, RackDesigner, RackEvent, Schedule},
};
use nexmap_model::{Device, DeviceType, Document, Face, Id, Link, Point, PortRef, PowerFeed, Rack};
use nexmap_rack::{
    Feed, Side,
    catalogue::gear,
    placement::{Slot, unplaced},
};

type View = Entity<RackDesigner>;
type Events = Rc<RefCell<Vec<RackEvent>>>;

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
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn on_floor(view: &View, at: Point, cx: &mut VisualTestContext) -> ScreenPoint<Pixels> {
    view.read_with(cx, |v, _| v.window_point(at))
}

/// The middle of a rack unit in the window.
fn unit(view: &View, rack: &str, ru: i32, cx: &mut VisualTestContext) -> ScreenPoint<Pixels> {
    let at = view.read_with(cx, |v, _| v.unit_point(rack, ru)).unwrap();
    on_floor(view, at, cx)
}

fn port(device: &str, index: usize) -> PortRef {
    PortRef { device_id: device.into(), iface_id: format!("{device}-{index}").as_str().into() }
}

fn at_port(view: &View, device: &str, index: usize, cx: &mut VisualTestContext) -> ScreenPoint<Pixels> {
    let at = view.read_with(cx, |v, _| v.port_point(&port(device, index))).unwrap();
    on_floor(view, at, cx)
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

fn count(session: &Entity<Session>, cx: &mut VisualTestContext) -> usize {
    session.read_with(cx, |s, _| s.document().devices.len())
}

fn selected(session: &Entity<Session>, cx: &mut VisualTestContext) -> HashSet<Id> {
    session.read_with(cx, |s, _| s.selection().clone())
}

#[gpui_kit::test]
fn an_empty_project_offers_racks_and_pressing_one_adds_it(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(Document::new("Test"), cx);
    let card = cx.debug_bounds("rack-template-home-lab-6u").expect("a template to pick");
    cx.simulate_click(card.center(), Modifiers::default());
    settle(cx);
    session.read_with(cx, |s, _| {
        assert_eq!(s.document().racks.at(0).unwrap().ru_height, 6);
        assert_eq!(s.document().devices.len(), 5);
        assert_eq!(s.editor().undo_label(), Some("Add rack from template"));
    });
    assert!(view.read_with(cx, |v, _| v.is_single()), "a first rack is shown close up");
}

#[gpui_kit::test]
fn gear_dragged_from_the_library_lands_where_it_is_dropped(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    let from = cx.debug_bounds("rack-gear-sw-48").expect("the library").center();
    let to = unit(&view, "r2", 7, cx);
    drag(cx, from, to);
    drop_at(cx, to);
    let added = selected(&session, cx);
    assert_eq!(added.len(), 1, "what was placed is selected");
    let id = added.into_iter().next().unwrap();
    assert_eq!(slot(&session, id.as_str(), cx), ("r2".into(), 7));

    view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(count(&session, cx), 2);
}

#[gpui_kit::test]
fn gear_dropped_outside_a_rack_goes_back(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    let from = cx.debug_bounds("rack-gear-sw-48").unwrap().center();
    drag(cx, from, point(from.x + px(30.), from.y));
    drop_at(cx, point(from.x + px(30.), from.y));
    assert_eq!(count(&session, cx), 2);
    // Nothing is left in the hand either.
    let at = unit(&view, "r2", 3, cx);
    cx.simulate_click(at, Modifiers::default());
    assert_eq!(count(&session, cx), 2);
}

#[gpui_kit::test]
fn a_click_picks_gear_and_a_second_click_places_it(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    let gear = cx.debug_bounds("rack-gear-sw-8").unwrap().center();
    cx.simulate_click(gear, Modifiers::default());
    let at = unit(&view, "r1", 2, cx);
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    assert_eq!(count(&session, cx), 3);
    let id = selected(&session, cx).into_iter().next().unwrap();
    assert_eq!(slot(&session, id.as_str(), cx), ("r1".into(), 2));
}

#[gpui_kit::test]
fn a_taken_slot_sends_gear_to_the_nearest_free_one(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    view.update(cx, |v, cx| v.pick_gear("sw-8", cx));
    let at = unit(&view, "r1", 5, cx);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    let id = selected(&session, cx).into_iter().next().unwrap();
    assert_eq!(slot(&session, id.as_str(), cx), ("r1".into(), 4));
}

#[gpui_kit::test]
fn a_full_rack_takes_nothing(cx: &mut TestAppContext) {
    let mut document = design();
    for ru in (1..=12).filter(|ru| ![5, 10].contains(ru)) {
        device(&mut document, &format!("fill-{ru}"), "server-1u", "r1", ru);
    }
    let (session, view, _, cx) = open(document, cx);
    view.update(cx, |v, cx| v.pick_gear("sw-8", cx));
    let at = unit(&view, "r1", 5, cx);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    assert_eq!(count(&session, cx), 12);
    session.read_with(cx, |s, _| assert_eq!(s.editor().undo_label(), None));
}

#[gpui_kit::test]
fn a_device_moves_within_and_between_racks_in_one_step(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    // The left end of the unit, clear of its ports.
    let grip = |at: ScreenPoint<Pixels>| point(at.x - px(60.), at.y);
    let (from, to) = (grip(unit(&view, "r1", 5, cx)), grip(unit(&view, "r1", 8, cx)));
    drag(cx, from, to);
    drop_at(cx, to);
    assert_eq!(slot(&session, "srv", cx), ("r1".into(), 8));

    let (from, to) = (to, grip(unit(&view, "r2", 1, cx)));
    drag(cx, from, to);
    drop_at(cx, to);
    assert_eq!(slot(&session, "srv", cx), ("r2".into(), 1));
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(slot(&session, "srv", cx), ("r1".into(), 8));
}

#[gpui_kit::test]
fn escape_during_a_move_leaves_everything_where_it_was(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    let (from, to) = (unit(&view, "r1", 5, cx), unit(&view, "r2", 5, cx));
    let from = point(from.x - px(60.), from.y);
    drag(cx, from, to);
    cx.simulate_keystrokes("escape");
    drop_at(cx, to);
    assert_eq!(slot(&session, "srv", cx), ("r1".into(), 5));
    session.read_with(cx, |s, _| assert_eq!(s.editor().undo_label(), None));
}

#[gpui_kit::test]
fn selected_devices_move_together_or_not_at_all(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    session.update(cx, |s, cx| s.select(HashSet::from(["sw".into(), "srv".into()]), false, cx));
    let grip = |at: ScreenPoint<Pixels>| point(at.x - px(60.), at.y);
    let (from, to) = (grip(unit(&view, "r1", 5, cx)), grip(unit(&view, "r2", 3, cx)));
    drag(cx, from, to);
    drop_at(cx, to);
    assert_eq!(slot(&session, "srv", cx), ("r2".into(), 3));
    assert_eq!(slot(&session, "sw", cx), ("r2".into(), 8));

    // One of them would end above the rack, so neither moves.
    let (from, to) = (to, grip(unit(&view, "r2", 10, cx)));
    drag(cx, from, to);
    drop_at(cx, to);
    assert_eq!(slot(&session, "srv", cx), ("r2".into(), 3));
    assert_eq!(slot(&session, "sw", cx), ("r2".into(), 8));
}

#[gpui_kit::test]
fn dragging_from_port_to_port_makes_a_cable(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    let (from, to) = (at_port(&view, "sw", 3, cx), at_port(&view, "srv", 0, cx));
    drag(cx, from, to);
    drop_at(cx, to);
    session.read_with(cx, |s, _| {
        let cable = s.document().rack_cables.at(0).expect("a cable");
        assert_eq!((&cable.a_end, &cable.b_end), (&port("sw", 3), &port("srv", 0)));
        assert!(cable.length_ft.is_some(), "its length is estimated");
    });

    // A port that is in use cannot take another.
    let (from, to) = (at_port(&view, "sw", 5, cx), at_port(&view, "srv", 0, cx));
    drag(cx, from, to);
    drop_at(cx, to);
    session.read_with(cx, |s, _| assert_eq!(s.document().rack_cables.len(), 1));

    // The new cable is chosen, so Delete removes it and not the gear.
    let at = at_port(&view, "sw", 3, cx);
    cx.simulate_click(at, Modifiers::default());
    cx.simulate_keystrokes("delete");
    session.read_with(cx, |s, _| {
        assert!(s.document().rack_cables.is_empty());
        assert_eq!(s.document().devices.len(), 2);
    });
}

#[gpui_kit::test]
fn the_keyboard_alone_can_choose_move_and_unmount(cx: &mut TestAppContext) {
    let (session, _, _, cx) = open(design(), cx);
    cx.simulate_keystrokes("down");
    assert_eq!(selected(&session, cx), HashSet::from(["sw".into()]));
    cx.simulate_keystrokes("down alt-up alt-up");
    assert_eq!(slot(&session, "srv", cx), ("r1".into(), 7));
    cx.simulate_keystrokes("shift-up alt-down");
    assert_eq!((slot(&session, "srv", cx).1, slot(&session, "sw", cx).1), (6, 9));
    cx.simulate_keystrokes("u");
    session.read_with(cx, |s, _| assert_eq!(unplaced(s.document()).len(), 2));
}

#[gpui_kit::test]
fn the_keyboard_alone_can_place_gear(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    view.update(cx, |v, cx| v.pick_gear("sw-8", cx));
    // The lowest free unit, up past the server, into the next rack.
    cx.simulate_keystrokes("up up up up up right enter");
    settle(cx);
    let id = selected(&session, cx).into_iter().next().expect("something placed");
    assert_eq!(slot(&session, id.as_str(), cx), ("r2".into(), 6));
}

#[gpui_kit::test]
fn typing_in_a_field_is_kept_when_something_else_is_chosen(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    view.update(cx, |v, cx| v.reveal(&"sw".into(), cx));
    settle(cx);
    view.update_in(cx, |v, window, cx| v.type_name("core-sw", window, cx));
    // Choosing another device must not lose the name, nor give it to that one.
    let at = unit(&view, "r1", 5, cx);
    cx.simulate_click(point(at.x - px(60.), at.y), Modifiers::default());
    settle(cx);
    session.read_with(cx, |s, _| {
        assert_eq!(s.document().devices.get("sw").unwrap().name, "core-sw");
        assert_eq!(s.document().devices.get("srv").unwrap().name, "srv");
    });
}

#[gpui_kit::test]
fn enter_in_the_find_box_walks_through_the_matches(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    cx.simulate_keystrokes("/");
    cx.simulate_input("s");
    settle(cx);
    cx.simulate_keystrokes("enter");
    assert_eq!(selected(&session, cx), HashSet::from(["sw".into()]));
    cx.simulate_keystrokes("enter");
    assert_eq!(selected(&session, cx), HashSet::from(["srv".into()]));
    cx.simulate_keystrokes("shift-enter");
    assert_eq!(selected(&session, cx), HashSet::from(["sw".into()]));
    // Escape clears it and gives the keyboard back to the racks.
    cx.simulate_keystrokes("escape down");
    assert_eq!(selected(&session, cx), HashSet::from(["srv".into()]));
    let _ = view;
}

#[gpui_kit::test]
fn a_failed_feed_can_be_shown_and_restored(cx: &mut TestAppContext) {
    let (_, view, _, cx) = open(design(), cx);
    cx.simulate_keystrokes("a");
    assert_eq!(view.read_with(cx, |v, _| v.failed_feed()), Some(Feed::A));
    cx.simulate_keystrokes("b");
    assert_eq!(view.read_with(cx, |v, _| v.failed_feed()), Some(Feed::B));
    cx.simulate_keystrokes("b");
    assert_eq!(view.read_with(cx, |v, _| v.failed_feed()), None);
}

#[gpui_kit::test]
fn a_parts_list_is_mounted_in_the_rack_on_show(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    view.update_in(cx, |v, window, cx| {
        v.open_parts_list(window, cx);
        v.paste_parts("2x 24-port switch\nnothing we know", window, cx);
    });
    settle(cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("rack-mount-parts", cx);
    });
    settle(cx);
    assert_eq!(count(&session, cx), 4);
    session.read_with(cx, |s, _| assert_eq!(s.editor().undo_label(), Some("Mount parts list")));
}

#[gpui_kit::test]
fn links_on_the_diagram_become_cables(cx: &mut TestAppContext) {
    let mut document = design();
    let layer = document.layers.at(0).unwrap().id.clone();
    document.links.insert(Link::new("sw".into(), "srv".into(), layer));
    let (session, view, _, cx) = open(document, cx);
    view.update_in(cx, |v, window, cx| {
        v.open_patch(window, cx);
        v.apply_patch(window, cx);
    });
    session.read_with(cx, |s, _| assert_eq!(s.document().rack_cables.len(), 1));
}

#[gpui_kit::test]
fn a_deleted_rack_leaves_its_gear_waiting(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("rack-export", cx);
    });
    view.update(cx, |v, cx| v.delete_current_rack(cx));
    settle(cx);
    session.read_with(cx, |s, _| {
        assert_eq!(s.document().racks.len(), 1);
        assert_eq!(unplaced(s.document()).len(), 2);
    });
    let now = view.read_with(cx, |v, _| v.current_rack().cloned());
    assert_eq!(now, Some("r2".into()));
    // Undo brings the rack back with everything in it.
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(slot(&session, "sw", cx), ("r1".into(), 10));
}

#[gpui_kit::test]
fn the_rest_of_the_app_is_told_what_it_has_to_do(cx: &mut TestAppContext) {
    let (_, _, events, cx) = open(design(), cx);
    for button in ["rack-diagram", "rack-export", "rack-home"] {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(button, cx);
        });
        settle(cx);
    }
    let heard = events.borrow().clone();
    assert_eq!(heard, [RackEvent::OpenDiagram, RackEvent::Export { rack: None }, RackEvent::GoHome]);
}

#[gpui_kit::test]
fn gear_on_the_rear_is_placed_and_found_from_the_rear(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    // A power strip belongs at the back, so picking one turns the racks round.
    view.update(cx, |v, cx| v.pick_gear("pdu-full", cx));
    assert_eq!(view.read_with(cx, |v, _| v.side()), Side::Rear);
    let at = unit(&view, "r2", 6, cx);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    let id = selected(&session, cx).into_iter().next().unwrap();
    session.read_with(cx, |s, _| {
        let strip = s.document().devices.get(id.as_str()).unwrap();
        assert_eq!((strip.side.clone(), Slot::of(strip).span), (Some(Face::Rear), 12));
        assert_eq!(strip.power_feed, Some(PowerFeed::A));
    });
}

#[gpui_kit::test]
fn half_width_gear_goes_to_the_half_under_the_pointer(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    view.update(cx, |v, cx| v.pick_gear("sw-4", cx));
    cx.simulate_keystrokes("h");
    let at = unit(&view, "r2", 4, cx);
    cx.simulate_click(point(at.x + px(50.), at.y), Modifiers::default());
    settle(cx);
    let id = selected(&session, cx).into_iter().next().unwrap();
    session.read_with(cx, |s, _| {
        let placed = s.document().devices.get(id.as_str()).unwrap();
        assert_eq!(placed.bay, Some(nexmap_model::Bay::Right));
    });
}

/// A damaged or odd file must never stop the screen from drawing.
#[gpui_kit::test]
fn odd_documents_draw_in_every_view(cx: &mut TestAppContext) {
    let mut document = design();
    document.racks.insert(Rack { ru_height: 1000, ..Rack { id: "tall".into(), ..Rack::new("", 1) } });
    document.devices.update("srv", |d| {
        d.ru = Some(i32::MAX);
        d.ru_span = Some(i32::MAX);
        d.name = "\u{0}\n😀 é".repeat(400);
        d.watts = Some(f64::NAN);
    });
    let layer = document.layers.at(0).unwrap().id.clone();
    let lost =
        Device { rack_id: Some("gone".into()), ru: Some(-5), ..Device::new(DeviceType::Ups, 0., 0., layer) };
    document.devices.insert(lost);
    document.rack_cables.insert(nexmap_model::RackCable::new(
        port("sw", 0),
        port("nobody", 9),
        "not a colour",
    ));
    document.rack_cables.insert(nexmap_model::RackCable::new(port("sw", 1), port("sw", 1), "#fff"));
    let (session, view, _, cx) = open(document, cx);
    for single in [false, true] {
        for side in [Side::Rear, Side::Front] {
            for schedule in [Schedule::Cables, Schedule::Cords, Schedule::Sources, Schedule::Materials] {
                view.update(cx, |v, cx| {
                    v.show_single(single, cx);
                    v.show_side(side, cx);
                    v.show_schedule(Some(schedule), cx);
                    v.colour_by(Lens::Feed, cx);
                });
                settle(cx);
            }
        }
    }
    cx.simulate_keystrokes("a right right down down alt-up n c v f");
    session.update(cx, |s, cx| s.select_all(cx));
    cx.simulate_resize(size(px(880.), px(600.)));
    settle(cx);
    cx.simulate_resize(size(px(40.), px(30.)));
    settle(cx);
}

#[gpui_kit::test]
fn resting_on_a_port_lights_the_whole_run_through_a_panel(cx: &mut TestAppContext) {
    let mut document = design();
    device(&mut document, "panel", "patch-24", "r1", 12);
    // The panel's first two ports are the two faces of one position.
    document.devices.update("panel", |d| {
        d.interfaces[0].through_to = Some("panel-1".into());
        d.interfaces[1].through_to = Some("panel-0".into());
    });
    for (id, a, b) in [("one", port("sw", 0), port("panel", 0)), ("two", port("panel", 1), port("srv", 0))] {
        let cable = nexmap_model::RackCable::new(a, b, "#059669");
        document.rack_cables.insert(nexmap_model::RackCable { id: id.into(), ..cable });
    }
    let (_, view, _, cx) = open(document, cx);
    let lit = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.lit_run().to_vec());
    for (device, index, run) in
        [("sw", 0, ["one", "two"]), ("panel", 1, ["one", "two"]), ("srv", 0, ["two", "one"])]
    {
        let at = at_port(&view, device, index, cx);
        cx.simulate_mouse_move(at, None, Modifiers::default());
        assert_eq!(lit(cx), run.map(Id::from), "from {device}");
        cx.simulate_mouse_move(point(at.x, px(880.)), None, Modifiers::default());
        assert!(lit(cx).is_empty());
    }
}
