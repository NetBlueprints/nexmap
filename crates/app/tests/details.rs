//! Notes, places, ports and findings, driven through the whole editor.

#![allow(clippy::unwrap_used)]

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    Entity, Focusable as _, Modifiers, MouseButton, Pixels, Point as ScreenPoint, TestAppContext,
    VisualTestContext, point, prelude::*, px, size,
};
use nexmap_app::editor::{Plane, Session, Tab, Workbench};
use nexmap_model::{
    Align, Block, CanvasObject, Device, DeviceType, Document, Interface, Location, LocationKind, Mark,
    ObjectContent, Point, Rack, Rect, ShapeKind, Span, Vlan,
};

fn bench(
    document: Document,
    cx: &mut TestAppContext,
) -> (Entity<Workbench>, Entity<Session>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::editor::init(cx);
        cx.set_reduce_motion(true);
    });
    let session = cx.new(|_| Session::new(document));
    let own = session.clone();
    let (bench, cx) = cx.add_window_view(|window, cx| Workbench::new(session, window, cx));
    cx.simulate_resize(size(px(1440.), px(900.)));
    cx.update(|window, cx| bench.focus_handle(cx).focus(window, cx));
    settle(cx);
    (bench, own, cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
    }
    cx.run_until_parked();
}

/// As the window does it for Tab.
fn next_field(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.focus_next(cx));
    settle(cx);
}

