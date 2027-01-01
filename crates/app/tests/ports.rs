//! Ports, parts and cables with real pointer and key events: joining two ports that take
//! something in between, telling kinds of cable apart, and composing a device.

#![allow(clippy::unwrap_used)]

use gpui_kit::{
    AppContext as _, Entity, Focusable as _, Modifiers, MouseButton, Pixels, Point as ScreenPoint,
    TestAppContext, VisualTestContext, point, px, size,
};
use nexmap_app::{
    editor::Session,
    rack::{PartsEditor, RackDesigner, Shown},
};
use nexmap_engine::fit::cable::Family;
use nexmap_model::{Device, DeviceType, Document, Id, Interface, Point, PortRef, Rack, load, to_json};
use nexmap_rack::Side;

type View = Entity<RackDesigner>;

/// A unit with ports of these kinds, named `{id}-0` and so on.
fn unit(document: &mut Document, id: &str, kind: DeviceType, ru: i32, ports: &[&str]) {
    let layer = document.layers.at(0).unwrap().id.clone();
    let interfaces = ports.iter().enumerate().map(|(i, kind)| Interface {
        id: format!("{id}-{i}").as_str().into(),
        kind: Some((*kind).into()),
        ..Interface::new(format!("p{i}"))
    });
    document.devices.insert(Device {
        id: id.into(),
        name: id.into(),
        interfaces: interfaces.collect(),
        rack_id: Some("r1".into()),
        ru: Some(ru),
        ru_span: Some(1),
        ..Device::new(kind, -9999., -9999., layer)
    });
}

/// One rack: a switch with cages and jacks over a server, and a panel.
fn design() -> Document {
    let mut document = Document::new("Test");
    document.racks.insert(Rack { id: "r1".into(), ..Rack::new("r1", 12) });
    unit(&mut document, "sw", DeviceType::Switch, 9, &["SFP+", "SFP+", "SFP+", "SFP+", "RJ45", "RJ45"]);
    unit(&mut document, "srv", DeviceType::Server, 5, &["RJ45", "RJ45", "RJ45", "RJ45", "SFP+", "SFP+"]);
    unit(&mut document, "pp", DeviceType::PatchPanel, 2, &["LC single-mode", "LC single-mode"]);
    document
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
    cx.update(|window, cx| view.focus_handle(cx).focus(window, cx));
    settle(cx);
    (session, view, cx)
}

fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn port(device: &str, index: usize) -> PortRef {
    PortRef { device_id: device.into(), iface_id: format!("{device}-{index}").as_str().into() }
}

fn at_port(view: &View, device: &str, index: usize, cx: &mut VisualTestContext) -> ScreenPoint<Pixels> {
    view.read_with(cx, |v, _| v.window_point(v.port_point(&port(device, index)).unwrap()))
}

/// Draws a cable from port to port with the pointer.
fn draw(view: &View, from: (&str, usize), to: (&str, usize), cx: &mut VisualTestContext) {
    let (a, b) = (at_port(view, from.0, from.1, cx), at_port(view, to.0, to.1, cx));
    cx.simulate_mouse_down(a, MouseButton::Left, Modifiers::default());
    for step in 1..=8 {
        let t = step as f32 / 8.;
        let at = point(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
    }
    cx.simulate_mouse_up(b, MouseButton::Left, Modifiers::default());
    settle(cx);
}

fn press(cx: &mut VisualTestContext, selector: &'static str) {
    let area = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is not on the screen"));
    cx.simulate_click(area.center(), Modifiers::default());
    settle(cx);
}

fn document(session: &Entity<Session>, cx: &mut VisualTestContext) -> Document {
    session.read_with(cx, |s, _| s.document().clone())
}

fn asking(view: &View, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |v, _| v.is_asking())
}

/// What is saved is what opens again.
fn survives(document: &Document) {
    let again = load(to_json(document).unwrap().as_bytes()).unwrap();
    assert_eq!((again.repairs, &again.document), (vec![], document));
}

