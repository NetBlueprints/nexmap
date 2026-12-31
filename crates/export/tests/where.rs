//! Where a device is: the app, the documentation and the interactive page say the same.

#![allow(clippy::unwrap_used)]

use nexmap_export::{
    Export, Stamp, csv,
    diagram::{DiagramOptions, Scope},
    document, viewer,
};
use nexmap_ground::placing::{self, Offer};
use nexmap_model::*;
use nexmap_plan::places::Located;

fn text(export: Export) -> String {
    String::from_utf8(export.bytes).unwrap()
}

/// A camera whose list said "Entrance", and that was then given its room.
fn design() -> Document {
    let mut document = Document::new("Finch Lane");
    let layer = document.layers.at(0).unwrap().id.clone();
    let site = Location::new("Finch Lane", LocationKind::Site);
    let room =
        Location { parent_id: Some(site.id.clone()), ..Location::new("Front door", LocationKind::Room) };
    for (name, words, place) in
        [("CAM-1", "Car park", None), ("CAM-2", "Entrance", Some(room.id.clone())), ("CAM-3", "", None)]
    {
        let mut camera = Device::new(DeviceType::Camera, 0., 0., layer.clone());
        (camera.id, camera.name) = (name.into(), name.into());
        (camera.location, camera.location_id) = (Some(words.into()), place);
        document.devices.insert(camera);
    }
    document.locations.insert(site);
    document.locations.insert(room);
    document
}

#[test]
fn every_paper_names_the_place_that_was_set() {
    let document = design();
    let camera = document.devices.get("CAM-2").unwrap();
    // What the table in the app shows.
    let located = Located::of(&document);
    assert_eq!(located.say(camera), "Finch Lane/Front door");

    let paper = text(document::markdown(&document, Stamp::from("2026-01-02")));
    for heading in ["Finch Lane/Front door", "Car park", "No location"] {
        assert!(paper.lines().any(|l| l.starts_with('#') && l.ends_with(heading)), "{heading}");
    }
    let row = paper.lines().find(|l| l.contains("CAM-2") && l.contains("Finch Lane/Front door"));
    assert!(row.is_some_and(|l| l.starts_with('|')), "{paper}");

    let options = DiagramOptions::default();
    for page in [text(document::html(&document, &options)), text(viewer::html(&document, &options))] {
        assert!(page.contains("Finch Lane/Front door") && page.contains("Car park"));
        assert!(!page.contains("Entrance"));
    }
    // The table for spreadsheets keeps the words, as it is read back, and has the place beside them.
    let list = text(csv::inventory(&document, &Scope::Whole));
    let row = list.lines().find(|l| l.contains("CAM-2")).unwrap();
    assert!(row.contains(",Entrance,") && row.ends_with(",Finch Lane/Front door"), "{row}");
}

/// Dragged onto a plan where no room is drawn, a device is on that floor.
#[test]
fn a_device_on_a_floor_without_rooms_is_on_that_floor() {
    let mut document = design();
    let site = document.locations.at(0).unwrap().id.clone();
    let floor = Location { parent_id: Some(site), ..Location::new("Ground floor", LocationKind::Floor) };
    let plan = FloorPlan::new(Some(floor.id.clone()), 90., 50.);
    for id in ["CAM-1", "CAM-2", "CAM-3"] {
        let at = Point { x: 9., y: 9. };
        document.spots.insert(Spot::new(plan.id.clone(), SpotThing::device(id.into()), at));
    }
    document.locations.insert(floor);
    document.floor_plans.insert(plan);
    let list = text(csv::inventory(&document, &Scope::Whole));
    let mut lines = list.lines();
    assert!(lines.next().unwrap().ends_with(",look,place"));
    let places: Vec<&str> = lines.map(|l| l.rsplit(',').next().unwrap()).collect();
    assert_eq!(places, ["Finch Lane/Ground floor"; 3]);
    assert!(list.contains(",Car park,"));
    let paper = text(document::markdown(&document, Stamp::from("2026-01-02")));
    assert!(paper.contains("Finch Lane/Ground floor, written down for Car park"), "{paper}");
    assert!(paper.contains("Finch Lane/Ground floor, written down for Front door"), "{paper}");
    assert!(!paper.contains("No location"));
}

