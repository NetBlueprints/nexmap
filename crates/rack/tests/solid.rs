//! Checks the solid racks by looking along many lines of sight.

#![allow(clippy::unwrap_used)]

use std::collections::HashSet;

use nexmap_engine::LengthUnit;
use nexmap_model::{Bay, Document, Face as Facing, Id, Interface, Mount, PortRef, PostType, Rack, RackCable};
use nexmap_rack::{
    Fleet, Side,
    cabling::{Lanes, cable_paths, connect},
    catalogue::{GEAR, gear},
    gear::is_cable_manager,
    layout::{Row, device_rect},
    placement::{Fixing, Slot, place},
    solid::{Art, Box3, Camera, Frame, Hit, Outlook, Room, Stuff, Thing, V3, v3},
    templates::template,
};

/// A repeatable source of numbers.
struct Dice(u64);

impl Dice {
    fn between(&mut self, low: f32, high: f32) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        low + (self.0 >> 40) as f32 / (1u64 << 24) as f32 * (high - low)
    }
}

fn add(document: &mut Document, name: &str, key: &str, rack: &str, ru: i32) {
    let layer = document.layers.at(0).unwrap().id.clone();
    let mut device = gear(key).unwrap().device(name, layer);
    device.id = name.into();
    for (i, port) in device.interfaces.iter_mut().enumerate() {
        port.id = format!("{name}-{i}").as_str().into();
    }
    device.rack_id = Some(rack.into());
    device.ru = Some(ru);
    document.devices.insert(device);
}

fn port(device: &str, index: usize) -> PortRef {
    PortRef { device_id: device.into(), iface_id: format!("{device}-{index}").as_str().into() }
}

fn change(document: &mut Document, id: &str, edit: impl FnOnce(&mut nexmap_model::Device)) {
    document.devices.update(id, edit);
}

/// Three racks of different kinds with everything that is awkward to draw:
/// halves, gear on the rear, strips, managers, and cables between all of them.
fn hall() -> Document {
    let mut d = Document::new("Test");
    for (i, (id, height)) in [("a", 24), ("b", 42), ("c", 12)].into_iter().enumerate() {
        d.racks.insert(Rack { id: id.into(), order: Some(i as f64), ..Rack::new(id, height) });
    }
    d.racks.update("b", |r| (r.post_type, r.floor_mm) = (Some(PostType::WallSwing), Some(650.)));
    d.racks.update("c", |r| r.post_type = Some(PostType::TwoPost));
    for rack in ["a", "b"] {
        for (name, key, ru) in [
            ("sw", "sw-48", 20),
            ("cm", "cable-mgr", 19),
            ("srv", "server-2u", 10),
            ("srv2", "server-1u", 12),
            ("ups", "ups", 1),
            ("panel", "patch-24", 22),
            ("back", "sw-24", 16),
            ("left", "server-short", 7),
            ("right", "server-short", 7),
            ("strip", "pdu-full", 1),
            ("duct", "vcm", 1),
        ] {
            add(&mut d, &format!("{rack}-{name}"), key, rack, ru);
        }
        change(&mut d, &format!("{rack}-back"), |x| x.side = Some(Facing::Rear));
        change(&mut d, &format!("{rack}-left"), |x| x.bay = Some(Bay::Left));
        change(&mut d, &format!("{rack}-right"), |x| x.bay = Some(Bay::Right));
        change(&mut d, &format!("{rack}-strip"), |x| {
            x.side = Some(Facing::Rear);
            x.ru_span = Some(24);
        });
        change(&mut d, &format!("{rack}-duct"), |x| {
            x.bay = Some(Bay::Left);
            x.ru_span = Some(24);
        });
    }
    add(&mut d, "c-sw", "sw-24", "c", 10);
    add(&mut d, "c-panel", "patch-24", "c", 8);
    for i in 0..8 {
        connect(&mut d, port("a-sw", i), port("a-panel", i), "#2563eb", LengthUnit::Feet).unwrap();
        connect(&mut d, port("b-sw", i), port("b-srv", i.min(1)), "#059669", LengthUnit::Feet).ok();
        connect(&mut d, port("a-sw", 10 + i), port("b-sw", 20 + i), "#ea580c", LengthUnit::Feet).unwrap();
        connect(&mut d, port("a-sw", 30 + i), port("a-back", i), "#9333ea", LengthUnit::Feet).unwrap();
        connect(&mut d, port("b-back", i), port("c-sw", i), "#dc2626", LengthUnit::Feet).unwrap();
    }
    d
}

fn eyes(dice: &mut Dice, room: &Room, count: usize) -> Vec<V3> {
    let hull = room.bounds().unwrap();
    let mut eyes: Vec<V3> = Vec::new();
    while eyes.len() < count {
        let eye = v3(dice.between(-3000., 5000.), dice.between(0., 5000.), dice.between(-5000., 4000.));
        if !hull.grown(30.).holds(eye) {
            eyes.push(eye);
        }
    }
    eyes
}

fn drawn<'a>(room: &'a Room, eye: V3) -> Vec<&'a Thing> {
    let mut out = Vec::new();
    let overhead_first = eye.y < room.roof;
    let overhead = |out: &mut Vec<&'a Thing>| room.overhead.back_to_front(eye, &mut |t| out.push(t));
    if overhead_first {
        overhead(&mut out);
    }
    for index in room.far_to_near(eye) {
        room.racks[index].order.back_to_front(eye, &mut |t| out.push(t));
    }
    if !overhead_first {
        overhead(&mut out);
    }
    out
}

/// Whether something solid is met by a line of sight, and where.
fn met(thing: &Thing, eye: V3, along: V3) -> Option<f32> {
    match thing {
        Thing::Block(b) => b.bounds.meets(eye, along),
        Thing::Sheet(s) if s.faces(eye) => s.area.meets(eye, along),
        _ => None,
    }
}

#[test]
fn the_solid_nearest_the_eye_is_always_drawn_last() {
    nearest_last(&hall());
}

