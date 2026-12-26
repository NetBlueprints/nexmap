use std::{path::PathBuf, sync::Arc};

use gpui_kit::{AnyView, App, AppContext as _, Window, component::ActiveTheme as _};
use nexmap_update::{Asset, Install, Manifest, Version, install::Packager};

use super::{Newer, News, Notice, State, UpdatesView, init_with};
use crate::{
    frames::Shot,
    home,
    intro::Look,
    settings::{self, Updates as Choice},
    shell::Shell,
};

const NOTES: &str = "Quicker with large designs, and easier to find your way in.

### Diagram

- **Find any device by its address**, name or serial number.
- Paste a list of names to add many devices at once.
- Press `Alt` while you drag to leave a copy behind.

### Fixed

- Text on dark zones is easier to read.
- Moving a rack keeps the notes beside it. See [the list of fixes](https://github.com/NetBlueprints/nexmap/issues).
";
const EARLIER: &str = "### Racks

- Label strips print to scale.
- Doors open the right way on racks that stand back to back.
";

fn newer(versions: usize, file: bool) -> Newer {
    let version = Version::new(1, 4, 0);
    let asset = Asset {
        name: "nexmap-1.4.0-linux-x86_64.AppImage".into(),
        kind: "appimage".into(),
        system: "linux".into(),
        processor: "x86_64".into(),
        size: 24_300_000,
        sha256: String::new(),
        needs: None,
    };
    let news = [News::read("1.4.0", NOTES), News::read("1.3.0", EARLIER)];
    let why = "The new version has no file for this computer. The download page lists what there is.";
    Newer {
        manifest: Arc::new(Manifest {
            format: 1,
            version,
            date: "2026-03-09".into(),
            notes: Vec::new(),
            files: Vec::new(),
            signed: None,
        }),
        news: news.into_iter().take(versions).collect(),
        file: if file { Ok(asset) } else { Err(why.into()) },
    }
}

#[derive(Clone)]
struct Scene {
    install: Install,
    state: State,
    newer: Option<Newer>,
    notice: Option<Notice>,
}

fn build(scene: Scene) -> impl Fn(&mut Window, &mut App) -> AnyView + Clone + 'static {
    move |window: &mut Window, cx: &mut App| {
        cx.set_reduce_motion(true);
        let look = if cx.theme().is_dark() { Look::Dark } else { Look::Light };
        settings::change(cx, |s| (s.look, s.updates) = (look, Choice::Manual));
        let Scene { install, state, newer, notice } = scene.clone();
        let client = nexmap_update::Client::on_this_computer(9, Vec::new(), Version::new(1, 2, 0));
        let folder = std::env::temp_dir();
        let updates = init_with(client, install, &folder, Version::new(1, 2, 0), cx);
        let covered = notice.is_none();
        updates.update(cx, |updates, _| {
            updates.looked = Some(jiff::Timestamp::now().as_millisecond());
            updates.pretend(state, newer, notice.into_iter().collect());
        });
        let library = home::sample(window, cx);
        let shell = cx.new(|cx| Shell::over_home(library, window, cx));
        if covered {
            let view = cx.new(UpdatesView::new);
            shell.update(cx, |shell, cx| shell.put_over(view, window, cx));
        }
        shell.into()
    }
}

pub fn shots() -> Vec<Shot> {
    let (full, small) = ((1440., 900.), (880., 600.));
    let image = Install::AppImage("/apps/NexMap.AppImage".into());
    let scene = |state: State, newer: Option<Newer>| Scene {
        install: Install::AppImage("/apps/NexMap.AppImage".into()),
        state,
        newer,
        notice: None,
    };
    let failed = |words: &str, page: bool| State::Failed { words: words.to_owned().into(), page };
    let offline = "GitHub could not be reached. Check your connection, then try again.";
    let mut shots = Vec::new();
    for (name, (width, height), scene) in [
        ("updates-found", full, scene(State::Found, Some(newer(2, true)))),
        ("updates-looking", full, scene(State::Looking, None)),
        ("updates-newest", full, scene(State::Newest, None)),
        ("updates-offline", full, scene(failed(offline, false), None)),
        ("updates-fetching", full, scene(State::Fetching(10_400_000), Some(newer(1, true)))),
        ("updates-ready", full, scene(State::Ready(PathBuf::new()), Some(newer(1, true)))),
        (
            "updates-failed",
            full,
            scene(
                failed("The new version does not start on this computer, so NexMap kept the one you have.", true),
                Some(newer(1, true)),
            ),
        ),
        ("updates-archive", full, Scene { install: Install::Archive, ..scene(State::Found, Some(newer(1, false))) }),
        ("updates-flatpak", full, Scene { install: Install::Flatpak, ..scene(State::Idle, None) }),
        ("updates-store", full, Scene { install: Install::Store, ..scene(State::Idle, None) }),
        (
            "updates-command",
            full,
            Scene {
                install: Install::Package(Packager::Apt),
                ..scene(
                    State::ByHand {
                        words: "Your system did not let NexMap install it. The new version is downloaded and checked: this command installs it. Then close NexMap and open it again.".into(),
                        command: Some("sudo apt-get install --yes '/files/updates/nexmap-1.4.0-linux-x86_64.deb'".into()),
                        show: None,
                    },
                    Some(newer(1, true)),
                )
            },
        ),
        ("updates-small", small, scene(State::Found, Some(newer(2, true)))),
    ] {
        shots.extend(Shot::both(name, width, height, build(scene)));
    }
    for (name, (width, height), notice) in [
        ("notice-ask", full, Notice::Ask),
        ("notice-news", full, Notice::News),
        ("notice-not-installed", full, Notice::NotInstalled("1.4.0".into())),
        ("notice-went-back", full, Notice::WentBack("1.4.0".into())),
        ("notice-crash", full, Notice::Crash("In: here".into())),
        ("notice-ask-small", small, Notice::Ask),
    ] {
        let found = Scene { install: image.clone(), state: State::Idle, newer: None, notice: Some(notice) };
        shots.extend(Shot::both(name, width, height, build(found)));
    }
    for (name, (width, height), at) in
        [("whats-new", full, 0), ("whats-new-fixed", full, 1), ("whats-new-small", small, 0)]
    {
        shots.extend(Shot::both(name, width, height, move |window: &mut Window, cx: &mut App| {
            cx.set_reduce_motion(true);
            let version = super::this_version();
            let updates = init_with(None, Install::Archive, &std::env::temp_dir(), version, cx);
            updates.update(cx, |updates, _| updates.before = Some(Version::new(0, 4, 0)));
            let library = home::sample(window, cx);
            let shell = cx.new(|cx| Shell::over_home(library, window, cx));
            let view = cx.new(super::WhatsNew::new);
            view.update(cx, |view, cx| view.choose(at, cx));
            shell.update(cx, |shell, cx| shell.put_over(view, window, cx));
            shell.into()
        }));
    }
    shots
}
