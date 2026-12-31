//! Where a device is: the app, the documentation and the interactive page say the same.

#![allow(clippy::unwrap_used)]

use nexmap_export::{
    Export, Stamp, csv,
    diagram::{DiagramOptions, Scope},
    document, viewer,
};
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
fn the_list_of_devices_says_the_floor_where_there_is_no_room() {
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
    assert_eq!(places, ["Finch Lane/Ground floor", "Finch Lane/Front door", "Finch Lane/Ground floor"]);
    assert!(list.contains(",Car park,"));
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