/// A floor with two rooms side by side, a printer in the second, and a rack with a switch in it.
fn floor() -> Document {
    let mut document = Document::new("Finch Lane");
    let layer = document.layers.at(0).unwrap().id.clone();
    let place = |id: &str, kind, parent: Option<&str>| Location {
        id: id.into(),
        parent_id: parent.map(Into::into),
        ..Location::new(id, kind)
    };
    document.locations.extend([
        place("Ground floor", LocationKind::Floor, None),
        place("Copy room", LocationKind::Room, Some("Ground floor")),
        place("Open office", LocationKind::Room, Some("Ground floor")),
        place("Archive", LocationKind::Room, Some("Ground floor")),
    ]);
    let plan = FloorPlan { id: "plan".into(), ..FloorPlan::new(Some("Ground floor".into()), 90., 50.) };
    for (room, x) in [("Copy room", 0.), ("Open office", 30.)] {
        let corners = [(x, 0.), (x + 30., 0.), (x + 30., 50.), (x, 50.)].map(|(x, y)| Point { x, y });
        document.room_outlines.insert(RoomOutline::new(plan.id.clone(), Some(room.into()), corners.into()));
    }
    let mut rack = Rack::new("R1", 42);
    rack.id = "rack".into();
    for (name, kind, rack_id) in
        [("printer", DeviceType::Printer, None), ("switch", DeviceType::Switch, Some(rack.id.clone()))]
    {
        let mut device = Device::new(kind, 0., 0., layer.clone());
        (device.id, device.name, device.rack_id) = (name.into(), name.into(), rack_id);
        document.devices.insert(device);
    }
    document.racks.insert(rack);
    document.floor_plans.insert(plan);
    document
}

fn put(document: &mut Document, what: SpotThing, x: f64) {
    document.spots.retain(|s| !s.what.is(&what));
    document.spots.insert(Spot::new("plan".into(), what, Point { x, y: 20. }));
}

/// What the list of devices, the headings and the text say of one, the same in every file.
fn told(document: &Document, name: &str) -> (String, String) {
    let list = text(csv::inventory(document, &Scope::Whole));
    let row = list.lines().find(|l| l.starts_with(&format!("{name},"))).unwrap();
    let place = row.rsplit(',').next().unwrap().to_owned();
    let device = document.devices.get(name).unwrap();
    let said = Located::of(document).say(device).to_owned();
    let options = DiagramOptions::default();
    let paper = text(document::markdown(document, Stamp::from("2026-01-02")));
    let pages = [text(document::html(document, &options)), text(viewer::html(document, &options)), paper];
    assert!(pages.iter().all(|page| page.contains(&said)), "{said}");
    (place, said)
}

#[test]
fn what_stands_on_a_plan_is_where_it_stands() {
    let mut document = floor();
    let printer = || SpotThing::device("printer".into());
    let set = |document: &mut Document, place: &str| {
        document.devices.update("printer", |d| d.location_id = Some(place.into()));
    };
    let same = |place: &str| (place.to_owned(), place.to_owned());
    let but = |place: &str, other: &str| (place.to_owned(), format!("{place}, written down for {other}"));
    let (copy, office) = ("Ground floor/Copy room", "Ground floor/Open office");

    set(&mut document, "Copy room");
    assert_eq!(told(&document, "printer"), same(copy));
    put(&mut document, printer(), 10.);
    assert_eq!(told(&document, "printer"), same(copy));
    // Moved into the next room, and nobody took the offer to set that.
    put(&mut document, printer(), 40.);
    assert_eq!(told(&document, "printer"), but(office, "Copy room"));
    // Out of both, where nothing is drawn.
    put(&mut document, printer(), 80.);
    assert_eq!(told(&document, "printer"), but("Ground floor", "Copy room"));
    // A room that is not drawn may well be there.
    set(&mut document, "Archive");
    assert_eq!(told(&document, "printer"), same("Ground floor/Archive"));
    // The floor alone is only less exact.
    set(&mut document, "Ground floor");
    put(&mut document, printer(), 40.);
    assert_eq!(told(&document, "printer"), same(office));
    // Words count as a place where they name one.
    document.devices.update("printer", |d| (d.location_id, d.location) = (None, Some("open office".into())));
    assert_eq!(told(&document, "printer"), same(office));
    document.devices.update("printer", |d| d.location = Some("Copy room".into()));
    assert_eq!(told(&document, "printer"), but(office, "Copy room"));
    // A cupboard that nobody named is in the room round it.
    let corners = [(35., 10.), (45., 10.), (45., 30.), (35., 30.)].map(|(x, y)| Point { x, y });
    document.room_outlines.insert(RoomOutline::new("plan".into(), None, corners.into()));
    assert_eq!(told(&document, "printer"), but(office, "Copy room"));
}

