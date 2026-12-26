use nexmap_model::DeviceType::*;

use super::*;
use crate::testing::*;

fn spec(kind: PartKind, count: usize, connector: &str, pattern: &str) -> Spec {
    Spec { kind, count, connector: connector.into(), pattern: pattern.into(), ..Spec::default() }
}
fn supply() -> Spec {
    Spec { hot_swap: true, watts: Some(750.), ..spec(PartKind::Supply, 1, "C14 inlet", "PSU {n}") }
}
fn names(device: &Device, part: &Id) -> Vec<String> {
    device.ports_of(part).map(|p| p.name.clone()).collect()
}
fn server(span: i32) -> Device {
    racked("s", Server, 1, span)
}
fn point(x: f64, y: f64) -> Option<Point> {
    Some(Point { x, y })
}

/// No part lies on another or over the edge, and each port is in its part.
fn sound(device: &Device) {
    for side in [Side::Front, Side::Rear] {
        let ground = ground(device, side);
        let set = arrange(device, side);
        for (i, part) in set.parts.iter().enumerate() {
            let r = part.rect;
            assert!(r.x >= ground.x - 1e-6 && r.x + r.width <= ground.x + ground.width + 1e-6, "{r:?}");
            assert!(r.y >= ground.y - 1e-6 && r.y + r.height <= ground.y + ground.height + 1e-6, "{r:?}");
            assert!(set.parts[..i].iter().all(|o| !overlaps(&o.rect, &r)), "{device:?}");
        }
        let drawn = face(device, side, Detail::Full);
        let wanted = device.interfaces.iter().filter(|p| own_side(device, p) == side).count();
        assert_eq!(drawn.ports.len(), wanted, "every port is there to press");
        for part in &set.parts {
            for port in &part.ports {
                let at = drawn.ports.iter().find(|p| p.id == port.id).unwrap().rect;
                assert!(part.rect.contains(at.center()), "{} is not in its part", port.name);
            }
        }
    }
}

#[test]
fn a_server_is_built_up_on_its_back() {
    let mut device = server(1);
    let first = add(&mut device, &supply(), Side::Rear, None).unwrap();
    let second = add(&mut device, &Spec { first: 2, ..supply() }, Side::Rear, None).unwrap();
    let card = add(&mut device, &spec(PartKind::NetworkCard, 2, "SFP+", "nic{n}"), Side::Rear, None).unwrap();
    let mgmt = add(&mut device, &spec(PartKind::Management, 1, "RJ45", "iDRAC"), Side::Rear, None).unwrap();
    assert_eq!(names(&device, &first), ["PSU 1"]);
    assert_eq!(names(&device, &second), ["PSU 2"]);
    assert_eq!(names(&device, &card), ["nic1", "nic2"]);
    assert_eq!(names(&device, &mgmt), ["iDRAC"]);
    sound(&device);
    let at = |id: &Id| device.part(id.as_str()).unwrap().x.unwrap();
    assert!(at(&second) < at(&first) && at(&card) < at(&second), "supplies are at the right");
    assert!(device.interfaces.iter().all(|p| p.side == Some(Face::Rear)));
    assert_eq!(redundancy_words(&device), "Runs on any one of 2 supplies");
}

#[test]
fn a_part_moves_with_its_ports_and_never_onto_another() {
    let mut device = server(1);
    let a = add(&mut device, &spec(PartKind::Ports, 4, "RJ45", "eth{n}"), Side::Rear, None).unwrap();
    let b = add(&mut device, &supply(), Side::Rear, None).unwrap();
    let there = device.part(b.as_str()).unwrap().clone();
    move_to(&mut device, &a, Side::Rear, Point { x: there.x.unwrap(), y: 0. }).unwrap();
    sound(&device);
    move_to(&mut device, &a, Side::Front, Point { x: 100., y: 0. }).unwrap();
    assert!(device.ports_of(&a).all(|p| p.side.is_none()));
    sound(&device);
    // Points that no hand could mean.
    for odd in [f64::NAN, f64::INFINITY, -1e300] {
        let _ = move_to(&mut device, &a, Side::Rear, Point { x: odd, y: odd });
        sound(&device);
    }
    assert_eq!(move_to(&mut device, &"gone".into(), Side::Rear, Point::default()), Err(PartError::Gone));
}

