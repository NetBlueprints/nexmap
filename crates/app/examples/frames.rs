//! Draws the interface to PNG files without opening a window.
//!
//! `cargo run -p nexmap-app --features frames --example frames -- <dir> [name]`

use std::{path::PathBuf, sync::Arc};

use gpui_kit::{component::ThemeMode, platform::current_headless_renderer, *};
use nexmap_app::{intro, shell, theme};

type Shot = (&'static str, ThemeMode, f32, f32, fn(&mut Window, &mut App) -> AnyView);

fn at(moment: intro::Moment, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| intro::Intro::frozen(moment, window, cx)).into()
}

fn project(place: intro::Place, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| shell::Shell::with_project(shell::starter(place), window, cx)).into()
}

/// A design at the size the app promises to stay smooth at.
fn large(window: &mut Window, cx: &mut App) -> AnyView {
    use nexmap_model::{Device, DeviceType, Document, Link};
    let mut document = Document::new("Large");
    let layer = document.layers.at(0).expect("a new document has a layer").id.clone();
    let id = |i: usize| nexmap_model::Id::from(format!("d{i}"));
    for i in 0..5000 {
        let (x, y) = ((i % 100) as f64 * 130., (i / 100) as f64 * 110.);
        let device = Device::new(DeviceType::ALL[i % 34].clone(), x, y, layer.clone());
        document.devices.insert(Device { id: id(i), ..device });
    }
    for i in 0..10_000 {
        let (from, step) = (i % 4900, if i < 4900 { 1 } else { 100 });
        document.links.insert(Link::new(id(from), id(from + step), layer.clone()));
    }
    cx.new(|cx| shell::Shell::with_project(document, window, cx)).into()
}

const SHOTS: &[Shot] = &[
    ("intro-1-waiting", ThemeMode::Dark, 1440., 900., |w, cx| {
        at(intro::Moment::Waiting { clock: 4., charge: 0. }, w, cx)
    }),
    ("intro-2-charging", ThemeMode::Dark, 1440., 900., |w, cx| {
        at(intro::Moment::Waiting { clock: 5., charge: 0.7 }, w, cx)
    }),
    ("intro-3-wake-0.5", ThemeMode::Dark, 1440., 900., |w, cx| at(intro::Moment::Woken(0.5), w, cx)),
    ("intro-4-wake-1.6", ThemeMode::Dark, 1440., 900., |w, cx| at(intro::Moment::Woken(1.6), w, cx)),
    ("intro-5-wake-3.4", ThemeMode::Dark, 1440., 900., |w, cx| at(intro::Moment::Woken(3.4), w, cx)),
    ("intro-6-gather-4.8", ThemeMode::Dark, 1440., 900., |w, cx| at(intro::Moment::Woken(4.8), w, cx)),
    ("intro-7-mark-7.2", ThemeMode::Dark, 1440., 900., |w, cx| at(intro::Moment::Woken(7.2), w, cx)),
    ("intro-8-name", ThemeMode::Dark, 1440., 900., |w, cx| at(intro::Moment::Question(0), w, cx)),
    ("intro-9-place", ThemeMode::Dark, 1440., 900., |w, cx| at(intro::Moment::Question(1), w, cx)),
    ("intro-10-look", ThemeMode::Dark, 1440., 900., |w, cx| at(intro::Moment::Question(2), w, cx)),
    ("canvas-office-dark", ThemeMode::Dark, 1440., 900., |w, cx| project(intro::Place::Office, w, cx)),
    ("canvas-office-light", ThemeMode::Light, 1440., 900., |w, cx| project(intro::Place::Office, w, cx)),
    ("canvas-5000", ThemeMode::Dark, 1440., 900., large),
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().ok_or("usage: frames <dir> [name]")?);
    let wanted = args.next().unwrap_or_default();
    std::fs::create_dir_all(&dir)?;

    for (name, mode, width, height, build) in SHOTS.iter().filter(|shot| shot.0.contains(&wanted)) {
        let text = Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new(theme::SANS));
        let mut cx = HeadlessAppContext::with_platform(
            text,
            Arc::new(nexmap_app::assets::Assets),
            current_headless_renderer,
        );
        cx.update(|cx| {
            init(cx);
            theme::init(*mode, cx);
        });
        let window = cx.open_window(size(px(*width), px(*height)), |window, cx| {
            let view = build(window, cx);
            cx.new(|cx| component::Root::new(view, window, cx))
        })?;
        cx.run_until_parked();
        let mut slowest = std::time::Duration::ZERO;
        for _ in 0..10 {
            let start = std::time::Instant::now();
            cx.update_window(window.into(), |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })?;
            cx.run_until_parked();
            slowest = slowest.max(start.elapsed());
        }
        let file = dir.join(format!("{name}.png"));
        cx.capture_screenshot(window.into())?.save(&file)?;
        println!("{} (slowest of 10 frames: {slowest:.1?})", file.display());
    }
    Ok(())
}
