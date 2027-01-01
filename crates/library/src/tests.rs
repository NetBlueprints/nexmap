//! The library as the interface uses it, on real files in temporary folders.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

use nexmap_model::{Device, DeviceType, Document, Id, Interface, Subnet};
use rusqlite::Connection;
use tempfile::TempDir;
use time::macros::date;

use crate::{files, *};

struct Place {
    dir: TempDir,
}

impl Place {
    fn new() -> Self {
        Self { dir: tempfile::tempdir().unwrap() }
    }

    fn places(&self) -> Places {
        Places { data: self.dir.path().join("data"), library: self.files() }
    }

    fn files(&self) -> PathBuf {
        self.dir.path().join("files")
    }

    fn open(&self) -> Library {
        self.open_with_state().0
    }

    fn open_with_state(&self) -> (Library, CatalogueState) {
        Library::open(self.places()).unwrap()
    }

    fn catalogue(&self) -> PathBuf {
        self.dir.path().join("data/catalogue.sqlite")
    }

    /// Whether any file the app keeps for itself holds these bytes.
    fn app_data_holds(&self, text: &str) -> bool {
        fs::read_dir(self.dir.path().join("data")).unwrap().flatten().any(|e| {
            e.path().is_file()
                && fs::read(e.path())
                    .unwrap()
                    .windows(text.len())
                    .any(|w| w.eq_ignore_ascii_case(text.as_bytes()))
        })
    }
}

fn design(name: &str) -> Document {
    let mut doc = Document::new(name);
    let layer = doc.layers.at(0).unwrap().id.clone();
    let mut device = Device::new(DeviceType::Router, 0., 0., layer);
    device.name = "edge-kestrel".into();
    device.management_ip = Some("192.0.2.17".into());
    device.serial = Some("FDO2147X0AB".into());
    device.interfaces.push(Interface { ip: Some("198.51.100.9/30".into()), ..Interface::new("ge-0/0/0") });
    doc.devices.insert(device);
    doc.subnets.insert(Subnet::new("203.0.113.0/24"));
    doc
}

fn create(library: &mut Library, name: &str) -> Opened {
    library.create_project(design(name), &NewProject::default()).unwrap()
}

fn names(list: &[Project]) -> Vec<&str> {
    list.iter().map(|p| &*p.name).collect()
}

fn read_design(path: &Path) -> Document {
    nexmap_model::load(&fs::read(path).unwrap()).unwrap().document
}

const PASSWORD: &str = "correct horse";

fn protected(library: &mut Library, name: &str) -> Opened {
    let place = NewProject { password: Some(PASSWORD), ..Default::default() };
    library.create_project(design(name), &place).unwrap()
}

#[test]
fn the_library_can_move_to_another_thread() {
    fn send<T: Send>() {}
    send::<Library>();
    send::<OpenProject>();
    send::<Error>();
}

#[test]
fn a_project_is_an_ordinary_file_that_reopens() {
    let place = Place::new();
    let mut library = place.open();
    let Opened { mut project, mut document, .. } = create(&mut library, "Head office");
    assert_eq!(project.path().file_name().unwrap(), "Head office.nexmap");
    document.project.name = "Head office v2".into();
    let saved = library.save(&mut project, &document, OnConflict::Stop).unwrap();
    assert!(saved.catalogue_error.is_none());
    assert_eq!(read_design(project.path()), document);
    let id = project.id().clone();
    drop(project);
    drop(library);

    let (mut library, state) = place.open_with_state();
    assert_eq!(state, CatalogueState::Ready);
    let listed = library.project(&id).unwrap();
    assert_eq!(listed.name, "Head office v2");
    assert_eq!(listed.counts, Some(Counts { devices: 1, links: 0, racks: 0 }));
    let opened = library.open_project(&id, None, Mode::Edit).unwrap();
    assert_eq!(opened.document, document);
    assert!(opened.draft.is_none());
}

#[test]
fn two_projects_of_one_name_get_a_file_each() {
    let place = Place::new();
    let mut library = place.open();
    let a = create(&mut library, "Lab");
    let b = create(&mut library, "Lab");
    assert_eq!(b.project.path().file_name().unwrap(), "Lab 2.nexmap");
    // The very same design again is a new project too.
    let c = library.create_project(a.document.clone(), &NewProject::default()).unwrap();
    assert_ne!(c.project.id(), a.project.id());
    assert_eq!(library.projects(&ProjectFilter::default()).unwrap().len(), 3);
}

// ---------- saving ----------

/// Runs one of the tests below in a process of its own, which it is free to break.
fn child(test: &str, dir: &Path) -> std::process::Output {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("tests::{test}"), "--ignored", "--nocapture"])
        .env("NEXMAP_TEST_DIR", dir)
        .output()
        .unwrap()
}

fn child_place() -> Option<Places> {
    let dir = PathBuf::from(std::env::var_os("NEXMAP_TEST_DIR")?);
    Some(Places { data: dir.join("data"), library: dir.join("files") })
}

#[test]
#[ignore = "run by a_crash_between_write_and_rename_loses_nothing"]
fn crash_child() {
    let Some(places) = child_place() else { return };
    let (mut library, _) = Library::open(places).unwrap();
    let id = library.projects(&ProjectFilter::default()).unwrap()[0].id.clone();
    let Opened { project, mut document, .. } = library.open_project(&id, None, Mode::Edit).unwrap();
    document.project.name = "Edited".into();
    library.save_draft(&project, &document).unwrap();
    let _staged = files::stage(project.path(), document.project.name.as_bytes()).unwrap();
    std::process::abort();
}

#[test]
fn a_crash_between_write_and_rename_loses_nothing() {
    let place = Place::new();
    let made = create(&mut place.open(), "Office");
    let (id, path) = (made.project.id().clone(), made.project.path().to_owned());
    let before = fs::read(&path).unwrap();
    drop(made);
    assert!(!child("crash_child", place.dir.path()).status.success());

    // The old file is whole, and the half-made save is still lying beside it.
    assert_eq!(fs::read(&path).unwrap(), before);
    let leftovers = || fs::read_dir(place.files()).unwrap().count() - 1;
    assert_eq!(leftovers(), 1);

    // The lock the crashed app held is free, and its work is offered back.
    let mut library = place.open();
    assert_eq!(library.drafts().unwrap()[0].project, id);
    let opened = library.open_project(&id, None, Mode::Edit).unwrap();
    assert_eq!(opened.document.project.name, "Office");
    let draft = opened.draft.unwrap();
    assert_eq!(draft.document.project.name, "Edited");
    assert!(!draft.file_changed);

    // It may be another window's save in progress, so only an old one is cleared away.
    library.rescan().unwrap();
    assert_eq!(leftovers(), 1);
    // By name, because a temporary folder can have two paths, as it does on macOS.
    let left =
        fs::read_dir(place.files()).unwrap().flatten().find(|e| Some(&*e.file_name()) != path.file_name());
    let temp = left.unwrap().path();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(7200);
    fs::File::options().write(true).open(temp).unwrap().set_modified(old).unwrap();
    assert!(library.rescan().unwrap().problems.is_empty());
    assert_eq!(leftovers(), 0);
}

#[cfg(unix)]
#[test]
#[ignore = "run by running_out_of_space_leaves_the_old_file"]
fn full_disk_child() {
    let Some(places) = child_place() else { return };
    let path = places.library.join("a.nexmap");
    let error = files::write(&path, &vec![b'x'; 4 << 20], files::Expect::Unchanged(&files::hash(b"old")))
        .unwrap_err();
    assert!(matches!(error, Error::DiskFull { .. }), "{error:?}");
}

#[test]
fn a_full_disk_is_called_that_for_the_list_too() {
    // Full, and what SQLite says when it cannot make the files beside the list.
    for code in [13, 10, 10 | (19 << 8)] {
        let error = Error::from(rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(code), None));
        assert!(error.to_string().contains("the disk is full"), "{error}");
    }
}

