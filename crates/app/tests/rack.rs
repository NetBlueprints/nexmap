//! Drives the rack designer with real pointer and key events.

#![allow(clippy::unwrap_used)]

use std::{cell::RefCell, collections::HashSet, rc::Rc, time::Duration};

use gpui_kit::{
    AppContext as _, ClipboardItem, Entity, Focusable as _, Modifiers, MouseButton, Pixels,
    Point as ScreenPoint, TestAppContext, VisualTestContext, point, px, size, test::TestWindowExt as _,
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

    // The keyboard goes with it.
    cx.simulate_keystrokes("f");
    assert_eq!(view.read_with(cx, |v, _| v.side()), Side::Rear);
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
    // The server has its ports at the back. F turns the rack round with the cable in hand.
    let from = at_port(&view, "sw", 3, cx);
    drag(cx, from, point(from.x + px(40.), from.y + px(40.)));
    cx.simulate_keystrokes("f");
    settle(cx);
    let to = at_port(&view, "srv", 0, cx);
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    drop_at(cx, to);
    session.read_with(cx, |s, _| {
        let cable = s.document().rack_cables.at(0).expect("a cable");
        assert_eq!((&cable.a_end, &cable.b_end), (&port("sw", 3), &port("srv", 0)));
        assert!(cable.length_ft.is_some(), "its length is estimated");
    });

    // A port that is in use cannot take another.
    let (from, to) = (at_port(&view, "srv", 1, cx), at_port(&view, "srv", 0, cx));
    drag(cx, from, to);
    drop_at(cx, to);
    session.read_with(cx, |s, _| assert_eq!(s.document().rack_cables.len(), 1));
    cx.simulate_keystrokes("f");
    settle(cx);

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
fn taking_gear_out_names_the_change_and_can_be_undone(cx: &mut TestAppContext) {
    for (keys, count, expected) in [
        ("down", 1, "Took out 1 device. It is under Unplaced gear."),
        ("down shift-down", 2, "Took out 2 devices. They are under Unplaced gear."),
    ] {
        let mut document = design();
        document.devices.update("sw", |d| d.interfaces.clear());
        let (session, view, _, cx) = open(document, cx);
        cx.simulate_resize(size(px(1440.), px(1800.)));
        cx.simulate_keystrokes(keys);
        assert_eq!(selected(&session, cx).len(), count);
        settle(cx);
        let take_out = cx.debug_bounds("Take out").expect("the Take out button");
        cx.simulate_click(take_out.center(), Modifiers::default());
        session.read_with(cx, |s, _| {
            assert_eq!(s.editor().undo_label(), Some("Take out of the rack"));
            assert_eq!(unplaced(s.document()).len(), count);
        });
        view.read_with(cx, |v, _| assert_eq!(v.notice_words().as_deref(), Some(expected)));
        settle(cx);
        cx.update(|window, cx| window.click("rack-notice-undo", cx));
        session.read_with(cx, |s, _| assert!(unplaced(s.document()).is_empty()));
    }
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

/// A phone stands in a room, and its cable goes to a panel or a switch in the rack.
#[gpui_kit::test]
fn a_phone_outside_the_racks_is_found_and_cabled(cx: &mut TestAppContext) {
    let mut document = design();
    document.devices.update("sw", |sw| {
        sw.interfaces.iter_mut().for_each(|p| p.kind = Some("RJ45 PoE".into()));
    });
    let layer = document.layers.at(0).unwrap().id.clone();
    for (id, name) in [("ph1", "Phone room 1"), ("ph2", "Phone room 2")] {
        let phone = Device::new(DeviceType::IpPhone, 0., 0., layer.clone());
        document.devices.insert(Device { id: id.into(), name: name.into(), ..phone });
    }
    let (session, view, _, cx) = open(document, cx);
    let choose = |text: &str, cx: &mut VisualTestContext| {
        cx.simulate_keystrokes("/");
        cx.simulate_input(text);
        settle(cx);
        cx.simulate_keystrokes("enter");
        settle(cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("rack-plug-outside", cx);
        });
        settle(cx);
    };
    // From the phone to a port in the rack.
    choose("room 1", cx);
    let at = at_port(&view, "sw", 3, cx);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    let first = cables(&session, cx);
    assert_eq!((first[0].0.device_id.as_str(), &first[0].1), ("ph1", &port("sw", 3)));
    cx.simulate_keystrokes("/ escape w");
    settle(cx);
    // And with the cable tool, from a port to the phone. That it was drawn without ports makes no difference.
    let at = at_port(&view, "sw", 12, cx);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    choose("room 2", cx);
    let second = cables(&session, cx);
    assert_eq!((&second[1].0, second[1].1.device_id.as_str()), (&port("sw", 12), "ph2"));
    session.read_with(cx, |s, _| {
        assert_eq!(s.document().devices.get("ph2").unwrap().interfaces.len(), 2);
        assert_eq!(nexmap_rack::checks::cabling_findings(s.document()), []);
    });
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

/// Copies a table, pastes it into the window with the keyboard, and mounts what it finds.
fn paste_and_mount(table: &str, cx: &mut TestAppContext) -> Vec<(String, usize)> {
    let mut document = Document::new("Room");
    document.racks.insert(Rack::new("One", 48));
    let (session, view, _, cx) = open(document, cx);
    view.update_in(cx, |v, window, cx| v.open_parts_list(window, cx));
    settle(cx);
    cx.write_to_clipboard(ClipboardItem::new_string(table.into()));
    cx.simulate_keystrokes("secondary-v");
    settle(cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("rack-mount-parts", cx);
    });
    settle(cx);
    session.read_with(cx, |s, _| {
        let mut found: Vec<(String, usize)> = Vec::new();
        for device in s.document().devices.iter() {
            let ports = device.interfaces.len();
            let name = device.model.clone().unwrap_or(format!("{:?} {ports}", device.device_type));
            match found.iter_mut().find(|(known, _)| *known == name) {
                Some((_, count)) => *count += 1,
                None => found.push((name, 1)),
            }
        }
        found.sort();
        found
    })
}

#[gpui_kit::test]
fn a_table_copied_from_a_spreadsheet_is_mounted_with_its_quantities(cx: &mut TestAppContext) {
    let expected = paste_and_mount("2x Patch panel (48)\n1x Voice panel (50)\n3x KVM switch (16)", cx);
    assert_eq!(expected.iter().map(|(_, n)| n).sum::<usize>(), 6);
    for table in [
        "Item\tQty\nPatch panel (48)\t2\nVoice panel (50)\t1\nKVM switch (16)\t3\n",
        "Item\tQty\r\nPatch panel (48)\t2\r\nVoice panel (50)\t1\r\nKVM switch (16)\t3\r\n",
        "Patch panel (48)\t2\nVoice panel (50)\t1\nKVM switch (16)\t3",
        "Qty\tItem\n2\tPatch panel (48)\n1\tVoice panel (50)\n3\tKVM switch (16)",
        "Item;Qty\nPatch panel (48);2\nVoice panel (50);1\nKVM switch (16);3",
        "Item,Qty\n\"Patch panel (48)\",2\n\"Voice panel (50)\",\"1\"\nKVM switch (16),3",
        "Patch panel (48): 2\nVoice panel (50): 1\nKVM switch (16): 3",
        "Item\tMake\tSerial\tQty\tNotes\nPatch panel (48)\tAcme\t77\t2\t\nVoice panel (50)\t\t\t1\t9 spare\nKVM switch (16)\t\t5\t3\t",
    ] {
        assert_eq!(paste_and_mount(table, cx), expected, "{table}");
    }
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
    for button in ["rack-save", "rack-export", "rack-home"] {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(button, cx);
        });
        settle(cx);
    }
    let heard = events.borrow().clone();
    assert_eq!(heard, [RackEvent::Save, RackEvent::Export { rack: None, list: None }, RackEvent::GoHome]);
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

fn button(cx: &mut VisualTestContext, id: &'static str) {
    settle(cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    });
    settle(cx);
}

fn cables(session: &Entity<Session>, cx: &mut VisualTestContext) -> Vec<(PortRef, PortRef)> {
    session.read_with(cx, |s, _| {
        s.document().rack_cables.iter().map(|c| (c.a_end.clone(), c.b_end.clone())).collect()
    })
}

fn join(document: &mut Document, id: &str, a: PortRef, b: PortRef) {
    let cable = nexmap_model::RackCable::new(a, b, "#059669");
    document.rack_cables.insert(nexmap_model::RackCable { id: id.into(), ..cable });
}

#[gpui_kit::test]
fn dragging_a_port_in_use_moves_that_end_of_its_cable(cx: &mut TestAppContext) {
    let mut document = design();
    join(&mut document, "one", port("sw", 3), port("srv", 0));
    join(&mut document, "two", port("sw", 9), port("srv", 1));
    let (session, view, _, cx) = open(document, cx);
    let (from, to) = (at_port(&view, "sw", 3, cx), at_port(&view, "sw", 7, cx));
    drag(cx, from, to);
    drop_at(cx, to);
    assert_eq!(cables(&session, cx)[0], (port("sw", 7), port("srv", 0)));
    session.read_with(cx, |s, _| assert_eq!(s.editor().undo_label(), Some("Move cable end")));

    // Dropped on a port in use, or on nothing, it goes back where it was.
    for to in [at_port(&view, "sw", 9, cx), unit(&view, "r2", 6, cx)] {
        let from = at_port(&view, "sw", 7, cx);
        drag(cx, from, to);
        drop_at(cx, to);
        assert_eq!(cables(&session, cx)[0], (port("sw", 7), port("srv", 0)));
    }
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(cables(&session, cx)[0], (port("sw", 3), port("srv", 0)));
}

#[gpui_kit::test]
fn an_end_can_be_moved_with_a_button_and_a_list(cx: &mut TestAppContext) {
    let mut document = design();
    join(&mut document, "one", port("sw", 3), port("srv", 0));
    let (session, view, _, cx) = open(document, cx);
    let at = at_port(&view, "sw", 3, cx);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(("rack-end-move", 0usize), cx);
    });
    settle(cx);
    let at = at_port(&view, "sw", 12, cx);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    assert_eq!(cables(&session, cx), [(port("sw", 12), port("srv", 0))]);
}