#[gpui_kit::test]
fn a_cable_from_a_cage_to_a_jack_asks_what_goes_in_between(cx: &mut TestAppContext) {
    let (session, view, cx) = open(design(), cx);
    draw(&view, ("sw", 0), ("srv", 0), cx);
    assert!(asking(&view, cx) && document(&session, cx).rack_cables.is_empty());
    assert!(cx.debug_bounds("rack-question").is_some());
    // The best is chosen, so Enter takes it.
    cx.simulate_keystrokes("enter");
    settle(cx);
    let now = document(&session, cx);
    assert!(!asking(&view, cx));
    assert_eq!(now.rack_cables.len(), 1);
    assert_eq!(now.devices.get("sw").unwrap().interfaces[0].module.as_deref(), Some("10gbase-t"));
    survives(&now);
    // One step back takes both away.
    cx.simulate_keystrokes("secondary-z");
    settle(cx);
    let now = document(&session, cx);
    assert!(now.rack_cables.is_empty() && now.devices.get("sw").unwrap().interfaces[0].module.is_none());
}

#[gpui_kit::test]
fn the_question_is_answered_with_the_pointer_or_left_with_escape(cx: &mut TestAppContext) {
    let (session, view, cx) = open(design(), cx);
    draw(&view, ("sw", 0), ("srv", 0), cx);
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!asking(&view, cx) && document(&session, cx).rack_cables.is_empty());

    draw(&view, ("sw", 0), ("srv", 0), cx);
    press(cx, "rack-way-converter");
    press(cx, "rack-way-go");
    let now = document(&session, cx);
    let converter = now.devices.iter().find(|d| d.device_type == DeviceType::MediaConverter).unwrap();
    assert_eq!((now.rack_cables.len(), converter.rack_id.is_some()), (2, true));
    survives(&now);

    // Keys go down and up the list, round its ends, to the last answer.
    draw(&view, ("sw", 1), ("srv", 1), cx);
    cx.simulate_keystrokes("up enter");
    settle(cx);
    let now = document(&session, cx);
    assert_eq!(now.rack_cables.iter().filter(|c| c.as_is == Some(true)).count(), 1);
}

#[gpui_kit::test]
fn an_answer_can_be_kept_for_the_design_and_taken_back(cx: &mut TestAppContext) {
    let (session, view, cx) = open(design(), cx);
    draw(&view, ("sw", 0), ("srv", 0), cx);
    press(cx, "rack-way-copper-1g");
    press(cx, "rack-way-again");
    press(cx, "rack-way-go");
    assert_eq!(document(&session, cx).join_choices.get("cage-jack").map(String::as_str), Some("copper-1g"));
    draw(&view, ("sw", 1), ("srv", 1), cx);
    let now = document(&session, cx);
    assert!(!asking(&view, cx));
    assert_eq!(now.devices.get("sw").unwrap().interfaces[1].module.as_deref(), Some("1000base-t"));
    survives(&now);
    session.update(cx, |s, cx| s.edit("Ask", cx, |d| d.join_choices.clear()));
    settle(cx);
    draw(&view, ("sw", 2), ("srv", 2), cx);
    assert!(asking(&view, cx));
}

#[gpui_kit::test]
fn plain_ports_are_joined_without_a_word_in_the_colour_of_their_kind(cx: &mut TestAppContext) {
    let (session, view, cx) = open(design(), cx);
    draw(&view, ("sw", 4), ("srv", 0), cx);
    let now = document(&session, cx);
    assert!(!asking(&view, cx));
    let cable = now.rack_cables.at(0).unwrap();
    assert_eq!((cable.color.as_str(), &cable.kind), ("#2563eb", &None));
    // Two cages are a choice and not a fault: the usual cable is marked down nowhere.
    draw(&view, ("sw", 0), ("srv", 4), cx);
    assert!(asking(&view, cx));
    cx.simulate_keystrokes("enter");
    settle(cx);
    let now = document(&session, cx);
    let dac = now.rack_cables.at(1).unwrap();
    assert_eq!((dac.color.as_str(), &dac.kind, dac.as_is), ("#52525b", &None, None));
}

#[gpui_kit::test]
fn an_end_that_moves_to_a_cage_asks_too(cx: &mut TestAppContext) {
    let (session, view, cx) = open(design(), cx);
    draw(&view, ("sw", 4), ("srv", 0), cx);
    draw(&view, ("sw", 4), ("sw", 0), cx);
    assert!(asking(&view, cx));
    cx.simulate_keystrokes("enter");
    settle(cx);
    let now = document(&session, cx);
    let cable = now.rack_cables.at(0).unwrap();
    assert!([&cable.a_end, &cable.b_end].contains(&&port("sw", 0)));
    assert!(now.devices.get("sw").unwrap().interfaces[0].module.is_some());
}

