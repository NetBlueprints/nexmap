//! What is under a place in the picture: the first thing that is drawn there, by the shape it
//! is drawn in.

use gpui_kit::App;
use nexmap_engine::fit::cable::Family;
use nexmap_model::{Id, Point as Flat, PortRef, Rect};
use nexmap_rack::solid::{Cord, Frame, Hit as Met, Line, NEAR, RackSolid, V3};

use super::{
    super::palette::Palette,
    super::{
        aim::{BESIDE, Near, beside},
        floor::Hit,
        kinds::Shown,
        view::RackDesigner,
    },
    cables::{EDGED, THIN, code, outlines},
    ink::P2,
    paint::colour_of,
};

/// A cable or a plug at a place in the picture.
struct Drawn {
    /// How far beside it the place is, in pixels, and how thick it is from its middle.
    off: f32,
    half: f32,
    /// What is drawn later is over the rest, and of the same it is the nearest to the eye.
    step: u8,
    far: f32,
    /// Thin ones are drawn one colour and kind after the other, wherever they are.
    thin: Option<(u32, Family)>,
    cord: usize,
    /// The end of the cable whose plug it is.
    plug: Option<usize>,
}

impl Drawn {
    fn is_over(&self, other: &Self) -> bool {
        if self.off > 0. || other.off > 0. {
            return self.off < other.off;
        }
        if self.step != other.step {
            return self.step > other.step;
        }
        match (self.thin, other.thin) {
            (Some(own), Some(its)) if own != its => own > its,
            _ => self.far < other.far,
        }
    }
}

fn is_inside(hull: &[P2], (x, y): P2) -> bool {
    let next = hull.iter().cycle().skip(1);
    let mut sides = hull.iter().zip(next).map(|(a, b)| (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0));
    hull.len() > 2 && (sides.clone().all(|s| s >= 0.) || sides.all(|s| s <= 0.))
}

impl RackDesigner {
    /// What is under a place in the picture.
    pub(in crate::rack) fn hit_room(&self, at: Flat, cx: &App) -> Option<Hit> {
        let room = &self.space.room;
        let (from, along) = self.sight(at);
        let frame = self.frame();
        let shot = room.look_among(from, along, |i| self.sees(i), self.space.panels, Some(&frame));
        let (mut gear, mut port) = (None, None);
        let held = self.held_ports();
        match shot.as_ref().map(|s| &s.hit) {
            Some(Met::Rack(index)) => gear = Some(Hit::Cabinet(*index)),
            Some(Met::Unit(unit)) => gear = Some(Hit::Device(room.units.get(*unit as usize)?.id.clone())),
            Some(Met::Face { face, x, y }) => {
                let face = room.faces.get(*face as usize)?;
                let far = shot.as_ref().map_or(0., |s| s.far);
                let scale = f64::from(frame.scale_at(frame.look(from + along * far).z));
                let (x, y) = (f64::from(*x), f64::from(*y));
                let device = room.units.get(face.unit as usize)?.id.clone();
                // A little slack, so small ports are easy to hit.
                let slack = (2. / scale).clamp(0.8, 3.);
                let middle = |r: Rect| (r.center().x - x).hypot(r.center().y - y);
                port = face
                    .drawing
                    .ports
                    .iter()
                    .filter(|p| p.rect.width * scale > 3.5)
                    .map(|p| (beside(p.rect, x, y), p))
                    .filter(|(off, p)| *off < Self::slack_of(&held, &device, &p.id, slack, scale))
                    .min_by(|a, b| a.0.total_cmp(&b.0).then(middle(a.1.rect).total_cmp(&middle(b.1.rect))))
                    .map(|(off, p)| Near {
                        what: PortRef { device_id: device.clone(), iface_id: p.id.clone() },
                        off: off * scale,
                    });
                gear = Some(Hit::Device(device));
            }
            None => {}
        }
        let wall = shot.map_or(f32::INFINITY, |s| s.wall);
        let cable = if self.cables { self.cable_at(&frame, at, wall, &mut port, cx) } else { None };
        self.on_top(port, cable).or(gear)
    }

