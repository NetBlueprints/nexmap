//! New versions, what is new and reports, through the real window: over a library on
//! disk, and a server on this computer in GitHub's place.

#![allow(clippy::unwrap_used)]

use std::{
    cell::RefCell,
    collections::HashMap,
    io::{BufRead as _, BufReader, Write as _},
    net::TcpListener,
    path::Path,
    rc::Rc,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use gpui_kit::{
    AppContext as _, Bounds, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext,
    component::{Root, WindowExt as _},
    px, size,
    test::TestWindowExt as _,
};
use nexmap_app::{
    editor, home, keys, rack,
    report::{Form, Report},
    settings::{self, Updates as Choice},
    shell::{self, Shell},
    store::Store,
    updates::{self, Updates},
};
use nexmap_library::{Library, NewProject, Places};
use nexmap_model::Document;
use nexmap_update::{Client, Install, SigningKey, Version, install::Who};
use serde_json::json;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const FILE: &str = "nexmap-1.1.0-linux-x86_64.AppImage";

/// Offers version 1.1.0, and remembers what it was asked for.
struct Server {
    port: u16,
    key: SigningKey,
    heard: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn new() -> Self {
        let key = SigningKey::new().unwrap();
        let body = b"#!/bin/sh\necho 'NexMap 1.1.0'\n".to_vec();
        let hash = ring::digest::digest(&ring::digest::SHA256, &body);
        let hash: String = hash.as_ref().iter().map(|b| format!("{b:02x}")).collect();
        let list = json!({
            "format": 1, "version": "1.1.0", "date": "2026-02-03",
            "notes": [{ "version": "1.1.0", "text": "- Quicker" }, { "version": "1.0.0", "text": "- First" }],
            "files": [{
                "name": FILE, "kind": "appimage", "system": std::env::consts::OS,
                "processor": std::env::consts::ARCH, "size": body.len(), "sha256": hash,
            }],
        });
        let list = list.to_string().into_bytes();
        let latest = "/releases/latest/download/update.json";
        let answers: HashMap<String, Vec<u8>> = [
            (format!("{latest}.sig"), key.sign(&list).into_bytes()),
            (latest.to_owned(), list),
            (format!("/releases/download/v1.1.0/{FILE}"), body),
        ]
        .into();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let heard = Arc::new(Mutex::new(Vec::new()));
        let listening = heard.clone();
        thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let lines = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok);
                let asked: Vec<String> = lines.take_while(|line| !line.is_empty()).collect();
                let path = asked[0].split(' ').nth(1).unwrap().to_owned();
                let body = &answers[&path];
                listening.lock().unwrap().push(path);
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(body);
            }
        });
        Self { port, key, heard }
    }

    fn client(&self) -> Client {
        Client::on_this_computer(self.port, vec![self.key.public().unwrap()], Version::new(1, 0, 0)).unwrap()
    }

    fn heard(&self) -> usize {
        self.heard.lock().unwrap().len()
    }
}

struct Bench {
    shell: Entity<Shell>,
    store: Entity<Store>,
    updates: Entity<Updates>,
}

/// Opens version 1.0.0 over a folder, as someone who has been here unless `new`.
fn open<'a>(
    cx: &'a mut TestAppContext,
    folder: &Path,
    new: bool,
    client: Option<Client>,
    install: Install,
) -> (Bench, &'a mut VisualTestContext) {
    if !new {
        let places = Places { data: folder.join("data"), library: folder.join("designs") };
        let (mut library, _) = Library::open(places).unwrap();
        library.set_setting("profile", &json!({ "look": "dark", "name": "Robin" })).unwrap();
    }
    open_as_it_is(cx, folder, client, install)
}