#[gpui_kit::test]
fn the_cable_tool_plugs_gear_into_its_first_free_port(cx: &mut TestAppContext) {
    let mut document = design();
    join(&mut document, "one", port("sw", 0), port("srv", 0));
    let (session, view, _, cx) = open(document, cx);
    cx.simulate_keystrokes("w");
    assert!(view.read_with(cx, |v, _| v.has_cable_tool()));
    // The left ends of both units, clear of any port.
    let mut grip = |ru| {
        let at = view.read_with(cx, |v, _| v.unit_point("r1", ru)).unwrap();
        on_floor(&view, Point { x: at.x - 225., ..at }, cx)
    };
    let (from, to) = (grip(10), grip(5));
    drag(cx, from, to);
    drop_at(cx, to);
    assert_eq!(cables(&session, cx)[1], (port("sw", 1), port("srv", 1)));
    assert_eq!(slot(&session, "sw", cx), ("r1".into(), 10), "the gear stays where it is");
    // The server has no port left, so nothing more is made.
    drag(cx, from, to);
    drop_at(cx, to);
    assert_eq!(cables(&session, cx).len(), 2);
    cx.simulate_keystrokes("escape");
    assert!(!view.read_with(cx, |v, _| v.has_cable_tool()));
}

/// It said "no free port" on a transfer switch, as that has power ports only.
#[gpui_kit::test]
fn the_cable_tool_takes_the_power_port_that_fits_the_other_end(cx: &mut TestAppContext) {
    let mut document = design();
    device(&mut document, "ats", "transfer", "r1", 8);
    device(&mut document, "pdu", "pdu-1u", "r1", 2);
    let (session, view, _, cx) = open(document, cx);
    let name = |at: &PortRef, cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| {
            let device = s.document().devices.get(at.device_id.as_str()).unwrap();
            format!("{} {}", device.id, device.interface(at.iface_id.as_str()).unwrap().name)
        })
    };
    cx.simulate_keystrokes("w");
    let mut grip = |ru| {
        let at = view.read_with(cx, |v, _| v.unit_point("r1", ru)).unwrap();
        on_floor(&view, Point { x: at.x - 225., ..at }, cx)
    };
    let (switch, strip, server) = (grip(8), grip(2), grip(5));
    for (from, to, ends) in [
        (switch, strip, ["ats PSU 1", "pdu C13-3"]),
        (switch, server, ["ats C13-1", "srv PSU 1"]),
        (server, strip, ["srv PSU 2", "pdu C13-1"]),
    ] {
        drag(cx, from, to);
        drop_at(cx, to);
        let made = cables(&session, cx).pop().unwrap();
        assert_eq!([name(&made.0, cx), name(&made.1, cx)], ends);
    }
}

/// A cord that is new says why. One that is moved to a used outlet has a choice, which is left here.
#[track_caller]
fn told(view: &View, is_moved: bool, what: &str, cx: &mut VisualTestContext) {
    settle(cx);
    if view.read_with(cx, |v, _| v.is_asking()) {
        assert!(is_moved && cx.debug_bounds("rack-swap").is_some(), "{what}");
        cx.simulate_keystrokes("escape");
        return settle(cx);
    }
    let said = view.read_with(cx, |v, _| v.notice_words()).unwrap_or_default();
    let why = ["already has a cable", "no free port"];
    assert!(why.iter().any(|w| said.contains(w)), "{what}: {said:?}");
}

/// Red on the way, and then not a word.
#[gpui_kit::test]
fn a_cord_let_go_on_a_used_outlet_says_why_nothing_came_of_it(cx: &mut TestAppContext) {
    for (in_room, tool, is_moved) in (0..8).map(|i| (i & 1 > 0, i & 2 > 0, i & 4 > 0)) {
        let what = format!("room {in_room}, tool {tool}, moved {is_moved}");
        let mut document = design();
        document.devices.remove("sw");
        device(&mut document, "pdu", "pdu-1u", "r1", 2);
        document.devices.update("pdu", |d| d.side = Some(nexmap_model::Face::Rear));
        let mut supply = document.devices.get("srv").unwrap().interfaces.iter();
        let supply = supply.position(|p| p.name.starts_with("PSU")).unwrap();
        let outlets = document.devices.get("pdu").unwrap().interfaces.clone();
        let outlets: Vec<usize> =
            (0..outlets.len()).filter(|i| outlets[*i].name.starts_with("C13")).collect();
        for (i, outlet) in outlets.iter().enumerate() {
            let id = format!("s{i}");
            device(&mut document, &id, "server-1u", "r2", i as i32 + 1);
            join(&mut document, &id, port(&id, supply), port("pdu", *outlet));
        }
        if is_moved {
            device(&mut document, "other", "pdu-1u", "r1", 8);
            document.devices.update("other", |d| d.side = Some(nexmap_model::Face::Rear));
            join(&mut document, "own", port("srv", supply), port("other", outlets[0]));
        }
        let before = document.rack_cables.len();
        let (session, view, _, cx) = open(document, cx);
        view.update(cx, |v, cx| v.show_side(Side::Rear, cx));
        settle(cx);
        if in_room {
            view.update(cx, |v, cx| v.show_in_3d(true, cx));
            view.update(cx, |v, cx| v.look_from(nexmap_rack::solid::Outlook::Rear, cx));
            settle(cx);
        }
        if tool {
            cx.simulate_keystrokes("w");
        }
        let at = |device: &str, index, cx: &mut VisualTestContext| {
            let port = port(device, index);
            view.read_with(cx, |v, _| {
                if in_room { v.port_in_room(&port) } else { v.port_point(&port).map(|p| v.window_point(p)) }
            })
            .unwrap_or_else(|| panic!("{what}: {device} {index} is not in sight"))
        };
        let from = if is_moved { at("other", outlets[0], cx) } else { at("srv", supply, cx) };
        let to = at("pdu", outlets[2], cx);
        drag(cx, from, to);
        drop_at(cx, to);
        assert_eq!(session.read_with(cx, |s, _| s.document().rack_cables.len()), before, "{what}");
        told(&view, is_moved, &what, cx);
        // A fast hand lets go where no move was told of yet.
        cx.executor().advance_clock(std::time::Duration::from_secs(7));
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(point(from.x, from.y + px(9.)), MouseButton::Left, Modifiers::default());
        drop_at(cx, to);
        told(&view, is_moved, &format!("{what}, at once"), cx);
        // Anywhere on the strip, and so on the cords that lie over it too.
        let last = at("pdu", *outlets.last().unwrap(), cx);
        let first = at("pdu", outlets[0], cx);
        for step in 0..=6 {
            for beside in [-8., 3.] {
                cx.executor().advance_clock(std::time::Duration::from_secs(7));
                let t = step as f32 / 6.;
                let to =
                    point(first.x + (last.x - first.x) * t, first.y + (last.y - first.y) * t + px(beside));
                drag(cx, from, to);
                drop_at(cx, to);
                assert_eq!(session.read_with(cx, |s, _| s.document().rack_cables.len()), before, "{what}");
                told(&view, is_moved, &format!("{what}, {step} {beside}"), cx);
            }
        }
    }
}

#[gpui_kit::test]
fn a_run_carries_on_one_pair_or_all_of_them_in_one_step(cx: &mut TestAppContext) {
    let mut document = design();
    device(&mut document, "panel", "patch-24", "r1", 12);
    join(&mut document, "used", port("panel", 2), port("srv", 0));
    let (session, view, _, cx) = open(document, cx);
    view.update(cx, |v, cx| v.connect(port("sw", 0), port("panel", 0), cx));
    settle(cx);
    cx.simulate_keystrokes(".");
    assert_eq!(cables(&session, cx)[2], (port("sw", 1), port("panel", 1)));
    // The third pair has a port in use, so it is skipped.
    button(cx, "rack-run-all");
    let all = cables(&session, cx);
    assert_eq!((all.len(), &all[3]), (24, &(port("sw", 3), port("panel", 3))));
    assert_eq!(view.read_with(cx, |v, _| v.run_left()), 0);
    view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(cables(&session, cx).len(), 3);
}

