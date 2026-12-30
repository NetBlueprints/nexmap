//! Bringing older files up to date, one format at a time.
//!
//! The steps work on loose JSON, before anything is repaired or read. docs/FORMAT.md
//! says when to add one.

use serde_json::{Map, Value, json};

use crate::SCHEMA_VERSION;

type Fields = Map<String, Value>;

/// The step at index `n` takes a file from format `n + 1` to `n + 2`. Never change one
/// that has shipped: add another. The length says so if one is forgotten.
pub(crate) const STEPS: [fn(&mut Fields); SCHEMA_VERSION as usize - 1] = [
    |root| each(root, "devices", |device| set_if_missing(device, "interfaces", json!([]))),
    racks,
    notes,
    // Ports may have an address of their own. The ones without need nothing.
    |_| {},
    |root| set_if_missing(root, "invariants", json!([])),
    |root| set_if_missing(root, "customRules", json!([])),
    |root| set_if_missing(root, "locations", json!([])),
    // A place may have a colour, and a rack on a wall a height. None of them has to.
    |_| {},
    // A device may be built of parts, a port may hold a module, and a cable may say what
    // it is. None of them has to.
    |_| {},
    // A project may have a logo. It does not have to.
    |_| {},
    // A design may hold services, people and plugs. None of them has to.
    |_| {},
    // A device may say what is inside it, a network what it may reach, and a service from where
    // it is reached. None of them has to.
    |_| {},
    // A design may hold plans of floors, with rooms and spots on them. It does not have to.
    |_| {},
    // A service may say when it is started again, and keep a name that nobody has explained yet.
    // It does not have to.
    |_| {},
];

/// Brings a file of format `from` up to the present one.
pub(crate) fn upgrade(root: &mut Fields, from: u32) {
    for step in STEPS.iter().skip((from as usize).saturating_sub(1)) {
        step(root);
    }
}

/// Format 3 added racks, and the exact slot of a device. Racks before it were all front
/// and full width.
fn racks(root: &mut Fields) {
    set_if_missing(root, "racks", json!([]));
    set_if_missing(root, "rackCables", json!([]));
    each(root, "devices", |device| {
        if device.get("rackId").is_none_or(|rack| rack.is_null() || rack == "") {
            return;
        }
        for (field, value) in [("mount", "rack"), ("side", "front"), ("bay", "full")] {
            set_if_missing(device, field, value.into());
        }
    });
}

/// Format 4 folded a note's heading, subheading and text into ordered blocks.
fn notes(root: &mut Fields) {
    each(root, "objects", |object| {
        if object.get("kind").and_then(Value::as_str) != Some("text") {
            return;
        }
        let folded = fold_note(object);
        if !object.get("blocks").is_some_and(Value::is_array) {
            object.insert("blocks".into(), folded);
        }
    });
}

/// Takes a note's old heading, subheading and text out of it, as blocks.
pub(crate) fn fold_note(object: &mut Fields) -> Value {
    let mut old = |field| match object.shift_remove(field) {
        Some(Value::String(text)) => text,
        _ => String::new(),
    };
    let line = |text: &str| match text {
        "" => json!([]),
        text => json!([{ "text": text }]),
    };
    let mut blocks = Vec::new();
    for kind in ["heading", "subheading"] {
        let text = old(kind);
        if !text.is_empty() {
            blocks.push(json!({ "kind": kind, "spans": line(&text) }));
        }
    }
    let body = old("text");
    if !body.is_empty() || blocks.is_empty() {
        blocks.extend(body.split('\n').map(|l| json!({ "kind": "paragraph", "spans": line(l) })));
    }
    blocks.into()
}

fn set_if_missing(fields: &mut Fields, name: &str, value: Value) {
    if fields.get(name).is_none_or(Value::is_null) {
        fields.insert(name.into(), value);
    }
}