/// The same, with the settings and all else that is there.
fn open_as_it_is<'a>(
    cx: &'a mut TestAppContext,
    folder: &Path,
    client: Option<Client>,
    install: Install,
) -> (Bench, &'a mut VisualTestContext) {
    let places = Places { data: folder.join("data"), library: folder.join("designs") };
    let (store, updates) = cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::theme::init(gpui_kit::component::ThemeMode::Dark, cx);
        editor::init(cx);
        home::init(cx);
        rack::init(cx);
        shell::init(cx);
        let updates = updates::init_with(client, install, &places.data, Version::new(1, 0, 0), cx);
        (Store::init(places, cx).unwrap(), updates)
    });
    let slot = Rc::new(RefCell::new(None));
    let inside = slot.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let shell = cx.new(|cx| Shell::start(window, cx));
        *inside.borrow_mut() = Some(shell.clone());
        Root::new(shell, window, cx)
    });
    cx.simulate_resize(size(px(1440.), px(900.)));
    let shell = slot.borrow().clone().unwrap();
    for _ in 0..3 {
        settle(cx);
    }
    (Bench { shell, store, updates }, cx)
}

fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn wait(cx: &mut VisualTestContext, time: Duration) {
    cx.executor().advance_clock(time);
    settle(cx);
}

fn bounds(cx: &mut VisualTestContext, name: &'static str) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(name)
}

fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = bounds(cx, name).unwrap_or_else(|| panic!("{name} is not on screen")).center();
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

fn button(cx: &mut VisualTestContext, id: &'static str) {
    cx.update(|window, cx| window.click(id, cx));
    settle(cx);
}

fn archive() -> Install {
    Install::Archive
}

impl Bench {
    fn chip(&self, cx: &mut VisualTestContext) -> Option<String> {
        self.updates.read_with(cx, |updates, _| updates.chip().map(|words| words.to_string()))
    }

    #[cfg(unix)]
    fn state(&self, cx: &mut VisualTestContext) -> updates::State {
        self.updates.read_with(cx, |updates, _| updates.state.clone())
    }
}

#[gpui_kit::test]
fn nothing_is_asked_of_github_until_the_person_agrees(cx: &mut TestAppContext) {
    let (server, folder) = (Server::new(), tempfile::tempdir().unwrap());
    let (bench, cx) = open(cx, folder.path(), false, Some(server.client()), archive());
    // What is new comes first, because this is the first version that can say so.
    button(cx, "whats-new-done");
    wait(cx, DAY * 3);
    assert_eq!(server.heard(), 0);
    assert!(bounds(cx, "notice").is_some(), "the question waits");
    button(cx, "notice-yes");
    settle(cx);
    assert!(server.heard() > 0);
    assert_eq!(cx.update(|_, cx| settings::with(cx, |s| s.updates)), Choice::Automatic);
    assert!(bounds(cx, "notice").is_none());
    assert_eq!(bench.chip(cx).as_deref(), Some("Version 1.1.0 is out"));
    assert!(bounds(cx, "update-chip").is_some());
    // Not again the same day, and nothing is fetched by itself.
    let before = server.heard();
    wait(cx, Duration::from_secs(3 * 60 * 60));
    assert_eq!(server.heard(), before);
    assert!(!server.heard.lock().unwrap().iter().any(|path| path.contains(FILE)));
}

#[gpui_kit::test]
fn only_when_i_ask_means_that(cx: &mut TestAppContext) {
    let (server, folder) = (Server::new(), tempfile::tempdir().unwrap());
    {
        let (_, cx) = open(cx, folder.path(), false, Some(server.client()), archive());
        button(cx, "whats-new-close");
        // Closing the question is an answer too.
        button(cx, "notice-close");
        assert_eq!(cx.update(|_, cx| settings::with(cx, |s| s.updates)), Choice::Manual);
        wait(cx, DAY * 3);
        assert_eq!(server.heard(), 0);
    }
    cx.dispatch_action(cx.windows()[0], keys::CheckForUpdates);
    cx.run_until_parked();
    assert!(server.heard() > 0);
}

