//! What the pointer is on where cables lie over ports and over each other: the one that is
//! drawn on top. The flat views and the room both ask here.

use nexmap_model::{Id, PortRef, Rect};

use super::{
    floor::Hit,
    view::{Gesture, RackDesigner},
};

/// Half of how thick a cable counts as at least, in pixels. A thinner one could not be hit.
pub const LEAST: f64 = 1.5;
/// How far beside a cable the pointer may be, where nothing else is.
pub const BESIDE: f64 = 2.5;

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

    /// The port or the cable that is meant. The cable is over the port.
    pub fn on_top(&self, port: Option<Near<PortRef>>, cable: Option<Near<Id>>) -> Option<Hit> {
        let Some(cable) = cable else { return port.map(|p| Hit::Port(p.what)) };
        // Where there is no port, a cable in the hand is over the gear behind the others.
        let in_hand = self.cable_from.is_some() || matches!(self.gesture, Gesture::Cable { .. });
        let Some(port) = port else { return (!in_hand).then_some(Hit::Cable(cable.what)) };
        // Where a cable goes into a port, that is what is taken hold of.
        let known = self.document().rack_cables.get(cable.what.as_str());
        let own = known.is_some_and(|c| [&c.a_end, &c.b_end].contains(&&port.what));
        let port_first = self.is_cabling() || port.off < cable.off || own && port.off <= cable.off;
        Some(if port_first { Hit::Port(port.what) } else { Hit::Cable(cable.what) })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(super) mod tests {
    use std::collections::HashSet;

    use gpui_kit::{
        AppContext as _, Entity, Modifiers, MouseButton, Pixels, Point as Place, TestAppContext,
        VisualTestContext, point, px, size,
    };
    use nexmap_model::{CableKind, Document, Id, Point, PortRef, Rack, RackCable};
    use nexmap_rack::{cable_look::form, catalogue::gear, faceplate::Detail};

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
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::rack::init(cx);
            cx.set_reduce_motion(true);
        });
        let session = cx.new(|_| Session::new(design()));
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
    /// that is drawn later covers it, and all over the ports.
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
                            all.push(Seen {
                                at: place(at),
                                what: Hit::Cable(path.cable.clone()),
                                own: ends(design, &path.cable),
                            });
                        }
                    }
                }
            }
            if camera.detail == Detail::Full {
                for device in design.devices.iter() {
                    for port in &device.interfaces {
                        let port = PortRef { device_id: device.id.clone(), iface_id: port.id.clone() };
                        let shown = (view.only(), view.focused());
                        let Some(r) = super::super::paint::find_port(&view.floor, view.side, shown, &port)
                        else {
                            continue;
                        };
                        for (x, y) in [(0.5, 0.5), (0.1, 0.1), (0.9, 0.1), (0.1, 0.9), (0.9, 0.9)] {
                            let at = Point { x: r.x + r.width * x, y: r.y + r.height * y };
                            if inside(&place(at)) && !near(at).any(|(_, off)| off < LEAST) {
                                all.push(Seen {
                                    at: place(at),
                                    what: Hit::Port(port.clone()),
                                    own: Vec::new(),
                                });
                            }
                        }
                    }
                }
            }
            all
        })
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
            let ports = (0..24).map(|i| port("core", i)).filter(|p| !view.floor.cabled.contains(p));
            let places = ports.filter_map(|p| Some((view.window_point(view.port_point(&p)?), p)));
            places
                .filter(|(at, _)| matches!(view.under_window(*at, cx), Some(Hit::Cable(_))))
                .collect::<Vec<_>>()
        });
        assert!(!over.is_empty());
        // Nobody drags a cable, so a drag from there is one from the port.
        for (at, port) in &over {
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
