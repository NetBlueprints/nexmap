//! Timings on 5 floors, 300 rooms and 2,000 things. Run them with
//! `cargo test --release -p nexmap-ground --test timing -- --ignored --nocapture`.

#![allow(clippy::unwrap_used)]

use std::{
    hint::black_box,
    time::{Duration, Instant},
};

use nexmap_ground::{
    find, lay, outlines, placing, plans,
    samples::large,
    sheet::{Aim, Sheet, Sizes},
};
use nexmap_model::*;
use nexmap_plan::diff;

/// The middle one of several runs.
fn time<T>(what: &str, runs: usize, mut run: impl FnMut(usize) -> T) -> Duration {
    let mut times: Vec<Duration> = (0..runs)
        .map(|i| {
            let start = Instant::now();
            black_box(run(i));
            start.elapsed()
        })
        .collect();
    times.sort_unstable();
    println!("{what:<42} {:>10.3?}  worst {:>10.3?}", times[runs / 2], times[runs - 1]);
    times[runs / 2]
}

#[test]
#[ignore = "only means something in a release build"]
fn a_floor_answers_at_once() {
    let mut doc = large();
    assert_eq!((doc.floor_plans.len(), doc.room_outlines.len(), doc.spots.len()), (5, 300, 2000));
    let plan = Id::from("plan-2");
    let at = |i: usize| Point { x: i as f64 * 37.3 % 6000., y: i as f64 * 13.7 % 3600. };
    let size = |_: &Spot| (60., 60.);
    let sizes = Sizes { reach: 10., spot: &size };
    let small = Duration::from_millis(1);

    time("one floor made ready", 200, |_| Sheet::new(&doc, &plan));
    let sheet = Sheet::new(&doc, &plan).unwrap();
    assert!(time("what is under the pointer", 5000, |i| sheet.hit(at(i), &sizes, None)) < small);
    let own = Id::from(sheet.rooms[3].outline.id.as_str());
    assert!(
        time("the same, with a room being changed", 5000, |i| sheet.hit(at(i), &sizes, Some(&own))) < small
    );
    let snap = |i: usize| {
        let (a, b) = (at(i + 11), at(i + 5));
        sheet.snap(&Aim {
            at: at(i),
            reach: 10.,
            from: &[b],
            before: Some((a, b)),
            first: Some(a),
            leave_out: None,
        })
    };
    assert!(time("snapping", 5000, snap) < small);
    time("the room at a point, without a sheet", 1000, |i| doc.outline_at(&plan, at(i)).is_some());

    // What a zoom works out again, on a floor that everything stands on.
    let mut full = doc.clone();
    let ids: Vec<Id> = full.spots.iter().map(|s| s.id.clone()).collect();
    for (i, id) in ids.iter().enumerate() {
        full.spots.update(id.as_str(), |s| {
            s.floor_plan_id = plan.clone();
            s.x += (i / 400) as f64 * 24.;
            s.y += (i / 400) as f64 * 24.;
        });
    }
    let all = Sheet::new(&full, &plan).unwrap();
    time("who stands near whom, 2,000 things", 50, |_| lay::Crowd::new(&full, &all));
    let crowd = lay::Crowd::new(&full, &all);
    let measure = |text: &str, _: lay::Words| text.chars().count() as f64 * 6.5;
    let extent = |_: &nexmap_model::RoomOutline| "30 m\u{b2}".to_owned();
    for scale in [0.1, 0.2, 0.4, 0.8, 1.6] {
        let chosen = std::collections::HashSet::new();
        let view = lay::View {
            scale,
            chosen: &chosen,
            extent: &extent,
            measure: &measure,
            is_printed: &|_| false,
            paper: false,
        };
        time(&format!("2,000 things laid out at {scale}"), 50, |_| lay::lay(&full, &all, &crowd, &view));
    }

    // Changes are made to a copy, as the history has one.
    let was = doc.clone();
    let spot = doc.spots.at(700).unwrap().id.clone();
    let outline = doc.room_outlines.at(70).unwrap().id.clone();
    let one = [spot].into();
    time("a thing moved", 200, |_| placing::move_by(&mut doc, &one, Point { x: 1., y: 0. }));
    time("a thing placed", 200, |i| {
        placing::put(&mut doc, &plan, &SpotThing::device("device-1-7".into()), at(i))
    });
    let corner = doc.room_outlines.at(70).unwrap().corners[2];
    time("a corner moved", 200, |i| {
        outlines::move_corner(&mut doc, &outline, 2, Point { y: corner.y + (i % 9) as f64, ..corner })
    });
    time("the list of what is not placed, all placed", 50, |_| placing::not_placed(&doc, Some(&plan), None));
    let mut bare = doc.clone();
    bare.spots = Default::default();
    time("the same, nothing placed", 50, |_| placing::not_placed(&bare, Some(&plan), None));
    time("all of one room put in it", 50, |i| {
        let mut own = bare.clone();
        placing::put_all(&mut own, &plan, &format!("room-2-{i}").into(), &|_| 60f64.into()).unwrap()
    });
    time("search, many found", 50, |_| find::find(&doc, "device", Some(&plan)));
    time("search, one found", 50, |_| find::find(&doc, "device 1999", Some(&plan)));
    time("search, nothing found", 50, |_| find::find(&doc, "nothing", Some(&plan)));
    time("titles and order of the floors", 200, |_| {
        plans::in_order(&doc).iter().map(|p| plans::title(&doc, p)).collect::<Vec<_>>()
    });
    time("compare", 10, |_| diff::compare(&was, &doc));
    let text = to_json(&doc).unwrap();
    time("save", 10, |_| to_json(&doc));
    time("open, with all checks", 10, |_| load(text.as_bytes()));
    bare.floor_plans = Default::default();
    bare.room_outlines = Default::default();
    let text = to_json(&bare).unwrap();
    time("open, the same without the plans", 10, |_| load(text.as_bytes()));
    println!("a file of {} KB", to_json(&doc).unwrap().len() / 1024);
}
