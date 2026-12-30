//! Opening files: upgrades, repairs, refusals and hostile input.

#![allow(clippy::unwrap_used)]

use std::time::Instant;

use nexmap_model::*;
use serde_json::{Value, json};

const PNG: &str = "data:image/png;base64,iVBORw0KGgo=";

fn blank(version: u32) -> Value {
    json!({
        "schemaVersion": version, "appVersion": "0.1.0",
        "project": {"id": "p", "name": "P", "createdAt": "2026-01-01T00:00:00.000Z",
            "updatedAt": "2026-01-01T00:00:00.000Z", "description": "", "units": "px"},
        "layers": [{"id": "L", "name": "Default", "visible": true, "locked": false, "order": 0}],
        "devices": [], "links": [], "objects": [], "vlans": [], "subnets": [], "racks": [],
        "rackCables": [], "locations": [], "views": [], "invariants": [], "customRules": [],
        "interfaces": [], "assets": [], "customFields": []
    })
}

fn device(id: &str, extra: Value) -> Value {
    with(
        json!({"id": id, "kind": "device", "type": "router", "name": id, "x": 0, "y": 0,
            "width": 56, "height": 40, "layerId": "L", "interfaces": []}),
        extra,
    )
}

fn object(id: &str, extra: Value) -> Value {
    with(json!({"id": id, "x": 0, "y": 0, "width": 100, "height": 50, "layerId": "L"}), extra)
}

fn with(mut base: Value, extra: Value) -> Value {
    for (key, value) in extra.as_object().unwrap() {
        base[key] = value.clone();
    }
    base
}

fn open(value: &Value) -> Loaded {
    load(value.to_string().as_bytes()).unwrap()
}

/// A file using every kind of object, as the web version writes it.
fn full() -> Value {
    with(
        blank(8),
        json!({
            "devices": [
                device("a", json!({"ru": 2000, "ruSpan": 60, "iconScale": 9, "height": 0, "x": -50000, "rackId": "r",
                    "managementIp": "10.0.0.1", "locked": true, "ratedPhases": 3, "extra": {"mine": [1, null]},
                    "interfaces": [{"id": "i", "name": "ge-0/0/0", "ip": "10.0.0.1/24", "vlan": 10, "future": 1.5}]})),
                device("b", json!({"type": "quantum-switch", "width": -20, "status": "mothballed"}))
            ],
            "links": [{"id": "k", "kind": "link", "sourceId": "a", "targetId": "b", "layerId": "L",
                "waypoints": [{"x": 1, "y": 2.5}], "color": "#ff0000", "labelAt": 0.25, "splitVlans": true}],
            "objects": [
                object("t", json!({"kind": "text", "fontSize": 99999, "color": "rgb(1, 2, 3)", "zz": 1,
                    "blocks": [{"kind": "heading", "spans": [{"text": "Hi", "marks": ["bold"]}], "align": "center"},
                               {"kind": "bullets", "items": [[{"text": "one"}]]}, {"kind": "code", "text": "x"}],
                    "leader": {"color": "var(--accent)", "dash": "solid", "width": 400},
                    "anchor": {"type": "device", "id": "a"}})),
                object("s", json!({"kind": "shape", "shape": "rect", "fill": "none", "stroke": "currentColor"})),
                object("g", json!({"kind": "image", "href": PNG, "opacity": 0.4}))
            ],
            "vlans": [{"id": "v", "vlanId": 9000, "name": "Kept for validation"}],
            "subnets": [{"id": "n", "cidr": "10.0.0.0/24", "vlanId": 10}],
            "racks": [{"id": "r", "name": "R", "ruHeight": 1000, "site": "HQ"}],
            "rackCables": [{"id": "c", "aEnd": {"deviceId": "a", "ifaceId": "i"},
                "bEnd": {"deviceId": "b", "ifaceId": "x"}, "color": "#22d3ee"}],
            "locations": [{"id": "h", "name": "HQ", "kind": "site", "futureField": 42}],
            "views": [{"id": "w", "name": "All", "hiddenLayers": ["L"], "camera": {"tx": 0, "ty": 0, "scale": 1}}],
            "invariants": ["future-rule"], "enforcedRules": ["future-rule"],
            "customRules": [{"id": "q", "kind": "capacity", "fromRole": "x", "toRole": "", "min": 2}],
            "customFields": [{"id": "cf", "whatever": 42}],
            "aFieldFromTheFuture": {"deep": [null, 1]}
        }),
    )
}

