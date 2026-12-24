//! What the app promises about people's work: it is saved, it survives a crash,
//! and nobody else's changes are overwritten.

#![allow(clippy::unwrap_used)]

use std::{fs, path::PathBuf, time::Duration};

use gpui_kit::{
    AppContext as _, Entity, TestAppContext,
    component::{Root, WindowExt as _},
};
use nexmap_app::{
    project::{Project, SaveState},
    shell::{Shell, Side, Then},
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
            nexmap_app::shell::init(cx);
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
    assert!(shell.read_with(cx, |shell, _| shell.is_home()));
    assert_eq!(home.files().len(), 1);
}

/// A window on the library, for someone who has seen the opening.
async fn at_home(
    store: &Entity<Store>,
    cx: &mut TestAppContext,
) -> (gpui_kit::WindowHandle<Root>, Entity<Shell>) {
    let seen = store.update(cx, |store, cx| {
        store.write(cx, |l| l.set_setting("profile", &serde_json::json!({"look": "dark"})))
    });
    seen.await.unwrap();
    cx.update(|cx| {
        gpui_kit::init(cx);
        nexmap_app::editor::init(cx);
        nexmap_app::shell::init(cx);
    });
    let mut shell = None;
    let window = cx.add_window(|window, cx| {
        let view = cx.new(|cx| Shell::start(window, cx));
        shell = Some(view.clone());
        Root::new(view, window, cx)
    });
    settle(store, cx).await;
    (window, shell.unwrap())
}

#[gpui_kit::test]
async fn restoring_a_version_can_be_undone_and_keeps_the_present_design(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let (id, version) = store
        .update(cx, |store, cx| {
            store.write(cx, |l| {
                let mut opened = l.create_project(Document::new("First"), &NewProject::default())?;
                let version = l.add_version(
                    &opened.project,
                    &opened.document,
                    nexmap_library::VersionReason::Named,
                    Some("Start"),
                )?;
                opened.document.project.name = "Second".into();
                let _ = l.save(&mut opened.project, &opened.document, OnConflict::Stop)?;
                Ok((opened.project.id().clone(), version.unwrap()))
            })
        })
        .await
        .unwrap();
    let (window, shell) = at_home(&store, cx).await;
    window
        .update(cx, |_, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.open_project(id.clone(), Then::Restore(version), window, cx);
            })
        })
        .unwrap();
    settle(&store, cx).await;
    let project = shell.read_with(cx, |shell, _| shell.project().cloned()).expect("an open project");
    assert_eq!(name(&project, cx), "First");
    let session = project.read_with(cx, |project, _| project.session.clone());
    session.update(cx, |session, cx| session.undo(cx));
    assert_eq!(name(&project, cx), "Second");
    let kept = store.read_with(cx, |store, cx| store.read(cx, move |l| l.versions(&id))).await.unwrap();
    assert_eq!(kept.len(), 2);
}

#[gpui_kit::test]
async fn a_protected_project_opens_only_with_its_password(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let id = store
        .update(cx, |store, cx| {
            store.write(cx, |l| {
                let place = NewProject { password: Some("correct horse battery"), ..Default::default() };
                Ok(l.create_project(Document::new("Secret"), &place)?.project.id().clone())
            })
        })
        .await
        .unwrap();
    let (window, shell) = at_home(&store, cx).await;
    window
        .update(cx, |_, window, cx| {
            shell.update(cx, |shell, cx| shell.open_project(id, Then::Show, window, cx))
        })
        .unwrap();
    settle(&store, cx).await;
    assert!(shell.read_with(cx, |shell, _| shell.project().is_none()));

    cx.simulate_input(window.into(), "wrong password");
    cx.simulate_keystrokes(window.into(), "enter");
    settle(&store, cx).await;
    assert!(shell.read_with(cx, |shell, _| shell.project().is_none()));

    cx.simulate_input(window.into(), "correct horse battery");
    cx.simulate_keystrokes(window.into(), "enter");
    settle(&store, cx).await;
    let project = shell.read_with(cx, |shell, _| shell.project().cloned()).expect("an open project");
    assert_eq!(name(&project, cx), "Secret");
}

#[gpui_kit::test]
async fn going_home_keeps_unsaved_work(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let (window, shell) = at_home(&store, cx).await;
    window
        .update(cx, |_, window, cx| {
            shell.update(cx, |shell, cx| shell.create(Document::new("Branch"), window, cx))
        })
        .unwrap();
    settle(&store, cx).await;
    let project = shell.read_with(cx, |shell, _| shell.project().cloned()).expect("an open project");
    rename(&project, "Changed", cx);
    drop(project);
    cx.simulate_keystrokes(window.into(), "secondary-shift-h");
    settle(&store, cx).await;
    assert!(shell.read_with(cx, |shell, _| shell.is_home()));
    let drafts = store.read_with(cx, |store, cx| store.read(cx, |l| l.drafts())).await.unwrap();
    assert_eq!(drafts.len(), 1);
}

