//! Real `.nexmap` JSON must survive being read and written.

use nexmap_model::{DeviceType, Document, ObjectContent};
use serde_json::{Value, json};

fn sample() -> Value {
    json!({
        "schemaVersion": 8, "appVersion": "0.6.2",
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
