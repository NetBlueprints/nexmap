//! Made-up floors for tests, pictures and timings. Nothing in them is of anybody.

use nexmap_model::{
    Device, DeviceType, Document, FloorPlan, Id, Location, LocationKind, Point, Rack, RoomOutline, Spot,
    SpotThing,
};

fn points(all: &[(f64, f64)]) -> Vec<Point> {
    all.iter().map(|(x, y)| Point { x: *x, y: *y }).collect()
}

fn place(doc: &mut Document, id: &str, name: &str, kind: LocationKind, parent: Option<&str>) {
    let place = Location::new(name, kind);
    doc.locations.insert(Location { id: id.into(), parent_id: parent.map(Into::into), ..place });
}

/// A device, by an id, at a place.
fn device(doc: &mut Document, id: &str, name: &str, kind: DeviceType, at: Option<&str>) {
    let layer = doc.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();
    let device = Device::new(kind, 0., 0., layer);
    let location_id = at.map(Into::into);
    doc.devices.insert(Device { id: id.into(), name: name.into(), location_id, ..device });
}

/// One floor of an office, 20 by 13 metres, with a unit of one centimetre. The ids are the
/// same every time. `spare`, a camera, and all of the meeting room are not placed yet.
pub fn office() -> Document {
    let mut doc = Document::new("Harbour office");
    let d = &mut doc;
    place(d, "site", "Harbour", LocationKind::Site, None);
    place(d, "building", "North wing", LocationKind::Building, Some("site"));
    place(d, "ground", "Ground floor", LocationKind::Floor, Some("building"));
    place(d, "upper", "First floor", LocationKind::Floor, Some("building"));
    for (id, name) in [
        ("reception", "Reception"),
        ("office", "Open office"),
        ("meeting", "Meeting room"),
        ("server", "Server room"),
        ("kitchen", "Kitchen"),
    ] {
        place(d, id, name, LocationKind::Room, Some("ground"));
    }
    place(d, "archive", "Archive", LocationKind::Room, Some("upper"));

    let plan = FloorPlan::new(Some("ground".into()), 2000., 1300.);
    d.floor_plans.insert(FloorPlan {
        id: "plan".into(),
        metres_per_unit: Some(0.01),
        north: Some(20.),
        order: Some(0.),
        ..plan
    });
    let rooms: [(&str, &[(f64, f64)]); 5] = [
        ("reception", &[(60., 760.), (640., 760.), (640., 1240.), (60., 1240.)]),
        // It goes round the meeting room.
        ("office", &[(60., 60.), (1420., 60.), (1420., 760.), (900., 760.), (900., 420.), (60., 420.)]),
        ("meeting", &[(60., 420.), (900., 420.), (900., 760.), (60., 760.)]),
        ("server", &[(1420., 60.), (1940., 60.), (1940., 560.), (1420., 560.)]),
        ("kitchen", &[(1420., 760.), (1940., 760.), (1940., 1240.), (1420., 1240.)]),
    ];
    for (room, corners) in rooms {
        let outline = RoomOutline::new("plan".into(), Some(room.into()), points(corners));
        d.room_outlines.insert(RoomOutline { id: format!("outline-{room}").into(), ..outline });
    }

    for (id, name, x) in [("rack-1", "Rack 1", 1540.), ("rack-2", "Rack 2", 1660.)] {
        d.racks.insert(Rack { id: id.into(), location_id: Some("server".into()), ..Rack::new(name, 42) });
        let spot = Spot::new("plan".into(), SpotThing::rack(id.into()), Point { x, y: 260. });
        d.spots.insert(Spot { id: format!("spot-{id}").into(), ..spot });
    }
    device(d, "switch", "Switch 1", DeviceType::Switch, None);
    d.devices.update("switch", |s| {
        (s.rack_id, s.ru, s.ru_span) = (Some("rack-1".into()), Some(20), Some(1));
        s.management_ip = Some("192.0.2.2".into());
    });
    let standing = [
        ("ap", "AP 1", DeviceType::AccessPoint, "office", (740., 240.), 0.),
        ("camera", "Camera 1", DeviceType::Camera, "reception", (110., 810.), 315.),
        ("desk-1", "Desk 1", DeviceType::EndUser, "office", (200., 140.), 0.),
        ("desk-2", "Desk 2", DeviceType::EndUser, "office", (380., 140.), 0.),
        ("desk-3", "Desk 3", DeviceType::EndUser, "office", (1080., 560.), 90.),
        ("phone", "Front desk phone", DeviceType::IpPhone, "reception", (360., 1040.), 0.),
        ("printer", "Printer", DeviceType::Printer, "office", (1260., 180.), 270.),
        ("door", "Main door", DeviceType::DoorController, "reception", (560., 1180.), 0.),
        ("sensor", "Fridge sensor", DeviceType::Sensor, "kitchen", (1760., 1000.), 0.),
    ];
    for (id, name, kind, room, (x, y), turn) in standing {
        device(d, id, name, kind, Some(room));
        let spot = Spot::new("plan".into(), SpotThing::device(id.into()), Point { x, y });
        let turn = Some(turn).filter(|t| *t > 0.);
        d.spots.insert(Spot { id: format!("spot-{id}").into(), turn, ..spot });
    }
    for (id, name, kind) in [
        ("screen", "Wall screen", DeviceType::Tv),
        ("speaker", "Conference phone", DeviceType::ConferenceUnit),
        ("tablet", "Room tablet", DeviceType::Mobile),
        ("camera-2", "Camera 2", DeviceType::Camera),
    ] {
        device(d, id, name, kind, Some("meeting"));
    }
    device(d, "spare", "Camera 3", DeviceType::Camera, None);
    device(d, "line", "Internet", DeviceType::Isp, None);
    doc
}

