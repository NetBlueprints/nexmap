//! A button over a drawing is for that button alone. Under everything that floats over the Rooms,
//! the Plan, the Sheet, the diagram and the racks something of the drawing is put, and nothing of
//! it may hear of the pointer.

#![allow(clippy::unwrap_used)]

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui_kit::{
    AppContext as _, Bounds, Entity, Focusable as _, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent,
    Pixels, Point, TestAppContext, VisualTestContext, component::Root, point, px, size,
    test::TestWindowExt as _,
};
use nexmap_app::{
    beneath::Beneath,
    editor::{self, Canvas, Session, Workbench},
    ground::Floors,
    home,
    rack::{self, Lens, RackDesigner},
    running::{Face, RunningView},
    shell,
};
use nexmap_model::{Device, DeviceType, Document, Interface, PortRef, Rack};
use nexmap_plan::colour::ColourBy;
use nexmap_running::examples;

fn init(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::theme::init(gpui_kit::component::ThemeMode::Dark, cx);
        cx.set_reduce_motion(true);
        editor::init(cx);
        home::init(cx);
        rack::init(cx);
        shell::init(cx);
    });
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

fn push(cx: &mut VisualTestContext, id: &'static str) {
    cx.update(|window, cx| window.click(id, cx));
    settle(cx);
}

fn over(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    settle(cx);
}

fn turn(cx: &mut VisualTestContext, position: Point<Pixels>, held: bool) {
    let delta = gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-60.)));
    let modifiers = Modifiers { control: held, ..Modifiers::default() };
    cx.simulate_event(gpui_kit::ScrollEvent { position, delta, modifiers, ..Default::default() });
    settle(cx);
}

fn double_click(cx: &mut VisualTestContext, position: Point<Pixels>) {
    let button = MouseButton::Left;
    for click_count in 1..=2 {
        cx.simulate_event(MouseDownEvent { position, button, click_count, ..Default::default() });
        cx.simulate_event(MouseUpEvent { position, button, click_count, ..Default::default() });
    }
    settle(cx);
}

/// What may be done to a thing without it doing what it is there for.
#[derive(Clone, Copy, PartialEq)]
enum Take {
    /// Everything, with clicks near its edges.
    All,
    /// Looked over and turned the wheel on, as any press on it is an answer.
    Look,
}

/// A drawing and what floats over it.
struct Over<'a, V: Beneath + 'static> {
    view: &'a Entity<V>,
    /// Where the drawing is in the window.
    stage: Bounds<Pixels>,
    /// How far it was slid from where it was.
    slid: Cell<Option<Point<Pixels>>>,
}

