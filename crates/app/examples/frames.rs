//! Draws the interface to PNG files without opening a window.
//!
//! `cargo run -p nexmap-app --features frames --example frames -- <folder> [name]`

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{platform::current_headless_renderer, *};
use nexmap_app::{assets::Assets, editor, frames, home, intro::Look, rack, settings, shell, theme};

/// Longer than any entrance.
const ENTRANCE: Duration = Duration::from_millis(400);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Pictures are read by a process of their own, as in the app.
    if nexmap_images::worker::answer(std::env::args_os())
        || nexmap_picture::process::answer(std::env::args_os())
    {
        return Ok(());
    }
    nexmap_images::worker::use_this_program();
    let mut args = std::env::args().skip(1);
    let folder = PathBuf::from(args.next().ok_or("usage: frames <folder> [name]")?);
    let wanted = args.next().unwrap_or_default();
    std::fs::create_dir_all(&folder)?;

    for shot in frames::all().into_iter().filter(|shot| shot.name.contains(&wanted)) {
        let text = Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new(theme::SANS));
        let mut cx = HeadlessAppContext::with_platform(text, Arc::new(Assets), current_headless_renderer);
        // The library answers from real threads.
        cx.allow_parking();
        cx.update(|cx| {
            init(cx);
            theme::init(shot.mode, cx);
            // So that a picture that changes a setting keeps its colours.
            settings::change(cx, |s| s.look = if shot.mode.is_dark() { Look::Dark } else { Look::Light });
            // So that shortcuts are shown.
            editor::init(cx);
            home::init(cx);
            rack::init(cx);
            shell::init(cx);
        });
        let window = cx.open_window(size(px(shot.width), px(shot.height)), |window, cx| {
            let view = (shot.build)(window, cx);
            cx.new(|cx| component::Root::new(view, window, cx))
        })?;
        cx.run_until_parked();
        // Let anything that fades in arrive before the picture is taken.
        for _ in 0..2 {
            cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))?;
            std::thread::sleep(ENTRANCE);
            cx.advance_clock(ENTRANCE);
            cx.run_until_parked();
        }
        let mut slowest = Duration::ZERO;
        for _ in 0..10 {
            let start = Instant::now();
            cx.update_window(window.into(), |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })?;
            cx.run_until_parked();
            slowest = slowest.max(start.elapsed());
        }
        let file = folder.join(format!("{}.png", shot.name));
        cx.capture_screenshot(window.into())?.save(&file)?;
        println!("{} (slowest of 10 frames: {slowest:.1?})", shot.name);
    }
    Ok(())
}