#[test]
fn gear_is_where_its_rack_is() {
    let mut document = floor();
    let same = |place: &str| (place.to_owned(), place.to_owned());
    let (copy, office) = ("Ground floor/Copy room", "Ground floor/Open office");
    assert_eq!(told(&document, "switch"), same(""));
    document.racks.update("rack", |r| r.location_id = Some("Copy room".into()));
    assert_eq!(told(&document, "switch"), same(copy));
    // A place that it had on the plan before it was mounted does not count.
    put(&mut document, SpotThing::device("switch".into()), 40.);
    assert_eq!(told(&document, "switch"), same(copy));
    put(&mut document, SpotThing::rack("rack".into()), 40.);
    assert_eq!(told(&document, "switch"), (office.into(), format!("{office}, written down for Copy room")));
    document.racks.update("rack", |r| r.location_id = None);
    assert_eq!(told(&document, "switch"), same(office));
}

/// The files say what the panel beside the floor says, whatever stands where.
#[test]
fn the_files_and_the_floor_agree_where_things_stand() {
    let mut seed = 7_u64;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % n
    };
    let (mut moved, mut plain) = (0, 0);
    for round in 0..4000 {
        let mut document = floor();
        // A row in a room, and a second building with a room of the same name.
        let shelf =
            Location { parent_id: Some("Copy room".into()), ..Location::new("Row 1", LocationKind::Row) };
        let shed = Location::new("Shed", LocationKind::Building);
        let twin =
            Location { parent_id: Some(shed.id.clone()), ..Location::new("Open office", LocationKind::Room) };
        document.locations.extend([shelf, shed, twin]);
        let ids: Vec<Id> = document.locations.ids().cloned().collect();
        let words = ["", "Copy room", "open  office", "Attic", "Ground floor", "Shed, Open office", "Row 1"];
        let (place, said) = (ids.get(next(ids.len() + 3)).cloned(), words[next(words.len())]);
        document.devices.update("printer", |d| {
            (d.location_id, d.location) = (place, Some(said.to_owned()).filter(|w| !w.is_empty()));
        });
        for outline in document.room_outlines.ids().cloned().collect::<Vec<_>>() {
            if next(4) == 0 {
                document
                    .room_outlines
                    .update(outline.as_str(), |o| o.location_id = ids.get(next(9)).cloned());
            }
        }
        let what = SpotThing::device("printer".into());
        put(&mut document, what.clone(), next(90) as f64);
        let at = document.spots.at(0).unwrap().at();
        let located = Located::of(&document);
        let device = document.devices.get("printer").unwrap();
        let (place, said) = (located.put(&device.id).unwrap(), located.say(device));
        let about = || format!("round {round}: {place:?}, {said:?}, {device:?}");
        assert!(said.starts_with(place), "{}", about());
        let path = |id: &Id| nexmap_plan::places::path(&document, id);
        let is_noted = said.contains(", written down for ");
        match placing::offer(&document, &what, &"plan".into(), at) {
            Offer::Change { to, .. } | Offer::Said { to, .. } => {
                assert!(is_noted && place == path(&to), "{}", about());
                moved += 1;
            }
            Offer::Set(to) | Offer::Narrow { to, .. } => {
                assert!(!is_noted && place == path(&to), "{}", about());
                plain += 1;
            }
            // In its room, in one without a name, or in none. The floor knows no more than that.
            Offer::Nothing => {
                match document.outline_at(&"plan".into(), at).and_then(|o| o.location_id.clone()) {
                    Some(room) => assert!(place.starts_with(&path(&room)), "{}", about()),
                    None => assert!(place.starts_with("Ground floor"), "{}", about()),
                }
            }
        }
    }
    assert!(moved > 500 && plain > 200, "{moved} {plain}");
}

#[test]
fn a_page_without_names_says_neither_the_place_nor_the_words() {
    let document = design();
    let options = DiagramOptions { labels: false, names_on_click: false, ..Default::default() };
    let page = text(viewer::html(&document, &options));
    for name in ["Finch Lane", "Front door", "Entrance", "Car park"] {
        assert!(!page.contains(name), "{name}");
    }
}