impl<'a, V: Beneath + 'static> Over<'a, V> {
    fn new(view: &'a Entity<V>, stage: Bounds<Pixels>) -> Self {
        Self { view, stage, slid: Cell::new(None) }
    }

    fn has(&self, at: Point<Pixels>, cx: &mut VisualTestContext) -> bool {
        self.view.read_with(cx, |view, cx| view.something_at(at, cx))
    }

    fn frames(&self, cx: &mut VisualTestContext) -> bool {
        self.view.read_with(cx, |view, _| view.is_framing())
    }

    fn stands(&self, cx: &mut VisualTestContext) -> String {
        self.view.read_with(cx, |view, cx| view.stands(cx))
    }

    fn carry(&self, by: Point<Pixels>, cx: &mut VisualTestContext) {
        self.slid.set(Some(self.slid.take().unwrap_or_default() + by));
        self.view.update(cx, |view, cx| view.carry(by, cx));
        settle(cx);
    }

    /// Slides it back to where it was.
    fn back(&self, cx: &mut VisualTestContext) {
        if let Some(slid) = self.slid.take() {
            self.carry(point(px(0.), px(0.)) - slid, cx);
            self.slid.set(None);
        }
    }

    fn places(&self, step: f32) -> Vec<Point<Pixels>> {
        let (w, h) = (f32::from(self.stage.size.width), f32::from(self.stage.size.height));
        let (across, down) = ((w / step) as usize, (h / step) as usize);
        let all = (1..down).flat_map(|y| (1..across).map(move |x| (x as f32 * step, y as f32 * step)));
        all.map(|(x, y)| self.stage.origin + point(px(x), px(y))).collect()
    }

    /// Slides the drawing until something of it is there.
    fn put_beneath(&self, at: Point<Pixels>, cx: &mut VisualTestContext) -> bool {
        if self.has(at, cx) {
            return true;
        }
        // From as near as can be, as in 3D the way there is not straight.
        let mut places = self.places(14.);
        places.sort_by(|a, b| (*a - at).magnitude().total_cmp(&(*b - at).magnitude()));
        for from in places {
            if self.has(from, cx) {
                self.carry(at - from, cx);
                if self.has(at, cx) {
                    return true;
                }
                self.carry(from - at, cx);
            }
        }
        false
    }

    /// Goes to something that is framed, so that there is something to forget.
    fn frame_something(&self, cx: &mut VisualTestContext) {
        for at in self.places(23.) {
            if self.has(at, cx) {
                over(cx, at);
                if self.frames(cx) {
                    return;
                }
            }
        }
        panic!("nothing of the drawing can be framed");
    }

    /// Clicks one thing after another until that shows.
    fn choose_something(&self, name: &'static str, cx: &mut VisualTestContext) {
        for at in self.places(23.) {
            if self.has(at, cx) {
                cx.simulate_click(at, Modifiers::default());
                settle(cx);
                if cx.debug_bounds(name).is_some() {
                    return;
                }
            }
        }
        panic!("{name} never shows");
    }

    /// Goes over the middle and the edges of what floats there.
    fn is_shut(&self, name: &'static str, take: Take, cx: &mut VisualTestContext) {
        for (edge, x, y) in [
            ("left", 0., 0.5),
            ("right", 1., 0.5),
            ("top", 0.5, 0.),
            ("bottom", 0.5, 1.),
            ("middle", 0.5, 0.5),
        ] {
            self.frame_something(cx);
            let b = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not on screen"));
            let inner = b.dilate(px(-2.));
            let at = inner.origin + point(inner.size.width * x, inner.size.height * y);
            assert!(self.stage.contains(&at), "{name} is over the drawing");
            assert!(self.put_beneath(at, cx), "{name}, {edge}: nothing of the drawing gets there");
            self.is_shut_at(name, edge, at, take, cx);
            self.back(cx);
        }
    }

    /// The same for what keeps beside a thing, and goes along when the drawing is slid.
    fn is_shut_as_it_lies(&self, name: &'static str, take: Take, cx: &mut VisualTestContext) {
        let b = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not on screen"));
        let covered: Vec<_> =
            self.places(5.).into_iter().filter(|at| b.dilate(px(-2.)).contains(at)).collect();
        let covered: Vec<_> = covered.into_iter().filter(|at| self.has(*at, cx)).collect();
        assert!(!covered.is_empty(), "{name} lies over nothing");
        for at in covered.iter().step_by((covered.len() / 4).max(1)) {
            self.frame_something(cx);
            self.is_shut_at(name, "as it lies", *at, take, cx);
        }
    }

    fn is_shut_at(&self, name: &str, edge: &str, at: Point<Pixels>, take: Take, cx: &mut VisualTestContext) {
        let before = self.stands(cx);
        let same = |what: &str, cx: &mut VisualTestContext| {
            assert_eq!(self.stands(cx), before, "{name}, {edge}: {what} reached the drawing");
        };
        over(cx, at);
        assert!(!self.frames(cx), "{name}, {edge}: something beneath it is framed");
        same("the pointer", cx);
        turn(cx, at, false);
        turn(cx, at, true);
        same("the wheel", cx);
        if take == Take::Look {
            return;
        }
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
        settle(cx);
        same("a right-click", cx);
        // Away from there with the button held, as if to take something along.
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        let to = self.stage.center();
        for t in [0.1, 0.5, 1.] {
            cx.simulate_mouse_move(at + (to - at) * t, MouseButton::Left, Modifiers::default());
        }
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        settle(cx);
        same("a drag", cx);
        // In the middle there may be a button, which does what it is there for.
        if edge != "middle" {
            cx.simulate_click(at, Modifiers::default());
            settle(cx);
            same("a click", cx);
            double_click(cx, at);
            same("a double-click", cx);
        }
        over(cx, at);
        assert!(!self.frames(cx), "{name}, {edge}: something beneath it is framed after a click");
    }
}

// ---- what runs ----------------------------------------------------------------

