//! What a person sees when a file is from the web app, or may be, and when files and
//! settings are from another version. The library's own tests cover the rest.

#![allow(clippy::unwrap_used)]

use std::{
    fs,
    path::{Path, PathBuf},
};

use gpui_kit::{
    AppContext as _, Entity, TestAppContext, WindowHandle,
    component::{Root, WindowExt as _},
    test::TestWindowExt as _,
};
use nexmap_app::{
    settings::{self, FileProblem, Settings},
    shell::Shell,
    store::Store,
};
use nexmap_library::{Error, Library, Places, ProjectFilter};
use nexmap_model::Document;
use serde_json::{Value, json};

struct Home {
    dir: tempfile::TempDir,
    store: Option<Entity<Store>>,
    window: WindowHandle<Root>,
    shell: Entity<Shell>,
}

fn places(dir: &Path) -> Places {
    Places { data: dir.join("data"), library: dir.join("designs") }
}

impl Home {
    /// Starts the app as `main` does, after `before` has readied the computer.
    async fn start(cx: &mut TestAppContext, before: impl FnOnce(&Path)) -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("designs")).unwrap();
        before(dir.path());
        Self::start_in(dir, cx).await
    }

    async fn start_in(dir: tempfile::TempDir, cx: &mut TestAppContext) -> Self {
        cx.executor().allow_parking();
        let store = cx.update(|cx| {
            gpui_kit::init(cx);
            nexmap_app::editor::init(cx);
            nexmap_app::shell::init(cx);
            Store::init(places(dir.path()), cx).inspect_err(|error| Store::is_closed(error, cx)).ok()
        });
        if let Some(store) = &store {
            store.read_with(cx, |store, _| {
                store.now(|l| l.set_setting("profile", &json!({ "look": "dark" }))).unwrap();
            });
        }
        let mut shell = None;
        let window = cx.add_window(|window, cx| {
            let view = cx.new(|cx| Shell::start(window, cx));
            shell = Some(view.clone());
            Root::new(view, window, cx)
        });
        let this = Self { dir, store, window, shell: shell.unwrap() };
        this.settle(cx).await;
        this
    }

    async fn settle(&self, cx: &mut TestAppContext) {
        for _ in 0..3 {
            cx.run_until_parked();
            if let Some(store) = &self.store {
                store.read_with(cx, |store, cx| store.settled(cx)).await;
            }
            cx.run_until_parked();
        }
    }

    fn put(&self, name: &str, file: &Value) -> PathBuf {
        let path = self.dir.path().join(name);
        fs::write(&path, file.to_string()).unwrap();
        path
    }

    async fn open(&self, path: &Path, cx: &mut TestAppContext) {
        let paths = vec![path.to_owned()];
        self.window
            .update(cx, |_, w, cx| self.shell.update(cx, |s, cx| s.open_from_system(paths, w, cx)))
            .unwrap();
        self.settle(cx).await;
    }

    async fn click(&self, button: &'static str, cx: &mut TestAppContext) {
        cx.update_window(self.window.into(), |_, window, cx| window.click(button, cx)).unwrap();
        self.settle(cx).await;
    }

    /// The name of the design on screen, if one is.
    fn shown(&self, cx: &mut TestAppContext) -> Option<String> {
        let diagram = self.shell.read_with(cx, |s, _| s.diagram())?;
        let session = diagram.read_with(cx, |d, _| d.session().clone());
        Some(session.read_with(cx, |s, _| s.document().project.name.clone()))
    }

    /// How many notices are up, and whether a question is.
    fn said(&self, cx: &mut TestAppContext) -> (usize, bool) {
        self.window
            .update(cx, |_, window, cx| (window.notifications(cx).len(), window.has_active_dialog(cx)))
            .unwrap()
    }

    fn listed(&self, cx: &mut TestAppContext) -> usize {
        let store = self.store.as_ref().unwrap();
        store.read_with(cx, |store, _| {
            store.now(|l| Ok(l.projects(&ProjectFilter::default())?.len())).unwrap()
        })
    }
}