#[gpui_kit::test]
fn a_run_goes_on_with_the_same_answer(cx: &mut TestAppContext) {
    let (session, view, cx) = open(design(), cx);
    draw(&view, ("sw", 0), ("srv", 0), cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    view.update(cx, |v, cx| v.continue_run(usize::MAX, cx));
    settle(cx);
    let now = document(&session, cx);
    assert!(!asking(&view, cx));
    assert_eq!(now.rack_cables.len(), 6, "the last two have the cage on the other side");
    let modules = now.devices.get("sw").unwrap().interfaces.iter().filter(|p| p.module.is_some()).count();
    assert_eq!(modules, 4);
}

#[gpui_kit::test]
fn what_a_run_offers_never_covers_the_tools(cx: &mut TestAppContext) {
    let (_, view, cx) = open(design(), cx);
    draw(&view, ("sw", 0), ("srv", 0), cx);
    cx.simulate_keystrokes("enter");
    for width in [1440., 1100., 1000., 900., 800., 700., 600.] {
        cx.simulate_resize(size(px(width), px(700.)));
        settle(cx);
        let [run, tools, zoom, stage] = ["rack-run", "rack-tools", "rack-zoom", "rack-stage"]
            .map(|name| cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} at {width}")));
        assert!(!run.intersects(&tools) && !run.intersects(&zoom), "{width}: {run:?} {tools:?}");
        assert!(run.left() >= stage.left() && run.right() <= stage.right(), "{width}: {run:?} {stage:?}");
    }
}

#[gpui_kit::test]
fn the_window_with_the_lists_asks_in_its_own_place(cx: &mut TestAppContext) {
    let (session, view, cx) = open(design(), cx);
    cx.simulate_keystrokes("p");
    settle(cx);
    view.update_in(cx, |v, window, cx| {
        v.choose_ports(port("sw", 0), port("srv", 0), cx);
        v.join_ports(0, window, cx);
    });
    settle(cx);
    assert!(asking(&view, cx));
    assert!(cx.debug_bounds("rack-question").is_none(), "there is never a second window");
    press(cx, "rack-way-go");
    assert_eq!(document(&session, cx).rack_cables.len(), 1);
    // It is back at the lists, with the next pair ready.
    view.update_in(cx, |v, window, cx| v.join_ports(0, window, cx));
    settle(cx);
    assert!(asking(&view, cx));
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!asking(&view, cx));
}

#[gpui_kit::test]
fn the_key_of_the_kinds_shows_hides_and_colours(cx: &mut TestAppContext) {
    let (session, view, cx) = open(design(), cx);
    draw(&view, ("sw", 4), ("srv", 0), cx);
    draw(&view, ("sw", 0), ("srv", 4), cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    press(cx, "rack-kinds-open");
    let kinds = view.read_with(cx, |v, _| v.kinds_in_view());
    assert_eq!(kinds, [(Family::Copper, 1), (Family::Dac, 1)], "only what is in view");
    press(cx, "rack-kind-eye-dac");
    press(cx, "rack-kind-eye-dac");
    assert_eq!(view.read_with(cx, |v, _| v.kind_shown(Family::Dac)), Shown::Hidden);
    press(cx, "rack-kinds-all");
    press(cx, "rack-kind-line-copper");
    assert_eq!(view.read_with(cx, |v, _| v.kind_shown(Family::Dac)), Shown::Hidden);
    press(cx, "rack-kind-line-copper");
    assert_eq!(view.read_with(cx, |v, _| v.kind_shown(Family::Dac)), Shown::Full);
    let before = document(&session, cx);
    press(cx, "rack-kinds-colour");
    assert_eq!(document(&session, cx), before, "the design does not change");
    assert_eq!(view.read_with(cx, |v, _| v.side()), Side::Front);
    let _ = Id::from("");
}

#[gpui_kit::test]
fn the_rack_stands_beside_the_key(cx: &mut TestAppContext) {
    let (_, view, cx) = open(design(), cx);
    for solid in [false, true] {
        view.update(cx, |v, cx| v.show_in_3d(solid, cx));
        for width in [1440., 1000., 880.] {
            cx.simulate_resize(size(px(width), px(900.)));
            settle(cx);
            // The panel at the foot of the rack is what the key used to cover.
            let foot = |cx: &mut VisualTestContext| {
                view.read_with(cx, |v, _| match solid {
                    true => v.port_in_room(&port("pp", 0)),
                    false => v.port_point(&port("pp", 0)).map(|p| v.window_point(p)),
                })
            };
            let before = foot(cx).expect("the port is on the drawing");
            cx.simulate_keystrokes("k");
            settle(cx);
            let key = cx.debug_bounds("rack-kinds").expect("the key");
            let beside = foot(cx).expect("the port is still there");
            // Or a low rack may stand over it.
            let clear = beside.x > key.right() || beside.y < key.top() - px(80.);
            assert!(clear, "{width} wide, 3D {solid}: {beside:?} under {key:?}");
            cx.simulate_keystrokes("k");
            settle(cx);
            let after = foot(cx).unwrap();
            assert!((after.x - before.x).abs() < px(1.), "it goes back when the key closes");
        }
    }
}

// ---- ports and parts -------------------------------------------------------

type Editor = Entity<PartsEditor>;

fn open_parts<'a>(
    document: Document,
    device: &str,
    cx: &'a mut TestAppContext,
) -> (Entity<Session>, Editor, &'a mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::rack::init(cx);
        cx.set_reduce_motion(true);
    });
    let session = cx.new(|_| Session::new(document));
    let (shared, id) = (session.clone(), Id::from(device));
    let (view, cx) = cx.add_window_view(|window, cx| PartsEditor::new(shared, id, window, cx));
    cx.simulate_resize(size(px(1440.), px(900.)));
    cx.update(|window, cx| view.focus_handle(cx).focus(window, cx));
    settle(cx);
    (session, view, cx)
}

