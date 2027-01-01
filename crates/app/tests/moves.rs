//! Cable ends that go to another port, with real pointer and key events: a port in use, another VLAN,
//! and what goes along.

#![allow(clippy::unwrap_used)]

use gpui_kit::{
    AppContext as _, Entity, Focusable as _, Modifiers, MouseButton, Pixels, Point as ScreenPoint,
    TestAppContext, VisualTestContext, point, px, size,
};
use nexmap_app::{editor::Session, rack::RackDesigner};
use nexmap_model::{Device, DeviceType, Document, Interface, PortRef, Rack, RackCable, Vlan, load, to_json};
use nexmap_rack::moves;

type View = Entity<RackDesigner>;

fn port(device: &str, n: usize) -> PortRef {
    PortRef { device_id: device.into(), iface_id: format!("{device}-{n}").as_str().into() }
}

/// A switch over a panel. A till is on port 1, a phone on port 2, a camera on port 3, by the notes of
/// the switch. Ports 4 to 6 are free: two in VLAN 10, and one in VLAN 20.
fn shop() -> Document {
    let mut document = Document::new("Shop");
    document.racks.insert(Rack { id: "r1".into(), ..Rack::new("r1", 12) });
    let layer = document.layers.at(0).unwrap().id.clone();
    let mut add = |id: &str, kind: DeviceType, ru: i32, interfaces: Vec<Interface>| {
        document.devices.insert(Device {
            id: id.into(),
            name: id.into(),
            rack_id: Some("r1".into()),
            ru: Some(ru),
            ru_span: Some(1),
            interfaces,
            ..Device::new(kind, -9999., -9999., layer.clone())
        });
    };
    let set = [(10, "Till 1"), (20, "Phone 3"), (30, "Camera yard"), (10, ""), (10, ""), (20, "")];
    let ports = set.into_iter().enumerate().map(|(i, (vlan, note))| Interface {
        id: format!("sw-{}", i + 1).as_str().into(),
        kind: Some("RJ45".into()),
        vlan: Some(vlan),
        notes: Some(note.to_owned()).filter(|n| !n.is_empty()),
        ..Interface::new((i + 1).to_string())
    });
    add("sw", DeviceType::Switch, 9, ports.collect());
    let ports = (1..=6).map(|i| Interface {
        id: format!("pp-{i}").as_str().into(),
        kind: Some("RJ45".into()),
        ..Interface::new(i.to_string())
    });
    add("pp", DeviceType::PatchPanel, 4, ports.collect());
    for (i, id) in ["till", "phone", "camera"].into_iter().enumerate() {
        let cable = RackCable::new(port("pp", i + 1), port("sw", i + 1), "#059669");
        document.rack_cables.insert(RackCable { id: id.into(), label: Some(id.into()), ..cable });
    }
    document.vlans.extend([(10, "Tills"), (20, "Voice"), (30, "Cameras")].map(|(n, w)| Vlan::new(n, w)));
    document
}

fn open(cx: &mut TestAppContext) -> (Entity<Session>, View, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::rack::init(cx);
        cx.set_reduce_motion(true);
    });
    let session = cx.new(|_| Session::new(shop()));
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

fn at_port(view: &View, n: usize, cx: &mut VisualTestContext) -> ScreenPoint<Pixels> {
    view.read_with(cx, |v, _| v.window_point(v.port_point(&port("sw", n)).unwrap()))
}