#[gpui_kit::test]
fn what_is_new_and_the_question_are_shown_once(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let stored = {
        let (bench, cx) = open(cx, folder.path(), false, None, archive());
        assert!(bounds(cx, "whats-new").is_some() && bounds(cx, "notice").is_none());
        // A version of fixes alone has no tabs.
        if bounds(cx, "whats-new-fixed").is_some() {
            click(cx, "whats-new-fixed");
        }
        button(cx, "whats-new-all");
        assert!(bounds(cx, "help").is_some() && bounds(cx, "whats-new").is_none());
        settle(cx);
        bench.store.read_with(cx, |store, _| store.now(|library| library.setting("updates"))).unwrap()
    };
    assert_eq!(stored.unwrap()["ran"], "1.0.0");
    // Without a key there is nothing to ask about.
    let mut again = TestAppContext::single();
    let (bench, cx) = open(&mut again, folder.path(), false, None, archive());
    assert!(bench.updates.read_with(cx, |updates, _| updates.notice().is_none()));
    assert!(bounds(cx, "whats-new").is_none(), "once is enough");
}

/// The settings come before the record of the last look. A look in between wrote a record of its
/// own over it: nobody heard what was new, and GitHub was asked at every start.
#[gpui_kit::test]
fn once_a_day_neither_asks_at_every_start_nor_forgets_what_is_new(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    {
        let (_, cx) = open(cx, folder.path(), false, None, archive());
        cx.update(|_, cx| settings::change(cx, |s| s.updates = Choice::Automatic));
        settle(cx);
    }
    let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    let set = |looked: i64| {
        let (mut library, _) = Library::open(places.clone()).unwrap();
        library.set_setting("updates", &json!({ "ran": "0.4.0", "looked": looked })).unwrap();
    };
    set(now - 60 * 60 * 1000);
    let server = Server::new();
    {
        let mut again = TestAppContext::single();
        let (bench, cx) = open_as_it_is(&mut again, folder.path(), Some(server.client()), archive());
        assert_eq!(cx.update(|_, cx| settings::with(cx, |s| s.updates)), Choice::Automatic);
        assert!(bounds(cx, "whats-new").is_some(), "it is new here");
        assert_eq!(server.heard(), 0, "an hour ago is not a day ago");
        let ran = bench.updates.read_with(cx, |updates, _| updates.before().map(ToString::to_string));
        assert_eq!(ran.as_deref(), Some("0.4.0"));
    }
    set(now - 25 * 60 * 60 * 1000);
    let mut again = TestAppContext::single();
    let (_, cx) = open_as_it_is(&mut again, folder.path(), Some(server.client()), archive());
    assert!(server.heard() > 0, "a day has passed");
    assert!(bounds(cx, "whats-new").is_some());
}

#[gpui_kit::test]
fn what_is_new_waits_for_what_went_wrong(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let data = folder.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("crash-note.txt"), "In: rules.rs, line 7\n").unwrap();
    let (_bench, cx) = open(cx, folder.path(), false, None, archive());
    assert!(bounds(cx, "notice").is_some() && bounds(cx, "whats-new").is_none());
    button(cx, "notice-close");
    assert!(bounds(cx, "whats-new").is_some());
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(bounds(cx, "whats-new").is_none());
}

#[gpui_kit::test]
fn nothing_is_new_to_someone_new(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (bench, cx) = open(cx, folder.path(), true, None, archive());
    assert!(bench.updates.read_with(cx, |updates, _| updates.notice().is_none()));
    assert!(bounds(cx, "whats-new").is_none());
}

#[gpui_kit::test]
fn a_flatpak_asks_nobody_and_says_why(cx: &mut TestAppContext) {
    let (server, folder) = (Server::new(), tempfile::tempdir().unwrap());
    let (bench, cx) = open(cx, folder.path(), false, Some(server.client()), Install::Flatpak);
    button(cx, "whats-new-done");
    assert!(bounds(cx, "notice").is_none(), "there is nothing to agree to");
    cx.update(|_, cx| settings::change(cx, |s| s.updates = Choice::Automatic));
    cx.dispatch_action(keys::CheckForUpdates);
    settle(cx);
    assert!(bounds(cx, "updates").is_some());
    assert_eq!(server.heard(), 0);
    assert!(bench.updates.read_with(cx, |u, _| u.why_not()).unwrap().contains("Flatpak"));
    button(cx, "updates-page");
    assert_eq!(cx.opened_url().as_deref(), Some(nexmap_update::DOWNLOADS));
}