    /// The cable that is drawn at a place in the picture, or passes close by, before what is
    /// so far away. On a plug `port` becomes the one that it is in.
    fn cable_at(
        &self,
        frame: &Frame,
        at: Flat,
        wall: f32,
        port: &mut Option<Near<PortRef>>,
        cx: &App,
    ) -> Option<Near<Id>> {
        let room = &self.space.room;
        let place = (at.x as f32, at.y as f32);
        let racks: Vec<&RackSolid> =
            room.racks.iter().enumerate().filter(|(i, _)| self.sees(*i)).map(|(_, r)| r).collect();
        let rack_at = |p: &V3| racks.iter().find(|r| p.x > r.bounds.min.x - 2. && p.x < r.bounds.max.x + 2.);
        // What is over the racks shows only with all of them.
        let whole = self.only().is_none() && self.focused().is_none();
        let shows = |p: &V3| whole || p.y < room.roof && rack_at(p).is_some();
        let busy = self.trace.is_some() || self.cable.is_some() || self.placing.is_some();
        let palette = Palette::of(cx);
        let mut best: Option<Drawn> = None;
        // A plug is part of its port, so it is meant also where a cable hangs across it.
        let mut plugged: Option<Drawn> = None;
        let (eye, along) = self.sight(at);
        for (cord, own) in room.cords.iter().enumerate() {
            // Most are nowhere near. One that is counts from a few pixels beside it on.
            let middle = own.around.middle();
            let far = (middle - eye).length() + (own.around.max - middle).length();
            let beside = (BESIDE as f32 + 1.) / frame.scale_at(far);
            if own.around.grown(beside).meets(eye, along).is_none() {
                continue;
            }
            let run = self.trace.as_ref().is_some_and(|(t, ..)| t.cables.contains(&own.id));
            let lit = run || self.is_chosen(&own.id);
            let shown = self.kinds.of(own.family);
            if shown == Shown::Hidden && !lit {
                continue;
            }
            let step = if lit { 3 } else { 1 + u8::from(!busy && shown == Shown::Full) };
            let colour = || code(colour_of(own, &self.mark(&own.id), &self.kinds, &palette));
            let thin = |half: f32| (half <= EDGED).then(|| (colour(), own.family));
            let drawn = passes(own, frame, place, shows)
                .filter(|(.., far)| *far < wall + own.radius)
                .map(|(off, half, far)| Drawn { off, half, step, far, thin: thin(half), cord, plug: None })
                .collect::<Vec<_>>();
            for (end, line) in own.plugs.iter().enumerate().filter(|_| shown != Shown::Hidden) {
                let Some(rack) = line.points.first().and_then(rack_at) else { continue };
                if let Some((step, far)) = plug_at(line, rack, frame, place, wall) {
                    let one = Drawn { off: 0., half: 0., step, far, thin: None, cord, plug: Some(end) };
                    if plugged.as_ref().is_none_or(|b| one.is_over(b)) {
                        plugged = Some(one);
                    }
                }
            }
            for one in drawn {
                if best.as_ref().is_none_or(|b| one.is_over(b)) {
                    best = Some(one);
                }
            }
        }
        let Drawn { off, half, cord, plug, .. } = plugged.or(best)?;
        let cable = room.cords.get(cord)?.id.clone();
        let Some(end) = plug else { return Near::cable(cable, off.into(), half.into()) };
        if port.is_none() || !self.is_cabling() {
            let known = self.document().rack_cables.get(cable.as_str())?;
            let what = if end == 0 { &known.a_end } else { &known.b_end };
            *port = Some(Near { what: what.clone(), off: 0. });
        }
        None
    }
}