/// The same for bare frames, on the floor and on a wall.
#[test]
fn an_open_frame_is_drawn_in_the_right_order_too() {
    let mut d = hall();
    d.racks.update("a", |r| r.post_type = Some(PostType::OpenFrame));
    d.racks.update("b", |r| r.post_type = Some(PostType::WallOpen));
    nearest_last(&d);
}

fn nearest_last(document: &Document) {
    let room = Room::new(document, None);
    let mut dice = Dice(11);
    let mut met_count = 0;
    for eye in eyes(&mut dice, &room, 60) {
        let order = drawn(&room, eye);
        for _ in 0..250 {
            let aim = v3(dice.between(-50., 2000.), dice.between(0., 2300.), dice.between(-900., 150.));
            let along = (aim - eye).unit();
            let hits: Vec<f32> = order.iter().filter_map(|t| met(t, eye, along)).collect();
            let Some(last) = hits.last() else { continue };
            met_count += 1;
            let nearest = hits.iter().copied().fold(f32::INFINITY, f32::min);
            // A face lies a hair in front of what it is on.
            assert!(last - nearest < 0.5 / along.z.abs().max(0.02), "eye {eye:?}: {last} but {nearest}");
        }
    }
    assert!(met_count > 7000, "only {met_count}");
}

#[test]
fn cables_are_drawn_before_what_hides_them_and_after_what_they_hide() {
    let room = Room::new(&hall(), None);
    assert!(room.cords.len() > 30);
    let mut dice = Dice(5);
    let mut checked = 0;
    for eye in eyes(&mut dice, &room, 24) {
        let order = drawn(&room, eye);
        for (place, thing) in order.iter().enumerate() {
            let Thing::Cords(lines) = thing else { continue };
            for line in lines.iter().step_by(3) {
                let Some(pair) = line.points.windows(2).nth(line.points.len() / 3) else { continue };
                let point = pair[0].lerp(pair[1], 0.5);
                let to = point - eye;
                let (far, along) = (to.length(), to.unit());
                for (other, solid) in order.iter().enumerate() {
                    let Some(at) = met(solid, eye, along) else { continue };
                    // Within a cable's thickness either order looks the same.
                    if (at - far).abs() > 8. {
                        checked += 1;
                        assert_eq!(
                            at < far,
                            other > place,
                            "eye {eye:?} {point:?}: {solid:?} at {at}, cable at {far}"
                        );
                    }
                }
            }
        }
    }
    assert!(checked > 5000, "only {checked}");
}

/// What a front or a side is said to hide must be behind something, or a cable would go missing.
#[test]
fn covers_hide_only_what_is_behind_gear_or_a_side_panel() {
    let room = Room::new(&hall(), None);
    let mut dice = Dice(11);
    let mut hidden = 0;
    for eye in eyes(&mut dice, &room, 24) {
        for rack in &room.racks {
            let things = rack.order.all();
            for cord in room.cords.iter().step_by(3) {
                for point in cord.points.iter().step_by(2) {
                    if !rack.fronts.iter().chain(&rack.sides).any(|c| c.hides(eye, *point, 0.)) {
                        continue;
                    }
                    hidden += 1;
                    let to = *point - eye;
                    let before = |t: &&Thing| met(t, eye, to.unit()).is_some_and(|at| at < to.length());
                    assert!(things.iter().any(before), "eye {eye:?} sees {point:?}");
                }
            }
        }
    }
    assert!(hidden > 1000, "only {hidden}");
}

#[test]
fn cables_begin_and_end_at_their_ports() {
    let document = hall();
    let room = Room::new(&document, None);
    assert_eq!(room.cords.len(), document.rack_cables.len());
    for (cord, cable) in room.cords.iter().zip(document.rack_cables.iter()) {
        assert_eq!(cord.id, cable.id);
        for (point, end) in [(cord.points.first(), &cable.a_end), (cord.points.last(), &cable.b_end)] {
            assert!((*point.unwrap() - room.ports[end].at).length() < 0.1);
        }
    }
    // Nothing is lost when they are cut up, except what is inside a solid.
    let whole: f32 = room.cords.iter().map(|c| c.length).sum();
    let mut pieces = 0.;
    for thing in room.racks.iter().flat_map(|r| r.order.all()).chain(room.overhead.all()) {
        if let Thing::Cords(lines) = thing {
            for line in lines.iter().filter(|l| l.plug.is_none()) {
                pieces += line.points.windows(2).map(|p| (p[1] - p[0]).length()).sum::<f32>();
            }
        }
    }
    assert!(pieces > whole * 0.9 && pieces < whole * 1.001, "{pieces} of {whole}");
}

/// A plug stands straight out of its port. Its cable goes on the same way where it comes out,
/// and no other cable comes among the plugs.
#[test]
fn a_plug_stands_straight_out_of_its_port_and_its_cable_starts_at_its_end() {
    let document = hall();
    let room = Room::new(&document, None);
    let things: Vec<&Thing> = room.racks.iter().flat_map(|r| r.order.all()).collect();
    let lines =
        || things.iter().filter_map(|t| if let Thing::Cords(l) = t { Some(l) } else { None }).flatten();
    let plugs: Vec<_> = lines().filter_map(|l| Some((l, l.plug.as_ref()?))).collect();
    assert_eq!(plugs.len(), room.cords.len() * 2);
    for (line, plug) in plugs {
        let cable = &document.rack_cables.at(line.cord as usize).unwrap();
        let place = [&cable.a_end, &cable.b_end].map(|end| room.ports[end]);
        let place = place.iter().find(|p| (p.at - line.points[0]).length() < 0.1).unwrap();
        let end = line.points[1];
        assert!((end - (place.at + v3(0., 0., place.out * plug.long))).length() < 0.01);
        let near = |p: &V3| (*p - end).length() < 1.;
        let start = lines().filter(|l| l.plug.is_none() && l.cord == line.cord).find_map(|l| {
            let (first, last) = (l.points.first()?, l.points.last()?);
            let next = if near(first) { l.points.get(1) } else { l.points.iter().rev().nth(1) };
            (near(first) || near(last)).then(|| *next.unwrap() - end)
        });
        assert!(start.unwrap().unit().z * place.out > 0.999, "{start:?}");
    }
}

