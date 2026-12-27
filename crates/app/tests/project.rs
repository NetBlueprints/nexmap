//! What the app promises about people's work: it is saved, it survives a crash,
//! and nobody else's changes are overwritten.

#![allow(clippy::unwrap_used)]

use std::{fs, path::PathBuf, time::Duration};

use gpui_kit::{
    AppContext as _, Entity, TestAppContext, VisualTestContext,
    component::{Root, WindowExt as _},
    test::TestWindowExt as _,
};
use nexmap_app::{
    project::{Project, SaveState},
    shell::{Shell, Side, Then},
    store::Store,
};
use nexmap_library::{Mode, NewProject, OnConflict, Places, VersionReason};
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
    let title = VisualTestContext::from_window(window.into(), cx).window_title();
    assert_eq!(title.as_deref(), Some("NexMap"), "a task bar shows it from the first moment");
    assert!(!shell.read_with(cx, |shell, _| shell.is_open()));
    for _ in 0..6 {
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

async fn versions_of(
    store: &Entity<Store>,
    id: &Id,
    cx: &mut TestAppContext,
) -> Vec<(VersionReason, String)> {
    settle(store, cx).await;
    let id = id.clone();
    let list = store.read_with(cx, |store, cx| {
        store.read(cx, move |l| {
            let versions = l.versions(&id)?;
            versions.iter().map(|v| Ok((v.reason, l.load_version(&id, &v.id)?.project.name))).collect()
        })
    });
    list.await.unwrap()
}

#[gpui_kit::test]
async fn the_design_from_before_a_large_change_is_kept_as_a_version(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let project = create(&store, cx).await;
    let id = project.read_with(cx, |project, _| project.id().clone());
    let session = project.read_with(cx, |project, _| project.session.clone());
    let large = |reason, name: &'static str, cx: &mut TestAppContext| {
        session.update(cx, |session, cx| {
            session.edit_large(reason, "Large", cx, |d| {
                d.project.name = name.into();
                d.vlans.insert(nexmap_model::Vlan::new(10, "Staff"));
            })
        })
    };
    // A blank design is nothing to keep.
    large(VersionReason::BeforeTemplate, "One", cx);
    assert_eq!(versions_of(&store, &id, cx).await, []);
    large(VersionReason::BeforeImport, "Two", cx);
    large(VersionReason::BeforeFixes, "Three", cx);
    // One that changes nothing leaves nothing.
    session.update(cx, |session, cx| session.edit_large(VersionReason::BeforeNexText, "Large", cx, |_| {}));
    let kept = versions_of(&store, &id, cx).await;
    assert_eq!(
        kept,
        [(VersionReason::BeforeFixes, "Two".into()), (VersionReason::BeforeImport, "One".into())]
    );
}

#[gpui_kit::test]
async fn a_version_is_kept_while_working_even_without_a_save(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let project = create(&store, cx).await;
    let id = project.read_with(cx, |project, _| project.id().clone());
    rename(&project, "Early", cx);
    cx.executor().advance_clock(Duration::from_secs(2));
    assert_eq!(versions_of(&store, &id, cx).await, []);
    cx.executor().advance_clock(Duration::from_secs(11 * 60));
    rename(&project, "Later", cx);
    cx.executor().advance_clock(Duration::from_secs(2));
    assert_eq!(versions_of(&store, &id, cx).await, [(VersionReason::Auto, "Later".into())]);
}

#[gpui_kit::test]
async fn the_first_save_keeps_what_the_file_held_when_it_was_opened(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let id = store
        .update(cx, |store, cx| {
            store.write(cx, |l| {
                let mut design = Document::new("Yesterday");
                design.vlans.insert(nexmap_model::Vlan::new(10, "Staff"));
                Ok(l.create_project(design, &NewProject::default())?.project.id().clone())
            })
        })
        .await
        .unwrap();
    let project = open(&store, id.clone(), cx).await;
    for name in ["Morning", "Noon"] {
        rename(&project, name, cx);
        project.update(cx, |project, cx| project.save(OnConflict::Stop, cx));
        settle(&store, cx).await;
    }
    assert_eq!(versions_of(&store, &id, cx).await, [(VersionReason::Opened, "Yesterday".into())]);
}

