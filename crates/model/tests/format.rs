//! Real `.nexmap` JSON must survive being read and written.

use nexmap_model::{DeviceType, Document, ObjectContent};
use serde_json::{Value, json};

fn sample() -> Value {
    json!({
        "schemaVersion": 8, "madeWith": "nexmap-desktop", "appVersion": "0.2.0",
        "project": {"id": "p", "name": "Two devices", "createdAt": "2026-11-07T00:00:00.000Z",
            "updatedAt": "2026-11-07T00:00:00.000Z", "description": "", "units": "px", "futureMeta": 1},
        "layers": [{"id": "l", "name": "Default", "visible": true, "locked": false, "order": 0.0}],
        "devices": [
            {"id": "a", "kind": "device", "type": "router", "name": "edge", "x": 120.5, "y": 80.0,
             "width": 56.0, "height": 40.0, "layerId": "l", "ruSpan": 2, "powerFeed": "AB",
             "ip": "10.0.0.1", "extra": {"mine": [1, 2]},
             "interfaces": [{"id": "i", "name": "ge-0/0/0", "ip": "10.0.0.1/24", "throughTo": "j", "future": true}]},
            {"id": "b", "kind": "device", "type": "quantum-switch", "name": "odd", "x": 0.0, "y": 0.0,
             "width": 56.0, "height": 40.0, "layerId": "l", "status": "mothballed", "interfaces": []}
        ],
        "links": [{"id": "k", "kind": "link", "sourceId": "a", "targetId": "b", "sourceIfaceId": "i",
            "layerId": "l", "waypoints": [{"x": 1.0, "y": 2.0}], "splitVlans": true}],
        "objects": [
            {"id": "t", "x": 0.0, "y": 0.0, "width": 10.0, "height": 10.0, "layerId": "l", "kind": "text",
             "blocks": [{"kind": "heading", "spans": [{"text": "Hi", "marks": ["bold"]}]},
                        {"kind": "bullets", "items": [[{"text": "one"}]]}],
             "fontSize": 14.0, "anchor": {"type": "device", "id": "a"}, "futureField": "kept"},
            {"id": "z", "x": 0.0, "y": 0.0, "width": 10.0, "height": 10.0, "layerId": "l", "kind": "shape", "shape": "ellipse"}
        ],
        "vlans": [{"id": "v", "vlanId": 10, "name": "Users"}],
        "subnets": [{"id": "s", "cidr": "10.0.0.0/24", "vlanId": 10}],
        "racks": [{"id": "r", "name": "R1", "ruHeight": 42, "widthIn": 19.0}],
        "rackCables": [{"id": "c", "aEnd": {"deviceId": "a", "ifaceId": "i"}, "bEnd": {"deviceId": "b", "ifaceId": "x"}, "color": "#22d3ee"}],
        "locations": [{"id": "h", "name": "HQ", "kind": "site"}],
        "views": [{"id": "w", "name": "All", "hiddenLayers": [], "projection": "iso"}],
        "invariants": ["no-spof"],
        "customRules": [{"id": "q", "kind": "count", "fromRole": "firewall", "toRole": "", "min": 2.0}],
        "interfaces": [], "assets": [{"reserved": true}], "customFields": [],
        "aFieldFromTheFuture": {"deep": [null, 1]}
    })
}

#[test]
fn reading_then_writing_changes_nothing() {
    let document: Document = serde_json::from_value(sample()).unwrap();
    assert_eq!(serde_json::to_value(&document).unwrap(), sample());
}

#[test]
fn values_from_newer_versions_are_kept_but_recognisable() {
    let document: Document = serde_json::from_value(sample()).unwrap();
    let odd = document.devices.get("b").unwrap();
    assert_eq!(odd.device_type, DeviceType::Other("quantum-switch".into()));
    let note = document.objects.get("t").unwrap();
    assert!(matches!(&note.content, ObjectContent::Text { blocks, .. } if blocks.len() == 2));
    assert_eq!(note.other.get("futureField").unwrap(), "kept");
}

