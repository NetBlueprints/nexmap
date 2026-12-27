#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use futures::{StreamExt as _, channel::mpsc};
use gpui_kit::{
    component::{ThemeMode, TitleBar},
    *,
};
use nexmap_app::{
    audio, editor, home, place, rack,
    report::{crash, unopened},
    settings,
    shell::{self, Shell},
    store::Store,
    theme, transfer, updates,
};
use nexmap_library::{Error, Home};

/// Counts only in a process that reads pictures.
#[global_allocator]
static MEMORY: nexmap_picture::limit::Counted = nexmap_picture::limit::Counted;

/// The file a `file://` link points to. Other links are ignored.
fn file(url: &str) -> Option<PathBuf> {
    url::Url::parse(url).ok().filter(|url| url.scheme() == "file")?.to_file_path().ok()
}

fn main() {
    // Pictures are read in a process of their own. This is one, if it was started for that.
    if nexmap_images::worker::answer(std::env::args_os())
        || nexmap_picture::process::answer(std::env::args_os())
    {
        return;
    }
    nexmap_images::worker::use_this_program();
    nexmap_app::sandbox::look();
    // The version before this one may still be closing.
    if nexmap_update::install::begin(std::env::args_os()) {
        return;
    }
    // Also how the packages are tested: it needs every library, but no screen.
    if std::env::args_os().nth(1).is_some_and(|arg| arg == "--version" || arg == "-V") {
        println!("NexMap {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    // A new version that twice showed no window gives way to the one before it. This comes
    // ahead of everything that could be what goes wrong.
    // The Store looks after its own.
    let home = Home::system(nexmap_update::install::is_packaged());
    if let Ok(home) = home.as_ref()
        && !nexmap_update::install::is_from_store()
        && nexmap_update::starts::guard(&home.downloads, &updates::this_version())
    {
        return;
    }
    let (asked, mut requests) = mpsc::unbounded::<Vec<PathBuf>>();
    // Linux and Windows name the file on the command line…
    let named: Vec<PathBuf> =
        std::env::args_os().skip(1).map(PathBuf::from).filter(|path| path.is_file()).collect();
    if !named.is_empty() {
        let _ = asked.unbounded_send(named);
    }
    // From here on something could keep the window from opening.
    unopened::watch();
    if !unopened::has_screen() {
        eprintln!("nexmap: there is no screen here to open a window on");
        std::process::exit(1);
    }
    let app = application().with_assets(nexmap_app::assets::Assets);
    // …and macOS sends it as a link, at any time.
    app.on_open_urls(move |urls| {
        let _ = asked.unbounded_send(urls.iter().filter_map(|url| file(url)).collect());
    });

    app.run(|cx| {
        theme::add_fonts(cx);
        init(cx);
        theme::init(ThemeMode::Dark, cx);
        audio::init(cx);
        editor::init(cx);
        home::init(cx);
        rack::init(cx);
        transfer::init(cx);
        shell::init(cx);
        // Without a library the app still opens, and says that it cannot save.
        let mut before = None;
        let mut data = None;
        let home = home.inspect(|home| {
            data = Some(home.places.data.clone());
            crash::watch(home.places.data.clone());
            updates::init(&home.places.data, &home.downloads, cx);
        });
        let opened = home.and_then(|home| {
            loop {
                match Store::init_home(home.clone(), cx) {
                    // An empty library here would look as if everything had gone.
                    Err(Error::OpenElsewhere) if unopened::waits_for_other() => {}
                    opened => return opened,
                }
            }
        });
        match opened {
            // The person will come back to it.
            Err(Error::OpenElsewhere) => return cx.quit(),
            Ok(store) => {
                // Read before there is a window, so that it opens where it was and in
                // the right colours.
                let held = store.read(cx).now(|library| Ok((settings::read(library)?, place::read(library))));
                if let Ok((stored, place)) = held {
                    if stored.1.is_some() {
                        settings::adopt(&stored, cx);
                    }
                    before = place;
                }
            }
            Err(error) => {
                eprintln!("nexmap: {error}");
                Store::is_closed(&error, cx);
            }
        }
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let (screens, ids): (Vec<_>, Vec<_>) = place::screens(cx).into_iter().unzip();
        let (bounds, screen) = place::Place::restore(before.as_ref(), &screens);
        // Taken once the library has made its folder.
        let turn = data.as_deref().map(place::Turn::take);
        let bounds = turn.as_ref().map_or(bounds, |t| t.beside(bounds, screen.and_then(|i| screens.get(i))));
        if let Some(turn) = turn {
            cx.set_global(turn);
        }
        let options = WindowOptions {
            window_bounds: Some(bounds),
            display_id: screen.and_then(|i| ids.get(i).copied()),
            window_min_size: Some(place::least(&screens)),
            app_id: Some("xyz.nexmap.NexMap".into()),
            icon: nexmap_app::assets::window_icon(),
            // The app draws its own title bar, so it matches the theme on every system.
            window_decorations: Some(WindowDecorations::Client),
            ..TitleBar::window_options()
        };
        let opened = open_window(options, cx, |window, cx| {
            updates::watch(window, cx);
            // The first of these comes just before a frame is drawn, and the second after it.
            window.on_next_frame(|window, _| window.on_next_frame(|_, _| unopened::drawn()));
            cx.new(|cx| {
                place::watch(window, cx);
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
        });
        cx.spawn(async move |cx| {
            if let Err(error) = opened.await {
                // Without a window there is nothing to stay for.
                eprintln!("nexmap: the window could not be opened: {error}");
                unopened::tell();
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}