#[gpui_kit::test]
async fn undoing_the_edit_that_gave_a_design_its_file_still_saves(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let opened = store.update(cx, |store, cx| {
        store.write(cx, |l| l.create_project(Document::new("Branch"), &NewProject::default()))
    });
    let opened = opened.await.unwrap();
    // The library may have given the design another id than it was drawn under.
    let session = cx.update(|cx| cx.new(|_| nexmap_app::editor::Session::new(Document::new("Branch"))));
    let project = cx.update(|cx| Project::attach(opened, session.clone(), store.clone(), cx));
    session.update(cx, |session, cx| {
        while session.undo(cx) {}
        session.edit("Rename", cx, |d| d.project.name = "After".into());
    });
    project.update(cx, |project, cx| project.save(OnConflict::Stop, cx));
    settle(&store, cx).await;
    project.read_with(cx, |project, _| assert!(!matches!(project.state(), SaveState::Failed(_))));
    assert!(fs::read_to_string(&home.files()[0]).unwrap().contains("After"));
}

/// A window on a design whose file could not be made: a file is where the library
/// folder should be.
async fn unfiled(
    home: &Home,
    store: &Entity<Store>,
    cx: &mut TestAppContext,
) -> (gpui_kit::WindowHandle<Root>, Entity<Shell>) {
    let (window, shell) = at_home(store, cx).await;
    let designs = home.0.path().join("designs");
    let _ = fs::remove_dir_all(&designs);
    fs::write(&designs, "in the way").unwrap();
    window.update(cx, |_, w, cx| shell.update(cx, |s, cx| s.create(Document::new("Branch"), w, cx))).unwrap();
    settle(store, cx).await;
    assert!(shell.read_with(cx, |shell, _| shell.is_open() && shell.project().is_none()));
    (window, shell)
}

#[gpui_kit::test]
async fn saving_a_design_without_a_file_asks_where_to_put_it(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let (window, shell) = unfiled(&home, &store, cx).await;
    let session = shell.read_with(cx, |s, _| s.diagram()).unwrap().read_with(cx, |d, _| d.session().clone());
    session.update(cx, |s, cx| s.edit("e", cx, |d| d.project.name = "EDITED".into()));
    cx.run_until_parked();
    cx.simulate_keystrokes(window.into(), "secondary-s");
    cx.run_until_parked();
    let place = home.0.path().join("Kept here");
    cx.simulate_new_path_selection(|_| Some(place.clone()));
    settle(&store, cx).await;
    settle(&store, cx).await;
    let project = shell.read_with(cx, |shell, _| shell.project().cloned()).expect("a project");
    let text = fs::read_to_string(place.with_extension("nexmap")).unwrap();
    assert!(text.contains("EDITED"));
    // From here on it is a project like any other.
    rename(&project, "Again", cx);
    cx.simulate_keystrokes(window.into(), "secondary-s");
    settle(&store, cx).await;
    project.read_with(cx, |project, _| assert_eq!(*project.state(), SaveState::Saved));
}

#[gpui_kit::test]
async fn a_design_without_a_file_is_never_left_without_asking(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let (window, shell) = unfiled(&home, &store, cx).await;
    let session = shell.read_with(cx, |s, _| s.diagram()).unwrap().read_with(cx, |d, _| d.session().clone());
    session.update(cx, |s, cx| s.edit("e", cx, |d| d.project.name = "EDITED".into()));
    cx.run_until_parked();
    cx.simulate_keystrokes(window.into(), "secondary-shift-h");
    settle(&store, cx).await;
    assert!(shell.read_with(cx, |shell, _| shell.is_open()), "it is still there");
    cx.update_window(window.into(), |_, window, cx| {
        assert!(window.has_active_dialog(cx));
        window.click("unfiled-lose", cx);
    })
    .unwrap();
    settle(&store, cx).await;
    assert!(shell.read_with(cx, |shell, _| shell.is_home()));
}