fn click(cx: &mut VisualTestContext, at: ScreenPoint<Pixels>) {
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

fn press(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn press_button(cx: &mut VisualTestContext, id: &'static str) {
    cx.update(|window, cx| window.click(id, cx));
    settle(cx);
}

/// The middle of something on screen, by the name it goes by in tests.
fn at(cx: &mut VisualTestContext, name: &'static str) -> ScreenPoint<Pixels> {
    settle(cx);
    cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not on screen")).center()
}

fn select(session: &Entity<Session>, id: &str, cx: &mut VisualTestContext) {
    session.update(cx, |s, cx| s.select([id.into()].into(), false, cx));
    settle(cx);
}

fn span(text: &str, marks: &[Mark]) -> Span {
    Span { text: text.into(), marks: marks.to_vec() }
}

fn formatted() -> Vec<Block> {
    vec![
        Block::Heading { spans: vec![span("Core move", &[])], align: Some(Align::Center) },
        Block::Paragraph {
            spans: vec![span("Swap the ", &[]), span("uplinks", &[Mark::Bold]), span(" on Friday", &[])],
            align: None,
        },
        Block::Bullets {
            items: vec![vec![span("Check ", &[]), span("Gi0/1", &[Mark::Code])], vec![span("Go home", &[])]],
            align: None,
        },
        Block::Code { text: "show version\nshow run".into() },
        Block::Paragraph { spans: vec![span("Done", &[])], align: Some(Align::Right) },
    ]
}

fn noted() -> Document {
    let mut document = Document::new("Test");
    let layer = document.layers.at(0).unwrap().id.clone();
    let mut note = CanvasObject::text(0., 0., "", layer.clone());
    (note.id, note.width, note.height) = ("note".into(), 260., 200.);
    if let ObjectContent::Text { blocks, .. } = &mut note.content {
        *blocks = formatted();
    }
    document.objects.insert(note);
    let zone = CanvasObject::shape(
        Rect { x: 300., y: 0., width: 200., height: 120. },
        ShapeKind::Rect,
        layer.clone(),
    );
    document.objects.insert(CanvasObject { id: "zone".into(), ..zone });
    let device = Device::new(DeviceType::Switch, 0., 300., layer);
    document.devices.insert(Device { id: "sw".into(), name: "SW-1".into(), ..device });
    document
}

fn blocks(session: &Entity<Session>, cx: &mut VisualTestContext) -> Vec<Block> {
    session.read_with(cx, |s, _| match &s.document().objects.get("note").unwrap().content {
        ObjectContent::Text { blocks, .. } => blocks.clone(),
        _ => panic!("not a note"),
    })
}

fn open_note(bench: &Entity<Workbench>, cx: &mut VisualTestContext) {
    let canvas = bench.read_with(cx, |b, _| b.canvas().clone());
    cx.update(|window, cx| canvas.update(cx, |c, cx| c.edit_text(&"note".into(), window, cx)));
    settle(cx);
}

/// Somewhere on the drawing with nothing under it.
fn away(bench: &Entity<Workbench>, cx: &mut VisualTestContext) -> ScreenPoint<Pixels> {
    let zone = bench.read_with(cx, |b, cx| b.canvas().read(cx).position_of(&"zone".into()).unwrap());
    point(zone.x, zone.y + px(260.))
}

#[gpui_kit::test]
fn opening_and_closing_a_note_leaves_it_as_it_was(cx: &mut TestAppContext) {
    let (bench, session, cx) = bench(noted(), cx);
    let before = session.read_with(cx, |s, _| s.document().clone());
    for way_out in ["click", "escape", "typed and undone"] {
        open_note(&bench, cx);
        match way_out {
            "escape" => press(cx, "escape"),
            "click" => {
                let away = away(&bench, cx);
                click(cx, away);
            }
            _ => {
                cx.simulate_input("x");
                press(cx, "secondary-z");
                let away = away(&bench, cx);
                click(cx, away);
            }
        }
        session.read_with(cx, |s, _| {
            assert!(*s.document() == before, "{way_out}");
            assert_eq!(s.editor().undo_label(), None, "{way_out}");
        });
    }
    // The same in the inspector.
    select(&session, "note", cx);
    let field = at(cx, "writer-Text");
    click(cx, field);
    let away = away(&bench, cx);
    click(cx, away);
    session.read_with(cx, |s, _| assert!(*s.document() == before && s.editor().undo_label().is_none()));
}

#[gpui_kit::test]
fn escape_keeps_what_was_written_and_one_undo_takes_it_back(cx: &mut TestAppContext) {
    let (bench, session, cx) = bench(noted(), cx);
    let before = blocks(&session, cx);
    open_note(&bench, cx);
    cx.simulate_input(" kept");
    press(cx, "escape");
    assert!(format!("{:?}", blocks(&session, cx)).contains(" kept"));
    press(cx, "secondary-z");
    assert_eq!(blocks(&session, cx), before);
}

#[gpui_kit::test]
fn changing_one_word_of_a_note_changes_only_that_word(cx: &mut TestAppContext) {
    let (bench, session, cx) = bench(noted(), cx);
    let mut wanted = formatted();
    if let Block::Bullets { items, .. } = &mut wanted[2] {
        items[1] = vec![span("Go back", &[])];
    }
    open_note(&bench, cx);
    // From the end: over the last line and the code, to the end of the list.
    press(cx, "up up up end shift-left shift-left shift-left shift-left");
    cx.simulate_input("back");
    let away = away(&bench, cx);
    click(cx, away);
    assert_eq!(blocks(&session, cx), wanted);
    session.update(cx, |s, cx| s.undo(cx));
    assert_eq!(blocks(&session, cx), formatted());

    // In the inspector the drawing follows each letter, and it is one step.
    select(&session, "note", cx);
    let field = at(cx, "writer-Text");
    click(cx, field);
    // Each system has its own keys for the start of the text.
    press(cx, if cfg!(target_os = "macos") { "cmd-up" } else { "ctrl-home" });
    press(cx, "down end up end");
    press(cx, "shift-home");
    cx.simulate_input("Edge");
    cx.simulate_input(" move");
    let mut wanted = formatted();
    wanted[0] = Block::Heading { spans: vec![span("Edge move", &[])], align: Some(Align::Center) };
    assert_eq!(blocks(&session, cx), wanted);
    select(&session, "sw", cx);
    session.update(cx, |s, cx| {
        s.undo(cx);
        assert_eq!(s.editor().undo_label(), None);
    });
    assert_eq!(blocks(&session, cx), formatted());
}

#[gpui_kit::test]
fn formatting_is_given_with_the_buttons_and_the_keys(cx: &mut TestAppContext) {
    let (bench, session, cx) = bench(noted(), cx);
    // The inspector has the same buttons.
    press(cx, "secondary-alt-b");
    open_note(&bench, cx);
    // Clicking a button does not count as leaving the note.
    press(cx, "shift-home secondary-b");
    press_button(cx, "Line up in the middle");
    press_button(cx, "Bullets");
    let away = away(&bench, cx);
    click(cx, away);
    let mut wanted = formatted();
    wanted[4] = Block::Bullets { items: vec![vec![span("Done", &[Mark::Bold])]], align: Some(Align::Center) };
    assert_eq!(blocks(&session, cx), wanted);
}

#[gpui_kit::test]
fn a_type_is_found_by_typing_part_of_its_name(cx: &mut TestAppContext) {
    let (_, session, cx) = bench(noted(), cx);
    select(&session, "sw", cx);
    let kind = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.document().devices.get("sw").unwrap().device_type.clone())
    };
    press_button(cx, "type");
    cx.simulate_input("rou");
    press(cx, "enter");
    assert_eq!(kind(cx), DeviceType::Router);
    // Escape leaves it as it is, and the list begins at what is chosen now.
    press_button(cx, "type");
    press(cx, "escape");
    assert_eq!(kind(cx), DeviceType::Router);
    press_button(cx, "type");
    press(cx, "enter");
    assert_eq!(kind(cx), DeviceType::Router);
    // Another word for it does as well.
    press_button(cx, "type");
    cx.simulate_input("wifi");
    press(cx, "enter");
    assert_eq!(kind(cx), DeviceType::AccessPoint);
}

