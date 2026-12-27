//! Projects from the web app stay out, by every way in, and are never changed. Nobody is
//! shut out of a project of their own.
#![allow(clippy::unwrap_used)]

use std::{
    fs,
    path::{Path, PathBuf},
};

use nexmap_library::*;
use nexmap_model::{Document, Id};
use serde_json::{Value, json};
use tempfile::TempDir;

const PASSWORD: &str = "correct horse";

struct Computer(TempDir);

impl Computer {
    fn new() -> Self {
        let this = Self(tempfile::tempdir().unwrap());
        fs::create_dir(this.files()).unwrap();
        this
    }

    fn files(&self) -> PathBuf {
        self.0.path().join("files")
    }

    fn open(&self) -> Library {
        self.open_with_state().0
    }

    fn open_with_state(&self) -> (Library, CatalogueState) {
        Library::open(Places { data: self.0.path().join("data"), library: self.files() }).unwrap()
    }

    /// Puts a file on the computer, outside the library folder unless `name` says so.
    fn put(&self, name: &str, file: &Value) -> PathBuf {
        let path = self.0.path().join(name);
        fs::write(&path, format!("{file:#}")).unwrap();
        path
    }
}

/// A project as an app writes it, or wrote it before there was a mark.
fn file(name: &str, mark: Option<&str>, version: &str) -> Value {
    let text = nexmap_model::to_json(&Document::new(name)).unwrap();
    let mut file: Value = serde_json::from_str(&text).unwrap();
    file["project"]["id"] = name.into();
    file["appVersion"] = version.into();
    match mark {
        Some(mark) => file["madeWith"] = mark.into(),
        None => drop(file.as_object_mut().unwrap().shift_remove("madeWith")),
    }
    file
}

fn web(name: &str) -> Value {
    file(name, Some("nexmap-web"), "0.7.0")
}

/// No mark, and a number only the web app had.
fn unclear(name: &str) -> Value {
    file(name, None, "0.6.2")
}

fn mark_of(path: &Path) -> Value {
    serde_json::from_slice::<Value>(&fs::read(path).unwrap()).unwrap()["madeWith"].clone()
}

fn listed(library: &Library) -> Vec<String> {
    let mut names: Vec<_> =
        library.projects(&ProjectFilter::default()).unwrap().into_iter().map(|p| p.name).collect();
    names.sort();
    names
}

/// Under a password, with the outside marked as `mark` says.
fn sealed(computer: &Computer, inside: &Value, mark: Option<&str>) -> PathBuf {
    let helper = Computer::new();
    let mut library = helper.open();
    // Only this crate can seal, and it marks what it seals. So the inside goes in as the
    // text of a design that is then changed back.
    let plain = helper.put("plain.nexmap", inside);
    let id = library.add_own_file(&plain).unwrap();
    let Opened { mut project, document, .. } = library.open_project(&id, None, Mode::Edit).unwrap();
    let _ = library.set_password(&mut project, &document, Some(PASSWORD)).unwrap();
    let mut envelope: Value = serde_json::from_slice(&fs::read(&plain).unwrap()).unwrap();
    match mark {
        Some(mark) => envelope["madeWith"] = mark.into(),
        None => drop(envelope.as_object_mut().unwrap().shift_remove("madeWith")),
    }
    computer.put("sealed.nexmap", &envelope)
}

#[test]
fn a_marked_web_project_is_refused_by_every_way_in_and_never_changed() {
    let computer = Computer::new();
    let mut library = computer.open();
    let path = computer.put("web.nexmap", &web("Theirs"));
    let before = fs::read(&path).unwrap();
    let refused = |result: Result<()>| {
        let error = result.unwrap_err();
        assert!(matches!(error, Error::FromWeb { .. }), "{error:?}");
        let words = error.to_string();
        assert!(words.contains("web.nexmap") && words.contains("NexMap web app"), "{words}");
        assert!(words.contains("do not work with each other"), "{words}");
    };
    refused(library.add_file(&path).map(drop));
    // There is no way round a mark.
    refused(library.add_own_file(&path).map(drop));
    refused(read_file(&path, None).map(drop));
    refused(read_own_file(&path, None).map(drop));
    refused(library.read_file(&path, None).map(drop));
    refused(library.adopt_copy(&path, None).map(drop));
    // Lying in the library folder it is reported, not added.
    let inside = computer.files().join("web.nexmap");
    fs::copy(&path, &inside).unwrap();
    for _ in 0..2 {
        let report = library.rescan().unwrap();
        let [left] = report.left_out.as_slice() else { panic!("{report:?}") };
        assert!(left.path.ends_with("web.nexmap") && !left.unclear);
        assert!(report.added.is_empty() && report.problems.is_empty());
    }
    assert_eq!(listed(&library), [""; 0]);
    assert_eq!((fs::read(&path).unwrap(), fs::read(&inside).unwrap()), (before.clone(), before));
}