/// What Cmd+W and Close Window on a Mac do.
#[gpui_kit::test]
async fn closing_the_window_by_name_asks_as_its_button_does(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let (window, shell) = unfiled(&home, &store, cx).await;
    let session = shell.read_with(cx, |s, _| s.diagram()).unwrap().read_with(cx, |d, _| d.session().clone());
    session.update(cx, |s, cx| s.edit("e", cx, |d| d.project.name = "EDITED".into()));
    drop((shell, session));
    cx.run_until_parked();
    cx.dispatch_action(window.into(), nexmap_app::keys::CloseWindow);
    settle(&store, cx).await;
    cx.update_window(window.into(), |_, window, cx| {
        assert!(window.has_active_dialog(cx));
        window.click("unfiled-lose", cx);
    })
    .unwrap();
    settle(&store, cx).await;
    settle(&store, cx).await;
    assert!(window.update(cx, |_, _, _| ()).is_err(), "the window has closed");
}

#[gpui_kit::test]
async fn closing_waits_for_edits_made_while_the_file_was_being_made(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let (window, shell) = at_home(&store, cx).await;
    window
        .update(cx, |_, w, cx| {
            shell.update(cx, |s, cx| {
                s.create(Document::new("Branch"), w, cx);
                let session = s.diagram().unwrap().read(cx).session().clone();
                session.update(cx, |s, cx| s.edit("e", cx, |d| d.project.name = "EDITED".into()));
                s.close(w, cx);
            })
        })
        .unwrap();
    drop(shell);
    settle(&store, cx).await;
    settle(&store, cx).await;
    assert!(window.update(cx, |_, _, _| ()).is_err(), "the window has closed");
    assert_eq!(draft_names(&store, cx).await.len(), 1);
}

#[gpui_kit::test]
async fn the_history_names_restores_and_deletes_versions(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let project = create(&store, cx).await;
    let id = project.read_with(cx, |project, _| project.id().clone());
    rename(&project, "First", cx);
    project.update(cx, |project, cx| project.keep_version("Agreed".into(), cx)).await.unwrap();
    rename(&project, "Second", cx);

    let version = project.read_with(cx, |project, cx| project.versions(cx)).await.unwrap().remove(0);
    assert_eq!(version.name.as_deref(), Some("Agreed"));
    let earlier = project.read_with(cx, |project, cx| project.version(version.id.clone(), cx)).await.unwrap();
    assert!(project.update(cx, |project, cx| project.restore(earlier.clone(), cx)));
    assert_eq!(name(&project, cx), "First");
    project.read_with(cx, |p, _| p.session.clone()).update(cx, |session, cx| session.undo(cx));
    assert_eq!(name(&project, cx), "Second");

    // A copy is a project of its own, and never takes another project's file.
    let copy = home.0.path().join("copy.nexmap");
    let save = |path: PathBuf, cx: &mut TestAppContext| {
        project.update(cx, |project, cx| project.save_copy(earlier.clone(), path, true, cx))
    };
    save(copy.clone(), cx).await.unwrap();
    let copied = nexmap_library::read_file(&copy, None).unwrap();
    assert!(copied.project.name == "First" && copied.project.id != id);
    assert!(save(home.files().remove(0), cx).await.is_err());

    project.update(cx, |project, cx| project.delete_version(version.id, cx)).await.unwrap();
    assert!(versions_of(&store, &id, cx).await.iter().all(|(reason, _)| *reason != VersionReason::Named));
}