/// A server with nothing on it yet, cabled to nothing.
fn bare() -> Document {
    let mut document = design();
    document.devices.update("srv", |d| d.interfaces.clear());
    document
}

fn device(session: &Entity<Session>, id: &str, cx: &mut VisualTestContext) -> Device {
    document(session, cx).devices.get(id).unwrap().clone()
}

fn spot(view: &Editor, name: &str, cx: &mut VisualTestContext) -> ScreenPoint<Pixels> {
    view.read_with(cx, |v, cx| v.point_of(name, cx)).unwrap_or_else(|| panic!("{name} is not drawn"))
}

fn drag(from: ScreenPoint<Pixels>, to: ScreenPoint<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for step in 1..=6 {
        let t = step as f32 / 6.;
        let at = point(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
    }
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    settle(cx);
}

fn names(device: &Device) -> Vec<&str> {
    device.interfaces.iter().map(|p| p.name.as_str()).collect()
}

#[gpui_kit::test]
fn a_server_is_put_together_from_parts(cx: &mut TestAppContext) {
    let (session, _view, cx) = open_parts(bare(), "srv", cx);
    for part in ["parts-add-psu", "parts-add-psu", "parts-add-idrac"] {
        press(cx, part);
        // The list shows again once nothing is chosen.
        cx.simulate_keystrokes("escape");
        settle(cx);
    }
    let now = device(&session, "srv", cx);
    assert_eq!(names(&now), ["PSU 1", "PSU 2", "iDRAC"]);
    assert_eq!(now.parts.len(), 3);
    assert_eq!(nexmap_rack::gear::feeds_of(&now).len(), 2, "two supplies are on two feeds");
    survives(&document(&session, cx));
    // Each was one step.
    cx.simulate_keystrokes("secondary-z secondary-z");
    settle(cx);
    assert_eq!(names(&device(&session, "srv", cx)), ["PSU 1"]);
}

#[gpui_kit::test]
fn a_part_is_dragged_and_turned_to_the_other_side(cx: &mut TestAppContext) {
    let (session, view, cx) = open_parts(bare(), "srv", cx);
    press(cx, "parts-add-nic-2-sfpp");
    let before = device(&session, "srv", cx).parts[0].x.unwrap();
    let from = spot(&view, "Network card", cx);
    drag(from + point(px(-60.), px(0.)), from + point(px(200.), px(0.)), cx);
    let after = device(&session, "srv", cx).parts[0].clone();
    assert!(after.x.unwrap() > before + 40., "{before} {after:?}");
    // Dropped on the front it is on the front, and its ports with it.
    let to = view.read_with(cx, |v, _| v.window_point(Side::Front, Point { x: 200., y: 20. }));
    let from = spot(&view, "Network card", cx);
    drag(from + point(px(-60.), px(0.)), to, cx);
    let now = device(&session, "srv", cx);
    assert!(now.parts[0].side.is_none() && now.interfaces.iter().all(|p| p.side.is_none()));
    cx.simulate_keystrokes("f");
    settle(cx);
    assert!(device(&session, "srv", cx).parts[0].side.is_some());
    // By the keyboard, a step at a time.
    let x = device(&session, "srv", cx).parts[0].x.unwrap();
    cx.simulate_keystrokes("alt-left");
    settle(cx);
    assert!(device(&session, "srv", cx).parts[0].x.unwrap() < x);
    survives(&document(&session, cx));
}

#[gpui_kit::test]
fn ports_that_were_there_become_parts_and_keep_their_cables(cx: &mut TestAppContext) {
    let mut start = design();
    let cable = nexmap_model::RackCable::new(port("sw", 4), port("srv", 0), "#2563eb");
    start.rack_cables.insert(cable);
    let (session, view, cx) = open_parts(start, "sw", cx);
    assert!(device(&session, "sw", cx).parts.is_empty(), "opening changes nothing");
    let at = spot(&view, "p4", cx);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    let now = device(&session, "sw", cx);
    assert_eq!(now.parts.len(), 2);
    assert_eq!(now.interfaces.len(), 6);
    // A second press takes the port itself. It is asked about before its cable goes.
    let at = spot(&view, "p4", cx);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    cx.simulate_keystrokes("delete");
    settle(cx);
    assert!(cx.debug_bounds("parts-doubt").is_some());
    assert_eq!(document(&session, cx).rack_cables.len(), 1);
    press(cx, "parts-doubt-no");
    assert_eq!(device(&session, "sw", cx).interfaces.len(), 6);
    cx.simulate_keystrokes("delete");
    settle(cx);
    press(cx, "parts-doubt-yes");
    assert!(document(&session, cx).rack_cables.is_empty());
    assert_eq!(device(&session, "sw", cx).interfaces.len(), 5);
}

#[gpui_kit::test]
fn the_fields_of_a_block_say_how_many_and_what_they_are_called(cx: &mut TestAppContext) {
    let (session, view, cx) = open_parts(bare(), "srv", cx);
    press(cx, "parts-group");
    view.update_in(cx, |v, window, cx| {
        v.type_into("How many", "8", window, cx);
        v.type_into("Port names", "Gi1/0/{n}", window, cx);
        v.type_into("From", "5", window, cx);
        v.type_into("Connector", "SFP+", window, cx);
        v.type_into("Speed", "10G", window, cx);
    });
    settle(cx);
    let now = device(&session, "srv", cx);
    assert_eq!((now.interfaces.len(), names(&now)[0], names(&now)[7]), (8, "Gi1/0/5", "Gi1/0/12"));
    assert!(
        now.interfaces.iter().all(|p| p.kind.as_deref() == Some("SFP+") && p.speed.as_deref() == Some("10G"))
    );
    // What makes no sense is said, and changes nothing.
    view.update_in(cx, |v, window, cx| v.type_into("How many", "lots", window, cx));
    settle(cx);
    assert_eq!(device(&session, "srv", cx), now);
    press(cx, "parts-duplicate");
    assert_eq!(names(&device(&session, "srv", cx))[8], "Gi1/0/13");
    // Into its ports with Enter, along them with the arrows.
    cx.update(|window, cx| view.update(cx, |v, cx| v.focus_faces(window, cx)));
    cx.simulate_keystrokes("enter right alt-right");
    settle(cx);
    assert_eq!(names(&device(&session, "srv", cx))[8..11], ["Gi1/0/13", "Gi1/0/15", "Gi1/0/14"]);
    survives(&document(&session, cx));
}

#[gpui_kit::test]
fn a_port_dragged_to_an_empty_spot_stands_alone(cx: &mut TestAppContext) {
    let (session, view, cx) = open_parts(bare(), "srv", cx);
    press(cx, "parts-add-nic-4-rj45");
    let from = spot(&view, "eth4", cx);
    cx.simulate_click(from, Modifiers::default());
    settle(cx);
    drag(from, from + point(px(300.), px(0.)), cx);
    let now = device(&session, "srv", cx);
    assert_eq!(now.parts.len(), 2);
    assert_eq!(now.ports_of(&now.parts[1].id).map(|p| p.name.as_str()).collect::<Vec<_>>(), ["eth4"]);
}

#[gpui_kit::test]
fn a_supply_is_taken_out_and_put_back(cx: &mut TestAppContext) {
    let (session, _view, cx) = open_parts(bare(), "srv", cx);
    press(cx, "parts-add-psu");
    press(cx, "parts-take-out");
    let now = device(&session, "srv", cx);
    assert!(now.parts[0].is_empty() && now.interfaces.is_empty());
    let at = (now.parts[0].x, now.parts[0].y);
    cx.simulate_keystrokes("escape");
    settle(cx);
    press(cx, "parts-add-psu-large");
    let now = device(&session, "srv", cx);
    assert_eq!((now.parts.len(), now.parts[0].is_empty(), (now.parts[0].x, now.parts[0].y)), (1, false, at));
}

#[gpui_kit::test]
fn a_layout_is_used_saved_and_given_to_others(cx: &mut TestAppContext) {
    let mut start = bare();
    unit(&mut start, "srv2", DeviceType::Server, 7, &["RJ45"]);
    start.rack_cables.insert(nexmap_model::RackCable::new(port("sw", 4), port("srv2", 0), "#2563eb"));
    let (session, view, cx) = open_parts(start, "srv", cx);
    view.update(cx, |v, cx| v.use_ready("server-1u-2", cx));
    settle(cx);
    assert_eq!(nexmap_rack::parts::supplies_of(&device(&session, "srv", cx)).len(), 2);
    view.update_in(cx, |v, window, cx| v.save_as("Web server", window, cx));
    settle(cx);
    let saved = document(&session, cx);
    assert_eq!(saved.port_layouts.at(0).unwrap().name, "Web server");
    survives(&saved);
    view.update(cx, |v, cx| v.give_to_others(cx));
    settle(cx);
    press(cx, "parts-to-same");
    press(cx, "parts-give-go");
    let now = document(&session, cx);
    let other = now.devices.get("srv2").unwrap();
    assert_eq!(nexmap_rack::parts::supplies_of(other).len(), 2);
    assert_eq!(now.rack_cables.len(), 1, "nothing is unplugged");
    assert!(other.interface("srv2-0").is_some());
    cx.simulate_keystrokes("secondary-z");
    settle(cx);
    assert!(document(&session, cx).devices.get("srv2").unwrap().parts.is_empty());
}

#[gpui_kit::test]
fn the_list_of_cables_says_their_kind_and_shows_one_kind(cx: &mut TestAppContext) {
    use nexmap_app::rack::Schedule;
    let (session, view, cx) = open(design(), cx);
    draw(&view, ("sw", 4), ("srv", 0), cx);
    draw(&view, ("sw", 0), ("srv", 4), cx);
    press(cx, "rack-way-go");
    view.update(cx, |v, cx| v.show_schedule(Some(Schedule::Cables), cx));
    settle(cx);
    let lines = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.schedule_words());
    let all = lines(cx);
    assert_eq!(all.len(), 2);
    assert!(all.iter().any(|l| l.contains("Cat 6")) && all.iter().any(|l| l.contains("DAC")), "{all:?}");
    // One kind, from the menu, with the keyboard.
    press(cx, "rack-list-kind");
    cx.simulate_keystrokes("down down down enter");
    settle(cx);
    let one = lines(cx);
    assert_eq!(one.len(), 1, "{one:?}");
    assert!(one[0].contains("DAC"), "{one:?}");
    view.update(cx, |v, cx| v.show_schedule(Some(Schedule::Materials), cx));
    settle(cx);
    let bought = lines(cx);
    assert!(bought.iter().any(|l| l.starts_with("DAC") && l.contains(", Cable, 1, ")), "{bought:?}");
    // No price is known, so there is no column that asks for one.
    assert!(bought.iter().any(|l| l.ends_with(", 1, –, –")), "{bought:?}");
    session.update(cx, |s, cx| {
        s.edit("Price", cx, |d| {
            d.devices.update("sw", |d| d.price_usd = Some(90.));
        })
    });
    settle(cx);
    let bought = lines(cx);
    assert!(bought.iter().any(|l| l.ends_with(", 1, –, –, –")), "{bought:?}");
    assert!(bought.iter().any(|l| l.ends_with("$90")), "{bought:?}");
}