#[test]
fn a_full_side_takes_no_more_and_says_so() {
    let mut device = server(1);
    let mut count = 0;
    let why = loop {
        match add(&mut device, &supply(), Side::Rear, None) {
            Ok(_) => count += 1,
            Err(why) => break why,
        }
        assert!(count < 20);
    };
    assert_eq!((count, why), (5, PartError::NoRoom));
    let mut tall = server(4);
    for _ in 0..MOST_SUPPLIES {
        add(&mut tall, &supply(), Side::Rear, None).unwrap();
    }
    assert_eq!(add(&mut tall, &supply(), Side::Rear, None), Err(PartError::TooManySupplies));
    let many = spec(PartKind::Ports, MAX_PORTS + 1, "RJ45", "{n}");
    assert_eq!(add(&mut tall, &many, Side::Rear, None), Err(PartError::TooManyPorts));
    sound(&tall);
}

#[test]
fn the_ports_a_device_has_become_parts_where_they_are() {
    let mut device = plain(crate::catalogue::gear("sw-48-up").unwrap());
    let before = face(&device, Side::Front, Detail::Full);
    let ids: Vec<Id> = device.interfaces.iter().map(|p| p.id.clone()).collect();
    adopt(&mut device);
    assert_eq!(ids, device.interfaces.iter().map(|p| p.id.clone()).collect::<Vec<_>>());
    assert_eq!(device.parts.len(), 2);
    assert_eq!(device.parts[0].pattern.as_deref(), Some("Gi1/0/{n}"));
    sound(&device);
    let after = face(&device, Side::Front, Detail::Full);
    for port in &before.ports {
        let now = after.ports.iter().find(|p| p.id == port.id).unwrap();
        assert!((now.rect.center().x - port.rect.center().x).abs() < 45., "{port:?} {now:?}");
    }
    let again = device.clone();
    adopt(&mut device);
    assert_eq!(device, again, "once is enough");
}

/// A unit as versions before parts made it: a list of ports, and no back.
fn plain(gear: &crate::catalogue::Gear) -> Device {
    let mut device = gear.device("x", "l".into());
    device.parts.clear();
    device.interfaces.truncate(gear.ports);
    for port in &mut device.interfaces {
        (port.part_id, port.side) = (None, None);
    }
    device
}

/// Whatever is in the library can be opened, and nothing is lost.
#[test]
fn any_gear_can_be_taken_apart() {
    for gear in &crate::catalogue::GEAR {
        let mut device = plain(gear);
        let count = device.interfaces.len();
        adopt(&mut device);
        assert!(device.interfaces.iter().all(|p| p.part_id.is_some()), "{}", gear.key);
        for side in [Side::Front, Side::Rear] {
            let drawn = face(&device, side, Detail::Full).ports.len();
            assert_eq!(drawn, if side == Side::Front { count } else { 0 }, "{}", gear.key);
        }
    }
}

#[test]
fn ports_are_renamed_counted_and_copied() {
    let mut device = server(1);
    let part = add(&mut device, &spec(PartKind::Ports, 4, "RJ45", "eth{n}"), Side::Rear, None).unwrap();
    renumber(&mut device, &part, "Gi1/0/{n}", 5);
    assert_eq!(names(&device, &part), ["Gi1/0/5", "Gi1/0/6", "Gi1/0/7", "Gi1/0/8"]);
    assert_eq!(set_count(&mut device, &part, 6), Ok(vec![]));
    assert_eq!(names(&device, &part)[4..], ["Gi1/0/9", "Gi1/0/10"]);
    assert!(device.ports_of(&part).all(|p| p.kind.as_deref() == Some("RJ45")));
    let going = set_count(&mut device, &part, 4).unwrap();
    assert_eq!((going.len(), names(&device, &part).len()), (2, 6), "they go when somebody says so");
    let copy = duplicate(&mut device, &part).unwrap();
    assert_eq!(names(&device, &copy)[0], "Gi1/0/11");
    let psu = add(&mut device, &Spec { name: "PSU 1".into(), ..supply() }, Side::Rear, None).unwrap();
    device.parts.iter_mut().find(|p| p.id == psu).unwrap().feed = Some(PowerFeed::A);
    let second = duplicate(&mut device, &psu).unwrap();
    let second = device.part(second.as_str()).unwrap();
    assert_eq!((second.name.as_deref(), &second.feed), (Some("PSU 2"), &Some(PowerFeed::B)));
    assert_eq!(names(&device, &second.id), ["PSU 2"]);
    sound(&device);
}