#[gpui_kit::test]
fn ports_are_joined_from_lists_with_labels_that_count_up(cx: &mut TestAppContext) {
    let mut document = design();
    device(&mut document, "panel", "patch-24", "r2", 12);
    let (session, view, _, cx) = open(document, cx);
    let size_of = |cx: &mut VisualTestContext| cx.debug_bounds("rack-dialog").unwrap().size;
    let mut before = None;
    // It is as tall with every port free as with some in use, so no button moves.
    for used in [false, true] {
        if used {
            session.update(cx, |s, cx| {
                s.edit("Connect", cx, |d| join(d, "used", port("sw", 0), port("srv", 0)));
            });
        }
        cx.simulate_keystrokes("p");
        settle(cx);
        let size = size_of(cx);
        assert_eq!(*before.get_or_insert(size), size);
        if !used {
            cx.simulate_keystrokes("escape");
            settle(cx);
        }
    }
    // The first match is taken with Enter, and the other list is next.
    cx.simulate_input("sw gi");
    settle(cx);
    cx.simulate_keystrokes("enter");
    cx.simulate_input("panel r2");
    settle(cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    // What is said after each cable moves nothing, on a small screen as well.
    cx.simulate_resize(size(px(1280.), px(800.)));
    settle(cx);
    settle(cx);
    let place = |cx: &mut VisualTestContext| cx.debug_bounds("rack-dialog").unwrap();
    let still = place(cx);
    button(cx, "rack-ports-join");
    assert_eq!(cables(&session, cx)[1], (port("sw", 1), port("panel", 0)));
    assert!(view.read_with(cx, |v, _| v.notice_words()).is_some());
    settle(cx);
    assert_eq!(place(cx), still);
    // The next pair is ready.
    button(cx, "rack-ports-join");
    assert_eq!(cables(&session, cx)[2], (port("sw", 2), port("panel", 1)));
    session.read_with(cx, |s, _| assert_eq!(s.editor().undo_label(), Some("Connect ports")));
    // So is the one after it, until a search that does not show it.
    cx.simulate_input(" 09");
    settle(cx);
    button(cx, "rack-ports-join");
    assert_eq!(cables(&session, cx).len(), 3);
    let _ = view;
}

/// What was typed to find the first pair does not hide the next one, and after a phone comes the next
/// phone: the window says that the next pair is ready, and it is.
#[gpui_kit::test]
fn the_next_pair_is_ready_whatever_was_typed(cx: &mut TestAppContext) {
    let mut document = design();
    let layer = document.layers.at(0).unwrap().id.clone();
    for i in 1..=3 {
        let id = format!("phone{i}");
        document.devices.insert(Device {
            id: id.as_str().into(),
            name: format!("Phone {i}"),
            interfaces: vec![
                nexmap_model::Interface {
                    id: format!("{id}-lan").into(),
                    ..nexmap_model::Interface::new("LAN")
                },
                nexmap_model::Interface {
                    id: format!("{id}-pc").into(),
                    ..nexmap_model::Interface::new("PC")
                },
            ],
            ..Device::new(DeviceType::IpPhone, 0., 0., layer.clone())
        });
    }
    let first = document.devices.get("sw").unwrap().interfaces[0].name.to_lowercase();
    let (session, _, _, cx) = open(document, cx);
    cx.simulate_keystrokes("p");
    settle(cx);
    cx.simulate_input(&format!("sw {first}"));
    settle(cx);
    cx.simulate_keystrokes("enter");
    cx.simulate_input("phone 1 lan");
    settle(cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    for i in 0..3 {
        button(cx, "rack-ports-join");
        settle(cx);
        let all = cables(&session, cx);
        assert_eq!(all.len(), i + 1, "the next pair was ready");
        assert_eq!(all[i].0, port("sw", i));
        assert_eq!(all[i].1.iface_id.as_str(), format!("phone{}-lan", i + 1));
    }
    button(cx, "rack-ports-join");
    assert_eq!(cables(&session, cx).len(), 3, "no phone is left");
}

/// The keys go on working after a click on the tab of a rack, and not only after one on the drawing.
#[gpui_kit::test]
fn what_is_copied_is_pasted_right_after_a_click_on_a_tab(cx: &mut TestAppContext) {
    let (session, _, _, cx) = open(design(), cx);
    let before = count(&session, cx);
    session.update(cx, |s, cx| s.select(HashSet::from(["sw".into()]), false, cx));
    cx.simulate_keystrokes("secondary-c");
    let tab = cx.debug_bounds("rack-tab-r2").expect("the tab").center();
    cx.simulate_click(tab, Modifiers::default());
    settle(cx);
    cx.simulate_keystrokes("secondary-v");
    settle(cx);
    assert_eq!(count(&session, cx), before + 1);
    let pasted = selected(&session, cx).iter().map(|id| slot(&session, id.as_str(), cx).0).next();
    assert_eq!(pasted, Some("r2".into()));
}

#[gpui_kit::test]
fn gear_and_racks_are_copied_with_the_cables_inside_them(cx: &mut TestAppContext) {
    let mut document = design();
    join(&mut document, "one", port("sw", 3), port("srv", 0));
    let (session, view, _, cx) = open(document, cx);
    session.update(cx, |s, cx| s.select(HashSet::from(["sw".into(), "srv".into()]), false, cx));
    cx.simulate_keystrokes("secondary-c");
    view.update(cx, |v, cx| v.show_rack("r2".into(), cx));
    cx.simulate_keystrokes("secondary-v");
    settle(cx);
    assert_eq!((count(&session, cx), cables(&session, cx).len()), (4, 2));
    let mut pasted: Vec<_> =
        selected(&session, cx).iter().map(|id| slot(&session, id.as_str(), cx)).collect();
    pasted.sort();
    assert_eq!(pasted, [("r2".into(), 5), ("r2".into(), 10)]);
    cx.simulate_keystrokes("secondary-z");
    assert_eq!((count(&session, cx), cables(&session, cx).len()), (2, 1));

    // With nothing selected, the rack itself is copied.
    view.update(cx, |v, cx| v.show_rack("r1".into(), cx));
    cx.simulate_keystrokes("secondary-c secondary-v");
    settle(cx);
    session.read_with(cx, |s, _| {
        let row: Vec<&str> =
            nexmap_rack::racks_in_order(s.document()).iter().map(|r| r.name.as_str()).collect();
        assert_eq!(row, ["r1", "r3", "r2"]);
        assert_eq!((s.document().devices.len(), s.document().rack_cables.len()), (4, 2));
        assert_eq!(s.editor().undo_label(), Some("Paste"));
    });
    view.update(cx, |v, cx| v.clone_rack(cx));
    session.read_with(cx, |s, _| assert_eq!(s.document().racks.len(), 4));
}

#[gpui_kit::test]
fn a_panel_is_wired_front_to_back_at_a_press(cx: &mut TestAppContext) {
    let mut document = design();
    device(&mut document, "panel", "patch-24", "r1", 12);
    let (session, view, _, cx) = open(document, cx);
    cx.simulate_resize(size(px(1440.), px(2400.)));
    view.update(cx, |v, cx| v.reveal(&"panel".into(), cx));
    button(cx, "rack-wire-panel");
    session.read_with(cx, |s, _| {
        let panel = s.document().devices.get("panel").unwrap();
        assert_eq!(panel.interfaces.len(), 48);
        assert!(nexmap_rack::trace::is_fully_wired(panel));
        assert_eq!(s.editor().undo_label(), Some("Wire panel"));
    });
}

#[gpui_kit::test]
fn airflow_phases_and_accessory_are_chosen_in_the_inspector(cx: &mut TestAppContext) {
    let mut document = design();
    device(&mut document, "strip", "pdu-full", "r1", 1);
    document.devices.update("strip", |d| (d.rated_amps, d.rated_volts) = (Some(16.), Some(400.)));
    device(&mut document, "part", "shelf", "r1", 2);
    let (session, view, _, cx) = open(document, cx);
    // Tall enough that the whole inspector shows.
    cx.simulate_resize(size(px(1440.), px(2400.)));
    for (id, button_id) in [
        ("srv", "rack-airflow-Rear to front"),
        ("strip", "rack-phases-Three-phase"),
        ("part", "rack-accessory-Cable manager"),
    ] {
        view.update(cx, |v, cx| v.reveal(&id.into(), cx));
        settle(cx);
        let at = cx.debug_bounds(button_id).unwrap_or_else(|| panic!("{button_id} is not on screen"));
        cx.simulate_click(at.center(), Modifiers::default());
        settle(cx);
    }
    session.read_with(cx, |s, _| {
        let d = |id: &str| s.document().devices.get(id).unwrap();
        assert_eq!(d("srv").airflow, Some(nexmap_model::Airflow::RearToFront));
        assert_eq!(nexmap_rack::power::strip_rating(d("strip")), Some(11085.));
        assert!(nexmap_rack::gear::is_cable_manager(d("part")));
    });
}

#[gpui_kit::test]
fn what_is_drawn_and_what_is_patched_can_be_settled_line_by_line(cx: &mut TestAppContext) {
    let mut document = design();
    let layer = document.layers.at(0).unwrap().id.clone();
    for (i, id) in ["sw", "srv"].into_iter().enumerate() {
        document.devices.update(id, |d| (d.x, d.y) = (200. * i as f64, 0.));
    }
    document.links.insert(Link::new("sw".into(), "srv".into(), layer));
    let (session, view, _, cx) = open(document, cx);
    view.update(cx, |v, cx| v.show_schedule(Some(Schedule::Compare), cx));
    button(cx, "rack-settle-0-0");
    assert_eq!(cables(&session, cx).len(), 1);
    session.read_with(cx, |s, _| assert_eq!(s.editor().undo_label(), Some("Patch")));

    // A run that is only patched can be drawn.
    session.update(cx, |s, cx| s.edit("Clear", cx, |d| d.links.retain(|_| false)));
    button(cx, "rack-settle-0-0");
    session.read_with(cx, |s, _| assert_eq!(s.document().links.len(), 1));
}

#[gpui_kit::test]
fn a_note_is_written_moved_and_deleted_beside_its_rack(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    view.update(cx, |v, cx| v.reveal(&"srv".into(), cx));
    view.update_in(cx, |v, window, cx| v.add_note(window, cx));
    settle(cx);
    let note = view.read_with(cx, |v, _| v.chosen_note().cloned()).expect("a note");
    let at = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.document().objects.get(note.as_str()).map(|o| o.bounds())).unwrap()
    };
    let words = |cx: &mut VisualTestContext| {
        session
            .read_with(cx, |s, _| format!("{:?}", s.document().objects.get(note.as_str()).unwrap().content))
    };
    assert!(words(cx).contains("Device { id: Id(\"srv\")") || words(cx).contains("srv"), "{}", words(cx));
    view.update_in(cx, |v, window, cx| v.type_in_note("Swap it on Friday", window, cx));
    view.update_in(cx, |v, window, cx| v.type_in_note("Swap it on Friday\n- Call first", window, cx));
    settle(cx);
    assert!(words(cx).contains("Swap it on Friday") && words(cx).contains("Bullets"));

    // Drag it down. The whole drag is one step.
    let before = at(cx);
    let from = view.read_with(cx, |v, _| v.window_point(v.note_point(note.as_str()).unwrap()));
    let to = point(from.x + px(20.), from.y + px(60.));
    drag(cx, from, to);
    drop_at(cx, to);
    let after = at(cx);
    assert!(after.y > before.y + 20. && after.x > before.x, "{before:?} {after:?}");
    assert_eq!((after.width, after.height), (before.width, before.height));
    view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(at(cx), before);
    // Typing was one step as well.
    cx.simulate_keystrokes("secondary-z");
    assert!(!words(cx).contains("Friday"));
    cx.simulate_keystrokes("secondary-shift-z alt-down");
    assert!(at(cx).y > before.y);
    cx.simulate_keystrokes("delete");
    session.read_with(cx, |s, _| {
        assert!(s.document().objects.is_empty());
        assert_eq!(s.document().devices.len(), 2);
    });
}

#[gpui_kit::test]
fn a_drag_of_a_note_is_called_off_with_escape(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    view.update(cx, |v, cx| v.write_note(nexmap_rack::notes::Written::TitleBlock, cx));
    settle(cx);
    let bounds = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.document().objects.at(0).unwrap().bounds())
    };
    let before = bounds(cx);
    let id = view.read_with(cx, |v, _| v.chosen_note().cloned()).unwrap();
    let from = view.read_with(cx, |v, _| v.window_point(v.note_point(id.as_str()).unwrap()));
    drag(cx, from, point(from.x, from.y + px(80.)));
    assert_ne!(bounds(cx), before);
    cx.simulate_keystrokes("escape");
    drop_at(cx, from);
    assert_eq!(bounds(cx), before);
}

