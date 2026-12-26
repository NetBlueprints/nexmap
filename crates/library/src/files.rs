//! Reading and writing the user's files without ever leaving a half-written one.

use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use nexmap_model::Id;
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

use crate::{Error, Result};

/// The largest file read. A design of 5,000 devices is a few megabytes.
pub const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;

const TEMP_PREFIX: &str = ".nexmap-save-";
const TEMP_SUFFIX: &str = ".tmp";

pub(crate) type Hash = [u8; 32];

pub(crate) fn hash(bytes: &[u8]) -> Hash {
    Sha256::digest(bytes).into()
}

/// What a file looked like when it was last read or written.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stamp {
    pub hash: Hash,
    pub len: i64,
    /// Nanoseconds since 1970.
    pub mtime: i64,
}

/// Length and modification time, the cheap half of a stamp.
pub(crate) fn glance(path: &Path) -> Result<(i64, i64)> {
    let meta = fs::metadata(path).map_err(|e| Error::io("read", path, e))?;
    if !meta.is_file() {
        // Opening a pipe or device could wait forever.
        return Err(Error::BadPath(format!("{} is not a file.", path.display())));
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(Error::Limit { what: "The file size", limit: "256 MB".into() });
    }
    let since = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    Ok((meta.len() as i64, since.map_or(0, |d| d.as_nanos() as i64)))
}

pub(crate) fn read(path: &Path) -> Result<(Vec<u8>, Stamp)> {
    // Taken first: a write during the read then shows as a change next time.
    let (len, mtime) = glance(path)?;
    let mut bytes = Vec::with_capacity(len as usize);
    patiently(|| File::open(path))
        .and_then(|f| f.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| Error::io("read", path, e))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(Error::Limit { what: "The file size", limit: "256 MB".into() });
    }
    let stamp = Stamp { hash: hash(&bytes), len, mtime };
    Ok((bytes, stamp))
}

/// What must be true of the target for a write to go ahead.
#[derive(Clone, Copy)]
pub(crate) enum Expect<'a> {
    /// Nothing there yet.
    Absent,
    /// Still exactly these contents.
    Unchanged(&'a Hash),
    /// Whatever is there may go. Only for a target a person confirmed.
    Anything,
}

/// New contents, safely on disk beside the target but not yet in its place.
pub(crate) struct Staged {
    temp: NamedTempFile,
    target: PathBuf,
    hash: Hash,
    len: i64,
}

/// Whether another program has the file open at this moment, as a virus scanner, a program
/// that copies files to a cloud or another NexMap may. Windows then refuses to replace it.
/// "Access denied" can mean that too, or that this person may not: only waiting tells.
fn is_held(error: &std::io::Error) -> bool {
    const DENIED: i32 = 5;
    const SHARING: i32 = 32;
    const LOCKED: i32 = 33;
    cfg!(windows) && matches!(error.raw_os_error(), Some(DENIED | SHARING | LOCKED))
}

/// How long to wait before each new try, in milliseconds. A second and a quarter in all.
const WAITS: [u64; 7] = [10, 20, 40, 80, 160, 320, 640];

/// Does it again while another program has the file open, for as long as [`WAITS`] says.
fn patiently<T>(mut attempt: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    for wait in WAITS {
        match attempt() {
            Err(e) if is_held(&e) => std::thread::sleep(std::time::Duration::from_millis(wait)),
            done => return done,
        }
    }
    attempt()
}

/// Writes `bytes` to a temporary file in the target's own directory and syncs it.
pub(crate) fn stage(path: &Path, bytes: &[u8]) -> Result<Staged> {
    let fail = |e| Error::io("save", path, e);
    // Write through a link to the file it names, rather than replacing the link.
    let target = match dunce::canonicalize(path) {
        Ok(target) => target,
        Err(e) if e.kind() == ErrorKind::NotFound => path.to_owned(),
        Err(e) => return Err(fail(e)),
    };
    let existing = match fs::metadata(&target) {
        Ok(meta) => {
            // A rename would replace a read-only file. Respect the user's marking instead.
            let open = || OpenOptions::new().write(true).open(&target);
            // Marked as read-only it stays so, however long one waits.
            if meta.permissions().readonly() { open() } else { patiently(open) }.map_err(fail)?;
            Some(meta.permissions())
        }
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(fail(e)),
    };
    let folder = target.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut builder = tempfile::Builder::new();
    builder.prefix(TEMP_PREFIX).suffix(TEMP_SUFFIX);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // As any new file: the user's umask narrows this.
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    let mut temp = builder.tempfile_in(folder).map_err(fail)?;
    temp.write_all(bytes).map_err(fail)?;
    if let Some(permissions) = existing {
        temp.as_file().set_permissions(permissions).map_err(fail)?;
    }
    temp.as_file().sync_all().map_err(fail)?;
    Ok(Staged { temp, target, hash: hash(bytes), len: bytes.len() as i64 })
}

