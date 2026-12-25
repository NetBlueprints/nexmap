//! Seeing to it that a new version which never shows its window does not leave someone
//! with nothing that works.
//!
//! From an update until the first window has been drawn, every start is counted. A start
//! holds a lock on a small file for as long as it lives, so one that is only slow is told
//! from one that is over. After two that are over without a window, the version from
//! before is put back, or, where only the system can do that, the person is told where to
//! get it. Once a window has been drawn nothing is counted any more, and what is put back
//! has no update under way, so none of this can go round in circles.

use std::{
    fs::{self, OpenOptions, TryLockError},
    io::Write as _,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

use semver::Version;

use crate::{
    Install, REPOSITORY,
    install::{Restart, System, before, outside, put_back, read_record, version_of},
};

/// Written once a window of the new version has been drawn.
const WORKS: &str = "nexmap-works";
/// Left for the version that was put back, which tells the person.
const WENT_BACK: &str = "nexmap-went-back";
/// Written once the person has been shown where to get the version from before.
const TOLD: &str = "nexmap-did-not-open.html";
const STARTS: [&str; 2] = ["nexmap-start-1", "nexmap-start-2"];
/// Longer than any start takes. A start that still has no window by then has hung.
const HUNG: Duration = Duration::from_secs(3 * 60);

/// Whether to go on opening the app.
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    GoOn,
    /// The version from before is back in place, and this is the program to open.
    Open(PathBuf),
}

/// Call before anything else that opening a window needs. `folder` is where downloads
/// are kept.
pub fn guard(folder: &Path, version: &Version) -> bool {
    // Nearly always there is no update under way, and this is all it costs.
    let Some((to, _)) = read_record(folder) else { return false };
    if to != *version {
        return false;
    }
    match count(folder, version, &Install::here(), HUNG, &show_page) {
        Next::GoOn => false,
        Next::Open(program) => Restart::App(program).start().is_ok(),
    }
}

/// Call once a window of this version has been drawn.
pub fn drawn(folder: &Path, version: &Version) {
    if read_record(folder).is_some_and(|(to, _)| to == *version) {
        let _ = fs::write(folder.join(WORKS), version.to_string());
        forget_starts(folder);
    }
}

/// The version that did not open and was taken away again, told once.
pub fn went_back(folder: &Path) -> Option<Version> {
    let path = folder.join(WENT_BACK);
    let said = fs::read_to_string(&path).ok()?;
    let _ = fs::remove_file(path);
    Version::parse(said.trim()).ok()
}

/// Begins the counting again, for a new update.
pub(crate) fn reset(folder: &Path) {
    forget_starts(folder);
    for name in [WORKS, WENT_BACK, TOLD] {
        let _ = fs::remove_file(folder.join(name));
    }
}

fn forget_starts(folder: &Path) {
    for name in STARTS {
        let _ = fs::remove_file(folder.join(name));
    }
}

fn count(folder: &Path, version: &Version, install: &Install, hung: Duration, show: &dyn Fn(&Path)) -> Next {
    if fs::read_to_string(folder.join(WORKS)).is_ok_and(|works| works.trim() == version.to_string()) {
        return Next::GoOn;
    }
    // Locks are let go of when a process ends, however it ends.
    let mut over = Vec::new();
    for name in STARTS {
        let path = folder.join(name);
        let Ok(file) = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(&path)
        else {
            return Next::GoOn;
        };
        let begun = file.metadata().is_ok_and(|m| m.len() > 0);
        let age = file.metadata().and_then(|m| m.modified()).ok().and_then(|at| at.elapsed().ok());
        match file.try_lock() {
            Ok(()) if !begun => {
                // This start's own place. Kept open, and so locked, until the process ends.
                let _ = (&file).write_all(b"1").and_then(|()| file.sync_all());
                std::mem::forget(file);
                return Next::GoOn;
            }
            Ok(()) => over.push(file),
            // On its way, unless it has been for far too long.
            Err(TryLockError::WouldBlock) if age.is_some_and(|age| age >= hung) => {}
            Err(_) => return Next::GoOn,
        }
    }
    // A window may have been drawn since this began to look.
    if folder.join(WORKS).exists() {
        return Next::GoOn;
    }
    let before = read_record(folder).and_then(|(_, from)| from);
    if let Some(program) = go_back(install, version) {
        let _ = fs::write(folder.join(WENT_BACK), version.to_string());
        let _ = fs::remove_file(folder.join(crate::install::RECORD));
        drop(over);
        forget_starts(folder);
        return Next::Open(program);
    }
    let page = folder.join(TOLD);
    if !page.exists() && fs::write(&page, words(version, before.as_ref())).is_ok() {
        eprintln!("nexmap: version {version} did not open twice. See {}", page.display());
        show(&page);
    }
    Next::GoOn
}