#[test]
fn a_port_moves_to_another_part_or_stands_alone() {
    let mut device = server(1);
    let a = add(&mut device, &spec(PartKind::Ports, 3, "RJ45", "a{n}"), Side::Rear, None).unwrap();
    let b = add(&mut device, &spec(PartKind::Ports, 1, "RJ45", "b"), Side::Rear, None).unwrap();
    let port =
        |device: &Device, name: &str| device.interfaces.iter().find(|p| p.name == name).unwrap().id.clone();
    let last = port(&device, "a3");
    move_port(&mut device, &last, &a, 0).unwrap();
    assert_eq!(names(&device, &a), ["a3", "a1", "a2"]);
    let lone = port(&device, "b");
    move_port(&mut device, &lone, &a, 1).unwrap();
    assert_eq!(names(&device, &a), ["a3", "b", "a1", "a2"]);
    assert!(device.part(b.as_str()).is_none(), "a block without ports is nothing");
    let own = set_apart(&mut device, &lone, Side::Front, Point { x: 200., y: 5. }).unwrap();
    assert_eq!(names(&device, &own), ["b"]);
    sound(&device);
}

#[test]
fn taking_a_part_out_says_which_cables_go() {
    let mut device = server(1);
    let nic = add(&mut device, &spec(PartKind::NetworkCard, 2, "RJ45", "nic{n}"), Side::Rear, None).unwrap();
    let ports: Vec<Id> = device.ports_of(&nic).map(|p| p.id.clone()).collect();
    let lead = cable("c", ("s", ports[0].as_str()), ("sw", "sw-0"));
    let mut doc = document([rack("r1", 9)], [device, with_ports(racked("sw", Switch, 3, 1), 1)], [lead]);
    let mut link = link("l", "s", "sw");
    (link.source_iface_id, link.source_interface) = (Some(ports[0].clone()), Some("nic1".into()));
    doc.links.insert(link);
    assert_eq!(cables_on(&doc, &"s".into(), &ports.iter().cloned().collect()), 1);
    assert_eq!(remove(&mut doc, &"s".into(), &nic, true), 1);
    let left = doc.devices.get("s").unwrap();
    assert!(left.interfaces.is_empty() && left.parts[0].is_empty());
    assert_eq!(doc.links.get("l").unwrap().source_interface.as_deref(), Some("nic1"));
    assert_eq!(doc.links.get("l").unwrap().source_iface_id, None);
    sound(left);
    let bay = left.parts[0].clone();
    doc.devices
        .update("s", |d| fill_bay(d, &nic, &spec(PartKind::NetworkCard, 4, "RJ45", "p{n}")))
        .unwrap()
        .unwrap();
    let now = &doc.devices.get("s").unwrap().parts[0];
    assert_eq!((now.x, now.y, now.is_empty()), (bay.x, bay.y, false));
}

#[test]
fn a_layout_given_to_others_unplugs_nothing() {
    let mut model = server(1);
    add(&mut model, &spec(PartKind::Ports, 2, "RJ45", "eth{n}"), Side::Rear, None).unwrap();
    add(&mut model, &supply(), Side::Rear, None).unwrap();
    add(&mut model, &Spec { first: 2, ..supply() }, Side::Rear, None).unwrap();
    let layout = PortLayout::of(&model, "Ours");
    let mut old = racked("t", Server, 3, 1);
    old.interfaces = vec![
        Interface { name: "ETH1".into(), ip: Some("192.0.2.4".into()), ..port("t-a") },
        Interface { name: "serial9".into(), ..port("t-b") },
        Interface { name: "spare".into(), ..port("t-c") },
    ];
    let cables = [cable("1", ("t", "t-a"), ("sw", "sw-0")), cable("2", ("t", "t-b"), ("sw", "sw-1"))];
    let mut doc = document([rack("r1", 9)], [old, with_ports(racked("sw", Switch, 5, 1), 2)], cables);
    assert_eq!(give(&mut doc, &["t".into(), "gone".into()], &layout), Given { devices: 1, kept: 1 });
    let given = doc.devices.get("t").unwrap();
    let same = given.interface("t-a").unwrap();
    assert_eq!(
        (same.name.as_str(), same.ip.as_deref(), same.kind.as_deref()),
        ("eth1", Some("192.0.2.4"), Some("RJ45"))
    );
    assert!(given.interface("t-b").is_some() && given.interface("t-c").is_none());
    assert_eq!(doc.rack_cables.len(), 2);
    assert_eq!(crate::cabling::remove_dangling(&mut doc), 0);
    let given = doc.devices.get("t").unwrap();
    assert_eq!(supplies_of(given).iter().map(|s| s.feed).collect::<Vec<_>>(), [Feed::A, Feed::B]);
    sound(given);
}