/// Drags the end of a cable from one port of the switch to another.
fn drag(view: &View, from: usize, to: usize, cx: &mut VisualTestContext) {
    let (a, b) = (at_port(view, from, cx), at_port(view, to, cx));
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

fn keys(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn document(session: &Entity<Session>, cx: &mut VisualTestContext) -> Document {
    let document = session.read_with(cx, |s, _| s.document().clone());
    let again = load(to_json(&document).unwrap().as_bytes()).unwrap();
    assert_eq!((again.repairs, &again.document), (vec![], &document));
    document
}

/// Which port of the switch each cable is in: the till, the phone, the camera.
fn ends(document: &Document) -> [String; 3] {
    ["till", "phone", "camera"].map(|id| {
        let cable = document.rack_cables.get(id).unwrap();
        cable.b_end.iface_id.as_str().trim_start_matches("sw-").to_owned()
    })
}

fn vlan(document: &Document, n: usize) -> (Option<u16>, Option<&str>) {
    let own = &document.devices.get("sw").unwrap().interfaces[n - 1];
    (own.vlan, own.notes.as_deref())
}

fn said(view: &View, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |v, _| v.notice_words().unwrap_or_default().to_string())
}

fn asking(view: &View, cx: &mut VisualTestContext) -> bool {
    view.read_with(cx, |v, _| v.is_asking())
}

#[gpui_kit::test]
fn a_port_in_use_offers_to_swap_the_two(cx: &mut TestAppContext) {
    let (session, view, cx) = open(cx);
    drag(&view, 1, 2, cx);
    assert!(cx.debug_bounds("rack-matter").is_some());
    assert_eq!(ends(&document(&session, cx)), ["1", "2", "3"], "nothing moves before somebody says so");

    // Left as it was, with the button, the key, or a press beside it.
    press(cx, "rack-matter-cancel");
    assert!(!asking(&view, cx));
    drag(&view, 1, 2, cx);
    keys(cx, "escape");
    assert!(!asking(&view, cx));
    drag(&view, 1, 2, cx);
    cx.simulate_click(point(px(700.), px(880.)), Modifiers::default());
    settle(cx);
    assert!(!asking(&view, cx));
    assert_eq!(ends(&document(&session, cx)), ["1", "2", "3"]);

    drag(&view, 1, 2, cx);
    press(cx, "rack-swap");
    let now = document(&session, cx);
    assert_eq!(ends(&now), ["2", "1", "3"]);
    assert_eq!((vlan(&now, 1).1, vlan(&now, 2).1), (Some("Phone 3"), Some("Till 1")));
    // Each is in the VLAN of the other now. One answer is for both.
    assert!(asking(&view, cx));
    press(cx, "rack-take-along");
    let now = document(&session, cx);
    assert_eq!((vlan(&now, 1).0, vlan(&now, 2).0), (Some(20), Some(10)));
    assert!(moves::odds(&now).is_empty());

    // One step back for the VLANs, and one for the swap.
    keys(cx, "secondary-z");
    let now = document(&session, cx);
    assert_eq!((ends(&now), vlan(&now, 1).0), (["2", "1", "3"].map(String::from), Some(10)));
    keys(cx, "secondary-z");
    let now = document(&session, cx);
    assert_eq!(ends(&now), ["1", "2", "3"]);
    assert_eq!(vlan(&now, 1), (Some(10), Some("Till 1")));
}

/// The line on the diagram names the port that the cable is in, after a swap, an undo and a redo.
#[gpui_kit::test]
fn the_link_on_the_diagram_goes_along(cx: &mut TestAppContext) {
    let (session, view, cx) = open(cx);
    session.update(cx, |session, cx| {
        session.edit("Draw", cx, |doc| {
            let layer = doc.layers.at(0).unwrap().id.clone();
            for (i, id) in ["till", "phone", "camera"].into_iter().enumerate() {
                let end = |n: usize| (Some(port("sw", n).iface_id), Some(n.to_string()));
                let own = nexmap_model::Link::new("pp".into(), "sw".into(), layer.clone());
                let (target_iface_id, target_interface) = end(i + 1);
                let source_iface_id = Some(port("pp", i + 1).iface_id);
                doc.links.insert(nexmap_model::Link {
                    id: id.into(),
                    source_iface_id,
                    target_iface_id,
                    target_interface,
                    ..own
                });
            }
        });
    });
    let linked = |document: &Document| {
        ["till", "phone", "camera"]
            .map(|id| document.links.get(id).unwrap().target_interface.clone().unwrap())
    };
    drag(&view, 1, 2, cx);
    press(cx, "rack-swap");
    let now = document(&session, cx);
    assert_eq!(
        (ends(&now), linked(&now)),
        (["2", "1", "3"].map(String::from), ["2", "1", "3"].map(String::from))
    );
    keys(cx, "escape secondary-z");
    let now = document(&session, cx);
    assert_eq!(
        (ends(&now), linked(&now)),
        (["1", "2", "3"].map(String::from), ["1", "2", "3"].map(String::from))
    );
    keys(cx, "secondary-shift-z");
    assert_eq!(linked(&document(&session, cx)), ["2", "1", "3"]);
}

/// A second switch comes in and takes two cables. Their links wait for it, and then go along: the diagram
/// has as many as before, and all of it can be undone and redone.
#[gpui_kit::test]
fn links_go_along_to_a_switch_that_comes_onto_the_diagram(cx: &mut TestAppContext) {
    let (session, _, cx) = open(cx);
    let edit = |cx: &mut VisualTestContext, change: &dyn Fn(&mut Document)| {
        assert!(session.update(cx, |session, cx| session.edit("Change", cx, |doc| change(doc))));
    };
    edit(cx, &|doc| {
        let layer = doc.layers.at(0).unwrap().id.clone();
        let sw = doc.devices.get("sw").unwrap().clone();
        let ports = (1..=6).map(|i| Interface {
            id: format!("two-{i}").as_str().into(),
            kind: Some("RJ45".into()),
            ..Interface::new(i.to_string())
        });
        doc.devices.insert(Device {
            id: "two".into(),
            name: "two".into(),
            ru: Some(7),
            interfaces: ports.collect(),
            ..sw
        });
        doc.devices.update("sw", |d| (d.x, d.y) = (0., 0.));
        doc.rack_cables = Default::default();
        for n in 1..=3 {
            let id = format!("pc-{n}");
            let port = Interface { id: format!("{id}-1").as_str().into(), ..Interface::new("eth0") };
            doc.devices.insert(Device {
                id: id.as_str().into(),
                name: id.clone(),
                interfaces: vec![port],
                ..Device::new(DeviceType::Camera, 200. * n as f64, 300., layer.clone())
            });
            let (a, b) = (self::port("sw", n), self::port(&id, 1));
            doc.rack_cables
                .insert(RackCable { id: id.as_str().into(), ..RackCable::new(a.clone(), b.clone(), "#000") });
            doc.links.insert(nexmap_model::Link {
                source_iface_id: Some(a.iface_id),
                target_iface_id: Some(b.iface_id),
                ..nexmap_model::Link::new(a.device_id, b.device_id, layer.clone())
            });
        }
    });
    let start = document(&session, cx);
    edit(cx, &|doc| {
        let to =
            |n: usize| (format!("pc-{n}").as_str().into(), nexmap_rack::cabling::Plug::A, port("two", n));
        moves::move_all(doc, &[to(1), to(2)], Default::default()).unwrap();
    });
    let moved = document(&session, cx);
    assert_eq!(moved.links, start.links, "they wait");
    let plan = nexmap_rack::onto_diagram::plan(&moved);
    assert_eq!(nexmap_app::rack::to_do(&plan), "Add 1 device and move 2 links");
    let (shared, all) = (session.clone(), moved.links.len());
    let dialog = cx.update(|_, cx| cx.new(|cx| nexmap_app::rack::AddToDiagram::new(shared, cx)));
    cx.run_until_parked();
    dialog.update(cx, |dialog, cx| dialog.add(cx));
    let done = document(&session, cx);
    assert_eq!(done.links.len(), all);
    let on = |id: &str| done.links.iter().filter(|l| l.touches(&id.into())).count();
    assert_eq!((on("sw"), on("two")), (1, 2));
    for (step, want) in [&moved, &start].into_iter().enumerate() {
        session.update(cx, |session, cx| session.undo(cx));
        assert_eq!(document(&session, cx).links, want.links, "{step} back");
    }
    for want in [&moved, &done] {
        session.update(cx, |session, cx| session.redo(cx));
        assert_eq!(document(&session, cx).links, want.links);
    }
}

/// A real switch has two rows of ports, and the cable of an upper port hangs across the lower one. What
/// is dragged from there is the cable in the lower port, and its line on the diagram goes along.
#[gpui_kit::test]
fn a_cable_is_dragged_from_a_port_that_another_hangs_across(cx: &mut TestAppContext) {
    let (session, view, cx) = open(cx);
    session.update(cx, |session, cx| {
        session.edit("Two rows", cx, |doc| {
            let layer = doc.layers.at(0).unwrap().id.clone();
            let mut real = nexmap_rack::catalogue::gear("sw-48").unwrap().device("sw", layer.clone());
            for (i, own) in real.interfaces.iter_mut().enumerate() {
                own.id = port("sw", i + 1).iface_id;
            }
            (real.id, real.rack_id, real.ru) = ("sw".into(), Some("r1".into()), Some(9));
            doc.devices.insert(real);
            for (i, id) in ["till", "phone", "camera"].into_iter().enumerate() {
                doc.links.insert(nexmap_model::Link {
                    id: id.into(),
                    source_iface_id: Some(port("pp", i + 1).iface_id),
                    target_iface_id: Some(port("sw", i + 1).iface_id),
                    ..nexmap_model::Link::new("pp".into(), "sw".into(), layer.clone())
                });
            }
        });
    });
    settle(cx);
    let linked = |document: &Document| {
        ["till", "phone", "camera"].map(|id| {
            let end = document.links.get(id).unwrap().target_iface_id.clone().unwrap();
            end.as_str().trim_start_matches("sw-").to_owned()
        })
    };
    let (upper, lower) = (at_port(&view, 1, cx), at_port(&view, 2, cx));
    assert!(upper.y < lower.y && (upper.x - lower.x).abs() < px(2.), "two rows: {upper:?} {lower:?}");

    drag(&view, 2, 3, cx);
    press(cx, "rack-swap");
    let (was, swapped) = (["1", "2", "3"].map(String::from), ["1", "3", "2"].map(String::from));
    let now = document(&session, cx);
    assert_eq!((ends(&now), linked(&now)), (swapped.clone(), swapped));
    if asking(&view, cx) {
        keys(cx, "escape");
    }
    keys(cx, "secondary-z");
    let now = document(&session, cx);
    assert_eq!((ends(&now), linked(&now)), (was.clone(), was), "one step back for all of it");
}

#[gpui_kit::test]
fn the_other_cable_goes_to_a_free_port_with_those_of_its_vlan_on_top(cx: &mut TestAppContext) {
    let (session, view, cx) = open(cx);
    drag(&view, 1, 2, cx);
    // The first of the list is the free port of VLAN 20, though others are nearer.
    press(cx, "rack-move-other");
    keys(cx, "down enter");
    let now = document(&session, cx);
    assert_eq!(ends(&now), ["2", "6", "3"]);
    assert_eq!(vlan(&now, 6), (Some(20), Some("Phone 3")));
    assert!(asking(&view, cx), "the till is in VLAN 20 now");
    keys(cx, "enter");
    let now = document(&session, cx);
    assert_eq!(vlan(&now, 2), (Some(10), Some("Till 1")));
    assert!(!asking(&view, cx) && moves::odds(&now).is_empty());
}

#[gpui_kit::test]
fn a_port_of_another_vlan_asks_what_is_meant(cx: &mut TestAppContext) {
    let (session, view, cx) = open(cx);
    // Into the same VLAN there is nothing to ask.
    drag(&view, 1, 4, cx);
    assert!(!asking(&view, cx));
    assert!(said(&view, cx).contains("Its note went along: \"Till 1\"."), "{}", said(&view, cx));

    drag(&view, 2, 5, cx);
    assert!(asking(&view, cx));
    // Another port: the end is in the hand again, for the one that is meant.
    press(cx, "rack-another-port");
    assert_eq!(ends(&document(&session, cx)), ["4", "2", "3"]);
    let at = at_port(&view, 6, cx);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    assert_eq!(ends(&document(&session, cx)), ["4", "6", "3"]);
    assert!(!asking(&view, cx), "port 6 is in its VLAN");

    // It is meant to change: nothing is written on the switch, and nobody asks again.
    drag(&view, 3, 5, cx);
    press(cx, "rack-meant");
    let now = document(&session, cx);
    assert_eq!((vlan(&now, 5).0, moves::odds(&now).len()), (Some(10), 0));
    let asked = said(&view, cx);
    assert!(!asking(&view, cx), "{asked}");
}

#[gpui_kit::test]
fn what_nobody_answered_waits_at_the_cable(cx: &mut TestAppContext) {
    let (session, view, cx) = open(cx);
    drag(&view, 2, 5, cx);
    press(cx, "rack-matter-later");
    assert!(!asking(&view, cx));
    let now = document(&session, cx);
    assert_eq!(moves::odds(&now).len(), 1);
    assert_eq!(vlan(&now, 5), (Some(10), Some("Phone 3")));
    // The cable is still chosen, and says it among its details.
    press(cx, "rack-cable-take-along");
    let now = document(&session, cx);
    assert_eq!((vlan(&now, 5).0, moves::odds(&now).len()), (Some(20), 0));
    assert!(cx.debug_bounds("rack-cable-take-along").is_none());
}

#[gpui_kit::test]
fn undo_closes_the_question_with_the_move_it_was_about(cx: &mut TestAppContext) {
    let (session, view, cx) = open(cx);
    drag(&view, 2, 5, cx);
    assert!(asking(&view, cx));
    session.update(cx, |s, cx| s.undo(cx));
    settle(cx);
    assert!(!asking(&view, cx));
    assert_eq!(ends(&document(&session, cx)), ["1", "2", "3"]);
}

#[gpui_kit::test]
fn names_change_with_f2_and_find_knows_the_notes(cx: &mut TestAppContext) {
    let (session, view, cx) = open(cx);
    session.update(cx, |s, cx| s.select(["sw".into()].into(), false, cx));
    keys(cx, "f2");
    cx.simulate_input("SW-FRONT");
    keys(cx, "enter");
    assert_eq!(document(&session, cx).devices.get("sw").unwrap().name, "SW-FRONT");

    // The till is only a note of a port. Its cable is what is found.
    keys(cx, "/");
    cx.simulate_input("till 1");
    settle(cx);
    keys(cx, "enter escape");
    view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
    keys(cx, "f2");
    cx.simulate_input("P-06");
    keys(cx, "enter");
    let now = document(&session, cx);
    assert_eq!(now.rack_cables.get("till").unwrap().label.as_deref(), Some("P-06"));
}

#[gpui_kit::test]
fn a_phone_on_a_switch_that_says_nothing_about_power_is_said_once(cx: &mut TestAppContext) {
    let mut document = shop();
    let layer = document.layers.at(0).unwrap().id.clone();
    for id in ["p1", "p2"] {
        document.devices.insert(Device {
            id: id.into(),
            name: id.into(),
            interfaces: vec![Interface { id: format!("{id}-1").as_str().into(), ..Interface::new("1") }],
            ..Device::new(DeviceType::IpPhone, 0., 0., layer.clone())
        });
    }
    let session = cx.new(|_| Session::new(document));
    let connect = |id: &str, n: usize, cx: &mut TestAppContext| {
        session.update(cx, |s, cx| {
            let cable = RackCable::new(port("sw", n), port(id, 1), "#059669");
            assert!(s.edit("Connect", cx, |d| {
                d.rack_cables.insert(cable);
            }));
            s.aside().unwrap_or_default()
        })
    };
    let said = connect("p1", 4, cx);
    assert!(said.starts_with("Not known: whether p1 gets power from sw"), "{said}");
    assert_eq!(connect("p2", 5, cx), "");
}
