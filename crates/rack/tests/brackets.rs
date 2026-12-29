//! Vertical wall brackets: how they are laid out, what goes in them, what is said about
//! them, and how they hang in 3D.

#![allow(clippy::unwrap_used)]

use nexmap_engine::LengthUnit;
use nexmap_model::{Airflow, Bay, Device, Document, Face, Id, PortRef, PostType, Rack, Rect};
use nexmap_rack::{
    Fleet, Focus, Side, analyse,
    cabling::connect,
    catalogue::{RACK_KINDS, gear, rack_kind},
    layout::{Row, UNIT_MM, bracket_length, cabinet_size, frame_height, hanging, hung, slot_rect},
    mounting::{self, CannotBe, Facing, bracket, lift, on_wall, set_kind},
    placement::{Blocked, Load, Slot, Space, mount_new, place, resize_rack},
    solid::{Camera, Hit, Room, Thing, v3},
    templates::template,
};

fn add(document: &mut Document, name: &str, key: &str, rack: &str, ru: i32) {
    let layer = document.layers.at(0).unwrap().id.clone();
    let mut device = gear(key).unwrap().device(name, layer);
    device.id = name.into();
    for (i, port) in device.interfaces.iter_mut().enumerate() {
        port.id = format!("{name}-{i}").as_str().into();
    }
    (device.rack_id, device.ru) = (Some(rack.into()), Some(ru));
    document.devices.insert(device);
}

fn port(device: &str, index: usize) -> PortRef {
    PortRef { device_id: device.into(), iface_id: format!("{device}-{index}").as_str().into() }
}

/// A bracket of 4 units with a panel, a switch and a UPS, beside a floor rack.
fn shop(facing: Facing) -> Document {
    let mut d = Document::new("Test");
    let kind = rack_kind("bracket-4u").unwrap();
    let post_type = Some(facing.post_type());
    d.racks.insert(Rack { id: "b".into(), order: Some(0.), post_type, ..kind.rack("Counter") });
    d.racks.insert(Rack { id: "f".into(), order: Some(1.), ..rack_kind("std-24u").unwrap().rack("Floor") });
    add(&mut d, "panel", "patch-24", "b", 4);
    add(&mut d, "sw", "sw-24", "b", 3);
    add(&mut d, "ups", "ups-1u", "b", 1);
    add(&mut d, "far", "sw-24", "f", 10);
    for i in 0..4 {
        connect(&mut d, port("panel", i), port("sw", i), "#2563eb", LengthUnit::Metres).unwrap();
        connect(&mut d, port("sw", 10 + i), port("far", i), "#ea580c", LengthUnit::Metres).unwrap();
    }
    d
}

fn rack(d: &Document) -> &Rack {
    d.racks.get("b").unwrap()
}

fn gear_in(d: &Document) -> Vec<&Device> {
    d.devices.iter().filter(|x| x.rack_id == Some("b".into())).collect()
}

fn said(d: &Document) -> Vec<String> {
    let all = analyse(d, Focus::default()).suggestions;
    let ours = |id: &str| id.ends_with("-b") && !id.starts_with("wall-weight") && !id.starts_with("pdu-none");
    all.into_iter().map(|s| s.id).filter(|id| ours(id)).collect()
}

#[test]
fn there_is_one_of_each_size_and_all_of_them_hang() {
    let kinds: Vec<_> = RACK_KINDS.iter().filter(|k| bracket(&k.rack("")).is_some()).collect();
    assert_eq!(kinds.iter().map(|k| k.height).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6]);
    for kind in kinds {
        let rack = kind.rack("B");
        assert!(on_wall(&rack) && mounting::is_open(&rack) && !mounting::is_shut_behind(&rack));
        assert_eq!(rack.post_type, Some(PostType::BracketUp));
        assert_eq!((lift(&rack), bracket_length(&rack)), (1000., 500.));
    }
}