#[gpui_kit::test]
fn a_description_is_kept_as_plain_safe_html(cx: &mut TestAppContext) {
    let mut document = noted();
    let hostile = "<p>Core <b>switch</b></p><img src=x onerror=alert(1)>";
    document.devices.update("sw", |d| d.description_html = Some(hostile.into()));
    let (bench, session, cx) = bench(document, cx);
    // Tall enough for the whole inspector.
    cx.simulate_resize(size(px(1440.), px(1700.)));
    select(&session, "sw", cx);
    let html = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.document().devices.get("sw").unwrap().description_html.clone())
    };
    let writer = at(cx, "writer-Description");
    click(cx, writer);
    press(cx, "left");
    let away = away(&bench, cx);
    click(cx, away);
    // Looking at it changes nothing, not even what is left out.
    assert_eq!(html(cx).as_deref(), Some(hostile));
    select(&session, "sw", cx);
    let writer = at(cx, "writer-Description");
    click(cx, writer);
    press(cx, "secondary-end");
    cx.simulate_input("es & more");
    assert_eq!(html(cx).as_deref(), Some("<p>Core <b>switches &amp; more</b></p>"));
}

#[gpui_kit::test]
fn notes_and_zones_are_resized_on_the_floor(cx: &mut TestAppContext) {
    let (bench, session, cx) = bench(noted(), cx);
    let canvas = bench.read_with(cx, |b, _| b.canvas().clone());
    canvas.update(cx, |c, cx| c.set_plane(Plane::Iso, cx));
    settle(cx);
    let view = canvas.read_with(cx, |c, _| c.viewport());
    let area = |id: &str, cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| s.document().objects.get(id).unwrap().bounds())
    };
    let on_screen = |p: Point, cx: &mut VisualTestContext| {
        // Where the canvas begins, from something whose place is known both ways.
        let c = area("zone", cx).center();
        let known = canvas.read_with(cx, |canvas, _| canvas.position_of(&"zone".into()).unwrap());
        let (a, b) = (view.to_screen(Plane::Iso.project(p)), view.to_screen(Plane::Iso.project(c)));
        point(known.x + px((a.x - b.x) as f32), known.y + px((a.y - b.y) as f32))
    };
    let drag = |from: ScreenPoint<Pixels>, to: ScreenPoint<Pixels>, cx: &mut VisualTestContext| {
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        settle(cx);
    };
    let up = |at, cx: &mut VisualTestContext| {
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        settle(cx);
    };
    select(&session, "zone", cx);
    let (from, to) = (on_screen(Point { x: 500., y: 120. }, cx), on_screen(Point { x: 560., y: 150. }, cx));
    drag(from, to, cx);
    up(to, cx);
    let zone = area("zone", cx);
    assert!((zone.width - 260.).abs() < 1. && (zone.height - 150.).abs() < 1., "{zone:?}");
    assert!((zone.x - 300.).abs() < 1e-6 && zone.y.abs() < 1e-6);

    // A note faces the window, so it widens the way it is seen.
    select(&session, "note", cx);
    let before = area("note", cx);
    let middle = on_screen(before.center(), cx);
    let side = point(middle.x + px((before.width / 2. * view.scale) as f32), middle.y);
    let out = point(side.x + px(40.), side.y);
    drag(side, out, cx);
    up(out, cx);
    let after = area("note", cx);
    assert!((after.width - before.width - 40. / view.scale).abs() < 1., "{after:?}");
    drag(point(side.x + px(40.), side.y), side, cx);
    press(cx, "escape");
    assert_eq!(area("note", cx), after);
}