#[gpui_kit::test]
fn one_from_the_store_leaves_new_versions_to_it(cx: &mut TestAppContext) {
    let (server, folder) = (Server::new(), tempfile::tempdir().unwrap());
    // A NexMap from the installer shares the library, and has heard of a new version.
    let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
    let (mut library, _) = Library::open(places).unwrap();
    library.set_setting("updates", &json!({ "known": "1.1.0" })).unwrap();
    drop(library);
    let downloads = folder.path().join("data/updates");
    std::fs::create_dir_all(&downloads).unwrap();
    std::fs::write(downloads.join("nexmap-updating-to"), "1.1.0\n1.0.0\n").unwrap();

    let (bench, cx) = open(cx, folder.path(), false, Some(server.client()), Install::Store);
    // What came with it is told as everywhere.
    button(cx, "whats-new-done");
    assert!(bounds(cx, "notice").is_none(), "there is nothing to agree to");
    assert!(bounds(cx, "updates-chip").is_none());
    assert!(bench.updates.read_with(cx, |u, _| u.chip()).is_none());
    cx.update(|_, cx| settings::change(cx, |s| s.updates = Choice::Automatic));
    wait(cx, Duration::from_secs(26 * 60 * 60));
    cx.dispatch_action(keys::CheckForUpdates);
    settle(cx);
    assert_eq!(server.heard(), 0);
    let why = bench.updates.read_with(cx, |u, _| u.why_not()).unwrap();
    assert_eq!(why, "The Microsoft Store brings new versions, often later than the download page.");
    assert!(downloads.join("nexmap-updating-to").exists(), "that is not its own");
    button(cx, "updates-store");
    assert!(cx.opened_url().unwrap().starts_with("ms-windows-store://"));
}

/// An installer replaces the files, and a window that is open stays what it was.
#[gpui_kit::test]
fn a_window_from_before_the_update_says_that_it_is_the_old_one(cx: &mut TestAppContext) {
    let (server, folder) = (Server::new(), tempfile::tempdir().unwrap());
    let (bench, cx) = open(cx, folder.path(), false, Some(server.client()), archive());
    let ran = |ran: &str, cx: &mut VisualTestContext| {
        let kept = json!({ "ran": ran });
        bench.store.read_with(cx, |store, _| store.now(|l| l.set_setting("updates", &kept))).unwrap();
    };
    let told = |cx: &mut VisualTestContext| {
        cx.deactivate_window();
        cx.update(|window, _| window.activate_window());
        settle(cx);
        cx.update(|window, cx| window.notifications(cx).len())
    };
    assert_eq!(told(cx), 0);
    ran("1.1.0", cx);
    assert_eq!(told(cx), 1);
    wait(cx, Duration::from_secs(1));
    button(cx, "note-read");
    wait(cx, Duration::from_secs(1));
    assert_eq!(told(cx), 0, "once is enough");
    // It does not make itself the newest again either.
    bench.updates.update(cx, |updates, cx| updates.look(cx));
    settle(cx);
    let kept = bench.store.read_with(cx, |store, _| store.now(|l| l.setting("updates"))).unwrap().unwrap();
    assert!(kept["looked"].is_i64() && kept["ran"] == "1.1.0", "{kept}");
}

#[cfg(unix)]
mod installing {
    use std::{fs, os::unix::fs::PermissionsExt as _, path::PathBuf};

    use gpui_kit::{ScrollDelta, ScrollEvent, point};
    use nexmap_app::{shell::Side, updates::State};

    use super::*;

    fn image(folder: &Path) -> PathBuf {
        let image = folder.join("NexMap.AppImage");
        fs::write(&image, "#!/bin/sh\necho 'NexMap 1.0.0'\n").unwrap();
        fs::set_permissions(&image, fs::Permissions::from_mode(0o755)).unwrap();
        fs::canonicalize(image).unwrap()
    }

