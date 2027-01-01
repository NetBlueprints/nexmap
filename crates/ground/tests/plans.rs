//! Scale, pictures, drawing rooms, placing and finding, on a made-up office.

#![allow(clippy::unwrap_used)]

use nexmap_engine::LengthUnit;
use nexmap_ground::{
    Refusal, find, outlines, picture,
    placing::{self, Offer},
    plans::{self, Lies, Start},
    samples::office,
    shape::Fault,
    sheet::{Aim, Hit, Sheet, Sizes, To},
    units,
};
use nexmap_model::*;

fn at(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn dev(id: &str) -> SpotThing {
    SpotThing::device(id.into())
}

fn made(word: &str, width: f64, height: f64) -> Picture {
    let word = ["QUFB", "QUFC", "QUFD"][word.len() % 3];
    picture::keep(&format!("data:image/png;base64,{word}"), width, height).unwrap()
}

fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).hypot(a.y - b.y) < 1e-6
}

#[test]
fn a_length_between_two_points_gives_the_scale_and_moves_nothing() {
    let mut doc = office();
    let plan = Id::from("plan");
    plans::clear_scale(&mut doc, &plan).unwrap();
    assert_eq!(plans::metres(doc.floor_plans.get("plan").unwrap(), at(0., 0.), at(500., 0.)), None);
    let before = (doc.spots.clone(), doc.room_outlines.clone());
    let metres = units::read("32 ft 9.7 in", LengthUnit::Metres).unwrap();
    let sized = plans::set_scale(&mut doc, &plan, at(100., 100.), at(1100., 100.), metres).unwrap();
    assert_eq!(units::show(sized.width, LengthUnit::Metres), "20 m");
    let long = plans::metres(doc.floor_plans.get("plan").unwrap(), at(0., 0.), at(300., 400.)).unwrap();
    assert_eq!(units::show(long, LengthUnit::Metres), "5 m");
    assert_eq!((doc.spots.clone(), doc.room_outlines.clone()), before);

    // A slip of the unit is noticed, and changes nothing.
    let slip = plans::set_scale(&mut doc, &plan, at(0., 0.), at(1000., 0.), 0.01);
    assert_eq!(
        slip.unwrap_err().to_string(),
        "The whole floor would be 0.02 m by 0.01 m then, which cannot be right. Check the length and its unit."
    );
    let close = plans::set_scale(&mut doc, &plan, at(5., 5.), at(5.5, 5.), 1.);
    assert_eq!(close, Err(Refusal::TooClose));
    assert!(plans::set_scale(&mut doc, &plan, at(0., 0.), at(f64::NAN, 5.), 1.).is_err());
    assert!(plans::set_scale(&mut doc, &plan, at(0., 0.), at(900., 5.), f64::NAN).is_err());
    assert_eq!(doc.floor_plans.get("plan").unwrap().metres_per_unit, Some(sized.metres_per_unit));
}

#[test]
fn north_is_kept_in_one_turn() {
    let mut doc = office();
    for (said, kept) in
        [(Some(-90.), Some(270.)), (Some(-1e-20), Some(0.)), (Some(f64::NAN), None), (None, None)]
    {
        plans::set_north(&mut doc, &"plan".into(), said).unwrap();
        assert_eq!(doc.floor_plans.get("plan").unwrap().north, kept);
    }
}

#[test]
fn a_new_plan_is_as_large_as_its_picture_or_as_said() {
    let mut doc = office();
    let one = made("a", 1600., 900.);
    let id = plans::add(&mut doc, Some(&"upper".into()), Start::Picture(&one)).unwrap();
    let plan = doc.floor_plans.get(id.as_str()).unwrap();
    assert_eq!((plan.width, plan.height, plan.metres_per_unit), (1600., 900., None));
    assert_eq!(plans::title(&doc, plan), "Harbour/North wing/First floor");
    assert_eq!(plans::building(&doc, plan).unwrap().name, "North wing");
    let small = plans::add(&mut doc, None, Start::Sized { width: 12., height: 8.5 }).unwrap();
    let plan = doc.floor_plans.get(small.as_str()).unwrap();
    assert_eq!((plan.width, plan.height, plan.metres_per_unit), (1200., 850., Some(0.01)));
    assert_eq!(plans::title(&doc, plan), "Floor without a name");
    let order = |doc: &Document| plans::in_order(doc).iter().map(|p| p.id.to_string()).collect::<Vec<_>>();
    assert_eq!(order(&doc), ["plan", id.as_str(), small.as_str()]);
    plans::move_before(&mut doc, &small, Some(&"plan".into())).unwrap();
    assert_eq!(order(&doc), [small.as_str(), "plan", id.as_str()]);
    plans::move_before(&mut doc, &small, None).unwrap();
    assert_eq!(order(&doc), ["plan", id.as_str(), small.as_str()]);
    let floors: Vec<String> = plans::floors_to_choose(&doc).into_iter().map(|c| c.reason).collect();
    assert_eq!(floors, ["Has a plan already"; 2]);

    for (width, height) in [(0., 5.), (-3., 5.), (f64::NAN, 5.), (1e9, 5.), (0.01, 0.01)] {
        assert!(plans::add(&mut doc, None, Start::Sized { width, height }).is_err(), "{width} by {height}");
    }
    assert_eq!(plans::add(&mut doc, Some(&"gone".into()), Start::Empty), Err(Refusal::NoPlace));
    let heavy = Picture { id: "other".into(), href: "A".repeat(MOST_PICTURES / 3 * 4 + 9).into(), ..one };
    let refused = plans::add(&mut doc, None, Start::Picture(&heavy)).unwrap_err();
    assert!(refused.to_string().contains("20 MB"), "{refused}");
    assert_eq!(doc.floor_plans.len(), 3);
}

#[test]
fn another_picture_takes_the_place_of_the_first_and_everything_stays() {
    let mut doc = office();
    let plan = Id::from("plan");
    let kept = |doc: &Document| {
        let p = doc.floor_plans.get("plan").unwrap();
        (doc.spots.clone(), doc.room_outlines.clone(), p.metres_per_unit, p.width, p.height)
    };
    let before = kept(&doc);
    // The first one, on a plan that has rooms already, fits onto the sheet.
    assert_eq!(plans::set_picture(&mut doc, &plan, &made("a", 1000., 1000.)), Ok(Lies::Check));
    let corners = |doc: &Document| plans::picture_corners(doc, doc.floor_plans.get("plan").unwrap()).unwrap();
    assert_eq!((corners(&doc)[0], corners(&doc)[2]), (at(350., 0.), at(1650., 1300.)));
    // One twice as sharp, of the same proportions, lies exactly there.
    let old = corners(&doc);
    assert_eq!(plans::set_picture(&mut doc, &plan, &made("bb", 2000., 2000.)), Ok(Lies::Same));
    assert!(corners(&doc).iter().zip(old).all(|(a, b)| near(*a, b)));
    assert_eq!(kept(&doc), before);
    // One that is longer is not cut off: the sheet gets longer too, and nothing else moves.
    assert_eq!(plans::set_picture(&mut doc, &plan, &made("ccc", 2000., 3000.)), Ok(Lies::Check));
    let now = kept(&doc);
    assert_eq!((&now.0, &now.1, now.2, now.3), (&before.0, &before.1, before.2, before.3));
    assert_eq!((now.4, corners(&doc)[2]), (1950., at(1650., 1950.)));
    // What was under it before goes with the file. The design stays small.
    let saved = load(to_json(&doc).unwrap().as_bytes()).unwrap().document;
    assert_eq!(saved.assets.len(), 1);
    plans::remove_picture(&mut doc, &plan).unwrap();
    assert_eq!(kept(&doc), now);
}