/// Hands and files do odd things. Nothing panics, overlaps or is lost.
#[test]
fn any_row_of_changes_leaves_a_sound_device() {
    let mut dice = Dice(7);
    for round in 0..60 {
        let mut device = racked("d", [Server, Switch, Generic][round % 3].clone(), 1, [1, 2, 4][round % 3]);
        device.mount = (round % 7 == 0).then_some(nexmap_model::Mount::Rail);
        for _ in 0..25 {
            let parts: Vec<Id> = device.parts.iter().map(|p| p.id.clone()).collect();
            let part = parts.get(dice.below(parts.len().max(1))).cloned().unwrap_or_default();
            let ports: Vec<Id> = device.interfaces.iter().map(|p| p.id.clone()).collect();
            let port = ports.get(dice.below(ports.len().max(1))).cloned().unwrap_or_default();
            let side = if dice.one_in(2) { Side::Front } else { Side::Rear };
            let at = Point { x: dice.below(500) as f64 - 10., y: dice.below(200) as f64 - 10. };
            let kind = PartKind::ALL[dice.below(PartKind::ALL.len())].clone();
            let connector = ["RJ45", "SFP+", "QSFP28", "C14 inlet", "Console DB9", "USB", ""][dice.below(7)];
            let _ = match dice.below(8) {
                0..=2 => add(
                    &mut device,
                    &spec(kind, dice.below(30), connector, "p{n}"),
                    side,
                    point(at.x, at.y).filter(|_| round % 2 == 0),
                )
                .map(drop),
                3 => move_to(&mut device, &part, side, at),
                4 => duplicate(&mut device, &part).map(drop),
                5 => move_port(&mut device, &port, &part, dice.below(9)),
                6 => set_apart(&mut device, &port, side, at).map(drop),
                _ => set_count(&mut device, &part, dice.below(60)).map(drop),
            };
            sound(&device);
        }
    }
}

#[test]
fn a_damaged_file_is_drawn_as_well_as_it_can_be() {
    let mut device = with_ports(server(1), 40);
    for i in 0..200 {
        let mut part = DevicePart::new(PartKind::Ports);
        (part.id, part.x, part.y) = (format!("p{i}").into(), Some(f64::MAX), Some(-1.));
        device.parts.push(part);
    }
    for (i, port) in device.interfaces.iter_mut().enumerate() {
        port.part_id = Some(format!("p{}", i * 9).into());
    }
    let drawn = face(&device, Side::Front, Detail::Full);
    assert_eq!(drawn.ports.len(), 40);
}

#[test]
fn a_second_supply_goes_on_the_other_feed_and_the_first_stays_where_it_is() {
    let ready = crate::layouts::ready_part("psu").unwrap();
    for (was, feeds) in [
        (None, [Feed::A, Feed::B]),
        (Some(PowerFeed::A), [Feed::A, Feed::B]),
        (Some(PowerFeed::B), [Feed::B, Feed::A]),
    ] {
        let mut copied = Device { power_feed: was, ..racked("s", Server, 1, 1) };
        let first = crate::layouts::add_ready(&mut copied, ready, Side::Rear, None).unwrap();
        let mut added = copied.clone();
        crate::layouts::add_ready(&mut added, ready, Side::Rear, None).unwrap();
        duplicate(&mut copied, &first).unwrap();
        for device in [copied, added] {
            assert_eq!(supplies_of(&device).iter().map(|s| s.feed).collect::<Vec<_>>(), feeds);
            assert_eq!(supplies_of(&device)[0].part.id, first);
        }
    }
}

#[test]
fn whoever_puts_a_device_together_sees_only_what_is_there() {
    use crate::faceplate::{Detail, Light, Material, face, face_as_built};
    let bare = server(1);
    let handles = |f: crate::faceplate::Faceplate| {
        (
            f.parts.iter().filter(|p| p.material == Material::Handle).count(),
            f.leds.iter().filter(|l| l.light == Light::Power).count(),
        )
    };
    assert_eq!(handles(face(&bare, Side::Rear, Detail::Full)), (2, 2), "a rack shows the usual two supplies");
    assert_eq!(handles(face_as_built(&bare, Side::Rear)), (0, 0), "none of them can be pressed");
    let mut built = bare;
    crate::layouts::add_ready(&mut built, crate::layouts::ready_part("psu").unwrap(), Side::Rear, None)
        .unwrap();
    assert_eq!((built.interfaces.len(), port_count(&built.parts, &built.interfaces)), (1, 0));
}