    /// Everything up to the button that installs.
    fn fetch(bench: &Bench, cx: &mut VisualTestContext) {
        cx.dispatch_action(keys::CheckForUpdates);
        settle(cx);
        assert!(matches!(bench.state(cx), State::Found));
        button(cx, "updates-fetch");
        wait(cx, Duration::from_secs(1));
        assert!(matches!(bench.state(cx), State::Ready(_)));
    }

    #[gpui_kit::test]
    fn unsaved_work_is_kept_before_anything_is_installed(cx: &mut TestAppContext) {
        let (server, folder) = (Server::new(), tempfile::tempdir().unwrap());
        let image = image(folder.path());
        let install = Install::AppImage(image.clone());
        let (bench, cx) = open(cx, folder.path(), false, Some(server.client()), install);
        cx.update(|window, cx| {
            bench.shell.update(cx, |shell, cx| shell.create(Document::new("Harbour"), window, cx));
        });
        settle(cx);
        settle(cx);
        let project = bench.shell.read_with(cx, |shell, _| shell.project().cloned()).unwrap();
        let (session, id) = project.read_with(cx, |p, _| (p.session.clone(), p.id().clone()));
        fetch(&bench, cx);
        session.update(cx, |session, cx| {
            session.edit("Describe", cx, |d| d.project.description = "Not saved yet".into());
        });
        drop((project, session));
        // The window goes, so it cannot be looked at again afterwards.
        cx.update(|window, cx| window.click("updates-install", cx));
        for _ in 0..4 {
            cx.executor().advance_clock(Duration::from_secs(1));
            cx.run_until_parked();
        }
        assert!(fs::read_to_string(&image).unwrap().contains("1.1.0"));
        assert!(cx.windows().is_empty(), "it closes to open the new version");
        // The project's file is let go of with the window.
        drop(bench.shell);
        TestAppContext::update(cx, |_| {});
        cx.run_until_parked();
        let draft = bench.store.read_with(cx, |store, _| {
            store.now(|library| {
                Ok(library
                    .open_project(&id, None, nexmap_library::Mode::Edit)?
                    .draft
                    .map(|draft| draft.document))
            })
        });
        assert_eq!(draft.unwrap().unwrap().project.description, "Not saved yet");
    }

    /// Whoever installs in the middle of something goes on where they were.
    #[gpui_kit::test]
    fn the_project_that_was_open_comes_back_with_the_new_version_once(cx: &mut TestAppContext) {
        let (server, folder) = (Server::new(), tempfile::tempdir().unwrap());
        {
            let install = Install::AppImage(image(folder.path()));
            let (bench, cx) = open(cx, folder.path(), false, Some(server.client()), install);
            cx.update(|window, cx| {
                bench.shell.update(cx, |shell, cx| shell.create(Document::new("Harbour"), window, cx));
            });
            settle(cx);
            bench.shell.update_in(cx, |s, window, cx| s.turn_to(Side::Racks, window, cx));
            settle(cx);
            fetch(&bench, cx);
            cx.update(|window, cx| window.click("updates-install", cx));
            for _ in 0..4 {
                cx.executor().advance_clock(Duration::from_secs(1));
                cx.run_until_parked();
            }
            assert!(cx.windows().is_empty(), "it closes to open the new version");
            drop(bench);
            TestAppContext::update(cx, |_| {});
            cx.run_until_parked();
        }
        for is_open in [true, false] {
            let mut again = TestAppContext::single();
            let (bench, cx) = open_as_it_is(&mut again, folder.path(), None, archive());
            settle(cx);
            let showing = bench.shell.read_with(cx, |shell, cx| {
                let project = shell.project()?;
                Some((project.read(cx).session.read(cx).document().project.name.clone(), shell.showing()))
            });
            assert_eq!(showing, is_open.then(|| ("Harbour".to_owned(), Some(Side::Racks))));
        }
    }

