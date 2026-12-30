//! What everything that existed before does with plans of floors.

#![allow(clippy::unwrap_used)]

use std::collections::HashSet;

use nexmap_ground::{placing, plans, samples::office};
use nexmap_model::*;
use nexmap_plan::{clone, diff, nextext, places, redact, templates};
use nexmap_rack::{areas, copy::Copied, placement};

fn ids(all: &[&str]) -> HashSet<Id> {
    all.iter().map(|id| Id::from(*id)).collect()
}

/// Does something as one step of undo, and proves that undoing it gives all of it back.
fn step<T>(edit: impl FnOnce(&mut Document) -> T) -> (Document, Document) {
    let before = office();
    let mut editor = Editor::new(before.clone());
    assert!(editor.edit("It", |d| _ = edit(d)), "nothing happened");
    let after = editor.document().clone();
    editor.undo();
    assert_eq!(*editor.document(), before);
    editor.redo();
    assert_eq!(*editor.document(), after);
    assert!(editor.undo().is_some() && editor.undo().is_none(), "one step");
    // And it is sound: what is saved opens as it was.
    let opened = load(to_json(&after).unwrap().as_bytes()).unwrap();
    assert_eq!((opened.repairs, &opened.document), (vec![], &after));
    (before, after)
}

#[test]
fn a_device_that_is_deleted_takes_its_spot() {
    let (before, after) = step(|d| d.remove_devices(&ids(&["camera", "desk-1"])));
    assert_eq!(after.spots.len(), before.spots.len() - 2);
    assert_eq!((&after.room_outlines, &after.floor_plans), (&before.room_outlines, &before.floor_plans));
}

#[test]
fn a_rack_that_is_deleted_takes_its_spot_and_its_gear_waits() {
    let (before, after) = step(|d| placement::remove_rack(d, "rack-1"));
    assert_eq!(after.spots.len(), before.spots.len() - 1);
    let waiting = placing::not_placed(&after, None, None);
    assert!(waiting.iter().any(|w| w.name == "Switch 1"));
}

#[test]
fn deleting_a_plan_keeps_everything_that_was_on_it() {
    let (before, after) = step(|d| d.remove_floor_plan(&"plan".into()));
    assert!(after.floor_plans.is_empty() && after.spots.is_empty() && after.room_outlines.is_empty());
    assert_eq!(
        (&after.devices, &after.racks, &after.locations),
        (&before.devices, &before.racks, &before.locations)
    );
}

#[test]
fn deleting_a_place_keeps_what_is_drawn_of_it() {
    let (before, after) = step(|d| places::remove(d, &"kitchen".into()));
    assert_eq!(after.room_outlines.get("outline-kitchen").unwrap().location_id, None);
    assert_eq!(after.spots, before.spots);
    let (_, after) = step(|d| places::remove(d, &"ground".into()));
    assert_eq!(after.floor_plans.at(0).unwrap().location_id, None);
    assert_eq!(after.room_outlines, before.room_outlines);
    let (_, after) = step(|d| areas::remove(d, &"server".into(), &areas::Fate::Stay));
    assert_eq!(after.room_outlines.get("outline-server").unwrap().location_id, None);
    // With the racks in it, their spots go.
    let (_, after) = step(|d| areas::remove(d, &"server".into(), &areas::Fate::Delete));
    assert!(after.spots.iter().all(|s| s.what.kind != SpotKind::Rack));
}

#[test]
fn a_room_that_is_merged_into_another_gives_it_its_outline() {
    let (_, after) = step(|d| areas::merge(d, &"server".into(), &"kitchen".into()));
    let own: Vec<&str> = after
        .room_outlines
        .iter()
        .filter(|o| o.location_id == Some("kitchen".into()))
        .map(|o| o.id.as_str())
        .collect();
    assert_eq!(own, ["outline-server", "outline-kitchen"]);
    // So the racks still stand in the room they belong to.
    let rack = SpotThing::rack("rack-1".into());
    let at = after.spot_of(&rack).unwrap().at();
    assert_eq!(placing::offer(&after, &rack, &"plan".into(), at), placing::Offer::Nothing);
}

#[test]
fn copies_are_not_placed_and_the_original_stays_where_it_is() {
    let chosen = ids(&["camera", "phone"]);
    let by = Point { x: 16., y: 16. };
    let (before, after) = step(|d| clone::duplicate(d, &chosen, by));
    assert_eq!((after.devices.len(), &after.spots), (before.devices.len() + 2, &before.spots));
    let waiting = |d: &Document| placing::not_placed(d, Some(&"plan".into()), None);
    assert_eq!(waiting(&after).len(), waiting(&before).len() + 2);
    assert_eq!(waiting(&after)[0].reason, "In Meeting room");

    // Pasted into another design they bring no plan along.
    let clip = clone::Clipboard::copy(&before, &chosen);
    let mut other = Document::new("Other");
    clip.paste(&mut other, by);
    assert_eq!((other.devices.len(), other.spots.len(), other.floor_plans.len()), (2, 0, 0));

    // Racks, and rooms with their racks, are the same.
    let (_, after) = step(|d| {
        let copied = Copied::rack(d, "rack-1").unwrap();
        copied.paste_rack(d, Some("rack-1"));
    });
    assert_eq!((after.racks.len(), &after.spots), (3, &before.spots));
    let (_, after) = step(|d| areas::duplicate(d, &"server".into()));
    assert_eq!(
        (after.racks.len(), &after.spots, &after.room_outlines),
        (4, &before.spots, &before.room_outlines)
    );
}

