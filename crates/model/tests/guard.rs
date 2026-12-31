//! Fails when the shape of a `.nexmap` file changes, so that it only ever changes on
//! purpose and files from every released version go on opening. docs/FORMAT.md has the
//! whole story.

#![allow(clippy::unwrap_used)]

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use nexmap_model::*;
use serde_json::Value;

#[path = "support/maximal.rs"]
mod maximal;

/// The fingerprint of each format's shape, as recorded in `tests/shape`. Add a line for
/// a new format. Never change the line of a format that has been released.
const FORMATS: &[(u32, u64)] = &[
    (8, 0xac86_c7b2_c1ba_3ed9),
    (9, 0xd5fd_789a_6464_20d7),
    (10, 0x4ce0_fbce_6ae3_03a7),
    (11, 0xe2cf_ac87_b969_33e8),
    (12, 0x2924_6250_f220_b65e),
    (13, 0x5895_151e_6ef1_73f0),
    (14, 0x8431_4f62_cff8_ccb1),
    (15, 0x40d2_e54c_4c6f_fe6a),
];

const WHAT_TO_DO: &str = "
The shape of a saved project has changed. Files of every released version must go on
opening, so do these in order. docs/FORMAT.md says more about each.

  1. If you did not mean to change the file, undo the change that did.
  2. Raise SCHEMA_VERSION in crates/model/src/factory.rs. Leave MIN_READER as it is if an
     older version can open the new file and save it without losing or misreading
     anything, as with a new optional field. Otherwise raise that too.
  3. Add a step to STEPS in crates/model/src/upgrade.rs, with a test. It may do nothing.
  4. Run this test again with NEXMAP_RECORD=1. It writes the new shape and says which
     line to add to FORMATS in crates/model/tests/guard.rs.
  5. Run `cargo run -p nexmap-app --example corpus -- write` for sample files.
";

/// Every place in a file and what stands there, one a line. Words are not looked at: a
/// new kind of device is no new shape, as every version keeps the ones it does not know.
fn shape(document: &Document) -> BTreeSet<String> {
    fn walk(value: &Value, path: &str, out: &mut BTreeSet<String>) {
        let kind = match value {
            Value::Null => "nothing",
            Value::Bool(_) => "yes or no",
            Value::Number(n) if n.is_f64() => "number",
            Value::Number(_) => "whole number",
            Value::String(_) => "text",
            Value::Array(items) => {
                for item in items {
                    // Objects and blocks have fields of their own for each kind.
                    let kind = path.ends_with("objects") || path.ends_with("blocks");
                    let label = item["kind"].as_str().filter(|_| kind).unwrap_or_default();
                    walk(item, &format!("{path}[{label}]"), out);
                }
                "list"
            }
            Value::Object(fields) => {
                for (name, value) in fields {
                    // Whatever is in there is not ours.
                    if name == "fromElsewhere" {
                        continue;
                    }
                    let label = value["type"].as_str().filter(|_| name == "anchor").unwrap_or_default();
                    let dot = if path.is_empty() { "" } else { "." };
                    let label = if label.is_empty() { String::new() } else { format!("({label})") };
                    walk(value, &format!("{path}{dot}{name}{label}"), out);
                }
                "object"
            }
        };
        out.insert(format!("{path}: {kind}"));
    }
    let mut out = BTreeSet::new();
    walk(&serde_json::to_value(document).unwrap(), "", &mut out);
    out
}

/// FNV-1a, which is all this needs.
fn fingerprint(text: &str) -> u64 {
    text.bytes()
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

fn recorded(format: u32) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/shape/{format}.txt"))
}

/// The sample projects of every released version, without the protected ones.
fn samples() -> Vec<(PathBuf, Value)> {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../library/tests/corpus");
    let folders = fs::read_dir(corpus).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir());
    let files = folders.flat_map(|folder| fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()));
    files
        .filter(|path| path.extension().is_some_and(|e| e == "nexmap"))
        .map(|path| (path.clone(), serde_json::from_slice(&fs::read(&path).unwrap()).unwrap()))
        .filter(|(_, value): &(_, Value)| value["format"].is_null())
        .collect()
}