/// The drawing has the fronts over the gear as it hangs, and both are to scale.
#[test]
fn it_is_as_far_off_the_wall_as_its_units_and_reaches_as_far_down_as_its_gear() {
    for facing in Facing::ALL {
        let d = shop(facing);
        let rack = rack(&d);
        let area = hanging(rack).unwrap();
        let (width, height) = cabinet_size(rack);
        assert!(area.y > frame_height(rack) && (area.y + area.height - height).abs() < 1e-6);
        assert!((frame_height(rack) - 120. - 4. * UNIT_MM).abs() < 1e-6);
        let (along, across) =
            if facing.is_sideways() { (area.width, area.height) } else { (area.height, area.width) };
        assert_eq!((along, across), (500., 482.6));
        // Every front is over the wall it stands on, with U1 nearest to it.
        let y = |ru| slot_rect(rack, &Slot::new(ru, 1)).y;
        assert!(y(1) > y(2) && y(4) > 0. && y(1) + UNIT_MM < frame_height(rack));
        // That farthest from the wall comes last, and so is drawn in front.
        let units = hung(rack, &gear_in(&d));
        assert_eq!(units.iter().map(|u| u.device.as_str()).collect::<Vec<_>>(), ["ups", "sw", "panel"]);
        let depth = |r: Rect| if facing.is_sideways() { r.width } else { r.height };
        assert_eq!(units.iter().map(|u| depth(u.rect)).collect::<Vec<_>>(), [245., 290., 30.]);
        for unit in &units {
            let (r, f) = (unit.rect, unit.front);
            let at_edge = match facing {
                Facing::Up => (r.y - area.y).abs() < 1e-6 && f.y == r.y,
                Facing::Down => (r.y + r.height - area.y - area.height).abs() < 1e-6 && f.y > r.y,
                Facing::Left => (r.x - area.x).abs() < 1e-6 && f.x == r.x,
                Facing::Right => (r.x + r.width - area.x - area.width).abs() < 1e-6 && f.x > r.x,
            };
            assert!(at_edge && !unit.guessed && r.x >= 0. && r.x + r.width <= width, "{facing:?}");
        }
    }
}

#[test]
fn it_hangs_beside_the_others_over_one_floor() {
    let mut d = shop(Facing::Up);
    let low = |d: &Document| {
        let row = Row::new(&Fleet::new(d));
        let at = row.cabinets[0].rect;
        (row.height - at.y - at.height).round()
    };
    assert_eq!(low(&d), 1000.);
    d.racks.update("b", |r| r.floor_mm = Some(1234.));
    assert_eq!(low(&d), 1234.);
    assert_eq!(mounting::standing(rack(&d)), "On the wall, 1,234 mm above the floor, ports up");
}

/// Seen from the room, half-width gear is where it is in 3D.
#[test]
fn halves_are_on_the_side_they_hang_on() {
    for facing in Facing::ALL {
        let mut d = shop(facing);
        for (id, bay) in [("left", Bay::Left), ("right", Bay::Right)] {
            add(&mut d, id, "server-short", "b", 2);
            d.devices.update(id, |x| x.bay = Some(bay));
        }
        let room = Room::new(&d, None);
        let units = hung(rack(&d), &gear_in(&d));
        let flat = |id: &str| {
            let at = units.iter().find(|u| u.device == id.into()).unwrap().rect.center();
            // Down the drawing is down the wall.
            if facing.is_sideways() { -at.y } else { at.x }
        };
        let solid = |id: &str| {
            let unit = room.units.iter().find(|u| u.id == id.into()).unwrap();
            let at = room.racks[0].out(unit.body.middle());
            f64::from(if facing.is_sideways() { at.y } else { at.x })
        };
        let (flat, solid) = (flat("left") - flat("right"), solid("left") - solid("right"));
        assert!(flat.abs() > 200. && (flat - solid).abs() < 2., "{facing:?}: {flat} {solid}");
    }
}