#[gpui_kit::test]
fn settling_the_comparison_asks_what_goes_in_between(cx: &mut TestAppContext) {
    use nexmap_app::rack::Schedule;
    let mut document = design();
    let layer = document.layers.at(0).unwrap().id.clone();
    for i in 0..2 {
        document.links.insert(nexmap_model::Link {
            id: format!("l{i}").as_str().into(),
            source_iface_id: Some(format!("sw-{i}").as_str().into()),
            target_iface_id: Some(format!("srv-{i}").as_str().into()),
            ..nexmap_model::Link::new("sw".into(), "srv".into(), layer.clone())
        });
    }
    let (session, view, cx) = open(document, cx);
    view.update(cx, |v, cx| v.show_schedule(Some(Schedule::Compare), cx));
    settle(cx);
    press(cx, "rack-settle-all");
    assert!(asking(&view, cx));
    press(cx, "rack-way-go");
    let done = self::document(&session, cx);
    let modules = done.devices.get("sw").unwrap().interfaces.iter().filter(|p| p.module.is_some()).count();
    assert_eq!((done.rack_cables.len(), modules), (2, 2));
    cx.simulate_keystrokes("secondary-z");
    settle(cx);
    assert_eq!(self::document(&session, cx).rack_cables.len(), 0, "one step");
}