fn placed() -> Document {
    let mut document = noted();
    for (id, name, kind, parent) in [
        ("hq", "Head office", LocationKind::Site, None),
        ("b", "Building B", LocationKind::Building, Some("hq")),
        ("york", "York", LocationKind::Site, None),
    ] {
        let place = Location::new(name, kind);
        document.locations.insert(Location { id: id.into(), parent_id: parent.map(Into::into), ..place });
    }
    document.devices.update("sw", |d| d.location_id = Some("b".into()));
    document
}

fn parents(session: &Entity<Session>, cx: &mut VisualTestContext) -> Vec<(String, Option<String>)> {
    session.read_with(cx, |s, _| {
        let all = s.document().locations.iter();
        all.map(|l| (l.name.clone(), l.parent_id.as_ref().map(ToString::to_string))).collect()
    })
}

#[gpui_kit::test]
fn places_are_added_moved_and_deleted_from_the_keyboard(cx: &mut TestAppContext) {
    let (bench, session, cx) = bench(placed(), cx);
    bench.update(cx, |b, cx| b.open_tab(Tab::Places, cx));
    settle(cx);
    let tree = at(cx, "place-york");
    click(cx, tree);
    press(cx, "alt-right");
    assert_eq!(parents(&session, cx)[2], ("York".into(), Some("hq".into())));
    press(cx, "alt-up alt-left alt-left");
    let york =
        |cx: &mut VisualTestContext| parents(&session, cx).into_iter().find(|(n, _)| n == "York").unwrap().1;
    assert_eq!(york(cx), None);
    press(cx, "insert");
    // The new place is ready to be named.
    press(cx, "secondary-a");
    cx.simulate_input("Annexe");
    settle(cx);
    let all = parents(&session, cx);
    assert!(all.contains(&("Annexe".into(), Some("york".into()))), "{all:?}");

    let site = at(cx, "place-b");
    click(cx, site);
    press_button(cx, "ask-delete");
    let still = parents(&session, cx).len();
    assert_eq!(still, 4, "nothing goes before the answer");
    press_button(cx, "delete-yes");
    session.read_with(cx, |s, _| {
        assert!(!s.document().locations.contains("b"));
        assert_eq!(s.document().devices.get("sw").unwrap().location_id, Some("hq".into()));
    });
    session.update(cx, |s, cx| s.undo(cx));
    assert_eq!(parents(&session, cx).len(), 4);
}