#[gpui_kit::test]
async fn a_copy_of_a_protected_version_is_protected_too(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let project = create(&store, cx).await;
    let password = zeroize::Zeroizing::new("an invented password".to_owned());
    project.update(cx, |project, cx| project.set_password(Some(password), cx)).await.unwrap();
    let copy = home.0.path().join("copy.nexmap");
    let design = Document::new("SECRET NAME");
    project.update(cx, |project, cx| project.save_copy(design, copy.clone(), false, cx)).await.unwrap();
    assert!(!fs::read_to_string(&copy).unwrap().contains("SECRET NAME"));
    assert!(matches!(nexmap_library::read_file(&copy, None), Err(nexmap_library::Error::PasswordNeeded)));
    let read = nexmap_library::read_file(&copy, Some("an invented password")).unwrap();
    assert_eq!(read.project.name, "SECRET NAME");
}

#[gpui_kit::test]
async fn a_design_is_compared_with_a_file_that_is_only_read(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let theirs = home.0.path().join("Colleague.nexmap");
    let text = nexmap_model::to_json(&nexmap_app::shell::starter(nexmap_app::intro::Place::Office)).unwrap();
    fs::write(&theirs, &text).unwrap();
    let (window, shell) = at_home(&store, cx).await;
    window
        .update(cx, |_, w, cx| {
            shell.update(cx, |s, cx| {
                s.create(Document::new("Mine"), w, cx);
                s.compare_file(theirs.clone(), None, w, cx);
            })
        })
        .unwrap();
    settle(&store, cx).await;
    let said = window.update(cx, |_, window, cx| window.notifications(cx).len()).unwrap();
    assert_eq!(said, 0);
    assert_eq!(fs::read_to_string(&theirs).unwrap(), text);
    let listed = store.read_with(cx, |s, cx| s.read(cx, |l| l.projects(&Default::default()))).await.unwrap();
    assert_eq!(listed.len(), 1, "it has not joined the library");
}

#[gpui_kit::test]
async fn versions_are_looked_at_and_restored_from_the_keyboard(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let (window, shell) = at_home(&store, cx).await;
    let design = nexmap_app::shell::starter(nexmap_app::intro::Place::Office);
    window.update(cx, |_, w, cx| shell.update(cx, |s, cx| s.create(design, w, cx))).unwrap();
    settle(&store, cx).await;
    let project = shell.read_with(cx, |s, _| s.project().cloned()).unwrap();
    for name in ["One", "Two", "Three"] {
        rename(&project, name, cx);
        project.update(cx, |project, cx| project.keep_version(name.into(), cx)).await.unwrap();
    }
    window.update(cx, |_, w, cx| shell.update(cx, |s, cx| s.show_history(w, cx))).unwrap();
    settle(&store, cx).await;
    assert!(shell.read_with(cx, |shell, _| shell.is_covered()));
    cx.simulate_keystrokes(window.into(), "down down");
    settle(&store, cx).await;
    settle(&store, cx).await;
    cx.update_window(window.into(), |_, window, cx| window.click("history-restore", cx)).unwrap();
    settle(&store, cx).await;
    assert_eq!(name(&project, cx), "One");
    assert!(!shell.read_with(cx, |shell, _| shell.is_covered()));
}

fn session_of(shell: &Entity<Shell>, cx: &mut TestAppContext) -> Entity<nexmap_app::editor::Session> {
    shell.read_with(cx, |s, _| s.diagram()).unwrap().read_with(cx, |d, _| d.session().clone())
}

fn retitle(shell: &Entity<Shell>, name: &str, cx: &mut TestAppContext) {
    session_of(shell, cx).update(cx, |s, cx| s.edit("Rename", cx, |d| d.project.name = name.into()));
    cx.run_until_parked();
}

