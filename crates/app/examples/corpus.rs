//! Keeps the promise that files from every released version go on opening. See
//! docs/FORMAT.md.
//!
//! `cargo run -p nexmap-app --example corpus -- write` makes sample files with the code
//! as it is now, and puts them beside those of the released versions. They go in `next`
//! while the version number is still that of the last release, and in a folder of the new
//! version once it has been raised. Commit what it writes.
//!
//! `cargo run -p nexmap-app --example corpus -- check` says whether this version has its
//! samples. The release workflow runs it. The tests open every sample there is.

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
};

use nexmap_app::settings::{PROFILE, SETTINGS, Settings};
use nexmap_library::*;
use nexmap_model::{Document, Id};
use rusqlite::Connection;
use serde_json::json;
use time::macros::date;

#[path = "../../model/tests/support/maximal.rs"]
mod maximal;

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Of the protected samples. The tests know it too.
const PASSWORD: &str = "invented for the tests";
/// What stands in for the folder the samples were made in.
const ROOT: &str = "/samples";

type Done<T = ()> = Result<T, Box<dyn Error>>;

fn main() -> Done {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../library/tests/corpus");
    let (ours, next) = (corpus.join(format!("v{VERSION}")), corpus.join("next"));
    match std::env::args().nth(1).as_deref() {
        Some("write") => {
            if next.exists() {
                fs::remove_dir_all(&next)?;
            }
            // Those of a version that has been released never change.
            let to = if ours.exists() { next } else { ours };
            write(&to)?;
            println!("Wrote {}. Run the tests, then commit it.", to.display());
            Ok(())
        }
        Some("check") => {
            for name in ["Harbour office.nexmap", "Quarry lab.nexmap", "catalogue.sqlite", "settings.json"] {
                if !ours.join(name).is_file() {
                    return Err(format!("There is no sample {name} from {VERSION}. {WRITE_THEM}").into());
                }
            }
            if next.exists() {
                return Err(format!("The samples in `next` are from before {VERSION}. {WRITE_THEM}").into());
            }
            println!("The samples from {VERSION} are there.");
            Ok(())
        }
        _ => Err("usage: corpus write | check".into()),
    }
}

const WRITE_THEM: &str = "Run `cargo run -p nexmap-app --example corpus -- write`, run the tests and \
    commit what it made. docs/FORMAT.md says why.";

/// A picture of one pixel, for a cover.
const COVER: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0,
    0, 1, 8, 6, 0, 0, 0, 0x1f, 0x15, 0xc4, 0x89,
];

/// Settings that are nothing like the usual ones.
fn settings() -> Settings {
    let stored = json!({
        "spark": "teal", "density": "compact", "text": "large", "grid": "strong", "snap": true,
        "nameSize": "large", "showAddresses": false, "showLinkNames": false, "showPorts": false,
        "linkShape": "curved", "linkArrow": "both", "minimap": false, "wheel": "zoom", "zoomSpeed": 2,
        "zoomReversed": true, "sound": false, "volume": 0.5, "motion": "less", "reduceMotion": true,
        "keys": { "canvas::Fit": "ctrl-9" },
    });
    Settings::read(Some(&stored), Some(&json!({ "look": "light", "name": "Robin" })))
}

/// Does by hand, on a library of its own, what a person would do over some weeks.
fn write(to: &Path) -> Done {
    let folder = tempfile::tempdir()?;
    let root = dunce::canonicalize(folder.path())?;
    let (data, files) = (root.join("data"), root.join("files"));
    let places = Places { data: data.clone(), library: files.clone() };
    let (mut library, _) = Library::open(places)?;
    let l = &mut library;

    let sites = l.create_folder("Sites", None)?;
    let harbour = l.create_folder("Harbour", Some(&sites))?;
    let urgent = l.create_tag("Urgent", "#e11d48")?;
    let survey = l.create_tag("Survey", "#0ea5e9")?;

    // Everything there is, open to anyone.
    let place = NewProject { folder: Some(&harbour), ..Default::default() };
    let mut rich = l.create_project(maximal::maximal("Harbour office"), &place)?;
    let id = rich.project.id().clone();
    let first = rich.document.clone();
    l.add_version(&rich.project, &first, VersionReason::Named, Some("Agreed"))?;
    let saved = edited(&first, "Second issue");
    l.add_version(&rich.project, &saved, VersionReason::BeforeImport, None)?;
    let done = l.save(&mut rich.project, &saved, OnConflict::Stop)?;
    done.catalogue_error.map_or(Ok(()), Err)?;
    organise(l, &id, &[urgent.clone(), survey])?;
    l.set_pinned(&id, true)?;
    l.set_open_issues(&id, Some(3))?;
    l.set_cover(&id, Some(COVER.to_vec()))?;
    l.save_draft(&rich.project, &edited(&saved, "Never saved"))?;
    drop(rich);

    // The same under a password.
    let place = NewProject { password: Some(PASSWORD), ..Default::default() };
    let mut sealed = l.create_project(small("Quarry lab"), &place)?;
    let id = sealed.project.id().clone();
    let first = sealed.document.clone();
    l.add_version(&sealed.project, &first, VersionReason::Named, Some("Agreed"))?;
    let saved = edited(&first, "Second issue");
    let done = l.save(&mut sealed.project, &saved, OnConflict::Stop)?;
    done.catalogue_error.map_or(Ok(()), Err)?;
    organise(l, &id, &[urgent])?;
    l.set_cover(&id, Some(COVER.to_vec()))?;
    l.save_draft(&sealed.project, &edited(&saved, "Never saved"))?;
    l.save_copy(&sealed.project, &first, &files.join("Quarry copy.nexmap"), false)?;
    drop(sealed);

    let old = l.create_project(before_13(small("Old depot")), &NewProject::default())?;
    let id = old.project.id().clone();
    drop(old);
    l.trash_project(&id)?;

    let settings = settings();
    l.set_setting(SETTINGS, &settings.write())?;
    l.set_setting(PROFILE, &json!({ "name": "Robin", "place": "office", "look": "light" }))?;
    let window = json!({ "x": 40, "y": 60, "width": 1300, "height": 850, "mode": "window", "screen": null });
    l.set_setting("window", &window)?;
    drop(library);

    fs::create_dir_all(to)?;
    for entry in fs::read_dir(&files)? {
        let path = entry?.path();
        fs::copy(&path, to.join(path.file_name().ok_or("a file without a name")?))?;
    }
    let catalogue = to.join("catalogue.sqlite");
    fs::copy(data.join("catalogue.sqlite"), &catalogue)?;
    forget_folder(&catalogue, &root)?;
    fs::write(to.join("settings.json"), settings.to_file())?;
    let rules = nexmap_plan::rules_file::write(&maximal::maximal("Harbour office"));
    fs::write(to.join("rules.nexrules"), rules)?;
    Ok(())
}