    /// Gone in the meantime, or asked for long ago.
    #[gpui_kit::test]
    fn what_cannot_be_opened_again_leads_to_the_library(_: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as i64;
        let places = Places { data: folder.path().join("data"), library: folder.path().join("designs") };
        let id = {
            let (mut library, _) = Library::open(places.clone()).unwrap();
            library.set_setting("profile", &json!({ "look": "dark", "name": "Robin" })).unwrap();
            library
                .create_project(Document::new("Harbour"), &NewProject::default())
                .unwrap()
                .project
                .id()
                .clone()
        };
        for (id, at, is_said) in [(id.as_str(), now - DAY.as_millis() as i64, false), ("gone", now, true)] {
            {
                let (mut library, _) = Library::open(places.clone()).unwrap();
                library.set_setting("reopen", &json!({ "project": id, "at": at })).unwrap();
            }
            let mut again = TestAppContext::single();
            let (bench, cx) = open_as_it_is(&mut again, folder.path(), None, archive());
            settle(cx);
            assert!(bench.shell.read_with(cx, |shell, _| shell.is_home()));
            assert_eq!(cx.update(|window, cx| window.notifications(cx).len()), usize::from(is_said));
        }
    }

    /// It lay over the button that installs, and took the press for it.
    #[gpui_kit::test]
    fn no_note_lies_on_the_button_that_installs(cx: &mut TestAppContext) {
        let (server, folder) = (Server::new(), tempfile::tempdir().unwrap());
        let install = Install::AppImage(image(folder.path()));
        let (bench, cx) = open(cx, folder.path(), false, Some(server.client()), install);
        cx.simulate_resize(size(px(1264.), px(832.)));
        settle(cx);
        // The window with what is new makes room for one as well.
        let transfer = bench.shell.read_with(cx, |shell, _| shell.transfer().clone());
        transfer.update(cx, |t, cx| t.say_one(2, cx));
        settle(cx);
        wait(cx, Duration::from_secs(1));
        let (news, card) = (bounds(cx, "whats-new").unwrap(), bounds(cx, "transfer-card").unwrap());
        assert!(news.bottom() <= card.top(), "{news:?} {card:?}");
        button(cx, "whats-new-done");
        assert!(bounds(cx, "notice").is_some(), "the question is in its corner");
        transfer.update(cx, |t, cx| t.say_one(2, cx));
        settle(cx);
        wait(cx, Duration::from_secs(60));
        assert!(bounds(cx, "transfer-card").is_some(), "there is something to read, so it stays");
        fetch(&bench, cx);
        assert!(bounds(cx, "transfer-card").is_none(), "another window has opened");
        for kind in 0..5 {
            transfer.update(cx, |t, cx| t.say_one(kind, cx));
            settle(cx);
            wait(cx, Duration::from_secs(1));
            let (over, card) = (bounds(cx, "updates").unwrap(), bounds(cx, "transfer-card").unwrap());
            let install = cx.update(|window, _| window.find("updates-install").bounds());
            assert!(install.bottom() <= over.bottom() && over.bottom() <= card.top(), "{over:?} {card:?}");
            // All of what it says can be read.
            let (seen, all) = (bounds(cx, "card-words").unwrap(), bounds(cx, "card-all").unwrap());
            assert!(seen.bottom() <= card.bottom(), "{kind}: {seen:?} {card:?}");
            cx.simulate_event(ScrollEvent {
                position: seen.center(),
                delta: ScrollDelta::Pixels(point(px(0.), px(-900.))),
                ..Default::default()
            });
            settle(cx);
            let end = bounds(cx, "card-all").unwrap();
            assert_eq!(end.bottom(), seen.bottom(), "{kind}: {all:?} in {seen:?}");
        }
        assert!(bounds(cx, "notice").is_some(), "it waits behind the window");
        let at = cx.update(|window, _| window.find("updates-install").bounds().center());
        cx.simulate_click(at, Modifiers::default());
        for _ in 0..4 {
            cx.executor().advance_clock(Duration::from_secs(1));
            cx.run_until_parked();
        }
        assert!(cx.windows().is_empty(), "it closes to open the new version");
    }

