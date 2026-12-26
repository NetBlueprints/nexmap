use nexmap_model::{Device, DeviceType, Document};

use super::*;
use crate::{
    ActivityKind, Mode, NewProject, NewTask, OnConflict, Opened, ProjectDetails, ProjectFilter, VersionReason,
};

/// Somebody's computer: AppData, their own folder and Documents.
struct Computer(tempfile::TempDir);

const PASSWORD: &str = "correct horse";

impl Computer {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    /// What a version that knows only AppData uses.
    fn old_places(&self) -> Places {
        Places { data: self.0.path().join("AppData/nexmap"), library: self.0.path().join("Documents/NexMap") }
    }

    fn old(&self) -> Library {
        Library::open(self.old_places()).unwrap().0
    }

    fn home(&self, packaged: bool) -> Home {
        Home::choose(self.old_places(), Some(self.0.path()), packaged).unwrap()
    }

    fn open(&self, packaged: bool) -> (Library, Brought) {
        let (library, _, brought) = Library::open_home(self.home(packaged)).unwrap();
        (library, brought)
    }

    fn store(&self) -> Library {
        self.open(true).0
    }
}

fn design(name: &str) -> Document {
    let mut doc = Document::new(name);
    let layer = doc.layers.at(0).unwrap().id.clone();
    let mut device = Device::new(DeviceType::Router, 0., 0., layer);
    device.name = "edge-kestrel".into();
    doc.devices.insert(device);
    doc
}

fn make(library: &mut Library, name: &str, password: Option<&str>) -> Opened {
    library.create_project(design(name), &NewProject { password, ..Default::default() }).unwrap()
}

fn task(title: &str) -> NewTask {
    NewTask { title: title.into(), ..Default::default() }
}

fn titles(library: &Library, project: &Id) -> Vec<String> {
    library.tasks(project).unwrap().into_iter().map(|t| t.title).collect()
}

/// Leaves unsaved work behind, as a crash does.
fn draft(library: &mut Library, project: &Id, words: &str, password: Option<&str>) {
    let mut opened = library.open_project(project, password, Mode::Edit).unwrap();
    opened.document.project.description = words.into();
    library.save_draft(&opened.project, &opened.document).unwrap();
}

#[test]
fn each_kind_of_install_finds_the_right_place() {
    let computer = Computer::new();
    let old = computer.old_places();
    // Nobody who has only the installer is moved.
    let home = computer.home(false);
    assert_eq!((&home.places.data, &home.former), (&old.data, &None));
    // The Store's never uses AppData, which would go with it.
    let home = computer.home(true);
    assert_eq!(home.places.data, computer.0.path().join(".nexmap"));
    assert_eq!((home.former, home.places.library), (Some(old.data.clone()), old.library));
    drop(computer.store());
    let home = computer.home(false);
    assert_eq!(home.places.data, computer.0.path().join(".nexmap"));
    assert_eq!(home.downloads, old.data.join("updates"), "the installer clears these away");
    assert!(computer.0.path().join(".nexmap").join(ABOUT.0).is_file());

    assert!(Home::choose(computer.old_places(), None, true).is_err(), "better none than one that is lost");
    assert!(Home::choose(computer.old_places(), None, false).unwrap().former.is_none());
}