fn running(document: Document, cx: &mut TestAppContext) -> (Entity<RunningView>, &mut VisualTestContext) {
    init(cx);
    let session = cx.new(|_| Session::new(document));
    let slot = Rc::new(RefCell::new(None));
    let inside = slot.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| RunningView::new(session, window, cx));
        *inside.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    cx.simulate_resize(size(px(1440.), px(900.)));
    settle(cx);
    let view = slot.borrow().clone().unwrap();
    (view, cx)
}

fn go(view: &Entity<RunningView>, face: Face, cx: &mut VisualTestContext) {
    view.update_in(cx, |view, window, cx| view.go(face, None, window, cx));
    settle(cx);
}

#[gpui_kit::test]
fn nothing_goes_through_what_floats_over_the_rooms(cx: &mut TestAppContext) {
    let (view, cx) = running(examples::office(), cx);
    go(&view, Face::Rooms, cx);
    let rooms = view.read_with(cx, |v, _| v.rooms().cloned()).unwrap();
    let stage = cx.debug_bounds("rooms-stage").unwrap();
    let on = Over::new(&rooms, stage);
    on.is_shut("rooms-corner", Take::All, cx);
    // The buttons themselves, as somebody found them.
    for button in ["running-in", "running-out", "running-fit"] {
        let at = cx.update(|window, _| window.find(button).bounds());
        on.frame_something(cx);
        assert!(on.put_beneath(at.center(), cx));
        over(cx, at.center());
        assert!(!on.frames(cx), "{button}");
        cx.simulate_click(at.center(), Modifiers::default());
        settle(cx);
        assert!(rooms.read_with(cx, |r, _| r.is_calm()), "{button} pulled a plug");
        on.back(cx);
        push(cx, "running-fit");
    }
    // What is said of the thing under the pointer keeps out of its way.
    on.frame_something(cx);
    let hint = cx.debug_bounds("rooms-hint").unwrap();
    assert!(on.put_beneath(hint.center(), cx));
    over(cx, stage.center());
    over(cx, hint.center());
    assert!(on.frames(cx), "what is there is framed, and what is said of it stands elsewhere");
    let now = cx.debug_bounds("rooms-hint").unwrap();
    assert!(!now.contains(&hint.center()));
}

#[gpui_kit::test]
fn nothing_goes_through_what_floats_over_the_plan(cx: &mut TestAppContext) {
    let (view, cx) = running(examples::office(), cx);
    let plan = view.read_with(cx, |v, _| v.plan().clone());
    let stage = cx.debug_bounds("plan-stage").unwrap();
    let on = Over::new(&plan, stage);
    on.is_shut("plan-corner", Take::All, cx);
    on.is_shut("plan-tools", Take::All, cx);
    // With something asked, and with something said.
    let at = on.places(23.).into_iter().find(|at| on.has(*at, cx)).unwrap();
    cx.simulate_click(at, Modifiers::default());
    push(cx, "plan-ask");
    on.is_shut("plan-verdict", Take::All, cx);
    press(cx, "escape");
    // The menu of the right button.
    over(cx, stage.center());
    cx.simulate_mouse_down(stage.center(), MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(stage.center(), MouseButton::Right, Modifiers::default());
    settle(cx);
    on.is_shut("plan-menu", Take::Look, cx);
    press(cx, "escape");
    push(cx, "plan-add");
    on.is_shut_as_it_lies("plan-adding", Take::Look, cx);
}

#[gpui_kit::test]
fn nothing_goes_through_the_ways_to_begin(cx: &mut TestAppContext) {
    let mut document = Document::new("Bare");
    let layer = document.layers.at(0).unwrap().id.clone();
    for i in 0..14 {
        let device = Device::new(DeviceType::Server, f64::from(i) * 200., 0., layer.clone());
        document.devices.insert(device);
    }
    let (view, cx) = running(document, cx);
    let plan = view.read_with(cx, |v, _| v.plan().clone());
    let on = Over::new(&plan, cx.debug_bounds("plan-stage").unwrap());
    on.is_shut("plan-ways", Take::Look, cx);
}

#[gpui_kit::test]
fn nothing_goes_through_what_floats_over_the_sheet(cx: &mut TestAppContext) {
    let (view, cx) = running(examples::office(), cx);
    go(&view, Face::Sheet, cx);
    let sheet = view.read_with(cx, |v, _| v.sheet().cloned()).unwrap();
    for _ in 0..60 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        settle(cx);
        if sheet.read_with(cx, |s, cx| s.is_ready(cx)) {
            break;
        }
    }
    let on = Over::new(&sheet, cx.debug_bounds("sheet-stage").unwrap());
    // Close up, as the page stays in the window.
    for _ in 0..3 {
        push(cx, "sheet-in");
    }
    on.is_shut("sheet-slip", Take::All, cx);
    on.is_shut("sheet-corner", Take::All, cx);
    on.choose_something("sheet-card", cx);
    on.is_shut("sheet-card", Take::All, cx);
    sheet.update(cx, |s, cx| s.ask(cx));
    settle(cx);
    on.is_shut("sheet-verdict", Take::All, cx);
}

