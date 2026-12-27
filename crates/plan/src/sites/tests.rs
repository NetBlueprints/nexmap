use nexmap_model::*;

use super::*;
use crate::testing::*;

const BY_SITE: Plan = Plan { level: Level::Site, zones: false };

/// About what a device takes up with its name and address.
fn covers(d: &Device) -> Rect {
    let c = d.bounds().center();
    let width = 67_f64.max(d.name.chars().count() as f64 * 6.6);
    Rect { x: c.x - width / 2., y: c.y - 34., width, height: 102. }
}

fn tidy(document: &Document, plan: Plan) -> Arranged {
    arrange(document, plan, covers, || true).unwrap()
}

fn area(document: &Document, group: &Group) -> Rect {
    let boxes = group.devices.iter().map(|id| covers(document.devices.get(id.as_str()).unwrap()));
    boxes.reduce(|a, b| a.union(&b)).unwrap()
}

fn crosses(way: &[Point], r: &Rect) -> bool {
    way.windows(2).any(|w| {
        let (x, y) = (w[0].x.min(w[1].x), w[0].y.min(w[1].y));
        let part = Rect { x, y, width: (w[0].x - w[1].x).abs(), height: (w[0].y - w[1].y).abs() };
        r.intersects(&part)
    })
}

/// Every site by itself, nothing on anything else, and no link to elsewhere through a
/// third site.
fn check(document: &Document) {
    let split = split(document, Level::Site);
    let areas: Vec<Rect> = split.groups.iter().map(|g| area(document, g)).collect();
    for (i, a) in areas.iter().enumerate() {
        for (j, b) in areas.iter().enumerate().skip(i + 1) {
            assert!(!a.intersects(b), "{} and {}", split.groups[i].name, split.groups[j].name);
        }
    }
    for g in &split.groups {
        let boxes: Vec<Rect> =
            g.devices.iter().map(|id| covers(document.devices.get(id.as_str()).unwrap())).collect();
        for (i, a) in boxes.iter().enumerate() {
            assert!(boxes[i + 1..].iter().all(|b| !a.intersects(b)), "names overlap in {}", g.name);
        }
    }
    for t in &split.ties {
        for id in &t.links {
            let l = document.links.get(id.as_str()).unwrap();
            let end = |id: &Id| document.devices.get(id.as_str()).unwrap().bounds().center();
            let mut way = vec![end(&l.source_id)];
            way.extend(l.waypoints.clone().unwrap());
            way.push(end(&l.target_id));
            assert!(
                way.windows(2).all(|w| w[0].x == w[1].x || w[0].y == w[1].y),
                "{id} runs square: {way:?}"
            );
            for (i, r) in areas.iter().enumerate() {
                assert!(i == t.ends.0 || i == t.ends.1 || !crosses(&way, r), "{id} runs through a site");
            }
            for d in document.devices.iter().filter(|d| !d.is_parked() && !l.touches(&d.id)) {
                assert!(!crosses(&way, &covers(d)), "{id} runs through {}", d.name);
            }
        }
    }
}

#[test]
fn the_example_is_what_it_says() {
    let d = example::enterprise();
    let parked = d.devices.iter().filter(|d| d.is_parked()).count();
    assert_eq!((d.devices.len() - parked, d.links.len(), d.racks.len(), parked), (90, 130, 2, 30));
    let split = split(&d, Level::Site);
    assert_eq!(split.places(), 10);
    assert_eq!(split.groups.last().map(|g| (g.name.as_str(), g.devices.len())), Some((NO_PLACE, 2)));
    let counted: usize = split.groups.iter().map(|g| g.devices.len()).sum();
    assert_eq!(counted, 90, "each device once");
}

#[test]
fn a_device_is_with_its_own_place_then_its_racks_then_its_words() {
    let mut d = design("switch:own switch:racked switch:words switch:none switch:deep", "own-racked");
    let place = |id: &str, name: &str, kind, up: Option<&str>| Location {
        id: id.into(),
        parent_id: up.map(Into::into),
        ..Location::new(name, kind)
    };
    d.locations.insert(place("a", "North", LocationKind::Site, None));
    d.locations.insert(place("a1", "Floor 1", LocationKind::Floor, Some("a")));
    d.locations.insert(place("a1r", "Room 4", LocationKind::Room, Some("a1")));
    d.locations.insert(place("b", "South", LocationKind::Site, None));
    d.racks.insert(Rack { id: "r".into(), location_id: Some("b".into()), ..Rack::new("R", 42) });
    d.devices.update("own", |x| (x.location_id, x.rack_id) = (Some("a".into()), Some("r".into())));
    d.devices.update("racked", |x| x.rack_id = Some("r".into()));
    d.devices.update("words", |x| x.location = Some(" south ".into()));
    d.devices.update("deep", |x| x.location_id = Some("a1r".into()));
    let names = |level| {
        let s = split(&d, level);
        s.groups.iter().map(|g| format!("{}: {}", g.name, g.devices.len())).collect::<Vec<_>>()
    };
    assert_eq!(names(Level::Site), ["North: 2", "South: 2", "Without a place: 1"]);
    assert_eq!(names(Level::Floor), ["North: 1", "North/Floor 1: 1", "South: 2", "Without a place: 1"]);
    assert_eq!(names(Level::Room)[1], "North/Floor 1/Room 4: 1");
    let s = split(&d, Level::Site);
    assert_eq!((s.ties.len(), s.neighbours(0)), (1, vec![(1, 1)]));
}