#[test]
fn a_web_project_of_a_newer_format_is_still_said_to_be_one() {
    let computer = Computer::new();
    let mut theirs = web("Theirs");
    theirs["schemaVersion"] = 40.into();
    let path = computer.put("web.nexmap", &theirs);
    assert!(matches!(computer.open().add_file(&path), Err(Error::FromWeb { .. })));
}

#[test]
fn a_file_without_a_mark_is_asked_about_unless_its_version_was_ours() {
    let computer = Computer::new();
    let mut library = computer.open();
    for version in ["0.1.0", "0.2.0"] {
        let path = computer.put(version, &file(version, None, version));
        library.add_file(&path).unwrap();
        read_file(&path, None).unwrap();
    }
    let path = computer.put("old.nexmap", &unclear("Old"));
    let before = fs::read(&path).unwrap();
    assert!(matches!(library.add_file(&path), Err(Error::UnclearOrigin { .. })));
    assert!(matches!(read_file(&path, None), Err(Error::UnclearOrigin { .. })));
    assert_eq!(listed(&library), ["0.1.0", "0.2.0"]);
    read_own_file(&path, None).unwrap();

    // "It is a desktop project."
    let id = library.add_own_file(&path).unwrap();
    assert_eq!(fs::read(&path).unwrap(), before, "adding is not saving");
    // From now on it is in the library, and nobody is asked again.
    library.add_file(&path).unwrap();
    library.read_file(&path, None).unwrap();
    let Opened { mut project, document, .. } = library.open_project(&id, None, Mode::Edit).unwrap();
    let _ = library.save(&mut project, &document, OnConflict::Stop).unwrap();
    assert_eq!(mark_of(&path), "nexmap-desktop");
    read_file(&path, None).unwrap();
}

#[test]
fn a_file_without_a_mark_in_the_library_folder_is_left_out_and_said_to_be_unclear() {
    let computer = Computer::new();
    let path = computer.put("files/old.nexmap", &unclear("Old"));
    let (mut library, state) = computer.open_with_state();
    assert_eq!(state, CatalogueState::New);
    let report = library.rescan().unwrap();
    assert!(report.left_out.len() == 1 && report.left_out[0].unclear, "{report:?}");
    library.add_own_file(&path).unwrap();
    assert!(library.rescan().unwrap().left_out.is_empty());

    // Found again under another name, it is still the person's own.
    fs::rename(&path, computer.files().join("moved.nexmap")).unwrap();
    let report = library.rescan().unwrap();
    assert!(report.left_out.is_empty() && report.moved.len() == 1, "{report:?}");
}

#[test]
fn a_lost_file_is_found_again_though_it_has_no_mark() {
    let computer = Computer::new();
    let mut library = computer.open();
    let path = computer.put("old.nexmap", &unclear("Old"));
    let id = library.add_own_file(&path).unwrap();
    let elsewhere = computer.0.path().join("elsewhere.nexmap");
    fs::rename(&path, &elsewhere).unwrap();
    library.rescan().unwrap();
    assert!(library.project(&id).unwrap().missing);
    assert_eq!(library.add_file(&elsewhere).unwrap(), id);
}