#[gpui_kit::test]
fn the_settings_decide_the_colour_of_each_kind(cx: &mut TestAppContext) {
    use nexmap_app::settings;
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_reduce_motion(true);
    });
    let (view, cx) = cx.add_window_view(settings::SettingsView::new);
    // Found by typing, which leaves only this line.
    cx.update(|window, cx| view.focus_handle(cx).focus(window, cx));
    cx.simulate_input("colour new cables");
    settle(cx);
    press(cx, "cable-kind-copper");
    press(cx, "cable-colour-#dc2626");
    let copper = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| settings::with(cx, |s| s.cable_colours()["copper"].clone()))
    };
    assert_eq!(copper(cx), "#dc2626");
    // The usual one is no choice of its own to keep.
    press(cx, "cable-colour-#2563eb");
    assert_eq!(copper(cx), "#2563eb");
    assert!(cx.update(|_, cx| settings::with(cx, |s| s.cable_kinds.is_empty())));
}

/// A stack of two switches, a server and a UPS, built from ready-made layouts and cabled in
/// a rack, before any of it is on the diagram.
fn site_with_a_stack() -> Document {
    use nexmap_rack::{joining::join, layouts::READY, parts::give};
    let mut document = Document::new("Stack");
    document.racks.insert(Rack { id: "r1".into(), ..Rack::new("r1", 20) });
    let gear = [
        ("s1", DeviceType::Switch, 18, 1, "stack-48"),
        ("s2", DeviceType::Switch, 17, 1, "stack-48"),
        ("app", DeviceType::Server, 10, 1, "server-1u-2"),
        ("ups", DeviceType::Ups, 1, 2, "ups"),
    ];
    for (id, kind, ru, span, key) in gear {
        unit(&mut document, id, kind, ru, &[]);
        document.devices.update(id, |d| d.ru_span = Some(span));
        let ready = READY.iter().find(|r| r.key == key).unwrap();
        give(&mut document, &[id.into()], ready.layout());
    }
    let named = |document: &Document, device: &str, name: &str| {
        let own = document.devices.get(device).unwrap();
        let port = own.interfaces.iter().find(|p| p.name == name).unwrap_or_else(|| {
            panic!("{name} is not among {:?}", own.interfaces.iter().map(|p| &p.name).collect::<Vec<_>>())
        });
        PortRef { device_id: device.into(), iface_id: port.id.clone() }
    };
    let outlet = |document: &Document| {
        let ups = document.devices.get("ups").unwrap();
        ups.interfaces.iter().find(|p| p.kind.as_deref() == Some("C13 outlet")).unwrap().name.clone()
    };
    let outlet = outlet(&document);
    for (a, b) in [
        (("s1", "Stack 1"), ("s2", "Stack 2")),
        (("s1", "Stack 2"), ("s2", "Stack 1")),
        (("s1", "Console"), ("s2", "Console")),
        (("s1", "Gi1/0/1"), ("app", "nic1")),
        (("ups", outlet.as_str()), ("app", "PSU 1")),
        (("ups", "Network"), ("s2", "Gi1/0/2")),
    ] {
        let (a, b) = (named(&document, a.0, a.1), named(&document, b.0, b.1));
        join(&mut document, &a, &b, None, "#2563eb", nexmap_engine::LengthUnit::Metres).unwrap();
    }
    document
}

