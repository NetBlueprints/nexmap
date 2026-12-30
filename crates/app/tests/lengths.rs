//! Lengths that were estimated go when their cables come to run between rooms, by whatever way.

#![allow(clippy::unwrap_used)]

use gpui_kit::{AppContext as _, TestAppContext};
use nexmap_app::editor::Session;
use nexmap_engine::LengthUnit;
use nexmap_model::{Document, Id, Location, LocationKind, PortRef, Rack, SpotThing};
use nexmap_plan::places;
use nexmap_rack::{areas, cabling, catalogue::gear, placement, placement::Slot};

/// What the versions before 0.8 made of a cable to a rack so many places on: 3 m and twice 5 m.
const BEFORE: [f64; 3] = [3., 5., 5.];
const TYPED: f64 = 33.3;

/// Racks a to d in a row of the hall. Three cables go from the first to each of the others: one
/// with its length from an older version, one with that of this one, and one that was measured.
/// Then the first rack was put last, and the lengths stayed as they were. One more cable joins two
/// of the others.
fn hall() -> Document {
    let mut d = Document::new("Hall");
    let place = |id: &str, kind, up: Option<&str>| Location {
        id: id.into(),
        parent_id: up.map(Into::into),
        ..Location::new(id, kind)
    };
    d.locations.extend([
        place("hall", LocationKind::Room, None),
        place("row", LocationKind::Row, Some("hall")),
        place("store", LocationKind::Room, None),
    ]);
    for (i, id) in ["a", "b", "c", "d", "far"].into_iter().enumerate() {
        let at = if id == "far" { "store" } else { "hall" };
        d.racks.insert(Rack {
            id: id.into(),
            order: Some(i as f64),
            location_id: Some(at.into()),
            ..Rack::new(id, 42)
        });
        let made = placement::mount_new(&mut d, gear("sw-24").unwrap(), id, &Slot::new(10, 1)).unwrap();
        d.devices.update(made.as_str(), |s| s.name = format!("sw-{id}"));
    }
    let port = |d: &Document, rack: &str, i: usize| {
        let device = d.devices.iter().find(|s| s.name == format!("sw-{rack}")).unwrap();
        PortRef { device_id: device.id.clone(), iface_id: device.interfaces[i].id.clone() }
    };
    for (i, (to, before)) in ["b", "c", "d"].into_iter().zip(BEFORE).enumerate() {
        for (j, length) in [Some(LengthUnit::Metres.to_feet(before)), None, Some(TYPED)].iter().enumerate() {
            let (from, to) = (port(&d, "a", 3 * i + j), port(&d, to, j));
            let id = cabling::connect(&mut d, from, to, "#2563eb", LengthUnit::Metres).unwrap();
            if length.is_some() {
                d.rack_cables.update(id.as_str(), |c| c.length_ft = *length);
            }
        }
    }
    let (from, to) = (port(&d, "b", 9), port(&d, "c", 9));
    cabling::connect(&mut d, from, to, "#2563eb", LengthUnit::Metres).unwrap();
    let before = d.clone();
    areas::put(&mut d, &["a".into()], Some(&"hall".into()), None);
    assert_eq!(areas::let_lengths_go(&before, &mut d), 0, "they are in one room still");
    assert!(d.rack_cables.iter().all(|c| c.length_ft.is_some()));
    d
}