#[test]
fn templates_leave_plans_alone_and_have_none() {
    assert!(templates::TEMPLATES.iter().all(|t| templates::build(t.key).unwrap().floor_plans.is_empty()));
    let (before, after) = step(|d| templates::insert(d, "home", Point::default()));
    assert_eq!((&after.spots, &after.floor_plans), (&before.spots, &before.floor_plans));
    assert!(placing::not_placed(&after, None, None).len() > placing::not_placed(&before, None, None).len());
}

#[test]
fn comparing_says_where_things_went() {
    let (before, after) = step(|d| {
        placing::put(d, &"plan".into(), &SpotThing::device("camera".into()), Point { x: 1700., y: 900. })
            .unwrap();
        placing::take_away(d, &ids(&["spot-printer"]));
        plans::clear_scale(d, &"plan".into()).unwrap();
    });
    let said: Vec<String> = diff::compare(&before, &after)
        .entries
        .iter()
        .flat_map(|e| {
            e.fields.iter().map(move |f| format!("{}: {}: {} > {}", e.name, f.label, f.before, f.after))
        })
        .collect();
    let floor = "Harbour/North wing/Ground floor";
    assert_eq!(
        said,
        [
            format!("Camera 1: On the floor plan: {floor}, Reception > {floor}, Kitchen"),
            format!("Printer: On the floor plan: {floor}, Open office > "),
            format!("{floor}: Scale: 20 m by 13 m > "),
        ]
    );
}

#[test]
fn a_safe_copy_has_no_plan_unless_it_is_asked_for() {
    let doc = office();
    let bare = redact::redact(&doc, Default::default());
    assert!(bare.document.spots.is_empty() && bare.document.floor_plans.is_empty());
    assert_eq!(bare.dropped.floor_plans, 1);
    let options = redact::RedactOptions { keep_floor_plans: true, ..Default::default() };
    let copy = redact::redact(&doc, options).document;
    assert_eq!((copy.spots.len(), copy.room_outlines.len()), (doc.spots.len(), doc.room_outlines.len()));
    let plan = copy.floor_plans.at(0).unwrap();
    assert_eq!(plans::title(&copy, plan), "Site 1/Building 1/Floor 1");
    // Everything stands in the same kind of room as it did.
    let rooms = |d: &Document| {
        let of = |s: &Spot| d.outline_at(&s.floor_plan_id, s.at()).map(|o| o.corners.clone());
        d.spots.iter().map(of).collect::<Vec<_>>()
    };
    assert_eq!(rooms(&copy), rooms(&doc));
}

#[test]
fn a_design_brought_in_again_is_the_same() {
    // A project is always brought in whole.
    let text = to_json(&office()).unwrap();
    let opened = load(text.as_bytes()).unwrap();
    assert_eq!((opened.migrated_from, opened.document), (None, office_like(&text)));
}

fn office_like(text: &str) -> Document {
    let own: Document = serde_json::from_str(text).unwrap();
    // What is open is always of the newest format.
    Document { schema_version: SCHEMA_VERSION, ..own }
}

#[test]
fn a_spot_that_an_older_version_left_behind_is_passed_over() {
    let mut doc = office();
    // Version 0.7.2 keeps the plans and does not know that a spot goes with its device.
    doc.devices.remove("camera");
    let doc = load(to_json(&doc).unwrap().as_bytes()).unwrap();
    assert_eq!(doc.repairs, Vec::<String>::new());
    let doc = doc.document;
    assert!(doc.spots.contains("spot-camera"));
    let sheet = nexmap_ground::sheet::Sheet::new(&doc, &"plan".into()).unwrap();
    assert!(sheet.spots.iter().all(|s| s.what.id.as_str() != "camera"));
    assert!(nexmap_ground::find::find(&doc, "camera 1", None).is_empty());
    assert!(diff::compare(&doc, &doc).is_identical());
    let copy = redact::redact(&doc, redact::RedactOptions { keep_floor_plans: true, ..Default::default() });
    assert_eq!(copy.document.spots.len(), doc.spots.len() - 1);
}

#[test]
fn a_table_that_is_brought_in_leaves_plans_alone() {
    let (before, after) = step(|d| {
        let table = "Name,Type,IP\nCamera 1,camera,192.0.2.61\nCamera 9,camera,192.0.2.69\n";
        nexmap_import::read_text(table, d).unwrap().apply(d);
    });
    assert_eq!(after.devices.len(), before.devices.len() + 1);
    assert_eq!((&after.spots, &after.room_outlines), (&before.spots, &before.room_outlines));
    assert_eq!(
        placing::not_placed(&after, None, None).len(),
        placing::not_placed(&before, None, None).len() + 1
    );
}

#[test]
fn what_is_written_as_text_leaves_plans_alone_and_a_line_less_takes_its_spot() {
    let text = nextext::serialise(&office());
    let less: Vec<&str> = text.lines().filter(|line| !line.contains("Printer")).collect();
    assert!(less.len() < text.lines().count());
    let (before, after) = step(|d| nextext::apply(d, &nextext::parse(&less.join("\n"))));
    assert!(!after.devices.contains("printer") && !after.spots.contains("spot-printer"));
    assert_eq!(after.spots.len(), before.spots.len() - 1);
}