/// Five floors of 60 rooms each, with 2,000 devices standing in them.
pub fn large() -> Document {
    let mut doc = Document::new("Large");
    let d = &mut doc;
    let kinds = [DeviceType::Camera, DeviceType::EndUser, DeviceType::IpPhone, DeviceType::AccessPoint];
    place(d, "site", "Site", LocationKind::Site, None);
    for floor in 0..5 {
        let level = format!("floor-{floor}");
        place(d, &level, &format!("Floor {}", floor + 1), LocationKind::Floor, Some("site"));
        let plan: Id = format!("plan-{floor}").into();
        let own = FloorPlan::new(Some(level.as_str().into()), 6000., 3600.);
        let order = Some(f64::from(floor));
        d.floor_plans.insert(FloorPlan { id: plan.clone(), metres_per_unit: Some(0.01), order, ..own });
        for n in 0..60 {
            let room = format!("room-{floor}-{n}");
            let (x, y) = (f64::from(n % 10) * 600., f64::from(n / 10) * 600.);
            place(d, &room, &format!("Room {}.{:02}", floor + 1, n + 1), LocationKind::Room, Some(&level));
            // Eight corners, as rooms have niches.
            let corners = [
                (0., 0.),
                (560., 0.),
                (560., 200.),
                (520., 200.),
                (520., 300.),
                (560., 300.),
                (560., 560.),
                (0., 560.),
            ];
            let corners: Vec<Point> = corners.iter().map(|(a, b)| Point { x: x + a, y: y + b }).collect();
            d.room_outlines.insert(RoomOutline::new(plan.clone(), Some(room.as_str().into()), corners));
        }
        for n in 0..400u32 {
            let (id, room) = (format!("device-{floor}-{n}"), n % 60);
            let kind = kinds[n as usize % kinds.len()].clone();
            device(
                d,
                &id,
                &format!("Device {}", floor * 400 + n as i32),
                kind,
                Some(&format!("room-{floor}-{room}")),
            );
            let (x, y) = (f64::from(room % 10) * 600., f64::from(room / 10) * 600.);
            let (a, b) = (f64::from(n / 60 % 3) * 150. + 80., f64::from(n / 180) * 150. + 80.);
            d.spots.insert(Spot::new(
                plan.clone(),
                SpotThing::device(id.as_str().into()),
                Point { x: x + a, y: y + b },
            ));
        }
    }
    doc
}