#[test]
fn a_picture_is_lined_up_by_two_points() {
    let mut doc = office();
    let plan = Id::from("plan");
    plans::set_picture(&mut doc, &plan, &made("a", 1000., 650.)).unwrap();
    let lies = |doc: &Document| doc.floor_plans.get("plan").unwrap().picture.clone().unwrap();
    let rack = |doc: &Document| doc.spots.get("spot-rack-1").unwrap().at();
    let first = rack(&doc);
    // Two marks of the picture, and where they should be.
    let marks = [at(100., 100.), at(700., 400.)];
    let from = marks.map(|m| lies(&doc).onto_plan(m));
    let to = [at(300., 250.), at(500., 1400.)];
    plans::line_up(&mut doc, &plan, from, to).unwrap();
    let now = lies(&doc);
    // The sheet got larger, so that nothing of the picture is cut off. The rooms and things
    // went with it.
    assert!(!plans::is_cropped(&doc, doc.floor_plans.get("plan").unwrap()));
    let on = |doc: &Document, p: Point| at(p.x + rack(doc).x - first.x, p.y + rack(doc).y - first.y);
    assert!(rack(&doc) != first);
    assert!(marks.iter().zip(to).all(|(m, t)| near(now.onto_plan(*m), on(&doc, t))), "{now:?}");
    assert!(now.turn.is_some());
    // Back again, it is as it was.
    let (there, back) = (to.map(|p| on(&doc, p)), from.map(|p| on(&doc, p)));
    plans::line_up(&mut doc, &plan, there, back).unwrap();
    assert!(near(lies(&doc).onto_plan(marks[1]), on(&doc, from[1])) && lies(&doc).turn.is_none());
    assert_eq!(plans::line_up(&mut doc, &plan, [to[0]; 2], from), Err(Refusal::TooClose));
}

#[test]
fn a_hand_that_is_not_steady_turns_no_picture() {
    let (a, to) = (at(100., 100.), [at(300., 250.), at(700., 250.)]);
    let long = 2f64.hypot(100.);
    // Two beside it on a hundred: that is no turn, also when all is turned by a quarter.
    for (b, meant) in [(at(200., 102.), at(100. + long, 100.)), (at(98., 200.), at(100., 100. + long))] {
        let [first, second] = plans::not_quite([a, b], to, 2.5);
        assert!(first == a && near(second, meant), "{second:?}");
        assert_eq!(plans::not_quite([a, b], to, 1.5), [a, b]);
    }
    assert_eq!(plans::not_quite([a, at(200., 106.)], to, 2.5), [a, at(200., 106.)]);
    assert_eq!(plans::not_quite([a, at(200., 100.)], to, 2.5), [a, at(200., 100.)]);
}

#[test]
fn a_room_is_drawn_by_clicking_and_is_square() {
    let doc = office();
    let sheet = Sheet::new(&doc, &"plan".into()).unwrap();
    let mut draft = outlines::Draft::default();
    let mut click = |x: f64, y: f64| {
        let corners = draft.corners().to_vec();
        let last = corners.last().copied();
        let aim = Aim {
            at: at(x, y),
            reach: 12.,
            from: last.as_slice(),
            before: (corners.len() > 1).then(|| (corners[corners.len() - 2], corners[corners.len() - 1])),
            first: corners.first().copied().filter(|_| corners.len() > 2),
            leave_out: None,
        };
        let snapped = sheet.snap(&aim);
        (draft.go(snapped.at, 12.), snapped)
    };
    // The free space between the reception and the kitchen, clicked by a hand that shakes.
    let (_, first) = click(644., 767.);
    assert_eq!((first.at, first.to.as_slice()), (at(640., 760.), &[To::Corner][..]));
    let (_, second) = click(1412., 768.);
    assert_eq!(second.at, at(1420., 760.), "the corner of the open office and the kitchen");
    let (_, third) = click(1416., 1100.);
    assert_eq!(third.at.x, 1420., "along the wall of the kitchen");
    let (_, fourth) = click(645., 1106.);
    assert_eq!(fourth.at, at(640., 1100.), "square both ways");
    let (done, last) = click(646., 764.);
    assert_eq!((done, last.to.as_slice()), (Ok(outlines::Drawn::Closed), &[To::First][..]));
    assert_eq!(draft.corners(), [at(640., 760.), at(1420., 760.), at(1420., 1100.), at(640., 1100.)]);

    let mut doc = doc.clone();
    let room = outlines::new_room(&mut doc, &"plan".into(), " Hall ").unwrap();
    assert_eq!(plans::title(&doc, doc.floor_plans.get("plan").unwrap()), "Harbour/North wing/Ground floor");
    let outline = outlines::draw(&mut doc, &"plan".into(), draft.corners(), Some(&room)).unwrap();
    assert_eq!(doc.outline_at(&"plan".into(), at(900., 900.)).unwrap().id, outline);
    assert_eq!(doc.locations.get(room.as_str()).unwrap().parent_id, Some("ground".into()));
}

#[test]
fn a_wall_may_be_square_to_a_wall_that_is_askew() {
    let doc = office();
    let sheet = Sheet::new(&doc, &"plan".into()).unwrap();
    let (a, b) = (at(1000., 800.), at(1080., 840.));
    let aim = Aim {
        at: at(1061., 881.),
        reach: 8.,
        from: &[b],
        before: Some((a, b)),
        first: None,
        leave_out: None,
    };
    let found = sheet.snap(&aim);
    let dot = (found.at.x - b.x) * (b.x - a.x) + (found.at.y - b.y) * (b.y - a.y);
    assert!(dot.abs() < 1e-6 && found.to == [To::Square(b)], "{found:?}");
    // A little further away nothing pulls.
    let free = sheet.snap(&Aim { at: at(1030., 895.), ..aim });
    assert_eq!((free.at, free.to.len()), (at(1030., 895.), 0));
    // Points in one place, and points that are none, are no reason to stop.
    let odd = Aim {
        at: at(f64::NAN, 1.),
        reach: 8.,
        from: &[b, b],
        before: Some((b, b)),
        first: Some(b),
        leave_out: None,
    };
    sheet.snap(&odd);
}