#[test]
fn a_new_document_round_trips() {
    let document = Document::new("Fresh");
    let text = serde_json::to_string(&document).unwrap();
    assert_eq!(serde_json::from_str::<Document>(&text).unwrap(), document);
}

/// Every key in an object must appear once. Parsed JSON hides repeats, so this
/// looks at the text itself.
fn assert_no_repeated_keys(text: &str) {
    struct Strict;
    impl<'de> serde::de::Visitor<'de> for Strict {
        type Value = ();
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("any JSON")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
            let mut seen = std::collections::HashSet::new();
            while let Some(key) = map.next_key::<String>()? {
                assert!(seen.insert(key.clone()), "{key} is written twice");
                map.next_value::<Any>()?;
            }
            Ok(())
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
            while seq.next_element::<Any>()?.is_some() {}
            Ok(())
        }
        fn visit_bool<E>(self, _: bool) -> Result<(), E> {
            Ok(())
        }
        fn visit_i64<E>(self, _: i64) -> Result<(), E> {
            Ok(())
        }
        fn visit_u64<E>(self, _: u64) -> Result<(), E> {
            Ok(())
        }
        fn visit_f64<E>(self, _: f64) -> Result<(), E> {
            Ok(())
        }
        fn visit_str<E>(self, _: &str) -> Result<(), E> {
            Ok(())
        }
        fn visit_unit<E>(self) -> Result<(), E> {
            Ok(())
        }
    }
    struct Any;
    impl<'de> serde::Deserialize<'de> for Any {
        fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            d.deserialize_any(Strict).map(|()| Any)
        }
    }
    assert!(serde_json::from_str::<Any>(text).is_ok());
}

#[test]
fn an_edited_note_saves_the_edit_and_nothing_twice() {
    let mut document: Document = serde_json::from_value(sample()).unwrap();
    document.objects.update("t", |note| {
        if let ObjectContent::Text { font_size, anchor, .. } = &mut note.content {
            (*font_size, *anchor) = (Some(22.), None);
        }
    });
    let text = serde_json::to_string(&document).unwrap();
    assert_no_repeated_keys(&text);
    let saved: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(saved["objects"][0]["fontSize"], 22.);
    assert!(saved["objects"][0].get("anchor").is_none());
    assert_eq!(serde_json::from_str::<Document>(&text).unwrap(), document);
}

#[test]
fn a_kind_of_object_from_a_newer_version_is_kept() {
    let mut file = sample();
    file["objects"][1]["kind"] = json!("hologram");
    file["objects"][1]["beam"] = json!({"angle": 3});
    let bytes = serde_json::to_vec(&file).unwrap();
    let document = nexmap_model::load(&bytes).unwrap().document;
    let saved: Value = serde_json::from_str(&nexmap_model::to_json(&document).unwrap()).unwrap();
    for field in ["kind", "shape", "beam", "layerId"] {
        assert_eq!(saved["objects"][1][field], file["objects"][1][field], "{field}");
    }
}

#[test]
fn a_look_is_kept_even_when_nobody_here_knows_it() {
    let mut file = sample();
    let read = |file: &Value| nexmap_model::load(&serde_json::to_vec(file).unwrap()).unwrap();
    for (stored, kept) in [
        (json!("dome"), Some("dome")),
        (json!("from-the-future"), Some("from-the-future")),
        // Not text, or not a word at all: drawn as usual, and no reason to lose a device.
        (json!(7), None),
        (json!({"shape": "round"}), None),
        (json!(""), None),
        (Value::Null, None),
    ] {
        file["devices"][0]["look"] = stored.clone();
        let loaded = read(&file);
        assert_eq!(loaded.document.devices.len(), file["devices"].as_array().unwrap().len(), "{stored}");
        assert_eq!(loaded.document.devices.at(0).unwrap().look.as_deref(), kept, "{stored}");
        let saved: Value = serde_json::from_str(&nexmap_model::to_json(&loaded.document).unwrap()).unwrap();
        assert_eq!(saved["devices"][0].get("look").and_then(Value::as_str), kept, "{stored}");
    }
}