#[test]
fn every_starter_passes_its_own_checks() {
    use nexmap_app::intro::Place;
    for place in [Place::Home, Place::Office, Place::Campus, Place::DataCentre, Place::Learning] {
        let document = nexmap_app::shell::starter(place);
        assert!(document.devices.len() > 3, "{place:?} is too small to be a starter");
        assert_eq!(nexmap_engine::validate(&document), [], "{place:?}");
    }
}

#[gpui_kit::test]
async fn a_double_clicked_file_opens_and_stays_where_it_is(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let elsewhere = home.0.path().join("Desktop drawing.nexmap");
    fs::write(&elsewhere, nexmap_model::to_json(&Document::new("From a friend")).unwrap()).unwrap();
    let (window, shell) = at_home(&store, cx).await;
    window
        .update(cx, |_, window, cx| {
            shell.update(cx, |shell, cx| shell.open_from_system(vec![elsewhere.clone()], window, cx))
        })
        .unwrap();
    settle(&store, cx).await;
    settle(&store, cx).await;
    let project = shell.read_with(cx, |shell, _| shell.project().cloned()).expect("an open project");
    assert_eq!(name(&project, cx), "From a friend");
    assert!(elsewhere.exists());
}

#[gpui_kit::test]
async fn the_diagram_and_the_racks_are_two_sides_of_one_project(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let (window, shell) = at_home(&store, cx).await;
    cx.update(nexmap_app::rack::init);
    window
        .update(cx, |_, window, cx| {
            shell.update(cx, |shell, cx| shell.create(Document::new("Branch"), window, cx))
        })
        .unwrap();
    settle(&store, cx).await;
    let project = shell.read_with(cx, |shell, _| shell.project().cloned()).expect("an open project");
    for side in [Side::Racks, Side::Diagram, Side::Racks] {
        window
            .update(cx, |_, window, cx| shell.update(cx, |shell, cx| shell.turn_to(side, window, cx)))
            .unwrap();
        cx.run_until_parked();
        assert_eq!(shell.read_with(cx, |shell, _| shell.showing()), Some(side));
    }
    // An edit made on one side is unsaved work of the project, and saves from here too.
    rename(&project, "Changed", cx);
    project.read_with(cx, |project, _| assert_eq!(*project.state(), SaveState::Unsaved));
    cx.simulate_keystrokes(window.into(), "secondary-s");
    settle(&store, cx).await;
    project.read_with(cx, |project, _| assert_eq!(*project.state(), SaveState::Saved));
}

#[gpui_kit::test]
async fn asking_twice_opens_a_project_once(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let id = create(&store, cx).await.read_with(cx, |project, _| project.id().clone());
    cx.run_until_parked();
    let (window, shell) = at_home(&store, cx).await;
    window
        .update(cx, |_, window, cx| {
            shell.update(cx, |shell, cx| {
                shell.open_project(id.clone(), Then::Show, window, cx);
                shell.open_project(id.clone(), Then::Show, window, cx);
            })
        })
        .unwrap();
    settle(&store, cx).await;
    settle(&store, cx).await;
    assert!(shell.read_with(cx, |shell, _| shell.project().is_some()));
    let warned = window.update(cx, |_, window, cx| window.notifications(cx).len()).unwrap();
    assert_eq!(warned, 0);
}

#[gpui_kit::test]
async fn shortcuts_work_after_what_was_clicked_has_gone(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let (window, shell) = at_home(&store, cx).await;
    window
        .update(cx, |_, window, cx| {
            shell.update(cx, |shell, cx| shell.create(Document::new("Branch"), window, cx))
        })
        .unwrap();
    settle(&store, cx).await;
    window
        .update(cx, |_, window, cx| shell.update(cx, |shell, cx| shell.turn_to(Side::Racks, window, cx)))
        .unwrap();
    cx.run_until_parked();
    // Something that is on screen for a moment, takes the keyboard, and is gone.
    window.update(cx, |_, window, cx| cx.focus_handle().focus(window, cx)).unwrap();
    cx.run_until_parked();
    cx.simulate_keystrokes(window.into(), "secondary-shift-h");
    settle(&store, cx).await;
    assert!(shell.read_with(cx, |shell, _| shell.is_home()));
}