fn file(name: &str, mark: Option<&str>, version: &str) -> Value {
    let text = nexmap_model::to_json(&Document::new(name)).unwrap();
    let mut file: Value = serde_json::from_str(&text).unwrap();
    file["appVersion"] = version.into();
    match mark {
        Some(mark) => file["madeWith"] = mark.into(),
        None => drop(file.as_object_mut().unwrap().shift_remove("madeWith")),
    }
    file
}

fn web() -> Value {
    file("Theirs", Some("nexmap-web"), "0.7.0")
}

fn unclear() -> Value {
    file("Old", None, "0.6.2")
}

#[gpui_kit::test]
async fn a_web_project_is_refused_with_a_reason_and_no_question(cx: &mut TestAppContext) {
    let home = Home::start(cx, |_| {}).await;
    let path = home.put("web.nexmap", &web());
    let before = fs::read(&path).unwrap();
    home.open(&path, cx).await;
    assert_eq!((home.said(cx), home.shown(cx), home.listed(cx)), ((1, false), None, 0));
    // The same when it is dropped on the window, with nothing else said.
    home.window.update(cx, |_, w, cx| self::drop_on(&home.shell, &path, w, cx)).unwrap();
    home.settle(cx).await;
    assert_eq!((home.said(cx), home.listed(cx)), ((2, false), 0));
    assert_eq!(fs::read(&path).unwrap(), before);
}

fn drop_on(shell: &Entity<Shell>, path: &Path, window: &mut gpui_kit::Window, cx: &mut gpui_kit::App) {
    shell.update(cx, |shell, cx| shell.dropped(&[path.to_owned()], window, cx));
}

#[gpui_kit::test]
async fn a_file_that_may_be_from_the_web_app_opens_only_on_the_persons_word(cx: &mut TestAppContext) {
    let home = Home::start(cx, |_| {}).await;
    let path = home.put("old.nexmap", &unclear());
    home.open(&path, cx).await;
    assert_eq!((home.said(cx), home.shown(cx), home.listed(cx)), ((0, true), None, 0));
    home.click("origin-cancel", cx).await;
    assert_eq!((home.said(cx), home.shown(cx), home.listed(cx)), ((0, false), None, 0));

    home.open(&path, cx).await;
    home.click("origin-ours", cx).await;
    assert_eq!((home.shown(cx).as_deref(), home.listed(cx)), (Some("Old"), 1));
    // And is not asked about again.
    home.window.update(cx, |_, w, cx| home.shell.update(cx, |s, cx| s.go_home(w, cx))).unwrap();
    home.settle(cx).await;
    home.open(&path, cx).await;
    assert_eq!((home.said(cx), home.shown(cx).as_deref()), ((0, false), Some("Old")));
}

#[gpui_kit::test]
async fn of_several_files_each_that_is_unclear_is_asked_about(cx: &mut TestAppContext) {
    let home = Home::start(cx, |_| {}).await;
    let first = home.put("old.nexmap", &unclear());
    let last = home.put("mine.nexmap", &file("Mine", None, "0.2.0"));
    home.window
        .update(cx, |_, w, cx| home.shell.update(cx, |s, cx| s.open_from_system(vec![first, last], w, cx)))
        .unwrap();
    home.settle(cx).await;
    assert_eq!((home.shown(cx).as_deref(), home.listed(cx)), (Some("Mine"), 1));
    assert!(home.said(cx).1);
    home.click("origin-ours", cx).await;
    assert_eq!((home.shown(cx).as_deref(), home.listed(cx)), (Some("Mine"), 2));
}