#[test]
fn a_sound_file_opens_and_saves_unchanged() {
    let loaded = open(&full());
    assert_eq!(loaded.repairs, Vec::<String>::new());
    assert_eq!((loaded.migrated_from, loaded.summary()), (None, None));
    let saved = to_json(&loaded.document).unwrap();
    let ours = json!({"madeWith": "nexmap-desktop", "appVersion": APP_VERSION});
    assert_eq!(serde_json::from_str::<Value>(&saved).unwrap(), with(full(), ours));
    assert_eq!(load(saved.as_bytes()).unwrap().document, loaded.document);
    assert_eq!(to_json(&load(saved.as_bytes()).unwrap().document).unwrap(), saved);
}

#[test]
fn an_edited_note_is_saved_as_edited() {
    let mut document = open(&full()).document;
    document.objects.update("t", |note| {
        if let ObjectContent::Text { font_size, .. } = &mut note.content {
            *font_size = Some(20.);
        }
    });
    let saved = to_json(&document).unwrap();
    assert_eq!(saved.matches("fontSize").count(), 1);
    assert_eq!(load(saved.as_bytes()).unwrap().document, document);
    assert_eq!(document.objects.get("t").unwrap().other.keys().collect::<Vec<_>>(), ["zz"]);
}

#[test]
fn a_schema_1_file_upgrades_all_the_way() {
    let mut file = with(
        blank(1),
        json!({
            "devices": [device("d1", json!({"location": "HQ floor 2"})), device("d2", json!({"rackId": "r1", "ru": 40, "bay": "left"}))],
            "links": [{"id": "k1", "kind": "link", "sourceId": "d1", "targetId": "d2", "layerId": "L"}],
            "racks": [{"id": "r1", "name": "RK", "ruHeight": 42, "site": "HQ"}],
            "objects": [
                object("t1", json!({"kind": "text", "heading": "Core", "subheading": "site A", "text": "rack 1\n\nrack 2", "fontSize": 14})),
                object("t2", json!({"kind": "text"})),
            ]
        }),
    );
    for later in ["rackCables", "locations", "invariants", "customRules"] {
        file.as_object_mut().unwrap().remove(later);
    }
    for device in file["devices"].as_array_mut().unwrap() {
        device.as_object_mut().unwrap().remove("interfaces");
    }
    let loaded = open(&file);
    let document = &loaded.document;
    assert_eq!((loaded.migrated_from, document.schema_version), (Some(1), SCHEMA_VERSION));
    assert_eq!(loaded.repairs, Vec::<String>::new());
    let (free, racked) = (document.devices.get("d1").unwrap(), document.devices.get("d2").unwrap());
    assert_eq!((&free.mount, &free.side, &free.bay), (&None, &None, &None));
    assert_eq!(
        (&racked.mount, &racked.side, &racked.bay, racked.ru),
        (&Some(Mount::Rack), &Some(Face::Front), &Some(Bay::Left), Some(40))
    );
    // Old free-text places are never turned into a location tree behind the person's back.
    assert_eq!(document.racks.at(0).unwrap().site.as_deref(), Some("HQ"));
    assert!(document.locations.is_empty() && free.location_id.is_none());

    let note = serde_json::to_value(&document.objects.get("t1").unwrap().content).unwrap();
    assert_eq!(
        note,
        json!({"kind": "text", "fontSize": 14.0, "blocks": [
            {"kind": "heading", "spans": [{"text": "Core"}]},
            {"kind": "subheading", "spans": [{"text": "site A"}]},
            {"kind": "paragraph", "spans": [{"text": "rack 1"}]},
            {"kind": "paragraph", "spans": []},
            {"kind": "paragraph", "spans": [{"text": "rack 2"}]}
        ]})
    );
    assert!(document.objects.get("t1").unwrap().other.is_empty());

    let again = load(to_json(document).unwrap().as_bytes()).unwrap();
    assert_eq!((again.document, again.migrated_from), (document.clone(), None));
}

