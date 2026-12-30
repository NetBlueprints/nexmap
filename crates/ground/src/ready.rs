//! The floor of an example that a person can begin with. It is drawn by us, and nothing in it is of
//! anybody.

use nexmap_model::{Document, FloorPlan, LocationKind, Point, RoomOutline, Spot, SpotThing};

use crate::samples::{lay_under, page_with, place, points, table};

/// Its id, its name and its corners.
type Room = (&'static str, &'static str, &'static [(f64, f64)]);

/// Whether there is a floor for an example.
pub fn has(key: &str) -> bool {
    key == "small-office"
}

/// Gives the example a building with one floor and its plan, and puts its devices where they are.
/// What people carry about waits to be placed. Another example stays as it is.
pub fn add_floor(key: &str, doc: &mut Document) {
    if !has(key) || !doc.floor_plans.is_empty() {
        return;
    }
    place(doc, "building", "Office building", LocationKind::Building, None);
    place(doc, "ground", "Ground floor", LocationKind::Floor, Some("building"));
    let rooms: [Room; 5] = [
        ("office", "Open office", &[(60., 60.), (1160., 60.), (1160., 700.), (60., 700.)]),
        ("meeting", "Meeting room", &[(1160., 60.), (1940., 60.), (1940., 700.), (1160., 700.)]),
        ("reception", "Reception", &[(60., 700.), (760., 700.), (760., 1240.), (60., 1240.)]),
        ("kitchen", "Kitchen", &[(760., 700.), (1360., 700.), (1360., 1240.), (760., 1240.)]),
        ("server", "Server room", &[(1360., 700.), (1940., 700.), (1940., 1240.), (1360., 1240.)]),
    ];
    let plan = FloorPlan::new(Some("ground".into()), 2000., 1300.);
    doc.floor_plans.insert(FloorPlan { id: "plan".into(), metres_per_unit: Some(0.01), ..plan });
    for (id, name, corners) in rooms {
        place(doc, id, name, LocationKind::Room, Some("ground"));
        let outline = RoomOutline::new("plan".into(), Some(id.into()), points(corners));
        doc.room_outlines.insert(RoomOutline { id: format!("outline-{id}").into(), ..outline });
    }
    let things = [
        ("FW-1", "server", Some((1520., 860.))),
        ("SW-1", "server", Some((1680., 860.))),
        ("File store", "server", Some((1840., 860.))),
        ("PC-1", "office", Some((240., 260.))),
        ("PC-2", "office", Some((440., 260.))),
        ("Printer", "office", Some((1060., 560.))),
        ("AP-1", "office", Some((620., 460.))),
        ("Phone-1", "reception", Some((300., 960.))),
        ("Laptop-1", "meeting", None),
    ];
    for (name, room, at) in things {
        let Some(id) = doc.devices.iter().find(|d| d.name == name).map(|d| d.id.clone()) else { continue };
        doc.devices.update(id.as_str(), |d| d.location_id = Some(room.into()));
        if let Some((x, y)) = at {
            doc.spots.insert(Spot::new("plan".into(), SpotThing::device(id), Point { x, y }));
        }
    }
    let mut inside: String = (0..4).map(|n| table(170. + 200. * f64::from(n), 230.)).collect();
    // A table to meet at, the desk of the reception, a kitchen and shelves.
    inside += r##"<g stroke="#777"><rect x="1390" y="330" width="420" height="170" rx="20"/><path d="M230 960h260v60h-260zM860 1210h440v60h-440zM920 1210v60M1000 1210v60M1080 1210v60M1500 1200h440v80h-440z"/></g>"##;
    let page = page_with(doc, "plan", "Ground floor", &inside);
    lay_under(doc, &page);
}

#[cfg(test)]
mod tests {
    use nexmap_plan::templates;

    use super::*;
    use crate::{placing, plans};

    #[test]
    fn the_small_office_has_a_floor_with_everything_in_its_room() {
        let mut doc = templates::build("small-office").unwrap();
        let links = doc.links.len();
        add_floor("small-office", &mut doc);
        assert_eq!((doc.floor_plans.len(), doc.spots.len(), doc.links.len()), (1, 8, links));
        let plan = doc.floor_plans.at(0).unwrap();
        assert!(plan.picture.is_some() && !plans::is_cropped(&doc, plan));
        for spot in doc.spots.iter() {
            let room = doc.outline_at(&plan.id, Point { x: spot.x, y: spot.y }).unwrap();
            let device = doc.devices.get(spot.what.id.as_str()).unwrap();
            assert_eq!(device.location_id, room.location_id, "{}", device.name);
        }
        let waiting = placing::not_placed(&doc, Some(&plan.id), None);
        let waiting: Vec<_> = waiting.iter().filter(|w| !w.nowhere).map(|w| w.name.as_str()).collect();
        assert_eq!(waiting, ["Laptop-1", "Guest phone"]);
        // It is made once, and only for the one that has a floor.
        let before = doc.clone();
        add_floor("small-office", &mut doc);
        add_floor("home", &mut doc);
        assert_eq!(doc, before);
        let mut home = templates::build("home").unwrap();
        add_floor("home", &mut home);
        assert!(home.floor_plans.is_empty());
    }
}