#[test]
fn a_rebuilt_list_shuts_nobody_out_of_their_own_folder() {
    let computer = Computer::new();
    let mut library = computer.open();
    let path = computer.put("files/old.nexmap", &unclear("Old"));
    library.add_own_file(&path).unwrap();
    drop(library);
    computer.put("files/web.nexmap", &web("Theirs"));
    let hidden = sealed(&computer, &unclear("Hidden"), None);
    fs::rename(hidden, computer.files().join("hidden.nexmap")).unwrap();
    fs::write(computer.0.path().join("data/catalogue.sqlite"), vec![0x5a; 9000]).unwrap();

    let (mut library, state) = computer.open_with_state();
    assert!(matches!(state, CatalogueState::Rebuilt { .. }));
    assert_eq!(listed(&library), ["Old", "hidden"]);
    for project in library.projects(&ProjectFilter::default()).unwrap() {
        library.open_project(&project.id, project.protected.then_some(PASSWORD), Mode::Edit).unwrap();
    }
    // What says itself that it is from the web app is as unwelcome as before.
    assert_eq!(library.rescan().unwrap().left_out.len(), 1);
}

#[test]
fn a_web_project_with_a_password_is_refused_before_it_is_asked_for() {
    let computer = Computer::new();
    let mut library = computer.open();
    let path = sealed(&computer, &unclear("Theirs"), Some("nexmap-web"));
    let before = fs::read(&path).unwrap();
    assert!(matches!(library.add_file(&path), Err(Error::FromWeb { .. })));
    assert!(matches!(read_file(&path, None), Err(Error::FromWeb { .. })));
    assert!(matches!(read_own_file(&path, Some(PASSWORD)), Err(Error::FromWeb { .. })));
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn a_mark_on_either_side_of_a_password_counts() {
    let computer = Computer::new();
    let ours = file("Ours", Some("nexmap-desktop"), "0.3.0");
    // Marked inside, by a version that had yet to learn to mark the outside.
    let path = sealed(&computer, &ours, None);
    assert!(matches!(read_file(&path, None), Err(Error::PasswordNeeded)));
    read_file(&path, Some(PASSWORD)).unwrap();
    // Every file sealed here is marked on both sides.
    let path = sealed(&computer, &ours, Some("nexmap-desktop"));
    assert_eq!(mark_of(&path), "nexmap-desktop");
}

#[test]
fn a_project_file_handed_on_under_its_password_is_marked() {
    let computer = Computer::new();
    let path = sealed(&computer, &unclear("Ours"), None);
    let bytes = marked(fs::read(&path).unwrap());
    fs::write(&path, &bytes).unwrap();
    assert_eq!(mark_of(&path), "nexmap-desktop");
    assert_eq!(read_file(&path, Some(PASSWORD)).unwrap().project.name, "Ours");
    assert_eq!(marked(bytes.clone()), bytes);
    assert_eq!(marked(b"{}".to_vec()), b"{}");
}

#[test]
fn saving_never_replaces_a_project_from_the_web_app() {
    let computer = Computer::new();
    let mut library = computer.open();
    let Opened { mut project, document, .. } =
        library.create_project(Document::new("Mine"), &NewProject::default()).unwrap();
    for theirs in [web("Theirs"), unclear("Theirs"), file("Theirs", Some("another-app"), "1.0")] {
        let path = computer.put("theirs.nexmap", &theirs);
        let before = fs::read(&path).unwrap();
        let refused = [
            library.save_to(&mut project, &document, &path, true).map(drop),
            library.save_copy(&project, &document, &path, true),
            check_replaceable(&path),
        ];
        for result in refused {
            assert!(matches!(result, Err(Error::NotReplaced { .. })), "{result:?}");
        }
        assert_eq!(fs::read(&path).unwrap(), before);
    }
    // Anything else that the person agreed to replace is replaced.
    for other in [json!({}), file("Mine too", None, "0.2.0")] {
        let path = computer.put("other.nexmap", &other);
        library.save_copy(&project, &document, &path, true).unwrap();
        assert_eq!(mark_of(&path), "nexmap-desktop");
    }
}

#[test]
fn a_known_project_opens_whatever_has_saved_it_and_no_other_does() {
    let computer = Computer::new();
    let mut library = computer.open();
    let Opened { mut project, document, .. } =
        library.create_project(Document::new("Mine"), &NewProject::default()).unwrap();
    let (id, path) = (project.id().clone(), project.path().to_owned());
    let mut theirs = web("Mine");
    theirs["project"]["id"] = id.as_str().into();
    let theirs = theirs.to_string();
    fs::write(&path, &theirs).unwrap();
    let stopped = library.save(&mut project, &document, OnConflict::Stop);
    assert!(matches!(stopped, Err(Error::Conflict { .. })), "{stopped:?}");
    drop(project);
    let report = library.rescan().unwrap();
    assert!(report.left_out.is_empty() && report.missing.is_empty(), "{report:?}");
    assert_eq!(fs::read_to_string(&path).unwrap(), theirs, "looking is not saving");
    // Known by its id, so also where it was not before.
    let moved = computer.0.path().join("moved.nexmap");
    fs::rename(&path, &moved).unwrap();
    assert_eq!(library.add_file(&moved).unwrap(), id);
    let Opened { mut project, document, .. } = library.open_project(&id, None, Mode::Edit).unwrap();
    let _ = library.save(&mut project, &document, OnConflict::Stop).unwrap();
    assert_eq!(mark_of(&moved), "nexmap-desktop");

    // Another project in the place of a known one is not that one.
    drop(project);
    let other = web("Other").to_string();
    fs::write(&moved, &other).unwrap();
    assert!(matches!(library.open_project(&id, None, Mode::Edit), Err(Error::FromWeb { .. })));
    assert_eq!(library.rescan().unwrap().left_out.len(), 1);
    assert_eq!(fs::read_to_string(&moved).unwrap(), other);
}

/// 0.2.0 kept the web app's mark when it saved, on another computer that shares the folder
/// or before a backup was made.
#[test]
fn a_known_project_saved_by_an_early_version_elsewhere_still_opens() {
    let computer = Computer::new();
    let path = computer.put("files/mine.nexmap", &file("p", Some("nexmap-desktop"), "0.3.0"));
    let mut library = computer.open();
    let mut edited = file("p", Some("nexmap-web"), "0.7.0");
    edited["project"]["name"] = "Edited elsewhere".into();
    fs::write(&path, edited.to_string()).unwrap();
    // Opened at once, or after a look through the folder.
    for look in [false, true] {
        if look {
            assert!(library.rescan().unwrap().left_out.is_empty());
        }
        let opened = library.open_project(&Id::from("p"), None, Mode::Edit).unwrap();
        assert_eq!(opened.document.project.name, "Edited elsewhere");
        assert_eq!(library.read_file(&path, None).unwrap().project.name, "Edited elsewhere");
    }
}

#[test]
fn a_known_protected_project_opens_whatever_its_outside_says() {
    let computer = Computer::new();
    let sealed = sealed(&computer, &file("p", Some("nexmap-desktop"), "0.3.0"), Some("nexmap-desktop"));
    let path = computer.files().join("mine.nexmap");
    fs::rename(sealed, &path).unwrap();
    let mut library = computer.open();
    let id = library.projects(&ProjectFilter::default()).unwrap()[0].id.clone();
    let id = library.open_project(&id, Some(PASSWORD), Mode::Edit).unwrap().project.id().clone();
    let mut envelope: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    envelope["madeWith"] = "nexmap-web".into();
    fs::write(&path, envelope.to_string()).unwrap();
    assert!(library.rescan().unwrap().left_out.is_empty());
    library.open_project(&id, Some(PASSWORD), Mode::Edit).unwrap();
}

/// A picture on another computer, which is taken out as the file opens.
fn damaged(name: &str) -> Value {
    let mut file = file(name, None, "0.2.0");
    file["objects"] = json!([{ "id": "i", "kind": "image", "x": 0, "y": 0, "width": 9, "height": 9,
        "href": "https://example.net/a.png" }]);
    file
}

#[test]
fn a_repaired_file_is_kept_as_it_was() {
    let computer = Computer::new();
    let path = computer.put("files/a.nexmap", &damaged("p"));
    let before = fs::read(&path).unwrap();
    let mut library = computer.open();
    let id = Id::from("p");
    let Opened { mut project, mut document, repairs, .. } =
        library.open_project(&id, None, Mode::Edit).unwrap();
    assert!(repairs.is_some() && originals(&computer.files()).is_empty());
    let kept = library.save(&mut project, &document, OnConflict::Stop).unwrap().original.unwrap();
    assert_eq!(kept.file_name().unwrap(), "a (before repair).nexmap-original");
    assert_eq!(fs::read(&kept).unwrap(), before);
    let said = library.activity(Some(&id), 10).unwrap();
    assert!(said.iter().any(|a| a.kind == ActivityKind::OriginalKept));
    document.project.name = "Changed".into();
    assert_eq!(library.save(&mut project, &document, OnConflict::Stop).unwrap().original, None);
    drop(project);

    // The very same file put back is not kept twice. Another damaged one is kept too.
    fs::write(&path, &before).unwrap();
    assert_eq!(library.rename_project(&id, "New", None).unwrap().as_ref(), Some(&kept));
    assert_eq!(originals(&computer.files()).len(), 1);
    let mut worse = damaged("p");
    worse["project"]["name"] = "Worse".into();
    fs::write(&path, worse.to_string()).unwrap();
    library.rename_project(&id, "New", None).unwrap();
    assert_eq!(originals(&computer.files()).len(), 2);
}

/// 0.2.0 knew no marks: it opened a marked web project, and wrote the mark back.
#[test]
fn what_an_early_version_recorded_opens_whatever_its_mark() {
    let computer = Computer::new();
    let mut library = computer.open();
    let path = computer.put("files/both.nexmap", &file("Both", None, "0.2.0"));
    let id = library.add_file(&path).unwrap();
    drop(library);
    // The file and the list as 0.2.0 would leave them.
    let path = computer.put("files/both.nexmap", &file("Both", Some("nexmap-web"), "0.7.0"));
    let hash = {
        use std::fmt::Write as _;
        let bytes = fs::read(&path).unwrap();
        sha2::Sha256::digest(&bytes).iter().fold(String::new(), |mut hex, b| {
            let _ = write!(hex, "{b:02x}");
            hex
        })
    };
    use sha2::Digest as _;
    let db = rusqlite::Connection::open(computer.0.path().join("data/catalogue.sqlite")).unwrap();
    db.execute(&format!("UPDATE projects SET file_hash = x'{hash}'"), []).unwrap();
    drop(db);

    let mut library = computer.open();
    assert!(library.rescan().unwrap().left_out.is_empty());
    let Opened { mut project, document, .. } = library.open_project(&id, None, Mode::Edit).unwrap();
    let _ = library.save(&mut project, &document, OnConflict::Stop).unwrap();
    assert_eq!(mark_of(&path), "nexmap-desktop");
}

/// A file in the format of three years ago, which this version brings up to date.
fn old_format(name: &str) -> Value {
    let mut file = file(name, None, "0.1.0");
    file["schemaVersion"] = 3.into();
    let layer = file["layers"][0]["id"].clone();
    file["objects"] = json!([{ "id": "note", "kind": "text", "x": 0, "y": 0, "width": 9, "height": 9,
        "layerId": layer, "heading": "Plan", "text": "KESTREL" }]);
    file
}

fn originals(folder: &Path) -> Vec<PathBuf> {
    let mut all: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "nexmap-original"))
        .collect();
    all.sort();
    all
}