/// Does not compile when a design or its project gains a field. Give the field a value
/// in `support/maximal.rs`, and name it here.
#[test]
fn the_sample_design_has_every_field() {
    let document = maximal::maximal("Harbour office");
    let Document {
        schema_version: _,
        min_reader: _,
        made_with: _,
        app_version: _,
        project,
        layers,
        devices,
        links,
        objects,
        vlans,
        subnets,
        racks,
        rack_cables,
        locations,
        views,
        invariants,
        custom_rules,
        enforced_rules,
        port_layouts,
        join_choices,
        services,
        people,
        plugs,
        floor_plans,
        room_outlines,
        spots,
        purchases,
        interfaces,
        assets,
        custom_fields,
        other,
    } = &document;
    let ProjectMeta {
        id: _,
        name: _,
        created_at: _,
        updated_at: _,
        description: _,
        units: _,
        logo,
        label_scheme,
        other: more,
    } = project;
    assert!(label_scheme.is_some());
    let logo = logo.as_ref().unwrap();
    assert!(logo.light.is_some() && logo.dark.is_some() && logo.organisation.is_some());
    assert!(document.logos().light.is_some() && document.logos().dark.is_some());
    let lengths = [
        layers.len(),
        devices.len(),
        links.len(),
        objects.len(),
        vlans.len(),
        subnets.len(),
        racks.len(),
        rack_cables.len(),
        locations.len(),
        views.len(),
        invariants.len(),
        custom_rules.len(),
        enforced_rules.iter().flatten().count(),
        port_layouts.len(),
        join_choices.len(),
        services.len(),
        people.len(),
        plugs.len(),
        floor_plans.len(),
        room_outlines.len(),
        spots.len(),
        purchases.len(),
        interfaces.len(),
        assets.len(),
        custom_fields.len(),
        other.len(),
        more.len(),
    ];
    assert!(lengths.iter().all(|n| *n > 0), "{lengths:?}");
    // And it is a sound one: nothing in it is repaired or lost.
    let loaded = load(to_json(&document).unwrap().as_bytes()).unwrap();
    assert_eq!((loaded.repairs, loaded.document), (vec![], document));
}

#[test]
fn the_shape_of_a_file_changes_only_with_its_format() {
    let now: String =
        shape(&maximal::maximal("Harbour office")).into_iter().map(|line| line + "\n").collect();
    let path = recorded(SCHEMA_VERSION);
    if std::env::var_os("NEXMAP_RECORD").is_some() && !path.exists() {
        fs::write(&path, &now).unwrap();
        panic!(
            "Recorded {}. Add this to FORMATS, then run the tests again:\n({SCHEMA_VERSION}, {:#x})",
            path.display(),
            fingerprint(&now)
        );
    }
    let Ok(before) = fs::read_to_string(&path) else {
        panic!("There is no record of the shape of format {SCHEMA_VERSION}.\n{WHAT_TO_DO}");
    };
    if before != now {
        let lines = |text: &str| text.lines().map(str::to_owned).collect::<BTreeSet<_>>();
        let (before, now) = (lines(&before), lines(&now));
        let gone: Vec<_> = before.difference(&now).map(|l| format!("  - {l}")).collect();
        let new: Vec<_> = now.difference(&before).map(|l| format!("  + {l}")).collect();
        panic!("{WHAT_TO_DO}\nWhat changed:\n{}\n", [gone, new].concat().join("\n"));
    }
}

#[test]
fn what_is_recorded_of_a_released_format_never_changes() {
    let formats: Vec<u32> = FORMATS.iter().map(|(format, _)| *format).collect();
    assert_eq!(formats, (8..=SCHEMA_VERSION).collect::<Vec<_>>(), "{WHAT_TO_DO}");
    for (format, expected) in FORMATS {
        let text = fs::read_to_string(recorded(*format)).unwrap();
        let found = fingerprint(&text);
        assert_eq!(
            found, *expected,
            "tests/shape/{format}.txt is not what was recorded ({found:#x}). The shape of a released format never changes: put the file back, and make a new format.\n{WHAT_TO_DO}"
        );
    }
    assert!((1..=SCHEMA_VERSION).contains(&MIN_READER));
}

#[test]
fn every_format_since_the_first_release_has_a_sample_file() {
    let samples = samples();
    // There is no sample of format 11 until a project's logo is in.
    for (format, _) in FORMATS.iter().filter(|(format, _)| *format != 11) {
        assert!(
            samples.iter().any(|(_, value)| value["schemaVersion"] == *format),
            "No sample file has format {format}.\n{WHAT_TO_DO}"
        );
    }
}

/// A word a released version wrote, such as a kind of device, must still mean something.
#[test]
fn no_word_of_a_released_version_is_forgotten() {
    fn words(value: &Value, path: &str, out: &mut BTreeSet<(String, String)>) {
        const HELD: [&str; 23] = [
            "protocol",
            "feed",
            "redundancy",
            "type",
            "kind",
            "shape",
            "side",
            "mount",
            "bay",
            "rackAccessory",
            "topologyRole",
            "airflow",
            "powerFeed",
            "status",
            "mode",
            "arrow",
            "style",
            "routing",
            "projection",
            "postType",
            "marks",
            "align",
            "dash",
        ];
        match value {
            Value::String(word) if HELD.contains(&path.rsplit('.').next().unwrap_or_default()) => {
                out.insert((path.to_owned(), word.clone()));
            }
            Value::Array(items) => items.iter().for_each(|item| words(item, path, out)),
            Value::Object(fields) => {
                for (name, value) in fields {
                    words(value, &format!("{path}.{name}"), out);
                }
            }
            _ => {}
        }
    }
    let mut known = BTreeSet::new();
    words(&serde_json::to_value(maximal::maximal("Now")).unwrap(), "", &mut known);
    for (path, value) in samples() {
        let mut then = BTreeSet::new();
        words(&value, "", &mut then);
        let lost: Vec<_> = then.difference(&known).collect();
        assert!(
            lost.is_empty(),
            "{} has words this version does not know: {lost:?}. Keep reading them.",
            path.display()
        );
    }
}