#[test]
fn only_what_is_held_by_its_front_goes_in() {
    let mut d = shop(Facing::Up);
    let strip = gear("pdu").unwrap();
    let refused = mount_new(&mut d, strip, "b", &strip.slot(1, 4)).unwrap_err().to_string();
    assert!(refused.contains("no side rails"), "{refused}");
    let space = Space::in_document(&d, "b").unwrap();
    let rear = Slot { side: Side::Rear, ..Slot::new(2, 1) };
    assert_eq!(space.fit(&rear, None), Err(Blocked::NoRear { rack: "Counter".into() }));
    assert_eq!(space.fit(&Slot::new(2, 1), None), Ok(()));
    let landing = Load::of_gear(strip).land(&space, Side::Rear, 1);
    assert!(!landing.fits && landing.label == "Counter has no side rails", "{}", landing.label);
    let landing = Load::of_gear(gear("sw-8").unwrap()).land(&space, Side::Rear, 1);
    assert!(!landing.fits && landing.label.contains("front only"));
    // It moves, and goes to another rack, as from any rack.
    place(&mut d, "sw", "b", &Slot::new(2, 1)).unwrap();
    place(&mut d, "sw", "f", &Slot::new(5, 1)).unwrap();
    assert_eq!((resize_rack(&mut d, "b", 9), resize_rack(&mut d, "b", 1)), (Some(6), Some(4)));
}

#[test]
fn another_kind_keeps_the_gear_or_says_what_does_not_fit() {
    let mut d = Document::new("Test");
    d.racks.insert(Rack {
        id: "b".into(),
        floor_mm: Some(1400.),
        ..rack_kind("wall-12u").unwrap().rack("Office")
    });
    add(&mut d, "sw", "sw-24", "b", 3);
    let start = d.clone();
    // One press: as many units as a bracket has, and all of the gear.
    mounting::build(&mut d, "b", PostType::BracketDown).unwrap();
    assert_eq!((rack(&d).ru_height, rack(&d).depth_mm, rack(&d).floor_mm), (6, Some(500.), None));
    // It goes on pointing the way it did when only its size changes.
    assert_eq!(set_kind(&mut d, "b", rack_kind("bracket-2u").unwrap()), Ok(3), "as low as its gear allows");
    assert_eq!(bracket(rack(&d)), Some(Facing::Down));
    assert_eq!(set_kind(&mut d, "b", rack_kind("wall-9u").unwrap()), Ok(9));
    assert_eq!((rack(&d).depth_mm, bracket(rack(&d))), (Some(400.), None));
    assert_eq!(d.devices.get("sw"), start.devices.get("sw"));

    let mut d = start;
    add(&mut d, "high", "sw-24", "b", 9);
    add(&mut d, "behind", "sw-8", "b", 1);
    d.devices.update("behind", |x| x.side = Some(Face::Rear));
    add(&mut d, "strip", "pdu", "b", 1);
    let before = d.clone();
    for refused in [
        mounting::build(&mut d, "b", PostType::BracketUp).unwrap_err(),
        set_kind(&mut d, "b", rack_kind("bracket-6u").unwrap()).unwrap_err(),
    ] {
        let words = refused.to_string();
        for wanted in ["side rails: strip.", "the rear: behind.", "U6 or below: high.", "Nothing is changed"]
        {
            assert!(words.contains(wanted), "{words}");
        }
    }
    assert_eq!(d, before);
    assert_eq!(mounting::build(&mut d, "gone", PostType::Wall), Err(CannotBe::NoRack));

    // Down to the floor it becomes an open frame.
    let mut d = shop(Facing::Left);
    d.racks.update("b", |r| mounting::stand(r, false));
    assert_eq!((&rack(&d).post_type, rack(&d).depth_mm), (&Some(PostType::OpenFrame), Some(750.)));
}

