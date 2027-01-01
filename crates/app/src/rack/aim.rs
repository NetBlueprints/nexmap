//! What the pointer is on where cables lie over ports and over each other. In the area of a port it
//! is that port, with the cable that is in it, whatever hangs across. Anywhere else it is what is
//! drawn on top. The flat views and the room both ask here, and so does all that the pointer does.

use nexmap_model::{Id, PortRef, Rect};

use super::{
    floor::Hit,
    view::{Gesture, RackDesigner},
};

/// Half of how thick a cable counts as at least, in pixels. A thinner one could not be hit.
pub const LEAST: f64 = 1.5;
/// How far beside a cable the pointer may be, where nothing else is.
pub const BESIDE: f64 = 2.5;
/// How far beside the port of a chosen cable the pointer may be to take that end, in pixels.
const HELD: f64 = 6.;

/// Something at the pointer, and how far beside it the pointer is in pixels, or 0 on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Near<T> {
    pub what: T,
    pub off: f64,
}

impl Near<Id> {
    /// The cable that is drawn closest by, if it is close enough: so far beside it, and so
    /// thick to each side of its middle.
    pub fn cable(what: Id, off: f64, half: f64) -> Option<Self> {
        (off <= BESIDE).then(|| Self { what, off: (off + half - LEAST.max(half)).max(0.) })
    }
}

/// How far a place is beside a port, in the same measure as both are given in.
pub fn beside(r: Rect, x: f64, y: f64) -> f64 {
    let out = |at: f64, from: f64, long: f64| (from - at).max(at - from - long).max(0.);
    out(x, r.x, r.width).hypot(out(y, r.y, r.height))
}

impl RackDesigner {
    /// Whoever has a cable in the hand looks for a port, whatever is over it.
    pub fn is_cabling(&self) -> bool {
        self.cable_tool || self.cable_from.is_some() || matches!(self.gesture, Gesture::Cable { .. })
    }

    /// The ports that the chosen cables are in.
    pub fn held_ports(&self) -> Vec<PortRef> {
        let cables = self.chosen_cables();
        let known = cables.iter().filter_map(|id| self.document().rack_cables.get(id.as_str()));
        known.flat_map(|c| [c.a_end.clone(), c.b_end.clone()]).collect()
    }

    /// How far beside a port the pointer may be, in the measure of the port: the usual slack, or more
    /// where a chosen cable ends. A port that the pointer is on is still nearer than that.
    pub fn slack_of(held: &[PortRef], device: &Id, port: &Id, usual: f64, scale: f64) -> f64 {
        let is_held = held.iter().any(|p| p.device_id == *device && p.iface_id == *port);
        if is_held { usual.max(HELD / scale) } else { usual }
    }

    /// The cable that is meant: the one under the pointer, or the one in the port that is. Whoever lays
    /// a cable means the port.
    pub fn cable_meant(&self, hit: Option<&Hit>) -> Option<Id> {
        match hit? {
            Hit::Cable(cable) => Some(cable.clone()),
            Hit::Port(port) if !self.is_cabling() => self.cable_on(port).map(|c| c.id.clone()),
            _ => None,
        }
    }