#[test]
fn walls_that_cross_are_refused_and_nothing_changes() {
    let mut draft = outlines::Draft::default();
    for (x, y) in [(0., 0.), (90., 0.), (90., 90.)] {
        assert_eq!(draft.go(at(x, y), 5.), Ok(outlines::Drawn::Corner));
    }
    assert_eq!(draft.go(at(90., 90.), 5.), Ok(outlines::Drawn::Nothing));
    assert_eq!(draft.go(at(40., -20.), 5.), Err(Fault::Crosses));
    assert_eq!(draft.corners().len(), 3);
    assert!(draft.back() && draft.corners().len() == 2);

    let mut doc = office();
    let own = Id::from("outline-meeting");
    let before = doc.clone();
    let wrong = outlines::move_corner(&mut doc, &own, 0, at(950., 600.)).unwrap_err();
    assert_eq!(wrong.to_string(), "This wall would cross or touch another wall of the same room.");
    assert_eq!(doc, before);
    assert_eq!(outlines::add_corner(&mut doc, &own, 0, at(480., 380.)), Ok(1));
    assert_eq!(doc.room_outlines.get("outline-meeting").unwrap().corners[1], at(480., 380.));
    outlines::remove_corner(&mut doc, &own, 1).unwrap();
    assert_eq!(doc, before);
    outlines::move_wall(&mut doc, &own, 3, at(-20., 0.)).unwrap();
    let corners = &doc.room_outlines.get("outline-meeting").unwrap().corners;
    assert_eq!((corners[0].x, corners[3].x, corners[1].x), (40., 40., 900.));
    outlines::remove_corner(&mut doc, &own, 1).unwrap();
    let few = outlines::remove_corner(&mut doc, &own, 1);
    assert_eq!(few, Err(Refusal::Outline(Fault::TooFew)));
    for corner in [7, usize::MAX - 1] {
        outlines::move_corner(&mut doc, &own, corner, at(0., 0.)).unwrap();
        outlines::move_wall(&mut doc, &own, corner, at(9., 9.)).unwrap();
        outlines::remove_corner(&mut doc, &own, corner).unwrap();
    }
}

#[test]
fn an_outline_that_a_damaged_file_left_crossed_can_be_mended() {
    let mut doc = office();
    let bow = [at(0., 0.), at(90., 90.), at(90., 0.), at(0., 90.), at(-40., 45.)];
    let id = doc.room_outlines.at(0).unwrap().id.clone();
    doc.room_outlines.update(id.as_str(), |o| o.corners = bow.into());
    outlines::move_corner(&mut doc, &id, 4, at(-30., 45.)).unwrap();
    outlines::move_corner(&mut doc, &id, 1, at(90., -10.)).unwrap();
    outlines::move_corner(&mut doc, &id, 2, at(90., 80.)).unwrap();
    assert!(outlines::move_corner(&mut doc, &id, 2, at(20., -50.)).is_err(), "sound now, and stays so");
}

#[test]
fn rooms_to_choose_begin_with_those_that_wait_to_be_drawn() {
    let mut doc = office();
    outlines::remove(&mut doc, &"outline-kitchen".into());
    let list = outlines::rooms_to_choose(&doc, &"plan".into(), &[]);
    let short: Vec<(&str, &str)> =
        list.iter().map(|c| (c.name.rsplit('/').next().unwrap(), c.reason.as_str())).collect();
    assert_eq!(short.len(), 6, "all of them");
    assert_eq!(short[0], ("Kitchen", "On this floor, not drawn yet \u{b7} 1 thing"));
    assert_eq!(short[5], ("Archive", "On another floor"));
    assert!(doc.locations.contains("kitchen"), "the room outlives its outline");
}

#[test]
fn placing_offers_the_room_and_never_sets_it() {
    let mut doc = office();
    let plan = Id::from("plan");
    let kitchen = at(1700., 900.);
    let put = placing::put(&mut doc, &plan, &dev("spare"), kitchen).unwrap();
    assert_eq!(put.offer, Offer::Set("kitchen".into()));
    assert_eq!(doc.devices.get("spare").unwrap().location_id, None);
    placing::accept(&mut doc, &dev("spare"), &"kitchen".into()).unwrap();
    assert_eq!(placing::offer(&doc, &dev("spare"), &plan, kitchen), Offer::Nothing);
    // It goes to another room, and stays one thing with one spot.
    let again = placing::put(&mut doc, &plan, &dev("spare"), at(300., 1000.)).unwrap();
    assert_eq!(again.spot, put.spot);
    assert_eq!(again.offer, Offer::Change { from: "kitchen".into(), to: "reception".into() });
    assert_eq!(doc.devices.get("spare").unwrap().location_id, Some("kitchen".into()));
    doc.devices.update("spare", |d| d.location_id = Some("ground".into()));
    let more = placing::offer(&doc, &dev("spare"), &plan, at(300., 1000.));
    assert_eq!(more, Offer::Narrow { from: "ground".into(), to: "reception".into() });
    // In no room, or in one without a name, there is nothing to say.
    assert_eq!(placing::offer(&doc, &dev("spare"), &plan, at(1000., 1000.)), Offer::Nothing);
    outlines::set_room(&mut doc, &"outline-reception".into(), None).unwrap();
    assert_eq!(placing::offer(&doc, &dev("spare"), &plan, at(300., 1000.)), Offer::Nothing);
}

/// An empty floor with a list of equipment, whose rooms are only words.
fn listed() -> (Document, Id) {
    let mut doc = Document::new("Office");
    let plan = plans::begin(&mut doc, (20., 10.)).unwrap();
    let layer = doc.layers.at(0).unwrap().id.clone();
    for (id, words) in [
        ("desk-1", "Open office"),
        ("desk-2", " open  OFFICE "),
        ("copier", "Copy room"),
        ("spare", ""),
        ("screen", "Meeting"),
    ] {
        let mut device = Device::new(DeviceType::EndUser, 0., 0., layer.clone());
        (device.id, device.name) = (id.into(), id.into());
        device.location = (!words.is_empty()).then(|| words.into());
        doc.devices.insert(device);
    }
    (doc, plan)
}

fn walls(x: f64) -> [Point; 4] {
    [at(x, 0.), at(x + 400., 0.), at(x + 400., 400.), at(x, 400.)]
}