#[test]
fn it_says_only_what_is_known_about_how_the_gear_hangs() {
    assert!(said(&shop(Facing::Up)).is_empty());
    let with = |facing, floor: Option<f64>, edit: &dyn Fn(&mut Device)| {
        let mut d = shop(facing);
        d.racks.update("b", |r| r.floor_mm = floor);
        d.devices.update("sw", |x| edit(x));
        said(&d)
    };
    let warm = |x: &mut Device| x.airflow = Some(Airflow::FrontToRear);
    // Its top is 500 mm up and it is 290 mm deep, so its fans are 210 mm over the floor.
    assert_eq!(with(Facing::Up, Some(0.), &warm), ["bracket-air-b"]);
    assert!(with(Facing::Up, Some(400.), &warm).is_empty());
    // Not known: which way it blows, how high it hangs, how deep it is.
    assert!(with(Facing::Up, Some(0.), &|_| {}).is_empty());
    assert!(with(Facing::Up, None, &warm).is_empty());
    let unknown =
        with(Facing::Up, Some(0.), &|x| (x.airflow, x.depth_mm) = (Some(Airflow::FrontToRear), None));
    assert_eq!(unknown, ["depth-unchecked-b"]);
    // Down, it is the other way round.
    assert_eq!(with(Facing::Down, Some(100.), &warm), ["bracket-reach-b"]);
    let back = |x: &mut Device| x.airflow = Some(Airflow::RearToFront);
    let mut both = with(Facing::Down, Some(100.), &back);
    both.retain(|id| id != "airflow-b");
    both.sort();
    assert_eq!(both, ["bracket-air-b", "bracket-reach-b"]);
    assert_eq!(with(Facing::Up, Some(1700.), &|_| {}), ["bracket-reach-b"]);
    assert!(with(Facing::Left, Some(1700.), &warm).is_empty());
    // Longer than the bracket, and so long that it meets the floor.
    assert_eq!(with(Facing::Up, None, &|x| x.depth_mm = Some(640.)), ["depth-b"]);
    let long = with(Facing::Up, Some(50.), &|x| x.depth_mm = Some(640.));
    assert!(long.contains(&"bracket-floor-b".to_owned()) && long.contains(&"depth-b".to_owned()));

    // From a file that puts gear where nothing holds it.
    let mut d = shop(Facing::Up);
    d.devices.update("sw", |x| x.side = Some(Face::Rear));
    assert!(said(&d).contains(&"bracket-loose-b".to_owned()));
    d.racks.update("b", |r| r.max_weight_kg = Some(10.));
    assert!(said(&d).contains(&"weight-cap-b".to_owned()));
}

#[test]
fn space_power_and_health_count_it_as_any_rack() {
    let mut d = shop(Facing::Up);
    let report = |d: &Document| analyse(d, Focus::default()).racks[0].clone();
    let budget = report(&d).budget;
    assert_eq!((budget.used, budget.height, budget.watts), (3, 4, 60.));
    let full = report(&d).health.parts[0].score;
    d.devices.update("sw", |x| x.depth_mm = Some(700.));
    assert!(report(&d).health.parts[0].score < full);
    // The missing strip goes in a free unit, as there are no side rails.
    let id = nexmap_rack::suggestions::add_strip(&mut d, &"b".into(), nexmap_rack::Feed::B).unwrap();
    assert_eq!(d.devices.get(id.as_str()).unwrap().ru, Some(2));
    assert!(nexmap_rack::suggestions::add_strip(&mut d, &"b".into(), nexmap_rack::Feed::A).is_none());
}

/// Looks at every port from the way it faces, and finds it.
#[test]
fn in_3d_the_ports_are_where_they_hang() {
    for facing in Facing::ALL {
        let d = shop(facing);
        let room = Room::new(&d, None);
        let rack = &room.racks[0];
        let (low, long) = (1000f32, 500f32);
        assert!((rack.bounds.max.z - rack.bounds.min.z - 4. * UNIT_MM as f32 - 20.).abs() < 1.);
        let way = match facing {
            Facing::Up => v3(0., 1., 0.2),
            Facing::Down => v3(0., -1., 0.2),
            Facing::Left => v3(-1., 0., 0.2),
            Facing::Right => v3(1., 0., 0.2),
        };
        for index in [0, 5, 23] {
            let at = room.port_in_room(&d, &port("sw", index)).unwrap();
            if facing == Facing::Up {
                assert!((at.y - low - long).abs() < 1.5, "{at:?}");
            }
            let eye = at + way * 700.;
            let shot = room.look_along(eye, (at - eye).unit(), None, false, None).unwrap();
            // A cable is not in the way: it has no body here.
            let Hit::Face { face, x, y } = shot.hit else { panic!("{facing:?} {index}: {:?}", shot.hit) };
            let face = &room.faces[face as usize];
            let at = nexmap_model::Point { x: x.into(), y: y.into() };
            let found = face.drawing.ports.iter().find(|p| p.rect.contains(at)).unwrap();
            assert_eq!(found.id, Id::from(format!("sw-{index}")));
        }
        // Cables begin and end at their ports, also those that leave for another rack.
        for (cord, cable) in room.cords.iter().zip(d.rack_cables.iter()) {
            for (point, end) in [(cord.points.first(), &cable.a_end), (cord.points.last(), &cable.b_end)] {
                let port = room.port_in_room(&d, end).unwrap();
                assert!((*point.unwrap() - port).length() < 0.1, "{facing:?}");
            }
            assert!(cord.points.iter().all(|p| p.y >= 0. && p.z > rack.bounds.min.z), "{facing:?}");
            // None goes through a unit.
            for pair in cord.points.windows(2) {
                let middle = pair[0].lerp(pair[1], 0.5);
                for unit in &room.units {
                    let own = room.racks[unit.rack as usize].upright(middle);
                    assert!(!unit.body.grown(-3.).holds(own), "{facing:?}: {} {middle:?}", unit.id);
                }
            }
        }
    }
}