/// "Leave and lose it", then the leaving does not happen after all.
#[gpui_kit::test]
async fn choosing_to_lose_work_once_does_not_lose_what_is_drawn_later(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let id = store
        .update(cx, |s, cx| {
            s.write(cx, |l| {
                let place = NewProject { password: Some("correct horse"), ..Default::default() };
                Ok(l.create_project(Document::new("Vault"), &place)?.project.id().clone())
            })
        })
        .await
        .unwrap();
    let (window, shell) = unfiled(&home, &store, cx).await;
    retitle(&shell, "FIRST", cx);
    window.update(cx, |_, w, cx| shell.update(cx, |s, cx| s.open_project(id, Then::Show, w, cx))).unwrap();
    cx.run_until_parked();
    cx.update_window(window.into(), |_, w, cx| w.click("unfiled-lose", cx)).unwrap();
    settle(&store, cx).await;
    // The project could not be opened, so the design is still on screen.
    assert!(shell.read_with(cx, |s, _| s.is_open()));
    retitle(&shell, "HOURS OF WORK", cx);
    window.update(cx, |_, w, cx| shell.update(cx, |s, cx| s.close(w, cx))).unwrap();
    settle(&store, cx).await;
    settle(&store, cx).await;
    assert!(window.update(cx, |_, _, _| ()).is_ok(), "closed without asking, and the work is gone");
}

#[gpui_kit::test]
async fn closing_while_a_save_fails_asks_before_losing_the_design(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let (window, shell) = unfiled(&home, &store, cx).await;
    retitle(&shell, "HOURS OF WORK", cx);
    let taken = home.0.path().join("taken.nexmap");
    fs::write(&taken, "something").unwrap();
    window
        .update(cx, |_, w, cx| {
            shell.update(cx, |s, cx| {
                s.save_at(taken, w, cx);
                s.close(w, cx)
            })
        })
        .unwrap();
    settle(&store, cx).await;
    settle(&store, cx).await;
    assert!(window.update(cx, |_, _, _| ()).is_ok(), "closed, though nothing was saved");
}

#[gpui_kit::test]
async fn going_home_while_a_save_fails_does_not_lose_the_design(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let (window, shell) = unfiled(&home, &store, cx).await;
    retitle(&shell, "HOURS OF WORK", cx);
    let taken = home.0.path().join("taken.nexmap");
    fs::write(&taken, "something").unwrap();
    window
        .update(cx, |_, w, cx| {
            shell.update(cx, |s, cx| {
                s.save_at(taken, w, cx);
                s.go_home(w, cx)
            })
        })
        .unwrap();
    settle(&store, cx).await;
    settle(&store, cx).await;
    assert!(shell.read_with(cx, |s, _| s.is_open()), "home, and the design is in no file");
}

/// A hundred named versions, and unsaved work beside a file that changed.
#[gpui_kit::test]
async fn a_project_with_a_full_history_still_opens(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let opened = store
        .update(cx, |s, cx| {
            s.write(cx, |l| {
                let o = l.create_project(Document::new("Branch"), &NewProject::default())?;
                let id = o.project.id().clone();
                let mut d = o.document.clone();
                for i in 0..nexmap_library::MAX_NAMED {
                    d.project.description = i.to_string();
                    l.add_version(&o.project, &d, nexmap_library::VersionReason::Named, Some("v"))?;
                }
                d.project.name = "Unsaved".into();
                l.save_draft(&o.project, &d)?;
                let path = o.project.path().to_owned();
                drop(o);
                let theirs = fs::read_to_string(&path).unwrap().replace("Branch", "Theirs");
                fs::write(&path, theirs).unwrap();
                Ok(nexmap_app::project::open(l, &id, None, false).map(drop).map_err(|e| e.to_string()))
            })
        })
        .await
        .unwrap();
    assert_eq!(opened, Ok(()));
}