#[test]
fn a_room_of_a_list_is_the_drawn_room_of_that_name() {
    let (mut doc, plan) = listed();
    for (id, x) in [("desk-1", 50.), ("desk-2", 150.), ("copier", 250.), ("spare", 350.), ("screen", 900.)] {
        placing::put(&mut doc, &plan, &dev(id), at(x, 100.)).unwrap();
    }
    // The rooms of the list are offered, with the one on top that most of what stands here names.
    let list = outlines::rooms_to_choose(&doc, &plan, &walls(0.));
    let short: Vec<(&str, &str)> = list.iter().map(|c| (c.name.as_str(), c.reason.as_str())).collect();
    assert_eq!(
        short,
        [
            ("Open office", "In your list, not drawn yet \u{b7} 2 things here belong to it"),
            ("Copy room", "In your list, not drawn yet \u{b7} 1 thing here belongs to it"),
            ("Meeting", "In your list, not drawn yet \u{b7} 1 thing"),
        ]
    );
    let far = outlines::rooms_to_choose(&doc, &plan, &walls(500.));
    assert_eq!((far[0].name.as_str(), &far[1].name[..]), ("Meeting", "Open office"));

    let room = outlines::new_room(&mut doc, &plan, "Open office").unwrap();
    let outline = outlines::draw(&mut doc, &plan, &walls(0.), Some(&room)).unwrap();
    let settled = placing::settle(&mut doc, &outline);
    // Both desks and the one of which nothing was said. The copier is said to be elsewhere.
    assert_eq!((settled.here, settled.elsewhere), (3, vec![dev("copier")]));
    let home = |doc: &Document, id: &str| doc.devices.get(id).unwrap().location_id.clone();
    assert_eq!(home(&doc, "desk-2"), Some(room.clone()));
    assert_eq!(home(&doc, "spare"), Some(room.clone()));
    assert_eq!(home(&doc, "copier"), None);
    assert_eq!(doc.devices.get("desk-2").unwrap().location.as_deref(), Some(" open  OFFICE "));
    let asked = placing::offer(&doc, &dev("copier"), &plan, at(250., 100.));
    assert_eq!(asked, Offer::Said { words: "Copy room".into(), to: room.clone() });
    // The room of the other is drawn as well, and it is asked about a place that exists.
    let copy = outlines::new_room(&mut doc, &plan, "copy ROOM").unwrap();
    let asked = placing::offer(&doc, &dev("copier"), &plan, at(250., 100.));
    assert_eq!(asked, Offer::Change { from: copy.clone(), to: room });
    assert!(placing::belongs(&doc, &dev("copier"), &copy));
    assert!(outlines::rooms_to_choose(&doc, &plan, &[]).iter().all(|c| c.name != "Copy room"));
}

#[test]
fn a_room_of_a_list_does_not_repeat_the_places_it_is_in() {
    const WORDS: &str = "Finch Lane, Ground floor, Reception";
    let (mut doc, plan) = listed();
    let site = Location::new("Finch Lane", LocationKind::Site);
    let floor =
        Location { parent_id: Some(site.id.clone()), ..Location::new("Ground floor", LocationKind::Floor) };
    doc.floor_plans.update(plan.as_str(), |p| p.location_id = Some(floor.id.clone()));
    let floor_id = floor.id.clone();
    doc.locations.insert(site);
    doc.locations.insert(floor);
    for id in ["desk-1", "desk-2"] {
        doc.devices.update(id, |d| d.location = Some(WORDS.into()));
    }
    let places = doc.locations.len();
    let room = outlines::new_room(&mut doc, &plan, WORDS).unwrap();
    let outline = outlines::draw(&mut doc, &plan, &walls(500.), Some(&room)).unwrap();
    placing::settle(&mut doc, &outline);
    let made = doc.locations.get(room.as_str()).unwrap();
    assert_eq!((made.name.as_str(), &made.parent_id), ("Reception", &Some(floor_id)));
    // All whose words say the long name are in it, and the words stay.
    for id in ["desk-1", "desk-2"] {
        let desk = doc.devices.get(id).unwrap();
        assert_eq!((desk.location_id.as_ref(), desk.location.as_deref()), (Some(&room), Some(WORDS)));
    }
    // What comes later with the same words belongs there too, and makes no second room.
    doc.devices.update("spare", |d| d.location = Some(WORDS.into()));
    assert!(placing::belongs(&doc, &dev("spare"), &room));
    assert_eq!(outlines::new_room(&mut doc, &plan, WORDS).unwrap(), room);
    assert_eq!(doc.locations.len(), places + 1);
    // Nothing is cut that the places above do not carry.
    for name in ["Ground floor", "Mill Road, Reception", "Copy room"] {
        let id = outlines::new_room(&mut doc, &plan, name).unwrap();
        assert_eq!(doc.locations.get(id.as_str()).unwrap().name, name);
    }
}

#[test]
fn what_comes_after_its_room_needs_no_question() {
    let (mut doc, plan) = listed();
    let room = outlines::new_room(&mut doc, &plan, "OPEN office").unwrap();
    outlines::draw(&mut doc, &plan, &walls(0.), Some(&room)).unwrap();
    let put = placing::put(&mut doc, &plan, &dev("desk-1"), at(50., 100.)).unwrap();
    assert_eq!(put.offer, Offer::Nothing);
    assert_eq!(doc.devices.get("desk-1").unwrap().location_id, Some(room.clone()));
    // And the rest of the room is known to belong there without having been put anywhere.
    let filled = placing::put_all(&mut doc, &plan, &room, &|_| 40f64.into()).unwrap();
    assert_eq!(filled.spots.len(), 1);
    assert_eq!(doc.spots.get(filled.spots[0].as_str()).unwrap().what, dev("desk-2"));
    // Two rooms of one name: it is the one it stands in.
    let twin = outlines::new_room(&mut doc, &plan, "Meeting").unwrap();
    outlines::new_room(&mut doc, &plan, "Meeting").unwrap();
    outlines::draw(&mut doc, &plan, &walls(500.), Some(&twin)).unwrap();
    let put = placing::put(&mut doc, &plan, &dev("screen"), at(700., 100.)).unwrap();
    assert_eq!(put.offer, Offer::Nothing);
    assert_eq!(doc.devices.get("screen").unwrap().location_id, Some(twin));
}

#[test]
fn a_rack_goes_to_a_room_as_in_the_rack_designer_and_takes_its_gear_along() {
    let mut doc = office();
    let plan = Id::from("plan");
    let rack = SpotThing::rack("rack-2".into());
    let put = placing::put(&mut doc, &plan, &rack, at(1700., 900.)).unwrap();
    assert_eq!(put.offer, Offer::Change { from: "server".into(), to: "kitchen".into() });
    placing::accept(&mut doc, &rack, &"kitchen".into()).unwrap();
    assert_eq!(doc.racks.get("rack-2").unwrap().location_id, Some("kitchen".into()));

    let there = placing::whereabouts(&doc, &dev("switch")).unwrap();
    assert_eq!((there.at, there.rack), (at(1540., 260.), Some("rack-1".into())));
    let refused = placing::put(&mut doc, &plan, &dev("switch"), at(9., 9.)).unwrap_err();
    assert_eq!(
        refused.to_string(),
        "Switch 1 is in Rack 1. Place the rack, and all that is in it goes along."
    );
    // A device that is put into a rack waits there, and is back at its spot when it is out.
    doc.devices.update("printer", |d| d.rack_id = Some("rack-1".into()));
    assert_eq!(placing::whereabouts(&doc, &dev("printer")).unwrap().at, at(1540., 260.));
    let shown = |doc: &Document| Sheet::new(doc, &"plan".into()).unwrap().spots.len();
    let count = shown(&doc);
    doc.devices.update("printer", |d| d.rack_id = None);
    assert_eq!(
        (placing::whereabouts(&doc, &dev("printer")).unwrap().at, shown(&doc)),
        (at(1260., 180.), count + 1)
    );
}

