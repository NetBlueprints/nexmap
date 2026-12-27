//! The promise: whatever a released version wrote opens, whole, in this one. The files
//! in `tests/corpus` were written by those versions themselves. See docs/FORMAT.md.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use nexmap_model::{APP_VERSION, Id};
use rusqlite::{Connection, OpenFlags, types::Value as Sql};
use serde_json::Value;
use tempfile::TempDir;
use time::macros::date;

use crate::{
    vault::{Envelope, is_protected},
    *,
};

const PASSWORD: &str = "invented for the tests";

/// What saving in this version changes in a file of an older one, and why. Each file is
/// compared in full apart from this. Add to it only for an upgrade step.
fn upgraded(mut file: Value) -> Value {
    // Says which version wrote the file last.
    file["appVersion"] = APP_VERSION.into();
    // Tells our files from the web app's. Versions before 0.3.0 wrote no mark.
    file["madeWith"] = "nexmap-desktop".into();
    file
}

/// The folder of each version's files.
fn versions() -> Vec<PathBuf> {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let mut folders: Vec<_> =
        fs::read_dir(corpus).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir()).collect();
    folders.sort();
    assert!(folders.len() >= 2, "the sample files are gone");
    folders
}

fn projects_in(folder: &Path) -> Vec<PathBuf> {
    let files = fs::read_dir(folder).unwrap().map(|e| e.unwrap().path());
    files.filter(|p| p.extension().is_some_and(|e| e == "nexmap")).collect()
}

/// The design in a file, as loose JSON.
fn loose(path: &Path) -> Value {
    let bytes = fs::read(path).unwrap();
    if !is_protected(&bytes) {
        return serde_json::from_slice(&bytes).unwrap();
    }
    let (text, _) = Envelope::read(&bytes).unwrap().unlock(PASSWORD).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// A computer where that version has been in use. `with_list` is whether its list of
/// projects is there too.
struct Computer {
    dir: TempDir,
}

impl Computer {
    fn of(version: &Path, with_list: bool) -> Self {
        let this = Self { dir: tempfile::tempdir().unwrap() };
        fs::create_dir_all(this.places().library).unwrap();
        for path in projects_in(version) {
            fs::copy(&path, this.places().library.join(path.file_name().unwrap())).unwrap();
        }
        if with_list {
            fs::create_dir_all(this.places().data).unwrap();
            fs::copy(version.join("catalogue.sqlite"), this.catalogue()).unwrap();
        }
        this
    }

    fn places(&self) -> Places {
        Places { data: self.dir.path().join("data"), library: self.dir.path().join("files") }
    }

    fn catalogue(&self) -> PathBuf {
        self.places().data.join("catalogue.sqlite")
    }
}

fn password(project: &Project) -> Option<&'static str> {
    project.protected.then_some(PASSWORD)
}

#[test]
fn every_project_of_every_version_opens_whole_saves_and_opens_again() {
    for version in versions() {
        let computer = Computer::of(&version, false);
        let (mut library, _) = Library::open(computer.places()).unwrap();
        for sample in projects_in(&version) {
            let path = computer.places().library.join(sample.file_name().unwrap());
            let id = library.add_own_file(&path).unwrap_or_else(|e| panic!("{}: {e}", sample.display()));
            let listed = library.project(&id).unwrap();
            let opened = library.open_project(&id, password(&listed), Mode::Edit).unwrap();
            let Opened { mut project, document, repairs, .. } = opened;
            assert_eq!(repairs, None, "{}", sample.display());
            let saved = library.save(&mut project, &document, OnConflict::Stop).unwrap();
            assert!(saved.catalogue_error.is_none());
            assert_eq!(loose(&path), upgraded(loose(&sample)), "{}", sample.display());

            let id = project.id().clone();
            drop(project);
            let again = library.open_project(&id, password(&listed), Mode::Edit).unwrap();
            assert_eq!(again.document, document);
        }
    }
}

/// Every row of a table, by its key, with the names of its columns.
fn rows(conn: &Connection, table: &str) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut all = conn.prepare(&format!("SELECT * FROM {table}")).unwrap();
    let names: Vec<String> = all.column_names().map(str::to_owned).collect();
    let rows = all.query_map([], |r| {
        let fields = names.iter().enumerate().map(|(i, name)| Ok((name.clone(), r.get::<_, Sql>(i)?)));
        fields.collect::<rusqlite::Result<Vec<_>>>()
    });
    let text = |fields: Vec<(String, Sql)>| {
        let key: Vec<_> = fields.iter().take(2).map(|(_, value)| format!("{value:?}")).collect();
        (key.join(" "), fields.into_iter().map(|(name, value)| (name, format!("{value:?}"))).collect())
    };
    rows.unwrap().map(|fields| text(fields.unwrap())).collect()
}

/// What a person made. The rest is found again from the files.
const THEIRS: [&str; 11] = [
    "folders",
    "tags",
    "project_tags",
    "tasks",
    "milestones",
    "versions",
    "version_bodies",
    "drafts",
    "covers",
    "activity",
    "settings",
];

fn read_only(path: &Path) -> Connection {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap()
}