#[gpui_kit::test]
async fn bringing_back_the_oldest_version_from_the_library_brings_it_back(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let (id, oldest) = store
        .update(cx, |s, cx| {
            s.write(cx, |l| {
                let o = l.create_project(Document::new("Branch"), &NewProject::default())?;
                let mut d = o.document.clone();
                for i in 0..nexmap_library::MAX_AUTOMATIC {
                    d.project.name = format!("v{i}");
                    l.add_version(&o.project, &d, nexmap_library::VersionReason::Auto, None)?;
                }
                let id = o.project.id().clone();
                let oldest = l.versions(&id)?.last().unwrap().id.clone();
                Ok((id, oldest))
            })
        })
        .await
        .unwrap();
    let (window, shell) = at_home(&store, cx).await;
    let i = id.clone();
    window
        .update(cx, |_, w, cx| {
            shell.update(cx, |s, cx| s.open_project(i, Then::Restore(oldest.clone()), w, cx))
        })
        .unwrap();
    settle(&store, cx).await;
    settle(&store, cx).await;
    let shown = shell
        .read_with(cx, |s, _| s.is_open())
        .then(|| session_of(&shell, cx).read_with(cx, |s, _| s.document().project.name.clone()));
    let left: Vec<String> = store
        .read_with(cx, |s, cx| {
            s.read(cx, move |l| {
                l.versions(&id)?.iter().map(|v| Ok(l.load_version(&id, &v.id)?.project.name)).collect()
            })
        })
        .await
        .unwrap();
    assert!(
        shown.as_deref() == Some("v0"),
        "shown {shown:?}; still in the history: {}",
        left.contains(&"v0".into())
    );
}

/// A restore that an enforced rule refuses, and the person makes anyway.
#[gpui_kit::test]
async fn a_large_change_made_anyway_keeps_the_design_before_it(cx: &mut TestAppContext) {
    use nexmap_engine::rules::BuiltIn;
    use nexmap_library::VersionReason;
    cx.update(gpui_kit::init);
    let mut design = Document::new("Now");
    let layer = design.layers.at(0).unwrap().id.clone();
    let mut d = nexmap_model::Device::new(nexmap_model::DeviceType::Switch, 0., 0., layer);
    d.name = "sw".into();
    let id = d.id.clone();
    design.devices.insert(d);
    let rule = BuiltIn::EveryDeviceNamed.id().to_owned();
    design.invariants.push(rule.clone());
    design.enforced_rules = Some(vec![rule]);
    let session = cx.new(|_| nexmap_app::editor::Session::new(design.clone()));
    session.update(cx, |s, cx| {
        let done = s.edit_large(VersionReason::BeforeRestore, "Restore version", cx, |doc| {
            doc.devices.update(id.as_str(), |d| d.name.clear());
        });
        assert!(!done && s.has_refused());
        assert!(s.allow_refused(cx));
        assert_eq!(s.take_earlier().len(), 1, "no version of the design from before it");
    });
}

#[gpui_kit::test]
async fn a_window_takes_over_the_settings_of_another_when_it_is_used_again(cx: &mut TestAppContext) {
    use nexmap_app::settings::{self, Spark};
    let home = Home::new();
    let store = home.store(cx);
    cx.update(gpui_kit::init);
    cx.update(|cx| settings::change(cx, |s| s.snap = true));
    settle(&store, cx).await;
    // Another window: the same library, and other settings.
    let theirs = store.read_with(cx, |store, cx| {
        store.read(cx, |library| {
            let mut stored = library.setting(settings::SETTINGS)?.unwrap();
            stored["spark"] = "teal".into();
            library.set_setting(settings::SETTINGS, &stored)?;
            library.set_setting(settings::PROFILE, &serde_json::json!({}))
        })
    });
    theirs.await.unwrap();
    cx.update(settings::revisited);
    settle(&store, cx).await;
    let now = cx.update(|cx| settings::get(cx));
    assert!(now.spark == Spark::Teal && now.snap);
}