#[test]
fn the_first_save_in_a_new_format_keeps_the_file_as_it_was() {
    let computer = Computer::new();
    let mut library = computer.open();
    let path = computer.put("files/Old.nexmap", &old_format("Old"));
    let before = fs::read(&path).unwrap();
    let id = library.add_file(&path).unwrap();
    let opened = library.open_project(&id, None, Mode::Edit).unwrap();
    assert_eq!(opened.migrated_from, Some(3));
    let (mut project, mut document) = (opened.project, opened.document);
    assert!(originals(&computer.files()).is_empty(), "opening changes nothing");

    let saved = library.save(&mut project, &document, OnConflict::Stop).unwrap();
    let kept = saved.original.unwrap();
    assert_eq!(kept.file_name().unwrap(), "Old (format 3).nexmap-original");
    assert_eq!(fs::read(&kept).unwrap(), before);
    // Once is enough, and it is not taken for a copy of the project.
    document.project.name = "Changed".into();
    assert_eq!(library.save(&mut project, &document, OnConflict::Stop).unwrap().original, None);
    let report = library.rescan().unwrap();
    assert!(report.copies.is_empty() && report.added.is_empty() && report.problems.is_empty());
    // Some systems have two ways to write the folder for temporary files.
    let found: Vec<_> = originals(&computer.files()).iter().map(|p| fs::canonicalize(p).unwrap()).collect();
    assert_eq!(found, [fs::canonicalize(&kept).unwrap()]);

    // It opens as any file does.
    assert_eq!(library.read_file(&kept, None).unwrap().project.name, "Old");
}