/// The straight stretches of a cable that run along an axis, longer than a hand's width.
fn straights(points: &[V3]) -> Vec<(usize, V3, V3)> {
    let pairs = points.windows(2).filter(|p| (p[1] - p[0]).length() > 100.);
    pairs
        .filter_map(|p| {
            let axis = (0..3).find(|a| (p[1] - p[0]).unit().on(*a).abs() > 0.999)?;
            Some((axis, p[0], p[1]))
        })
        .collect()
}

#[test]
fn cables_that_go_the_same_way_lie_beside_each_other() {
    let room = Room::new(&hall(), None);
    let all: Vec<_> = room
        .cords
        .iter()
        .enumerate()
        .flat_map(|(i, c)| straights(&c.points).into_iter().map(move |s| (i, s)))
        .collect();
    let (mut beside, mut inside) = (0, 0);
    for (i, (axis, a, b)) in &all {
        for (j, (other, c, d)) in &all {
            let (from, to) = (a.on(*axis).min(b.on(*axis)), a.on(*axis).max(b.on(*axis)));
            let long = to.min(c.on(*axis).max(d.on(*axis))) - from.max(c.on(*axis).min(d.on(*axis)));
            if i < j && axis == other && long > 60. {
                let apart = (*a - *c).with(*axis, 0.).length();
                beside += usize::from(apart < 40.);
                // Past the gear there is room for a few only, and nobody looks there.
                inside += usize::from(apart < 5.5 && *axis < 2);
            }
        }
    }
    assert!(beside > 100 && inside == 0, "{inside} of {beside}");
}

/// Two racks and a bracket with whatever fits, and a list of cables of every kind for them.
fn any_racks(dice: &mut Dice) -> (Document, Vec<RackCable>) {
    use nexmap_model::CableKind::*;
    let mut d = Document::new("Any");
    for (i, (id, height)) in [("a", 20), ("b", 14), ("c", 4)].into_iter().enumerate() {
        d.racks.insert(Rack { id: id.into(), order: Some(i as f64), ..Rack::new(id, height) });
    }
    d.racks.update("c", |r| r.post_type = Some(PostType::BracketUp));
    let mut pick = |count: usize| (dice.between(0., count as f32) as usize).min(count - 1);
    for i in 0..45 {
        let key = match i {
            0..12 => ["cable-mgr", "vcm", "pdu", "patch-24", "fibre", "sw-48"][pick(6)],
            _ => GEAR[pick(GEAR.len())].key,
        };
        let layer = d.layers.at(0).unwrap().id.clone();
        let mut device = gear(key).unwrap().device(format!("{i}"), layer);
        device.id = format!("{i}").as_str().into();
        for (n, port) in device.interfaces.iter_mut().enumerate() {
            port.id = format!("{i}-{n}").as_str().into();
        }
        let (rack, tall) = [("a", 20), ("b", 14), ("a", 20), ("b", 14), ("c", 4)][pick(5)];
        device.side = [None, None, Some(Facing::Rear)][pick(3)].clone();
        let slot = Slot { ru: 1 + pick(tall) as i32, ..Slot::of(&device) };
        d.devices.insert(device);
        place(&mut d, &format!("{i}"), rack, &slot).ok();
    }
    let homes = d.devices.iter().filter(|x| x.rack_id.is_some());
    let mut ports: Vec<PortRef> = homes
        .flat_map(|x| {
            x.interfaces.iter().map(|p| PortRef { device_id: x.id.clone(), iface_id: p.id.clone() })
        })
        .collect();
    let mut cables = Vec::new();
    while cables.len() < 45 && ports.len() > 1 {
        let (a, b) = (ports.swap_remove(pick(ports.len())), ports.swap_remove(pick(ports.len())));
        let kinds = [Cat6, Os2, Om4, Dac, Aoc, Breakout, Stacking, Power, Console, Coax, Usb, Phone];
        let kind = Some(kinds[pick(kinds.len())].clone());
        let id = format!("cable-{}", cables.len()).as_str().into();
        cables.push(RackCable { id, kind, ..RackCable::new(a, b, "#2563eb") });
    }
    (d, cables)
}

/// Somebody who plugs in one more cable must find all the others where they were, whatever
/// they are and whichever came first. So must somebody who opens the design again.
#[test]
fn a_new_cable_moves_no_other() {
    let mut dice = Dice(5);
    let mut seen = HashSet::new();
    for round in 0..12 {
        let (mut document, cables) = any_racks(&mut dice);
        let mut before: Vec<(Id, Vec<V3>)> = Vec::new();
        let mut flat = Vec::new();
        for cable in cables {
            let id = cable.id.clone();
            document.rack_cables.insert(cable);
            let room = Room::new(&document, None);
            let now: Vec<_> = room.cords.iter().map(|c| (c.id.clone(), c.points.clone())).collect();
            for (old, new) in before.iter().zip(&now) {
                assert!(old == new, "In room {round}, {id} moves {}", old.0);
            }
            let fleet = Fleet::new(&document);
            let paths = cable_paths(&fleet, &Row::new(&fleet));
            assert!(paths.starts_with(&flat), "In row {round}, {id} moves another");
            assert!(now.len() >= before.len() && now.len() == paths.len());
            seen.extend(room.cords.iter().map(|c| c.family));
            (before, flat) = (now, paths);
        }
        let again = nexmap_model::load(nexmap_model::to_json(&document).unwrap().as_bytes()).unwrap();
        let again = Room::new(&again.document, None);
        assert!(again.cords.iter().map(|c| (&c.id, &c.points)).eq(before.iter().map(|(id, p)| (id, p))));
    }
    assert!(seen.len() > 8, "{seen:?}");
}