#[test]
fn a_file_marked_by_another_app_is_refused() {
    let marked = |mark: Value, version: &str| {
        load(with(full(), json!({"madeWith": mark, "appVersion": version})).to_string().as_bytes())
    };
    assert_eq!(marked(json!("nexmap-web"), "0.2.0").unwrap_err(), LoadError::FromWeb);
    assert_eq!(marked(json!("something-else"), "0.2.0").unwrap_err(), LoadError::FromElsewhere);
    assert!(LoadError::FromWeb.to_string().contains("NexMap web app"));
    assert_eq!(marked(json!("nexmap-desktop"), "0.6.2").unwrap().origin, Origin::Desktop);
    // No mark: only the numbers an early version of ours had are taken for ours.
    assert_eq!(marked(json!(null), "0.2.0").unwrap().origin, Origin::Desktop);
    assert_eq!(marked(json!(null), "0.6.2").unwrap().origin, Origin::Unclear);
    assert_eq!(open(&full()).origin, Origin::Desktop);
}

#[test]
fn whatever_a_file_says_what_is_written_is_marked_as_ours() {
    let file = with(full(), json!({"madeWith": "nexmap-web", "appVersion": "0.6.2"}));
    let document = load_any(file.to_string().as_bytes()).unwrap().document;
    let saved: Value = serde_json::from_str(&to_json(&document).unwrap()).unwrap();
    assert_eq!(saved["madeWith"], "nexmap-desktop");
    assert_eq!(saved["appVersion"], APP_VERSION);
    assert_eq!(to_json(&document).unwrap().matches("madeWith").count(), 1);
}

/// A file as a later version might write it, which says that this one may open it.
fn future() -> Value {
    let mut file = with(
        full(),
        json!({
            "schemaVersion": SCHEMA_VERSION + 3, "minReader": SCHEMA_VERSION,
            "madeWith": "nexmap-desktop", "appVersion": "9.1.0",
            "sensors": [{"id": "s1", "of": "a", "limits": {"low": 1.5}}],
            "project": {"id": "p", "name": "P", "createdAt": "2030-01-01T00:00:00Z",
                "updatedAt": "2030-01-01T00:00:00Z", "description": "", "units": "px", "season": "spring"},
        }),
    );
    file["devices"][0]["type"] = json!("quantum-router");
    file["devices"][0]["cooling"] = json!({"litres": 2});
    file["devices"][0]["interfaces"][0]["optics"] = json!(["a", "b"]);
    file["links"][0]["latency"] = json!(1.25);
    file["links"][0]["routing"] = json!("wavy");
    file["objects"][1]["kind"] = json!("hologram");
    file["objects"][1]["beam"] = json!({"angle": 3});
    for list in ["layers", "vlans", "subnets", "racks", "rackCables", "locations", "views", "customRules"] {
        file[list][0]["fromTheFuture"] = json!({"in": list, "deep": [null, {"x": 1}]});
    }
    file
}

#[test]
fn a_later_file_that_lets_us_in_keeps_everything_through_an_edit() {
    let loaded = open(&future());
    assert_eq!((loaded.newer, loaded.migrated_from), (Some(SCHEMA_VERSION + 3), None));
    assert_eq!(loaded.repairs, Vec::<String>::new());
    let mut document = loaded.document;
    document.devices.update("a", |device| device.name = "Edited here".into());
    document.objects.update("s", |object| object.x = 77.);
    document.project.name = "Renamed here".into();

    let mut expected = future();
    expected["devices"][0]["name"] = json!("Edited here");
    expected["objects"][1]["x"] = json!(77);
    expected["project"]["name"] = json!("Renamed here");
    expected["appVersion"] = json!(APP_VERSION);
    // The format stays too, so the later version does not upgrade the file twice.
    let saved = to_json(&document).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&saved).unwrap(), expected);
    assert_eq!(load(saved.as_bytes()).unwrap().document, document);
}

#[test]
fn a_later_file_that_does_not_let_us_in_is_refused() {
    let newer = SCHEMA_VERSION + 3;
    for least in
        [json!(null), json!(SCHEMA_VERSION + 1), json!(newer), json!(0), json!(-8), json!("8"), json!(8.5)]
    {
        let file = with(future(), json!({"minReader": least}));
        assert_eq!(
            load(file.to_string().as_bytes()).unwrap_err(),
            LoadError::TooNew { schema: newer.into() }
        );
    }
    let absurd = with(future(), json!({"schemaVersion": 1e18}));
    assert!(matches!(load(absurd.to_string().as_bytes()), Err(LoadError::TooNew { .. })));
    // In a file no newer than this version it says nothing.
    let odd = with(full(), json!({"minReader": 99}));
    assert_eq!(open(&odd).document.min_reader, Some(MIN_READER));
}

