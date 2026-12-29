//! Work done away from the interface: running an engine safely, and writing its
//! file without ever leaving half of one.

use std::{
    fs,
    io::{ErrorKind, Read, Write},
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
};

use gpui_kit::SharedString;
use nexmap_import::{ImportError, limits::MAX_INPUT_BYTES};

/// Runs work that reads untrusted data. A fault in it becomes words, not a crash.
pub fn guard<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, SharedString> {
    catch_unwind(AssertUnwindSafe(work))
        .unwrap_or_else(|_| {
            Err("Something in this design or file could not be handled. Nothing has been changed.".into())
        })
        .map_err(Into::into)
}

/// The path to write, given what the save dialog returned. The dialog may leave out
/// the ending; adding it back names a file the person was never asked about.
pub fn with_ending(path: PathBuf, file_name: &str) -> (PathBuf, bool) {
    let Some(ending) = Path::new(file_name).extension() else { return (path, false) };
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case(ending)) {
        return (path, false);
    }
    let mut name = path.into_os_string();
    name.push(".");
    name.push(ending);
    (name.into(), true)
}

/// Writes a whole file or nothing. `replace` is only for a file the system has
/// asked about.
pub fn write(path: &Path, bytes: &[u8], replace: bool) -> Result<(), String> {
    let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
    let explain = |error: std::io::Error| match error.kind() {
        ErrorKind::AlreadyExists => {
            format!(
                "There is already a file called {name} there. It has not been changed. Pick another name."
            )
        }
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => {
            format!("You do not have permission to write {name} there. Pick another folder.")
        }
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded | ErrorKind::FileTooLarge => {
            format!("There is not enough space for {name}. Nothing was written.")
        }
        ErrorKind::NotFound => "That folder is not there any more. Pick another.".to_owned(),
        _ => format!("{name} could not be written. {error}"),
    };
    // Agreeing to replace a file is not agreeing to lose a project of the web app.
    if replace && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("nexmap")) {
        nexmap_library::check_replaceable(path).map_err(|e| e.to_string())?;
    }
    // A link is followed to the file it names, rather than replaced.
    let target = if replace { dunce::canonicalize(path).map_err(explain)? } else { path.to_owned() };
    let permissions = if replace {
        // A rename would get round a read-only mark, so the mark is tried first.
        fs::OpenOptions::new().write(true).open(&target).map_err(explain)?;
        Some(fs::metadata(&target).map_err(explain)?.permissions())
    } else {
        None
    };
    let folder = target.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut builder = tempfile::Builder::new();
    builder.prefix(".nexmap-export-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        // As for any new file, narrowed by the person's own settings.
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    let mut temp = builder.tempfile_in(folder).map_err(explain)?;
    temp.write_all(bytes).map_err(explain)?;
    if let Some(permissions) = permissions {
        temp.as_file().set_permissions(permissions).map_err(explain)?;
    }
    temp.as_file().sync_all().map_err(explain)?;
    if replace { temp.persist(&target) } else { temp.persist_noclobber(&target) }
        .map_err(|e| explain(e.error))?;
    Ok(())
}

/// The folder a file is in, as a person knows it.
pub fn place_of(path: &Path) -> String {
    match known(path) {
        Some(path) => path.parent().map(|folder| folder.display().to_string()).unwrap_or_default(),
        None => "In the folder you chose.".into(),
    }
}

/// The same with the file itself, to say after "Saved".
pub fn whole_place_of(path: &Path) -> String {
    let name = || path.file_name().unwrap_or_default().to_string_lossy();
    known(path)
        .map_or_else(|| format!("{} in the folder you chose", name()), |path| path.display().to_string())
}

/// Where a file really is. A Flatpak is handed files elsewhere under a made-up path, which would
/// only puzzle. Newer systems tell where such a file is, and otherwise it is not known.
fn known(path: &Path) -> Option<PathBuf> {
    if !path.parent().is_some_and(is_made_up) {
        return Some(path.to_owned());
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStringExt as _;
        let mut place = vec![0; 4096];
        let long = rustix::fs::getxattr(path, "user.document-portal.host-path", &mut place).ok()?;
        place.truncate(long);
        place.retain(|byte| *byte != 0);
        let place = PathBuf::from(std::ffi::OsString::from_vec(place));
        place.is_absolute().then_some(place)
    }
    #[cfg(not(target_os = "linux"))]
    None
}

/// Whether a folder is one of those in which a Flatpak finds single files from elsewhere.
fn is_made_up(folder: &Path) -> bool {
    let parts: Vec<_> = folder.components().filter_map(|part| part.as_os_str().to_str()).collect();
    matches!(parts[..], ["/", "run", "flatpak", "doc", ..] | ["/", "run", "user", _, "doc", ..])
}

/// Why the system's own window for files did not open, and what to do about it.
pub fn no_dialog(error: &impl std::fmt::Display) -> String {
    let error = error.to_string();
    // Without the service, or with one that serves no files, Linux has no such window.
    let missing = cfg!(target_os = "linux")
        && ["portal", "activatable", "ServiceUnknown"].iter().any(|word| error.contains(word));
    match missing {
        true => "This computer has no window for files that NexMap can ask for. Install xdg-desktop-portal and the part of it for your desktop, such as xdg-desktop-portal-gtk, and sign in again.".into(),
        false => format!("The window for files could not be opened. {error}"),
    }
}