    #[gpui_kit::test]
    fn a_design_in_no_file_stops_the_installation(cx: &mut TestAppContext) {
        let (server, folder) = (Server::new(), tempfile::tempdir().unwrap());
        let image = image(folder.path());
        let install = Install::AppImage(image.clone());
        let (bench, cx) = open(cx, folder.path(), false, Some(server.client()), install);
        cx.update(|window, cx| {
            bench.shell.update(cx, |shell, cx| shell.show(Document::new("Loose"), window, cx));
        });
        settle(cx);
        let diagram = bench.shell.read_with(cx, |shell, _| shell.diagram()).unwrap();
        let session = diagram.read_with(cx, |diagram, _| diagram.session().clone());
        session.update(cx, |s, cx| {
            s.edit("Describe", cx, |d| d.project.description = "Only here".into());
        });
        fetch(&bench, cx);
        button(cx, "updates-install");
        wait(cx, Duration::from_secs(2));
        assert!(fs::read_to_string(&image).unwrap().contains("1.0.0"));
        assert!(cx.update(gpui_kit::component::WindowExt::has_active_dialog));
        assert!(matches!(bench.state(cx), State::Ready(_)));
    }

    #[gpui_kit::test]
    fn a_copy_nobody_installed_points_to_the_page(cx: &mut TestAppContext) {
        let (server, folder) = (Server::new(), tempfile::tempdir().unwrap());
        let (bench, cx) = open(cx, folder.path(), false, Some(server.client()), archive());
        cx.dispatch_action(keys::CheckForUpdates);
        settle(cx);
        assert!(matches!(bench.state(cx), State::Found));
        button(cx, "updates-page");
        assert_eq!(cx.opened_url().as_deref(), Some(nexmap_update::DOWNLOADS));
    }
}

#[gpui_kit::test]
fn a_crash_is_offered_for_a_report_once(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let data = folder.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("crash-note.txt"), "In: rules.rs, line 7\n").unwrap();
    let (bench, cx) = open(cx, folder.path(), false, None, archive());
    assert!(!data.join("crash-note.txt").exists());
    button(cx, "notice-report");
    assert!(bounds(cx, "report").is_some());
    button(cx, "report-open");
    let url = cx.opened_url().unwrap();
    assert!(url.starts_with("https://github.com/NetBlueprints/nexmap/issues/new?"));
    assert!(url.contains("rules.rs%2C+line+7"), "{url}");
    drop(bench);
}

#[gpui_kit::test]
fn a_report_holds_what_is_shown_and_nothing_of_the_design(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (bench, cx) = open(cx, folder.path(), false, None, archive());
    let mut secret = Document::new("Vault room");
    secret.project.description = "Behind the painting".into();
    bench.store.read_with(cx, |store, _| {
        store
            .now(|library| library.create_project(secret.clone(), &NewProject::default()).map(drop))
            .unwrap();
    });
    cx.update(|window, cx| bench.shell.update(cx, |shell, cx| shell.create(secret, window, cx)));
    settle(cx);
    settle(cx);
    cx.dispatch_action(keys::ReportProblem);
    settle(cx);
    button(cx, "report-copy");
    let text = cx.read_from_clipboard().and_then(|item| item.text()).unwrap();
    assert!(text.contains(&format!("Version: {}", env!("CARGO_PKG_VERSION"))));
    assert!(!text.contains("Vault") && !text.contains("painting") && !text.contains("Robin"));
    let home = std::env::home_dir().map(|h| h.to_string_lossy().into_owned());
    assert!(!home.is_some_and(|home| home.len() > 1 && text.contains(&home)));

    // Whatever is changed in the window is what goes.
    let report = cx.update(|window, cx| {
        cx.new(|cx| Report::new(&nexmap_app::report::Facts::default(), None, window, cx))
    });
    let form = Form { happened: "Dark".into(), steps: String::new(), details: "Version: 9".into() };
    cx.update(|window, cx| report.update(cx, |report, cx| report.write(form.clone(), window, cx)));
    assert_eq!(report.read_with(cx, |report, cx| report.form(cx)), form);
}