#[test]
fn everything_comes_along_to_the_store_and_stays_with_the_old_one() {
    let computer = Computer::new();
    let mut old = computer.old();
    let elsewhere = computer.0.path().join("Nets");
    old.set_library_folder(&elsewhere).unwrap();
    let Opened { project, document, .. } = make(&mut old, "Office", None);
    let id = project.id().clone();
    old.add_version(&project, &document, VersionReason::Named, Some("As built")).unwrap();
    drop(project);
    old.add_task(&id, &task("Order cables")).unwrap();
    let tag = old.create_tag("Urgent", "red").unwrap();
    old.set_project_tags(&id, &[tag]).unwrap();
    old.set_setting("settings", &json!({ "spark": "green" })).unwrap();
    draft(&mut old, &id, "not saved yet", None);
    drop(old);

    // Twice: the second start finds the same.
    for _ in 0..2 {
        let mut new = computer.store();
        assert_eq!(new.library_folder(), dunce::canonicalize(&elsewhere).unwrap());
        assert_eq!(titles(&new, &id), ["Order cables"]);
        assert_eq!(new.tags().unwrap()[0].name, "Urgent");
        assert_eq!(new.versions(&id).unwrap().len(), 1);
        assert_eq!(new.setting("settings").unwrap().unwrap()["spark"], "green");
        let found = new.open_project(&id, None, Mode::Edit).unwrap().draft.unwrap();
        assert_eq!(found.document.project.description, "not saved yet");
    }
    let old = computer.old();
    assert_eq!((titles(&old, &id).len(), old.drafts().unwrap().len()), (1, 1), "nothing was taken from it");
}

#[test]
fn work_in_the_log_after_a_crash_comes_along() {
    let computer = Computer::new();
    let mut old = computer.old();
    let id = make(&mut old, "Office", None).project.id().clone();
    old.add_task(&id, &task("Only in the log")).unwrap();
    let data = computer.old_places().data;
    let kept = tempfile::tempdir().unwrap();
    for side in ["", "-wal"] {
        let name = format!("{}{side}", schema::FILE);
        fs::copy(data.join(&name), kept.path().join(&name)).unwrap();
    }
    assert!(fs::metadata(kept.path().join("catalogue.sqlite-wal")).unwrap().len() > 0);
    drop(old);
    for side in ["", "-wal"] {
        let name = format!("{}{side}", schema::FILE);
        fs::copy(kept.path().join(&name), data.join(&name)).unwrap();
    }
    assert_eq!(titles(&computer.store(), &id), ["Only in the log"]);
}

#[test]
fn the_first_start_waits_until_the_other_one_is_closed() {
    let computer = Computer::new();
    let mut old = computer.old();
    let id = make(&mut old, "Office", None).project.id().clone();
    assert!(matches!(Library::open_home(computer.home(true)), Err(Error::OpenElsewhere)));
    // Whoever asks again, or opens the installed one meanwhile, sees no half-made list.
    assert!(computer.home(false).former.is_none());
    drop(old);
    assert!(computer.store().project(&id).is_ok());
}

#[test]
fn what_an_old_version_did_meanwhile_is_added_and_nothing_here_changes() {
    let computer = Computer::new();
    let mut old = computer.old();
    let id = make(&mut old, "Office", None).project.id().clone();
    old.add_task(&id, &task("From before")).unwrap();
    drop(old);
    let mut new = computer.store();
    new.add_task(&id, &task("In the new one")).unwrap();
    let details = ProjectDetails { client: Some("Harbour Works".into()), ..Default::default() };
    new.set_details(&id, &details).unwrap();
    new.set_setting("settings", &json!({ "spark": "blue" })).unwrap();
    new.create_tag("urgent", "red").unwrap();
    drop(new);

    let mut old = computer.old();
    old.add_task(&id, &task("In the old one")).unwrap();
    let notes = Some("Key at the desk".into());
    old.set_details(&id, &ProjectDetails { client: Some("Else".into()), notes, ..Default::default() })
        .unwrap();
    old.set_setting("settings", &json!({ "spark": "green" })).unwrap();
    old.set_setting("only-there", &json!(1)).unwrap();
    let tag = old.create_tag("Urgent", "green").unwrap();
    let second = make(&mut old, "Shed", None).project.id().clone();
    old.set_project_tags(&second, &[tag]).unwrap();
    old.add_task(&second, &task("Paint")).unwrap();
    let folder = old.create_folder("Clients", None).unwrap();
    old.set_project_folder(&second, Some(&folder)).unwrap();
    // It is open, so this has to wait, and holds nobody up.
    let (new, _) = computer.open(true);
    assert_eq!(titles(&new, &id).len(), 2);
    drop((old, new));

    let (new, brought) = computer.open(false);
    assert_eq!(brought, Brought::default());
    let mut all = titles(&new, &id);
    all.sort();
    assert_eq!(all, ["From before", "In the new one", "In the old one"]);
    let project = new.project(&id).unwrap();
    assert_eq!(project.client.as_deref(), Some("Harbour Works"));
    assert_eq!(project.notes.as_deref(), Some("Key at the desk"));
    assert_eq!(new.setting("settings").unwrap().unwrap()["spark"], "blue");
    assert_eq!(new.setting("only-there").unwrap(), Some(json!(1)));
    assert_eq!(new.tags().unwrap().len(), 1);
    assert_eq!(new.tags().unwrap()[0].projects, 1);
    assert_eq!(titles(&new, &second), ["Paint"]);
    assert_eq!(new.projects(&ProjectFilter::default()).unwrap().len(), 2);
    assert_eq!(new.folders().unwrap()[0].projects, 1);
    // Added again only if something is done there again.
    let task = new.tasks(&second).unwrap()[0].id.clone();
    let mut new = new;
    new.delete_task(&second, &task).unwrap();
    drop(new);
    assert!(titles(&computer.store(), &second).is_empty());
}