#[test]
fn an_original_is_kept_whatever_makes_the_change_and_never_replaces_another() {
    let computer = Computer::new();
    let mut library = computer.open();
    fs::write(computer.files().join("Old (format 3).nexmap-original"), "something else").unwrap();
    let path = computer.put("files/Old.nexmap", &old_format("Old"));
    let before = fs::read(&path).unwrap();
    let id = library.add_file(&path).unwrap();
    library.rename_project(&id, "New name", None).unwrap();
    let kept = originals(&computer.files());
    assert_eq!(kept.len(), 2);
    assert_eq!(kept[1].file_name().unwrap(), "Old (format 3).nexmap-original");
    assert_eq!(fs::read(&kept[0]).unwrap(), before);
    let said = library.activity(Some(&id), 10).unwrap();
    assert!(said.iter().any(|a| a.kind == ActivityKind::OriginalKept && a.detail.contains("(format 3) 2")));
}

#[test]
fn setting_a_first_password_does_not_leave_the_original_open_to_read() {
    let computer = Computer::new();
    let mut library = computer.open();
    let path = computer.put("files/Old.nexmap", &old_format("Old"));
    let before = fs::read_to_string(&path).unwrap();
    let id = library.add_file(&path).unwrap();
    let Opened { mut project, document, .. } = library.open_project(&id, None, Mode::Edit).unwrap();
    let kept = library.set_password(&mut project, &document, Some(PASSWORD)).unwrap().original.unwrap();
    assert!(before.contains("KESTREL") && !fs::read_to_string(&kept).unwrap().contains("KESTREL"));
    assert_eq!(read_own_file(&kept, Some(PASSWORD)).unwrap().project.name, "Old");
}

