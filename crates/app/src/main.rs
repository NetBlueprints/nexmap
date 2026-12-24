#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gpui_kit::{component::ThemeMode, *};
use nexmap_app::{
    audio, editor, home,
    shell::{self, Shell},
    store::Store,
    theme,
};
use nexmap_library::Places;

fn main() {
    application().with_assets(nexmap_app::assets::Assets).run(|cx| {
        init(cx);
        theme::init(ThemeMode::Dark, cx);
        audio::init(cx);
        editor::init(cx);
        home::init(cx);
        shell::init(cx);
        // Without a library the app still opens, and says that it cannot save.
        if let Err(error) = Places::system().and_then(|places| Store::init(places, cx)) {
            eprintln!("nexmap: {error}");
        }
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(1280.), px(820.)), cx)),
            window_min_size: Some(size(px(880.), px(600.))),
            app_id: Some("xyz.nexmap.NexMap".into()),
            titlebar: Some(TitlebarOptions { title: Some("NexMap".into()), ..Default::default() }),
            ..Default::default()
        };
        open_window(options, cx, |window, cx| cx.new(|cx| Shell::start(window, cx))).detach_and_log_err(cx);
    });
}
