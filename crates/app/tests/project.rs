//! What the app promises about people's work: it is saved, it survives a crash,
//! and nobody else's changes are overwritten.

#![allow(clippy::unwrap_used)]

use std::{fs, path::PathBuf, time::Duration};

use gpui_kit::{AppContext as _, Entity, TestAppContext, component::Root};
use nexmap_app::{
    project::{Project, SaveState},
    shell::Shell,
    store::Store,
};
use nexmap_library::{Mode, NewProject, OnConflict, Places};
use nexmap_model::{Document, Id};

struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn store(&self, cx: &mut TestAppContext) -> Entity<Store> {
        cx.executor().allow_parking();
        let places = Places { data: self.0.path().join("data"), library: self.0.path().join("designs") };
        cx.update(|cx| Store::init(places, cx)).unwrap()
    }

    fn files(&self) -> Vec<PathBuf> {
        let folder = fs::read_dir(self.0.path().join("designs")).unwrap();
        let files = folder.map(|entry| entry.unwrap().path());
        files.filter(|path| path.extension().is_some_and(|e| e == "nexmap")).collect()
    }
}

async fn create(store: &Entity<Store>, cx: &mut TestAppContext) -> Entity<Project> {
    let opened = store.update(cx, |store, cx| {
        store.write(cx, |l| l.create_project(Document::new("Branch"), &NewProject::default()))
    });
    let opened = opened.await.unwrap();
    cx.update(|cx| Project::new(opened, store.clone(), cx))
}

async fn open(store: &Entity<Store>, id: Id, cx: &mut TestAppContext) -> Entity<Project> {
    let opened =
        store.update(cx, |store, cx| store.write(cx, move |l| l.open_project(&id, None, Mode::Edit)));
    let opened = opened.await.unwrap();
    cx.update(|cx| Project::new(opened, store.clone(), cx))
}

fn rename(project: &Entity<Project>, name: &str, cx: &mut TestAppContext) {
    let session = project.read_with(cx, |project, _| project.session.clone());
    session.update(cx, |session, cx| session.edit("Rename", cx, |d| d.project.name = name.into()));
    cx.run_until_parked();
}

fn name(project: &Entity<Project>, cx: &mut TestAppContext) -> String {
    project.read_with(cx, |project, cx| project.session.read(cx).document().project.name.clone())
}

/// Waits for everything asked of the library so far.
async fn settle(store: &Entity<Store>, cx: &mut TestAppContext) {
    cx.run_until_parked();
    store.read_with(cx, |store, cx| store.read(cx, |l| l.setting("none"))).await.unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
async fn saving_writes_the_file_and_clears_the_unsaved_mark(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let project = create(&store, cx).await;
    rename(&project, "Harbour office", cx);
    project.read_with(cx, |project, _| assert_eq!(*project.state(), SaveState::Unsaved));

    project.update(cx, |project, cx| project.save(OnConflict::Stop, cx));
    settle(&store, cx).await;
    project.read_with(cx, |project, _| assert_eq!(*project.state(), SaveState::Saved));
    assert!(fs::read_to_string(&home.files()[0]).unwrap().contains("Harbour office"));
}

#[gpui_kit::test]
async fn unsaved_work_survives_a_crash_and_one_undo_returns_to_the_file(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let project = create(&store, cx).await;
    let id = project.read_with(cx, |project, _| project.id().clone());
    rename(&project, "Not saved", cx);
    cx.executor().advance_clock(Duration::from_secs(2));
    settle(&store, cx).await;
    // The app stops here without saving.
    drop(project);
    cx.update(|_| {});

    let project = open(&store, id, cx).await;
    assert_eq!(name(&project, cx), "Not saved");
    project.read_with(cx, |project, _| assert_eq!(*project.state(), SaveState::Unsaved));
    let session = project.read_with(cx, |project, _| project.session.clone());
    session.update(cx, |session, cx| session.undo(cx));
    assert_eq!(name(&project, cx), "Branch");
}

#[gpui_kit::test]
async fn a_file_changed_elsewhere_is_never_overwritten_unasked(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let project = create(&store, cx).await;
    let file = home.files().remove(0);
    let theirs = fs::read_to_string(&file).unwrap().replace("Branch", "Theirs");
    fs::write(&file, &theirs).unwrap();

    rename(&project, "Mine", cx);
    project.update(cx, |project, cx| project.save(OnConflict::Stop, cx));
    settle(&store, cx).await;
    project.read_with(cx, |project, _| assert!(matches!(project.state(), SaveState::Conflict(_))));
    assert_eq!(fs::read_to_string(&file).unwrap(), theirs);

    project.update(cx, |project, cx| project.save(OnConflict::Replace, cx));
    settle(&store, cx).await;
    project.read_with(cx, |project, _| assert_eq!(*project.state(), SaveState::Saved));
    assert!(fs::read_to_string(&file).unwrap().contains("Mine"));
}

#[gpui_kit::test]
async fn the_opening_is_shown_once_and_its_drawing_is_kept(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let start = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            gpui_kit::init(cx);
            nexmap_app::editor::init(cx);
        });
        let mut shell = None;
        let window = cx.add_window(|window, cx| {
            let view = cx.new(|cx| Shell::start(window, cx));
            shell = Some(view.clone());
            Root::new(view, window, cx)
        });
        (window, shell.unwrap())
    };

    let (window, shell) = start(cx);
    settle(&store, cx).await;
    assert!(!shell.read_with(cx, |shell, _| shell.is_open()));
    for _ in 0..5 {
        cx.simulate_keystrokes(window.into(), "enter");
    }
    settle(&store, cx).await;
    assert!(shell.read_with(cx, |shell, _| shell.project().is_some()));
    assert_eq!(home.files().len(), 1);
    drop(shell);
    window.update(cx, |_, window, _| window.remove_window()).unwrap();
    settle(&store, cx).await;

    let (_window, shell) = start(cx);
    settle(&store, cx).await;
    settle(&store, cx).await;
    let project = shell.read_with(cx, |shell, _| shell.project().cloned()).expect("the last project");
    assert_eq!(name(&project, cx), "Home network");
    assert_eq!(home.files().len(), 1);
}