    /// The port or the cable that is meant.
    pub fn on_top(&self, port: Option<Near<PortRef>>, cable: Option<Near<Id>>) -> Option<Hit> {
        let Some(cable) = cable else { return port.map(|p| Hit::Port(p.what)) };
        // Where there is no port, a cable in the hand is over the gear behind the others.
        let in_hand = self.cable_from.is_some() || matches!(self.gesture, Gesture::Cable { .. });
        let Some(port) = port else { return (!in_hand).then_some(Hit::Cable(cable.what)) };
        // Where a cable goes into a port, that is what is taken hold of, and of a chosen one from
        // a little beside it as well.
        let known = self.document().rack_cables.get(cable.what.as_str());
        let own = known.is_some_and(|c| [&c.a_end, &c.b_end].contains(&&port.what));
        let held = own && self.is_chosen(&cable.what);
        let port_first = self.is_cabling() || port.off == 0. || port.off < cable.off || held;
        Some(if port_first { Hit::Port(port.what) } else { Hit::Cable(cable.what) })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(super) mod tests {
    use std::collections::HashSet;

    use gpui_kit::{
        AppContext as _, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels,
        Point as Place, TestAppContext, VisualTestContext, point, px, size,
    };
    use nexmap_model::{CableKind, DeviceType, Document, Id, Point, PortRef, Rack, RackCable, Rect};
    use nexmap_rack::{Side, cable_look::form, catalogue::gear, faceplate::Detail};

    use super::{
        super::view::{Gesture, RackDesigner},
        LEAST,
    };
    use crate::{
        editor::Session,
        rack::floor::{Hit, bent, distance},
    };

    pub(in crate::rack) type View = Entity<RackDesigner>;

    fn port(device: &str, index: usize) -> PortRef {
        PortRef { device_id: device.into(), iface_id: format!("{device}-{index}").as_str().into() }
    }

    /// Two racks with thick and thin cables across each other and across free ports.
    fn design() -> Document {
        use CableKind::*;
        let mut d = Document::new("Test");
        for (i, id) in ["r1", "r2"].into_iter().enumerate() {
            d.racks.insert(Rack { id: id.into(), order: Some(i as f64), ..Rack::new(id, 12) });
        }
        for (id, key, rack, ru) in [
            ("sw", "sw-48", "r1", 11),
            ("panel", "patch-24", "r1", 9),
            ("core", "sw-core", "r1", 6),
            ("fibre", "fibre", "r1", 5),
            ("other", "sw-24", "r1", 3),
            ("far", "sw-core", "r2", 8),
            ("light", "fibre", "r2", 6),
        ] {
            let layer = d.layers.at(0).unwrap().id.clone();
            let mut device = gear(key).unwrap().device(id, layer);
            (device.id, device.rack_id, device.ru) = (id.into(), Some(rack.into()), Some(ru));
            for (i, port) in device.interfaces.iter_mut().enumerate() {
                port.id = format!("{id}-{i}").as_str().into();
            }
            d.devices.insert(device);
        }
        let lines = [
            (Dac, "core", 2, "core", 9),
            (Om4, "core", 0, "fibre", 3),
            (Cat6, "sw", 2, "panel", 4),
            (Cat6, "sw", 30, "other", 5),
            (Os2, "core", 14, "fibre", 20),
            (Cat6, "panel", 11, "other", 14),
            (Dac, "core", 5, "core", 17),
            (Om4, "fibre", 9, "light", 2),
            (Cat6, "sw", 40, "panel", 20),
            (Aoc, "core", 20, "far", 3),
            (Dac, "far", 5, "far", 12),
            (Os2, "far", 15, "light", 8),
            (Cat6, "sw", 45, "other", 20),
        ];
        for (i, (kind, a, from, b, to)) in lines.into_iter().enumerate() {
            let cable = RackCable::new(port(a, from), port(b, to), "#2563eb");
            let id = format!("{i} {kind:?}").as_str().into();
            d.rack_cables.insert(RackCable { id, kind: Some(kind), ..cable });
        }
        d
    }

    pub(in crate::rack) fn open(cx: &mut TestAppContext) -> (View, &mut VisualTestContext) {
        open_with(design(), cx)
    }

    pub(in crate::rack) fn open_with(
        document: Document,
        cx: &mut TestAppContext,
    ) -> (View, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::rack::init(cx);
            cx.set_reduce_motion(true);
        });
        let session = cx.new(|_| Session::new(document));
        let (view, cx) = cx.add_window_view(|window, cx| RackDesigner::new(session, window, cx));
        cx.simulate_resize(size(px(1440.), px(900.)));
        settle(cx);
        (view, cx)
    }

    pub(in crate::rack) fn settle(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }

    /// Asks for what is at a place in the window, with nothing chosen.
    fn is_at(view: &View, at: Place<Pixels>, cx: &mut VisualTestContext) -> Option<Hit> {
        view.read_with(cx, |view, cx| view.under_window(at, cx))
    }

    /// What there is at a place: a cable, or a port, which is also taken where a cable of its
    /// own goes into it.
    pub(in crate::rack) struct Seen {
        pub at: Place<Pixels>,
        pub what: Hit,
        pub own: Vec<Hit>,
    }

    pub(in crate::rack) fn check(
        view: &View,
        all: Vec<Seen>,
        said: &str,
        cx: &mut VisualTestContext,
    ) -> HashSet<String> {
        let mut found = HashSet::new();
        for Seen { at, what, own } in all {
            let hit = is_at(view, at, cx);
            assert!(
                hit.as_ref() == Some(&what) || own.iter().any(|o| hit.as_ref() == Some(o)),
                "{said} at {at:?}: {hit:?} and not {what:?}"
            );
            found.insert(format!("{what:?}"));
        }
        found
    }

    pub(in crate::rack) fn ends(design: &Document, cable: &Id) -> Vec<Hit> {
        let cable = design.rack_cables.get(cable.as_str()).unwrap();
        vec![Hit::Port(cable.a_end.clone()), Hit::Port(cable.b_end.clone())]
    }

    /// The points of the floor from one side: along the middle of each cable where nothing
    /// that is drawn later covers it, and all over the ports. Where a cable hangs across a port,
    /// it is the port.
    fn on_floor(view: &View, cx: &mut VisualTestContext) -> Vec<Seen> {
        view.read_with(cx, |view, _| {
            let design = view.document();
            let camera = view.camera.borrow();
            let (view_, bounds) = (camera.view, camera.bounds);
            let scale = view_.scale;
            let place = |p: Point| {
                let p = view_.to_screen(p);
                bounds.origin + point(px(p.x as f32), px(p.y as f32))
            };
            let inside = |p: &Place<Pixels>| {
                // Clear of the tools over the drawing, and of the names under it.
                p.x > bounds.left() + px(230.)
                    && p.x < bounds.right() - px(60.)
                    && p.y > bounds.top() + px(60.)
                    && p.y < bounds.bottom() - px(110.)
            };
            let work = view.work.as_ref().unwrap();
            let cabinet = view.only().map(|i| view.floor.cabinet(i).unwrap());
            let paths: Vec<_> = work
                .paths
                .iter()
                .filter_map(|p| p.seen_from(view.side))
                .filter(|p| {
                    cabinet.is_none_or(|c| {
                        p.points.iter().any(|q| q.x > c.x && q.x < c.x + c.width && q.y > c.y)
                    })
                })
                .collect();
            let width = |id: &Id| form(work.marks[id].family).width;
            // Which cables are near a point, and how far in pixels their edge is.
            let near = |at: Point| {
                paths.iter().map(move |p| {
                    let bent = bent(&p.points, (14. * scale).clamp(1., 16.) / scale);
                    let off = distance(&p.points, at).min(distance(&bent, at)) * scale;
                    (p.cable.clone(), off - (3. * scale).clamp(1.2, 7.) * width(&p.cable) / 2.)
                })
            };
            let mut all = Vec::new();
            let shown = (view.only(), view.focused());
            let full = camera.detail == Detail::Full;
            let ports: Vec<(PortRef, Rect)> = design
                .devices
                .iter()
                .filter(|_| full)
                .flat_map(|d| {
                    d.interfaces.iter().map(|p| PortRef { device_id: d.id.clone(), iface_id: p.id.clone() })
                })
                .filter_map(|p| {
                    let area = super::super::paint::find_port(&view.floor, view.side, shown, &p)?;
                    Some((p, area))
                })
                .collect();
            for path in &paths {
                for pair in path.points.windows(2) {
                    let long = (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y);
                    let steps = (long * scale / 9.) as usize;
                    // Not in the bends, which cut the corners.
                    for step in 2..steps.max(3) - 2 {
                        let t = step as f64 / steps as f64;
                        let at = Point {
                            x: pair[0].x + (pair[1].x - pair[0].x) * t,
                            y: pair[0].y + (pair[1].y - pair[0].y) * t,
                        };
                        if cabinet.is_some_and(|c| at.x < c.x - 24. || at.x > c.x + c.width + 24.) {
                            continue;
                        }
                        // Thin ones are drawn over thick ones, and of the same nobody asks.
                        let covered = near(at).any(|(id, off)| {
                            id != path.cable && off < LEAST && width(&id) <= width(&path.cable)
                        });
                        if !covered && inside(&place(at)) {
                            let port = ports.iter().find(|(_, area)| area.contains(at));
                            all.push(Seen {
                                at: place(at),
                                what: port.map_or(Hit::Cable(path.cable.clone()), |p| Hit::Port(p.0.clone())),
                                own: ends(design, &path.cable),
                            });
                        }
                    }
                }
            }
            for (port, r) in &ports {
                for (x, y) in [(0.5, 0.5), (0.1, 0.1), (0.9, 0.1), (0.1, 0.9), (0.9, 0.9)] {
                    let at = Point { x: r.x + r.width * x, y: r.y + r.height * y };
                    if inside(&place(at)) {
                        all.push(Seen { at: place(at), what: Hit::Port(port.clone()), own: Vec::new() });
                    }
                }
            }
            all
        })
    }