/// Where a cable passes a place in the picture: how far beside it, how thick it is there from
/// its middle, and how far from the eye.
fn passes(
    cord: &Cord,
    frame: &Frame,
    place: P2,
    shows: impl Fn(&V3) -> bool,
) -> impl Iterator<Item = (f32, f32, f32)> {
    let mut last: Option<V3> = None;
    cord.points.iter().filter_map(move |point| {
        let now = Some(frame.look(*point)).filter(|p| p.z >= NEAR && shows(point));
        let (a, b) = (std::mem::replace(&mut last, now)?, now?);
        let (from, to) = (frame.place(a), frame.place(b));
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let (x, y) = (place.0 - from.0, place.1 - from.1);
        let t = ((x * dx + y * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0., 1.);
        // Half the way in the picture is more than half of it on the cable, where it goes away.
        let there = a.lerp(b, t * a.z / (t * a.z + (1. - t) * b.z));
        let half = (cord.radius * frame.scale_at(there.z)).max(0.55);
        let off = (x - dx * t).hypot(y - dy * t) - half;
        (off <= BESIDE as f32).then(|| (off.max(0.), half, there.length()))
    })
}

/// When a plug is drawn at a place in the picture, and how far its socket is from the eye.
fn plug_at(line: &Line, rack: &RackSolid, frame: &Frame, place: P2, wall: f32) -> Option<(u8, f32)> {
    let (Some(plug), [from, to]) = (&line.plug, &line.points[..]) else { return None };
    let [near, far] = [from, to].map(|p| frame.look(*p));
    let scale = frame.scale_at(near.z.min(far.z));
    let (x, y) = frame.place(near);
    let reach = (plug.long + 2. * plug.wide) * scale;
    if near.z.min(far.z) < NEAR
        // Smaller than that it is drawn as part of its cable.
        || plug.reach * frame.scale_at(near.z) < THIN
        || (x - place.0).hypot(y - place.1) > reach
        || near.length().min(far.length()) > wall + plug.wide
    {
        return None;
    }
    let mut line = line.clone();
    line.points.iter_mut().for_each(|p| *p = rack.upright(*p));
    let own = rack.turn.map_or(*frame, |t| t.frame(frame));
    let inside = outlines(&own, &line, plug).iter().any(|h| is_inside(h, place));
    // Those that point this way are drawn before the cables, and the others after them.
    inside.then(|| (if far.length() > near.length() { 4 } else { 0 }, near.length()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::collections::HashSet;

    use gpui_kit::{TestAppContext, VisualTestContext, point, px};
    use nexmap_model::{Id, Point, PortRef};
    use nexmap_rack::solid::{Camera, Cord, Frame, Hit as Met, NEAR, Outlook, V3};

    use super::EDGED;
    use crate::rack::{
        aim::{
            LEAST,
            tests::{Seen, View, all_mean_the_same, check, ends, full, open, open_with, settle, used},
        },
        floor::Hit,
    };

    /// The points of the picture: along the middle of each cable where no other thing is
    /// nearer to the eye, and all over the ports. Where a cable hangs across a port, it is the port.
    fn in_room(view: &View, cx: &mut VisualTestContext) -> Vec<Seen> {
        view.read_with(cx, |view, _| {
            let (design, room) = (view.document(), &view.space.room);
            let frame = view.frame();
            let origin = view.camera.borrow().bounds.origin;
            let place = |p: (f32, f32)| origin + point(px(p.0), px(p.1));
            let inside =
                |p: (f32, f32)| p.0 > 20. && p.0 < frame.width - 20. && p.1 > 20. && p.1 < frame.height - 20.;
            let wall = |p: (f32, f32)| {
                let shot = room.look_along(
                    frame.eye,
                    frame.ray(p.0, p.1).unit(),
                    None,
                    view.space.panels,
                    Some(&frame),
                );
                shot.map_or(f32::INFINITY, |s| s.wall)
            };
            let port_at = |p: (f32, f32)| {
                let along = frame.ray(p.0, p.1).unit();
                let shot = room.look_along(frame.eye, along, None, view.space.panels, Some(&frame))?;
                let Met::Face { face, x, y } = shot.hit else { return None };
                let face = &room.faces[face as usize];
                let at = Point { x: x.into(), y: y.into() };
                let scale = f64::from(frame.scale_at(frame.look(frame.eye + along * shot.far).z));
                let port =
                    face.drawing.ports.iter().find(|p| p.rect.width * scale > 3.5 && p.rect.contains(at))?;
                let device_id = room.units[face.unit as usize].id.clone();
                Some(PortRef { device_id, iface_id: port.id.clone() })
            };
            let mut all = Vec::new();
            for cord in &room.cords {
                for pair in cord.points.windows(2) {
                    let steps = ((pair[1] - pair[0]).length() / 15.).ceil() as usize;
                    for step in 0..steps {
                        let point = pair[0].lerp(pair[1], step as f32 / steps as f32);
                        let Some(p) = frame.project(point).filter(|p| inside(*p)) else { continue };
                        let far = (point - frame.eye).length();
                        let covered = room.cords.iter().filter(|o| o.id != cord.id).any(|other| {
                            let least = LEAST as f32;
                            // Thin ones are drawn in the order of their colours, near or far.
                            let thin = |there: f32| other.radius * frame.scale_at(there) <= EDGED;
                            passes(&other.points, other.radius, &frame, p, least)
                                .any(|there| there < far + 6. || thin(there))
                                || is_on_plug(other, &frame, p)
                        });
                        if !covered && wall(p) > far + 3. {
                            let own = ends(design, &cord.id);
                            let what = port_at(p).map_or(Hit::Cable(cord.id.clone()), Hit::Port);
                            all.push(Seen { at: place(p), what, own });
                        }
                    }
                }
            }
            let used: HashSet<_> =
                design.rack_cables.iter().flat_map(|c| [c.a_end.clone(), c.b_end.clone()]).collect();
            let all_ports = design.devices.iter().flat_map(|d| {
                d.interfaces.iter().map(|p| PortRef { device_id: d.id.clone(), iface_id: p.id.clone() })
            });
            for port in all_ports.filter(|port| !used.contains(port)) {
                let Some(spot) = room.port(design, &port) else { continue };
                let scale = frame.scale_at(frame.look(spot.at).z);
                for (x, y) in [(0., 0.), (-0.4, -0.4), (0.4, -0.4), (-0.4, 0.4), (0.4, 0.4)] {
                    let mut at = spot.at;
                    (at.x, at.y) = (at.x + x * spot.seat.width, at.y + y * spot.seat.height);
                    let Some(p) = frame.project(at).filter(|p| inside(*p)) else { continue };
                    let clear = room.cords.iter().all(|cord| !is_on_plug(cord, &frame, p));
                    let far = (at - frame.eye).length();
                    if clear && spot.seat.width * scale > 6. && (wall(p) - far).abs() < 2. {
                        all.push(Seen { at: place(p), what: Hit::Port(port.clone()), own: Vec::new() });
                    }
                }
            }
            all
        })
    }

    /// How far from the eye a line is wherever its edge is no farther from a place in the
    /// picture than so many pixels.
    fn passes(
        points: &[V3],
        radius: f32,
        frame: &Frame,
        (x, y): (f32, f32),
        least: f32,
    ) -> impl Iterator<Item = f32> {
        points.windows(2).flat_map(move |pair| {
            let steps = ((pair[1] - pair[0]).length() / 4.).ceil().max(1.) as usize;
            (0..=steps).filter_map(move |step| {
                let at = frame.look(pair[0].lerp(pair[1], step as f32 / steps as f32));
                let (px, py) = frame.place(at);
                let off = (px - x).hypot(py - y) - radius * frame.scale_at(at.z);
                (at.z > NEAR && off < least).then(|| at.length())
            })
        })
    }

    /// Whether a place is on a plug or close to one.
    fn is_on_plug(cord: &Cord, frame: &Frame, p: (f32, f32)) -> bool {
        cord.plugs.iter().any(|line| {
            let wide = line.plug.as_ref().unwrap().wide * 1.5;
            passes(&line.points, wide, frame, p, 1.).next().is_some()
        })
    }

    /// In the round too, from straight ahead and from a side: the socket of a port in use, and its
    /// plug, belong to the cable that is in it.
    #[gpui_kit::test]
    fn a_port_in_use_wins_over_the_cables_in_the_room(cx: &mut TestAppContext) {
        let (view, cx) = open_with(full(), cx);
        cx.update(|window, cx| {
            use gpui_kit::Focusable as _;
            view.focus_handle(cx).focus(window, cx)
        });
        cx.simulate_keystrokes("3");
        settle(cx);
        let ports = used(&view, cx);
        let mut seen = 0;
        for (side, (yaw, pitch)) in [
            (1., Outlook::Front.angles()),
            (1., (0.3, 0.2)),
            (1., (-0.3, -0.1)),
            (-1., Outlook::Rear.angles()),
        ] {
            for distance in [450., 900.] {
                for (i, one) in ports.iter().enumerate().step_by(23) {
                    let Some(at) = view.read_with(cx, |view, _| {
                        let spot = view.space.room.port(view.document(), &one.0)?;
                        (spot.out == side).then_some(spot.at)
                    }) else {
                        continue;
                    };
                    view.update(cx, |view, cx| {
                        let mut eye = view.space.eye.borrow_mut();
                        eye.now = Camera { target: at, yaw, pitch, distance };
                        (eye.to, eye.fits, eye.from) = (eye.now, false, None);
                        drop(eye);
                        cx.notify();
                    });
                    settle(cx);
                    let said = format!("from {yaw} {pitch}, {distance}");
                    let Some(at) = view.read_with(cx, |view, _| view.port_in_room(&one.0)) else { continue };
                    seen += 1;
                    if i % 3 == 0 {
                        all_mean_the_same(&view, one, (at, at + point(px(60.), px(0.))), &said, cx);
                    } else {
                        let hit = view.read_with(cx, |view, cx| view.under_window(at, cx));
                        assert_eq!(hit, Some(Hit::Port(one.0.clone())), "{said}");
                    }
                }
            }
        }
        assert!(seen > 30, "{seen}");
    }

    #[gpui_kit::test]
    fn what_is_drawn_on_top_is_what_is_pressed_in_the_room(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        cx.update(|window, cx| {
            use gpui_kit::Focusable as _;
            view.focus_handle(cx).focus(window, cx)
        });
        cx.simulate_keystrokes("3");
        settle(cx);
        let mut found = HashSet::new();
        for (yaw, pitch) in [Outlook::Front.angles(), (0.5, 0.25), (-0.7, 0.5), Outlook::Rear.angles()] {
            for (distance, device) in
                [(700., "core"), (1100., "panel"), (1100., "far"), (3000., "core"), (7000., "far")]
            {
                view.update(cx, |view, cx| {
                    let target = view.space.room.units.iter().find(|u| u.id == Id::from(device)).unwrap();
                    let target = target.body.middle().with(2, 0.);
                    let mut eye = view.space.eye.borrow_mut();
                    eye.now = Camera { target, yaw, pitch, distance };
                    (eye.to, eye.fits, eye.from) = (eye.now, false, None);
                    drop(eye);
                    cx.notify();
                });
                settle(cx);
                let all = in_room(&view, cx);
                found.extend(check(&view, all, &format!("from {yaw} {pitch}, {distance}"), cx));
            }
        }
        let cables = found.iter().filter(|f| f.starts_with("Cable")).count();
        assert!(cables == 13 && found.len() > 100, "{cables} of {}", found.len());
    }
}