#[test]
fn the_catalogue_of_every_version_opens_with_all_it_held() {
    let mut watched = 0;
    for version in versions() {
        let at = version.display();
        let old = read_only(&version.join("catalogue.sqlite"));
        let computer = Computer::of(&version, true);
        let (mut library, state) = Library::open(computer.places()).unwrap();
        assert_eq!(state, CatalogueState::Ready, "{at}");
        for table in THEIRS {
            let (then, now) = (rows(&old, table), rows(&library.conn, table));
            for (key, fields) in then {
                for (name, value) in fields {
                    assert_eq!(now[&key].get(&name), Some(&value), "{at}: {table} {key} {name}");
                }
            }
        }

        let report = library.rescan().unwrap();
        assert!(report.left_out.is_empty() && report.problems.is_empty() && report.missing.is_empty());
        let find = |library: &Library, name: &str, trashed| {
            let all = library.projects(&ProjectFilter { trashed, ..Default::default() }).unwrap();
            all.into_iter().find(|p| p.name == name).unwrap_or_else(|| panic!("{at}: no {name}"))
        };
        find(&library, "Old depot", true);
        let office = find(&library, "Harbour office", false);
        assert!(office.pinned && office.has_draft && office.has_cover);
        assert_eq!((office.status, office.open_issues), (Status::Building, Some(3)));
        assert_eq!((office.open_tasks, office.tasks, office.tags.len()), (2, 3, 2));
        let folders = library.folders().unwrap();
        let folder = |id: &Id| folders.iter().find(|f| f.id == *id).unwrap();
        let harbour = folder(office.folder.as_ref().unwrap());
        assert_eq!((&*harbour.name, &*folder(harbour.parent.as_ref().unwrap()).name), ("Harbour", "Sites"));

        for name in ["Harbour office", "Quarry lab"] {
            let listed = find(&library, name, false);
            let opened = library.open_project(&listed.id, password(&listed), Mode::Edit).unwrap();
            assert!(!opened.history_locked, "{at}: {name}");
            assert_eq!(opened.document.project.description, "Second issue");
            assert_eq!(opened.draft.unwrap().document.project.description, "Never saved");
            let project = library.project(&listed.id).unwrap();
            assert_eq!(project.client.as_deref(), Some("Example Harbour Trust"));
            assert_eq!(project.notes.as_deref(), Some("Ring before noon.\nTake the ladder."));
            assert_eq!(project.due, Some(date!(2027 - 03 - 31)));
            assert!(library.cover(&listed.id).unwrap().unwrap().starts_with(b"\x89PNG"));
            let tasks = library.tasks(&listed.id).unwrap();
            assert_eq!(tasks.iter().map(|t| t.state).collect::<Vec<_>>(), TaskState::ALL);
            assert!(tasks.iter().all(|t| t.object.as_ref().is_some_and(|o| o.as_str() == "device-router")));
            assert!(tasks.iter().all(|t| t.notes == "Before the visit"), "{at}: nothing else is in them");
            // Since 0.6.0.
            if let Some(watch) = &tasks[0].watch {
                assert_eq!((watch.subject.code.as_str(), watch.left), ("orphaned-device", 1));
                watched += 1;
            }
            assert_eq!(library.milestones(&listed.id).unwrap()[0].title, "Handover");
            let kept = library.versions(&listed.id).unwrap();
            let agreed = kept.iter().find(|v| v.name.as_deref() == Some("Agreed")).unwrap();
            for version in &kept {
                library.load_version(&listed.id, &version.id).unwrap();
            }
            let agreed = library.load_version(&listed.id, &agreed.id).unwrap();
            assert_eq!(agreed.project.description, "Everything a design can hold");
        }
    }
    assert!(watched > 1, "a sample of the newest form has a watched task, with and without a password");
}

/// Versions before the mark let the web app's projects in, and kept its number.
#[test]
fn a_web_project_that_an_early_version_had_in_its_library_goes_on_opening() {
    let early = versions().into_iter().filter(|v| v.join("Weir pump house.nexmap").exists());
    let mut tried = 0;
    for version in early {
        tried += 1;
        let open = |library: &mut Library| {
            library.rescan().unwrap();
            let all = library.projects(&ProjectFilter::default()).unwrap();
            let id = all.into_iter().find(|p| p.name == "Weir pump house")?.id;
            Some(library.open_project(&id, None, Mode::Edit).unwrap())
        };
        let computer = Computer::of(&version, true);
        let (mut library, _) = Library::open(computer.places()).unwrap();
        assert!(open(&mut library).is_some());
        drop(library);

        // Also when the list was lost, before the project was ever saved here.
        fs::write(computer.catalogue(), "not a database at all, but long enough to be looked at").unwrap();
        let (mut library, state) = Library::open(computer.places()).unwrap();
        assert!(matches!(state, CatalogueState::Rebuilt { .. }));
        let Opened { mut project, document, .. } = open(&mut library).unwrap();
        let _ = library.save(&mut project, &document, OnConflict::Stop).unwrap();
        assert_eq!(loose(project.path())["madeWith"], "nexmap-desktop");

        // On a computer that never had it, the person is asked.
        let computer = Computer::of(&version, false);
        let (mut library, _) = Library::open(computer.places()).unwrap();
        assert!(open(&mut library).is_none());
        let path = computer.places().library.join("Weir pump house.nexmap");
        assert!(matches!(library.add_file(&path), Err(Error::UnclearOrigin { .. })));
        library.add_own_file(&path).unwrap();
        assert!(open(&mut library).is_some());
    }
    assert_eq!(tried, 2);
}

/// The changelog names every version, so none can be released and forgotten here.
#[test]
fn every_released_version_has_its_files() {
    let changelog = include_str!("../../../CHANGELOG.md");
    let released = changelog.lines().filter_map(|line| line.strip_prefix("## ")).filter(|version| {
        // Notes for the next one may be written before it is made.
        let numbers = |v: &str| v.split('.').map(|n| n.parse().unwrap_or(0)).collect::<Vec<u32>>();
        version.starts_with(|c: char| c.is_ascii_digit())
            && numbers(version) < numbers(env!("CARGO_PKG_VERSION"))
    });
    for version in released {
        assert!(
            versions().iter().any(|folder| folder.ends_with(format!("v{version}"))),
            "There are no sample files from {version}. docs/FORMAT.md says how to make them."
        );
    }
}