#[test]
fn each_site_stands_by_itself_with_links_between() {
    for zones in [false, true] {
        let before = example::enterprise();
        let done = tidy(&before, Plan { zones, ..BY_SITE });
        assert!(done.moved > 60);
        check(&done.document);
        assert_eq!(done.document.devices.len(), before.devices.len());
        assert_eq!(done.document.objects.len(), if zones { 10 } else { 0 });
        for o in done.document.objects.iter() {
            let held = done.document.devices.iter().filter(|d| o.bounds().contains(d.bounds().center()));
            let places: HashSet<_> = held.map(|d| d.location_id.clone()).collect();
            assert_eq!(places.len(), 1, "a zone holds its own site");
        }
    }
}

#[test]
fn doing_it_again_changes_nothing_and_a_small_edit_little() {
    for zones in [false, true] {
        let plan = Plan { zones, ..BY_SITE };
        let once = tidy(&example::enterprise(), plan).document;
        let twice = tidy(&once, plan);
        assert_eq!(twice.moved, 0);
        assert_eq!(twice.document, once);
        // One more device in a branch: the others keep their arrangement.
        let mut edited = once.clone();
        let near = once.devices.get("b3-cam").unwrap().clone();
        edited.devices.insert(Device { id: "new".into(), name: "new".into(), x: near.x + 160., ..near });
        let after = tidy(&edited, plan).document;
        check(&after);
        for g in split(&once, Level::Site).groups {
            let by: HashSet<(i64, i64)> = g
                .devices
                .iter()
                .map(|id| {
                    let (a, b) =
                        (once.devices.get(id.as_str()).unwrap(), after.devices.get(id.as_str()).unwrap());
                    ((b.x - a.x) as i64, (b.y - a.y) as i64)
                })
                .collect();
            assert_eq!(by.len(), 1, "{} moved as one", g.name);
        }
    }
}

#[test]
fn what_is_locked_stays() {
    let mut before = example::enterprise();
    for id in ["ho-core1", "b4-sw1", "North Carrier"] {
        before.devices.update(id, |d| d.locked = Some(true));
    }
    let done = tidy(&before, BY_SITE);
    assert_eq!(done.locked, 3);
    for id in ["ho-core1", "b4-sw1", "North Carrier"] {
        assert_eq!(done.document.devices.get(id), before.devices.get(id));
    }
    let boxes: Vec<Rect> = done.document.devices.iter().filter(|d| !d.is_parked()).map(covers).collect();
    for (i, a) in boxes.iter().enumerate() {
        assert!(boxes[i + 1..].iter().all(|b| !a.intersects(b)), "nothing lies on what is locked");
    }
    assert_eq!(tidy(&done.document, BY_SITE).moved, 0);
}

#[test]
fn a_site_that_stands_alone_keeps_its_arrangement_zones_notes_and_bends() {
    let mut before = example::enterprise();
    // The recovery site, arranged by hand far away, with a zone, a note and a bend.
    let ids: Vec<Id> = split(&before, Level::Site).groups[1].devices.clone();
    for (i, id) in ids.iter().enumerate() {
        before.devices.update(id.as_str(), |d| (d.x, d.y) = (9003. + 170. * (i % 3) as f64, 131. * i as f64));
    }
    let layer = layer(&before);
    let mut zone = CanvasObject::shape(
        Rect { x: 8950., y: -80., width: 560., height: 1200. },
        ShapeKind::Rect,
        layer.clone(),
    );
    zone.id = "mine".into();
    before.objects.insert(zone);
    before.links.update("rs-fw1=rs-core1", |l| l.waypoints = Some(vec![Point { x: 9100., y: 40. }]));
    let done = tidy(&before, BY_SITE).document;
    let first = |d: &Document| d.devices.get(ids[0].as_str()).map(|d| (d.x, d.y)).unwrap();
    let by = (first(&done).0 - first(&before).0, first(&done).1 - first(&before).1);
    assert!(by.0 < -1000.);
    for id in &ids {
        let (a, b) = (before.devices.get(id.as_str()).unwrap(), done.devices.get(id.as_str()).unwrap());
        assert_eq!((b.x - a.x, b.y - a.y), by);
    }
    let (a, b) = (before.objects.get("mine").unwrap(), done.objects.get("mine").unwrap());
    assert_eq!((b.x - a.x, b.y - a.y, b.width), (by.0, by.1, a.width));
    let bend = done.links.get("rs-fw1=rs-core1").unwrap().waypoints.clone().unwrap()[0];
    assert_eq!((bend.x, bend.y), (9100. + by.0, 40. + by.1));
}