// ---- the floors ----------------------------------------------------------------

#[gpui_kit::test]
fn nothing_goes_through_what_floats_over_the_floors(cx: &mut TestAppContext) {
    init(cx);
    let session = cx.new(|_| Session::new(nexmap_ground::samples::office()));
    let slot = Rc::new(RefCell::new(None));
    let inside = slot.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| Floors::alone(session, window, cx));
        *inside.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    cx.simulate_resize(size(px(1440.), px(900.)));
    settle(cx);
    let floors = slot.borrow().clone().unwrap();
    let stage = cx.debug_bounds("floor-stage").unwrap();
    let on = Over::new(&floors, stage);
    on.is_shut("floor-corner", Take::All, cx);
    on.is_shut("floor-tools", Take::All, cx);
    // What is said and offered after something is put down.
    let (thing, at) =
        (nexmap_model::SpotThing::device("spare".into()), nexmap_model::Point { x: 1680., y: 900. });
    floors.update(cx, |f, cx| f.put(&thing, at, cx));
    settle(cx);
    on.is_shut("floor-offer", Take::All, cx);
    over(cx, stage.center());
    cx.simulate_mouse_down(stage.center(), MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(stage.center(), MouseButton::Right, Modifiers::default());
    settle(cx);
    on.is_shut("floor-menu", Take::Look, cx);
}

// ---- the diagram ----------------------------------------------------------------

/// Rows of switches, as close together as in a full design.
fn switches() -> Document {
    let mut document = Document::new("Test");
    let layer = document.layers.at(0).unwrap().id.clone();
    for y in 0..14 {
        for x in 0..14 {
            let device =
                Device::new(DeviceType::Switch, f64::from(x) * 110., f64::from(y) * 90., layer.clone());
            document.devices.insert(Device { id: format!("d{x}-{y}").as_str().into(), ..device });
        }
    }
    document
}

fn diagram(document: Document, cx: &mut TestAppContext) -> (Entity<Workbench>, &mut VisualTestContext) {
    init(cx);
    let session = cx.new(|_| Session::new(document));
    let (bench, cx) = cx.add_window_view(|window, cx| Workbench::new(session, window, cx));
    cx.simulate_resize(size(px(1440.), px(900.)));
    cx.update(|window, cx| bench.focus_handle(cx).focus(window, cx));
    settle(cx);
    (bench, cx)
}

