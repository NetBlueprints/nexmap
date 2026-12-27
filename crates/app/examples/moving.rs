//! Times the diagram while things move: a design of 2,000 devices and 4,000 links, seen
//! whole and from close by. Each case makes one change and then draws the frames after it.
//!
//! `cargo run -p nexmap-app --profile film --features frames --example moving -- [off] [selected]`
//!
//! A word picks the cases with it in their name.

use std::{
    collections::HashSet,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{component::ThemeMode, platform::current_headless_renderer, *};
use nexmap_app::{
    assets::Assets,
    editor::{self, Session, Viewport, Workbench},
    settings::{self, Motion},
    theme,
};
use nexmap_model::{Device, DeviceType, Document, Id, Link, Point as Place};

const DEVICES: usize = 2000;
const FRAMES: usize = 60;
/// As on a screen with 144 pictures a second.
const APART: Duration = Duration::from_micros(6944);

fn id(i: usize) -> Id {
    Id::from(format!("d{i}"))
}

fn design() -> Document {
    let mut document = Document::new("Large");
    let Some(layer) = document.layers.at(0).map(|l| l.id.clone()) else { return document };
    for i in 0..DEVICES {
        let (dx, dy) = ((i * 37 % 41) as f64, (i * 53 % 31) as f64);
        let (x, y) = ((i % 50) as f64 * 130. + dx, (i / 50) as f64 * 110. + dy);
        let device = Device::new(DeviceType::ALL[i % 34].clone(), x, y, layer.clone());
        document.devices.insert(Device { id: id(i), ..device });
    }
    for i in 0..DEVICES * 2 {
        let (from, step) = (i % (DEVICES - 50), if i < DEVICES - 50 { 1 } else { 50 });
        document.links.insert(Link::new(id(from), id(from + step), layer.clone()));
    }
    document
}

type Change = fn(&mut Session, &mut Context<Session>);

fn moved(session: &mut Session, many: usize, cx: &mut Context<Session>) {
    session.edit("Move", cx, |document| {
        for i in 0..many {
            document.devices.update(id(i).as_str(), |d| (d.x, d.y) = (d.x + 60., d.y + 45.));
        }
    });
}

fn deleted(session: &mut Session, many: usize, cx: &mut Context<Session>) {
    session.select((0..many).map(id).collect(), false, cx);
    session.delete_selection(cx);
    session.select(HashSet::new(), false, cx);
}

const CASES: [(&str, Change); 8] = [
    ("nothing changes", |_, _| {}),
    ("one device is moved", |s, cx| moved(s, 1, cx)),
    ("40 devices are moved", |s, cx| moved(s, 40, cx)),
    ("300 devices are moved", |s, cx| moved(s, 300, cx)),
    ("all devices are moved", |s, cx| moved(s, DEVICES, cx)),
    ("40 devices are deleted", |s, cx| deleted(s, 40, cx)),
    ("300 devices are deleted", |s, cx| deleted(s, 300, cx)),
    ("all is selected", |s, cx| s.select_all(cx)),
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let motion = if std::env::args().any(|a| a == "off") { Motion::Off } else { Motion::Full };
    let word = std::env::args().skip(1).find(|a| a != "off").unwrap_or_default();
    for (seen, close) in [("whole", false), ("close by", true)] {
        for (name, change) in CASES.into_iter().filter(|(name, _)| name.contains(&word)) {
            let text = Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new(theme::SANS));
            let mut cx = HeadlessAppContext::with_platform(text, Arc::new(Assets), current_headless_renderer);
            cx.allow_parking();
            cx.update(|cx| {
                init(cx);
                theme::init(ThemeMode::Dark, cx);
                editor::init(cx);
                settings::change(cx, |s| s.motion = motion);
            });
            let session = cx.new(|_| Session::new(design()));
            let mut bench = None;
            let window = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
                let made = cx.new(|cx| Workbench::new(session.clone(), window, cx));
                bench = Some(made.clone());
                cx.new(|cx| component::Root::new(made, window, cx))
            })?;
            let bench = bench.ok_or("no workbench")?;
            let draw = |cx: &mut HeadlessAppContext| -> Result<Duration, Box<dyn std::error::Error>> {
                cx.advance_clock(APART);
                cx.run_until_parked();
                let start = Instant::now();
                cx.update_window(window.into(), |_, window, cx| {
                    window.simulate_next_frame(cx);
                    bench.read(cx).canvas().clone().update(cx, |_, cx| cx.notify());
                    window.draw(cx).clear(cx);
                })?;
                Ok(start.elapsed())
            };
            for _ in 0..80 {
                draw(&mut cx)?;
            }
            if close {
                cx.update(|cx| {
                    let to = Viewport { offset: Place { x: 200., y: 60. }, scale: 0.75 };
                    bench.read(cx).canvas().clone().update(cx, |canvas, cx| canvas.set_viewport(to, cx));
                });
                for _ in 0..80 {
                    draw(&mut cx)?;
                }
            }
            let start = Instant::now();
            session.update(&mut cx, change);
            let made = start.elapsed();
            let mut times = Vec::with_capacity(FRAMES);
            for _ in 0..FRAMES {
                times.push(draw(&mut cx)?);
            }
            let first = times[0];
            // What is worked out aside, such as the findings, comes in between.
            let mut rest = times[1..=36].to_vec();
            rest.sort();
            let at = |share: f64| rest[(share * (rest.len() - 1) as f64) as usize];
            println!(
                "{seen}, {name}: made in {made:.1?}, first {first:.1?}, then median {:.1?}, 19 in 20 under {:.1?}, slowest {:.1?}",
                at(0.5),
                at(0.95),
                at(1.)
            );
        }
    }
    Ok(())
}