#[test]
fn a_file_from_a_later_version_is_refused_unless_it_lets_us_in() {
    let computer = Computer::new();
    let mut library = computer.open();
    let later = |least: Option<u32>| {
        let mut file = file("Later", Some("nexmap-desktop"), "9.0.0");
        file["schemaVersion"] = (nexmap_model::SCHEMA_VERSION + 1).into();
        file["sensors"] = json!([{ "id": "s" }]);
        if let Some(least) = least {
            file["minReader"] = least.into();
        }
        file
    };
    let path = computer.put("files/later.nexmap", &later(None));
    let before = fs::read(&path).unwrap();
    let error = library.add_file(&path).unwrap_err().to_string();
    assert!(error.contains("newer version of NexMap") && error.contains("Update NexMap"), "{error}");
    assert_eq!(library.rescan().unwrap().problems.len(), 1);
    assert_eq!(fs::read(&path).unwrap(), before);

    let path = computer.put("files/later.nexmap", &later(Some(8)));
    let id = library.add_file(&path).unwrap();
    let opened = library.open_project(&id, None, Mode::Edit).unwrap();
    assert_eq!((opened.newer, opened.migrated_from), (Some(nexmap_model::SCHEMA_VERSION + 1), None));
    let (mut project, mut document) = (opened.project, opened.document);
    document.project.name = "Edited".into();
    let saved = library.save(&mut project, &document, OnConflict::Stop).unwrap();
    assert_eq!(saved.original, None);
    let now: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(
        (&now["schemaVersion"], &now["minReader"]),
        (&json!(nexmap_model::SCHEMA_VERSION + 1), &json!(8))
    );
    assert_eq!(now["sensors"], json!([{ "id": "s" }]));
}