#[gpui_kit::test]
fn actions_that_need_a_rack_say_so(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(Document::new("Test"), cx);
    view.update_in(cx, |v, window, cx| {
        v.copy(cx);
        v.paste(cx);
        v.clone_rack(cx);
        v.add_note(window, cx);
        v.open_ports(window, cx);
        v.open_parts_list(window, cx);
        v.use_cable_tool(true, cx);
        v.continue_run(1, cx);
        assert!(!v.has_cable_tool());
    });
    settle(cx);
    session.read_with(cx, |s, _| assert_eq!(s.editor().undo_label(), None));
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
    for role in [None, Some("legend"), Some("title-block"), Some("newer")] {
        let mut note = nexmap_model::CanvasObject::text(f64::NAN, 1e300, "\u{0}é\n".repeat(900), "x".into());
        (note.width, note.height) = (f64::INFINITY, -4.);
        if let nexmap_model::ObjectContent::Text { rack_scope, role: own, anchor, .. } = &mut note.content {
            *rack_scope = Some("r1".into());
            *own = role.map(Into::into);
            *anchor = Some(nexmap_model::Anchor::Device { id: "sw".into() });
        }
        document.objects.insert(note);
    }
    let (session, view, _, cx) = open(document, cx);
    for single in [false, true] {
        for side in [Side::Rear, Side::Front] {
            for schedule in
                [Schedule::Cables, Schedule::Cords, Schedule::Sources, Schedule::Materials, Schedule::Compare]
            {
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
        let side = if device == "srv" { nexmap_rack::Side::Rear } else { nexmap_rack::Side::Front };
        view.update(cx, |v, cx| v.show_side(side, cx));
        settle(cx);
        let at = at_port(&view, device, index, cx);
        cx.simulate_mouse_move(at, None, Modifiers::default());
        assert_eq!(lit(cx), run.map(Id::from), "from {device}");
        cx.simulate_mouse_move(point(at.x, px(130.)), None, Modifiers::default());
        assert!(lit(cx).is_empty());
    }
}

/// The words about the run come up at the foot of the stage. They never lie on the cable that
/// the pointer is on, and it can be pressed.
#[gpui_kit::test]
fn a_cable_in_the_lower_corner_is_not_covered_by_the_words_about_it(cx: &mut TestAppContext) {
    let mut document = design();
    join(&mut document, "one", port("sw", 0), port("sw", 23));
    let (_, view, _, cx) = open(document, cx);
    let at = at_port(&view, "sw", 0, cx);
    cx.simulate_mouse_move(at, None, Modifiers::default());
    settle(cx);
    let (stage, low) = (cx.debug_bounds("rack-stage").unwrap(), cx.debug_bounds("rack-trace").unwrap());
    assert!(low.center().y > stage.center().y);
    // Then the same port is moved to the corner, under where the words were.
    for corner in [low.center(), low.origin + point(px(4.), px(4.)), low.center() - point(px(0.), px(40.))] {
        let from = at_port(&view, "sw", 0, cx);
        cx.simulate_event(gpui_kit::ScrollEvent {
            position: stage.center(),
            delta: gpui_kit::ScrollDelta::Pixels(corner - from),
            ..Default::default()
        });
        settle(cx);
        let at = at_port(&view, "sw", 0, cx);
        // Straight onto words that are still there from before, they only go away.
        cx.simulate_mouse_move(at, None, Modifiers::default());
        settle(cx);
        for _ in 0..3 {
            cx.simulate_mouse_move(at, None, Modifiers::default());
            settle(cx);
            assert_eq!(view.read_with(cx, |v, _| v.lit_run().to_vec()), [Id::from("one")]);
            assert!(!cx.debug_bounds("rack-trace").unwrap().contains(&at));
        }
    }
}

/// The tools say how near the design is from the first picture on, also when nothing moves.
#[gpui_kit::test]
fn the_tools_say_how_near_a_design_is_as_soon_as_it_opens(cx: &mut TestAppContext) {
    let (_, view, _, cx) = open(design(), cx);
    for single in [false, true, false] {
        view.update(cx, |v, cx| v.show_single(single, cx));
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update(|window, cx| window.simulate_next_frame(cx));
        }
        let scale = view.read_with(cx, |v, _| {
            let [a, b] = [0., 100.].map(|x| v.window_point(Point { x, y: 0. }));
            f64::from(f32::from(b.x - a.x)) / 100.
        });
        let shown: &'static str = Box::leak(format!("rack-zoom-{}", (scale * 100.).round()).into_boxed_str());
        assert!(cx.debug_bounds(shown).is_some(), "{shown}, single {single}");
    }
}

#[gpui_kit::test]
fn a_cable_that_fits_only_one_end_is_refused_with_the_reason(cx: &mut TestAppContext) {
    let mut document = design();
    document.devices.update("srv", |d| {
        d.interfaces[0] = nexmap_model::Interface {
            id: d.interfaces[0].id.clone(),
            ..nexmap_model::Interface::new("PSU-A")
        }
    });
    document.devices.update("sw", |d| d.interfaces[0].name = "Gi1/0/1".into());
    let (session, view, _, cx) = open(document, cx);
    let before = cables(&session, cx).len();
    let made = view.update(cx, |v, cx| v.connect(port("sw", 0), port("srv", 0), cx));
    settle(cx);
    assert_eq!((made, cables(&session, cx).len()), (None, before));
}

#[gpui_kit::test]
fn the_number_beside_suggestions_opens_them_and_links_can_be_patched_there(cx: &mut TestAppContext) {
    let mut document = design();
    document.links.insert(Link::new("sw".into(), "srv".into(), document.layers.at(0).unwrap().id.clone()));
    let (session, view, _, cx) = open(document, cx);
    let press = |selector: &'static str, cx: &mut VisualTestContext| {
        let at = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is not on screen")).center();
        cx.simulate_click(at, Modifiers::default());
        settle(cx);
    };
    press("rack-findings", cx);
    press("rack-patch-links", cx);
    cx.update(|window, cx| view.update(cx, |v, cx| v.apply_patch(window, cx)));
    assert_eq!(session.read_with(cx, |s, _| s.document().rack_cables.len()), 1);
}

#[gpui_kit::test]
fn save_and_the_way_to_the_gear_are_in_sight_on_a_small_screen(cx: &mut TestAppContext) {
    let (_, _, _, cx) = open(design(), cx);
    // The letters of the tests are wider than the real ones. The pictures row-125 and row-150
    // show windows that are narrower still.
    for width in [1049., 880.] {
        cx.simulate_resize(size(px(width), px(560.)));
        settle(cx);
        let gear = cx.debug_bounds("rack-library-toggle").unwrap();
        assert!(gear.size.width > px(40.), "{width}: it says Gear");
        let save = cx.debug_bounds("rack-save").unwrap().right();
        assert!(save <= px(width), "{width}: {save}");
    }
}

/// A window beside another one, on a screen with a scale of 150%.
#[gpui_kit::test]
fn half_a_screen_keeps_what_matters_and_puts_the_rest_in_the_menu(cx: &mut TestAppContext) {
    let (_, _, _, cx) = open(design(), cx);
    cx.simulate_resize(size(px(640.), px(600.)));
    settle(cx);
    for name in ["rack-save", "rack-export", "rack-commands", "rack-side"] {
        let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is gone"));
        assert!(at.right() <= px(640.) && at.left() >= px(0.), "{name}: {at:?}");
    }
    // Searching shows the field, and Save stays.
    cx.dispatch_action(nexmap_app::rack::Find);
    settle(cx);
    assert!(cx.debug_bounds("rack-save").unwrap().right() <= px(640.));
}

#[gpui_kit::test]
fn a_design_with_gear_gets_the_empty_racks_first(cx: &mut TestAppContext) {
    let first = |document: Document, cx: &mut TestAppContext| {
        let (_, _, _, cx) = open(document, cx);
        let top = |name: &'static str, cx: &mut VisualTestContext| cx.debug_bounds(name).unwrap().top();
        top("rack-kind-std-42u", cx) < top("rack-template-home-lab-6u", cx)
    };
    let mut drawn = design();
    drawn.racks.retain(|_| false);
    assert!(first(drawn, cx));
    assert!(!first(Document::new("New"), cx));
}

#[gpui_kit::test]
fn an_empty_rack_has_no_score(cx: &mut TestAppContext) {
    for gear in [false, true] {
        let mut document = design();
        if !gear {
            document.devices.retain(|_| false);
            document.rack_cables.retain(|_| false);
        }
        let (_, _, _, cx) = open(document, cx);
        let tab = cx.debug_bounds("rack-inspector-tab-Suggestions").expect("the suggestions").center();
        cx.simulate_click(tab, Default::default());
        settle(cx);
        assert_eq!(cx.debug_bounds("rack-health-none").is_none(), gear);
    }
}

/// A switch with ports, and a server and a firewall as they come from the diagram.
fn drawn() -> Document {
    let mut document = design();
    let layer = document.layers.at(0).unwrap().id.clone();
    for (id, kind, ru) in [("web", DeviceType::Server, 3), ("fw", DeviceType::Firewall, 1)] {
        let made = Device::new(kind, 0., 0., layer.clone());
        document.devices.insert(Device {
            id: id.into(),
            name: id.into(),
            rack_id: Some("r1".into()),
            ru: Some(ru),
            ..made
        });
    }
    document.links.insert(Link::new("sw".into(), "web".into(), layer.clone()));
    document.links.insert(Link::new("web".into(), "fw".into(), layer));
    document
}

#[gpui_kit::test]
fn a_cable_to_gear_without_ports_gives_it_the_usual_ones_in_one_step(cx: &mut TestAppContext) {
    for (from, to) in [("sw", "web"), ("web", "sw"), ("web", "fw")] {
        let (session, view, _, cx) = open(drawn(), cx);
        view.update(cx, |v, cx| v.use_cable_tool(true, cx));
        let at = |id: &str, cx: &mut VisualTestContext| {
            let ru = slot(&session, id, cx).1;
            unit(&view, "r1", ru, cx)
        };
        let (a, b) = (at(from, cx), at(to, cx));
        drag(cx, a, b);
        drop_at(cx, b);
        let ports = |id: &str, cx: &mut VisualTestContext| {
            session.read_with(cx, |s, _| s.document().devices.get(id).unwrap().interfaces.len())
        };
        assert_eq!(session.read_with(cx, |s, _| s.document().rack_cables.len()), 1, "{from} to {to}");
        assert!(ports("web", cx) > 0);
        assert!(view.read_with(cx, |v, _| v.notice_words()).unwrap().contains("usual ports"));
        assert!(view.read_with(cx, |v, _| v.chosen_cables().len()) == 1);
        session.update(cx, |s, cx| s.undo(cx));
        settle(cx);
        assert_eq!(session.read_with(cx, |s, _| s.document().rack_cables.len()), 0);
        assert_eq!((ports("web", cx), ports("fw", cx)), (0, 0), "one step takes all of it back");
    }
}