/// Of two solids on one line of sight, the nearer is drawn later, whichever way it hangs.
#[test]
fn in_3d_nearer_things_cover_those_behind_them() {
    let camera = Camera::default();
    for facing in Facing::ALL {
        let room = Room::new(&shop(facing), None);
        let rack = &room.racks[0];
        let middle = rack.bounds.middle();
        let mut seen = 0;
        for turn in -3..=3 {
            for tilt in 0..4 {
                let camera =
                    Camera { target: middle, yaw: turn as f32 * 0.5, pitch: tilt as f32 * 0.4, ..camera };
                let camera = Camera { distance: 1500., ..camera };
                for i in 0..80 {
                    let aim = middle + v3((i % 9) as f32 * 60. - 240., (i / 9) as f32 * 55. - 230., 10.);
                    let (eye, along) = rack.sight(camera.eye(), (aim - camera.eye()).unit());
                    let mut hits = Vec::new();
                    rack.order.back_to_front(eye, &mut |thing| {
                        let far = match thing {
                            Thing::Block(b) => b.bounds.meets(eye, along),
                            Thing::Sheet(s) if s.faces(eye) => s.area.meets(eye, along),
                            _ => None,
                        };
                        hits.extend(far);
                    });
                    let Some(last) = hits.last() else { continue };
                    seen += 1;
                    let nearest = hits.iter().copied().fold(f32::INFINITY, f32::min);
                    assert!(last - nearest < 0.5 / along.z.abs().max(0.02), "{facing:?} {last} {nearest}");
                }
            }
        }
        assert!(seen > 800, "{seen}");
    }
}

#[test]
fn a_damaged_file_does_no_harm() {
    let mut d = shop(Facing::Right);
    for (height, depth, floor) in [(0, f64::NAN, f64::NAN), (i32::MAX, 1e12, -4.), (99, -1., f64::INFINITY)] {
        d.racks.update("b", |r| (r.ru_height, r.depth_mm, r.floor_mm) = (height, Some(depth), Some(floor)));
        d.devices.update("sw", |x| (x.ru, x.ru_span, x.depth_mm) = (Some(i32::MAX), Some(-3), Some(depth)));
        let (w, h) = cabinet_size(rack(&d));
        assert!(w.is_finite() && h.is_finite());
        assert!(hung(rack(&d), &gear_in(&d)).iter().all(|u| u.rect.width.is_finite()));
        assert!(Room::new(&d, None).bounds().unwrap().corners().iter().all(|c| c.length().is_finite()));
        analyse(&d, Focus::default());
    }
}

#[test]
fn the_example_is_cabled_and_opens_in_older_versions() {
    let mut d = Document::new("t");
    template("counter-bracket-5u").unwrap().add_to(&mut d).unwrap();
    assert!(d.racks.iter().all(|r| bracket(r) == Some(Facing::Up)));
    assert_eq!((d.devices.len(), d.rack_cables.len()), (4, 13));
    assert!(d.rack_cables.iter().all(|c| c.length_ft.is_some()));
    let text = nexmap_model::to_json(&d).unwrap();
    assert!(text.contains("\"minReader\": 8") && text.contains("\"wall-bracket-up\""));
}