#[test]
fn zones_and_notes_of_a_mixed_up_site_go_with_it() {
    let mut before = example::enterprise();
    let layer = layer(&before);
    let core = before.devices.get("ho-core1").unwrap().bounds();
    let mut zone = CanvasObject::shape(
        Rect { x: core.x - 10., y: core.y - 10., width: 90., height: 70. },
        ShapeKind::Rect,
        layer.clone(),
    );
    zone.id = "z".into();
    before.objects.insert(zone);
    let everything = CanvasObject::shape(
        Rect { x: -500., y: -500., width: 90_000., height: 90_000. },
        ShapeKind::Rect,
        layer,
    );
    before.objects.insert(everything.clone());
    let done = tidy(&before, BY_SITE);
    assert_eq!(done.shared_zones, 1);
    assert_eq!(done.document.objects.get(everything.id.as_str()), Some(&everything));
    let zone = done.document.objects.get("z").unwrap().bounds();
    let held: Vec<&str> = done
        .document
        .devices
        .iter()
        .filter(|d| zone.contains(d.bounds().center()))
        .map(|d| d.id.as_str())
        .collect();
    assert_eq!(held, ["ho-core1"]);
    assert_eq!(tidy(&done.document, BY_SITE).document, done.document);
}

#[test]
fn it_stops_when_asked_and_copes_with_little() {
    assert!(arrange(&example::enterprise(), BY_SITE, covers, || false).is_none());
    let calls = std::cell::Cell::new(0);
    let some = || {
        calls.set(calls.get() + 1);
        calls.get() < 5
    };
    assert!(arrange(&example::enterprise(), BY_SITE, covers, some).is_none());
    for d in [Document::new("Empty"), design("switch:a switch:b", "a-b")] {
        assert_eq!(tidy(&d, BY_SITE).moved, 0);
    }
    assert_eq!(overview(&Document::new("Empty"), &Split::default()), Overview::default());
}

#[test]
fn the_overview_has_a_card_for_each_and_a_line_for_each_tie() {
    let d = example::enterprise();
    let s = split(&d, Level::Site);
    let o = overview(&d, &s);
    assert_eq!((o.cards.len(), o.lines.len()), (s.groups.len(), s.ties.len()));
    for (i, a) in o.cards.iter().enumerate() {
        assert!(o.cards[i + 1..].iter().all(|b| !a.intersects(b)));
        let own = |t: &Tie| t.ends.0 == i || t.ends.1 == i;
        assert!(s.ties.iter().zip(&o.lines).all(|(t, line)| own(t) || !crosses(line, a)));
    }
    assert!(o.cards.iter().all(|c| c.y >= o.cards[10].y), "providers are at the top");
}

#[test]
fn a_large_design_is_tidy_soon() {
    let d = example::many(50, 100);
    let start = std::time::Instant::now();
    let done = tidy(&d, Plan { zones: true, ..BY_SITE });
    println!("tidied 5,000 devices in {:?}", start.elapsed());
    check(&done.document);
    let start = std::time::Instant::now();
    let s = split(&d, Level::Site);
    let parts = start.elapsed();
    overview(&d, &s);
    println!("split in {parts:?}, overview in {:?}", start.elapsed() - parts);
}

#[test]
fn a_place_in_words_is_of_the_site_it_begins_with() {
    let mut document = Document::new("Words");
    for (name, place) in [("a", "Head Office, First, Closet"), ("b", "head office, Second"), ("c", "Barn")] {
        let mut device = Device::new(DeviceType::Switch, 0., 0., Id::from("layer"));
        (device.name, device.location) = (name.into(), Some(place.into()));
        document.devices.insert(device);
    }
    let groups = |level| {
        let split = split(&document, level);
        split.groups.iter().map(|g| (g.name.clone(), g.devices.len())).collect::<Vec<_>>()
    };
    assert_eq!(groups(Level::Site), [("Barn".to_owned(), 1), ("Head Office".to_owned(), 2)]);
    assert_eq!(groups(Level::Floor).len(), 3);
}