#[test]
fn the_logo_for_new_projects_comes_along_unless_there_is_one() {
    for (here, expected) in [
        (None, json!({ "usual": { "organisation": "Kestrel" }, "onExports": true })),
        (
            Some(json!({ "usual": null, "onExports": false })),
            json!({ "usual": { "organisation": "Kestrel" }, "onExports": false }),
        ),
        (
            Some(json!({ "usual": { "organisation": "Tern" } })),
            json!({ "usual": { "organisation": "Tern" } }),
        ),
    ] {
        let computer = Computer::new();
        drop(computer.old());
        drop(computer.store());
        if let Some(here) = &here {
            computer.store().set_setting("logo", here).unwrap();
        }
        let theirs = json!({ "usual": { "organisation": "Kestrel" }, "onExports": true });
        computer.old().set_setting("logo", &theirs).unwrap();
        assert_eq!(computer.store().setting("logo").unwrap(), Some(expected));
    }
}

#[test]
fn versions_and_history_are_in_order_afterwards() {
    let computer = Computer::new();
    let mut old = computer.old();
    let Opened { mut project, mut document, .. } = make(&mut old, "Office", None);
    let id = project.id().clone();
    let day = 24 * 60 * 60 * 1000;
    let mut keep = |library: &mut Library, project: &mut crate::OpenProject, name: &str, ago: i64| {
        document.project.description = name.into();
        library
            .add_version_at(project, &document, VersionReason::Named, Some(name), now() - ago * day)
            .unwrap();
    };
    keep(&mut old, &mut project, "one", 9);
    drop((old, project));
    let mut new = computer.store();
    let mut project = new.open_project(&id, None, Mode::Edit).unwrap().project;
    keep(&mut new, &mut project, "three", 3);
    drop((new, project));
    let mut old = computer.old();
    let mut project = old.open_project(&id, None, Mode::Edit).unwrap().project;
    keep(&mut old, &mut project, "two", 6);
    drop((old, project));
    let new = computer.store();
    let names: Vec<_> = new.versions(&id).unwrap().into_iter().map(|v| v.name.unwrap()).collect();
    assert_eq!(names, ["three", "two", "one"]);
    for version in new.versions(&id).unwrap() {
        let kept = new.load_version(&id, &version.id).unwrap();
        assert_eq!(Some(kept.project.description), version.name);
    }
    let history = new.activity(Some(&id), 100).unwrap();
    assert!(history.is_sorted_by(|a, b| a.at >= b.at));
    assert_eq!(history.iter().filter(|a| a.kind == ActivityKind::Created).count(), 1);
}

