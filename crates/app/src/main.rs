#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use futures::{StreamExt as _, channel::mpsc};
use gpui_kit::{
    component::{ThemeMode, TitleBar},
    *,
};
use nexmap_app::{
    audio, editor, home, rack,
    shell::{self, Shell},
    store::Store,
    theme,
};
use nexmap_library::Places;

/// The file a `file://` link points to. Other links are ignored.
fn file(url: &str) -> Option<PathBuf> {
    url::Url::parse(url).ok().filter(|url| url.scheme() == "file")?.to_file_path().ok()
}

fn main() {
    let (asked, mut requests) = mpsc::unbounded::<Vec<PathBuf>>();
    // Linux and Windows name the file on the command line…
    let named: Vec<PathBuf> =
        std::env::args_os().skip(1).map(PathBuf::from).filter(|path| path.is_file()).collect();
    if !named.is_empty() {
        let _ = asked.unbounded_send(named);
    }
    let app = application().with_assets(nexmap_app::assets::Assets);
    // …and macOS sends it as a link, at any time.
    app.on_open_urls(move |urls| {
        let _ = asked.unbounded_send(urls.iter().filter_map(|url| file(url)).collect());
    });

    app.run(|cx| {
        init(cx);
        theme::init(ThemeMode::Dark, cx);
        audio::init(cx);
        editor::init(cx);
        home::init(cx);
        rack::init(cx);
        shell::init(cx);
        // Without a library the app still opens, and says that it cannot save.
        if let Err(error) = Places::system().and_then(|places| Store::init(places, cx)) {
            eprintln!("nexmap: {error}");
        }
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(1280.), px(820.)), cx)),
            window_min_size: Some(size(px(880.), px(600.))),
            app_id: Some("xyz.nexmap.NexMap".into()),
            // The app draws its own title bar, so it matches the theme on every system.
            window_decorations: Some(WindowDecorations::Client),
            ..TitleBar::window_options()
        };
        open_window(options, cx, |window, cx| {
            cx.new(|cx| {
                cx.spawn_in(window, async move |shell: WeakEntity<Shell>, cx| {
                    while let Some(paths) = requests.next().await {
                        let opened = shell
                            .update_in(cx, |shell, window, cx| shell.open_from_system(paths, window, cx));
                        if opened.is_err() {
                            break;
                        }
                    }
                })
                .detach();
                Shell::start(window, cx)
            })
        })
        .detach_and_log_err(cx);
    });
}