async fn draft_names(store: &Entity<Store>, cx: &mut TestAppContext) -> Vec<String> {
    settle(store, cx).await;
    store
        .read_with(cx, |s, cx| {
            s.read(cx, |l| {
                Ok(l.projects(&Default::default())?
                    .into_iter()
                    .filter(|p| p.has_draft)
                    .map(|p| p.name)
                    .collect())
            })
        })
        .await
        .unwrap()
}

/// A project with a draft whose file has since changed on disk.
async fn stale_draft(home: &Home, store: &Entity<Store>, cx: &mut TestAppContext) -> Id {
    let project = create(store, cx).await;
    let id = project.read_with(cx, |p, _| p.id().clone());
    rename(&project, "HOURS OF WORK", cx);
    project.update(cx, |p, cx| p.keep(cx));
    settle(store, cx).await;
    drop(project);
    cx.update(|_| {});
    let file = home.files().remove(0);
    let t = fs::read_to_string(&file).unwrap().replace("Branch", "Theirs");
    fs::write(&file, t).unwrap();
    assert_eq!(draft_names(store, cx).await.len(), 1);
    id
}

#[gpui_kit::test]
async fn opening_a_project_never_destroys_work_it_did_not_put_back(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let id = stale_draft(&home, &store, cx).await;
    let wanted = id.clone();
    let (window, shell) = at_home(&store, cx).await;
    window.update(cx, |_, w, cx| shell.update(cx, |s, cx| s.open_project(id, Then::Show, w, cx))).unwrap();
    settle(&store, cx).await;
    assert!(shell.read_with(cx, |s, _| s.project().is_some()));
    window.update(cx, |_, w, cx| shell.update(cx, |s, cx| s.go_home(w, cx))).unwrap();
    let kept = store
        .read_with(cx, |s, cx| {
            s.read(cx, move |l| {
                let versions = l.versions(&wanted)?;
                versions
                    .iter()
                    .map(|v| Ok(l.load_version(&wanted, &v.id)?.project.name))
                    .collect::<Result<Vec<_>, _>>()
            })
        })
        .await
        .unwrap();
    assert!(kept.iter().any(|name| name == "HOURS OF WORK"), "only {kept:?} left");
}

#[gpui_kit::test]
async fn restoring_a_version_keeps_unsaved_work_in_the_history(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let project = create(&store, cx).await;
    let id = project.read_with(cx, |p, _| p.id().clone());
    let i = id.clone();
    drop(project);
    cx.update(|_| {});
    let version = store
        .update(cx, |s, cx| {
            s.write(cx, move |l| {
                let o = l.open_project(&i, None, Mode::Edit)?;
                let v =
                    l.add_version(&o.project, &o.document, nexmap_library::VersionReason::Named, Some("v"))?;
                let mut d = o.document.clone();
                d.project.name = "HOURS OF WORK".into();
                l.save_draft(&o.project, &d)?;
                Ok(v.unwrap())
            })
        })
        .await
        .unwrap();
    let (window, shell) = at_home(&store, cx).await;
    window
        .update(cx, |_, w, cx| {
            shell.update(cx, |s, cx| s.open_project(id.clone(), Then::Restore(version), w, cx))
        })
        .unwrap();
    settle(&store, cx).await;
    let p = shell.read_with(cx, |s, _| s.project().cloned()).unwrap();
    p.update(cx, |p, cx| p.save(OnConflict::Stop, cx));
    settle(&store, cx).await;
    drop(p);
    window.update(cx, |_, w, cx| shell.update(cx, |s, cx| s.go_home(w, cx))).unwrap();
    settle(&store, cx).await;
    let i = id.clone();
    let names = store
        .read_with(cx, |s, cx| {
            s.read(cx, move |l| {
                let mut n = vec![l.open_project(&i, None, Mode::View)?.document.project.name];
                for v in l.versions(&i)? {
                    n.push(l.load_version(&i, &v.id)?.project.name);
                }
                Ok(n)
            })
        })
        .await
        .unwrap();
    assert!(names.iter().any(|n| n == "HOURS OF WORK"), "only {names:?} left");
}

#[gpui_kit::test]
async fn edits_made_while_a_new_project_is_being_written_survive(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let (window, shell) = at_home(&store, cx).await;
    window.update(cx, |_, w, cx| shell.update(cx, |s, cx| s.create(Document::new("Branch"), w, cx))).unwrap();
    // The canvas is up and editable at once.
    let d = shell.read_with(cx, |s, _| s.diagram()).unwrap();
    let session = d.read_with(cx, |d, _| d.session().clone());
    session.update(cx, |s, cx| s.edit("e", cx, |d| d.project.name = "EDITED".into()));
    settle(&store, cx).await;
    settle(&store, cx).await;
    let p = shell.read_with(cx, |s, _| s.project().cloned()).unwrap();
    assert_eq!(name(&p, cx), "EDITED");
}