#[test]
fn what_is_not_placed_begins_with_what_belongs_here() {
    let doc = office();
    let list = placing::not_placed(&doc, Some(&"plan".into()), None);
    let short: Vec<(&str, &str)> = list.iter().map(|w| (w.name.as_str(), w.reason.as_str())).collect();
    let here = "In Meeting room";
    assert_eq!(
        short,
        [
            ("Camera 2", here),
            ("Conference phone", here),
            ("Room tablet", here),
            ("Wall screen", here),
            ("Camera 3", "No place yet"),
            ("Internet", "No place yet"),
        ]
    );
    // What nobody would look for on a plan is told apart, and is always at the end.
    let nowhere: Vec<bool> = list.iter().map(|w| w.nowhere).collect();
    assert_eq!(nowhere, [false, false, false, false, false, true]);
    // Without a plan everything is there too, and so it is in a design without plans.
    assert_eq!(placing::not_placed(&doc, None, None).len(), 6);
    let mut bare = doc.clone();
    bare.remove_floor_plan(&"plan".into());
    assert_eq!(placing::not_placed(&bare, None, None).len(), 17);
}

/// No two of the squares lie on each other.
fn are_apart(all: &[(Point, f64)]) -> bool {
    all.iter().enumerate().all(|(i, (a, s))| {
        all[..i].iter().all(|(b, t)| {
            (a.x - b.x).abs() >= (s + t) / 2. * 0.98 || (a.y - b.y).abs() >= (s + t) / 2. * 0.98
        })
    })
}

#[test]
fn all_of_a_room_is_put_in_it_in_rows_and_on_top_of_nothing() {
    let mut doc = office();
    let (plan, room) = (Id::from("plan"), Id::from("office"));
    for n in 0..60 {
        let device = Device::new(DeviceType::EndUser, 0., 0., doc.layers.at(0).unwrap().id.clone());
        let id = Id::from(format!("new-{n}"));
        doc.devices.insert(Device { id, name: format!("PC {n}"), location_id: Some(room.clone()), ..device });
    }
    doc.racks.insert(Rack { id: "new".into(), location_id: Some(room.clone()), ..Rack::new("Rack 9", 12) });
    let size = |what: &SpotThing| if what.kind == SpotKind::Rack { 100. } else { 70. };
    let body = |what: &SpotThing| placing::Body::from(size(what));
    let filled = placing::put_all(&mut doc, &plan, &room, &body).unwrap();
    assert_eq!((filled.spots.len(), filled.left), (61, 0));
    let outline = doc.room_outlines.get("outline-office").unwrap();
    let all: Vec<(Point, f64)> = doc.spots.iter().map(|s| (s.at(), size(&s.what))).collect();
    assert!(are_apart(&all));
    for id in &filled.spots {
        let spot = doc.spots.get(id.as_str()).unwrap();
        let side = size(&spot.what) * 0.98;
        let own = Rect { x: spot.x - side / 2., y: spot.y - side / 2., width: side, height: side };
        assert!(nexmap_ground::shape::holds(outline, own), "{own:?}");
        assert_eq!(placing::offer(&doc, &spot.what, &plan, spot.at()), Offer::Nothing);
    }
    // Once more there is nothing left to do.
    assert_eq!(placing::put_all(&mut doc, &plan, &room, &body).unwrap(), Default::default());

    // What does not fit is said, and stays in the list.
    let mut doc = office();
    let filled = placing::put_all(&mut doc, &plan, &"meeting".into(), &|_| 220f64.into()).unwrap();
    assert_eq!((filled.spots.len(), filled.left), (3, 1));
    let missing = placing::put_all(&mut doc, &plan, &"archive".into(), &body);
    assert_eq!(missing, Err(Refusal::NoOutline));
    // Sizes that make no sense do not stop it.
    for size in [0., f64::NAN, 1e-9, -4., f64::INFINITY] {
        placing::put_all(&mut doc.clone(), &plan, &"meeting".into(), &|_| size.into()).unwrap();
    }
}

/// On a small screen the names take more room than the things.
#[test]
fn all_of_a_room_stands_off_its_walls_with_room_for_every_name() {
    let mut doc = office();
    let (plan, room) = (Id::from("plan"), Id::from("meeting"));
    let outline = doc.room_outlines.get("outline-meeting").unwrap().clone();
    let bounds = outline.bounds().unwrap();
    // Two of these names are half as wide as the room.
    let body = placing::Body { side: bounds.width / 12., name: (bounds.width / 2.6, bounds.height / 20.) };
    let filled = placing::put_all(&mut doc, &plan, &room, &|_| body).unwrap();
    assert_eq!((filled.spots.len(), filled.left), (4, 0));
    let own: Vec<Rect> = filled
        .spots
        .iter()
        .map(|id| {
            let at = doc.spots.get(id.as_str()).unwrap().at();
            let wide = body.name.0;
            let height = body.side + body.name.1;
            Rect { x: at.x - wide / 2., y: at.y - body.side / 2., width: wide, height }
        })
        .collect();
    let wall = body.side * 0.25;
    for (i, a) in own.iter().enumerate() {
        let round =
            Rect { x: a.x - wall, y: a.y - wall, width: a.width + wall * 2., height: a.height + wall * 2. };
        assert!(nexmap_ground::shape::holds(&outline, round), "{round:?} in {bounds:?}");
        let inner = Rect { x: a.x + 1., y: a.y + 1., width: a.width - 2., height: a.height - 2. };
        assert!(own[..i].iter().all(|b| !b.intersects(&inner)), "{own:?}");
    }
}

/// Words on paper are about 0.6 of those on a screen. With many things in a room that much is kept
/// for every name, and the rows go on to the bottom.
#[test]
fn many_things_in_a_room_keep_their_names_apart_on_paper() {
    let mut doc = office();
    let (plan, room) = (Id::from("plan"), Id::from("meeting"));
    for n in 0..10 {
        let device = Device::new(DeviceType::EndUser, 0., 0., doc.layers.at(0).unwrap().id.clone());
        let id = Id::from(format!("new-{n}"));
        doc.devices.insert(Device { id, name: format!("PC {n}"), location_id: Some(room.clone()), ..device });
    }
    let bounds = doc.room_outlines.get("outline-meeting").unwrap().bounds().unwrap();
    let body = placing::Body { side: bounds.height / 9., name: (bounds.width / 3.4, bounds.height / 11.) };
    let filled = placing::put_all(&mut doc, &plan, &room, &|_| body).unwrap();
    assert_eq!((filled.spots.len(), filled.left), (14, 0));
    let all: Vec<Point> = filled.spots.iter().map(|id| doc.spots.get(id.as_str()).unwrap().at()).collect();
    let (wide, high) = (body.name.0 * 0.6, body.side + body.name.1 * 0.6);
    for (i, a) in all.iter().enumerate() {
        let apart = |b: &Point| (a.x - b.x).abs() >= wide * 0.99 || (a.y - b.y).abs() >= high * 0.99;
        assert!(all[..i].iter().all(apart), "{all:?}");
    }
    let lowest = all.iter().map(|p| p.y).fold(f64::MIN, f64::max);
    assert!(lowest > bounds.y + bounds.height * 0.6, "{all:?} in {bounds:?}");
}