impl Staged {
    /// Puts the new contents in place in one step.
    pub fn commit(self, expect: Expect) -> Result<Stamp> {
        let Self { mut temp, target, hash, len } = self;
        let mut waits = WAITS.into_iter();
        loop {
            let put = match expect {
                Expect::Absent => temp.persist_noclobber(&target),
                Expect::Unchanged(old) => {
                    // As late as possible, to keep the gap before the rename small, and again
                    // after each wait: whoever had the file open may have changed it.
                    match read(&target) {
                        Ok((_, now)) if now.hash == *old => {}
                        Ok(_) => return Err(Error::Conflict { path: target }),
                        Err(e) => return Err(e),
                    }
                    temp.persist(&target)
                }
                Expect::Anything => temp.persist(&target),
            };
            match put {
                Ok(_) => break,
                Err(e) => match waits.next().filter(|_| is_held(&e.error)) {
                    Some(wait) => {
                        temp = e.file;
                        std::thread::sleep(std::time::Duration::from_millis(wait));
                    }
                    None => return Err(Error::io("save", &target, e.error)),
                },
            }
        }
        sync_folder(&target);
        // The save is done, so nothing from here on may report it as failed.
        Ok(Stamp { hash, len, mtime: glance(&target).map_or(0, |(_, mtime)| mtime) })
    }
}

/// Makes the rename itself survive a power cut. Best effort: some systems cannot.
fn sync_folder(path: &Path) {
    #[cfg(unix)]
    if let Some(folder) = path.parent()
        && let Ok(dir) = File::open(folder)
    {
        let _ = dir.sync_all();
    }
    #[cfg(not(unix))]
    let _ = path;
}

pub(crate) fn write(path: &Path, bytes: &[u8], expect: Expect) -> Result<Stamp> {
    stage(path, bytes)?.commit(expect)
}

pub(crate) fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink())
}

/// Moves a file without ever replacing another. `from` must not be a link: a link
/// may only lead somewhere from the folder it is in.
pub(crate) fn relocate(from: &Path, to: &Path) -> Result<()> {
    match fs::hard_link(from, to) {
        Ok(()) => {}
        Err(e) if matches!(e.kind(), ErrorKind::AlreadyExists | ErrorKind::NotFound) => {
            return Err(Error::io("move", to, e));
        }
        // Another disk, or one without links: copy, then remove.
        Err(_) => {
            let (bytes, before) = read(from)?;
            let after = write(to, &bytes, Expect::Absent)?;
            if after.hash != before.hash {
                return Err(Error::Conflict { path: to.to_owned() });
            }
            if let Ok(meta) = fs::metadata(from) {
                let _ = fs::set_permissions(to, meta.permissions());
            }
        }
    }
    if let Err(e) = patiently(|| fs::remove_file(from)) {
        // It stays where it was, and not in both places.
        let _ = fs::remove_file(to);
        return Err(Error::io("move", from, e));
    }
    sync_folder(to);
    Ok(())
}

pub(crate) fn is_temp(name: &str) -> bool {
    name.starts_with(TEMP_PREFIX) && name.ends_with(TEMP_SUFFIX)
}

/// Held while one window edits a project. The system lets go of it when the
/// app exits, however it exits, so a crash never leaves a project stuck.
#[derive(Debug)]
pub(crate) struct EditLock {
    file: File,
    /// The same in the folder an older NexMap uses, if there is one.
    _there: Option<File>,
}

impl Drop for EditLock {
    fn drop(&mut self) {
        // Closing the file is not enough: a program being started at this moment
        // holds a copy of it for an instant, and the lock would last as long.
        let _ = self.file.unlock();
    }
}

impl EditLock {
    pub fn take(folder: &Path, former: Option<&Path>, project: &Id) -> Result<Self> {
        // Hashed because an id from a file could hold anything, even a path.
        let name: String =
            hash(project.as_str().as_bytes())[..16].iter().map(|b| format!("{b:02x}")).collect();
        let name = name + ".lock";
        let _there = former.map_or(Ok(None), |former| crate::shared::open_there(former, &name))?;
        let path = folder.join(name);
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&path)
            .map_err(|e| Error::io("lock", &path, e))?;
        match file.try_lock() {
            Ok(()) => Ok(Self { file, _there }),
            Err(TryLockError::WouldBlock) => Err(Error::InUse),
            // A disk that cannot lock: the check for changes on disk still guards every save.
            Err(TryLockError::Error(e)) if e.kind() == ErrorKind::Unsupported => Ok(Self { file, _there }),
            Err(TryLockError::Error(e)) => Err(Error::io("lock", &path, e)),
        }
    }
}