type Way = (&'static str, fn(&mut Document), fn(&mut Document));

/// Each way that a rack comes to another room, with what has to be there first.
const WAYS: [Way; 9] = [
    ("the racks", nothing, |d| areas::put(d, &["a".into()], Some(&"store".into()), Some(&"far".into()))),
    ("out of all rooms", nothing, |d| areas::put(d, &["a".into()], None, None)),
    ("the row", nothing, |d| areas::stand(d, &["a".into()], Some(&"store".into()), None)),
    ("the places", nothing, |d| areas::set_place(d, "a", Some(&"store".into()))),
    ("the floor", nothing, |d| {
        nexmap_ground::placing::accept(d, &SpotThing::rack("a".into()), &"store".into()).unwrap();
    }),
    ("its row", in_row, |d| places::move_place(d, &"row".into(), Some(&"store".into()), None)),
    ("a row that becomes a room", in_row, |d| {
        d.locations.update("row", |l| l.kind = LocationKind::Room);
    }),
    ("all of the others", nothing, |d| {
        areas::put(d, &["b".into(), "c".into(), "d".into()], Some(&"store".into()), None);
    }),
    ("the switch and not its rack", nothing, |d| {
        let switch = d.devices.iter().find(|s| s.name == "sw-a").unwrap().id.clone();
        placement::place(d, switch.as_str(), "far", &Slot::new(20, 1)).unwrap();
    }),
];

fn nothing(_: &mut Document) {}

fn in_row(d: &mut Document) {
    areas::set_place(d, "a", Some(&"row".into()));
}

#[gpui_kit::test]
fn an_estimate_goes_whichever_way_its_rack_comes_to_another_room(cx: &mut TestAppContext) {
    for (way, first, go) in WAYS {
        let mut start = hall();
        first(&mut start);
        let session = cx.new(|_| Session::new(start.clone()));
        assert!(session.update(cx, |s, cx| s.edit("Move", cx, go)), "{way}");
        session.read_with(cx, |s, _| {
            let ends = |id: &Id| {
                let cable = start.rack_cables.get(id.as_str()).unwrap();
                let of = |p: &PortRef| start.devices.get(p.device_id.as_str()).unwrap().name.clone();
                [of(&cable.a_end), of(&cable.b_end)]
            };
            let gone: Vec<_> = s.document().rack_cables.iter().filter(|c| c.length_ft.is_none()).collect();
            assert_eq!(gone.len(), 6, "{way}: {:?}", gone.iter().map(|c| ends(&c.id)).collect::<Vec<_>>());
            assert!(gone.iter().all(|c| ends(&c.id).contains(&"sw-a".into())), "{way}");
            let typed = s.document().rack_cables.iter().filter(|c| c.length_ft == Some(TYPED));
            assert_eq!(typed.count(), 3, "{way}: what was measured stays");
            assert_eq!(
                s.aside().as_deref(),
                Some("6 cables now run between rooms, so their lengths are not known."),
                "{way}"
            );
        });
        // One step takes all of it back, and nothing is said about it any more.
        session.update(cx, |s, cx| s.undo(cx));
        session.read_with(cx, |s, _| {
            assert!(*s.document() == start && s.aside().is_none(), "{way}");
        });
        session.update(cx, |s, cx| s.redo(cx));
        session.read_with(cx, |s, _| {
            assert_eq!(s.document().rack_cables.iter().filter(|c| c.length_ft.is_none()).count(), 6, "{way}");
        });
    }
}

/// A DAC that was planned within a rack is too short for the next row. It becomes another cable,
/// which somebody has to buy, so that is said where it happens.
#[gpui_kit::test]
fn a_cable_that_its_length_makes_another_says_so(cx: &mut TestAppContext) {
    let mut d = hall();
    let mut ends = Vec::new();
    for rack in ["a", "b"] {
        let id = placement::mount_new(&mut d, gear("sw-24-sfp").unwrap(), rack, &Slot::new(20, 1)).unwrap();
        ends.push(PortRef {
            iface_id: d.devices.get(id.as_str()).unwrap().interfaces[0].id.clone(),
            device_id: id,
        });
    }
    let [a, b] = ends.try_into().unwrap();
    let id = cabling::connect(&mut d, a, b, "#2563eb", LengthUnit::Metres).unwrap();
    d.rack_cables.update(id.as_str(), |c| c.length_ft = Some(LengthUnit::Metres.to_feet(3.)));
    let session = cx.new(|_| Session::new(d));
    let long = |d: &mut Document, metres: f64| {
        d.rack_cables.update(id.as_str(), |c| c.length_ft = Some(LengthUnit::Metres.to_feet(metres)));
    };
    session.update(cx, |s, cx| s.edit("Length", cx, |d| long(d, 7.5)));
    session.read_with(cx, |s, _| {
        assert_eq!(s.aside().as_deref(), Some("1 cable is now an AOC, as it is too long for a DAC."));
    });
    // It is one already, so there is no news in it.
    session.update(cx, |s, cx| s.edit("Length", cx, |d| long(d, 10.)));
    session.read_with(cx, |s, _| assert_eq!(s.aside(), None));
}

#[gpui_kit::test]
fn other_edits_leave_lengths_alone(cx: &mut TestAppContext) {
    let session = cx.new(|_| Session::new(hall()));
    let edits: [fn(&mut Document); 5] = [
        |d| areas::put(d, &["a".into()], Some(&"hall".into()), Some(&"b".into())),
        in_row,
        |d| {
            d.locations.update("hall", |l| l.name = "Data hall".into());
        },
        // All of a room goes together.
        |d| areas::merge(d, &"hall".into(), &"store".into()),
        |d| areas::remove(d, &"store".into(), &areas::Fate::Stay),
    ];
    for edit in edits {
        session.update(cx, |s, cx| assert!(s.edit("Move", cx, edit)));
        session.read_with(cx, |s, _| {
            assert!(s.document().rack_cables.iter().all(|c| c.length_ft.is_some()) && s.aside().is_none());
        });
    }
}
