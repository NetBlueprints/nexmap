//! Times the racks in 3D while the view turns, and in a flat row in five areas: twenty
//! full racks, 800 cables. Then the same with twenty full vertical brackets, and with gear
//! that is made of parts.
//!
//! `cargo run -p nexmap-app --release --features frames --example turn -- [views]`

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{component::ThemeMode, platform::current_headless_renderer, *};
use nexmap_app::{assets::Assets, rack, theme};

const FRAMES: usize = 120;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let views = [
        "row",
        "all",
        "rear",
        "near",
        "flat",
        "flat-all",
        "brackets",
        "flat-brackets",
        // Every switch and server made of parts, and cables of every kind.
        "row-parts",
        "all-parts",
        "near-parts",
        "flat-parts",
        "flat-all-parts",
        "flat-near-parts",
    ];
    let wanted: Vec<String> = std::env::args().skip(1).collect();
    for view in views.into_iter().filter(|v| wanted.is_empty() || wanted.iter().any(|w| w == v)) {
        let text = Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new(theme::SANS));
        let mut cx = HeadlessAppContext::with_platform(text, Arc::new(Assets), current_headless_renderer);
        cx.allow_parking();
        cx.update(|cx| {
            init(cx);
            theme::init(ThemeMode::Dark, cx);
            rack::init(cx);
        });
        let mut designer = None;
        let window = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
            let made = rack::busy_hall(view, window, cx);
            designer = Some(made.clone());
            cx.new(|cx| component::Root::new(made, window, cx))
        })?;
        let designer = designer.ok_or("no designer")?;
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))?;
        }
        for turning in [true, false] {
            // Long enough for full detail to come back.
            std::thread::sleep(Duration::from_millis(200));
            let mut times = Vec::with_capacity(FRAMES);
            for _ in 0..FRAMES {
                let start = Instant::now();
                cx.update_window(window.into(), |_, window, cx| {
                    designer.update(cx, |racks, cx| {
                        if turning && racks.is_in_3d() { racks.turn_room(0.004, 0., cx) } else { cx.notify() }
                    });
                    window.draw(cx).clear(cx);
                })?;
                times.push(start.elapsed());
            }
            times.sort();
            let at =
                |share: f64| times.get((share * (FRAMES - 1) as f64) as usize).copied().unwrap_or_default();
            println!(
                "{view} {}: median {:.1?}, 19 in 20 under {:.1?}, slowest {:.1?}",
                if turning { "turning" } else { "at rest, all drawn again" },
                at(0.5),
                at(0.95),
                at(1.)
            );
        }
    }
    Ok(())
}