#[test]
fn unsaved_work_on_both_sides_is_kept() {
    let computer = Computer::new();
    let mut old = computer.old();
    let id = make(&mut old, "Office", None).project.id().clone();
    drop(old);
    let mut new = computer.store();
    draft(&mut new, &id, "here", None);
    drop(new);
    std::thread::sleep(std::time::Duration::from_millis(5));
    draft(&mut computer.old(), &id, "there, later", None);

    let (mut new, brought) = computer.open(true);
    assert_eq!(brought, Brought::default());
    let found = new.open_project(&id, None, Mode::Edit).unwrap().draft.unwrap();
    assert_eq!(found.document.project.description, "there, later");
    let [version] = &*new.versions(&id).unwrap() else { panic!("the older is a version") };
    assert_eq!(version.name.as_deref(), Some("Unsaved work"));
    let kept = new.load_version(&id, &version.id).unwrap();
    assert_eq!(kept.project.description, "here");
}

#[test]
fn protected_projects_come_along_and_stay_protected() {
    let computer = Computer::new();
    let mut old = computer.old();
    let opened = make(&mut old, "Vault", Some(PASSWORD));
    let id = opened.project.id().clone();
    old.add_task(&id, &task("KESTRELWORD")).unwrap();
    drop((opened, old));
    let mut new = computer.store();
    let opened = new.open_project(&id, Some(PASSWORD), Mode::Edit).unwrap();
    new.add_task(&id, &task("Here")).unwrap();
    drop((opened, new));
    // A new password in the old one, which the list here does not know yet.
    let mut old = computer.old();
    let mut opened = old.open_project(&id, Some(PASSWORD), Mode::Edit).unwrap();
    let _ = old.set_password(&mut opened.project, &opened.document, Some("battery staple")).unwrap();
    old.add_task(&id, &task("There")).unwrap();
    drop((opened, old));

    let (mut new, _) = computer.open(true);
    let mut opened = new.open_project(&id, Some("battery staple"), Mode::Edit).unwrap();
    assert_eq!(titles(&new, &id), ["There"]);
    // What was kept here under the password from before asks for that one, as ever.
    assert!(opened.history_locked);
    new.unlock_history(&mut opened.project, PASSWORD).unwrap();
    assert_eq!(titles(&new, &id).len(), 3);
    drop((opened, new));
    for file in fs::read_dir(computer.0.path().join(".nexmap")).unwrap().flatten() {
        let bytes = fs::read(file.path()).unwrap_or_default();
        assert!(!bytes.windows(11).any(|w| w == b"KESTRELWORD"), "{:?}", file.path());
    }
}

#[test]
fn a_locked_project_met_twice_is_one_project() {
    let computer = Computer::new();
    // Made on another computer: neither list knows its id until it is unlocked.
    let away = Computer::new();
    let path = make(&mut away.old(), "Vault", Some(PASSWORD)).project.path().to_owned();
    fs::create_dir_all(computer.old_places().library).unwrap();
    fs::copy(&path, computer.old_places().library.join("Vault.nexmap")).unwrap();
    let mut new = computer.store();
    let placeholder = new.projects(&ProjectFilter::default()).unwrap()[0].id.clone();
    new.set_pinned(&placeholder, true).unwrap();
    drop(new);
    let mut old = computer.old();
    let listed = old.projects(&ProjectFilter::default()).unwrap()[0].id.clone();
    let opened = old.open_project(&listed, Some(PASSWORD), Mode::Edit).unwrap();
    let id = opened.project.id().clone();
    old.add_task(&id, &task("There")).unwrap();
    drop((opened, old));
    let mut new = computer.store();
    let [project] = &*new.projects(&ProjectFilter::default()).unwrap() else { panic!("one project") };
    assert!(project.id == id && project.pinned);
    let _opened = new.open_project(&id, Some(PASSWORD), Mode::Edit).unwrap();
    assert_eq!(titles(&new, &id), ["There"]);
}