#[gpui_kit::test]
async fn a_design_is_not_compared_with_a_web_project(cx: &mut TestAppContext) {
    let home = Home::start(cx, |_| {}).await;
    let mine = home.put("mine.nexmap", &file("Mine", None, "0.2.0"));
    home.open(&mine, cx).await;
    let compare = |path: PathBuf, cx: &mut TestAppContext| {
        home.window
            .update(cx, |_, w, cx| home.shell.update(cx, |s, cx| s.compare_file(path, None, w, cx)))
            .unwrap();
    };
    compare(home.put("web.nexmap", &web()), cx);
    home.settle(cx).await;
    assert_eq!(home.said(cx), (1, false));
    compare(home.put("old.nexmap", &unclear()), cx);
    home.settle(cx).await;
    assert_eq!(home.said(cx), (1, true));
    home.click("origin-ours", cx).await;
    assert_eq!((home.said(cx), home.listed(cx)), ((1, false), 1));
}

#[gpui_kit::test]
async fn a_protected_file_is_asked_about_once_it_is_unlocked(cx: &mut TestAppContext) {
    let home = Home::start(cx, |_| {}).await;
    let sample = include_bytes!("../../library/tests/data/web-protected.nexmap");
    let path = home.dir.path().join("sealed.nexmap");
    fs::write(&path, sample).unwrap();
    home.open(&path, cx).await;
    cx.simulate_input(home.window.into(), "Zo\u{eb} password");
    home.click("password-open", cx).await;
    assert_eq!((home.said(cx), home.shown(cx)), ((0, true), None));
    // The password is not asked for a second time.
    home.click("origin-ours", cx).await;
    // The notice is about a repair: the sample has no layers.
    assert_eq!((home.said(cx), home.shown(cx).as_deref()), ((1, false), Some("Café lab")));
}

#[gpui_kit::test]
async fn files_left_out_of_the_library_are_told_of_once(cx: &mut TestAppContext) {
    let home = Home::start(cx, |dir| {
        fs::write(dir.join("designs/web.nexmap"), web().to_string()).unwrap();
        fs::write(dir.join("designs/old.nexmap"), unclear().to_string()).unwrap();
    })
    .await;
    assert_eq!((home.said(cx), home.listed(cx)), ((1, false), 0));
    let store = home.store.as_ref().unwrap();
    store.read_with(cx, |store, _| {
        store
            .now(|l| {
                let report = l.rescan()?;
                assert_eq!(report.left_out.len(), 2);
                assert!(nexmap_app::origin::not_told(l, &report)?.is_empty());
                Ok(())
            })
            .unwrap();
    });
}

#[gpui_kit::test]
async fn saving_in_a_newer_format_says_where_the_original_is(cx: &mut TestAppContext) {
    let home = Home::start(cx, |_| {}).await;
    let mut old = file("Old", None, "0.1.0");
    old["schemaVersion"] = 5.into();
    let path = home.put("Old.nexmap", &old);
    home.open(&path, cx).await;
    assert_eq!(home.said(cx).0, 0);
    let save = |cx: &mut TestAppContext| {
        let project = home.shell.read_with(cx, |s, _| s.project().cloned()).unwrap();
        project.update(cx, |p, cx| p.save(nexmap_library::OnConflict::Stop, cx));
    };
    save(cx);
    home.settle(cx).await;
    assert_eq!(home.said(cx).0, 1);
    let kept = fs::read_to_string(home.dir.path().join("Old (format 5).nexmap-original")).unwrap();
    assert_eq!(kept, old.to_string());
    save(cx);
    home.settle(cx).await;
    assert_eq!(home.said(cx).0, 1);
}

#[gpui_kit::test]
async fn a_project_list_from_a_newer_version_does_not_look_like_a_first_start(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    drop(Library::open(places(dir.path())).unwrap());
    let catalogue = dir.path().join("data/catalogue.sqlite");
    let db = rusqlite::Connection::open(&catalogue).unwrap();
    db.execute_batch("PRAGMA user_version = 99; PRAGMA journal_mode = DELETE;").unwrap();
    drop(db);
    let before = fs::read(&catalogue).unwrap();
    assert!(matches!(Library::open(places(dir.path())), Err(Error::NewerCatalogue)));

    let home = Home::start_in(dir, cx).await;
    assert!(home.store.is_none());
    assert_eq!((home.shown(cx).as_deref(), home.said(cx)), (Some("Untitled"), (1, false)));
    assert_eq!(fs::read(&catalogue).unwrap(), before);
}