/// The details said that a supply counts in one outlet, and the cable tool took another.
/// It offered the outlet that the lists have the first server in, which then went elsewhere.
#[test]
fn the_next_cord_leaves_the_outlets_where_other_gear_is_planned() {
    use nexmap_model::PowerFeed;
    use nexmap_rack::{cabling::following, schedules::Scope};
    let mut document = design();
    for (id, key, ru, feed) in [
        ("pa", "pdu-1u", 11, PowerFeed::A),
        ("pb", "pdu-1u", 1, PowerFeed::B),
        ("ats", "transfer", 8, PowerFeed::Both),
    ] {
        device(&mut document, id, key, "r1", ru);
        document.devices.update(id, |d| d.power_feed = Some(feed));
    }
    document.devices.update("srv", |d| d.power_feed = Some(PowerFeed::Both));
    let rows = nexmap_rack::schedules::power_cord_rows(&document, Scope::All);
    let planned: Vec<_> = rows.iter().filter(|r| r.device == "srv").map(|r| (&r.strip, &r.outlet)).collect();
    let ats = document.devices.get("ats").unwrap();
    let inlet = ats.interfaces.iter().find(|p| !nexmap_rack::power::is_outlet(ats, p)).unwrap();
    let from = PortRef { device_id: ats.id.clone(), iface_id: inlet.id.clone() };
    let next = following(&document, &from, &port("pa", 7));
    let [(_, to)] = next.as_slice() else { panic!("{next:?}") };
    let strip = document.devices.get(to.device_id.as_str()).unwrap();
    let outlet = &strip.interface(to.iface_id.as_str()).unwrap().name;
    assert_eq!(strip.id.as_str(), "pb");
    assert!(!planned.contains(&(&strip.name, outlet)), "{outlet} {planned:?}");
}

#[gpui_kit::test]
fn the_cable_tool_takes_the_outlet_that_the_details_name(cx: &mut TestAppContext) {
    use nexmap_model::PowerFeed;
    use nexmap_rack::{
        cabling::connect_all,
        power::{RackPower, leads},
    };
    let mut document = design();
    for (id, ru, feed) in [("pa", 11, PowerFeed::A), ("pb", 1, PowerFeed::B)] {
        device(&mut document, id, "pdu-1u", "r1", ru);
        document.devices.update(id, |d| d.power_feed = Some(feed));
    }
    document.devices.update("srv", |d| d.power_feed = Some(PowerFeed::Both));
    let planned = |document: &Document| -> Vec<(PortRef, PortRef)> {
        let fleet = nexmap_rack::Fleet::new(document);
        let rack = document.racks.get("r1").unwrap();
        let power = RackPower::with_leads(rack, fleet.gear_in("r1"), &leads(document));
        let server = document.devices.get("srv").unwrap();
        let pair = |c: &nexmap_rack::power::PowerCord| {
            let (inlet, plug) = (server.ports_of(c.supply.as_ref()?).next()?, c.plug.as_ref()?);
            let end = |device: &Id, port: &Id| PortRef { device_id: device.clone(), iface_id: port.clone() };
            Some((end(&server.id, &inlet.id), end(&plug.strip, &plug.port)))
        };
        power.cords_of(&server.id).map(|c| pair(c).unwrap()).collect()
    };
    let plan = planned(&document);
    assert_eq!(plan.len(), 2);
    // From the server or from the strip, and to either strip.
    for (from, to, first) in [("srv", "pa", 0), ("srv", "pb", 1), ("pa", "srv", 0), ("pb", "srv", 1)] {
        let (session, view, _, cx) = open(document.clone(), cx);
        view.update(cx, |v, cx| v.use_cable_tool(true, cx));
        let [a, b] = [from, to].map(|id| {
            let ru = slot(&session, id, cx).1;
            // Beside the ports, as a press on one asks for that one.
            let at = view.read_with(cx, |v, _| v.unit_point("r1", ru)).unwrap();
            on_floor(&view, Point { x: at.x - 225., ..at }, cx)
        });
        drag(cx, a, b);
        drop_at(cx, b);
        view.update(cx, |v, cx| v.continue_run(usize::MAX, cx));
        settle(cx);
        let drawn: HashSet<PortRef> = session.read_with(cx, |s, _| {
            s.document().rack_cables.iter().flat_map(|c| [c.a_end.clone(), c.b_end.clone()]).collect()
        });
        let wanted = plan.iter().flat_map(|(a, b)| [a.clone(), b.clone()]).collect();
        assert_eq!(drawn, wanted, "{from} to {to}, supply {first} first");
    }
    // Drawn as planned, nothing moves.
    let mut all = document.clone();
    connect_all(&mut all, &plan, "#2563eb", Default::default()).unwrap();
    assert_eq!(planned(&all), plan);
}

/// The bar offered an outlet that is planned for other gear once the strip was full.
#[gpui_kit::test]
fn a_supply_that_no_outlet_is_free_for_is_offered_none(cx: &mut TestAppContext) {
    use nexmap_model::{Interface, PowerFeed};
    let mut document = Document::new("Full");
    document.racks.insert(Rack { id: "r1".into(), ..Rack::new("r1", 24) });
    for (id, ru, feed) in [("pa", 1, PowerFeed::A), ("pb", 2, PowerFeed::B)] {
        device(&mut document, id, "pdu-1u", "r1", ru);
        document.devices.update(id, |d| {
            d.power_feed = Some(feed);
            let outlet = |n| Interface {
                id: format!("{id}-{n}").as_str().into(),
                kind: Some("C13 outlet".into()),
                ..Interface::new(format!("C13-{}", n + 1))
            };
            d.interfaces = (0..8).map(outlet).collect();
        });
    }
    for n in 1..=9 {
        device(&mut document, &format!("s{n}"), "server-1u", "r1", 3 + n);
        document.devices.update(&format!("s{n}"), |d| d.power_feed = Some(PowerFeed::Both));
    }
    let last = document.devices.get("s1").unwrap();
    let inlets: Vec<PortRef> = nexmap_rack::parts::supplies_of(last)
        .iter()
        .map(|s| last.ports_of(&s.part.id).next().unwrap())
        .map(|p| PortRef { device_id: last.id.clone(), iface_id: p.id.clone() })
        .collect();
    let (session, view, _, cx) = open(document, cx);
    let cables = |cx: &mut VisualTestContext| session.read_with(cx, |s, _| s.document().rack_cables.len());
    view.update(cx, |v, cx| v.connect(inlets[0].clone(), port("pa", 0), cx)).unwrap();
    settle(cx);
    assert_eq!(view.read_with(cx, |v, _| v.run_left()), 0);
    assert!(cx.debug_bounds("rack-run").is_some(), "it is said in words where the next one would be");
    view.update(cx, |v, cx| v.continue_run(1, cx));
    assert_eq!(cables(cx), 1);
    let said = view.read_with(cx, |v, _| v.notice_words()).unwrap();
    assert!(said.starts_with("No free outlet on feed B for "), "{said}");
    // By hand any free outlet can be taken, and the plan makes room.
    view.update(cx, |v, cx| v.connect(inlets[1].clone(), port("pb", 0), cx)).unwrap();
    settle(cx);
    assert_eq!(cables(cx), 2);
    assert!(cx.debug_bounds("rack-run").is_none());
}

#[gpui_kit::test]
fn a_cable_that_goes_nowhere_says_why(cx: &mut TestAppContext) {
    let mut document = drawn();
    document.devices.update("web", |d| d.device_type = DeviceType::Ups);
    let (session, view, _, cx) = open(document, cx);
    // From a port, without the cable tool.
    let (from, to) = (at_port(&view, "sw", 0, cx), unit(&view, "r1", 3, cx));
    drag(cx, from, to);
    drop_at(cx, to);
    assert_eq!(session.read_with(cx, |s, _| s.document().rack_cables.len()), 0);
    assert!(view.read_with(cx, |v, _| v.notice_words()).unwrap().contains("has no ports"));
}

#[gpui_kit::test]
fn patching_from_the_diagram_gives_drawn_gear_its_ports(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(drawn(), cx);
    cx.update(|window, cx| {
        view.update(cx, |v, cx| {
            v.open_patch(window, cx);
            v.apply_patch(window, cx);
        })
    });
    settle(cx);
    session.read_with(cx, |s, _| {
        assert_eq!(s.document().rack_cables.len(), 2);
        for cable in s.document().rack_cables.iter() {
            for end in [&cable.a_end, &cable.b_end] {
                let device = s.document().devices.get(end.device_id.as_str()).unwrap();
                assert!(device.interface(end.iface_id.as_str()).is_some());
            }
        }
    });
}

#[gpui_kit::test]
fn the_bar_follows_the_window_at_once(cx: &mut TestAppContext) {
    let (_, _, _, cx) = open(design(), cx);
    // Nothing else is drawn again after the scale of the screen has changed.
    cx.simulate_resize(size(px(880.), px(560.)));
    cx.run_until_parked();
    let save = cx.debug_bounds("rack-save").unwrap().right();
    assert!(save <= px(880.), "{save}");
}

/// How many frames are asked for without any time going by. A movement never stops then.
fn asked(cx: &mut VisualTestContext) -> usize {
    for n in 0..12 {
        cx.run_until_parked();
        if cx.update(|window, cx| window.simulate_next_frame(cx)) == 0 {
            return n;
        }
    }
    12
}

#[gpui_kit::test]
fn gear_can_be_taken_up_again_while_it_is_still_sliding(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    cx.update(|_, cx| cx.set_reduce_motion(false));
    let (from, to) = (unit(&view, "r1", 5, cx), unit(&view, "r1", 8, cx));
    drag(cx, from, to);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    settle(cx);
    // It is there from the first moment, and only its picture is on the way.
    assert_eq!(slot(&session, "srv", cx), ("r1".into(), 8));
    assert!(asked(cx) >= 12, "its picture slides");
    let next = unit(&view, "r1", 2, cx);
    drag(cx, to, next);
    drop_at(cx, next);
    assert_eq!(slot(&session, "srv", cx), ("r1".into(), 2));
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    settle(cx);
    assert!(asked(cx) < 3, "and then it rests");
}

#[gpui_kit::test]
fn a_refusal_shakes_once_and_is_said_in_words(cx: &mut TestAppContext) {
    let mut document = Document::new("Test");
    document.racks.insert(Rack { id: "r1".into(), ..Rack::new("r1", 4) });
    device(&mut document, "sw", "sw-24", "r1", 2);
    let (_, view, _, cx) = open(document, cx);
    cx.update(|_, cx| cx.set_reduce_motion(false));
    view.update(cx, |v, cx| v.pick_gear("server-4u", cx));
    let at = unit(&view, "r1", 3, cx);
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_click(at, Modifiers::default());
    assert!(asked(cx) >= 12);
    let words = view.read_with(cx, |v, _| v.notice_words()).unwrap_or_default();
    assert!(!words.is_empty());
    cx.executor().advance_clock(std::time::Duration::from_millis(400));
    settle(cx);
    assert!(asked(cx) < 3);
}