/// A file name for a project: readable, and valid on every system.
pub(crate) fn file_stem(name: &str) -> String {
    let clean: String =
        name.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).collect();
    let words = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    // 60 characters stays under the 255 bytes a name may take.
    let short: String = words.trim_matches(['.', ' ']).chars().take(60).collect();
    let short = short.trim_end_matches(['.', ' ']).to_owned();
    let device = short.split('.').next().unwrap_or_default().trim().to_ascii_uppercase();
    let numbered = |p: &str| {
        device.strip_prefix(p).is_some_and(|n| n.len() == 1 && n.chars().all(|c| c.is_ascii_digit()))
    };
    let reserved = matches!(&*device, "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT");
    match () {
        () if short.is_empty() => "Untitled".into(),
        () if reserved => format!("{short} project"),
        () => short,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_safe_on_every_system() {
        for (name, stem) in [
            ("Head office", "Head office"),
            ("../../etc/passwd", "etc passwd"),
            ("a/b\\c:d", "a b c d"),
            ("  ...  ", "Untitled"),
            ("con", "con project"),
            ("COM1", "COM1 project"),
            ("東京", "東京"),
            ("line\nbreak\0", "line break"),
        ] {
            assert_eq!(file_stem(name), stem);
        }
        assert!(file_stem(&"京".repeat(500)).len() < 200);
    }

    #[test]
    fn a_new_file_never_replaces_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.nexmap");
        fs::write(&path, "mine").unwrap();
        assert!(matches!(write(&path, b"new", Expect::Absent), Err(Error::FileExists { .. })));
        let other = dir.path().join("b.nexmap");
        fs::write(&other, "other").unwrap();
        assert!(matches!(relocate(&other, &path), Err(Error::FileExists { .. })));
        assert_eq!(fs::read_to_string(&path).unwrap(), "mine");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    }

    /// As a virus scanner does, or a program that copies files to a cloud.
    #[cfg(windows)]
    #[test]
    fn saving_waits_for_a_program_that_has_the_file_open_for_a_moment() {
        use std::{os::windows::fs::OpenOptionsExt, thread, time::Duration};
        const READ: u32 = 1;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.nexmap");
        // Letting others read, write or do nothing with it meanwhile.
        for (shared, text) in [(READ, "one"), (READ | 2, "two"), (0, "three")] {
            fs::write(&path, "before").unwrap();
            let held = OpenOptions::new().read(true).share_mode(shared).open(&path).unwrap();
            let gone = thread::spawn(move || {
                thread::sleep(Duration::from_millis(250));
                drop(held);
            });
            write(&path, text.as_bytes(), Expect::Unchanged(&hash(b"before"))).unwrap();
            gone.join().unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }

        // What somebody else wrote while this waited is not lost.
        fs::write(&path, "before").unwrap();
        let mut held = OpenOptions::new().write(true).share_mode(READ | 2).open(&path).unwrap();
        let gone = thread::spawn(move || {
            thread::sleep(Duration::from_millis(250));
            held.write_all(b"theirs").unwrap();
        });
        let saved = write(&path, b"mine", Expect::Unchanged(&hash(b"before")));
        gone.join().unwrap();
        assert!(matches!(saved, Err(Error::Conflict { .. })), "{saved:?}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "theirs");

        // One that never lets go is told of, and nothing is left beside it.
        let _held = OpenOptions::new().read(true).share_mode(READ).open(&path).unwrap();
        assert!(write(&path, b"mine", Expect::Anything).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn saving_keeps_permissions_and_follows_links() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let (real, link) = (dir.path().join("real.nexmap"), dir.path().join("link.nexmap"));
        fs::write(&real, "old").unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
        symlink(&real, &link).unwrap();
        write(&link, b"new", Expect::Unchanged(&hash(b"old"))).unwrap();
        assert_eq!(fs::read_to_string(&real).unwrap(), "new");
        assert_eq!(fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o640);
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    }

    #[cfg(unix)]
    #[test]
    fn a_pipe_is_refused_rather_than_waited_on() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pipe.nexmap");
        assert!(std::process::Command::new("mkfifo").arg(&path).status().unwrap().success());
        assert!(matches!(read(&path), Err(Error::BadPath(_))));
    }
}