    /// Switches and panels with a cable in every port, each to some other place along the row, so that
    /// those of the upper row hang over the lower one. Two panels are full at the back as well.
    pub(in crate::rack) fn full() -> Document {
        let mut d = Document::new("Full");
        d.racks.insert(Rack { id: "r1".into(), ..Rack::new("r1", 14) });
        let layer = d.layers.at(0).unwrap().id.clone();
        for (id, key, ru) in [
            ("dense", "sw-48", 13),
            ("many", "patch-48", 11),
            ("wide", "sw-24", 9),
            ("panel", "patch-24", 7),
            ("other", "patch-48", 4),
        ] {
            let mut device = gear(key).unwrap().device(id, layer.clone());
            (device.id, device.rack_id, device.ru) = (id.into(), Some("r1".into()), Some(ru));
            if device.device_type == DeviceType::PatchPanel {
                nexmap_rack::trace::wire_panel(&mut device);
            }
            d.devices.insert(device);
        }
        let used = |d: &Document, id: &str, back: bool| -> Vec<PortRef> {
            let all = &d.devices.get(id).unwrap().interfaces;
            let half = all.len() / if id == "many" || id == "panel" || id == "other" { 2 } else { 1 };
            let all = if back { &all[half..] } else { &all[..half] };
            all.iter().map(|p| PortRef { device_id: id.into(), iface_id: p.id.clone() }).collect()
        };
        for (a, b, back) in [("dense", "many", false), ("wide", "panel", false), ("many", "other", true)] {
            let (from, to) = (used(&d, a, back), used(&d, b, back));
            // What is over in a switch are its uplinks.
            for (i, port) in from.iter().take(to.len()).enumerate() {
                let cable = RackCable::new(port.clone(), to[(i * 7 + 3) % to.len()].clone(), "#2563eb");
                let id = format!("{a} {i}").as_str().into();
                d.rack_cables.insert(RackCable { id, kind: Some(CableKind::Cat6), ..cable });
            }
        }
        d
    }

    /// The cable of each port in use.
    pub(in crate::rack) fn used(view: &View, cx: &mut VisualTestContext) -> Vec<(PortRef, Id)> {
        view.read_with(cx, |view, _| {
            let all = view.document().rack_cables.iter();
            all.flat_map(|c| [(c.a_end.clone(), c.id.clone()), (c.b_end.clone(), c.id.clone())]).collect()
        })
    }