#[gpui_kit::test]
fn a_phone_goes_to_the_back_of_a_panel_port_that_is_patched(cx: &mut TestAppContext) {
    let mut document = design();
    device(&mut document, "panel", "patch-24", "r1", 12);
    join(&mut document, "patch", port("sw", 0), port("panel", 0));
    let mut phone = nexmap_model::Device::new(nexmap_model::DeviceType::IpPhone, 0., 0., "l".into());
    (phone.id, phone.name) = ("phone".into(), "Phone 3".into());
    phone
        .interfaces
        .push(nexmap_model::Interface { id: "phone-0".into(), ..nexmap_model::Interface::new("LAN") });
    document.devices.insert(phone);
    let (session, view, _, cx) = open(document, cx);
    // The panel is of an older project and not wired. It says so, and what to do.
    view.update(cx, |v, cx| v.connect(port("phone", 0), port("panel", 0), cx));
    settle(cx);
    let said = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.notice_words()).unwrap_or_default();
    assert!(said(cx).contains("its back is not wired yet"), "{}", said(cx));
    assert_eq!(cables(&session, cx).len(), 1);
    // It waits for the answer, and the cable goes in with it.
    cx.executor().advance_clock(std::time::Duration::from_secs(60));
    settle(cx);
    button(cx, "rack-notice-offer");
    let all = cables(&session, cx);
    assert_eq!((all.len(), &all[1].0), (2, &port("phone", 0)));
    let behind = session.read_with(cx, |s, _| {
        let panel = s.document().devices.get("panel").unwrap();
        assert!(nexmap_rack::trace::is_fully_wired(panel));
        panel.interfaces[0].through_to.clone().unwrap()
    });
    assert_eq!(all[1].1.iface_id, behind);
    assert!(said(cx).contains("at the back, where cables from the rooms go"), "{}", said(cx));
}

#[gpui_kit::test]
fn a_phone_goes_to_the_back_of_a_panel_and_to_the_front_when_somebody_says_so(cx: &mut TestAppContext) {
    let mut document = design();
    device(&mut document, "panel", "patch-24", "r1", 12);
    document.devices.update("panel", |d| {
        nexmap_rack::trace::wire_panel(d);
    });
    for id in ["one", "two", "three"] {
        let mut phone = nexmap_model::Device::new(nexmap_model::DeviceType::IpPhone, 0., 0., "l".into());
        (phone.id, phone.name) = (id.into(), format!("Phone {id}"));
        let lan = format!("{id}-0").as_str().into();
        phone.interfaces.push(nexmap_model::Interface { id: lan, ..nexmap_model::Interface::new("LAN") });
        document.devices.insert(phone);
    }
    let behind = |i: usize| {
        let panel = document.devices.get("panel").unwrap();
        let back = panel.interfaces[i].through_to.clone().unwrap();
        PortRef { device_id: "panel".into(), iface_id: back }
    };
    let backs = [behind(0), behind(1)];
    let (session, view, _, cx) = open(document, cx);
    // The front is free, and the back is where it goes, with a way to the front.
    view.update(cx, |v, cx| v.connect(port("one", 0), port("panel", 0), cx));
    settle(cx);
    assert_eq!(cables(&session, cx), [(port("one", 0), backs[0].clone())]);
    // The phone has no network yet.
    let said = view.read_with(cx, |v, _| v.notice_words()).unwrap_or_default();
    assert!(said.ends_with("Now join panel port 1 to the switch."), "{said}");
    button(cx, "rack-notice-offer");
    assert_eq!(cables(&session, cx), [(port("one", 0), port("panel", 0))]);
    session.update(cx, |s, cx| s.undo(cx));
    settle(cx);
    // Another phone finds the back taken, and may have the front. The port says so before it is pressed.
    let tip = |i: usize, cx: &mut VisualTestContext| {
        view.read_with(cx, |v, _| v.back_words(&port("panel", i)).unwrap_or_default())
    };
    assert_eq!(tip(0, cx), "", "nothing is in the hand");
    let first = session.read_with(cx, |s, _| s.document().rack_cables.at(0).unwrap().id.clone());
    view.update(cx, |v, cx| {
        v.choose_cable(first, cx);
        v.begin_outside(&"two".into(), cx)
    });
    settle(cx);
    assert_eq!(view.read_with(cx, |v, _| v.chosen_cables().len()), 0, "that is the way of another cable");
    let taken = "Free in front. At the back it has a cable already, to Phone one LAN.";
    assert_eq!((tip(0, cx), tip(1, cx)), (taken.into(), String::new()));
    cx.simulate_keystrokes("escape");
    settle(cx);
    view.update(cx, |v, cx| v.connect(port("two", 0), port("panel", 0), cx));
    settle(cx);
    let said = view.read_with(cx, |v, _| v.notice_words()).unwrap_or_default();
    assert!(said.contains("has a cable at the back already, to Phone one LAN."), "{said}");
    assert_eq!(cables(&session, cx).len(), 1);
    button(cx, "rack-notice-offer");
    assert_eq!(cables(&session, cx)[1], (port("two", 0), port("panel", 0)));
    // The patches go in front, one after the other, whatever is behind.
    view.update(cx, |v, cx| v.connect(port("sw", 1), port("panel", 1), cx));
    settle(cx);
    assert_eq!(cables(&session, cx)[2], (port("sw", 1), port("panel", 1)));
    // A phone may go behind that patch, and the port does not turn it away.
    view.update(cx, |v, cx| v.begin_outside(&"three".into(), cx));
    settle(cx);
    assert_eq!(tip(1, cx), "In use in front. This cable goes to its back, which is free.");
}

#[gpui_kit::test]
fn a_panel_from_the_library_is_wired_from_the_start(cx: &mut TestAppContext) {
    let (session, _, _, cx) = open(design(), cx);
    session.update(cx, |s, cx| s.edit("Add", cx, |d| device(d, "panel", "patch-48", "r1", 12)));
    session.read_with(cx, |s, _| {
        let panel = s.document().devices.get("panel").unwrap();
        assert!(nexmap_rack::trace::is_fully_wired(panel));
        assert_eq!(panel.count_ports(|_| false).1, 48);
        let issues = nexmap_engine::validate(s.document());
        assert!(!issues.iter().any(|i| i.code == nexmap_engine::Code::PanelOverCapacity));
    });
}

/// The materials of the first design: its lines, and where each of them is.
fn materials(view: &View, cx: &mut VisualTestContext) -> Vec<String> {
    view.read_with(cx, |v, _| v.schedule_words())
}

fn cell(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not on screen")).center();
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

fn keys(cx: &mut VisualTestContext, keys: &str) {
    // One at a time, as the next field has to be on screen before something is typed in it.
    for key in keys.split(' ') {
        cx.simulate_keystrokes(key);
        settle(cx);
    }
}

/// A list to order from said "length not known", and not that one press fills them in.
#[gpui_kit::test]
fn the_materials_offer_to_estimate_lengths(cx: &mut TestAppContext) {
    let mut document = design();
    let end = |device: &str, i: usize| port(device, i);
    let cable = nexmap_rack::cabling::connect(
        &mut document,
        end("sw", 5),
        end("srv", 1),
        "#64748b",
        nexmap_engine::LengthUnit::Metres,
    );
    let cable = cable.unwrap();
    document.rack_cables.update(cable.as_str(), |c| c.estimate(None));
    let (session, view, _, cx) = open(document, cx);
    view.update(cx, |v, cx| {
        v.list_all_racks(cx);
        v.show_schedule(Some(Schedule::Materials), cx);
    });
    settle(cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("rack-buy-lengths", cx);
    });
    settle(cx);
    session.read_with(cx, |s, _| {
        assert!(s.document().rack_cables.get(cable.as_str()).unwrap().length_ft.is_some());
    });
    assert!(!materials(&view, cx).iter().any(|l| l.contains("not known")));
}

/// One server in use changed every answer about a site that is only planned.
#[gpui_kit::test]
fn gear_added_to_a_planned_design_is_planned_and_that_is_said_once(cx: &mut TestAppContext) {
    use nexmap_model::Lifecycle::Planned;
    let mut document = design();
    let all: Vec<Id> = document.devices.iter().map(|d| d.id.clone()).collect();
    for id in &all {
        document.devices.update(id.as_str(), |d| d.status = Some(Planned));
    }
    let (session, _, _, cx) = open(document, cx);
    for said in [Some("It is planned, as all else here is."), None] {
        session.update(cx, |s, cx| {
            s.edit("Add", cx, |d| {
                let key = nexmap_rack::catalogue::gear("server-1u").unwrap();
                let free = (1..)
                    .find_map(|ru| nexmap_rack::placement::mount_new(d, key, "r2", &key.slot(ru, 1)).ok());
                assert!(free.is_some());
            });
        });
        settle(cx);
        session.read_with(cx, |s, _| {
            assert!(s.document().devices.iter().all(|d| d.status == Some(Planned)));
            assert_eq!(s.aside().as_deref(), said);
        });
    }
    // The first one in use changes what Lifelines answers for, which is said once as well.
    for is_said in [true, false] {
        session.update(cx, |s, cx| {
            s.edit("Status", cx, |d| {
                d.devices.update(all[0].as_str(), |d| d.status = Some(nexmap_model::Lifecycle::Active));
            });
            assert_eq!(s.aside().is_some_and(|said| said.contains("first device in use")), is_said);
            s.undo(cx);
        });
    }
}

#[gpui_kit::test]
fn stock_is_typed_in_its_line_and_comes_off_what_is_to_order(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    view.update(cx, |v, cx| {
        v.list_all_racks(cx);
        v.show_schedule(Some(Schedule::Materials), cx);
    });
    settle(cx);
    let first = materials(&view, cx)[0].clone();
    assert!(first.contains(", 1, 1, , , "), "{first}");
    // Two in stock, and one more than needed: nothing is left to order, and never less.
    cell(cx, "rack-in-stock-0");
    keys(cx, "2 tab 1 enter");
    let first = materials(&view, cx)[0].clone();
    assert!(first.contains(", 0, 1, 2, 1, "), "{first}");
    // Enter went on to the line below, in the same column.
    keys(cx, "3 enter");
    assert!(materials(&view, cx)[1].contains(", 4, 1, , 3, "), "{:?}", materials(&view, cx));
    // What is no number changes nothing, and says so.
    cell(cx, "rack-spare-0");
    keys(cx, "x enter");
    assert!(materials(&view, cx)[0].contains(", 0, 1, 2, 1, "));
    let said = view.read_with(cx, |v, _| v.notice_words()).unwrap();
    assert!(said.contains("whole number"), "{said}");
    // Escape leaves it as it was, and an empty cell takes the stock away again.
    cell(cx, "rack-in-stock-0");
    keys(cx, "9 escape");
    assert!(materials(&view, cx)[0].contains(", 0, 1, 2, 1, "));
    assert!(view.read_with(cx, |v, _| v.open_schedule()).is_some(), "the list stays open");
    cell(cx, "rack-in-stock-0");
    keys(cx, "backspace enter escape");
    assert!(materials(&view, cx)[0].contains(", 2, 1, , 1, "), "{:?}", materials(&view, cx));
    session.update(cx, |s, cx| s.undo(cx));
    settle(cx);
    assert!(materials(&view, cx)[0].contains(", 0, 1, 2, 1, "), "one step for each");
}