#[test]
fn two_sealed_drafts_are_told_of() {
    let computer = Computer::new();
    let mut old = computer.old();
    let id = make(&mut old, "Vault", Some(PASSWORD)).project.id().clone();
    drop(old);
    draft(&mut computer.store(), &id, "here", Some(PASSWORD));
    draft(&mut computer.old(), &id, "there", Some(PASSWORD));
    let (new, brought) = computer.open(true);
    assert_eq!(brought.two_drafts, ["Vault"]);
    assert_eq!(new.drafts().unwrap().len(), 1);
    drop(new);
    assert_eq!(computer.open(true).1, Brought::default(), "said once");
}

#[test]
fn a_project_open_in_the_old_version_is_not_opened_here() {
    let computer = Computer::new();
    let mut old = computer.old();
    let id = make(&mut old, "Office", None).project.id().clone();
    drop(old);
    drop(computer.store());
    let mut old = computer.old();
    let opened = old.open_project(&id, None, Mode::Edit).unwrap();
    let mut new = computer.store();
    assert!(matches!(new.open_project(&id, None, Mode::Edit), Err(Error::InUse)));
    drop(opened);
    let Opened { mut project, document, .. } = new.open_project(&id, None, Mode::Edit).unwrap();
    assert!(matches!(old.open_project(&id, None, Mode::Edit), Err(Error::InUse)));
    let _ = new.save(&mut project, &document, OnConflict::Stop).unwrap();
}

#[test]
fn a_damaged_old_list_does_not_keep_anybody_out() {
    let computer = Computer::new();
    let mut old = computer.old();
    let path = make(&mut old, "Office", None).project.path().to_owned();
    drop(old);
    fs::write(computer.old_places().data.join(schema::FILE), vec![7; 9000]).unwrap();
    // A file as early versions wrote it is still the person's own.
    let text = fs::read_to_string(&path).unwrap();
    let unmarked =
        text.replace(r#""madeWith":"nexmap-desktop","#, "").replace(r#""madeWith": "nexmap-desktop","#, "");
    assert_ne!(text, unmarked);
    fs::write(&path, unmarked).unwrap();
    for _ in 0..2 {
        let new = computer.store();
        assert_eq!(new.projects(&ProjectFilter::default()).unwrap().len(), 1);
        assert_eq!(new.set_aside_catalogues().unwrap().len(), 1, "it is still there to be mended");
    }
}

#[test]
fn a_first_password_tells_of_the_old_list_too() {
    let computer = Computer::new();
    let mut old = computer.old();
    let id = make(&mut old, "Office", None).project.id().clone();
    drop(old);
    let mut new = computer.store();
    let Opened { mut project, document, .. } = new.open_project(&id, None, Mode::Edit).unwrap();
    let saved = new.set_password(&mut project, &document, Some(PASSWORD)).unwrap();
    assert_eq!(saved.old_catalogues.len(), 1);
    new.delete_set_aside().unwrap();
    assert!(!computer.old_places().data.join(schema::FILE).exists());
    assert!(new.project(&id).is_ok());
}

/// `merge` names what there is. A new table or column in the catalogue has to be told to it, or
/// what is in it stays behind. Then raise the number here.
#[test]
fn what_is_merged_is_all_there_is() {
    assert_eq!(schema::MIGRATIONS.len(), 1);
    let new = Computer::new();
    let library = new.store();
    let tables: Vec<String> = library
        .conn
        .prepare(
            "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'search%' ORDER BY name",
        )
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let source = include_str!("../shared.rs");
    for table in tables.iter().filter(|name| !["chores", "copies", "drafts"].contains(&&***name)) {
        assert!(source.contains(&format!("FROM former.{table}")), "{table}");
    }
}

#[test]
fn a_damaged_list_here_is_filled_from_the_old_one_again() {
    let computer = Computer::new();
    let mut old = computer.old();
    let id = make(&mut old, "Office", None).project.id().clone();
    old.add_task(&id, &task("Order cables")).unwrap();
    drop(old);
    drop(computer.store());
    fs::write(computer.0.path().join(".nexmap").join(schema::FILE), vec![7; 9000]).unwrap();
    assert_eq!(titles(&computer.store(), &id), ["Order cables"]);
}
