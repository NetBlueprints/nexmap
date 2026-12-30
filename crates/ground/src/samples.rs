//! Made-up floors for tests, pictures and timings. Nothing in them is of anybody.

use std::fmt::Write as _;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use nexmap_model::{
    Device, DeviceType, Document, FloorPlan, Id, Interface, Link, Location, LocationKind, PlanPicture, Point,
    PortRef, Rack, RackCable, Rect, RoomOutline, Spot, SpotThing,
};

use crate::{picture, plans};

pub(crate) fn points(all: &[(f64, f64)]) -> Vec<Point> {
    all.iter().map(|(x, y)| Point { x: *x, y: *y }).collect()
}

pub(crate) fn place(doc: &mut Document, id: &str, name: &str, kind: LocationKind, parent: Option<&str>) {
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
    d.devices.update("tablet", |t| t.look = Some("tablet".into()));
    device(d, "spare", "Camera 3", DeviceType::Camera, None);
    device(d, "line", "Internet", DeviceType::Isp, None);
    doc
}

/// The office with some of its cables: one desk through a panel to the switch, a printer to a port of
/// the panel that leads no further, and two devices that only the diagram joins.
pub fn cabled() -> Document {
    let mut doc = office();
    let d = &mut doc;
    let ports = |n: usize, named: &str, id: &str| -> Vec<Interface> {
        (1..=n)
            .map(|i| Interface { id: format!("{id}-{i}").into(), ..Interface::new(format!("{named}{i}")) })
            .collect()
    };
    d.devices.update("switch", |s| s.interfaces = ports(12, "", "sw"));
    device(d, "panel", "Panel A", DeviceType::PatchPanel, None);
    d.devices.update("panel", |p| {
        (p.rack_id, p.ru, p.ru_span) = (Some("rack-1".into()), Some(22), Some(1));
        p.interfaces = [ports(4, "", "front"), ports(4, "", "back")].concat();
        // The second is not wired through.
        for (a, b) in [("front-1", "back-1"), ("front-3", "back-3")] {
            for port in &mut p.interfaces {
                if port.id.as_str() == a {
                    port.through_to = Some(b.into());
                } else if port.id.as_str() == b {
                    port.through_to = Some(a.into());
                }
            }
        }
    });
    for id in ["desk-1", "printer", "camera"] {
        let own = Interface { id: format!("{id}-lan").into(), ..Interface::new("LAN") };
        d.devices.update(id, |d| d.interfaces = vec![own]);
    }
    let end = |device: &str, port: &str| PortRef { device_id: device.into(), iface_id: port.into() };
    for (a, b) in [
        (end("desk-1", "desk-1-lan"), end("panel", "back-1")),
        (end("panel", "front-1"), end("switch", "sw-7")),
        (end("printer", "printer-lan"), end("panel", "back-2")),
    ] {
        d.rack_cables.insert(RackCable::new(a, b, "#3b82f6"));
    }
    let layer = d.layers.at(0).map(|l| l.id.clone()).unwrap_or_default();
    for (id, port) in [("desk-1", None), ("ap", None), ("camera", Some("sw-9"))] {
        let link = Link::new("switch".into(), id.into(), layer.clone());
        d.links.insert(Link { source_iface_id: port.map(Into::into), ..link });
    }
    let link = Link::new("ap".into(), "tablet".into(), layer);
    d.links.insert(Link { link_type: Some("Wi-Fi".into()), ..link });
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

/// How large the page that an architect would hand over is, in hundredths of a millimetre: A3.
const PAPER: (f64, f64) = (42000., 29700.);

/// The drawing of a floor as it would be on paper, 1:50, as an SVG. Walls, doors, windows,
/// lengths, a grid and a box with what it is, all drawn by us.
pub fn page(doc: &Document, plan: &str, title: &str) -> String {
    let mut inside = String::new();
    // Two rows of tables and a kitchen.
    for (x, y) in
        (0..5).flat_map(|n| [(150. + 160. * f64::from(n), 190.), (150. + 160. * f64::from(n), 325.)])
    {
        inside += &table(x, y);
    }
    inside +=
        r##"<path d="M1500 1210h440v-60h-440zM1560 1210v-60M1640 1210v-60M1720 1210v-60" stroke="#777"/>"##;
    page_with(doc, plan, title, &inside)
}

/// A table with a chair, seen from above.
pub(crate) fn table(x: f64, y: f64) -> String {
    let (cx, cy) = (x + 70., y + 92.);
    format!(
        r##"<rect x="{x}" y="{y}" width="140" height="70" stroke="#777"/><circle cx="{cx}" cy="{cy}" r="20" stroke="#777"/>"##
    )
}

/// The same with other things in its rooms.
pub(crate) fn page_with(doc: &Document, plan: &str, title: &str, inside: &str) -> String {
    // A centimetre of the building is a fifth of a millimetre of paper.
    let mut out =
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="420mm" height="297mm" viewBox="0 0 2100 1485"><rect width="2100" height="1485" fill="#fff"/><defs><pattern id="h" width="9" height="9" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><path d="M0 0V9" stroke="#999" stroke-width="1"/></pattern></defs><g font-family="sans-serif" fill="none" stroke="#111" stroke-width="1.5"><rect x="15" y="15" width="2070" height="1455" stroke-width="3"/>"##.to_owned();
    let mut add = |text: String| {
        let _ = write!(out, "{text}");
    };
    // The grid of the columns, with a letter each.
    for (n, x) in (0..6).map(|n| (n, 110. + 376. * f64::from(n))) {
        let letter = char::from(b'A' + n as u8);
        add(format!(
            r##"<path d="M{x} 62V1330" stroke="#888" stroke-width="0.8" stroke-dasharray="24 6 4 6"/><circle cx="{x}" cy="42" r="16" stroke="#555"/><text x="{x}" y="48" font-size="17" text-anchor="middle" stroke="none" fill="#333">{letter}</text>"##
        ));
    }
    let outlines: Vec<_> = doc.room_outlines.iter().filter(|o| o.floor_plan_id.as_str() == plan).collect();
    let path = |corners: &[Point]| {
        let dots: Vec<_> = corners.iter().map(|p| format!("{} {}", p.x + 50., p.y + 50.)).collect();
        format!("M{}Z", dots.join("L"))
    };
    // A wall is a dark line with a hatched middle. The outer one goes round all of it.
    let outer = points(&[(60., 60.), (1940., 60.), (1940., 1240.), (60., 1240.)]);
    let walls: Vec<_> = outlines.iter().map(|o| path(&o.corners)).chain([path(&outer)]).collect();
    for (colour, wide) in [("#111", 15), ("#fff", 12), ("url(#h)", 12)] {
        let d = walls.concat();
        add(format!(r##"<path d="{d}" stroke="{colour}" stroke-width="{wide}"/>"##));
    }
    for (n, room) in outlines.iter().enumerate() {
        let (Some(a), Some(b)) = (room.corners.first(), room.corners.get(1)) else { continue };
        let (x, y, wide) = (a.x + 50., a.y + 50., b.x - a.x);
        // Windows in the upper wall, a door near its left end, and the number of the room.
        if a.y < 100. {
            for w in 0..(wide / 230.) as i32 {
                let x = x + 60. + f64::from(w) * 220.;
                add(format!(
                    r##"<path d="M{x} {0}H{1}M{x} {y}H{1}M{x} {2}H{1}" stroke-width="1.2"/><path d="M{x} {y}H{1}" stroke="#fff" stroke-width="8"/><path d="M{x} {y}H{1}" stroke-width="1"/>"##,
                    y - 6.,
                    x + 120.,
                    y + 6.
                ));
            }
        } else {
            let x = x + wide - 150.;
            add(format!(
                r##"<path d="M{x} {y}h90" stroke="#fff" stroke-width="17"/><path d="M{x} {y}v90a90 90 0 0 0 90 -90"/>"##
            ));
        }
        let (tx, ty) = (x + 45., y + 42.);
        add(format!(
            r##"<text x="{tx}" y="{ty}" font-size="20" text-anchor="middle" stroke="none" fill="#222">0.{:02}</text><path d="M{x} {1}h{wide}M{x} {2}v16M{3} {2}v16" stroke="#a33" stroke-width="0.9"/><text x="{4}" y="{5}" font-size="13" text-anchor="middle" stroke="none" fill="#a33">{6:.2}</text>"##,
            n + 1,
            y + 64.,
            y + 56.,
            x + wide,
            x + wide / 2.,
            y + 60.,
            wide / 100.
        ));
    }
    add(inside.into());
    add(r##"<path d="M1500 1345h585v125h-585zM1500 1385h585M1800 1385v85" stroke-width="2"/>"##.into());
    add(format!(
        r##"<g stroke="none" fill="#111"><text x="1515" y="1373" font-size="22">{title}</text><text x="1515" y="1430" font-size="17">Scale 1:50</text><text x="1815" y="1430" font-size="17">A3</text></g></g></svg>"##
    ));
    out
}

/// The office with the drawing of its ground floor under it, exactly where the rooms are.
pub fn drawn() -> Document {
    let mut doc = office();
    let page = page(&doc, "plan", "Ground floor");
    lay_under(&mut doc, &page);
    doc
}

/// Puts the page under the floor `plan`, exactly where its rooms are.
pub(crate) fn lay_under(doc: &mut Document, svg: &str) {
    let href = format!("data:image/svg+xml;base64,{}", STANDARD.encode(svg));
    if let Some(page) = picture::keep(&href, PAPER.0, PAPER.1) {
        doc.add_picture(&page);
        let lies = PlanPicture { x: -50., y: -50., scale: 0.05, ..PlanPicture::new(page.id) };
        doc.floor_plans.update("plan", |p| p.picture = Some(lies));
        let _ = plans::crop(doc, &"plan".into(), Rect { x: -50., y: -50., width: 2100., height: 1485. });
    }
}

/// The office to try things in: with its plan and its cables, and a kitchen nobody has drawn yet.
pub fn to_try() -> Document {
    let mut doc = cabled();
    let page = page(&doc, "plan", "Ground floor");
    lay_under(&mut doc, &page);
    doc.room_outlines.remove("outline-kitchen");
    doc
}
