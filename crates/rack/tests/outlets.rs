//! The type `wall-outlet` is reserved, see docs/FORMAT.md. This version makes none, but a file
//! of a later one has them. The sample stands for such a file and does not change: whatever
//! reads it has to go on doing what 0.8.0 does.

use nexmap_engine::{kinds, topology::Belongs, validate};
use nexmap_model::{DeviceType, Document, PortRef, load, to_json};
use nexmap_rack::{checks::cabling_findings, onto_diagram, placement::unplaced, trace::trace};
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

/// Nobody comes across one without such a file.
#[test]
fn no_list_or_word_makes_an_outlet() {
    assert!(!DeviceType::ALL.iter().any(DeviceType::is_wall_outlet));
    for word in ["wall-outlet", "Wall outlet", "outlet", "outlets", "wall socket"] {
        assert_eq!(kinds::named_look(word), None, "{word}");
    }
}