/// Puts the version from before back, if it is there and works. Gives what to open.
fn go_back(install: &Install, version: &Version) -> Option<PathBuf> {
    let (place, program) = match install {
        Install::AppImage(image) => (image, PathBuf::new()),
        Install::MacApp { bundle, hidden: false } => (bundle, PathBuf::from("Contents/MacOS/nexmap")),
        _ => return None,
    };
    let inside = |place: &Path| if program == Path::new("") { place.into() } else { place.join(&program) };
    let kept = before(place);
    // It has to be the older one, and to run, or there is nothing to gain.
    if version_of(&inside(&kept))? >= *version {
        return None;
    }
    put_back(place, &kept).ok()?;
    Some(inside(place))
}

/// What someone reads when neither version is there to tell them.
fn words(version: &Version, before: Option<&Version>) -> String {
    let (link, name) = match before {
        Some(before) => (format!("{REPOSITORY}/releases/tag/v{before}"), format!("version {before}")),
        None => (format!("{REPOSITORY}/releases"), "an earlier version".into()),
    };
    format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>NexMap did not open</title>\
         <body style=\"font:16px/1.6 system-ui,sans-serif;max-width:34em;margin:4em auto;padding:0 1em\">\
         <h1>NexMap did not open</h1><p>NexMap {version} was installed, but twice it has not shown its \
         window. Your projects are safe and as you left them.</p>\
         <p><a href=\"{link}\">Get {name}</a> and install it over this one. If you can, \
         <a href=\"{REPOSITORY}/issues/new/choose\">tell us what happened</a>.</p></body></html>\n"
    )
}