#[gpui_kit::test]
fn a_version_that_did_not_open_is_spoken_of_and_not_pointed_out_again(cx: &mut TestAppContext) {
    let (server, folder) = (Server::new(), tempfile::tempdir().unwrap());
    let kept = folder.path().join("data/updates");
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join("nexmap-went-back"), "1.1.0").unwrap();
    let (bench, cx) = open(cx, folder.path(), false, Some(server.client()), archive());
    let notice = bench.updates.read_with(cx, |updates, _| updates.notice().cloned());
    assert_eq!(notice, Some(updates::Notice::WentBack("1.1.0".into())));
    button(cx, "notice-report");
    assert!(bounds(cx, "report").is_some());
    cx.update(|_, cx| settings::change(cx, |s| s.updates = Choice::Automatic));
    settle(cx);
    assert!(server.heard() > 0);
    assert_eq!(bench.chip(cx), None);
}

#[gpui_kit::test]
fn an_installer_that_did_not_finish_is_spoken_of_first(cx: &mut TestAppContext) {
    let (server, folder) = (Server::new(), tempfile::tempdir().unwrap());
    let kept = folder.path().join("data/updates");
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join("nexmap-updating-to"), "1.1.0\n1.0.0\n").unwrap();
    let setup = Install::Setup { exe: folder.path().join("nexmap.exe"), who: Who::Me };
    let (bench, cx) = open(cx, folder.path(), false, Some(server.client()), setup);
    cx.update(|window, cx| {
        updates::watch(window, cx);
        window.simulate_next_frame(cx);
        window.simulate_next_frame(cx);
    });
    wait(cx, Duration::from_secs(5));
    let notice = bench.updates.read_with(cx, |updates, _| updates.notice().cloned());
    // Whether to look for new versions has not been answered yet, and waits.
    assert_eq!(notice, Some(updates::Notice::NotInstalled("1.1.0".into())));
}

#[gpui_kit::test]
fn the_old_version_stays_until_a_window_has_been_drawn(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let kept = folder.path().join("data/updates");
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join("nexmap-updating-to"), "1.0.0\n0.9.0\n").unwrap();
    let image = folder.path().join("NexMap.AppImage");
    let old = folder.path().join(".NexMap.AppImage.before-update");
    std::fs::write(&old, "old").unwrap();
    let (_bench, cx) = open(cx, folder.path(), false, None, Install::AppImage(image));
    wait(cx, Duration::from_secs(60));
    assert!(old.exists() && !kept.join("nexmap-works").exists());
    cx.update(|window, cx| {
        updates::watch(window, cx);
        window.simulate_next_frame(cx);
    });
    wait(cx, Duration::from_secs(60));
    assert!(old.exists() && !kept.join("nexmap-works").exists(), "a frame has only begun");
    cx.update(|window, cx| window.simulate_next_frame(cx));
    assert!(old.exists() && kept.join("nexmap-works").exists());
    wait(cx, Duration::from_secs(5));
    assert!(!old.exists() && !kept.join("nexmap-updating-to").exists());
}

#[gpui_kit::test]
fn everything_can_be_reached_from_anywhere(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (_bench, cx) = open(cx, folder.path(), false, None, archive());
    cx.dispatch_action(keys::ReadGuide);
    assert_eq!(cx.opened_url().as_deref(), Some(nexmap_app::help::GUIDE), "the browser gets it");
    cx.dispatch_action(keys::ShowNews);
    settle(cx);
    assert!(bounds(cx, "help").is_some());
    button(cx, "news-check");
    assert!(bounds(cx, "updates").is_some() && bounds(cx, "help").is_none());
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(bounds(cx, "updates").is_none());
    cx.dispatch_action(keys::OpenSettings);
    settle(cx);
    click(cx, "section-New versions");
    button(cx, "see-news");
    assert!(bounds(cx, "help").is_some());
}