#[cfg(unix)]
#[test]
fn running_out_of_space_leaves_the_old_file() {
    let place = Place::new();
    fs::create_dir(place.files()).unwrap();
    let path = place.files().join("a.nexmap");
    fs::write(&path, "old").unwrap();
    // A limit on file size fails a write part way, as a full disk does.
    let output = Command::new("sh")
        .args([
            "-c",
            "trap '' XFSZ; ulimit -f 1024; exec \"$0\" --exact tests::full_disk_child --ignored --nocapture",
        ])
        .arg(std::env::current_exe().unwrap())
        .env("NEXMAP_TEST_DIR", place.dir.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
    assert_eq!(fs::read(&path).unwrap(), b"old");
    assert_eq!(fs::read_dir(place.files()).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn a_read_only_file_or_folder_is_left_alone() {
    use std::os::unix::fs::PermissionsExt;
    let place = Place::new();
    let mut library = place.open();
    let Opened { mut project, mut document, .. } = create(&mut library, "Office");
    let before = fs::read(project.path()).unwrap();
    document.project.name = "Changed".into();
    for (target, locked, open) in [(project.path().to_owned(), 0o444, 0o644), (place.files(), 0o555, 0o755)] {
        fs::set_permissions(&target, fs::Permissions::from_mode(locked)).unwrap();
        let error = library.save(&mut project, &document, OnConflict::Stop).unwrap_err();
        assert!(matches!(error, Error::ReadOnly { .. }), "{error:?}");
        fs::set_permissions(&target, fs::Permissions::from_mode(open)).unwrap();
        assert_eq!(fs::read(project.path()).unwrap(), before);
        assert_eq!(fs::read_dir(place.files()).unwrap().count(), 1);
    }
    let _ = library.save(&mut project, &document, OnConflict::Stop).unwrap();
}

#[test]
fn an_outside_change_is_never_overwritten_unasked() {
    let place = Place::new();
    let mut library = place.open();
    let Opened { mut project, mut document, .. } = create(&mut library, "Office");
    let mut theirs = document.clone();
    // A different length, as clocks on some systems tick too slowly to tell two writes apart.
    theirs.project.name = "Theirs now".into();
    fs::write(project.path(), nexmap_model::to_json(&theirs).unwrap()).unwrap();
    // Even once a scan has caught up with it, this session has not.
    assert_eq!(library.rescan().unwrap().changed, [project.id().clone()]);
    document.project.name = "Mine".into();
    let error = library.save(&mut project, &document, OnConflict::Stop).unwrap_err();
    assert!(matches!(error, Error::Conflict { .. }));
    assert_eq!(read_design(project.path()).project.name, "Theirs now");

    // Replacing it on purpose keeps what was there as a version.
    let _ = library.save(&mut project, &document, OnConflict::Replace).unwrap();
    assert_eq!(read_design(project.path()).project.name, "Mine");
    let kept = &library.versions(project.id()).unwrap()[0];
    assert_eq!(kept.reason, VersionReason::BeforeOverwrite);
    assert_eq!(library.load_version(project.id(), &kept.id).unwrap(), theirs);

    // Something that is not this project is not replaced at all.
    fs::write(project.path(), "my shopping list").unwrap();
    let error = library.save(&mut project, &document, OnConflict::Replace).unwrap_err();
    assert!(matches!(error, Error::Conflict { .. }));
    assert_eq!(fs::read(project.path()).unwrap(), b"my shopping list");
}

/// An update leaves windows of the old version open, and they know nothing of what the new one adds.
#[test]
fn a_window_of_an_older_version_never_overwrites_what_a_newer_one_saved() {
    let place = Place::new();
    let mut library = place.open();
    let Opened { mut project, mut document, .. } = create(&mut library, "Office");
    document.project.name = "Mine".into();
    let newer = |least: u32| {
        let mut file: serde_json::Value = serde_json::from_slice(&fs::read(project.path()).unwrap()).unwrap();
        file["schemaVersion"] = (nexmap_model::SCHEMA_VERSION + 1).into();
        file["minReader"] = least.into();
        file["project"]["name"] = "Theirs".into();
        file["project"]["laterOn"] = "only the new one knows".into();
        file.to_string().into_bytes()
    };
    // One that the old version cannot read stays, whatever is asked for.
    let (closed, open) = (newer(nexmap_model::SCHEMA_VERSION + 1), newer(1));
    fs::write(project.path(), &closed).unwrap();
    for asked in [OnConflict::Stop, OnConflict::Replace] {
        let refused = library.save(&mut project, &document, asked);
        assert!(matches!(refused, Err(Error::Conflict { .. })), "{refused:?}");
        assert_eq!(fs::read(project.path()).unwrap(), closed);
    }
    // One that it can read is replaced only if somebody says so, and is kept with all that is in it.
    fs::write(project.path(), &open).unwrap();
    assert!(matches!(library.save(&mut project, &document, OnConflict::Stop), Err(Error::Conflict { .. })));
    assert_eq!(fs::read(project.path()).unwrap(), open);
    let _ = library.save(&mut project, &document, OnConflict::Replace).unwrap();
    let kept = &library.versions(project.id()).unwrap()[0];
    assert_eq!(kept.reason, VersionReason::BeforeOverwrite);
    let theirs = library.load_version(project.id(), &kept.id).unwrap();
    assert!(nexmap_model::to_json(&theirs).unwrap().contains("only the new one knows"));
}

#[test]
fn a_deleted_file_is_not_quietly_made_again() {
    let place = Place::new();
    let mut library = place.open();
    let Opened { mut project, document, .. } = create(&mut library, "Office");
    fs::remove_file(project.path()).unwrap();
    let error = library.save(&mut project, &document, OnConflict::Stop).unwrap_err();
    assert!(matches!(error, Error::FileMissing { .. }));
    let _ = library.save(&mut project, &document, OnConflict::Replace).unwrap();
    assert!(project.path().exists());
}

#[test]
fn one_window_edits_and_others_may_look() {
    let place = Place::new();
    let mut first = place.open();
    let mut second = place.open();
    let opened = create(&mut first, "Office");
    let id = opened.project.id().clone();
    assert!(matches!(second.open_project(&id, None, Mode::Edit), Err(Error::InUse)));
    assert!(matches!(second.trash_project(&id), Err(Error::InUse)));
    let mut looking = second.open_project(&id, None, Mode::View).unwrap();
    let error = second.save(&mut looking.project, &looking.document, OnConflict::Stop).unwrap_err();
    assert!(matches!(error, Error::ViewOnly));
    drop(opened);
    second.open_project(&id, None, Mode::Edit).unwrap();
}

#[test]
fn saving_elsewhere_carries_on_there() {
    let place = Place::new();
    let mut library = place.open();
    let Opened { mut project, document, .. } = create(&mut library, "Office");
    let other = create(&mut library, "Other");
    let old = project.path().to_owned();
    let new = place.dir.path().join("elsewhere.nexmap");
    let _ = library.save_to(&mut project, &document, &new, false).unwrap();
    assert_eq!(library.project(project.id()).unwrap().path, project.path());
    let copies = library.rescan().unwrap().copies;
    assert_eq!((&copies[0].path, &*copies[0].original), (&old, project.path()));
    // Another project's file is never the target, whatever was confirmed.
    let error = library.save_to(&mut project, &document, other.project.path(), true).unwrap_err();
    assert!(matches!(error, Error::FileExists { .. }));
}

// ---------- drafts and versions ----------

#[test]
fn a_draft_is_offered_until_saved_or_thrown_away() {
    let place = Place::new();
    let mut library = place.open();
    let Opened { mut project, mut document, .. } = create(&mut library, "Office");
    let id = project.id().clone();
    document.project.description = "unsaved".into();
    library.save_draft(&project, &document).unwrap();
    // Open here, so not something to recover.
    assert!(library.drafts().unwrap().is_empty());
    drop(project);
    assert_eq!(library.drafts().unwrap().len(), 1);
    // A rename from the list must not cost the unsaved work.
    library.rename_project(&id, "New name", None).unwrap();
    let opened = library.open_project(&id, None, Mode::Edit).unwrap();
    project = opened.project;
    let draft = opened.draft.unwrap();
    assert_eq!(draft.document, document);
    assert!(!draft.file_changed);
    let _ = library.save(&mut project, &document, OnConflict::Stop).unwrap();
    drop(project);
    assert!(library.open_project(&id, None, Mode::Edit).unwrap().draft.is_none());
}

#[test]
fn versions_are_kept_once_named_and_come_back_whole() {
    let place = Place::new();
    let mut library = place.open();
    let Opened { project, mut document, .. } = create(&mut library, "Office");
    let first = library.add_version(&project, &document, VersionReason::Opened, None).unwrap().unwrap();
    let again = library.add_version(&project, &document, VersionReason::Auto, None).unwrap();
    assert_eq!(again, None);
    // Naming an unchanged design names the version already there.
    let named = library.add_version(&project, &document, VersionReason::Named, Some("As built")).unwrap();
    assert_eq!(named, Some(first.clone()));

    let original = document.clone();
    let now = now();
    for i in 0..70 {
        document.project.description = i.to_string();
        library.add_version_at(&project, &document, VersionReason::Auto, None, now - 100_000 + i).unwrap();
    }
    let versions = library.versions(project.id()).unwrap();
    assert_eq!(versions.len(), MAX_AUTOMATIC + 1);
    let kept = versions.iter().find(|v| v.id == first).unwrap();
    assert_eq!((kept.name.as_deref(), kept.locked), (Some("As built"), false));
    assert_eq!(kept.counts.unwrap().devices, 1);
    assert_eq!(library.load_version(project.id(), &first).unwrap(), original);
    library.delete_version(project.id(), &first).unwrap();
    assert!(matches!(library.load_version(project.id(), &first), Err(Error::NotFound(_))));
}

// ---------- files moved, copied and lost ----------

#[test]
fn a_file_renamed_outside_the_app_keeps_its_project() {
    let place = Place::new();
    let mut library = place.open();
    let project = create(&mut library, "Office").project.id().clone();
    library.set_pinned(&project, true).unwrap();
    let new = place.files().join("deeper");
    fs::create_dir(&new).unwrap();
    fs::rename(place.files().join("Office.nexmap"), new.join("Renamed.nexmap")).unwrap();
    // Opening finds it without being told to look.
    let opened = library.open_project(&project, None, Mode::Edit).unwrap();
    assert_eq!(opened.project.path().file_name().unwrap(), "Renamed.nexmap");
    assert!(library.project(&project).unwrap().pinned);
    assert_eq!(library.projects(&ProjectFilter::default()).unwrap().len(), 1);
}

#[test]
fn two_files_with_one_id_are_reported_and_can_be_parted() {
    let place = Place::new();
    let mut library = place.open();
    let id = create(&mut library, "Office").project.id().clone();
    let (original, copy) = (place.files().join("Office.nexmap"), place.files().join("Office copy.nexmap"));
    fs::copy(&original, &copy).unwrap();
    for _ in 0..2 {
        let report = library.rescan().unwrap();
        assert_eq!(report.copies.len(), 1);
        assert_eq!(report.copies[0].path.file_name().unwrap(), "Office copy.nexmap");
        assert!(report.moved.is_empty());
    }
    assert_eq!(library.projects(&ProjectFilter::default()).unwrap().len(), 1);
    assert!(matches!(library.add_file(&copy), Err(Error::Copy { .. })));

    let (parted, _) = library.adopt_copy(&copy, None).unwrap();
    assert_ne!(parted, id);
    assert_eq!(read_design(&copy).project.id, parted);
    assert_eq!(library.project(&parted).unwrap().name, "Office copy");
    assert!(library.copies().unwrap().is_empty());
    // One with the same file name, from another folder.
    let mail = place.files().join("mail");
    fs::create_dir(&mail).unwrap();
    let same = mail.join("Office.nexmap");
    fs::copy(&original, &same).unwrap();
    assert!(matches!(library.add_file(&same), Err(Error::Copy { .. })));
    let (third, _) = library.adopt_copy(&same, None).unwrap();
    assert_eq!(library.project(&third).unwrap().name, "Office 2");
    assert!(library.rescan().unwrap().copies.is_empty());
    assert!(library.adopt_copy(&original, None).is_err());

    // When the original goes, the copy that is left becomes the project.
    let second = place.files().join("zz.nexmap");
    fs::copy(&original, &second).unwrap();
    library.rescan().unwrap();
    fs::remove_file(&original).unwrap();
    assert_eq!(library.rescan().unwrap().moved, std::slice::from_ref(&id));
    assert_eq!(library.project(&id).unwrap().path.file_name().unwrap(), "zz.nexmap");
}

#[test]
fn a_lost_file_is_marked_and_recognised_when_it_returns() {
    let place = Place::new();
    let mut library = place.open();
    let id = create(&mut library, "Office").project.id().clone();
    let (path, away) = (place.files().join("Office.nexmap"), place.dir.path().join("away"));
    fs::rename(&path, &away).unwrap();
    assert_eq!(library.rescan().unwrap().missing, std::slice::from_ref(&id));
    assert!(library.project(&id).unwrap().missing);
    assert!(matches!(library.open_project(&id, None, Mode::Edit), Err(Error::FileMissing { .. })));
    fs::rename(&away, &path).unwrap();
    library.rescan().unwrap();
    assert!(!library.project(&id).unwrap().missing);
}

#[test]
fn a_bad_file_is_reported_and_touched_by_nothing() {
    let place = Place::new();
    let mut library = place.open();
    let id = create(&mut library, "Office").project.id().clone();
    let path = place.files().join("Office.nexmap");
    fs::write(&path, "{ not a design").unwrap();
    let report = library.rescan().unwrap();
    assert_eq!(report.problems.len(), 1);
    // The project is not missing: its file is there, only unreadable.
    assert!(report.missing.is_empty());
    assert!(library.open_project(&id, None, Mode::Edit).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"{ not a design");
}

#[test]
fn a_file_without_a_project_id_is_the_same_project_each_time() {
    let place = Place::new();
    fs::create_dir(place.files()).unwrap();
    let mut value = serde_json::to_value(design("Old")).unwrap();
    value["project"].as_object_mut().unwrap().remove("id");
    fs::write(place.files().join("old.nexmap"), value.to_string()).unwrap();
    let mut library = place.open();
    let id = library.projects(&ProjectFilter::default()).unwrap()[0].id.clone();
    let opened = library.open_project(&id, None, Mode::Edit).unwrap();
    assert_eq!(*opened.project.id(), id);
    assert!(opened.repairs.is_some());
}

#[test]
fn a_file_can_be_moved_from_the_library() {
    let place = Place::new();
    let mut library = place.open();
    let id = create(&mut library, "Office").project.id().clone();
    create(&mut library, "Other");
    let taken = place.files().join("Other.nexmap");
    assert!(matches!(library.move_project_file(&id, &taken), Err(Error::FileExists { .. })));
    library.move_project_file(&id, &place.dir.path().join("outside.nexmap")).unwrap();
    assert!(!place.files().join("Office.nexmap").exists());
    // Known by its path, so a scan of the library folder does not lose it.
    let report = library.rescan().unwrap();
    assert!(report.missing.is_empty() && report.added.is_empty());
    let copy = library.duplicate_project(&id, "Second", None).unwrap();
    assert_eq!(library.project(&copy).unwrap().name, "Second");
}

// ---------- the catalogue ----------

#[test]
fn a_damaged_catalogue_is_kept_and_rebuilt_from_the_files() {
    let place = Place::new();
    let mut library = place.open();
    let a = create(&mut library, "One").project.id().clone();
    create(&mut library, "Two");
    protected(&mut library, "Three");
    let chosen = place.dir.path().join("chosen");
    library.set_library_folder(&chosen).unwrap();
    for file in fs::read_dir(place.files()).unwrap().flatten() {
        fs::rename(file.path(), chosen.join(file.file_name())).unwrap();
    }
    drop(library);

    for damage in ["whole", "middle"] {
        let mut bytes = fs::read(place.catalogue()).unwrap();
        let range = if damage == "whole" { 0..bytes.len() } else { 4096..bytes.len() };
        bytes[range].fill(0x5a);
        fs::write(place.catalogue(), &bytes).unwrap();
        let (library, state) = place.open_with_state();
        let CatalogueState::Rebuilt { set_aside } = state else { panic!("{damage}: {state:?}") };
        assert_eq!(fs::read(set_aside).unwrap(), bytes);
        let mut list =
            library.projects(&ProjectFilter { sort: ProjectSort::Name, ..Default::default() }).unwrap();
        assert_eq!(names(&list), ["One", "Three", "Two"]);
        assert_eq!(list.remove(0).id, a);
        assert!(list.remove(0).locked);
        drop(library);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    // The protected one's own id is learnt when it is unlocked.
    let mut library = place.open();
    let list = library.projects(&ProjectFilter::default()).unwrap();
    let locked = list.iter().find(|p| p.locked).unwrap();
    let opened = library.open_project(&locked.id, Some(PASSWORD), Mode::Edit).unwrap();
    assert_eq!(opened.project.id(), &opened.document.project.id);
    assert_ne!(opened.project.id(), &locked.id);
    assert_eq!(library.projects(&ProjectFilter::default()).unwrap().len(), 3);
}

// Windows refuses to replace a file that is open, so this cannot happen there.
#[cfg(unix)]
#[test]
fn a_catalogue_in_use_is_not_set_aside_under_another_window() {
    let place = Place::new();
    let first = place.open();
    schema::checkpoint(&first.conn).unwrap();
    let bytes = vec![0x5a; 8192];
    let other = place.dir.path().join("data/other");
    fs::write(&other, &bytes).unwrap();
    fs::rename(&other, place.catalogue()).unwrap();
    assert!(matches!(Library::open(place.places()), Err(Error::CatalogueDamaged)));
    assert_eq!(fs::read(place.catalogue()).unwrap(), bytes);
    drop(first);
}

#[test]
fn a_newer_catalogue_is_refused_and_kept() {
    let place = Place::new();
    drop(place.open());
    let db = Connection::open(place.catalogue()).unwrap();
    db.execute_batch("PRAGMA user_version = 99; PRAGMA journal_mode = DELETE;").unwrap();
    drop(db);
    let before = fs::read(place.catalogue()).unwrap();
    assert!(matches!(Library::open(place.places()), Err(Error::NewerCatalogue)));
    assert_eq!(fs::read(place.catalogue()).unwrap(), before);
}

#[test]
fn folders_tags_and_details_organise_projects() {
    let place = Place::new();
    let mut library = place.open();
    let a = create(&mut library, "Alpha").project.id().clone();
    let b = create(&mut library, "Beta").project.id().clone();
    let north = library.create_folder("North", None).unwrap();
    let depot = library.create_folder("Depot", Some(&north)).unwrap();
    assert!(matches!(library.move_folder(&north, Some(&depot)), Err(Error::FolderLoop)));
    assert!(matches!(library.move_folder(&north, Some(&north)), Err(Error::FolderLoop)));
    library.set_project_folder(&a, Some(&depot)).unwrap();
    library.delete_folder(&depot).unwrap();
    assert_eq!(library.project(&a).unwrap().folder, Some(north.clone()));

    let tag = library.create_tag("Urgent", "#e11d48").unwrap();
    assert_eq!(library.create_tag("urgent", "#000000").unwrap(), tag);
    library.set_project_tags(&b, std::slice::from_ref(&tag)).unwrap();
    let details = ProjectDetails {
        status: Status::Building,
        client: Some("Example Foods".into()),
        notes: Some("Ring the site\nbefore visiting".into()),
        due: Some(date!(2027 - 01 - 31)),
    };
    library.set_details(&b, &details).unwrap();
    library.set_cover(&b, Some(vec![1, 2, 3])).unwrap();
    library.set_pinned(&b, true).unwrap();

    let all = library.projects(&ProjectFilter { sort: ProjectSort::Name, ..Default::default() }).unwrap();
    assert_eq!(names(&all), ["Beta", "Alpha"]);
    let p = &all[0];
    assert_eq!(
        (p.status, p.client.clone(), p.notes.clone(), p.due),
        (details.status, details.client, details.notes, details.due)
    );
    assert_eq!(library.cover(&b).unwrap().unwrap(), [1, 2, 3]);
    let only = |f: ProjectFilter| names(&library.projects(&f).unwrap()).join(",");
    assert_eq!(only(ProjectFilter { tag: Some(tag), ..Default::default() }), "Beta");
    assert_eq!(only(ProjectFilter { folder: Some(Some(north)), ..Default::default() }), "Alpha");
    assert_eq!(only(ProjectFilter { folder: Some(None), ..Default::default() }), "Beta");
    assert_eq!(only(ProjectFilter { status: Some(Status::Idea), ..Default::default() }), "Alpha");
    assert_eq!(library.tags().unwrap()[0].projects, 1);
    let kinds: Vec<_> = library.activity(Some(&b), 10).unwrap().iter().map(|a| a.kind).collect();
    assert_eq!(kinds, [ActivityKind::Status, ActivityKind::Created]);

    library.set_setting("theme", &serde_json::json!({ "dark": true })).unwrap();
    assert_eq!(library.setting("theme").unwrap().unwrap()["dark"], true);
    assert_eq!(library.setting("none").unwrap(), None);
}

#[test]
fn tasks_keep_their_order_state_and_link() {
    let place = Place::new();
    let mut library = place.open();
    let opened = create(&mut library, "Office");
    let project = opened.project.id().clone();
    let device = opened.document.devices.at(0).unwrap().id.clone();
    let mut add = |title: &str, due| {
        let new = NewTask { title: title.into(), due, object: Some(device.clone()), ..Default::default() };
        library.add_task(&project, &new).unwrap()
    };
    let (a, b, c) =
        (add("a", None), add("b", Some(date!(2027 - 02 - 01))), add("c", Some(date!(2027 - 01 - 01))));
    library.order_tasks(&project, &[c.clone(), a.clone()]).unwrap();
    let tasks = library.tasks(&project).unwrap();
    assert_eq!(tasks.iter().map(|t| &t.id).collect::<Vec<_>>(), [&c, &a, &b]);
    assert_eq!(tasks[0].object, Some(device.clone()));
    let name = opened.document.devices.at(0).unwrap().name.clone();
    assert_eq!(library.task_objects(&project).unwrap(), std::collections::HashMap::from([(device, name)]));
    let due = library.due_tasks(date!(2027 - 01 - 15)).unwrap();
    assert_eq!(due.iter().map(|t| &t.id).collect::<Vec<_>>(), [&c]);

    let task = tasks[0].clone();
    library.change_task(&task, &Task { state: TaskState::Done, ..task.clone() }).unwrap();
    assert!(library.tasks(&project).unwrap()[0].done_at.is_some());
    let listed = library.project(&project).unwrap();
    assert_eq!((listed.open_tasks, listed.tasks), (2, 3));
    library.delete_task(&project, &a).unwrap();
    assert!(matches!(library.delete_task(&project, &a), Err(Error::NotFound(_))));

    let id = library.add_milestone(&project, "Cutover", Some(date!(2027 - 03 - 01))).unwrap();
    let mut milestone = library.milestones(&project).unwrap().remove(0);
    milestone.done_at = Some(5);
    library.update_milestone(&milestone).unwrap();
    assert_eq!(library.milestones(&project).unwrap(), [milestone]);
    library.delete_milestone(&project, &id).unwrap();
}

/// A task about a fault that is still there.
fn watched(library: &mut Library, project: &Id, title: &str) -> Id {
    let subject = Subject {
        kind: Subject::FINDING.into(),
        code: "duplicate-ip".into(),
        objects: vec!["heron-device".into()],
        address: Some("192.0.2.44".into()),
        ..Default::default()
    };
    let new = NewTask {
        title: title.into(),
        watch: Some(Watch::new(subject, "192.0.2.44 is used in 2 places.", 1)),
        ..Default::default()
    };
    library.add_task(project, &new).unwrap()
}

#[test]
fn a_watched_task_follows_what_was_seen_and_says_so_in_the_history() {
    let place = Place::new();
    let mut library = place.open();
    let project = create(&mut library, "Office").project.id().clone();
    let task = watched(&mut library, &project, "An address is used twice");
    let other =
        library.add_task(&project, &NewTask { title: "By hand".into(), ..Default::default() }).unwrap();
    let seen = |left| [(task.clone(), Sight::Left(left)), (other.clone(), Sight::Left(left))];
    assert!(library.see_tasks(&project, &seen(1)).unwrap().is_empty());
    let turned = library.see_tasks(&project, &seen(0)).unwrap();
    assert_eq!(turned.iter().map(|(t, turn)| (&t.id, *turn)).collect::<Vec<_>>(), [(&task, Turn::Done)]);
    let tasks = library.tasks(&project).unwrap();
    assert!(tasks[0].is_done_by_design() && tasks[0].done_at.is_some());
    assert_eq!(tasks[1].state, TaskState::ToDo, "nobody watches the other");
    assert!(library.see_tasks(&project, &seen(0)).unwrap().is_empty());
    assert_eq!(library.see_tasks(&project, &seen(1)).unwrap()[0].1, Turn::Back);
    let said: Vec<_> =
        library.activity(Some(&project), 10).unwrap().into_iter().map(|a| (a.kind, a.detail)).collect();
    assert_eq!(said[0], (ActivityKind::TaskBack, "An address is used twice".to_owned()));
    assert_eq!(said[1], (ActivityKind::TaskDone, "An address is used twice, done in the design".to_owned()));
    // One that is gone is no reason to miss the rest.
    library.delete_task(&project, &other).unwrap();
    assert_eq!(library.see_tasks(&project, &seen(0)).unwrap().len(), 1);
}

#[test]
fn a_change_to_a_task_leaves_what_has_become_of_it_since() {
    let place = Place::new();
    let mut library = place.open();
    let project = create(&mut library, "Office").project.id().clone();
    let id = watched(&mut library, &project, "An address is used twice");
    let shown = library.tasks(&project).unwrap().remove(0);
    library.see_tasks(&project, &[(id.clone(), Sight::Left(0))]).unwrap();
    // The screen still had it open when it was renamed, and the name is taken back later.
    let named = Task { title: "Sort out the addresses".into(), ..shown.clone() };
    library.change_task(&shown, &named).unwrap();
    let now = library.tasks(&project).unwrap().remove(0);
    assert_eq!((now.title.as_str(), now.state), ("Sort out the addresses", TaskState::Done));
    library.change_task(&named, &shown).unwrap();
    assert!(library.tasks(&project).unwrap()[0].is_done_by_design());
    // A person opens it again, and it stays so.
    let done = library.tasks(&project).unwrap().remove(0);
    library.change_task(&done, &Task { state: TaskState::ToDo, ..done.clone() }).unwrap();
    assert!(library.see_tasks(&project, &[(id, Sight::Left(0))]).unwrap().is_empty());
    assert_eq!(library.tasks(&project).unwrap()[0].state, TaskState::ToDo);
}

#[test]
fn what_a_task_watches_is_not_found_by_a_search_and_is_sealed_with_the_rest() {
    let place = Place::new();
    let mut library = place.open();
    let Opened { mut project, document, .. } = create(&mut library, "Office");
    let id = project.id().clone();
    let task = watched(&mut library, &id, "kingfisher");
    let watch = library.tasks(&id).unwrap()[0].watch.clone();
    for words in ["duplicate", "192.0.2.44", "nexmap", "watched"] {
        assert!(library.search(words, 5).unwrap().iter().all(|hit| hit.kind != MatchKind::Task), "{words}");
    }
    assert_eq!(library.search("kingfisher", 5).unwrap().len(), 1);
    assert!(place.app_data_holds("nexmap-watch:"));
    let _ = library.set_password(&mut project, &document, Some(PASSWORD)).unwrap();
    assert!(!place.app_data_holds("nexmap-watch:"));
    assert_eq!(library.tasks(&id).unwrap()[0].watch, watch);
    assert_eq!(library.see_tasks(&id, &[(task, Sight::Left(0))]).unwrap().len(), 1);
    assert!(!place.app_data_holds("nexmap-watch:"));
    let _ = library.set_password(&mut project, &document, Some("another horse")).unwrap();
    let _ = library.set_password(&mut project, &document, None).unwrap();
    assert!(library.tasks(&id).unwrap()[0].is_done_by_design());
}

#[test]
fn trash_leaves_the_file_and_only_an_explicit_delete_removes_it() {
    let place = Place::new();
    let mut library = place.open();
    let id = create(&mut library, "Office").project.id().clone();
    // As the library knows it: a temporary folder can have two names.
    let path = dunce::canonicalize(place.files()).unwrap().join("Office.nexmap");
    assert!(matches!(library.delete_forever(&id), Err(Error::NotInTrash)));
    library.trash_project(&id).unwrap();
    library.rescan().unwrap();
    assert!(path.exists());
    assert!(library.projects(&ProjectFilter::default()).unwrap().is_empty());
    assert!(library.search("office", 10).unwrap().is_empty());
    assert!(matches!(library.open_project(&id, None, Mode::Edit), Err(Error::InTrash)));
    library.restore_project(&id).unwrap();
    assert_eq!(library.projects(&ProjectFilter::default()).unwrap().len(), 1);

    // Another design has taken its place on disk: that one is not ours to delete.
    library.trash_project(&id).unwrap();
    let mine = fs::read(&path).unwrap();
    fs::write(&path, nexmap_model::to_json(&design("Stranger")).unwrap()).unwrap();
    assert_eq!(library.delete_forever(&id).unwrap(), FileFate::Kept(path.clone()));
    assert!(path.exists());

    fs::write(&path, mine).unwrap();
    library.rescan().unwrap();
    library.trash_project(&id).unwrap();
    assert_eq!(library.delete_forever(&id).unwrap(), FileFate::Deleted);
    assert!(!path.exists());
    assert!(matches!(library.project(&id), Err(Error::NotFound(_))));
}

#[test]
fn forgetting_a_project_keeps_its_file() {
    let place = Place::new();
    let mut library = place.open();
    let id = create(&mut library, "Office").project.id().clone();
    library.forget_project(&id).unwrap();
    assert!(library.search("kestrel", 5).unwrap().is_empty());
    assert_eq!(library.rescan().unwrap().added, [id]);
}

// ---------- search ----------

#[test]
fn search_says_which_object_matched() {
    let place = Place::new();
    let mut library = place.open();
    let Opened { mut project, mut document, .. } = create(&mut library, "Riverside café");
    let id = project.id().clone();
    let device = document.devices.at(0).unwrap().id.clone();
    let task =
        library.add_task(&id, &NewTask { title: "Order optics".into(), ..Default::default() }).unwrap();
    let tag = library.create_tag("Wholesale", "#fff").unwrap();
    library.set_project_tags(&id, std::slice::from_ref(&tag)).unwrap();
    let details = ProjectDetails { notes: Some("Parking behind\nthe bakery".into()), ..Default::default() };
    library.set_details(&id, &details).unwrap();

    let mut first = |text: &str| library.search(text, 10).unwrap().into_iter().next();
    for (text, kind, object, detail) in [
        ("river cafe", MatchKind::Project, None, None),
        ("optic", MatchKind::Task, Some(&task), None),
        ("whole", MatchKind::Tag, Some(&tag), None),
        ("BAKERY", MatchKind::Notes, None, Some("the bakery")),
        ("kestrel", MatchKind::Device, Some(&device), None),
        ("192.0.2.1", MatchKind::Device, Some(&device), Some("192.0.2.17")),
        ("198.51.100.9/30", MatchKind::Device, Some(&device), Some("198.51.100.9/30")),
        ("fdo2147", MatchKind::Device, Some(&device), Some("FDO2147X0AB")),
        ("203.0.113", MatchKind::Subnet, None, None),
    ] {
        let hit = first(text).unwrap_or_else(|| panic!("{text}"));
        assert_eq!((hit.kind, &hit.project), (kind, &id), "{text}");
        if kind != MatchKind::Subnet {
            assert_eq!((hit.object.as_ref(), hit.detail.as_deref()), (object, detail), "{text}");
        }
    }
    // Whatever is typed is words, never query syntax.
    for text in ["", "  ", "\"", "* OR", "name:edge", "a\" OR \"b", "-", "()", "NEAR(", "\0", "^x"] {
        library.search(text, 10).unwrap();
    }

    document.devices.update(device.as_str(), |d| d.name = "core-heron".into());
    let _ = library.save(&mut project, &document, OnConflict::Stop).unwrap();
    assert!(library.search("kestrel", 5).unwrap().is_empty());
    assert_eq!(library.search("heron", 5).unwrap()[0].object, Some(device));
}

// ---------- protected projects ----------

#[test]
fn a_protected_project_needs_its_password() {
    let place = Place::new();
    let mut library = place.open();
    let opened = protected(&mut library, "Vault");
    let (id, document) = (opened.project.id().clone(), opened.document.clone());
    drop(opened);
    assert!(library.project(&id).unwrap().locked);
    assert!(matches!(library.open_project(&id, None, Mode::Edit), Err(Error::PasswordNeeded)));
    assert!(matches!(library.open_project(&id, Some("wrong horse"), Mode::Edit), Err(Error::WrongPassword)));
    let task = NewTask { title: "x".into(), ..Default::default() };
    assert!(matches!(library.add_task(&id, &task), Err(Error::Locked)));
    assert!(matches!(library.set_cover(&id, Some(vec![1])), Err(Error::Locked)));
    let opened = library.open_project(&id, Some(PASSWORD), Mode::Edit).unwrap();
    assert_eq!(opened.document, document);
    assert!(!library.project(&id).unwrap().locked);
}

#[test]
fn nothing_of_a_protected_project_is_readable_in_the_catalogue() {
    let place = Place::new();
    let mut library = place.open();
    // It starts out in the open, with something in every place that holds words.
    let Opened { mut project, mut document, .. } = create(&mut library, "Plain");
    let id = project.id().clone();
    let cover = b"PNG-picture-of-osprey".to_vec();
    document.project.name = "Osprey bank".into();
    document.project.description = "osprey".repeat(3);
    let fill = |library: &mut Library, project: &mut OpenProject, document: &mut Document| {
        let _ = library.save(project, document, OnConflict::Stop).unwrap();
        library.add_version(project, document, VersionReason::Named, Some("osprey version")).unwrap();
        document.project.description.push('!');
        library.save_draft(project, document).unwrap();
        let new = NewTask {
            title: "osprey task".into(),
            notes: "osprey notes".into(),
            object: Some("osprey-object".into()),
            ..Default::default()
        };
        library.add_task(&id, &new).unwrap();
        library.add_milestone(&id, "osprey milestone", None).unwrap();
        library.set_cover(&id, Some(cover.clone())).unwrap();
        let details = ProjectDetails {
            client: Some("osprey client".into()),
            notes: Some("osprey".into()),
            ..Default::default()
        };
        library.set_details(&id, &details).unwrap();
    };
    fill(&mut library, &mut project, &mut document);
    let secrets = ["osprey", "kestrel", "192.0.2.17", "FDO2147X0AB", "198.51.100.9", "203.0.113.0"];
    assert!(secrets.iter().all(|s| place.app_data_holds(s)), "the test looks in the right place");
    assert!(!library.search("osprey", 50).unwrap().is_empty());

    let _ = library.set_password(&mut project, &document, Some(PASSWORD)).unwrap();
    let check = |when: &str| {
        for secret in secrets {
            assert!(!place.app_data_holds(secret), "{secret} {when}");
        }
    };
    // The log beside the database is checked too, while everything is still open.
    check("after protecting");
    fill(&mut library, &mut project, &mut document);
    check("after more work");
    for secret in secrets {
        assert!(library.search(secret, 5).unwrap().is_empty());
    }
    assert!(!fs::read_to_string(project.path()).unwrap().contains("sprey"));

    // The person who can open it still has it all.
    assert_eq!(library.tasks(&id).unwrap().len(), 2);
    assert_eq!(library.tasks(&id).unwrap()[0].object, Some("osprey-object".into()));
    assert_eq!(library.cover(&id).unwrap().unwrap(), cover);
    assert_eq!(library.project(&id).unwrap().client.unwrap(), "osprey client");
    let version = library.versions(&id).unwrap().remove(0);
    assert_eq!(version.name.as_deref(), Some("osprey version"));
    assert_eq!(library.load_version(&id, &version.id).unwrap().project.name, "Osprey bank");
    drop(project);
    assert!(matches!(library.tasks(&id), Err(Error::Locked)));
    assert!(matches!(library.load_version(&id, &version.id), Err(Error::Locked)));
    assert_eq!(library.cover(&id).unwrap(), None);
    assert!(library.versions(&id).unwrap()[0].locked);
    let shown = library.project(&id).unwrap();
    assert_eq!((&*shown.name, shown.client, shown.counts), ("Plain", None, None));
    drop(library);
    check("after closing");
    let mut library = place.open();
    library.rescan().unwrap();
    check("after a restart");
    let opened = library.open_project(&id, Some(PASSWORD), Mode::Edit).unwrap();
    assert_eq!(opened.draft.unwrap().document, document);
    check("after opening again");
}

#[test]
fn a_password_can_be_changed_and_removed() {
    let place = Place::new();
    let mut library = place.open();
    let Opened { mut project, document, .. } = protected(&mut library, "Vault");
    let id = project.id().clone();
    library.add_version(&project, &document, VersionReason::Named, Some("first")).unwrap();
    library.add_task(&id, &NewTask { title: "heron".into(), ..Default::default() }).unwrap();
    let _ = library.set_password(&mut project, &document, Some("another horse")).unwrap();
    drop(project);
    assert!(matches!(library.open_project(&id, Some(PASSWORD), Mode::Edit), Err(Error::WrongPassword)));
    let Opened { mut project, history_locked, .. } =
        library.open_project(&id, Some("another horse"), Mode::Edit).unwrap();
    assert!(!history_locked);
    assert_eq!(library.tasks(&id).unwrap()[0].title, "heron");

    assert!(library.search("heron", 5).unwrap().is_empty());
    let _ = library.set_password(&mut project, &document, None).unwrap();
    assert!(!project.is_protected());
    drop(project);
    assert_eq!(library.search("heron", 5).unwrap().len(), 1);
    assert_eq!(library.search("kestrel", 5).unwrap().len(), 1);
    let version = library.versions(&id).unwrap().remove(0);
    assert_eq!(library.load_version(&id, &version.id).unwrap(), document);
    assert_eq!(library.open_project(&id, None, Mode::Edit).unwrap().document, document);
}

#[test]
fn stopping_part_way_through_a_password_change_loses_nothing() {
    let place = Place::new();
    let mut library = place.open();
    let Opened { mut project, document, .. } = protected(&mut library, "Vault");
    let id = project.id().clone();
    library.add_task(&id, &NewTask { title: "heron".into(), ..Default::default() }).unwrap();
    // The catalogue as it is when the file has changed over and it has not.
    library
        .conn
        .execute_batch(
            "CREATE TEMP TRIGGER stop BEFORE UPDATE OF file_hash ON projects
             BEGIN SELECT RAISE(ABORT, 'stopped'); END;",
        )
        .unwrap();
    let saved = library.set_password(&mut project, &document, Some("another horse")).unwrap();
    assert!(saved.catalogue_error.is_some());
    drop((project, library));
    let mut library = place.open();
    let opened = library.open_project(&id, Some("another horse"), Mode::Edit).unwrap();
    assert!(!opened.history_locked);
    assert_eq!(library.tasks(&id).unwrap()[0].title, "heron");
}

#[test]
fn history_under_an_outside_password_change_can_be_unlocked() {
    let place = Place::new();
    let mut library = place.open();
    let opened = protected(&mut library, "Vault");
    let (id, path) = (opened.project.id().clone(), opened.project.path().to_owned());
    library.add_task(&id, &NewTask { title: "heron".into(), ..Default::default() }).unwrap();
    drop(opened.project);
    // The web app opened the file and saved it with another password.
    let lock = crate::vault::Lock::new("another horse").unwrap();
    fs::write(&path, lock.protect(&nexmap_model::to_json(&opened.document).unwrap()).unwrap()).unwrap();
    library.rescan().unwrap();
    let Opened { mut project, history_locked, .. } =
        library.open_project(&id, Some("another horse"), Mode::Edit).unwrap();
    assert!(history_locked);
    assert!(library.tasks(&id).unwrap().is_empty());
    assert!(matches!(library.unlock_history(&mut project, "no such horse"), Err(Error::WrongPassword)));
    library.unlock_history(&mut project, PASSWORD).unwrap();
    assert_eq!(library.tasks(&id).unwrap()[0].title, "heron");
    drop(project);
    assert!(!library.open_project(&id, Some("another horse"), Mode::Edit).unwrap().history_locked);
}

#[test]
fn protected_files_are_matched_without_opening_them() {
    let place = Place::new();
    let mut library = place.open();
    let id = protected(&mut library, "Vault").project.id().clone();
    let path = place.files().join("Vault.nexmap");
    let moved = place.files().join("Moved.nexmap");
    fs::rename(&path, &moved).unwrap();
    assert_eq!(library.rescan().unwrap().moved, std::slice::from_ref(&id));
    let copy = place.files().join("Moved copy.nexmap");
    fs::copy(&moved, &copy).unwrap();
    assert_eq!(library.rescan().unwrap().copies[0].project, id);
    assert!(matches!(library.adopt_copy(&copy, None), Err(Error::PasswordNeeded)));
    let (parted, _) = library.adopt_copy(&copy, Some(PASSWORD)).unwrap();
    assert!(library.rescan().unwrap().copies.is_empty());
    library.open_project(&parted, Some(PASSWORD), Mode::Edit).unwrap();
}

#[test]
fn a_file_protected_long_ago_opens_once_the_person_says_it_is_theirs() {
    let place = Place::new();
    let mut library = place.open();
    let path = place.dir.path().join("web.nexmap");
    fs::write(&path, include_bytes!("../tests/data/web-protected.nexmap")).unwrap();
    let id = library.add_file(&path).unwrap();
    assert_eq!(library.add_file(&path).unwrap(), id);
    // Only inside does it say which version made it, so only now is there anything to ask.
    let open = |library: &mut Library| library.open_project(&id, Some("Zoë password"), Mode::Edit);
    assert!(matches!(open(&mut library), Err(Error::UnclearOrigin { .. })));
    library.vouch_for(&id).unwrap();
    let opened = open(&mut library).unwrap();
    assert_eq!(opened.project.id(), &Id::from("web-project"));
    assert!(matches!(library.project(&id), Err(Error::NotFound(_))));
}

#[cfg(unix)]
#[test]
fn only_this_person_can_read_the_catalogue_folder() {
    use std::os::unix::fs::PermissionsExt;
    let place = Place::new();
    drop(place.open());
    let mode = fs::metadata(place.dir.path().join("data")).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}

// ---------- speed ----------

/// Run with `--release -- --nocapture` for the real figures.
#[test]
fn a_thousand_projects_list_and_search_quickly() {
    let place = Place::new();
    fs::create_dir(place.files()).unwrap();
    for i in 0..1000 {
        let mut doc = Document::new(format!("Site {i:04}"));
        let layer = doc.layers.at(0).unwrap().id.clone();
        for n in 0..50 {
            let mut device = Device::new(DeviceType::Switch, 0., 0., layer.clone());
            device.name = format!("sw-{i:04}-{n:02}");
            device.management_ip = Some(format!("10.{}.{}.{n}", i / 256, i % 256));
            device.serial = Some(format!("SN{:07}", i * 100 + n));
            doc.devices.insert(device);
        }
        fs::write(place.files().join(format!("{i}.nexmap")), nexmap_model::to_json(&doc).unwrap()).unwrap();
    }
    let time = |what: &str, run: &mut dyn FnMut()| {
        let start = Instant::now();
        run();
        let took = start.elapsed();
        println!("{what}: {:.1} ms", took.as_secs_f64() * 1000.);
        took.as_millis()
    };
    let mut library = None;
    time("first scan of 1,000 files, 50,000 devices", &mut || library = Some(place.open()));
    let mut library = library.unwrap();
    time("scan with nothing changed", &mut || drop(library.rescan().unwrap()));
    // Generous, as this also runs unoptimised on busy machines.
    let all = ProjectFilter::default();
    assert!(time("list", &mut || assert_eq!(library.projects(&all).unwrap().len(), 1000)) < 1000);
    for (text, hits) in [("sw-0420-17", 1), ("10.1.164", 50), ("SN0042017", 1), ("site 0420", 1), ("sw", 50)]
    {
        let run = &mut || assert_eq!(library.search(text, 50).unwrap().len(), hits, "{text}");
        assert!(time(&format!("search {text:?}"), run) < 1000);
    }
    let mut large = design("Large");
    let layer = large.layers.at(0).unwrap().id.clone();
    for n in 0..5000 {
        let mut device = Device::new(DeviceType::Switch, 0., 0., layer.clone());
        device.name = format!("large-{n}");
        large.devices.insert(device);
    }
    let Opened { mut project, mut document, .. } =
        library.create_project(large, &NewProject::default()).unwrap();
    document.project.description = "changed".into();
    time("draft of 5,000 devices", &mut || library.save_draft(&project, &document).unwrap());
    time("save of 5,000 devices", &mut || {
        assert!(library.save(&mut project, &document, OnConflict::Stop).unwrap().catalogue_error.is_none())
    });
    drop((project, library));
    time("start with the catalogue ready", &mut || drop(place.open()));
}

// ---------- found by review ----------

/// Fifty versions kept while the computer's clock was an hour fast.
fn fifty_from_the_future(library: &mut Library, project: &OpenProject, document: &mut Document) {
    for i in 0..MAX_AUTOMATIC as i64 {
        document.project.name = format!("v{i}");
        let at = now() + 3_600_000 + i;
        library.add_version_at(project, document, VersionReason::Auto, None, at).unwrap();
    }
}

#[test]
fn a_clock_put_back_does_not_cost_the_newest_version() {
    let place = Place::new();
    let mut library = place.open();
    let Opened { project, mut document, .. } = create(&mut library, "Office");
    fifty_from_the_future(&mut library, &project, &mut document);
    document.project.name = "Newest".into();
    let kept = library.add_version(&project, &document, VersionReason::BeforeRestore, None).unwrap().unwrap();
    assert_eq!(library.load_version(project.id(), &kept).unwrap(), document);
    let versions = library.versions(project.id()).unwrap();
    assert_eq!((versions.len(), &versions[0].id), (MAX_AUTOMATIC, &kept));
    // It is known as the newest, so an unchanged design is not kept twice.
    assert_eq!(library.add_version(&project, &document, VersionReason::Auto, None).unwrap(), None);
}

#[test]
fn the_other_design_is_in_history_after_a_conflict_whatever_the_clock_says() {
    let place = Place::new();
    let mut library = place.open();
    let Opened { mut project, mut document, .. } = create(&mut library, "Office");
    fifty_from_the_future(&mut library, &project, &mut document);
    let theirs = fs::read_to_string(project.path()).unwrap().replace("\"Office\"", "\"Theirs\"");
    fs::write(project.path(), theirs).unwrap();
    let _ = library.save(&mut project, &document, OnConflict::Replace).unwrap();
    let id = project.id();
    let versions = library.versions(id).unwrap();
    assert!(versions.iter().any(|v| library.load_version(id, &v.id).unwrap().project.name == "Theirs"));
}

/// A project whose file holds `count` numbers from a newer version, deep inside lists.
fn swollen(place: &Place, library: &mut Library, count: usize) -> Id {
    let made = create(library, "Office");
    let (id, path) = (made.project.id().clone(), made.project.path().to_owned());
    drop(made);
    let mut text = fs::read_to_string(&path).unwrap();
    let extra = format!(",\"extra\":{}{}0{}", "[".repeat(60), "0,".repeat(count), "]".repeat(60));
    text.insert_str(text.rfind('}').unwrap(), &extra);
    fs::write(&path, &text).unwrap();
    assert!(path.starts_with(dunce::canonicalize(place.files()).unwrap()));
    id
}

#[test]
fn a_file_that_opens_can_be_saved_and_opened_again() {
    let place = Place::new();
    let mut library = place.open();
    // Three megabytes that would be 187 if every number had a line of its own.
    let id = swollen(&place, &mut library, 1_500_000);
    let Opened { mut project, mut document, .. } = library.open_project(&id, None, Mode::Edit).unwrap();
    document.project.name = "Edited".into();
    library.save_draft(&project, &document).unwrap();
    let _ = library.save(&mut project, &document, OnConflict::Stop).unwrap();
    drop(project);
    assert_eq!(library.open_project(&id, None, Mode::Edit).unwrap().document, document);
}

#[test]
fn a_design_that_could_not_be_opened_again_is_refused_and_costs_nothing() {
    let place = Place::new();
    let mut library = place.open();
    let Opened { mut project, mut document, .. } = create(&mut library, "Office");
    let (id, before) = (project.id().clone(), fs::read(project.path()).unwrap());
    document.project.name = "Edited".into();
    library.save_draft(&project, &document).unwrap();
    let sound = document.clone();
    let deep = (0..120).fold(serde_json::json!(0), |inner, _| serde_json::json!([inner]));
    document.other.insert("extra".into(), deep);
    for on_conflict in [OnConflict::Stop, OnConflict::Replace] {
        let error = library.save(&mut project, &document, on_conflict).unwrap_err();
        assert!(error.to_string().contains("could not open it again"), "{error}");
    }
    assert!(library.set_password(&mut project, &document, Some("correct horse")).is_err());
    assert_eq!(fs::read(project.path()).unwrap(), before);
    assert_eq!(fs::read_dir(place.files()).unwrap().count(), 1);
    drop(project);
    let opened = library.open_project(&id, None, Mode::Edit).unwrap();
    assert_eq!(opened.draft.unwrap().document, sound);
}

/// Damages the page of a small table, as a bad disk would.
fn damage(catalogue: &Path) {
    let conn = Connection::open(catalogue).unwrap();
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); PRAGMA journal_mode = DELETE;").unwrap();
    let number = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap() as usize;
    let page = number("SELECT rootpage FROM sqlite_schema WHERE name = 'tags'");
    let at = (page - 1) * number("PRAGMA page_size");
    drop(conn);
    let mut bytes = fs::read(catalogue).unwrap();
    bytes[at..at + 64].fill(0xee);
    fs::write(catalogue, bytes).unwrap();
}

#[test]
fn protecting_a_project_tells_of_old_catalogues_and_they_can_be_deleted() {
    let place = Place::new();
    let mut library = place.open();
    let id = create(&mut library, "Office").project.id().clone();
    let notes = Some("the spare key is under KESTRELWORD".into());
    library.set_details(&id, &ProjectDetails { notes, ..Default::default() }).unwrap();
    drop(library);
    damage(&place.catalogue());

    let (mut library, state) = place.open_with_state();
    let CatalogueState::Rebuilt { set_aside } = state else { panic!("{state:?}") };
    let Opened { mut project, document, .. } = library.open_project(&id, None, Mode::Edit).unwrap();
    assert!(library.save(&mut project, &document, OnConflict::Stop).unwrap().old_catalogues.is_empty());
    let saved = library.set_password(&mut project, &document, Some("correct horse")).unwrap();
    assert_eq!(saved.old_catalogues, library.set_aside_catalogues().unwrap());
    let [old] = saved.old_catalogues.as_slice() else { panic!("{saved:?}") };
    assert!(old.path == set_aside && old.at > 0 && old.size > 0);
    assert!(place.app_data_holds("KESTRELWORD"));

    library.delete_set_aside().unwrap();
    assert!(library.set_aside_catalogues().unwrap().is_empty());
    assert!(!place.app_data_holds("KESTRELWORD"));
    // The catalogue in use is not one of them.
    assert!(library.project(&id).unwrap().protected);
    let saved = library.set_password(&mut project, &document, Some("battery staple")).unwrap();
    assert!(saved.old_catalogues.is_empty());
}

#[cfg(unix)]
mod links {
    use std::os::unix::fs::symlink;

    use super::*;

    /// A project whose file has been moved away and a link put in its place.
    fn linked(place: &Place, library: &mut Library) -> (Id, PathBuf, PathBuf) {
        let made = create(library, "Office");
        let (id, link) = (made.project.id().clone(), made.project.path().to_owned());
        drop(made);
        let real = dunce::canonicalize(place.dir.path()).unwrap().join("synced.nexmap");
        fs::rename(&link, &real).unwrap();
        symlink("../synced.nexmap", &link).unwrap();
        (id, link, real)
    }

    #[test]
    fn deleting_a_linked_project_for_good_deletes_the_file_and_not_only_the_link() {
        let place = Place::new();
        let mut library = place.open();
        let (id, link, real) = linked(&place, &mut library);
        library.trash_project(&id).unwrap();
        assert_eq!(library.delete_forever(&id).unwrap(), FileFate::Deleted);
        assert!(!real.exists() && !files::is_link(&link));
    }

    #[test]
    fn a_file_that_was_not_there_is_not_said_to_be_deleted() {
        let place = Place::new();
        let mut library = place.open();
        let (id, link, real) = linked(&place, &mut library);
        library.trash_project(&id).unwrap();
        fs::rename(&real, place.dir.path().join("unplugged")).unwrap();
        assert_eq!(library.delete_forever(&id).unwrap(), FileFate::NotFound(link));
    }

    #[test]
    fn saving_elsewhere_through_a_link_never_replaces_another_project() {
        let place = Place::new();
        let mut library = place.open();
        let other = create(&mut library, "Other");
        let Opened { mut project, document, .. } = create(&mut library, "Office");
        let link = place.dir.path().join("shortcut.nexmap");
        symlink(other.project.path(), &link).unwrap();
        let error = library.save_to(&mut project, &document, &link, true).unwrap_err();
        assert!(matches!(error, Error::FileExists { .. }));
        assert_eq!(read_design(other.project.path()), other.document);

        // Nor when it is the other project's path that is the link.
        drop(other);
        let (_, _, real) = linked(&place, &mut library);
        let before = fs::read(&real).unwrap();
        assert!(library.save_to(&mut project, &document, &real, true).is_err());
        assert_eq!(fs::read(&real).unwrap(), before);
    }

    #[test]
    fn moving_a_linked_project_moves_its_file() {
        let place = Place::new();
        let mut library = place.open();
        let (id, link, real) = linked(&place, &mut library);
        let folder = place.dir.path().join("other");
        fs::create_dir(&folder).unwrap();
        library.move_project_file(&id, &folder.join("moved.nexmap")).unwrap();
        assert!(!real.exists() && !files::is_link(&link));
        assert_eq!(library.open_project(&id, None, Mode::Edit).unwrap().document.project.id, id);
    }

    #[test]
    fn a_link_beside_its_file_is_not_taken_for_a_copy() {
        let place = Place::new();
        let mut library = place.open();
        let made = create(&mut library, "Office");
        let (id, link) = (made.project.id().clone(), made.project.path().to_owned());
        drop(made);
        let real = link.with_file_name("Renamed.nexmap");
        fs::rename(&link, &real).unwrap();
        symlink("Renamed.nexmap", &link).unwrap();
        let report = library.rescan().unwrap();
        assert!(report.copies.is_empty() && report.missing.is_empty(), "{report:?}");
        assert_eq!(library.project(&id).unwrap().path, real);
        // Parting it from itself would leave the project without a file.
        assert!(library.adopt_copy(&link, None).is_err());
        library.open_project(&id, None, Mode::Edit).unwrap();
    }
}

const ROUNDS: usize = 25;

#[test]
#[ignore = "run by two_running_apps_share_a_library_without_losing_anything"]
fn busy_child() {
    let Some(places) = child_place() else { return };
    let me = std::env::var("NEXMAP_TEST_NAME").unwrap();
    let start = places.data.with_file_name("start");
    let (mut library, _) = Library::open(places).unwrap();
    let shared =
        library.projects(&ProjectFilter::default()).unwrap().into_iter().find(|p| p.name == "Shared");
    let shared = shared.unwrap().id;
    let Opened { mut project, mut document, .. } = create(&mut library, &me);
    fs::write(start.with_file_name(format!("{me} ready")), "").unwrap();
    while !start.exists() {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let mut turns = 0;
    for round in 0..ROUNDS {
        document.project.name = format!("{me} {round}");
        library.save_draft(&project, &document).unwrap();
        let saved = library.save(&mut project, &document, OnConflict::Stop).unwrap();
        assert!(saved.catalogue_error.is_none(), "{saved:?}");
        library.add_version(&project, &document, VersionReason::Auto, None).unwrap().unwrap();
        let report = library.rescan().unwrap();
        assert!(report.problems.is_empty() && report.missing.is_empty(), "{report:?}");
        assert!(report.copies.is_empty(), "{report:?}");
        library.drafts().unwrap();

        // Both want this one. Whoever has it adds one to what the last one left.
        match library.open_project(&shared, None, Mode::Edit) {
            Ok(mut opened) => {
                let count: usize = opened.document.project.description.parse().unwrap();
                opened.document.project.description = (count + 1).to_string();
                let _ = library.save(&mut opened.project, &opened.document, OnConflict::Stop).unwrap();
                turns += 1;
            }
            Err(Error::InUse) => {}
            Err(error) => panic!("{error:?}"),
        }
    }
    println!("turns={turns};");
}

#[test]
fn two_running_apps_share_a_library_without_losing_anything() {
    let place = Place::new();
    let mut library = place.open();
    let mut document = design("Shared");
    document.project.description = "0".into();
    let shared = library.create_project(document, &NewProject::default()).unwrap().project.id().clone();
    let apps: Vec<_> = ["North", "South"]
        .into_iter()
        .map(|name| {
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "tests::busy_child", "--ignored", "--nocapture"])
                .env("NEXMAP_TEST_DIR", place.dir.path())
                .env("NEXMAP_TEST_NAME", name)
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    // Neither starts until both are running, so that they truly run at once.
    let ready = |name: &str| place.dir.path().join(format!("{name} ready")).exists();
    let from = Instant::now();
    while !(ready("North") && ready("South")) && from.elapsed().as_secs() < 60 {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    fs::write(place.dir.path().join("start"), "").unwrap();
    let mut turns = 0;
    for app in apps {
        let output = app.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{said}\n{}", String::from_utf8_lossy(&output.stderr));
        let count = said.split_once("turns=").unwrap().1.split_once(';').unwrap().0;
        turns += count.parse::<usize>().unwrap();
    }

    // The list is right as it stands: the last word on each project came from its save.
    let list = library.projects(&ProjectFilter { sort: ProjectSort::Name, ..Default::default() }).unwrap();
    assert_eq!(
        names(&list),
        [&*format!("North {}", ROUNDS - 1), "Shared", &*format!("South {}", ROUNDS - 1)]
    );
    for project in &list {
        assert_eq!(read_design(&project.path).project.name, project.name);
        assert!(!project.has_draft && !project.missing);
        let kept = if project.id == shared { 0 } else { ROUNDS };
        let versions = library.versions(&project.id).unwrap();
        assert_eq!(versions.len(), kept);
        versions.iter().for_each(|v| drop(library.load_version(&project.id, &v.id).unwrap()));
    }
    let opened = library.open_project(&shared, None, Mode::Edit).unwrap();
    assert_eq!(opened.document.project.description, turns.to_string());
    assert!(turns > 0);
    let check: String = library.conn.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
    assert_eq!(check, "ok");
}

#[test]
fn paths_are_kept_in_the_form_people_know() {
    let place = Place::new();
    let mut library = place.open();
    let path = create(&mut library, "Office").project.path().to_owned();
    library.rescan().unwrap();
    let listed = library.projects(&ProjectFilter::default()).unwrap().remove(0).path;
    for path in [&path, &listed, library.library_folder()] {
        assert!(!path.to_string_lossy().starts_with(r"\\?\"), "{}", path.display());
    }
}

#[test]
fn a_file_made_before_its_project_had_a_name_gets_the_first_one() {
    let place = Place::new();
    let mut library = place.open();
    fs::create_dir_all(place.files()).unwrap();
    fs::write(place.files().join("Maple office.nexmap"), "somebody else's").unwrap();
    let Opened { mut project, mut document, .. } = create(&mut library, "Untitled");
    assert!(project.path().ends_with("Untitled.nexmap"));
    // Its folder by its full name, which a Mac and Windows write differently from the one given.
    let first = project.path().to_owned();

    // Not before it has one…
    assert_eq!(library.save(&mut project, &document, OnConflict::Stop).unwrap().renamed, None);
    document.project.name = "Maple office".into();
    let saved = library.save(&mut project, &document, OnConflict::Stop).unwrap();
    // …and never in the place of another file.
    let now = first.with_file_name("Maple office 2.nexmap");
    assert_eq!((saved.renamed.as_deref(), project.path()), (Some(&*now), &*now));
    assert!(saved.catalogue_error.is_none() && !place.files().join("Untitled.nexmap").exists());
    assert_eq!(library.project(project.id()).unwrap().path, now);
    assert_eq!(read_design(&now).project.name, "Maple office");

    // Once is enough: a second name leaves the file where people know it.
    document.project.name = "Oak office".into();
    assert_eq!(library.save(&mut project, &document, OnConflict::Stop).unwrap().renamed, None);
    assert_eq!(project.path(), now);
}

#[test]
fn a_file_somebody_named_keeps_its_name() {
    let place = Place::new();
    let mut library = place.open();
    let path = place.dir.path().join("Untitled.nexmap");
    let elsewhere = NewProject { path: Some(&path), ..NewProject::default() };
    let protected = NewProject { password: Some("correct horse"), ..NewProject::default() };
    for at in [elsewhere, protected] {
        let Opened { mut project, mut document, .. } =
            library.create_project(design("Untitled"), &at).unwrap();
        let before = project.path().to_owned();
        document.project.name = "Maple office".into();
        assert_eq!(library.save(&mut project, &document, OnConflict::Stop).unwrap().renamed, None);
        assert!(project.path() == before && before.exists());
    }
}