#[test]
fn what_is_made_of_parts_belongs_where_it_did_and_goes_on_the_diagram_as_it_is_cabled() {
    use nexmap_engine::topology::Belongs;
    use nexmap_rack::{onto_diagram, trace::compare_with_diagram};
    let mut document = site_with_a_stack();
    let belongs = |d: &Document, id: &str| Belongs::of(d.devices.get(id).unwrap());
    // A management port alone does not put a UPS on the network. An address on it does.
    assert_eq!((belongs(&document, "ups"), belongs(&document, "s1")), (Belongs::Rack, Belongs::Both));
    document.devices.update("ups", |d| {
        d.interfaces.iter_mut().find(|p| p.name == "Network").unwrap().ip = Some("192.0.2.9/24".into());
    });
    assert_eq!(belongs(&document, "ups"), Belongs::Both);

    let plan = onto_diagram::plan(&document);
    assert_eq!(plan.apply(&mut document), (4, plan.links.len() + plan.between.len()));
    // The stack, the server and the management port. No power cord, and no console cable.
    let ends: Vec<(&str, &str)> =
        document.links.iter().map(|l| (l.source_id.as_str(), l.target_id.as_str())).collect();
    assert_eq!(ends.iter().filter(|e| **e == ("s1", "s2")).count(), 2, "{ends:?}");
    assert_eq!(document.links.len(), 4, "{ends:?}");
    assert!(compare_with_diagram(&document).matches());
    // Without the links, only what is cabled for the network is said to be missing.
    document.links.retain(|_| false);
    let missing = |d: &Document| {
        let issues = nexmap_engine::validate(d);
        let own = issues.iter().filter(|i| i.code == nexmap_engine::Code::CabledNotDrawn);
        own.map(|i| i.objects.len()).sum::<usize>()
    };
    assert_eq!(missing(&document), 4);
    document
        .rack_cables
        .retain(|c| c.a_end.device_id.as_str() == "ups" && c.b_end.device_id.as_str() == "app");
    assert_eq!(missing(&document), 0, "a power cord is no missing link");
}