#[gpui_kit::test]
async fn settings_of_a_newer_version_are_said_to_be_and_stay_as_they_are(cx: &mut TestAppContext) {
    let later = json!({ "form": 99, "volume": 0.5, "spark": "ultraviolet" });
    let stored = later.clone();
    let home = Home::start(cx, |dir| {
        let (mut library, _) = Library::open(places(dir)).unwrap();
        library.set_setting("settings", &stored).unwrap();
    })
    .await;
    assert_eq!(home.said(cx), (1, false));
    cx.update(|cx| settings::change(cx, |s| s.volume = 0.1));
    home.settle(cx).await;
    let now = home.store.as_ref().unwrap().read_with(cx, |s, _| s.now(|l| l.setting("settings")).unwrap());
    assert_eq!(now, Some(later));
}

/// What the sample files hold. See `examples/corpus.rs` and docs/FORMAT.md.
fn sample_settings() -> Settings {
    use nexmap_app::{intro::Look, settings::*};
    Settings {
        services: true,
        room_sounds: true,
        look: Look::Light,
        spark: Spark::Teal,
        density: Density::Compact,
        text: TextSize::Large,
        grid: Grid::Strong,
        snap: true,
        name_size: NameSize::Large,
        show_addresses: false,
        show_link_names: false,
        show_ports: false,
        link_shape: LinkShape::Curved,
        link_arrow: LinkArrow::Both,
        minimap: false,
        wheel: Wheel::Zooms,
        zoom_speed: 2.,
        zoom_reversed: true,
        sound: false,
        volume: 0.5,
        motion: Motion::Subtle,
        // Kept out of the samples: each person is asked for themselves.
        updates: Updates::default(),
        // They say nothing of tours.
        tours: Settings::default().tours,
        looks: Default::default(),
        // Came after the first samples, which follow the system.
        cable_lengths: CableLengths::default(),
        kind_colours: true,
        cables_by_kind: false,
        cable_kinds: Default::default(),
        name: "Robin".into(),
        keys: [("canvas::Fit".to_owned(), "ctrl-9".to_owned())].into(),
    }
}

#[test]
fn the_settings_of_every_released_version_are_read_whole() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../library/tests/corpus");
    let (mut stored, mut files) = (0, 0);
    for version in fs::read_dir(corpus).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir()) {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("data")).unwrap();
        fs::copy(version.join("catalogue.sqlite"), dir.path().join("data/catalogue.sqlite")).unwrap();
        let (mut library, _) = Library::open(places(dir.path())).unwrap();
        let read = |library: &Library| {
            let (settings, profile) = settings::read(library).unwrap();
            Settings::read(settings.as_ref(), profile.as_ref())
        };
        assert_eq!(read(&library), sample_settings(), "{}", version.display());
        assert!(nexmap_app::place::read(&library).is_some(), "{}", version.display());
        // Written back in the present form, they are the same.
        let before = library.setting("settings").unwrap();
        let written = read(&library).write_over(before.as_ref()).unwrap();
        library.set_setting("settings", &written).unwrap();
        assert_eq!(read(&library), sample_settings());
        stored += 1;

        if let Ok(bytes) = fs::read(version.join("settings.json")) {
            let mine = Settings { name: "Robin".into(), ..Settings::default() };
            assert_eq!(mine.from_file(&bytes), Ok::<_, FileProblem>(sample_settings()));
            files += 1;
        }
    }
    assert!(stored >= 2 && files >= 1);
}