fn edited(document: &Document, description: &str) -> Document {
    let mut document = document.clone();
    document.project.description = description.to_owned();
    document
}

/// A design of a few devices.
fn small(name: &str) -> Document {
    let mut document = maximal::maximal(name);
    let few: Vec<Id> = document.devices.ids().take(3).cloned().collect();
    document.devices.retain(|d| few.contains(&d.id));
    document.links.retain(|l| few.contains(&l.source_id) && few.contains(&l.target_id));
    document
}

/// Without what came with format 13, so that there is a sample of format 12 as well.
fn before_13(mut document: Document) -> Document {
    document.floor_plans.retain(|_| false);
    document.room_outlines.retain(|_| false);
    document.spots.retain(|_| false);
    let ids = |all: Vec<&Id>| all.into_iter().cloned().collect::<Vec<Id>>();
    for id in ids(document.devices.ids().collect()) {
        document.devices.update(id.as_str(), |d| {
            (d.hostname, d.system) = (None, None);
            (d.hardware, d.pools, d.wifi) = (Vec::new(), Vec::new(), Vec::new());
            d.interfaces.iter_mut().for_each(|p| p.tagged_vlans.clear());
        });
    }
    for id in ids(document.links.ids().collect()) {
        document.links.update(id.as_str(), |l| (l.poe, l.speed_down, l.speed_up) = (None, None, None));
    }
    for id in ids(document.vlans.ids().collect()) {
        document.vlans.update(id.as_str(), |v| v.may_reach = None);
    }
    for id in ids(document.subnets.ids().collect()) {
        document.subnets.update(id.as_str(), |s| s.may_reach = None);
    }
    for id in ids(document.services.ids().collect()) {
        document.services.update(id.as_str(), |s| {
            (s.public_name, s.reach, s.through_id, s.pool_id, s.size) = (None, None, None, None, None);
        });
    }
    document
}

/// Notes, tasks and dates, in every state there is.
fn organise(l: &mut Library, project: &Id, tags: &[Id]) -> Done {
    l.set_project_tags(project, tags)?;
    let details = ProjectDetails {
        status: Status::Building,
        client: Some("Example Harbour Trust".into()),
        notes: Some("Ring before noon.\nTake the ladder.".into()),
        due: Some(date!(2027 - 03 - 31)),
    };
    l.set_details(project, &details)?;
    for (n, state) in TaskState::ALL.iter().enumerate() {
        // The first is ticked by NexMap once the design has put it right.
        let subject = Subject {
            kind: Subject::FINDING.into(),
            code: "orphaned-device".into(),
            objects: vec!["device-router".into()],
            ..Default::default()
        };
        let watch = (n == 0).then(|| Watch::new(subject, "Router has no links.", 1));
        l.add_task(
            project,
            &NewTask {
                title: format!("Task {n}"),
                notes: "Before the visit".into(),
                state: *state,
                priority: Priority::ALL.get(n + 1).copied().unwrap_or_default(),
                due: Some(date!(2027 - 02 - 01)),
                object: Some("device-router".into()),
                watch,
            },
        )?;
    }
    l.add_milestone(project, "Handover", Some(date!(2027 - 03 - 31)))?;
    Ok(())
}

/// Takes out of the catalogue where on this computer it was made. A person's name can be
/// in that.
fn forget_folder(catalogue: &Path, root: &Path) -> Done {
    let root: PathBuf = root.into();
    let root = root.to_str().ok_or("a folder with an unusual name")?;
    let db = Connection::open(catalogue)?;
    for (table, column) in [("projects", "path"), ("copies", "path"), ("activity", "detail")] {
        db.execute(&format!("UPDATE {table} SET {column} = replace({column}, ?1, ?2)"), [root, ROOT])?;
    }
    db.query_row("PRAGMA journal_mode = DELETE", [], |_| Ok(()))?;
    db.execute_batch("VACUUM")?;
    drop(db);
    let bytes = fs::read(catalogue)?;
    if bytes.windows(root.len()).any(|w| w == root.as_bytes()) {
        return Err("the catalogue still names the folder it was made in".into());
    }
    Ok(())
}