#[test]
fn cables_stay_out_of_the_gear() {
    let room = Room::new(&hall(), None);
    for cord in &room.cords {
        for pair in cord.points.windows(2) {
            let middle = pair[0].lerp(pair[1], 0.5);
            for unit in &room.units {
                let body = unit.body.grown(-3.);
                let same = room.ports.values().any(|p| (p.at - cord.points[0]).length() < 0.1);
                assert!(same && !body.holds(middle), "{:?} runs through {}", cord.id, unit.id);
            }
        }
    }
}

#[test]
fn gear_reaches_as_far_back_as_it_is_deep() {
    let room = Room::new(&hall(), None);
    let of = |id: &str| room.units.iter().find(|u| u.id == Id::from(id)).unwrap();
    assert!((of("a-srv").body.min.z + 750.).abs() < 0.1);
    assert!((of("a-sw").body.min.z + 380.).abs() < 0.1);
    let back = of("a-back");
    let rack = &room.racks[0];
    assert!((back.body.max.z - back.body.min.z - 290.).abs() < 3. && back.body.min.z <= -rack.post + 3.);
    assert!(of("a-strip").slot.fixing == Fixing::Rail && of("a-strip").body.max.z < -rack.post + 60.);
}

#[test]
fn pointing_at_a_port_finds_it_from_the_front_and_the_rear() {
    let document = hall();
    let room = Room::new(&document, None);
    for (at, outlook) in [(port("b-sw", 5), Outlook::Front), (port("b-back", 7), Outlook::Rear)] {
        let place = room.port(&document, &at).unwrap();
        let (yaw, pitch) = outlook.angles();
        let camera = Camera { target: place.at, yaw, pitch, distance: 1200. };
        let frame = camera.frame(900., 700.);
        let (x, y) = frame.project(place.at).unwrap();
        let shot = room.look_along(frame.eye, frame.ray(x, y).unit(), None, true, Some(&frame)).unwrap();
        let Hit::Face { face, x, y } = shot.hit else { panic!("{:?}", shot.hit) };
        let face = &room.faces[face as usize];
        assert_eq!(room.units[face.unit as usize].id, at.device_id);
        let found = face
            .drawing
            .ports
            .iter()
            .find(|p| p.rect.contains(nexmap_model::Point { x: x.into(), y: y.into() }));
        assert_eq!(found.unwrap().id, at.iface_id);
    }
    // From the side, a panel is in the way only while it is on.
    let from = |x: f32, panels| {
        let eye = v3(x, 800., -200.);
        let (yaw, pitch) = Outlook::Left.angles();
        let mut frame = Camera { yaw, pitch, ..Camera::default() }.frame(900., 700.);
        frame.eye = eye;
        let to = room.units.iter().find(|u| u.id == Id::from("a-srv")).unwrap().body.middle();
        room.look_along(eye, (to - eye).unit(), None, panels, Some(&frame)).unwrap().hit
    };
    assert_eq!(from(-3000., true), Hit::Rack(0));
    assert!(matches!(from(-3000., false), Hit::Unit(_)));
    assert!(matches!(from(-1400., true), Hit::Unit(_)), "one right before the eye is left out");
}

/// Whichever way the camera is turned and however near it is, no plain sheet of metal fills the
/// picture: with side panels and without, one rack or all of them. Doors are mesh, so they hide
/// nothing.
#[test]
fn no_plain_metal_ever_fills_the_picture() {
    let room = Room::new(&hall(), None);
    for only in [None, Some(0), Some(1), Some(2)] {
        let hull = only.map_or(room.bounds().unwrap(), |i: usize| room.racks[i].bounds);
        let size = hull.max - hull.min;
        for i in 0..16 * 4 * 3 * 2 * 2 {
            let yaw = (i % 16) as f32 * std::f32::consts::TAU / 16.;
            let pitch = (i / 16 % 4) as f32 * 0.4;
            let part = [0.1, 0.5, 0.9][i / 64 % 3];
            let target = hull.min + v3(size.x * part, size.y * part, size.z * (1. - part));
            let mut camera = Camera { target, yaw, pitch, distance: [300., 1900.][i / 192 % 2] };
            camera.keep_near(&hull);
            let frame = [camera.frame(700., 640.), camera.frame(1300., 700.)][i / 384];
            for panels in [false, true] {
                let share = plain_share(&room, &frame, only, panels);
                assert!(share < 0.97, "{share} of the picture, panels {panels}, {only:?}, {camera:?}");
            }
        }
    }
}

