//! The type `wall-outlet` is reserved, see docs/FORMAT.md. This version makes none, but a file
//! of a later one has them. The sample stands for such a file and does not change: whatever
//! reads it has to go on doing what 0.8.0 does.

use nexmap_engine::{kinds, topology::Belongs, validate};
use nexmap_model::{DeviceType, Document, PortRef, load, to_json};
use nexmap_rack::{
    checks::cabling_findings,
    onto_diagram,
    placement::unplaced,
    reconcile::{Line, State, lines},
    schedules::Scope,
    trace::{compare_with_diagram, trace},
};
use serde_json::Value;

const FILE: &[u8] = include_bytes!("outlets.nexmap");

fn sample() -> Document {
    match load(FILE) {
        Ok(loaded) if loaded.repairs.is_empty() => loaded.document,
        other => panic!("{other:?}"),
    }
}

#[test]
fn nothing_of_an_outlet_is_lost() {
    let mut saved: Value = serde_json::from_str(&to_json(&sample()).unwrap()).unwrap();
    let mut file: Value = serde_json::from_slice(FILE).unwrap();
    for one in [&mut saved, &mut file] {
        one["appVersion"] = Value::Null;
    }
    assert_eq!(saved, file);
}

#[test]
fn a_run_goes_through_an_outlet_to_what_is_plugged_in() {
    let trace = trace(&sample(), &PortRef { device_id: "sw".into(), iface_id: "s1".into() });
    let way: Vec<_> = trace.hops.iter().map(|h| h.port.device_id.as_str()).collect();
    assert_eq!(way, ["sw", "pp", "pp", "o1", "o1", "cam"]);
}

#[test]
fn an_outlet_is_no_gear_of_the_racks_or_the_diagram() {
    let sample = sample();
    let outlets: Vec<_> = sample.devices.iter().filter(|d| d.device_type.is_wall_outlet()).collect();
    assert_eq!(outlets.len(), 3);
    let is_outlet = |id: &nexmap_model::Id| outlets.iter().any(|d| d.id == *id);
    assert!(outlets.iter().all(|d| Belongs::of(d) == Belongs::Rack));
    assert!(!unplaced(&sample).iter().any(|d| is_outlet(&d.id)));
    assert!(!onto_diagram::waiting(&sample).any(|d| is_outlet(&d.id)));
    let found = cabling_findings(&sample);
    assert!(!found.iter().any(|f| f.objects.iter().any(is_outlet)), "{found:?}");
    let found = validate(&sample);
    assert!(!found.iter().any(|i| i.objects.iter().any(is_outlet)), "{found:?}");
}

fn told(document: &Document, cable: &str) -> Vec<Line> {
    let lines = lines(document, Scope::All);
    lines.into_iter().filter(|l| l.cables.iter().any(|c| c.as_str() == cable)).collect()
}

#[test]
fn a_run_counts_its_outlets_apart_from_its_panels() {
    let line = &told(&sample(), "x1")[0];
    assert_eq!(line.detail, "3 cables, through 1 panel and 1 outlet");
}

#[test]
fn an_outlet_with_nothing_plugged_in_is_no_fault() {
    let mut sample = sample();
    let all = told(&sample, "w3");
    let [line] = all.as_slice() else { panic!("{all:?}") };
    assert_eq!((line.state, line.ways.len(), line.cables.len()), (State::Unplugged, 0, 2));
    assert!(!line.state.is_open() && line.from.starts_with("SW-1 "), "{line:?}");
    assert_eq!(line.detail, "Ends at outlet W-103, nothing plugged in.");
    assert_eq!(compare_with_diagram(&sample).loose_cables, 0);

    // The same before the panel is patched.
    sample.rack_cables.remove("c3");
    let line = &told(&sample, "w3")[0];
    assert_eq!((line.state, line.ways.len()), (State::Unplugged, 0));
}

#[test]
fn wiring_to_an_outlet_is_never_offered_for_removal() {
    let mut sample = sample();
    // The camera is plugged in, and the panel is not patched.
    sample.rack_cables.remove("c1");
    for cable in ["w1", "x1"] {
        let line = &told(&sample, cable)[0];
        assert_eq!((line.state, line.ways.len()), (State::Loose, 0), "{cable}");
    }
    // A cable that is really lost is still offered.
    sample.rack_cables.update("w3", |c| c.b_end.device_id = "gone".into());
    assert_eq!(told(&sample, "w3")[0].ways.len(), 1);
}

/// Nobody comes across one without such a file.
#[test]
fn no_list_or_word_makes_an_outlet() {
    assert!(!DeviceType::ALL.iter().any(DeviceType::is_wall_outlet));
    for word in ["wall-outlet", "Wall outlet", "outlet", "outlets", "wall socket"] {
        assert_eq!(kinds::named_look(word), None, "{word}");
    }
}