#[gpui_kit::test]
async fn edits_made_while_another_project_opens_survive(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let other = create(&store, cx).await.read_with(cx, |p, _| p.id().clone());
    cx.update(|_| {});
    let (window, shell) = at_home(&store, cx).await;
    window.update(cx, |_, w, cx| shell.update(cx, |s, cx| s.create(Document::new("First"), w, cx))).unwrap();
    settle(&store, cx).await;
    let p = shell.read_with(cx, |s, _| s.project().cloned()).unwrap();
    // open_path / leave_for both `keep`, then open in the background.
    window
        .update(cx, |_, w, cx| {
            shell.update(cx, |s, cx| {
                p.update(cx, |p, cx| p.keep(cx));
                s.open_project(other, Then::Show, w, cx)
            })
        })
        .unwrap();
    let session = p.read_with(cx, |p, _| p.session.clone());
    drop(p);
    session.update(cx, |s, cx| s.edit("e", cx, |d| d.project.name = "EDITED".into()));
    drop(session);
    settle(&store, cx).await;
    cx.executor().advance_clock(Duration::from_secs(20));
    assert_eq!(draft_names(&store, cx).await, ["First"]);
}

#[gpui_kit::test]
async fn closing_the_window_keeps_the_last_edit(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let (window, shell) = at_home(&store, cx).await;
    // As main.rs does.
    cx.update(|cx| {
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach()
    });
    window.update(cx, |_, w, cx| shell.update(cx, |s, cx| s.create(Document::new("First"), w, cx))).unwrap();
    settle(&store, cx).await;
    let p = shell.read_with(cx, |s, _| s.project().cloned()).unwrap();
    rename(&p, "EDITED", cx);
    drop(p);
    drop(shell);
    window.update(cx, |_, w, _| w.remove_window()).unwrap();
    cx.update(|_| {});
    cx.update(|cx| cx.shutdown());
    drop(store);
    let places = Places { data: home.0.path().join("data"), library: home.0.path().join("designs") };
    std::thread::sleep(Duration::from_millis(300));
    let (l, _) = nexmap_library::Library::open(places).unwrap();
    assert_eq!(l.projects(&Default::default()).unwrap().iter().filter(|p| p.has_draft).count(), 1);
}

#[gpui_kit::test]
async fn a_project_can_be_opened_again_after_a_conflict(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let (window, shell) = at_home(&store, cx).await;
    window.update(cx, |_, w, cx| shell.update(cx, |s, cx| s.create(Document::new("Branch"), w, cx))).unwrap();
    settle(&store, cx).await;
    let p = shell.read_with(cx, |s, _| s.project().cloned()).unwrap();
    let id = p.read_with(cx, |p, _| p.id().clone());
    let file = home.files().remove(0);
    let t = fs::read_to_string(&file).unwrap().replace("Branch", "Theirs");
    fs::write(&file, t).unwrap();
    rename(&p, "Mine", cx);
    p.update(cx, |p, cx| p.save(OnConflict::Stop, cx));
    settle(&store, cx).await;
    drop(p);
    window.update(cx, |_, w, cx| shell.update(cx, |s, cx| s.go_home(w, cx))).unwrap();
    settle(&store, cx).await;
    window.update(cx, |_, w, cx| shell.update(cx, |s, cx| s.open_project(id, Then::Show, w, cx))).unwrap();
    settle(&store, cx).await;
    assert!(shell.read_with(cx, |s, _| s.project().is_some()), "locked out by its own notification");
}

#[gpui_kit::test]
async fn a_rebuilt_catalogue_is_mentioned_and_every_design_is_there(cx: &mut TestAppContext) {
    let home = Home::new();
    let data = home.0.path().join("data");
    let places = Places { data: data.clone(), library: home.0.path().join("designs") };
    let (mut library, _) = nexmap_library::Library::open(places).unwrap();
    drop(library.create_project(Document::new("Branch"), &NewProject::default()).unwrap());
    drop(library);
    for entry in fs::read_dir(&data).unwrap().flatten() {
        if entry.file_name().to_string_lossy().starts_with("catalogue.sqlite") {
            fs::write(entry.path(), vec![0x5a; 8192]).unwrap();
        }
    }

    let store = home.store(cx);
    let (window, shell) = at_home(&store, cx).await;
    assert!(shell.read_with(cx, |shell, _| shell.is_home()));
    let said = window.update(cx, |_, window, cx| window.notifications(cx).len()).unwrap();
    assert_eq!(said, 1);
    let list = store.read_with(cx, |store, cx| store.read(cx, |l| l.projects(&Default::default())));
    assert_eq!(list.await.unwrap()[0].name, "Branch");
}