/// The same as a person gets there: from the fitted picture, in with the wheel at some place, and
/// then all the way round. A panel on the left of what one zoomed in on goes as well as one on the
/// right of it.
#[test]
fn no_panel_or_roof_takes_most_of_the_picture_while_the_camera_turns() {
    let ready = |key| nexmap_rack::rooms::room(key).unwrap().document(LengthUnit::Feet);
    for room in [ready("data-centre-row"), ready("office-wall"), hall()].map(|d| Room::new(&d, None)) {
        let last = room.racks.len() - 1;
        let sheets = sheets(&room);
        let racks = std::collections::BTreeSet::from([0, last / 2, last]);
        for (only, near) in racks.into_iter().flat_map(|i| [(None, i), (Some(i), i)]) {
            // What a window of 1920 by 1080 and one of 1280 by 800 leave for the picture.
            for size in [(1365., 910.), (725., 630.)] {
                for (across, up) in [(0.5, 0.5), (0.05, 0.85), (0.95, 0.85), (0.05, 0.15), (0.95, 0.15)] {
                    for factor in [1., 2.2, 3.5, 60.] {
                        for i in 0..32 * 3 {
                            let (yaw, pitch) = ((i / 3) as f32 * 0.2, [0., 0.3, 1.][i % 3]);
                            let camera = zoomed(&room, only, near, size, (across, up), factor);
                            let frame = turned(&room, only, camera, yaw, pitch).frame(size.0, size.1);
                            for (rack, stuff, part) in &sheets {
                                if only.is_some_and(|o| o != *rack) {
                                    continue;
                                }
                                let own = room.racks[*rack].frame(&frame);
                                let solid = room.racks[*rack].solidity(*stuff, part, &own);
                                let far = own.nearest_scale(part) * (part.max - part.min).length();
                                if solid < 0.45 || far.powi(2) < size.0 * size.1 * 0.8 {
                                    continue;
                                }
                                // The side of a small cabinet, seen as a whole, is no wall before the eye.
                                let whole = own.share(part).1 > 0.95;
                                let share = solid * share_by_rays(&own, part);
                                assert!(
                                    share < if whole { 0.85 } else { 0.5 },
                                    "{share} of the picture is {stuff:?} {part:?}, {only:?}, {factor}, {i}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

/// None of them took half of the picture, and the roofs of four racks with the side of the first
/// were most of it all the same.
#[test]
fn roofs_sides_and_bases_together_do_not_fill_the_picture_either() {
    let ready = |key| nexmap_rack::rooms::room(key).unwrap().document(LengthUnit::Feet);
    for key in ["data-centre-row", "office-wall", "edge-site"] {
        let room = Room::new(&ready(key), None);
        let last = room.racks.len() - 1;
        let (mut most, mut before, mut veiled) = (0f32, 0f32, 0);
        for (only, near) in [(None, 0), (None, last), (Some(0), 0)] {
            for size in [(1365., 910.), (725., 630.)] {
                for (place, factor) in [(0.05, 0.85), (0.5, 0.5), (0.95, 0.15)]
                    .into_iter()
                    .flat_map(|place| [1.3, 1.8, 2.5, 4., 60.].map(|factor| (place, factor)))
                {
                    for i in 0..32 * 4 {
                        let (yaw, pitch) = ((i / 4) as f32 * 0.2, [0.1, 0.3, 0.6, 1.][i % 4]);
                        let camera = zoomed(&room, only, near, size, place, factor);
                        let bare = turned(&room, only, camera, yaw, pitch).frame(size.0, size.1);
                        let frame = room.veiled(bare, |i| only.is_none_or(|o| o == i), true);
                        // From above all of it, a row is roofs.
                        let hull = only.map_or(room.bounds().unwrap(), |i| room.racks[i].bounds);
                        if frame.share(&hull).1 > 0.8 {
                            continue;
                        }
                        let (grey, was) = (grey(&room, &frame, only), grey(&room, &bare, only));
                        (most, before) = (most.max(grey), before.max(was));
                        veiled += usize::from(was > grey);
                        // One small cabinet, nearly all of it in the picture, is what one looks at.
                        let limit = if frame.share(&hull).1 > 0.65 { 0.85 } else { 0.55 };
                        assert!(
                            grey < limit,
                            "{key} {only:?} {place:?} {factor} {yaw} {pitch}: {was} {grey}"
                        );
                    }
                }
            }
        }
        assert!(before > 0.9 && most > 0.45 && veiled > 1000, "{key}: {before} {most} {veiled}");
    }
}

/// How much of the picture is the outside of a roof, a base or a side panel, whichever, as far as it
/// is not see-through.
fn grey(room: &Room, frame: &Frame, only: Option<usize>) -> f32 {
    let racks = room.racks.iter().enumerate().filter(|(i, _)| only.is_none_or(|o| o == *i));
    let racks: Vec<_> = racks
        .map(|(_, rack)| {
            let own = rack.frame(frame);
            let part = |(stuff, part): &(Stuff, Box3)| (*part, !rack.is_open(*stuff, part, &own));
            (rack, rack.plain.iter().map(part).collect::<Vec<_>>())
        })
        .collect();
    let hits = (0..24 * 24).filter(|i| {
        let place = |i: i32, size: f32| size * (i as f32 + 0.5) / 24.;
        let along = frame.ray(place(i % 24, frame.width), place(i / 24, frame.height)).unit();
        let first = racks.iter().filter_map(|(rack, parts)| {
            let (eye, along) = rack.sight(frame.eye, along);
            let enters = rack.own.meets(eye, along)?;
            let part = parts.iter().find(|(b, _)| b.meets(eye, along).is_some_and(|far| far < enters + 40.));
            // Through one that has gone there may be another rack behind.
            part.is_none_or(|(_, solid)| *solid).then_some((enters, part.is_some()))
        });
        first.min_by(|a, b| a.0.total_cmp(&b.0)).is_some_and(|(_, plain)| plain)
    });
    hits.count() as f32 / 576.
}

/// The same tour in very small steps: a panel fades, and neither jumps nor flickers.
#[test]
fn panels_come_and_go_little_by_little() {
    let document = nexmap_rack::rooms::room("data-centre-row").unwrap().document(LengthUnit::Feet);
    let room = Room::new(&document, None);
    let sheets: Vec<_> = sheets(&room).into_iter().filter(|s| s.0 == 0).collect();
    let mut faded = 0;
    for (size, across) in [((1365., 910.), 0.05), ((1365., 910.), 0.95), ((725., 630.), 0.3)] {
        for factor in [2.2, 3.5] {
            let camera = zoomed(&room, Some(0), 0, size, (across, 0.85), factor);
            let solid = |i: i32| -> Vec<f32> {
                let camera = turned(&room, Some(0), camera, i as f32 * 0.005, 0.2);
                let frame = room.veiled(camera.frame(size.0, size.1), |i| i == 0, true);
                let own = room.racks[0].frame(&frame);
                sheets.iter().map(|(_, stuff, part)| room.racks[0].solidity(*stuff, part, &own)).collect()
            };
            let mut before = solid(0);
            let mut turns = vec![0; before.len()];
            let mut ways = vec![0f32; before.len()];
            let mut back = ways.clone();
            for i in 1..=1257 {
                let now = solid(i);
                for (n, (a, b)) in before.iter().zip(&now).enumerate() {
                    let step = b - a;
                    assert!(step.abs() < 0.15, "{step} at once, {:?}", sheets[n]);
                    // Counted at some hundred places, it may tremble by less than anybody sees.
                    if turns[n] == 0 || step * ways[n] >= 0. {
                        turns[n] += usize::from(turns[n] == 0 && step != 0.);
                        ways[n] = if step == 0. { ways[n] } else { step };
                        back[n] = 0.;
                    } else {
                        back[n] += step;
                        if back[n].abs() > 0.05 {
                            turns[n] += 1;
                            (ways[n], back[n]) = (back[n], 0.);
                        }
                    }
                }
                before = now;
            }
            // Away and back once on a way round, or twice for a side that is seen from two corners.
            assert!(turns.iter().all(|t| *t <= 6), "{turns:?}");
            faded += turns.iter().filter(|t| **t > 0).count();
        }
    }
    assert!(faded > 6, "{faded}");
}

/// Looking at a cabinet from the side with its panels on shows the panel, however small it is.
#[test]
fn a_panel_seen_as_a_whole_stays() {
    for key in ["data-centre-row", "office-wall", "edge-site"] {
        let room = Room::new(&nexmap_rack::rooms::room(key).unwrap().document(LengthUnit::Feet), None);
        for (i, stuff, part) in sheets(&room) {
            for outlook in [Outlook::Left, Outlook::Right, Outlook::Corner] {
                let (yaw, pitch) = outlook.angles();
                let camera = Camera { yaw, pitch, ..Camera::default() };
                let frame =
                    camera.fit(&room.racks[i].bounds, 725., 630., Default::default()).frame(725., 630.);
                let solid = room.racks[i].solidity(stuff, &part, &room.racks[i].frame(&frame));
                assert!(solid > 0.95, "{key} {outlook:?} {stuff:?}: {solid}");
            }
        }
    }
}

/// The flat parts of the cabinets, with the rack each belongs to.
fn sheets(room: &Room) -> Vec<(usize, Stuff, Box3)> {
    let racks = room.racks.iter().enumerate();
    let blocks = racks.flat_map(|(i, rack)| {
        rack.order.all().into_iter().filter_map(move |thing| match thing {
            Thing::Block(b) => Some((i, b.stuff, b.bounds)),
            _ => None,
        })
    });
    let large = |b: &Box3| (0..3).filter(|a| b.max.on(*a) - b.min.on(*a) > 100.).count() > 1;
    blocks.filter(|(_, s, b)| matches!(s, Stuff::Panel | Stuff::Frame) && large(b)).collect()
}

/// The camera after the wheel took it nearer to a place on the front of a rack.
fn zoomed(
    room: &Room,
    only: Option<usize>,
    near: usize,
    size: (f32, f32),
    (across, up): (f32, f32),
    factor: f32,
) -> Camera {
    let hull = only.map_or(room.bounds().unwrap(), |i| room.racks[i].bounds);
    let mut camera = Camera::default().fit(&hull, size.0, size.1, Default::default());
    let rack = room.racks[near].bounds;
    let far = rack.max - rack.min;
    let place = v3(rack.min.x + far.x * across, rack.min.y + far.y * up, rack.max.z);
    camera.zoom(factor, camera.frame(size.0, size.1).project(place).unwrap(), size);
    camera.keep_near(&hull);
    camera
}

fn turned(room: &Room, only: Option<usize>, camera: Camera, yaw: f32, pitch: f32) -> Camera {
    let mut camera = Camera { yaw, pitch, ..camera };
    camera.keep_near(&only.map_or(room.bounds().unwrap(), |i| room.racks[i].bounds));
    camera
}

/// How much of the picture a box takes, counted and not worked out.
fn share_by_rays(frame: &Frame, part: &Box3) -> f32 {
    let hits = (0..16 * 16).filter(|i| {
        let place = |i: i32, size: f32| size * (i as f32 + 0.5) / 16.;
        let along = frame.ray(place(i % 16, frame.width), place(i / 16, frame.height)).unit();
        part.meets(frame.eye, along).is_some()
    });
    hits.count() as f32 / 256.
}

/// How much of the picture the one side of a cabinet or of gear takes that takes the most.
fn plain_share(room: &Room, frame: &Frame, only: Option<usize>, panels: bool) -> f32 {
    let mut count = std::collections::HashMap::new();
    for i in 0..9 * 9 {
        let place = |i: i32, size: f32| size * (0.01 + 0.98 * i as f32 / 8.);
        let along = frame.ray(place(i % 9, frame.width), place(i / 9, frame.height)).unit();
        let mut nearest: Option<(f32, &Thing)> = None;
        for (_, rack) in room.racks.iter().enumerate().filter(|(i, _)| only.is_none_or(|o| o == *i)) {
            let (eye, along) = rack.sight(frame.eye, along);
            let own = rack.frame(frame);
            for thing in rack.order.all() {
                let left_out = |b: &nexmap_rack::solid::Block| {
                    b.stuff == Stuff::Door
                        || b.stuff == Stuff::Panel && !panels
                        || rack.is_open(b.stuff, &b.bounds, &own)
                };
                if !matches!(thing, Thing::Block(b) if left_out(b))
                    && let Some(far) = met(thing, eye, along)
                    && nearest.is_none_or(|n| far < n.0)
                {
                    nearest = Some((far, thing));
                }
            }
        }
        // Up close, a front with its ports may well fill the picture.
        if let Some((_, thing @ Thing::Block(_))) = nearest {
            *count.entry(std::ptr::from_ref(thing)).or_insert(0) += 1;
        }
    }
    count.into_values().max().unwrap_or(0) as f32 / 81.
}

#[test]
fn a_face_seen_from_behind_reads_the_right_way_round() {
    let room = Room::new(&hall(), None);
    let unit = room.units.iter().find(|u| u.id == Id::from("a-srv")).unwrap();
    let [front, back] = unit.faces.map(|f| &room.faces[f as usize]);
    assert!(front.side == Side::Front && front.across.x > 0. && front.at(0., 0.).z == 0.);
    assert!(back.side == Side::Rear && back.across.x < 0. && back.at(0., 0.).z < -749.);
    // The left half, seen from behind, is on the right.
    let half = |id: &str| room.units.iter().find(|u| u.id == Id::from(id)).unwrap().body.middle().x;
    assert!(half("a-left") < half("a-right"));
}

#[test]
fn unchanged_faces_are_kept_when_the_design_changes() {
    let mut document = hall();
    let before = Room::new(&document, None);
    change(&mut document, "a-srv", |d| d.ru = Some(4));
    let after = Room::new(&document, Some(&before));
    let drawing = |room: &Room, id: &str| {
        let unit = room.units.iter().find(|u| u.id == Id::from(id)).unwrap();
        room.faces[unit.faces[0] as usize].drawing.clone()
    };
    assert!(std::sync::Arc::ptr_eq(&drawing(&before, "a-sw"), &drawing(&after, "a-sw")));
    assert!(!std::sync::Arc::ptr_eq(&drawing(&before, "a-srv"), &drawing(&after, "a-srv")));
}

#[test]
fn odd_racks_are_built_without_trouble() {
    assert!(Room::new(&Document::new(""), None).bounds().is_none());
    let mut d = Document::new("");
    for (id, height) in [("zero", 0), ("minus", -4), ("huge", i32::MAX)] {
        d.racks.insert(Rack { id: id.into(), depth_mm: Some(f64::NAN), ..Rack::new(id, height) });
    }
    // Everything in one place, too deep, upside down and off the end.
    for i in 0..30 {
        let id = format!("x{i}");
        add(&mut d, &id, "server-1u", if i % 2 == 0 { "zero" } else { "huge" }, 3);
        change(&mut d, &id, |x| {
            x.ru = Some([3, 3, -9, i32::MAX][i % 4]);
            x.ru_span = Some([1, 0, i32::MAX, -2][i / 4 % 4]);
            x.depth_mm = [None, Some(1e12), Some(-4.), Some(f64::INFINITY)][i % 4];
            x.mount = (i % 5 == 0).then_some(Mount::Rail);
            x.side = (i % 3 == 0).then_some(Facing::Rear);
        });
    }
    connect(&mut d, port("x0", 0), port("x1", 0), "nonsense", LengthUnit::Feet).unwrap();
    let room = Room::new(&d, None);
    let bounds = room.bounds().unwrap();
    assert!(bounds.corners().iter().all(|c| c.length().is_finite()));
    let slot = Slot { ru: i32::MAX, span: i32::MAX, ..Slot::new(1, 1) };
    assert!(room.slot(&d, 0, &slot).is_some() && room.slot(&d, 99, &slot).is_none());
}

#[test]
fn a_port_with_no_drawing_has_no_place() {
    let mut document = hall();
    change(&mut document, "c-sw", |d| {
        d.interfaces.push(Interface { id: "extra".into(), ..Interface::new("x") })
    });
    let room = Room::new(&document, None);
    let gone = PortRef { device_id: "c-sw".into(), iface_id: "missing".into() };
    assert!(room.port(&document, &gone).is_none());
    let extra = PortRef { device_id: "c-sw".into(), iface_id: "extra".into() };
    assert!(room.port(&document, &extra).is_some());
}

#[test]
fn a_template_rack_is_a_few_hundred_pieces() {
    let mut document = Document::new("");
    template("ent-core-42u").unwrap().add_to(&mut document);
    let room = Room::new(&document, None);
    let rack = &room.racks[0];
    let things = rack.order.all();
    assert!(things.len() < 400, "{}", things.len());
    let doors = things.iter().filter(|t| matches!(t, Thing::Block(b) if b.stuff == Stuff::Door)).count();
    assert_eq!(doors, 2);
    let whole = |a: &Box3, b: &Box3| {
        (0..3).all(|k| a.min.on(k) <= b.min.on(k) + 0.1 && a.max.on(k) >= b.max.on(k) - 0.1)
    };
    for sheet in things.iter().filter_map(|t| if let Thing::Sheet(s) = t { Some(s) } else { None }) {
        assert!(!matches!(sheet.art, Art::Plaque) || whole(&rack.bounds.grown(1.), &sheet.area));
    }
}

/// How far a cable runs back along itself: over a stretch that goes the other way and is
/// nearer than the cable is thick.
fn doubled(points: &[V3], thick: f32) -> f32 {
    let mut most = 0_f32;
    let pieces: Vec<_> = points.windows(2).map(|p| (p[0], p[1])).collect();
    for (i, (a, b)) in pieces.iter().enumerate() {
        let (way, long) = ((*b - *a).unit(), (*b - *a).length());
        for (c, d) in &pieces[i + 1..] {
            if way.dot((*d - *c).unit()) > -0.95 {
                continue;
            }
            let (from, to) = ((*d - *a).dot(way).max(0.), (*c - *a).dot(way).min(long));
            // From the middle of where they pass each other.
            let on = *a + way * ((from + to) / 2.);
            let apart = (on - *c).cross((*d - *c).unit()).length();
            if apart < thick {
                most = most.max(to - from);
            }
        }
    }
    most
}

/// The same in the flat drawing, where a line has no thickness.
fn doubled_flat(points: &[nexmap_model::Point]) -> f32 {
    let flat: Vec<_> = points.iter().map(|p| v3(p.x as f32, p.y as f32, 0.)).collect();
    doubled(&flat, 1.)
}

/// Nothing runs back over itself, and every cable is in its two ports.
fn check_ways(document: &Document, what: &str) -> usize {
    let room = Room::new(document, None);
    for cord in &room.cords {
        let cable = document.rack_cables.get(cord.id.as_str()).unwrap();
        let back = doubled(&cord.points, cord.radius * 1.8);
        assert!(back < 4., "{what}: {} runs back for {back} mm: {:?}", cord.id, cord.points);
        for (point, end) in [(cord.points.first(), &cable.a_end), (cord.points.last(), &cable.b_end)] {
            let port = room.port_in_room(document, end).unwrap();
            assert!((*point.unwrap() - port).length() < 0.1, "{what}: {}", cord.id);
        }
    }
    let fleet = Fleet::new(document);
    let row = Row::new(&fleet);
    let paths = cable_paths(&fleet, &row);
    let lanes = Lanes::new(&fleet);
    for path in &paths {
        // The words name a manager when the drawing turns in it, and only then.
        let turns_in = |manager: &nexmap_model::Device| {
            let rack = fleet.place_of(manager.rack_id.as_ref().unwrap().as_str()).unwrap();
            let (own, cabinet) = (device_rect(fleet.racks()[rack], manager), row.cabinets[rack].rect);
            // Where it leaves the gear at one end, and at the other.
            let exits =
                [(path.sides[0], path.points[1]), (path.sides[1], path.points[path.points.len() - 2])];
            exits.iter().any(|(side, p)| {
                let (x, y) = (p.x - cabinet.x - own.x, p.y - cabinet.y - own.y);
                // A cord just under a unit is at the edge of what is there.
                let inside = x > 0. && x < own.width && y > 4. && y < own.height - 4.;
                *side == Slot::of(manager).side && inside
            })
        };
        let named = |id: &Id| lanes.routes.get(&path.cable).is_some_and(|via| via.contains(id));
        let managers = document.devices.iter().filter(|d| is_cable_manager(d) && d.rack_id.is_some());
        for manager in managers.filter(|d| Slot::of(d).fixing == Fixing::Rack) {
            assert_eq!(turns_in(manager), named(&manager.id), "{what}: {} and {}", path.cable, manager.id);
        }
        for seen in [Side::Front, Side::Rear].iter().filter_map(|side| path.seen_from(*side)) {
            let back = doubled_flat(&seen.points);
            assert!(back < 1., "{what}: {} runs back for {back} mm: {:?}", path.cable, seen.points);
        }
    }
    room.cords.len().min(paths.len())
}

/// Two units over each other, near and far, with a manager in every place it can be, and
/// cables from the upper one to the ports straight below, or a little to the side.
#[test]
fn no_cable_runs_back_over_itself() {
    use nexmap_model::CableKind::*;
    let mut dice = Dice(11);
    for round in 0..20 {
        let (mut document, cables) = any_racks(&mut dice);
        for cable in cables {
            document.rack_cables.insert(cable);
        }
        check_ways(&document, &format!("Room {round}"));
    }
    let kinds = [Cat6, Os2, Om4, Dac, Aoc, Breakout, Stacking, Power, Console, Coax, Usb, Phone];
    let (mut count, mut turn) = (0, 0);
    for (key, tall) in [("sw-48", 1), ("sw-core", 2), ("fibre", 1), ("router", 1), ("sw-spine-64", 2)] {
        for apart in [0, 1, 3, 10] {
            let (low, high) = (10, 10 + tall + apart);
            let between = (apart > 0).then_some(low + tall);
            for manager in [None, Some(low - 1), Some(high + tall), between, Some(low - 2)] {
                for step in 0..3 {
                    // Front and rear, with a vertical manager and without, by turns.
                    turn += 1;
                    let mut d = Document::new("Two");
                    d.racks.insert(Rack { id: "a".into(), ..Rack::new("a", 42) });
                    add(&mut d, "low", key, "a", low);
                    add(&mut d, "high", key, "a", high);
                    if let Some(ru) = manager {
                        add(&mut d, "cm", "cable-mgr", "a", ru);
                    }
                    if turn % 3 == 0 {
                        add(&mut d, "duct", "vcm", "a", 1);
                    }
                    for id in ["low", "high", "cm", "duct"] {
                        change(&mut d, id, |x| x.side = (turn % 2 == 0).then_some(Facing::Rear));
                    }
                    let ports = d.devices.get("low").unwrap().interfaces.len();
                    for i in 0..ports - step {
                        let kind = Some(kinds[(i + turn) % kinds.len()].clone());
                        let (a, b) = (port("high", i), port("low", i + step));
                        let (a, b) = if i % 2 == 0 { (a, b) } else { (b, a) };
                        let id = format!("cable-{i}").as_str().into();
                        d.rack_cables.insert(RackCable { id, kind, ..RackCable::new(a, b, "#2563eb") });
                    }
                    let what = format!("{key} U{low} and U{high}, manager {manager:?}, {step} aside");
                    count += check_ways(&d, &what);
                }
            }
        }
    }
    assert!(count > 7_000, "{count}");
}

/// Whoever patches two ports right above each other leaves the manager out.
#[test]
fn ports_above_each_other_get_a_plain_loop() {
    for ru in [9, 12] {
        let mut d = Document::new("Two");
        d.racks.insert(Rack { id: "a".into(), ..Rack::new("a", 24) });
        add(&mut d, "low", "sw-24", "a", 10);
        add(&mut d, "high", "sw-24", "a", 11);
        add(&mut d, "cm", "cable-mgr", "a", ru);
        d.rack_cables.insert(RackCable::new(port("high", 4), port("low", 4), "#2563eb"));
        let room = Room::new(&d, None);
        let (top, bottom) = (room.ports[&port("high", 4)].at.y, room.ports[&port("low", 4)].at.y);
        assert!(room.cords[0].points.iter().all(|p| p.y < top + 0.1 && p.y > bottom - 0.1));
        let fleet = Fleet::new(&d);
        let path = &cable_paths(&fleet, &Row::new(&fleet))[0];
        let ends = [path.points[0].y, path.points.last().unwrap().y];
        assert!(path.points.iter().all(|p| p.y >= ends[0] && p.y <= ends[1]), "{:?}", path.points);
    }
}