    /// Everything that the pointer does at a port in use is about that port and the cable in it: what it
    /// says and lights up, a click, two of them, one more with Shift, the menu, and a drag.
    pub(in crate::rack) fn all_mean_the_same(
        view: &View,
        (port, cable): &(PortRef, Id),
        (at, to): (Place<Pixels>, Place<Pixels>),
        said: &str,
        cx: &mut VisualTestContext,
    ) {
        let said = format!("{said}: {port:?} at {at:?}");
        let none = Modifiers::default();
        let clear = |cx: &mut VisualTestContext| {
            view.update(cx, |view, cx| {
                view.popup = None;
                view.hover = None;
                view.clear_selection(cx);
            });
            settle(cx);
        };
        let chosen = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| view.chosen_cables());
        clear(cx);
        cx.simulate_mouse_move(at, None, none);
        let over = view.read_with(cx, |view, _| (view.hover.clone(), view.lit_run().contains(cable)));
        assert_eq!(over, (Some(Hit::Port(port.clone())), true), "{said}");
        for clicks in [1, 2] {
            cx.simulate_event(MouseDownEvent { position: at, click_count: clicks, ..Default::default() });
            cx.simulate_event(MouseUpEvent { position: at, click_count: clicks, ..Default::default() });
            settle(cx);
            assert_eq!(chosen(cx), std::slice::from_ref(cable), "{said}, click {clicks}");
        }
        cx.simulate_click(at, Modifiers { shift: true, ..none });
        settle(cx);
        assert_eq!(chosen(cx), [], "{said}, one less with Shift");
        cx.simulate_mouse_down(at, MouseButton::Right, none);
        cx.simulate_mouse_up(at, MouseButton::Right, none);
        settle(cx);
        assert_eq!(chosen(cx), std::slice::from_ref(cable), "{said}, the menu");
        assert!(view.read_with(cx, |view, _| view.popup.is_some()), "{said}");
        // Once as it lies there, and once with the cable chosen.
        for choose in [false, true] {
            clear(cx);
            if choose {
                view.update(cx, |view, cx| view.choose_cable(cable.clone(), cx));
                settle(cx);
            }
            cx.simulate_mouse_down(at, MouseButton::Left, none);
            cx.simulate_mouse_move(at + (to - at) * 0.5, MouseButton::Left, none);
            cx.simulate_mouse_move(to, MouseButton::Left, none);
            let held = view.read_with(cx, |view, _| match &view.gesture {
                Gesture::Cable { moving: Some(m), .. } => Some((m.origin.clone(), m.cable.clone())),
                _ => None,
            });
            assert_eq!(held, Some((port.clone(), cable.clone())), "{said}, drag, chosen {choose}");
            cx.simulate_keystrokes("escape");
            view.update(cx, |view, _| view.gesture = Gesture::None);
            settle(cx);
        }
        clear(cx);
    }

    #[gpui_kit::test]
    fn a_port_in_use_wins_over_the_cables_that_hang_across_it(cx: &mut TestAppContext) {
        let (view, cx) = open_with(full(), cx);
        view.update(cx, |view, cx| view.show_single(true, cx));
        let ports = used(&view, cx);
        for side in [Side::Front, Side::Rear] {
            view.update(cx, |view, cx| view.show_side(side, cx));
            settle(cx);
            let (mut seen, mut crossed) = (0, 0);
            for scale in [0.47, 0.82, 1., 2.] {
                for (i, one) in ports.iter().enumerate() {
                    let Some(at) = view.read_with(cx, |view, _| view.port_point(&one.0)) else { continue };
                    // The port in the middle, as somebody has it who looks at it.
                    view.update(cx, |view, cx| {
                        let mut camera = view.camera.borrow_mut();
                        let size = camera.bounds.size;
                        camera.auto = false;
                        camera.view.scale = scale;
                        camera.view.offset = Point {
                            x: f64::from(size.width) / 2. - at.x * scale,
                            y: f64::from(size.height) / 2. - at.y * scale,
                        };
                        drop(camera);
                        cx.notify();
                    });
                    seen += 1;
                    let chosen = ports[(i + 9) % ports.len()].1.clone();
                    for other in [None, Some(chosen)] {
                        view.update(cx, |view, _| view.cable = other.clone());
                        view.read_with(cx, |view, cx| {
                            let shown = (view.only(), view.focused());
                            let r = super::super::paint::find_port(&view.floor, side, shown, &one.0).unwrap();
                            let work = view.work.as_ref().unwrap();
                            for (x, y) in [(0.5, 0.5), (0.1, 0.1), (0.9, 0.1), (0.1, 0.9), (0.9, 0.9)] {
                                let at = Point { x: r.x + r.width * x, y: r.y + r.height * y };
                                let over =
                                    super::super::paint::cable_at(&view.floor, &view.look(cx), work, at, cx);
                                crossed += usize::from(over.is_some_and(|c| c.off == 0. && c.what != one.1));
                                let hit = view.under_window(view.window_point(at), cx);
                                assert_eq!(
                                    hit,
                                    Some(Hit::Port(one.0.clone())),
                                    "{side:?} {scale}, {other:?}"
                                );
                            }
                        });
                    }
                    view.update(cx, |view, _| view.cable = None);
                    // To the other row and back: each of the two is one of these.
                    let pair = one.0.iface_id.clone();
                    let device = view.read_with(cx, |v, _| v.floor.device(&one.0.device_id).unwrap().clone());
                    let n = device.interfaces.iter().position(|p| p.id == pair).unwrap();
                    if n % 24 > 1 {
                        continue;
                    }
                    settle(cx);
                    let other = PortRef { iface_id: device.interfaces[n ^ 1].id.clone(), ..one.0.clone() };
                    let places = view.read_with(cx, |view, _| {
                        [&one.0, &other].map(|p| view.window_point(view.port_point(p).unwrap()))
                    });
                    all_mean_the_same(&view, one, (places[0], places[1]), &format!("{side:?} {scale}"), cx);
                }
            }
            assert!(seen >= 4 * 96 && crossed > 50, "{side:?}: {seen} ports, {crossed} places under a cable");
        }
    }

    /// Outside the ports it is the cable on top. A drag there moves nothing, and says what does.
    #[gpui_kit::test]
    fn a_drag_on_a_cable_says_where_it_is_moved(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        view.update(cx, |view, cx| view.show_single(true, cx));
        settle(cx);
        let places = on_floor(&view, cx);
        let on_a_cable = |s: &&Seen| matches!(s.what, Hit::Cable(_));
        let all: Vec<_> = places.iter().filter(on_a_cable).step_by(23).take(12).collect();
        assert!(all.len() > 5);
        for Seen { at, what, .. } in all {
            view.update(cx, |view, cx| {
                view.clear_selection(cx);
                view.notice = None;
            });
            cx.simulate_mouse_down(*at, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(*at + point(px(40.), px(9.)), MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(*at + point(px(40.), px(9.)), MouseButton::Left, Modifiers::default());
            settle(cx);
            view.read_with(cx, |view, _| {
                let words = view.notice_words().unwrap_or_default();
                assert!(words.contains("moved by its ends"), "{what:?}: {words}");
                assert!(view.cable.is_some());
            });
        }
    }

    /// The end of a chosen cable can be taken from a little beside its port.
    #[gpui_kit::test]
    fn the_end_of_a_chosen_cable_is_easy_to_take(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        view.update(cx, |view, cx| view.show_single(true, cx));
        settle(cx);
        let own = port("other", 5);
        let (at, cable) = view.read_with(cx, |view, _| {
            let shown = (view.only(), view.focused());
            let r = super::super::paint::find_port(&view.floor, view.side, shown, &own).unwrap();
            let scale = view.camera.borrow().view.scale;
            let below = r.y + r.height + 4. / scale;
            let at = view.window_point(Point { x: r.center().x, y: below });
            (at, view.cable_on(&own).unwrap().id.clone())
        });
        assert_ne!(is_at(&view, at, cx), Some(Hit::Port(own.clone())));
        view.update(cx, |view, cx| view.choose_cable(cable, cx));
        settle(cx);
        assert_eq!(is_at(&view, at, cx), Some(Hit::Port(own)));
    }

    #[gpui_kit::test]
    fn what_is_drawn_on_top_is_what_is_pressed_on_the_flat_drawing(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        let mut found = HashSet::new();
        for single in [false, true] {
            for scale in [0.35, 0.6, 1., 1.7, 3.] {
                for (x, y) in [(0.5, 0.5), (0.3, 0.3), (0.3, 0.7), (0.75, 0.5)] {
                    view.update(cx, |view, cx| {
                        view.single = single;
                        let row = view.floor.row.clone();
                        let mut camera = view.camera.borrow_mut();
                        let size = camera.bounds.size;
                        camera.auto = false;
                        camera.view.scale = scale;
                        camera.view.offset = Point {
                            x: f64::from(size.width) / 2. - row.width * x * scale,
                            y: f64::from(size.height) / 2. - row.height * y * scale,
                        };
                        drop(camera);
                        cx.notify();
                    });
                    settle(cx);
                    let all = on_floor(&view, cx);
                    found.extend(check(&view, all, &format!("single {single}, {scale}"), cx));
                }
            }
        }
        let cables = found.iter().filter(|f| f.starts_with("Cable")).count();
        assert!(cables >= 12 && found.len() > 150, "{cables} of {}", found.len());
    }

    /// Who has a cable in the hand looks for a port, whatever is over it.
    #[gpui_kit::test]
    fn a_cable_in_the_hand_goes_into_the_port_under_another_cable(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        view.update(cx, |view, cx| view.show_single(true, cx));
        settle(cx);
        let over = view.read_with(cx, |view, cx| {
            let work = view.work.as_ref().unwrap();
            let ports = (0..24).map(|i| port("core", i)).filter(|p| !view.floor.cabled.contains(p));
            let places = ports.filter_map(|p| Some((view.port_point(&p)?, p)));
            places
                .filter(|(at, _)| {
                    let over = super::super::paint::cable_at(&view.floor, &view.look(cx), work, *at, cx);
                    over.is_some_and(|c| c.off == 0.)
                })
                .map(|(at, p)| (view.window_point(at), p))
                .collect::<Vec<_>>()
        });
        assert!(!over.is_empty());
        // It is the port with an empty hand as well, and a drag from there begins in it.
        for (at, port) in &over {
            assert_eq!(is_at(&view, *at, cx), Some(Hit::Port(port.clone())));
            cx.simulate_mouse_down(*at, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(*at + point(px(30.), px(0.)), MouseButton::Left, Modifiers::default());
            let held = view.read_with(cx, |view, _| match &view.gesture {
                Gesture::Cable { from, .. } => Some(from.clone()),
                _ => None,
            });
            assert_eq!(held.as_ref(), Some(port));
            view.update(cx, |view, _| view.gesture = Gesture::None);
        }
        view.update(cx, |view, _| view.cable_from = Some(port("sw", 7)));
        for (at, port) in over {
            assert_eq!(is_at(&view, at, cx), Some(Hit::Port(port)));
        }
        // Beside the ports it is over the gear, which then says why it takes none.
        let mut gear = 0;
        for Seen { at, .. } in on_floor(&view, cx) {
            let hit = is_at(&view, at, cx);
            assert!(!matches!(hit, Some(Hit::Cable(_))), "{hit:?}");
            gear += usize::from(matches!(hit, Some(Hit::Device(_))));
        }
        assert!(gear > 0);
    }
}