/// Opens the page in whatever shows pages here.
fn show_page(page: &Path) {
    let program = match System::here() {
        System::Linux => "/usr/bin/xdg-open",
        System::Mac => "/usr/bin/open",
        System::Windows => "explorer.exe",
    };
    let mut command = Command::new(program);
    command.arg(page).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    outside(&mut command);
    let _ = command.spawn();
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::install::write_record;

    fn new() -> Version {
        Version::new(1, 1, 0)
    }

    /// An update from 1.0.0 to 1.1.0 is under way.
    fn under_way() -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        write_record(folder.path(), &new(), &Version::new(1, 0, 0)).unwrap();
        folder
    }

    /// A start that is over and showed nothing.
    fn failed(folder: &Path, name: &str) {
        fs::write(folder.join(name), "1").unwrap();
    }

    fn told(folder: &Path, install: &Install, hung: Duration) -> (Next, usize) {
        let shown = Cell::new(0);
        let next = count(folder, &new(), install, hung, &|_| shown.set(shown.get() + 1));
        (next, shown.get())
    }

    #[test]
    fn slow_starts_are_not_failed_ones() {
        let folder = under_way();
        // Three presses on the icon before the first window is there.
        for _ in 0..3 {
            assert_eq!(told(folder.path(), &Install::Archive, HUNG), (Next::GoOn, 0));
        }
        // One that hangs counts in the end, and so does a second.
        assert_eq!(told(folder.path(), &Install::Archive, Duration::ZERO), (Next::GoOn, 0));
        assert_eq!(told(folder.path(), &Install::Archive, Duration::ZERO), (Next::GoOn, 1));
    }

    #[test]
    fn a_window_ends_the_counting_for_good() {
        let folder = under_way();
        failed(folder.path(), STARTS[0]);
        drawn(folder.path(), &new());
        assert!(!folder.path().join(STARTS[0]).exists());
        for name in STARTS {
            failed(folder.path(), name);
        }
        assert_eq!(told(folder.path(), &Install::Archive, HUNG), (Next::GoOn, 0));
        // Until there is another update.
        reset(folder.path());
        for name in STARTS {
            failed(folder.path(), name);
        }
        assert_eq!(told(folder.path(), &Install::Archive, HUNG).1, 1);
    }

    #[test]
    fn where_nothing_can_be_put_back_the_person_is_told_once() {
        let folder = under_way();
        for name in STARTS {
            failed(folder.path(), name);
        }
        for shown in [1, 0, 0] {
            assert_eq!(told(folder.path(), &Install::Archive, HUNG), (Next::GoOn, shown));
        }
        let page = fs::read_to_string(folder.path().join(TOLD)).unwrap();
        assert!(page.contains("/releases/tag/v1.0.0\"") && page.contains("1.1.0"));
    }

    #[test]
    fn nothing_is_counted_without_an_update() {
        let folder = tempfile::tempdir().unwrap();
        assert!(!guard(folder.path(), &new()));
        write_record(folder.path(), &Version::new(2, 0, 0), &new()).unwrap();
        assert!(!guard(folder.path(), &new()), "that is about another version");
        drawn(folder.path(), &new());
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    mod files {
        use std::os::unix::fs::PermissionsExt as _;

        use super::*;

        fn script(path: &Path, version: &str) {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, format!("#!/bin/sh\necho 'NexMap {version}'\n")).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }

        #[test]
        fn the_old_version_comes_back_after_two_failed_starts() {
            let place = tempfile::tempdir().unwrap();
            let image = place.path().join("NexMap.AppImage");
            let bundle = place.path().join("NexMap.app");
            let inside = bundle.join("Contents/MacOS/nexmap");
            for (install, new_one, old_one) in [
                (Install::AppImage(image.clone()), image.clone(), before(&image)),
                (
                    Install::MacApp { bundle: bundle.clone(), hidden: false },
                    inside,
                    before(&bundle).join("Contents/MacOS/nexmap"),
                ),
            ] {
                let folder = under_way();
                script(&new_one, "1.1.0");
                script(&old_one, "1.0.0");
                failed(folder.path(), STARTS[0]);
                // The second start itself goes ahead.
                assert_eq!(told(folder.path(), &install, HUNG), (Next::GoOn, 0));
                assert_eq!(version_of(&new_one), Some(new()));
                failed(folder.path(), STARTS[1]);
                let folder = {
                    // That process has ended.
                    let after = under_way();
                    STARTS.iter().for_each(|name| failed(after.path(), name));
                    after
                };
                assert_eq!(told(folder.path(), &install, HUNG), (Next::Open(new_one.clone()), 0));
                assert_eq!(version_of(&new_one), Some(Version::new(1, 0, 0)));
                assert!(!old_one.exists(), "there is one copy again");
                // The old one starts afresh, and says what happened once.
                assert!(!guard(folder.path(), &Version::new(1, 0, 0)));
                assert_eq!(went_back(folder.path()), Some(new()));
                assert_eq!(went_back(folder.path()), None);
                assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
            }
        }

        #[test]
        fn what_was_kept_must_be_older_and_work() {
            let place = tempfile::tempdir().unwrap();
            let image = place.path().join("NexMap.AppImage");
            let install = Install::AppImage(image.clone());
            for kept in ["1.1.0", "2.0.0", "broken", "' ; exit 1; '"] {
                let folder = under_way();
                script(&image, "1.1.0");
                script(&before(&image), kept);
                STARTS.iter().for_each(|name| failed(folder.path(), name));
                assert_eq!(told(folder.path(), &install, HUNG), (Next::GoOn, 1), "{kept}");
                assert_eq!(version_of(&image), Some(new()));
            }
        }
    }
}
