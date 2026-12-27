//! Times the look of Rooms and Plan while things happen: at rest with its lights, then the cat,
//! the digger and a power cut, each from its beginning.
//!
//! `cargo run -p nexmap-app --release --features frames --example running -- [folder]`
//!
//! With a folder, it keeps what is on the screen after each of a few moments there.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{component::ThemeMode, platform::current_headless_renderer, *};
use nexmap_app::{assets::Assets, running, theme};

const FRAMES: usize = 400;

/// Times Plan while one slides about in it, and when it is laid out anew.
fn plan() -> Result<(), Box<dyn std::error::Error>> {
    for (large, by_need, name) in [
        (false, false, "plan, 50 services, by machine"),
        (false, true, "plan, 50 services, by need"),
        (true, false, "plan, 600 services on 200 machines, by machine"),
        (true, true, "plan, 600 services on 200 machines, by need"),
    ] {
        let text = Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new(theme::SANS));
        let mut cx = HeadlessAppContext::with_platform(text, Arc::new(Assets), current_headless_renderer);
        cx.allow_parking();
        cx.update(|cx| {
            init(cx);
            theme::init(ThemeMode::Dark, cx);
        });
        let mut shown = None;
        let began = Instant::now();
        let window = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
            let made = running::plan::shots::turning(large, by_need, window, cx);
            shown = Some(made.clone());
            cx.new(|cx| component::Root::new(made, window, cx))
        })?;
        let opened = began.elapsed();
        let view = shown.ok_or("no view")?;
        cx.run_until_parked();
        let mut times = Vec::with_capacity(FRAMES);
        for frame in 0..FRAMES + 20 {
            let start = Instant::now();
            cx.update_window(window.into(), |_, window, cx| {
                view.update(cx, |view, cx| view.look_about(frame, cx));
                window.draw(cx).clear(cx);
            })?;
            // The models are drawn in the first few.
            if frame >= 20 {
                times.push(start.elapsed());
            }
            cx.run_until_parked();
        }
        times.sort();
        let at = |share: f64| times.get((share * (FRAMES - 1) as f64) as usize).copied().unwrap_or_default();
        println!(
            "{name}: median {:.1?}, 19 in 20 under {:.1?}, slowest {:.1?}; opened in {opened:.1?}",
            at(0.5),
            at(0.95),
            at(1.)
        );
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    plan()?;
    let folder = std::env::args().nth(1).map(std::path::PathBuf::from);
    if let Some(folder) = &folder {
        std::fs::create_dir_all(folder)?;
    }
    type Made = fn() -> nexmap_model::Document;
    let (home, office): (Made, Made) = (nexmap_running::examples::home, nexmap_running::examples::office);
    let large: Made = || nexmap_running::examples::large(200, 600);
    for (design, mishap, name) in [
        (home, 0, "home at rest"),
        (home, 1, "home, the cat"),
        (home, 2, "home, the digger"),
        (home, 3, "home, a power cut"),
        (home, 4, "home, looking about"),
        (office, 0, "office at rest"),
        (office, 4, "office, looking about"),
        (large, 0, "large at rest"),
        (large, 4, "large, looking about"),
    ] {
        let text = Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new(theme::SANS));
        let mut cx = HeadlessAppContext::with_platform(text, Arc::new(Assets), current_headless_renderer);
        cx.allow_parking();
        cx.update(|cx| {
            init(cx);
            theme::init(ThemeMode::Dark, cx);
        });
        let mut shown = None;
        let began = Instant::now();
        let window = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
            let made = running::rooms::turning(cx, design, mishap);
            shown = Some(made.clone());
            cx.new(|cx| component::Root::new(made, window, cx))
        })?;
        let view = shown.ok_or("no view")?;
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))?;
        let opened = began.elapsed();
        let mut times = Vec::with_capacity(FRAMES);
        for frame in 0..FRAMES {
            let start = Instant::now();
            cx.update_window(window.into(), |_, window, cx| {
                view.update(
                    cx,
                    |view, cx| if mishap == 4 { view.look_about(frame, cx) } else { cx.notify() },
                );
                window.draw(cx).clear(cx);
            })?;
            times.push(start.elapsed());
            if let Some(folder) = &folder
                && [40, 90, 120, 150, 180, 399].contains(&frame)
            {
                let file = format!("{}-{frame:03}.png", name.replace(' ', "-"));
                cx.capture_screenshot(window.into())?.save(folder.join(file))?;
            }
            // As a screen would, so that things take the time they take.
            std::thread::sleep(Duration::from_millis(16).saturating_sub(start.elapsed()));
        }
        times.sort();
        let at = |share: f64| times.get((share * (FRAMES - 1) as f64) as usize).copied().unwrap_or_default();
        println!(
            "{name}: median {:.1?}, 19 in 20 under {:.1?}, slowest {:.1?}; opened in {opened:.1?}",
            at(0.5),
            at(0.95),
            at(1.)
        );
    }
    Ok(())
}