#[gpui_kit::test]
fn a_place_is_dragged_into_another_but_not_into_itself(cx: &mut TestAppContext) {
    let (bench, session, cx) = bench(placed(), cx);
    bench.update(cx, |b, cx| b.open_tab(Tab::Places, cx));
    settle(cx);
    let drag = |from: &'static str, to: &'static str, cx: &mut VisualTestContext| {
        let (from, to) = (at(cx, from), at(cx, to));
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        for t in [0.3, 0.6, 1.] {
            let at = point(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
        }
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        settle(cx);
    };
    drag("place-hq", "place-b", cx);
    assert_eq!(parents(&session, cx)[0], ("Head office".into(), None));
    drag("place-b", "place-york", cx);
    assert!(parents(&session, cx).contains(&("Building B".into(), Some("york".into()))));
}

#[gpui_kit::test]
fn written_locations_become_places_in_one_step(cx: &mut TestAppContext) {
    let mut document = noted();
    document.devices.update("sw", |d| d.location = Some("Leeds".into()));
    document.racks.insert(Rack { id: "rk".into(), site: Some("leeds".into()), ..Rack::new("RK1", 42) });
    let (bench, session, cx) = bench(document, cx);
    let before = session.read_with(cx, |s, _| s.document().clone());
    bench.update(cx, |b, cx| b.open_tab(Tab::Places, cx));
    settle(cx);
    press_button(cx, "words");
    session.read_with(cx, |s, _| {
        let d = s.document();
        assert_eq!(d.locations.len(), 1);
        let sw = d.devices.get("sw").unwrap();
        assert_eq!(
            (sw.location.as_deref(), &sw.location_id),
            (Some("Leeds"), &d.racks.get("rk").unwrap().location_id)
        );
    });
    session.update(cx, |s, cx| {
        s.undo(cx);
        assert!(*s.document() == before);
    });
}

#[gpui_kit::test]
fn a_finding_opens_the_field_it_is_about(cx: &mut TestAppContext) {
    let mut document = noted();
    document.devices.update("sw", |d| {
        for i in 0..12 {
            let port = Interface { id: format!("p{i}").into(), ..Interface::new(format!("Gi0/{i}")) };
            d.interfaces.push(port);
        }
        d.interfaces[11].ip = Some("10.0.0.999".into());
    });
    let (bench, session, cx) = bench(document, cx);
    bench.update(cx, |b, cx| b.open_tab(Tab::Checks, cx));
    settle(cx);
    // The worst come first.
    let row = at(cx, "finding-0");
    click(cx, row);
    // The keyboard is in that very field, although the port was not even listed.
    press(cx, "secondary-a");
    cx.simulate_input("10.0.0.9");
    session.read_with(cx, |s, _| {
        let port = &s.document().devices.get("sw").unwrap().interfaces[11];
        assert_eq!(port.ip.as_deref(), Some("10.0.0.9"));
    });
}

/// 500 on the way to 5000 is a number too, but nobody meant it.
#[gpui_kit::test]
fn a_number_that_cannot_be_leaves_the_old_one(cx: &mut TestAppContext) {
    let mut document = noted();
    for name in ["Voice", "Cameras"] {
        document.vlans.insert(Vlan::new(727, name));
    }
    let (bench, session, cx) = bench(document, cx);
    bench.update(cx, |b, cx| b.open_tab(Tab::Checks, cx));
    cx.update(|window, _| window.activate_window());
    settle(cx);
    // That two VLANs have one number is the worst there is here.
    let row = at(cx, "finding-0");
    click(cx, row);
    let numbers = |cx: &mut VisualTestContext| {
        let mut all: Vec<i64> =
            session.read_with(cx, |s, _| s.document().vlans.iter().map(|v| v.vlan_id).collect());
        all.sort_unstable();
        all
    };
    press(cx, "secondary-a");
    cx.simulate_input("5000");
    assert_eq!(numbers(cx), [727, 727]);
    next_field(cx);
    assert_eq!(numbers(cx), [727, 727]);
    cx.update(|window, cx| window.focus_prev(cx));
    settle(cx);
    press(cx, "secondary-a");
    cx.simulate_input("500");
    next_field(cx);
    assert_eq!(numbers(cx), [500, 727]);
}

/// Its links went on with the old number, and nobody was told: "Used by: Nothing yet".
#[gpui_kit::test]
fn what_says_the_old_number_of_a_vlan_is_asked_about(cx: &mut TestAppContext) {
    let mut document = noted();
    document.vlans.insert(Vlan::new(20, "Office"));
    document.devices.update("sw", |d| {
        let port = |i: u32| Interface { vlan: Some(20), ..Interface::new(format!("Gi0/{i}")) };
        d.interfaces = vec![port(1), port(2)];
    });
    let (bench, session, cx) = bench(document, cx);
    // Only the window in front tells its fields that the keyboard has left.
    cx.update(|window, _| window.activate_window());
    bench.update(cx, |b, cx| b.open_tab(Tab::Vlans, cx));
    settle(cx);
    let number = |cx: &mut VisualTestContext, text: &str| {
        let spot = cx.debug_bounds("vlan-number-Office").unwrap();
        cx.simulate_click(point(spot.right() - px(30.), spot.center().y), Modifiers::default());
        press(cx, "secondary-a");
        cx.simulate_input(text);
        next_field(cx);
    };
    let ports = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| {
            let ports = &s.document().devices.get("sw").unwrap().interfaces;
            ports.iter().map(|p| p.vlan.unwrap()).collect::<Vec<_>>()
        })
    };
    let asks = |cx: &mut VisualTestContext| cx.debug_bounds("vlan-left-behind").is_some();
    assert!(!asks(cx));
    number(cx, "30");
    assert!(asks(cx));
    assert_eq!(ports(cx), [20, 20], "nothing goes along by itself");
    let along = at(cx, "vlan-along");
    click(cx, along);
    assert_eq!(ports(cx), [30, 30]);
    assert!(!asks(cx));
    session.update(cx, |s, cx| s.undo(cx));
    settle(cx);
    assert_eq!(ports(cx), [20, 20], "one step");

    assert!(asks(cx), "and it is asked again");
    let leave = at(cx, "vlan-leave");
    click(cx, leave);
    assert!(!asks(cx));
    assert_eq!(ports(cx), [20, 20]);

    // Another VLAN that has the old number may be the one that is meant.
    number(cx, "20");
    session.update(cx, |s, cx| {
        s.edit("Add", cx, |d| drop(d.vlans.insert(Vlan::new(20, "Guests"))));
    });
    settle(cx);
    number(cx, "60");
    assert!(asks(cx) && cx.debug_bounds("vlan-along").is_none());
}