/// Reads a file to import. Pipes and devices are refused, as reading one could
/// wait for ever.
pub fn read(path: &Path) -> Result<Vec<u8>, String> {
    let failed = |error: std::io::Error| match error.kind() {
        ErrorKind::NotFound if crate::sandbox::hides(path) => {
            format!("{} Choose a file.", crate::sandbox::HIDDEN)
        }
        ErrorKind::NotFound => "That file is not there any more.".to_owned(),
        ErrorKind::PermissionDenied => "You do not have permission to read that file.".to_owned(),
        _ => format!("The file could not be read. {error}"),
    };
    let about = fs::metadata(path).map_err(failed)?;
    if about.is_dir() {
        return Err("That is a folder. Choose one file in it.".into());
    }
    if !about.is_file() {
        return Err("That is not an ordinary file, so it was not read.".into());
    }
    let too_large = |bytes: u64| {
        let megabytes = bytes.div_ceil(1024 * 1024) as usize;
        ImportError::TooLarge { megabytes }.to_string()
    };
    if about.len() > MAX_INPUT_BYTES as u64 {
        return Err(too_large(about.len()));
    }
    let mut bytes = Vec::with_capacity(about.len() as usize);
    // It may have grown since it was measured.
    fs::File::open(path)
        .and_then(|file| file.take(MAX_INPUT_BYTES as u64 + 1).read_to_end(&mut bytes))
        .map_err(failed)?;
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(too_large(bytes.len() as u64));
    }
    Ok(bytes)
}

/// "214 KB"
pub fn size(bytes: usize) -> String {
    match bytes {
        0..1024 => format!("{bytes} bytes"),
        1024..1_048_576 => format!("{} KB", bytes.div_ceil(1024)),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.),
    }
}

/// "1 device", "2 devices"
pub fn count(n: usize, one: &str, many: &str) -> String {
    let digits = n.to_string();
    let mut grouped = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    format!("{grouped} {}", if n == 1 { one } else { many })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn a_made_up_folder_is_not_named() {
        let of = |path: &str| place_of(Path::new(path));
        assert_eq!(of("/run/user/1000/doc/849a0419/office.png"), "In the folder you chose.");
        assert_eq!(of("/run/flatpak/doc/849a0419/office.png"), "In the folder you chose.");
        assert_eq!(of("/files/Documents/office.png"), "/files/Documents");
        let whole = |path: &str| whole_place_of(Path::new(path));
        assert_eq!(whole("/run/flatpak/doc/849a0419/office.png"), "office.png in the folder you chose");
        assert_eq!(whole("/files/Documents/office.png"), "/files/Documents/office.png");
        assert_eq!(of("/run/user/1000/other/office.png"), "/run/user/1000/other");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_missing_window_for_files_comes_with_the_way_to_get_it() {
        let why = "Portal request failed: org.freedesktop.zbus.Error: The name is not activatable";
        assert!(no_dialog(&why).contains("Install xdg-desktop-portal"));
        assert!(no_dialog(&"Out of memory").ends_with("Out of memory"));
    }

    #[test]
    fn a_new_file_never_replaces_one_nobody_was_asked_about() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("plan.csv");
        write(&path, b"first", false).unwrap();
        assert!(write(&path, b"second", false).unwrap_err().contains("already a file"));
        assert_eq!(fs::read(&path).unwrap(), b"first");
        write(&path, b"second", true).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1, "nothing is left behind");
    }

    #[test]
    fn an_export_never_replaces_a_web_project() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("plan.nexmap");
        let theirs = br#"{"schemaVersion": 8, "madeWith": "nexmap-web"}"#;
        fs::write(&path, theirs).unwrap();
        assert!(write(&path, b"mine", true).unwrap_err().contains("web app"));
        assert_eq!(fs::read(&path).unwrap(), theirs);
    }

    #[test]
    fn a_missing_ending_is_put_back_and_said() {
        assert_eq!(with_ending("a/plan".into(), "x.png"), ("a/plan.png".into(), true));
        assert_eq!(with_ending("a/plan.v2".into(), "x.png"), ("a/plan.v2.png".into(), true));
        assert_eq!(with_ending("a/plan.PNG".into(), "x.png"), ("a/plan.PNG".into(), false));
    }

    #[test]
    fn only_ordinary_files_of_a_sane_size_are_read() {
        let folder = tempfile::tempdir().unwrap();
        assert!(read(folder.path()).unwrap_err().contains("folder"));
        let big = folder.path().join("big.csv");
        fs::File::create(&big).unwrap().set_len(3 << 30).unwrap();
        assert!(read(&big).unwrap_err().contains("20 MB"));
        #[cfg(unix)]
        assert!(read(Path::new("/dev/zero")).unwrap_err().contains("ordinary"));
    }

    #[test]
    fn a_fault_becomes_words() {
        let odd: Vec<u8> = Vec::new();
        assert!(guard(|| Ok(odd[..].first().copied().map(u32::from).expect("nothing"))).is_err());
    }

    #[test]
    fn counts_and_sizes_read_well() {
        assert_eq!(count(1, "row", "rows"), "1 row");
        assert_eq!(count(12_345, "row", "rows"), "12,345 rows");
        assert_eq!(size(2_097_152), "2.0 MB");
    }
}