/// In the window of the app, where Tab goes from one thing to the next by itself, and without a pause.
#[gpui_kit::test]
fn what_is_typed_straight_after_tab_is_in_the_next_cell(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::rack::init(cx);
        cx.set_reduce_motion(true);
    });
    let session = cx.new(|_| Session::new(design()));
    let shared = session.clone();
    let slot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let inside = slot.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| RackDesigner::new(shared, window, cx));
        *inside.borrow_mut() = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    cx.update(|window, _| window.activate_window());
    cx.simulate_resize(size(px(1440.), px(900.)));
    let view: View = slot.borrow().clone().unwrap();
    view.update(cx, |v, cx| {
        v.list_all_racks(cx);
        v.show_schedule(Some(Schedule::Materials), cx);
    });
    settle(cx);
    cell(cx, "rack-in-stock-0");
    cx.simulate_keystrokes("2 tab 3 tab a s k space shift-tab 4 enter");
    settle(cx);
    let first = materials(&view, cx)[0].clone();
    assert!(first.contains(", 3, 1, 2, 4, ask"), "{first}");
    // And from the name of a line of one's own.
    cell(cx, "rack-add-line");
    cx.simulate_keystrokes("n u t s tab 5 0 tab 1 0 enter");
    settle(cx);
    let last = materials(&view, cx).last().cloned().unwrap();
    assert!(last.starts_with("nuts, ") && last.contains(", 40, 50, 10, , "), "{last}");
}

#[gpui_kit::test]
fn a_line_of_ones_own_is_there_once_it_has_a_name(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    view.update(cx, |v, cx| v.show_schedule(Some(Schedule::Materials), cx));
    settle(cx);
    let count = |cx: &mut VisualTestContext| session.read_with(cx, |s, _| s.document().purchases.len());
    // The list was of one rack. Own lines are for all of them.
    cell(cx, "rack-add-line");
    keys(cx, "enter");
    assert_eq!(count(cx), 0, "one without a name is not kept");
    cell(cx, "rack-add-line");
    keys(cx, "n u t s enter 5 0 tab 4 0 enter");
    let last = materials(&view, cx).last().cloned().unwrap();
    assert!(last.starts_with("nuts, ") && last.contains(", 10, 50, 40, , "), "{last}");
    let at = materials(&view, cx).len() - 1;
    cx.update(|window, cx| window.click(("rack-drop-line", at), cx));
    settle(cx);
    assert_eq!(count(cx), 0);
    session.update(cx, |s, cx| s.undo(cx));
    settle(cx);
    assert_eq!(count(cx), 1);
}

#[gpui_kit::test]
fn a_line_being_typed_is_kept_when_the_design_is_left(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(design(), cx);
    view.update(cx, |v, cx| v.show_schedule(Some(Schedule::Materials), cx));
    settle(cx);
    cell(cx, "rack-add-line");
    keys(cx, "n u t s");
    cx.update(|window, cx| view.update(cx, |v, cx| v.keep_typed(window, cx)));
    settle(cx);
    assert_eq!(session.read_with(cx, |s, _| s.document().purchases.len()), 1);
}

#[gpui_kit::test]
fn what_is_not_planned_is_not_to_order(cx: &mut TestAppContext) {
    let mut document = design();
    document.devices.update("sw", |d| d.status = Some(nexmap_model::Lifecycle::Planned));
    let (_, view, _, cx) = open(document, cx);
    view.update(cx, |v, cx| {
        v.list_all_racks(cx);
        v.show_schedule(Some(Schedule::Materials), cx);
    });
    settle(cx);
    cell(cx, "there-already");
    keys(cx, "down down enter");
    let lines = materials(&view, cx);
    let line = |name: &str| {
        lines.iter().find(|l| l.to_lowercase().contains(name)).unwrap_or_else(|| panic!("{lines:?}"))
    };
    assert!(line("server").contains(", 0, 1, 1, , , "), "{lines:?}");
    assert!(line("switch").contains(", 1, 1, 0, , , "), "{lines:?}");
    let said = view.read_with(cx, |v, _| v.list_says()).join(" ");
    assert!(said.contains("1 thing without a status counts as there. 3 pieces"), "{said}");
    // One press says that it is still to come, and it is on the list to order.
    cell(cx, "rack-buy-planned");
    settle(cx);
    let lines = materials(&view, cx);
    let server = lines.iter().find(|l| l.to_lowercase().contains("server")).unwrap();
    assert!(server.contains(", 1, 1, 0, , , "), "{lines:?}");
    assert_eq!(view.read_with(cx, |v, _| v.notice_words()).as_deref(), Some("1 device is planned now."));
    assert!(cx.debug_bounds("rack-buy-planned").is_none());
}

#[gpui_kit::test]
fn a_cable_says_for_itself_whether_it_is_there(cx: &mut TestAppContext) {
    let mut document = design();
    document.rack_cables.insert(nexmap_model::RackCable {
        id: "c".into(),
        ..nexmap_model::RackCable::new(port("sw", 0), port("srv", 0), "#2563eb")
    });
    let (session, view, _, cx) = open(document, cx);
    view.update(cx, |v, cx| v.choose_cable("c".into(), cx));
    settle(cx);
    let status = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.document().rack_cables.get("c").unwrap().status.clone())
    };
    for (share, wanted) in [
        (0.5, Some(nexmap_model::Lifecycle::Active)),
        (0.9, Some(nexmap_model::Lifecycle::Planned)),
        (0.1, None),
    ] {
        let all = cx.debug_bounds("rack-cable-status").unwrap();
        let at = point(all.left() + all.size.width * share, all.center().y);
        cx.simulate_click(at, Modifiers::default());
        settle(cx);
        assert_eq!(status(cx), wanted);
    }
}

/// A panel, a switch and a server, with a cable from each of the first three ports of the panel to
/// the switch, and one from the switch to the server. The second has a length that somebody typed.
fn patched() -> Document {
    let mut document = design();
    device(&mut document, "pp", "patch-24", "r1", 11);
    document.devices.update("pp", |d| {
        for (i, port) in d.interfaces.iter_mut().enumerate() {
            port.id = format!("pp-{i}").as_str().into();
            port.through_to = None;
        }
    });
    let ends = [("pp", 0, 2), ("pp", 1, 0), ("pp", 2, 1), ("srv", 0, 3)];
    for (i, (from, at, to)) in ends.into_iter().enumerate() {
        let cable = nexmap_model::RackCable::new(port(from, at), port("sw", to), "#2563eb");
        document.rack_cables.insert(nexmap_model::RackCable { id: format!("c{i}").as_str().into(), ..cable });
    }
    document.rack_cables.update("c0", |c| c.estimate(Some(40.)));
    document.rack_cables.update("c1", |c| c.give_length(Some(16.)));
    document
}

fn labels_and_lengths(session: &Entity<Session>, cx: &mut VisualTestContext) -> Vec<(String, f64)> {
    session.read_with(cx, |s, _| {
        let cables = s.document().rack_cables.iter();
        cables.map(|c| (c.label.clone().unwrap_or_default(), c.length_ft.unwrap_or(0.))).collect()
    })
}

fn press(cx: &mut VisualTestContext, name: &'static str, modifiers: Modifiers) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}")).center();
    cx.simulate_click(at, modifiers);
    settle(cx);
}

#[gpui_kit::test]
fn all_lengths_are_shown_before_they_are_written_and_a_typed_one_stays(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(patched(), cx);
    let before = labels_and_lengths(&session, cx);
    let open = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| view.update(cx, |v, cx| v.open_lengths(window, cx)));
        settle(cx);
    };
    open(cx);
    let words = view.read_with(cx, |v, _| v.many_words());
    assert_eq!(words.len(), 4, "{words:?}");
    assert!(words[0].contains("Somebody typed this"), "what was typed comes first: {words:?}");
    assert_eq!(labels_and_lengths(&session, cx), before, "nothing is written yet");
    press(cx, "rack-write-many", Modifiers::default());
    let after = labels_and_lengths(&session, cx);
    assert_eq!(after[1].1, 16.);
    assert!([0, 2, 3].iter().all(|i| after[*i].1 > 0. && after[*i].1 < 16.), "{after:?}");
    let said = view.read_with(cx, |v, _| v.notice_words()).unwrap();
    assert!(said.contains("3 lengths") && said.contains("typed stays"), "{said}");

    // Ticked, it goes too. Each is one step to take back.
    open(cx);
    press(cx, "rack-many-held", Modifiers::default());
    press(cx, "rack-write-many", Modifiers::default());
    assert!(labels_and_lengths(&session, cx)[1].1 < 16.);
    session.update(cx, |s, cx| s.undo(cx));
    assert_eq!(labels_and_lengths(&session, cx), after);
    session.update(cx, |s, cx| s.undo(cx));
    assert_eq!(labels_and_lengths(&session, cx), before);
}

#[gpui_kit::test]
fn cables_are_numbered_by_a_pattern_that_says_what_is_there_twice(cx: &mut TestAppContext) {
    let mut document = patched();
    document.rack_cables.update("c2", |c| c.label = Some("P-01".into()));
    let (session, view, _, cx) = open(document, cx);
    view.update(cx, |v, cx| v.show_schedule(Some(Schedule::Cables), cx));
    settle(cx);
    let open = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| view.update(cx, |v, cx| v.open_numbers(window, cx)));
        settle(cx);
    };
    let labels = |cx: &mut VisualTestContext| -> Vec<String> {
        labels_and_lengths(&session, cx).into_iter().map(|(label, _)| label).collect()
    };
    open(cx);
    // What cannot be read is said, and nothing can be written.
    cx.simulate_keystrokes("secondary-a");
    settle(cx);
    cx.simulate_input("P-{prt}");
    settle(cx);
    assert!(cx.debug_bounds("rack-pattern-said").is_some());
    press(cx, "rack-write-many", Modifiers::default());
    assert_eq!(labels(cx), ["", "", "P-01", ""]);

    cx.update(|window, cx| view.update(cx, |v, cx| v.put_pattern("P-{port}", window, cx)));
    settle(cx);
    let words = view.read_with(cx, |v, _| v.many_words());
    assert!(words[0].ends_with("–, P-01 (Twice)"), "{words:?}");
    assert!(words[2].ends_with("P-01, – (Keeps its label)"), "{words:?}");
    assert!(words[3].contains("no patch panel at either end"), "{words:?}");
    // Ticked, the one with a label gets the number of its port, and nothing is there twice.
    press(cx, "rack-many-held", Modifiers::default());
    assert!(!view.read_with(cx, |v, _| v.many_words()).join(" ").contains("Twice"));
    press(cx, "rack-write-many", Modifiers::default());
    assert_eq!(labels(cx), ["P-01", "P-02", "P-03", ""]);
    session.read_with(cx, |s, _| {
        assert_eq!(s.document().project.label_scheme.as_deref(), Some("P-{port}"));
    });

    // The rest gets another pattern, and the others are left alone.
    open(cx);
    cx.update(|window, cx| view.update(cx, |v, cx| v.put_pattern("UP-{number:01}", window, cx)));
    settle(cx);
    press(cx, "rack-write-many", Modifiers::default());
    assert_eq!(labels(cx), ["P-01", "P-02", "P-03", "UP-01"]);
    session.update(cx, |s, cx| s.undo(cx));
    session.update(cx, |s, cx| s.undo(cx));
    assert_eq!(labels(cx), ["", "", "P-01", ""]);
    session.read_with(cx, |s, _| assert_eq!(s.document().project.label_scheme, None));
}