#[test]
fn things_move_together_and_stop_at_the_edge() {
    let mut doc = office();
    let two = ["spot-desk-1".into(), "spot-desk-2".into()].into();
    let apart =
        |doc: &Document| doc.spots.get("spot-desk-2").unwrap().x - doc.spots.get("spot-desk-1").unwrap().x;
    placing::move_by(&mut doc, &two, at(-5000., 10.));
    assert_eq!((doc.spots.get("spot-desk-1").unwrap().at(), apart(&doc)), (at(0., 150.), 180.));
    placing::move_by(&mut doc, &two, at(f64::NAN, f64::INFINITY));
    assert_eq!(doc.spots.get("spot-desk-1").unwrap().at(), at(0., 150.));
    placing::turn(&mut doc, &two, -90.);
    assert_eq!(doc.spots.get("spot-desk-1").unwrap().turn, Some(270.));
    placing::turn(&mut doc, &two, 720.);
    assert_eq!(doc.spots.get("spot-desk-1").unwrap().turn, Some(0.));
    placing::take_away(&mut doc, &two);
    assert!(doc.devices.contains("desk-1") && doc.spot_of(&dev("desk-1")).is_none());
}

#[test]
fn the_pointer_finds_what_is_on_top() {
    let mut doc = office();
    placing::put(&mut doc, &"plan".into(), &dev("spare"), at(230., 140.)).unwrap();
    let sheet = Sheet::new(&doc, &"plan".into()).unwrap();
    let size = |s: &Spot| if s.what.kind == SpotKind::Rack { (60., 100.) } else { (70., 30.) };
    let sizes = Sizes { reach: 8., spot: &size };
    let name = |x, y, changing: Option<&Id>| match sheet.hit(at(x, y), &sizes, changing) {
        Some(Hit::Spot(s)) => s.what.id.to_string(),
        Some(Hit::Room(o)) => o.id.to_string(),
        Some(Hit::Corner(_, n)) => format!("corner {n}"),
        Some(Hit::Wall(_, n, p)) => format!("wall {n} at {}, {}", p.x, p.y),
        None => String::new(),
    };
    // Two that overlap: the nearer one.
    assert_eq!((name(205., 140., None), name(226., 140., None)), ("desk-1".into(), "spare".into()));
    // A quarter turn makes it high instead of wide.
    assert_eq!(
        (name(1080., 590., None), name(1110., 560., None)),
        ("desk-3".into(), "outline-office".into())
    );
    assert_eq!((name(1540., 305., None), name(1000., 1000., None)), ("rack-1".into(), String::new()));
    let own = Some(Id::from("outline-meeting"));
    assert_eq!(name(63., 423., own.as_ref()), "corner 0");
    assert_eq!(name(500., 416., own.as_ref()), "wall 0 at 500, 420");
    assert_eq!(name(500., 416., None), "outline-office");
    let chosen = sheet.within(Rect { x: 100., y: 100., width: 300., height: 100. });
    assert_eq!(chosen.len(), 3);
}

#[test]
fn everything_is_found_and_the_name_counts_most() {
    let doc = office();
    let plan = Id::from("plan");
    let found = |typed: &str| find::find(&doc, typed, Some(&plan));
    let names = |typed: &str| found(typed).into_iter().map(|f| f.name).collect::<Vec<_>>();
    assert_eq!(names("camera"), ["Camera 1", "Camera 2", "Camera 3"]);
    assert_eq!(found("camera 3")[0].about, "Not placed yet");
    assert_eq!(found("camera 3")[0].at, None);
    let switch = &found("192.0.2.2")[0];
    assert_eq!(switch.about, "In Rack 1, Ground floor, Server room, Address 192.0.2.2");
    assert_eq!(switch.at, Some((plan.clone(), at(1540., 260.))));
    assert_eq!(names("phone"), ["Front desk phone", "Conference phone"], "the one on this plan");
    // Its look counts as what it is, as "every tablet" does in a rule.
    let mut named = office();
    named.devices.update("tablet", |t| t.name = "Kit 3".into());
    let tablets = find::find(&named, "tablet", Some(&plan));
    assert_eq!((tablets.len(), tablets[0].name.as_str()), (1, "Kit 3"));
    let kitchen = &found("KITCH")[0];
    assert_eq!(
        (kitchen.name.as_str(), kitchen.at.clone()),
        ("Kitchen", Some((plan.clone(), at(1680., 1000.))))
    );
    assert_eq!(found("archive")[0].about, "Room, not drawn yet");
    assert_eq!(found("ground")[0].target, find::Target::Floor(plan.clone()));
    assert!(found("  ").is_empty() && found("no such thing").is_empty() && found("İ\u{0}").is_empty());
    assert_eq!(names("switch 1"), ["Switch 1"]);
    // Several words may each be somewhere else.
    assert_eq!(names("camera reception"), ["Camera 1"]);
    assert_eq!(names("office desk")[..], ["Desk 1", "Desk 2", "Desk 3"]);
    assert!(names("camera kitchen").is_empty());
}

#[test]
fn what_is_placed_is_found_first_and_people_where_they_work() {
    let mut doc = office();
    doc.devices.update("spare", |d| d.name = "Desk".into());
    let person = |name: &str| nexmap_model::Person::new(name, nexmap_model::PersonKind::Person);
    doc.people
        .insert(nexmap_model::Person { devices: vec!["desk-3".into(), "tablet".into()], ..person("Robin") });
    doc.people.insert(nexmap_model::Person { location_id: Some("kitchen".into()), ..person("Kim") });
    doc.people.insert(person("Sam"));
    let found = |typed: &str| find::find(&doc, typed, None);
    // A better name that is not placed comes after all that are.
    let desks: Vec<(String, bool)> = found("desk").into_iter().map(|f| (f.name, f.at.is_some())).collect();
    let desks: Vec<(&str, bool)> = desks.iter().map(|(name, placed)| (name.as_str(), *placed)).collect();
    let on = [("Desk 1", true), ("Desk 2", true), ("Desk 3", true), ("Front desk phone", true)];
    assert_eq!(desks, [&on[..], &[("Desk", false)]].concat());
    let robin = found("robin");
    assert_eq!(robin.len(), 2);
    assert_eq!(
        (robin[0].about.as_str(), &robin[0].target),
        ("At Desk 3, Ground floor, Open office", &find::Target::Thing(dev("desk-3")))
    );
    assert_eq!(robin[1].about, "At Room tablet, Not placed yet");
    assert_eq!(found("kim")[0].about, "Person, Ground floor, Kitchen");
    assert_eq!(found("sam")[0].about, "Person, at no device yet");
}

#[test]
fn a_device_says_what_it_is_joined_to_and_no_more() {
    use nexmap_ground::joined::{How, joined};
    let doc = nexmap_ground::samples::cabled();
    let of = |id: &str| -> Vec<(How, String, Vec<String>)> {
        let all = joined(&doc, doc.devices.get(id).unwrap());
        all.into_iter().map(|j| (j.how, j.to, j.over)).collect()
    };
    let to = |how, to: &str, over: &[&str]| {
        (how, to.to_owned(), over.iter().map(|o| (*o).to_owned()).collect::<Vec<_>>())
    };
    // Through the panel to the switch, and the line of the diagram says nothing new.
    assert_eq!(of("desk-1"), [to(How::Cable, "Switch 1 port 7", &["Panel A port 1"])]);
    assert_eq!(of("printer"), [to(How::Halfway, "Panel A port 2", &[])]);
    assert_eq!(of("camera"), [to(How::Line, "Switch 1 port 9", &[])]);
    assert_eq!(of("ap"), [to(How::Air, "Room tablet", &[]), to(How::Line, "Switch 1", &[])]);
    assert!(of("phone").is_empty());
    let switch: Vec<String> = of("switch").into_iter().map(|j| j.1).collect();
    assert_eq!(switch, ["Desk 1, LAN", "AP 1", "Camera 1"]);
}

