//! Copies of a protected version, as files of their own.
#![allow(clippy::unwrap_used)]
use nexmap_library::*;
use nexmap_model::Document;
use std::fs;

fn setup(dir: &std::path::Path, password: Option<&str>) -> (Library, Opened, std::path::PathBuf) {
    let places = Places { data: dir.join("data"), library: dir.join("files") };
    let (mut l, _) = Library::open(places).unwrap();
    let o = l.create_project(Document::new("Vault"), &NewProject { password, ..Default::default() }).unwrap();
    let mut old = o.document.clone();
    old.project.name = "Earlier".into();
    let copy = dir.join("copy.nexmap");
    l.save_copy(&o.project, &old, &copy, false).unwrap();
    (l, o, copy)
}

#[test]
fn a_copy_without_a_password_opens_as_a_project_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let (mut l, _o, copy) = setup(dir.path(), None);
    let id = l.add_file(&copy).unwrap();
    assert_eq!(l.open_project(&id, None, Mode::Edit).unwrap().document.project.name, "Earlier");
}

#[test]
fn a_copy_of_a_protected_version_opens_as_a_project_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let (mut l, _o, copy) = setup(dir.path(), Some("correct horse"));
    let id = l.add_file(&copy).unwrap();
    assert_eq!(
        l.open_project(&id, Some("correct horse"), Mode::Edit).unwrap().document.project.name,
        "Earlier"
    );
}

#[test]
fn a_copy_never_takes_the_place_of_a_protected_project_whose_file_is_away() {
    let dir = tempfile::tempdir().unwrap();
    let (mut l, o, copy) = setup(dir.path(), Some("correct horse"));
    let (id, path) = (o.project.id().clone(), o.project.path().to_owned());
    drop(o);
    fs::rename(&copy, dir.path().join("files/copy.nexmap")).unwrap();
    // The drive is away for a moment.
    fs::rename(&path, dir.path().join("away")).unwrap();
    l.rescan().unwrap();
    fs::rename(dir.path().join("away"), &path).unwrap();
    l.rescan().unwrap();
    let opened = l
        .open_project(&id, Some("correct horse"), Mode::Edit)
        .map(|o| o.document.project.name)
        .map_err(|e| e.to_string());
    assert_eq!(opened.as_deref(), Ok("Vault"));
}