/// An undo takes the question along, so that the next change asks about what it left behind. And where
/// another VLAN has the new number, that is said before the two become one.
#[gpui_kit::test]
fn an_old_question_about_a_vlan_hides_no_new_one(cx: &mut TestAppContext) {
    let mut document = noted();
    document.vlans.insert(Vlan::new(20, "Office"));
    document.vlans.insert(Vlan::new(10, "Staff"));
    document.devices.update("sw", |d| {
        let port = |i: u16| Interface { vlan: Some(10 * i), ..Interface::new(format!("Gi0/{i}")) };
        d.interfaces = vec![port(1), port(2), port(2)];
    });
    let (bench, session, cx) = bench(document, cx);
    cx.update(|window, _| window.activate_window());
    bench.update(cx, |b, cx| b.open_tab(Tab::Vlans, cx));
    settle(cx);
    let number = |cx: &mut VisualTestContext, text: &str| {
        let spot = cx.debug_bounds("vlan-number-Office").unwrap();
        cx.simulate_click(point(spot.right() - px(30.), spot.center().y), Modifiers::default());
        press(cx, "secondary-a");
        cx.simulate_input(text);
        next_field(cx);
    };
    let record = |cx: &mut VisualTestContext| {
        session.read_with(cx, |s, _| {
            let own = s.document().vlans.iter().find(|v| v.name == "Office").unwrap();
            (own.vlan_id, s.renumbered.get(&own.id).copied())
        })
    };
    number(cx, "10");
    assert_eq!(record(cx), (10, Some((20, 10))));
    let words = session.read_with(cx, |s, _| {
        let own = s.document().vlans.iter().find(|v| v.name == "Office").unwrap().id.clone();
        nexmap_plan::vlan_moves::question(s.document(), &own, 20, 10)
    });
    let wanted =
        "2 ports still use 20. Staff has the number 10 already: if they go along, the two become one VLAN.";
    assert_eq!(words, Some((wanted.to_owned(), true)));
    number(cx, "30");
    assert_eq!(record(cx), (30, Some((20, 30))), "the first number is the one that is still used");
    let leave = at(cx, "vlan-leave");
    click(cx, leave);
    for _ in 0..2 {
        session.update(cx, |s, cx| s.undo(cx));
        settle(cx);
        assert!(cx.debug_bounds("vlan-left-behind").is_none());
    }
    number(cx, "120");
    assert_eq!(record(cx), (120, Some((20, 120))));
    assert!(cx.debug_bounds("vlan-along").is_some());
}

/// What is typed would go to one of them, which may be out of sight.
#[gpui_kit::test]
fn f2_with_several_chosen_names_none_of_them(cx: &mut TestAppContext) {
    let mut document = noted();
    let other =
        Device { id: "other".into(), name: "SW-2".into(), ..document.devices.get("sw").unwrap().clone() };
    document.devices.insert(other);
    let (bench, session, cx) = bench(document, cx);
    let names = |cx: &mut VisualTestContext| -> Vec<String> {
        session.read_with(cx, |s, _| s.document().devices.iter().map(|d| d.name.clone()).collect())
    };
    press(cx, "secondary-a f2");
    cx.simulate_input("Edge");
    press(cx, "enter");
    assert_eq!(names(cx), ["SW-1", "SW-2"]);
    let said = bench.read_with(cx, |b, _| b.notice_words()).unwrap_or_default();
    assert!(said.contains("one thing"), "{said}");
}