#[test]
fn tidying_by_site_keeps_a_stack_and_a_converter_with_their_site() {
    use nexmap_plan::sites::{Level, Plan, arrange, split};
    let mut document = site_with_a_stack();
    nexmap_rack::onto_diagram::plan(&document).apply(&mut document);
    let place = |name: &str| nexmap_model::Location {
        id: name.into(),
        ..nexmap_model::Location::new(name, nexmap_model::LocationKind::Site)
    };
    document.locations.extend([place("north"), place("south")]);
    document.racks.update("r1", |r| r.location_id = Some("north".into()));
    // A device elsewhere, joined through a converter that has to stand somewhere.
    unit(&mut document, "far", DeviceType::Switch, 1, &["RJ45"]);
    document.devices.update("far", |d| {
        (d.rack_id, d.ru, d.x, d.y) = (None, None, 900., 100.);
        d.location_id = Some("south".into());
    });
    let uplink = document.devices.get("s1").unwrap().interfaces.iter().find(|p| p.name == "Te1/1/1").unwrap();
    let layer = document.layers.at(0).unwrap().id.clone();
    let link = nexmap_model::Link {
        id: "across".into(),
        source_iface_id: Some("far-0".into()),
        target_iface_id: Some(uplink.id.clone()),
        ..nexmap_model::Link::new("far".into(), "s1".into(), layer)
    };
    document.links.insert(link.clone());
    let nexmap_engine::fit::Answer::Between(between) =
        nexmap_rack::joining::ask_link(&document, &link).unwrap()
    else {
        panic!("nothing in between")
    };
    let way = between.way("converter").unwrap().clone();
    let made = nexmap_app::editor::with_room(&mut document, |d| {
        nexmap_rack::joining::settle_link(d, &"across".into(), Some(&way)).unwrap()
    });
    let converter = made.converter.unwrap();
    let own = document.devices.get(converter.as_str()).unwrap().bounds();
    let mut others = document.devices.iter().filter(|d| d.id != converter && !d.is_parked());
    assert!(others.all(|d| !d.bounds().intersects(&own)), "it covers nothing");

    let sites = split(&document, Level::Site);
    assert_eq!(sites.groups.len(), 2, "{:?}", sites.groups);
    assert_eq!(sites.of(&"s1".into()), sites.of(&"s2".into()));
    let plan = Plan { level: Level::Site, zones: false };
    let tidy = arrange(&document, plan, Device::bounds, || true).unwrap().document;
    let all: Vec<_> = tidy.devices.iter().filter(|d| !d.is_parked()).map(Device::bounds).collect();
    for (i, a) in all.iter().enumerate() {
        assert!(all[i + 1..].iter().all(|b| !a.intersects(b)));
    }
    let y = |id: &str| tidy.devices.get(id).unwrap().y;
    assert_eq!(y("s1"), y("s2"), "the two of a stack stand side by side");
}