/// Changes every object in a list. What is no list, or no object, is left for the repairs.
fn each(root: &mut Fields, list: &str, change: impl Fn(&mut Fields)) {
    let items = root.get_mut(list).and_then(Value::as_array_mut);
    items.into_iter().flatten().filter_map(Value::as_object_mut).for_each(change);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the step from format `from` to the next makes of a file.
    fn step(from: usize, file: Value) -> Value {
        let Value::Object(mut root) = file else { panic!("not an object") };
        STEPS[from - 1](&mut root);
        Value::Object(root)
    }

    #[test]
    fn to_format_2_devices_get_a_list_of_ports() {
        let after = step(1, json!({"devices": [{"id": "a"}, {"id": "b", "interfaces": [1]}, 7]}));
        assert_eq!(
            after,
            json!({"devices": [{"id": "a", "interfaces": []}, {"id": "b", "interfaces": [1]}, 7]})
        );
    }

    #[test]
    fn to_format_3_racked_devices_get_an_exact_slot() {
        let after = step(
            2,
            json!({"devices": [{"rackId": "r"}, {"rackId": "r", "side": "rear"}, {"rackId": ""}, {"rackId": null}]}),
        );
        assert_eq!(
            after,
            json!({
                "devices": [
                    {"rackId": "r", "mount": "rack", "side": "front", "bay": "full"},
                    {"rackId": "r", "side": "rear", "mount": "rack", "bay": "full"},
                    {"rackId": ""},
                    {"rackId": null},
                ],
                "racks": [],
                "rackCables": [],
            })
        );
    }

    #[test]
    fn to_format_4_the_words_of_notes_become_blocks() {
        let after = step(
            3,
            json!({"objects": [
                {"kind": "text", "heading": "Plan", "text": "One\nTwo", "fontSize": 14},
                {"kind": "text", "text": "stale", "blocks": [{"kind": "code", "text": "kept"}]},
                {"kind": "shape", "text": "not a note"},
            ]}),
        );
        assert_eq!(
            after,
            json!({"objects": [
                {"kind": "text", "fontSize": 14, "blocks": [
                    {"kind": "heading", "spans": [{"text": "Plan"}]},
                    {"kind": "paragraph", "spans": [{"text": "One"}]},
                    {"kind": "paragraph", "spans": [{"text": "Two"}]},
                ]},
                {"kind": "text", "blocks": [{"kind": "code", "text": "kept"}]},
                {"kind": "shape", "text": "not a note"},
            ]})
        );
    }

    #[test]
    fn to_format_5_nothing_changes() {
        let file = json!({"devices": [{"interfaces": [{"id": "p"}]}]});
        assert_eq!(step(4, file.clone()), file);
    }

    #[test]
    fn to_formats_6_7_and_8_a_list_is_added_and_none_is_replaced() {
        for (from, list) in [(5, "invariants"), (6, "customRules"), (7, "locations")] {
            assert_eq!(step(from, json!({})), json!({ list: [] }));
            assert_eq!(step(from, json!({ list: [1] })), json!({ list: [1] }));
        }
    }

    #[test]
    fn to_format_9_nothing_changes() {
        let file = json!({"racks": [{"id": "r", "postType": "wall"}], "locations": [{"id": "l"}]});
        assert_eq!(step(8, file.clone()), file);
    }

    #[test]
    fn to_format_10_nothing_changes() {
        let file =
            json!({"devices": [{"id": "d", "interfaces": [{"id": "p"}]}], "rackCables": [{"id": "c"}]});
        assert_eq!(step(9, file.clone()), file);
    }

    #[test]
    fn to_format_11_nothing_changes() {
        let file = json!({"project": {"id": "p"}, "assets": [{"id": "a"}, 7]});
        assert_eq!(step(10, file.clone()), file);
    }

    #[test]
    fn to_format_12_nothing_changes() {
        let file = json!({"devices": [{"id": "d", "parts": [{"id": "s"}]}], "joinChoices": {"a": "b"}});
        assert_eq!(step(11, file.clone()), file);
    }

    #[test]
    fn to_format_13_nothing_changes() {
        let file = json!({"services": [{"id": "s", "address": "a.example"}], "vlans": [{"id": "v"}]});
        assert_eq!(step(12, file.clone()), file);
    }

    #[test]
    fn to_format_14_nothing_changes() {
        let file =
            json!({"locations": [{"id": "l", "kind": "floor"}], "racks": [{"id": "r"}], "assets": [7]});
        assert_eq!(step(13, file.clone()), file);
    }

    #[test]
    fn a_file_takes_only_the_steps_it_has_not_had() {
        let mut root = Fields::new();
        upgrade(&mut root, 6);
        assert_eq!(root.keys().collect::<Vec<_>>(), ["customRules", "locations"]);
        let mut root = Fields::new();
        upgrade(&mut root, SCHEMA_VERSION);
        assert!(root.is_empty());
        upgrade(&mut root, 1);
        assert_eq!(root.len(), 5);
    }
}