#[test]
fn every_older_schema_opens_and_keeps_its_content() {
    for version in 1..PLAIN_VERSION {
        let loaded = open(&with(full(), json!({"schemaVersion": version})));
        assert_eq!(loaded.migrated_from, Some(version));
        assert_eq!(loaded.repairs, Vec::<String>::new());
        assert_eq!(loaded.document.locations.len(), 1);
        assert_eq!(loaded.document.invariants, ["future-rule"]);
    }
}

#[test]
fn files_that_cannot_be_opened_say_why() {
    let error = |text: &str| load(text.as_bytes()).unwrap_err();
    assert_eq!(error(""), LoadError::Corrupt);
    assert_eq!(error("{ not json "), LoadError::Corrupt);
    assert_eq!(error("[]"), LoadError::NotNexMap);
    assert_eq!(error("{}"), LoadError::NotNexMap);
    assert_eq!(error(r#"{"schemaVersion": 8}"#), LoadError::NotNexMap);
    assert_eq!(error(&with(blank(8), json!({"schemaVersion": "8"})).to_string()), LoadError::NotNexMap);
    assert_eq!(error(&with(blank(8), json!({"schemaVersion": 1.5})).to_string()), LoadError::NotNexMap);
    assert_eq!(error(&with(blank(8), json!({"devices": {}})).to_string()), LoadError::NotNexMap);
    assert_eq!(
        error(&blank(SCHEMA_VERSION + 1).to_string()),
        LoadError::TooNew { schema: u64::from(SCHEMA_VERSION) + 1 }
    );
    assert_eq!(error(r#"{"format": "nexmap-protected", "version": 1, "data": ""}"#), LoadError::Protected);
    assert_eq!(error(&"[".repeat(200_000)), LoadError::TooDeep);
    assert_eq!(error(&format!("[{}]", "0,".repeat(10_000_001))), LoadError::TooManyValues);
    assert!(LoadError::TooNew { schema: 9 }.to_string().contains("Update NexMap"));
    // Brackets inside text are not nesting.
    let text = with(blank(8), json!({"devices": [device("[[[".repeat(99).as_str(), json!({}))]}));
    assert!(load(text.to_string().as_bytes()).is_ok());
}

#[test]
fn a_byte_order_mark_is_ignored() {
    assert!(load(format!("\u{FEFF}{}", blank(8)).as_bytes()).unwrap().repairs.is_empty());
}

#[test]
fn half_an_emoji_or_an_endless_number_does_not_lose_the_file() {
    let file = with(
        blank(8),
        json!({"devices": [device("a", json!({"name": "NAME", "notes": "ok \u{1F600} \\u", "watts": 7}))]}),
    );
    let text =
        file.to_string().replace("NAME", r"Core \ud83d x 😀").replace("\"watts\":7", "\"watts\":1e999");
    let loaded = load(text.as_bytes()).unwrap();
    let device = loaded.document.devices.get("a").unwrap();
    assert_eq!(device.name, "Core \u{FFFD} x \u{1F600}");
    assert_eq!(device.notes.as_deref(), Some("ok \u{1F600} \\u"));
    assert_eq!(device.watts, None);
    assert_eq!(loaded.repair_count, 2);
}

#[test]
fn one_bad_object_never_takes_the_file_with_it() {
    let loaded = open(&with(
        blank(8),
        json!({
            "devices": [42, device("a", json!({"x": "nope"})), device("a", json!({"name": "second"})), {"name": "bare"}],
            "links": [{"id": "l", "sourceId": "a"}, {"id": "m", "sourceId": "a", "targetId": "gone"}],
            "racks": {"r1": {}},
            "objects": [object("o", json!({"kind": null}))],
            "customRules": [{"id": "x", "kind": "count"}]
        }),
    ));
    let document = loaded.document;
    let names: Vec<_> = document.devices.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["a", "second", "bare"]);
    assert_eq!(document.devices.at(0).unwrap().x, 0.);
    assert_eq!(document.devices.at(2).unwrap().width, DEVICE_WIDTH);
    assert_eq!(document.links.ids().map(Id::as_str).collect::<Vec<_>>(), ["m"]);
    assert_eq!(
        loaded.repairs,
        [
            "5 settings could not be read and were reset",
            "2 objects without an id of their own were given new ones",
            "1 part of the file could not be read and was left out",
            "1 device could not be read and was left out",
            "1 link could not be read and was left out",
            "1 note or shape could not be read and was left out",
            "1 rule could not be read and was left out",
        ]
    );
}

#[test]
fn absurd_sizes_are_limited_and_said() {
    let loaded = open(&with(
        blank(8),
        json!({
            "racks": [{"id": "r", "name": "R", "ruHeight": 5000}, {"id": "s", "name": "S", "ruHeight": 1000}],
            "devices": [device("a", json!({"width": 1e9, "x": -2e9, "ru": 1e9}))],
            "links": [{"id": "l", "sourceId": "a", "targetId": "a", "layerId": "L", "waypoints": [{"x": 1e12, "y": 0}]}]
        }),
    ));
    assert!(loaded.document.racks.iter().all(|r| r.ru_height == 1000));
    let device = loaded.document.devices.at(0).unwrap();
    assert_eq!((device.width, device.x, device.ru), (1e7, -1e7, Some(10_000)));
    assert_eq!(
        loaded.summary().unwrap(),
        "Opened with 5 repairs: 1 rack height was limited to 1000U; 3 positions or sizes were out of range and were limited; 1 setting could not be read and was reset."
    );
}

#[test]
fn fields_of_the_wrong_kind_are_converted_or_reset() {
    let evil = "1\"/><script>alert(1)</script>";
    let loaded = open(&with(
        blank(8),
        json!({
            "devices": [device("a", json!({"iconScale": evil, "ru": evil, "ruSpan": "2", "z": evil, "vendor": {"a": 1},
                "model": 7, "locked": "yes", "type": "free text!", "rackId": "",
                "interfaces": [{"id": "i", "name": "e0", "vlan": evil}, {"id": 5}, "x"]}))],
            "links": [{"id": "l", "sourceId": "a", "targetId": "a", "layerId": "L", "width": evil, "color": 7,
                "waypoints": [{"x": evil, "y": 1}, {"x": 5, "y": 6}]}],
            "objects": [
                object("t", json!({"kind": "text", "fontSize": evil, "color": {"a": 1}, "blocks": [
                    {"kind": "paragraph", "spans": [{"text": "a", "marks": 7}, {"text": 5}]}, {"kind": "bullets", "items": [1, [{"text": "b"}]]},
                    {"kind": "quote", "spans": []}, {"kind": "paragraph"}, 9],
                    "leader": {"color": "#000", "dash": "solid", "width": evil}, "anchor": {"type": "point", "x": evil, "y": 0}})),
                object("i", json!({"kind": "image", "href": PNG, "opacity": 7}))
            ],
            "views": [{"id": "w", "name": "W", "hiddenLayers": ["L", 4], "camera": {"tx": 0, "ty": 0, "scale": 0}}]
        }),
    ));
    let document = &loaded.document;
    assert!(!to_json(document).unwrap().contains("<script"));
    let device = document.devices.at(0).unwrap();
    assert_eq!((device.icon_scale, device.ru, device.ru_span, device.locked), (None, None, Some(2), None));
    assert_eq!((device.vendor.as_deref(), device.model.as_deref()), (None, Some("7")));
    assert_eq!((&device.device_type, &device.rack_id), (&DeviceType::Generic, &None));
    assert_eq!(device.interfaces.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["i", "5"]);
    assert_eq!(document.links.at(0).unwrap().waypoints, Some(vec![Point { x: 5., y: 6. }]));
    let note = serde_json::to_value(&document.objects.at(0).unwrap().content).unwrap();
    assert_eq!(
        note,
        json!({"kind": "text", "blocks": [{"kind": "paragraph", "spans": [{"text": "a"}]},
            {"kind": "bullets", "items": [[{"text": "b"}]]}, {"kind": "paragraph", "spans": []}]})
    );
    assert!(matches!(
        document.objects.at(1).unwrap().content,
        ObjectContent::Image { opacity: Some(1.), .. }
    ));
    let view = document.views.at(0).unwrap();
    assert_eq!((view.hidden_layers.len(), view.camera), (1, None));
}

#[test]
fn nothing_in_a_file_can_reach_the_network() {
    let remote = "https://pictures.example/p.png?u=1";
    let paint = "url(https://pictures.example/b)";
    let loaded = open(&with(
        blank(8),
        json!({
            "devices": [device("a", json!({"fill": paint}))],
            "rackCables": [{"id": "c", "aEnd": {"deviceId": "a", "ifaceId": "i"}, "bEnd": {"deviceId": "a", "ifaceId": "j"}, "color": paint}],
            "objects": [
                object("bad", json!({"kind": "image", "href": remote})), object("good", json!({"kind": "image", "href": PNG})),
                object("blob", json!({"kind": "image", "href": "blob:null/1"})), object("rel", json!({"kind": "image", "href": "p.png"})),
                object("t", json!({"kind": "text", "blocks": [], "color": paint, "leader": {"color": paint, "dash": "solid", "width": 1}})),
            ]
        }),
    ));
    assert!(!to_json(&loaded.document).unwrap().contains("pictures.example"));
    assert_eq!(loaded.document.rack_cables.at(0).unwrap().color, "#64748b");
    assert_eq!(
        loaded.repairs,
        [
            "1 image linked to an outside address was removed",
            "2 images that were not stored in the file were removed",
            "4 colours could not be used and were reset",
        ]
    );
}

#[test]
fn only_plain_colours_are_safe() {
    for good in [
        "#fff",
        "#22d3ee",
        "#11223344",
        "red",
        "none",
        "currentColor",
        "rgb(1, 2, 3)",
        "rgba(0,0,0,0.5)",
        "hsl(210 40% 50% / 0.5)",
        "hsla(210deg, 40%, 50%, .5)",
        "var(--chrome-fg)",
    ] {
        assert!(is_safe_colour(good), "{good}");
    }
    for bad in [
        "url(https://a.example/b)",
        "URL ( //a.example/b )",
        "url(#grad)",
        "red url(https://a.example/b)",
        "#fff\"/><script>",
        "rgb(url(https://e/x))",
        "var(--a, url(https://e/x))",
        "expression(alert(1))",
        "",
    ] {
        assert!(!is_safe_colour(bad), "{bad}");
    }
}

/// A small generator, so a failure can be repeated from its seed.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }
}

fn hostile(random: &mut Random) -> Value {
    let choices = [
        json!(null),
        json!(true),
        json!(-1),
        json!(1e308),
        json!(-1e308),
        json!(u64::MAX),
        json!(i64::MIN),
        json!(0.5),
        json!(""),
        json!("\u{0}\u{202E}é"),
        json!("NaN"),
        json!("1e999"),
        json!([]),
        json!({}),
        json!([[[]]]),
        json!({"id": {}, "kind": [], "text": 1}),
        json!("L"),
        json!("text"),
        json!("image"),
    ];
    choices[random.below(choices.len())].clone()
}

/// Replaces, removes or renames one value somewhere in the tree.
fn mutate(value: &mut Value, random: &mut Random) {
    let deeper = random.below(5) > 0;
    match value {
        Value::Array(list) if !list.is_empty() && deeper => {
            let at = random.below(list.len());
            match random.below(8) {
                0 => list.push(list[at].clone()),
                1 => drop(list.remove(at)),
                _ => mutate(&mut list[at], random),
            }
        }
        Value::Object(fields) if !fields.is_empty() && deeper => {
            let key = fields.keys().nth(random.below(fields.len())).unwrap().clone();
            match random.below(8) {
                0 => drop(fields.remove(&key)),
                1 => drop(fields.insert("kind".into(), hostile(random))),
                _ => mutate(&mut fields[&key], random),
            }
        }
        _ => *value = hostile(random),
    }
}

#[test]
fn mutated_files_never_panic_and_what_opens_is_sound() {
    let mut random = Random(0x5EED);
    let mut opened = 0;
    for round in 0..5_000 {
        let mut file = with(full(), json!({"schemaVersion": 1 + random.below(8)}));
        for _ in 0..=random.below(6) {
            mutate(&mut file, &mut random);
        }
        let Ok(loaded) = load(file.to_string().as_bytes()) else { continue };
        opened += 1;
        // Whatever was repaired must now save and open again cleanly.
        let saved = to_json(&loaded.document).unwrap();
        let again = load(saved.as_bytes()).unwrap();
        assert_eq!(again.repairs, Vec::<String>::new(), "round {round}: {file}");
        assert_eq!(to_json(&again.document).unwrap(), saved, "round {round}");
    }
    assert!(opened > 1_000, "only {opened} opened");
}

#[test]
fn damaged_bytes_never_panic() {
    let sound = full().to_string().into_bytes();
    let mut random = Random(0xBAD);
    for _ in 0..5_000 {
        let mut bytes = sound.clone();
        for _ in 0..=random.below(4) {
            let at = random.below(bytes.len().max(1));
            match random.below(4) {
                _ if bytes.len() < 2 => break,
                0 => bytes.truncate(at.max(1)),
                1 => bytes[at] = random.below(256) as u8,
                2 => drop(bytes.remove(at)),
                _ => {
                    let token = [&br"\ud800"[..], b"1e999", b"\\u", b"\"", b"[", b"\\"][random.below(6)];
                    bytes.splice(at..at, token.iter().copied());
                }
            }
        }
        let _ = load(&bytes);
    }
    for _ in 0..5_000 {
        let noise: Vec<u8> = (0..random.below(64)).map(|_| random.below(256) as u8).collect();
        let _ = load(&noise);
    }
}

#[test]
fn a_long_list_with_repeated_ids_loads_quickly() {
    let devices: Vec<Value> = (0..20_000).map(|i| device(&format!("d{}", i % 100), json!({}))).collect();
    let text = with(blank(8), json!({"devices": devices})).to_string();
    let start = Instant::now();
    assert_eq!(load(text.as_bytes()).unwrap().document.devices.len(), 20_000);
    assert!(start.elapsed().as_secs() < 10);
}

/// 0.1.0 and 0.2.0 refuse every format above 8, so only a design that uses what came with
/// format 9 is written as one.
#[test]
fn only_a_design_that_uses_the_newest_format_is_written_in_it() {
    let format = |document: &Document| {
        let file: Value = serde_json::from_str(&to_json(document).unwrap()).unwrap();
        (file["schemaVersion"].clone(), file["minReader"].clone())
    };
    let mut document = open(&full()).document;
    assert_eq!((open(&full()).migrated_from, format(&document)), (None, (json!(8), json!(null))));
    let mut rack = Rack::new("Reception", 9);
    rack.post_type = Some(PostType::Wall);
    let id = rack.id.clone();
    document.racks.insert(rack);
    assert_eq!(format(&document), (json!(8), json!(null)));
    // A new word for how a rack is built needs no new format either.
    document.racks.update(id.as_str(), |r| r.post_type = Some(PostType::BracketLeft));
    assert_eq!(format(&document), (json!(8), json!(null)));

    document.racks.update(id.as_str(), |r| r.floor_mm = Some(1400.));
    assert_eq!(format(&document), (json!(9), json!(8)));
    let again = open(&serde_json::from_str(&to_json(&document).unwrap()).unwrap());
    assert_eq!((again.migrated_from, again.newer, &again.document), (None, None, &document));

    document.racks.update(id.as_str(), |r| r.floor_mm = None);
    document
        .locations
        .insert(Location { color: Some("#0d9488".into()), ..Location::new("Reception", LocationKind::Room) });
    assert_eq!(format(&document), (json!(9), json!(8)));
    document.locations.retain(|_| false);
    assert_eq!(format(&document), (json!(8), json!(null)));
}

#[test]
fn a_device_higher_than_any_cabinet_is_limited_and_the_person_is_told() {
    let devices = json!([
        device("tall", json!({"rackId": "r", "ru": 1, "ruSpan": 1000, "later": 7})),
        device("real", json!({"rackId": "r", "ru": 1, "ruSpan": 48})),
        device("text", json!({"ruSpan": "2"})),
        device("strip", json!({"rackId": "r", "ru": 1, "ruSpan": 1000, "mount": "rail"})),
    ]);
    let opened = open(&with(blank(8), json!({"devices": devices})));
    let span = |id: &str| opened.document.devices.get(id).unwrap().ru_span;
    assert_eq!((span("tall"), span("real"), span("text")), (Some(Device::MAX_UNITS), Some(48), Some(2)));
    assert_eq!(span("strip"), Some(Rack::MAX_UNITS), "a strip can be as high as its rack");
    assert!(opened.repairs.iter().any(|r| r == "1 position or size was out of range and was limited"));
    // What is not known here stays.
    assert_eq!(opened.document.devices.get("tall").unwrap().other["later"], json!(7));
    assert!(open(&serde_json::from_str(&to_json(&opened.document).unwrap()).unwrap()).repairs.is_empty());
}