#[test]
fn a_line_to_a_panel_goes_on_along_the_cable_from_there() {
    use nexmap_ground::joined::{How, Joined, joined};
    use nexmap_model::Link;
    let mut doc = nexmap_ground::samples::cabled();
    // The desk has only a line now, to the back of the panel whose front is cabled to the switch.
    let own: Vec<Id> = (doc.rack_cables.iter())
        .filter(|c| [&c.a_end, &c.b_end].iter().any(|e| e.device_id.as_str() == "desk-1"))
        .map(|c| c.id.clone())
        .collect();
    own.iter().for_each(|id| drop(doc.rack_cables.remove(id.as_str())));
    let old: Vec<Id> =
        doc.links.iter().filter(|l| l.target_id.as_str() == "desk-1").map(|l| l.id.clone()).collect();
    old.iter().for_each(|id| drop(doc.links.remove(id.as_str())));
    let layer = doc.layers.at(0).unwrap().id.clone();
    let line = |from: &str, port: Option<&str>| {
        let link = Link::new(from.into(), "panel".into(), layer.clone());
        Link { target_iface_id: port.map(Into::into), ..link }
    };
    doc.links.insert(line("desk-1", Some("back-1")));
    doc.links.insert(line("desk-2", Some("back-3")));
    doc.links.insert(line("desk-3", None));
    doc.links.insert(Link { link_type: Some("Wi-Fi".into()), ..line("phone", Some("back-1")) });
    let of = |id: &str| joined(&doc, doc.devices.get(id).unwrap());
    let [desk] = &of("desk-1")[..] else { panic!("one row") };
    assert_eq!((desk.how, desk.to.as_str(), desk.far.as_str()), (How::Line, "Switch 1 port 7", "switch"));
    assert_eq!(desk.over, ["Panel A port 1"]);
    // The switch says the same from its end, once, and no longer that its cable ends at the panel.
    let back: Vec<Joined> =
        of("switch").into_iter().filter(|j| j.own.as_deref() == Some(&desk.to[14..])).collect();
    let [back] = &back[..] else { panic!("one row: {back:?}") };
    assert_eq!((back.how, back.to.as_str(), back.far.as_str()), (How::Line, "Desk 1", "desk-1"));
    assert!(back.over == desk.over && back.from_panel && !desk.from_panel);
    // Neither by Wi-Fi nor where no cable goes on.
    let far: Vec<Id> = of("switch").into_iter().map(|j| j.far).collect();
    assert!(!far.iter().any(|id| ["phone", "desk-2", "desk-3"].contains(&id.as_str())), "{far:?}");
    // Where no cable goes on, nobody said the port, or it is no cable at all, it ends at the panel.
    for (id, how, to) in [
        ("desk-2", How::Line, "Panel A port 3"),
        ("desk-3", How::Line, "Panel A"),
        ("phone", How::Air, "Panel A port 1"),
    ] {
        let [one] = &of(id)[..] else { panic!("{id}") };
        assert_eq!((one.how, one.to.as_str(), one.over.len()), (how, to, 0), "{id}");
    }
}

#[test]
fn an_empty_floor_begins_where_a_plan_is_missing() {
    let mut doc = office();
    let first = plans::begin(&mut doc, plans::FIRST).unwrap();
    let plan = doc.floor_plans.get(first.as_str()).unwrap();
    assert_eq!(
        (plan.location_id.as_ref().map(Id::as_str), plans::size_of(plan)),
        (Some("upper"), Some((20., 13.))),
        "as large as the floor below it"
    );
    // Every floor has one now, so there is a new floor in the only building.
    let second = plans::begin(&mut doc, plans::FIRST).unwrap();
    let plan = doc.floor_plans.get(second.as_str()).unwrap();
    assert_eq!(plans::title(&doc, plan), "Harbour/North wing/Floor 2");
    plans::set_size(&mut doc, &second, 12.5, 8.).unwrap();
    let plan = doc.floor_plans.get(second.as_str()).unwrap();
    assert_eq!((plan.width, plan.height), (1250., 800.));
    assert!(plans::set_size(&mut doc, &second, 0., 8.).is_err());
    let bare = plans::add(&mut doc, None, plans::Start::Empty).unwrap();
    assert!(plans::set_size(&mut doc, &bare, 10., 8.).is_err());
    let mut blank = nexmap_model::Document::new("Blank");
    let only = plans::begin(&mut blank, plans::FIRST).unwrap();
    assert_eq!(plans::title(&blank, blank.floor_plans.get(only.as_str()).unwrap()), "Floor 1");
    // The floor above is as large as the one below.
    plans::set_size(&mut blank, &only, 24., 10.5).unwrap();
    let above = plans::begin(&mut blank, plans::FIRST).unwrap();
    assert_eq!(plans::size_of(blank.floor_plans.get(above.as_str()).unwrap()), Some((24., 10.5)));
}

fn sheet_of(doc: &Document) -> (f64, f64) {
    let plan = doc.floor_plans.get("plan").unwrap();
    (plan.width, plan.height)
}

/// Where things and corners of rooms are over the picture, whatever has been done to the sheet.
fn over_the_picture(doc: &Document) -> Vec<Point> {
    let plan = doc.floor_plans.get("plan").unwrap();
    let [zero, right, _, down] = plans::picture_corners(doc, plan).unwrap();
    let along = |p: Point, to: Point| {
        let (x, y) = (to.x - zero.x, to.y - zero.y);
        ((p.x - zero.x) * x + (p.y - zero.y) * y) / (x * x + y * y)
    };
    let corners = doc.room_outlines.iter().flat_map(|o| o.corners.clone());
    let all = doc.spots.iter().map(|s| s.at()).chain(corners);
    all.map(|p| at(along(p, right) * 1000., along(p, down) * 1000.)).collect()
}

fn all_near(a: &[Point], b: &[Point]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| near(*a, *b))
}

