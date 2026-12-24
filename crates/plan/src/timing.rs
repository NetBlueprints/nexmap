//! Timings on 5,000 devices and 10,000 links. Run them with
//! `cargo test --release -p nexmap-plan timing -- --ignored --nocapture`.

use std::{
    collections::HashSet,
    hint::black_box,
    time::{Duration, Instant},
};

use nexmap_model::{Device, Rect};

use crate::{
    align::SnapIndex,
    blast::{StressTest, Target},
    colour::{ColourBy, colour_view},
    diff, layout, nextext, reach,
    redact::{RedactOptions, redact},
    resilience,
    testing::large,
};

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
fn work_done_every_frame_fits_in_one() {
    let doc = large();
    let none = HashSet::new();
    time("snap index, once per drag", 20, |_| SnapIndex::for_drag(&doc, &none));
    let index = SnapIndex::for_drag(&doc, &none);
    let frame = time("snap guides, one frame", 2000, |i| {
        let i = i as f64;
        let moving = Rect { x: i * 7.3 % 16_000., y: i * 3.1 % 7_500., width: 56., height: 40. };
        index.snap(&moving, 6., 1e6)
    });
    assert!(frame < Duration::from_millis(1));

    time("stress test, prepare", 20, |_| StressTest::new(&doc));
    let test = StressTest::new(&doc);
    let ids: Vec<_> = doc.devices.ids().collect();
    let click = time("stress test, one click", 200, |i| test.fail([ids[i * 24]], &Target::AnyExit));
    assert!(click < Duration::from_millis(16));

    time("path check", 50, |i| reach::trace(&doc, ids[i], ids[4999 - i]));
    time("single points of failure", 20, |_| resilience::single_points(&doc));
    for by in ColourBy::ALL {
        time(&format!("colour by {}", by.label()), 10, |_| colour_view(&doc, by, None));
    }
    time("compare", 10, |_| diff::compare(&doc, &doc.clone()));
    time("safe copy", 5, |_| redact(&doc, RedactOptions::default()));
    let text = nextext::serialise(&doc);
    time("NexText, write", 5, |_| nextext::serialise(&doc));
    time("NexText, read and plan", 5, |_| nextext::plan(&doc, &nextext::parse(&text)));
    time("tidy up", 3, |_| layout::tidy_up(&mut doc.clone(), &none, Device::bounds));
    let mut rough = doc.clone();
    for (i, id) in ids.iter().enumerate() {
        rough
            .devices
            .update(id.as_str(), |d| (d.x, d.y) = (d.x + (i * 7 % 13) as f64, d.y + (i * 5 % 11) as f64));
    }
    time("tidy up, everything slightly off", 3, |_| {
        layout::tidy_up(&mut rough.clone(), &none, Device::bounds)
    });
    time("layout from scratch", 3, |_| layout::auto_layout(&mut doc.clone(), None));
}