#[gpui_kit::test]
fn nothing_goes_through_what_floats_over_the_diagram(cx: &mut TestAppContext) {
    let (bench, cx) = diagram(switches(), cx);
    let canvas: Entity<Canvas> = bench.read_with(cx, |b, _| b.canvas().clone());
    canvas.update(cx, |canvas, cx| canvas.zoom(2., cx));
    settle(cx);
    let stage = cx.debug_bounds("canvas").unwrap();
    let on = Over::new(&canvas, stage);
    on.is_shut("zoom", Take::All, cx);
    on.is_shut("tools", Take::All, cx);
    on.is_shut("minimap", Take::Look, cx);
    // Beside what is chosen.
    let at = canvas.read_with(cx, |c, _| c.position_of(&"d7-7".into())).unwrap();
    on.carry(stage.center() - at, cx);
    cx.simulate_click(stage.center(), Modifiers::default());
    settle(cx);
    on.is_shut_as_it_lies("selection-bar", Take::Look, cx);
    // The menu of the right button.
    cx.simulate_mouse_down(stage.center(), MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(stage.center(), MouseButton::Right, Modifiers::default());
    settle(cx);
    on.is_shut("canvas-menu", Take::Look, cx);
    press(cx, "escape");
    bench.update(cx, |b, cx| b.colour_by(Some(ColourBy::Vlan), cx));
    settle(cx);
    on.is_shut("legend", Take::Look, cx);
    canvas.update(cx, |canvas, cx| canvas.start_stress_test(cx));
    settle(cx);
    let (bar, map) = (cx.debug_bounds("stress-test").unwrap(), cx.debug_bounds("minimap").unwrap());
    assert!(!bar.intersects(&map), "the map lies over the end of the bar");
    on.is_shut("stress-test", Take::All, cx);
}

// ---- the racks --------------------------------------------------------------------

fn device(document: &mut Document, id: &str, rack: &str, ru: i32) {
    let layer = document.layers.at(0).unwrap().id.clone();
    let made = nexmap_rack::catalogue::gear("sw-24").unwrap().device(id, layer);
    let named =
        |(i, p): (usize, &Interface)| Interface { id: format!("{id}-{i}").as_str().into(), ..p.clone() };
    let interfaces = made.interfaces.iter().enumerate().map(named).collect();
    let (id, rack_id) = (id.into(), Some(rack.into()));
    document.devices.insert(Device { id, interfaces, rack_id, ru: Some(ru), ..made });
}

fn racks(cx: &mut TestAppContext) -> (Entity<RackDesigner>, &mut VisualTestContext) {
    racks_with(cx, |_| ())
}

fn racks_with(
    cx: &mut TestAppContext,
    more: impl FnOnce(&mut Document),
) -> (Entity<RackDesigner>, &mut VisualTestContext) {
    let (view, _, cx) = racks_and_session(cx, more);
    (view, cx)
}

fn racks_and_session(
    cx: &mut TestAppContext,
    more: impl FnOnce(&mut Document),
) -> (Entity<RackDesigner>, Entity<Session>, &mut VisualTestContext) {
    init(cx);
    let mut document = Document::new("Test");
    for (i, id) in ["r1", "r2", "r3"].into_iter().enumerate() {
        document.racks.insert(Rack { id: id.into(), order: Some(i as f64), ..Rack::new(id, 12) });
        for ru in 1..=12 {
            device(&mut document, &format!("{id}-{ru}"), id, ru);
        }
    }
    more(&mut document);
    let session = cx.new(|_| Session::new(document));
    let own = session.clone();
    let (view, cx) = cx.add_window_view(|window, cx| RackDesigner::new(own, window, cx));
    cx.simulate_resize(size(px(1440.), px(900.)));
    cx.update(|window, cx| view.focus_handle(cx).focus(window, cx));
    settle(cx);
    (view, session, cx)
}

/// The bar of the feed test keeps to the drawing between the two panels, with its button in sight.
#[gpui_kit::test]
fn the_feed_test_keeps_between_the_panels(cx: &mut TestAppContext) {
    // One rack with a strip that has too few outlets, and two of which nobody knows.
    let (view, cx) = racks_with(cx, |document| {
        document.devices.update("r1-12", |d| {
            (d.device_type, d.look) = (DeviceType::Ups, Some("strip".into()));
            d.power_feed = Some(nexmap_model::PowerFeed::A);
            d.interfaces.truncate(4);
        });
    });
    view.update(cx, |v, cx| v.fail_feed(Some(nexmap_rack::Feed::A), cx));
    for width in [1280., 1100.] {
        cx.simulate_resize(size(px(width), px(800.)));
        settle(cx);
        let stage = cx.debug_bounds("rack-stage").unwrap();
        for name in ["rack-failure", "rack-recover"] {
            let own = cx.debug_bounds(name).unwrap();
            assert!(own.left() >= stage.left() && own.right() <= stage.right(), "{name} {own:?} {stage:?}");
        }
        let (bar, button) =
            (cx.debug_bounds("rack-failure").unwrap(), cx.debug_bounds("rack-recover").unwrap());
        assert!(button.right() <= bar.right(), "{button:?} {bar:?}");
    }
}

/// What the test of a feed counts and is not in use is said with the answer, flat and in 3D, and in the
/// details of what is chosen. The longer line still leaves the button in sight.
#[gpui_kit::test]
fn the_feed_test_says_what_is_not_in_use(cx: &mut TestAppContext) {
    use nexmap_model::Lifecycle::{Decommissioned, Planned};
    for status in [None, Some(Planned), Some(Decommissioned)] {
        let (view, session, cx) = racks_and_session(cx, |document| {
            for (id, feed) in [("r1-12", nexmap_model::PowerFeed::A), ("r1-11", nexmap_model::PowerFeed::B)] {
                document.devices.update(id, |d| {
                    (d.device_type, d.look) = (DeviceType::Ups, Some("strip".into()));
                    d.power_feed = Some(feed);
                });
            }
            document.devices.update("r1-11", |d| d.status = status.clone());
        });
        session.update(cx, |s, cx| s.select(["r1-1".into()].into(), false, cx));
        view.update(cx, |v, cx| v.fail_feed(Some(nexmap_rack::Feed::A), cx));
        for _ in 0..2 {
            settle(cx);
            let said = view.read_with(cx, |v, _| v.feed_words()).unwrap();
            let want = match status {
                None => None,
                Some(Planned) => Some(". 1 planned device counts here as if it were in use."),
                Some(_) => Some(". 1 device that is out of use counts here as if it were in use."),
            };
            match want {
                Some(want) => assert!(said.ends_with(want), "{said}"),
                None => assert!(!said.contains("in use"), "{said}"),
            }
            assert_eq!(cx.debug_bounds("rack-not-in-use").is_some(), status.is_some());
            let bar = cx.debug_bounds("rack-failure").unwrap();
            assert!(cx.debug_bounds("rack-recover").unwrap().right() <= bar.right());
            view.update(cx, |v, cx| v.show_in_3d(true, cx));
        }
    }
}

fn over_the_racks(view: &Entity<RackDesigner>, cx: &mut VisualTestContext) {
    let on = Over::new(view, cx.debug_bounds("rack-stage").unwrap());
    on.is_shut("rack-zoom", Take::All, cx);
    on.is_shut("rack-tools", Take::All, cx);
    on.is_shut("rack-schedules", Take::Look, cx);
    if view.read_with(cx, |v, _| v.is_in_3d()) {
        on.is_shut("room-tools", Take::Look, cx);
    }
    push(cx, "rack-kinds");
    on.is_shut("rack-kinds", Take::Look, cx);
    view.update(cx, |v, cx| v.colour_by(Lens::Status, cx));
    settle(cx);
    on.is_shut("rack-legend", Take::All, cx);
    view.update(cx, |v, cx| v.colour_by(Lens::Material, cx));
    view.update(cx, |v, cx| v.fail_feed(Some(nexmap_rack::Feed::A), cx));
    settle(cx);
    on.is_shut("rack-failure", Take::All, cx);
    view.update(cx, |v, cx| v.fail_feed(None, cx));
    view.update(cx, |v, cx| v.use_cable_tool(true, cx));
    settle(cx);
    // Of what is said about the hand only the button is shut, as there may be ports beneath.
    on.is_shut("rack-hand-button", Take::Look, cx);
    let says = cx.debug_bounds("rack-hand").unwrap();
    let at = point(says.left() + px(20.), says.center().y);
    assert!(on.put_beneath(at, cx));
    over(cx, at);
    assert!(on.frames(cx), "what is beneath the words can be taken");
    on.back(cx);
    view.update(cx, |v, cx| v.use_cable_tool(false, cx));
    settle(cx);
}

#[gpui_kit::test]
fn nothing_goes_through_what_floats_over_the_racks(cx: &mut TestAppContext) {
    let (view, cx) = racks(cx);
    over_the_racks(&view, cx);
}

#[gpui_kit::test]
fn nothing_goes_through_what_floats_over_the_racks_in_3d(cx: &mut TestAppContext) {
    let (view, cx) = racks(cx);
    press(cx, "3");
    assert!(view.read_with(cx, |v, _| v.is_in_3d()));
    // Close up, as the camera does not go far from the racks.
    for _ in 0..6 {
        push(cx, "rack-zoom-in");
    }
    over_the_racks(&view, cx);
}

/// The run of a cable, said in the corner.
#[gpui_kit::test]
fn nothing_goes_through_the_run_of_a_cable(cx: &mut TestAppContext) {
    let (view, cx) = racks(cx);
    let port =
        |device: &str| PortRef { device_id: device.into(), iface_id: format!("{device}-0").as_str().into() };
    let cable = view.update(cx, |v, cx| v.connect(port("r1-3"), port("r2-3"), cx)).unwrap();
    view.update(cx, |v, cx| v.show_cable(cable, cx));
    settle(cx);
    let on = Over::new(&view, cx.debug_bounds("rack-stage").unwrap());
    on.is_shut("rack-trace", Take::Look, cx);
}