#[test]
fn a_sheet_is_cut_to_a_part_of_the_page_and_made_whole_again() {
    let mut doc = office();
    let plan = Id::from("plan");
    plans::set_picture(&mut doc, &plan, &made("a", 1000., 650.)).unwrap();
    let is_cropped = |doc: &Document| plans::is_cropped(doc, doc.floor_plans.get("plan").unwrap());
    let over = over_the_picture(&doc);
    assert!(!is_cropped(&doc));
    plans::crop(&mut doc, &plan, Rect { x: 1000., y: 0., width: 1000., height: 700. }).unwrap();
    assert!(is_cropped(&doc) && sheet_of(&doc) == (1000., 700.));
    assert_eq!(doc.spots.get("spot-rack-1").unwrap().at(), at(540., 260.));
    assert!(all_near(&over_the_picture(&doc), &over));
    // Too small a part is a slip of the hand.
    let slip = Rect { x: 10., y: 10., width: 2., height: 300. };
    assert_eq!(plans::crop(&mut doc, &plan, slip), Err(Refusal::TooSmall));
    // A new edition of a page that was cut to a part stays cut to that part.
    assert_eq!(plans::set_picture(&mut doc, &plan, &made("bb", 2000., 1300.)), Ok(Lies::Same));
    assert_eq!(sheet_of(&doc), (1000., 700.));
    plans::whole_page(&mut doc, &plan).unwrap();
    assert!(!is_cropped(&doc) && sheet_of(&doc) == (2000., 1300.));
    assert_eq!(doc.spots.get("spot-rack-1").unwrap().at(), at(1540., 260.));
}

#[test]
fn two_floors_of_one_page_have_one_picture_and_one_scale() {
    let mut doc = office();
    let plan = Id::from("plan");
    assert_eq!(plans::another_of(&mut doc.clone(), &plan), Err(Refusal::NoPicture));
    plans::set_picture(&mut doc, &plan, &made("a", 1000., 650.)).unwrap();
    plans::set_strength(&mut doc, &plan, 0.3).unwrap();
    plans::crop(&mut doc, &plan, Rect { x: 0., y: 0., width: 1000., height: 700. }).unwrap();
    let new = plans::another_of(&mut doc, &plan).unwrap();
    let other = doc.floor_plans.get(new.as_str()).unwrap();
    assert_eq!(
        (other.location_id.as_ref().map(Id::as_str), other.metres_per_unit),
        (Some("upper"), Some(0.01))
    );
    // All of the page, to choose the other part from.
    assert_eq!((other.width, other.height, doc.assets.len()), (2000., 1300., 1));
    assert_eq!(plans::strength(other.picture.as_ref().unwrap()), 0.3);
    assert_eq!(sheet_of(&doc), (1000., 700.));
}

#[test]
fn a_floor_is_turned_with_all_that_is_on_it() {
    let mut doc = office();
    let plan = Id::from("plan");
    plans::set_picture(&mut doc, &plan, &made("a", 1000., 650.)).unwrap();
    let (over, before) = (over_the_picture(&doc), doc.clone());
    plans::turn(&mut doc, &plan, 1).unwrap();
    assert_eq!(sheet_of(&doc), (1300., 2000.));
    assert!(all_near(&over_the_picture(&doc), &over));
    // The top of the page looks to the right now, and north and the camera with it.
    assert!(near(doc.spots.get("spot-rack-1").unwrap().at(), at(1300. - 260., 1540.)));
    assert_eq!(doc.floor_plans.get("plan").unwrap().north, Some(110.));
    assert_eq!(doc.spots.get("spot-camera").unwrap().turn, Some(45.));
    assert_eq!(doc.spots.get("spot-rack-1").unwrap().turn, Some(90.));
    plans::turn(&mut doc, &plan, 3).unwrap();
    assert_eq!(sheet_of(&doc), (2000., 1300.));
    assert!(near(doc.spots.get("spot-rack-1").unwrap().at(), before.spots.get("spot-rack-1").unwrap().at()));
    assert!(doc.floor_plans.get("plan").unwrap().picture.as_ref().unwrap().turn.is_none());
}

#[test]
fn a_crooked_page_is_made_straight_along_a_wall() {
    let plan = Id::from("plan");
    // A wall that falls by one in twenty, clicked either way round, and one that should stand.
    for (a, b) in
        [((200., 300.), (1200., 350.)), ((1200., 350.), (200., 300.)), ((800., 200.), (750., 1200.))]
    {
        let mut doc = office();
        plans::set_picture(&mut doc, &plan, &made("a", 1000., 650.)).unwrap();
        let over = over_the_picture(&doc);
        let by = plans::straighten(&mut doc, &plan, at(a.0, a.1), at(b.0, b.1)).unwrap();
        assert!((by + 2.8624).abs() < 0.001, "{by}");
        assert!(all_near(&over_the_picture(&doc), &over));
        // Nothing of the page is cut off by it.
        assert!(sheet_of(&doc).0 > 2000. && sheet_of(&doc).1 > 1300.);
        assert!(!plans::is_cropped(&doc, doc.floor_plans.get("plan").unwrap()));
        // The racks are not said to be turned for so little.
        assert_eq!(doc.spots.get("spot-rack-1").unwrap().turn, None);
        let short = plans::straighten(&mut doc, &plan, at(5., 5.), at(5.5, 5.));
        assert_eq!(short, Err(Refusal::TooClose));
    }
}

#[test]
fn the_scale_of_a_page_is_worked_out_from_its_paper() {
    let mut doc = Document::new("Test");
    let id = plans::begin_over(&mut doc, &made("a", 4967., 3508.)).unwrap();
    // A3 at 300 dots an inch, 1:100.
    let plan = doc.floor_plans.get(id.as_str()).unwrap();
    let metres = plans::from_paper(plan, 25.4 / 300., 100.).unwrap();
    assert!((metres * plan.width - 42.05).abs() < 0.01, "{metres}");
    let sized = plans::set_metres(&mut doc, &id, metres).unwrap();
    assert!((sized.width - 42.05).abs() < 0.01);
    assert!(plans::from_paper(doc.floor_plans.get(id.as_str()).unwrap(), 0., 100.).is_none());
    assert!(plans::set_metres(&mut doc, &id, 1e9).is_err());
}

#[test]
fn a_picture_of_another_shape_is_marked_and_can_be_put_back() {
    let (mut doc, id) = (office(), Id::from("plan"));
    let plan = |doc: &Document| doc.floor_plans.get("plan").unwrap().clone();
    plans::set_picture(&mut doc, &id, &made("a", 2000., 1300.)).unwrap();
    plans::lies_right(&mut doc, &id).unwrap();
    // It had been moved a little, so the sheet grows on two sides for the new one.
    plans::line_up(&mut doc, &id, [at(0., 0.), at(1000., 0.)], [at(-30., -20.), at(970., -20.)]).unwrap();
    let (before, was) = (doc.clone(), plan(&doc));
    assert_eq!(plans::set_picture(&mut doc, &id, &made("bb", 2000., 3000.)), Ok(Lies::Check));
    assert!(plans::is_unsure(&plan(&doc)));
    // It is written into the file, and gone from it once somebody has looked.
    let text = nexmap_model::to_json(&doc).unwrap();
    assert!(text.contains("\"unsure\""));
    let mut right = doc.clone();
    plans::lies_right(&mut right, &id).unwrap();
    assert!(!plans::is_unsure(&plan(&right)) && !nexmap_model::to_json(&right).unwrap().contains("unsure"));
    plans::put_back(&mut doc, &id, &was).unwrap();
    assert_eq!((&doc.floor_plans, &doc.spots), (&before.floor_plans, &before.spots));
}