#[gpui_kit::test]
fn several_cables_are_chosen_in_the_list_and_changed_together(cx: &mut TestAppContext) {
    let (session, view, _, cx) = open(patched(), cx);
    view.update(cx, |v, cx| v.show_schedule(Some(Schedule::Cables), cx));
    settle(cx);
    let chosen = |cx: &mut VisualTestContext| {
        let mut all = view.read_with(cx, |v, _| v.chosen_cables());
        all.sort();
        all.iter().map(ToString::to_string).collect::<Vec<_>>()
    };
    let shift = Modifiers { shift: true, ..Modifiers::default() };
    press(cx, "rack-row-0", Modifiers::default());
    press(cx, "rack-row-2", shift);
    assert_eq!(chosen(cx), ["c0", "c1", "c2"]);
    // Shorter again from where it began, and then one more and one less.
    press(cx, "rack-row-1", shift);
    assert_eq!(chosen(cx), ["c0", "c1"]);
    let control = cx.update(|_, cx| Modifiers::secondary_key(cx));
    press(cx, "rack-row-3", control);
    press(cx, "rack-row-0", control);
    assert_eq!(chosen(cx), ["c1", "c3"]);
    press(cx, "rack-numbers", Modifiers::default());
    cx.update(|window, cx| view.update(cx, |v, cx| v.put_pattern("K{number}", window, cx)));
    settle(cx);
    assert_eq!(view.read_with(cx, |v, _| v.many_words()).len(), 2);
    press(cx, "rack-write-many", Modifiers::default());
    let labels: Vec<String> = labels_and_lengths(&session, cx).into_iter().map(|(l, _)| l).collect();
    assert_eq!(labels, ["", "K1", "", "K2"]);
    // They go together too, in one step.
    cx.simulate_keystrokes("delete");
    settle(cx);
    session.read_with(cx, |s, _| assert_eq!(s.document().rack_cables.len(), 2));
    session.update(cx, |s, cx| s.undo(cx));
    session.read_with(cx, |s, _| assert_eq!(s.document().rack_cables.len(), 4));
    // One alone is one again, and with one chosen the window is for all.
    press(cx, "rack-row-1", Modifiers::default());
    assert_eq!(chosen(cx), ["c1"]);
    cx.update(|window, cx| view.update(cx, |v, cx| v.open_numbers(window, cx)));
    settle(cx);
    assert_eq!(view.read_with(cx, |v, _| v.many_words()).len(), 4);
}

fn field(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx.debug_bounds(name).unwrap();
    cx.simulate_click(point(at.center().x, at.bottom() - px(14.)), Modifiers::default());
    settle(cx);
    cx.simulate_keystrokes("secondary-a");
}

/// Esc gives a field what it said when somebody came to it, also after a pause has stored some of
/// what was typed.
/// Tab went on below the edge of the details, and somebody typed where nothing was to be seen.
#[gpui_kit::test]
fn tab_brings_the_next_field_into_sight(cx: &mut TestAppContext) {
    let (session, _, _, cx) = open(design(), cx);
    cx.simulate_resize(size(px(1440.), px(620.)));
    // Only the window in front tells its fields that the keyboard came.
    cx.update(|window, _| window.activate_window());
    session.update(cx, |s, cx| s.select(["srv".into()].into(), false, cx));
    settle(cx);
    let owner = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.document().devices.get("srv").unwrap().owner.clone())
    };
    let bottom = |cx: &mut VisualTestContext| cx.debug_bounds("field-Owner").unwrap().bottom();
    assert!(bottom(cx) > px(620.), "it begins below the edge");
    field(cx, "field-Name");
    for _ in 0..60 {
        // As the window does it for Tab.
        cx.update(|window, cx| window.focus_next(cx));
        settle(cx);
        cx.simulate_input("7");
        cx.executor().advance_clock(Duration::from_secs(2));
        settle(cx);
        if owner(cx).is_some() {
            break;
        }
    }
    assert_eq!(owner(cx).as_deref(), Some("7"), "Tab comes to it");
    assert!(bottom(cx) <= px(620.), "{:?}", bottom(cx));
}

#[gpui_kit::test]
fn escape_puts_back_what_a_field_said(cx: &mut TestAppContext) {
    let mut document = design();
    document.devices.update("srv", |d| d.owner = Some("IT".into()));
    let (session, _, _, cx) = open(document, cx);
    cx.simulate_resize(size(px(1440.), px(2400.)));
    session.update(cx, |s, cx| s.select(["srv".into()].into(), false, cx));
    settle(cx);
    let owner = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.document().devices.get("srv").unwrap().owner.clone())
    };
    for (wait, stored) in [(0, "IT"), (2, "Wrong")] {
        field(cx, "field-Owner");
        cx.simulate_input("Wrong");
        cx.executor().advance_clock(Duration::from_secs(wait));
        settle(cx);
        assert_eq!(owner(cx).as_deref(), Some(stored));
        cx.simulate_keystrokes("escape");
        settle(cx);
        assert_eq!(owner(cx).as_deref(), Some("IT"));
        // The field says so too: a letter more is added to that.
        field(cx, "field-Owner");
        cx.simulate_keystrokes("end");
        cx.simulate_input("X");
        cx.simulate_keystrokes("enter");
        settle(cx);
        assert_eq!(owner(cx).as_deref(), Some("ITX"));
        session.update(cx, |s, cx| s.undo(cx));
        settle(cx);
    }
}

#[gpui_kit::test]
fn a_warranty_ends_on_a_day_there_is(cx: &mut TestAppContext) {
    let (session, _, _, cx) = open(design(), cx);
    cx.simulate_resize(size(px(1440.), px(2400.)));
    session.update(cx, |s, cx| s.select(["srv".into()].into(), false, cx));
    settle(cx);
    let ends = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.document().devices.get("srv").unwrap().warranty_expiry.clone())
    };
    for (typed, kept) in [("2027-03-31", Some("2027-03-31")), ("2027-13-45", Some("2027-03-31")), ("", None)]
    {
        field(cx, "field-Warranty until");
        if typed.is_empty() {
            cx.simulate_keystrokes("delete");
        }
        cx.simulate_input(typed);
        cx.simulate_keystrokes("enter");
        settle(cx);
        assert_eq!(ends(cx).as_deref(), kept);
    }
}

/// A switch that says nothing of PoE, and phones on it. Every way out of the note is one press away,
/// and another switch takes its place with all that hangs on it.
#[gpui_kit::test]
fn phones_without_power_have_ways_out(cx: &mut TestAppContext) {
    let mut d = Document::new("Shop");
    let rack = Rack { id: "r1".into(), ru_height: 12, ..Rack::new("Cabinet", 12) };
    d.racks.insert(rack);
    let layer = d.layers.at(0).unwrap().id.clone();
    let made = nexmap_rack::catalogue::gear("sw-24").unwrap();
    let mut switch = Device { id: "sw".into(), ..made.device("SW-1", layer.clone()) };
    (switch.rack_id, switch.ru) = (Some("r1".into()), Some(5));
    for (i, port) in switch.interfaces.iter().take(3).enumerate() {
        let id = format!("p{i}");
        let phone =
            Device { id: id.as_str().into(), ..Device::new(DeviceType::IpPhone, 0., 200., layer.clone()) };
        let phone = Device {
            name: format!("Phone {i}"),
            interfaces: vec![nexmap_model::Interface::new("LAN")],
            ..phone
        };
        let a = PortRef { device_id: "sw".into(), iface_id: port.id.clone() };
        let b = PortRef { device_id: id.as_str().into(), iface_id: phone.interfaces[0].id.clone() };
        d.rack_cables.insert(nexmap_model::RackCable::new(a, b, "#3366cc"));
        d.devices.insert(phone);
    }
    d.devices.insert(switch);
    let (session, view, _, cx) = open(d.clone(), cx);
    let now = |cx: &mut VisualTestContext| session.read_with(cx, |s, _| s.document().clone());
    let back = |cx: &mut VisualTestContext| {
        session.update(cx, |s, cx| s.undo(cx));
        settle(cx);
        assert_eq!(now(cx).devices, d.devices, "one step takes it back");
    };
    let press = |name: &'static str, cx: &mut VisualTestContext| {
        view.update(cx, |v, cx| v.show_suggested(&[], cx));
        cx.executor().advance_clock(std::time::Duration::from_secs(1));
        settle(cx);
        let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not on screen")).center();
        cx.simulate_click(at, Modifiers::default());
        settle(cx);
    };
    view.update(cx, |v, cx| v.show_task(None, cx));
    for way in ["rack-fix-This switch gives PoE", "rack-fix-They have their own power supply"] {
        press(way, cx);
        assert!(nexmap_rack::poe::unfed(&now(cx)).is_empty(), "{way}");
        back(cx);
    }
    press("rack-replace-switch", cx);
    let (label, words) = view.read_with(cx, |v, _| v.replacement()).expect("one is chosen");
    assert_eq!(label, "24-port PoE switch, 4 uplinks");
    assert!(words.starts_with("Everything that is connected"), "{words}");
    assert_eq!(now(cx), d, "nothing has changed yet");
    cx.update(|window, cx| window.click("rack-replace-go", cx));
    settle(cx);
    let after = now(cx);
    assert!(nexmap_rack::poe::unfed(&after).is_empty());
    assert_eq!((&after.devices.get("sw").unwrap().name, after.rack_cables.len()), (&"SW-1".to_owned(), 3));
    back(cx);
}