#[gpui_kit::test]
async fn word_of_a_copied_file_goes_by_itself_and_never_covers_a_dialog(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    create(&store, cx).await;
    settle(&store, cx).await;
    let copy = home.0.path().join("Branch by mail.nexmap");
    fs::copy(&home.files()[0], &copy).unwrap();
    let (window, shell) = at_home(&store, cx).await;
    let said =
        |cx: &mut TestAppContext| window.update(cx, |_, window, cx| window.notifications(cx).len()).unwrap();
    for over in [false, true] {
        window
            .update(cx, |_, window, cx| {
                // Beside another file, which is the one to be opened. It is not there, and that stays said.
                let both = vec![copy.clone(), home.0.path().join("gone.nexmap")];
                shell.update(cx, |shell, cx| shell.open_from_system(both, window, cx));
            })
            .unwrap();
        settle(&store, cx).await;
        settle(&store, cx).await;
        let before = said(cx);
        if over {
            window
                .update(cx, |_, window, cx| {
                    shell.update(cx, |shell, cx| shell.open_settings(window, cx));
                })
                .unwrap();
            cx.executor().advance_clock(Duration::from_secs(1));
        } else {
            cx.executor().advance_clock(Duration::from_secs(14));
        }
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(said(cx), before - 1, "over: {over}");
    }
}

/// The list of projects takes no more drafts, as with a full disk, until it is asked to again.
fn full(home: &Home, full: bool) {
    let list = rusqlite::Connection::open(home.0.path().join("data/catalogue.sqlite")).unwrap();
    list.execute_batch(if full {
        "CREATE TRIGGER no_room BEFORE INSERT ON drafts BEGIN SELECT RAISE(FAIL, 'database or disk is full'); END;"
    } else {
        "DROP TRIGGER no_room;"
    })
    .unwrap();
}

#[gpui_kit::test]
async fn a_word_about_unsafe_work_goes_when_it_is_safe_and_stays_with_its_project(cx: &mut TestAppContext) {
    let home = Home::new();
    let store = home.store(cx);
    let (window, shell) = at_home(&store, cx).await;
    let said =
        |cx: &mut TestAppContext| window.update(cx, |_, window, cx| window.notifications(cx).len()).unwrap();
    let quiet = |cx: &mut TestAppContext| {
        // They fade before they are gone.
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
    };
    window.update(cx, |_, w, cx| shell.update(cx, |s, cx| s.create(Document::new("First"), w, cx))).unwrap();
    settle(&store, cx).await;
    let p = shell.read_with(cx, |s, _| s.project().cloned()).unwrap();

    full(&home, true);
    rename(&p, "HOURS OF WORK", cx);
    window.update(cx, |_, w, cx| shell.update(cx, |s, cx| s.close(w, cx))).unwrap();
    settle(&store, cx).await;
    settle(&store, cx).await;
    assert!(window.update(cx, |_, _, _| ()).is_ok(), "closed, and the work is gone");
    assert!(p.read_with(cx, |p, _| p.is_unkept()));
    assert!(said(cx) >= 1);
    // Nor does it leave for the library without asking.
    window.update(cx, |_, w, cx| shell.update(cx, |s, cx| s.go_home(w, cx))).unwrap();
    settle(&store, cx).await;
    assert!(shell.read_with(cx, |s, _| s.is_open()), "left, and the work is gone");

    // Room again. Nobody has to do anything for the work to be safe, and the word to go.
    full(&home, false);
    for _ in 0..3 {
        cx.executor().advance_clock(Duration::from_secs(11));
        settle(&store, cx).await;
    }
    quiet(cx);
    assert!(!p.read_with(cx, |p, _| p.is_unkept()));
    assert_eq!(said(cx), 0, "it says so still");
    assert_eq!(draft_names(&store, cx).await, ["First"], "its draft is there");

    // What was said of one project is not said over the next.
    full(&home, true);
    rename(&p, "MORE", cx);
    p.update(cx, |p, cx| p.keep(cx));
    settle(&store, cx).await;
    assert!(said(cx) >= 1);
    drop(p);
    window.update(cx, |_, w, cx| shell.update(cx, |s, cx| s.show(Document::new("Next"), w, cx))).unwrap();
    settle(&store, cx).await;
    quiet(cx);
    assert_eq!(said(cx), 0, "about a project that is not here");
}
