//! One open project: opening, saving, drafts and its password.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use nexmap_model::{Document, Id, Logos, Origin, now as timestamp};
use rusqlite::{OptionalExtension, params};
use zeroize::Zeroizing;

use crate::{
    ActivityKind, Draft, DraftInfo, Error, Library, Mode, NewProject, OnConflict, Opened, Result, Saved,
    VersionReason,
    design::{self, Facts, tidy_name},
    files::{self, EditLock, Expect, Hash, Stamp},
    library::{chore_due, entry, id, index_details, log, path_text, plain_path, real_path, record, remove},
    now,
    origin::{self, Vouched, check_replaceable, set_unsure},
    seal::{settle, store_keys, stored_keys},
    vault::{Envelope, Keyring, Lock, is_protected},
    versions::{pack, unpack},
};

/// A project open in this window. Dropping it closes the project: other windows
/// can then edit it, and its keys are wiped.
pub struct OpenProject {
    pub(crate) id: Id,
    path: PathBuf,
    mode: Mode,
    ring: Arc<Keyring>,
    /// Of the file as last read or written here.
    hash: Hash,
    /// What the next save changes for good in the file as it is.
    outdated: Option<Outdated>,
    _lock: Option<EditLock>,
}

impl std::fmt::Debug for OpenProject {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenProject").field("id", &self.id).field("mode", &self.mode).finish_non_exhaustive()
    }
}

impl OpenProject {
    pub fn id(&self) -> &Id {
        &self.id
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_view_only(&self) -> bool {
        self.mode == Mode::View
    }

    pub fn is_protected(&self) -> bool {
        self.ring.file.is_some()
    }

    /// Whether this project may be changed here, with this design.
    pub(crate) fn check(&self, doc: &Document) -> Result<()> {
        if self.is_view_only() {
            return Err(Error::ViewOnly);
        }
        if doc.project.id != self.id { Err(Error::WrongProject) } else { Ok(()) }
    }
}

/// What a project is called until somebody names it.
const UNNAMED: &str = "Untitled";

/// Why saving a file as it was read does not give back the same design. The file is then
/// kept as it is: see [`keep_original`].
#[derive(Clone, Copy, Debug)]
enum Outdated {
    /// It is in this older format.
    Format(u32),
    /// Parts of it could not be used, and were changed or left out.
    Damaged,
}

/// A design read from a file, with the key that opened it.
struct Loaded {
    doc: Document,
    stamp: Stamp,
    lock: Option<Lock>,
    migrated_from: Option<u32>,
    newer: Option<u32>,
    repairs: Option<String>,
}

impl Loaded {
    fn outdated(&self) -> Option<Outdated> {
        let damaged = self.repairs.as_ref().map(|_| Outdated::Damaged);
        self.migrated_from.map(Outdated::Format).or(damaged)
    }
}

/// Refuses a file that is not from this app. `vouched` is what speaks for it.
fn load(
    path: &Path,
    vouched: Vouched,
    unlock: impl FnOnce(&Envelope) -> Result<(Zeroizing<String>, Lock)>,
) -> Result<Loaded> {
    let (bytes, stamp) = files::read(path)?;
    let (read, origin, lock) = if is_protected(&bytes) {
        let outside = origin::outside(&bytes);
        // Before anyone is asked for a password.
        let envelope = Envelope::read(&bytes);
        let salt = envelope.as_ref().ok().map(Envelope::mark);
        vouched.check_outside(outside, path, &stamp.hash, salt.as_deref())?;
        let (text, lock) = unlock(&envelope?)?;
        let read = origin::parse(text.as_bytes(), &vouched, path, &stamp.hash)?;
        // Marked on the outside is marked, but the inside may still say otherwise.
        let origin = if read.origin == Origin::Unclear { outside } else { read.origin };
        (read, origin, Some(lock))
    } else {
        let read = origin::parse(&bytes, &vouched, path, &stamp.hash)?;
        let origin = read.origin;
        (read, origin, None)
    };
    vouched.check(origin, &read.document.project.id, path)?;
    Ok(Loaded {
        repairs: read.summary(),
        migrated_from: read.migrated_from,
        newer: read.newer,
        doc: read.document,
        stamp,
        lock,
    })
}

/// Keeps a file whose contents are about to change without anyone having edited them,
/// exactly as it is, beside the project. Returns where. `seal` is for a file that is to have its first password.
fn keep_original(path: &Path, why: Outdated, bytes: &[u8], seal: Option<&Lock>) -> Result<PathBuf> {
    /// Leaves room for the rest within the 255 bytes a name may take.
    const LONGEST: usize = 180;
    let real = real_path(path)?;
    let mut stem = real.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    stem.truncate((0..=LONGEST.min(stem.len())).rev().find(|n| stem.is_char_boundary(*n)).unwrap_or(0));
    let label = match why {
        Outdated::Format(format) => format!("format {format}"),
        Outdated::Damaged => "before repair".to_owned(),
    };
    let sealed;
    let kept = match seal {
        Some(lock) => {
            // Left open, it would give away what the password is about to hide.
            sealed =
                lock.for_copy()?.protect(&Zeroizing::new(String::from_utf8_lossy(bytes).into_owned()))?;
            sealed.as_bytes()
        }
        None => bytes,
    };
    for n in 1..1000 {
        let number = if n == 1 { String::new() } else { format!(" {n}") };
        // Not a name the library looks for, or it would be taken for a copy.
        let to = real.with_file_name(format!("{stem} ({label}){number}.nexmap-original"));
        match files::write(&to, kept, Expect::Absent) {
            // Kept already, by a save that then stopped.
            Err(Error::FileExists { .. }) if files::read(&to).is_ok_and(|(there, _)| there == kept) => {
                return Ok(to);
            }
            Err(Error::FileExists { .. }) => {}
            written => return written.map(|_| to),
        }
    }
    Err(Error::FileExists { path: real.with_extension("nexmap-original") })
}

fn with_password(password: Option<&str>) -> impl FnOnce(&Envelope) -> Result<(Zeroizing<String>, Lock)> {
    move |envelope| envelope.unlock(password.ok_or(Error::PasswordNeeded)?)
}

fn contents(doc: &Document, lock: Option<&Lock>) -> Result<Vec<u8>> {
    let text = Zeroizing::new(design::write(doc)?);
    Ok(match lock {
        Some(lock) => lock.protect(&text)?.into_bytes(),
        None => text.as_bytes().to_vec(),
    })
}

/// [`keep_original`] for a file that was just read, if it needs that.
fn original_of(path: &Path, outdated: Option<Outdated>, read: &Stamp) -> Result<Option<PathBuf>> {
    let Some(why) = outdated else { return Ok(None) };
    let (bytes, now) = files::read(path)?;
    if now.hash != read.hash {
        return Err(Error::Conflict { path: path.to_owned() });
    }
    keep_original(path, why, &bytes, None).map(Some)
}

fn log_original(conn: &rusqlite::Connection, project: &Id, original: Option<&Path>) -> Result<()> {
    let Some(path) = original else { return Ok(()) };
    log(conn, project, ActivityKind::OriginalKept, &path.to_string_lossy())
}

/// What the catalogue may know about this design.
fn facts(doc: &Document, lock: Option<&Lock>) -> Option<Facts> {
    lock.is_none().then(|| Facts::of(doc))
}

fn mark(lock: Option<&Lock>) -> Option<Vec<u8>> {
    lock.map(Lock::mark)
}

/// Reads a design from any file, without adding it to a library or changing it.
/// `PasswordNeeded` and `WrongPassword` ask for a password, `UnclearOrigin` whether it
/// is a desktop project.
pub fn read_file(path: &Path, password: Option<&str>) -> Result<Document> {
    Ok(load(path, Vouched::default(), with_password(password))?.doc)
}

/// [`read_file`] for a file the person says is a desktop project.
pub fn read_own_file(path: &Path, password: Option<&str>) -> Result<Document> {
    Ok(load(path, Vouched::OURS, with_password(password))?.doc)
}

impl Library {
    /// [`read_file`], also for a file whose project the library holds.
    pub fn read_file(&self, path: &Path, password: Option<&str>) -> Result<Document> {
        Ok(load(path, Vouched { ours: false, library: Some(&self.conn) }, with_password(password))?.doc)
    }

    /// Saves a new project to a file of its own and opens it.
    ///
    /// The design gets a fresh project id if the library already has its id.
    pub fn create_project(&mut self, mut document: Document, place: &NewProject) -> Result<Opened> {
        let old = document.project.id.clone();
        let taken = match entry(&self.conn, &old) {
            Ok(_) => true,
            Err(Error::NotFound(_)) => false,
            Err(e) => return Err(e),
        };
        if taken || old.as_str().is_empty() {
            document.project.id = Id::new();
        }
        let project = document.project.id.clone();
        let edit = self.edit_lock(&project)?;
        let lock = place.password.map(Lock::new).transpose()?;
        let bytes = contents(&document, lock.as_ref())?;
        let (path, stamp) = match place.path {
            Some(path) => {
                let path = plain_path(path)?;
                let stamp = files::write(&path, &bytes, Expect::Absent)?;
                (path, stamp)
            }
            None => self.write_new(&document.project.name, &bytes)?,
        };

        let mut keys = Vec::new();
        let ring = match lock {
            Some(lock) => Keyring::open(lock, &mut keys)?.0,
            None => Keyring::default(),
        };
        let tx = self.write()?;
        let lock = ring.file.as_ref();
        record(&tx, &project, &path, &stamp, mark(lock).as_deref(), facts(&document, lock))?;
        store_keys(&tx, &project, &keys)?;
        let n = tx.execute(
            "UPDATE projects SET opened_at = ?2, folder_id = (SELECT id FROM folders WHERE id = ?3) WHERE id = ?1",
            params![project.as_str(), now(), place.folder.map(Id::as_str)],
        )?;
        debug_assert_eq!(n, 1);
        log(&tx, &project, ActivityKind::Created, "")?;
        tx.commit()?;
        let project = self.session(project, path, Mode::Edit, ring, stamp.hash, Some(edit));
        Ok(Opened {
            project,
            document,
            draft: None,
            history_locked: false,
            migrated_from: None,
            newer: None,
            repairs: None,
        })
    }

    /// Writes to the library folder under the first free name.
    fn write_new(&self, name: &str, bytes: &[u8]) -> Result<(PathBuf, Stamp)> {
        let folder = self.library_folder();
        fs::create_dir_all(folder).map_err(|e| Error::io("create", folder, e))?;
        let stem = files::file_stem(name);
        for n in 1..1000 {
            let name = if n == 1 { format!("{stem}.nexmap") } else { format!("{stem} {n}.nexmap") };
            let path = folder.join(name);
            let path = plain_path(&path)?;
            if path.exists() {
                continue;
            }
            match files::write(&path, bytes, Expect::Absent) {
                Err(Error::FileExists { .. }) => {}
                result => return Ok((path, result?)),
            }
        }
        Err(Error::FileExists { path: folder.join(format!("{stem}.nexmap")) })
    }

    fn session(
        &mut self,
        id: Id,
        path: PathBuf,
        mode: Mode,
        ring: Keyring,
        hash: Hash,
        lock: Option<EditLock>,
    ) -> OpenProject {
        let ring = Arc::new(ring);
        self.hold_keys(&id, &ring);
        OpenProject { id, path, mode, ring, hash, outdated: None, _lock: lock }
    }

    /// Opens a project. `PasswordNeeded` and `WrongPassword` ask for a password;
    /// `InUse` means another window is editing it, and `Mode::View` still works.
    ///
    /// Use the id of the returned project from then on: a protected file's own id is
    /// only learnt when it is first unlocked.
    pub fn open_project(&mut self, project: &Id, password: Option<&str>, mode: Mode) -> Result<Opened> {
        match self.try_open(project, password, mode) {
            // Moved or renamed outside the app, perhaps. Look for it once.
            Err(Error::FileMissing { .. }) => {
                self.rescan()?;
                self.try_open(project, password, mode)
            }
            result => result,
        }
    }

    fn try_open(&mut self, project: &Id, password: Option<&str>, mode: Mode) -> Result<Opened> {
        let row = entry(&self.conn, project)?;
        if row.trashed {
            return Err(Error::InTrash);
        }
        let mut loaded = load(&row.path, self.vouched(project, &row)?, with_password(password))?;
        let actual = loaded.doc.project.id.clone();
        if actual != *project && row.known {
            return Err(Error::FileMissing { path: row.path });
        }
        let edit = if mode == Mode::Edit { Some(self.edit_lock(&actual)?) } else { None };
        // The id in the file says which lock to take, so it had to be read first. Another
        // window may have saved and closed the project in between.
        if edit.is_some() && files::read(&row.path)?.1.hash != loaded.stamp.hash {
            loaded = load(&row.path, self.vouched(project, &row)?, with_password(password))?;
            if loaded.doc.project.id != actual {
                return Err(Error::Conflict { path: row.path });
            }
        }
        let outdated = loaded.outdated();
        let Loaded { doc, stamp, lock, migrated_from, newer, repairs } = loaded;
        if !row.known {
            self.claim(project, &actual, &row.path)?;
        }

        let mut keys = stored_keys(&self.conn, &actual)?;
        let ring = match lock {
            Some(lock) => Keyring::open(lock, &mut keys)?.0,
            None => Keyring::default(),
        };
        let tx = self.write()?;
        let lock = ring.file.as_ref();
        record(&tx, &actual, &row.path, &stamp, mark(lock).as_deref(), facts(&doc, lock))?;
        let history_locked = settle(&tx, &actual, &ring, keys)?;
        // Again, now that anything a removed password was hiding is readable.
        index_details(&tx, &actual)?;
        tx.execute("UPDATE projects SET opened_at = ?2 WHERE id = ?1", params![actual.as_str(), now()])?;
        log(&tx, &actual, ActivityKind::Opened, "")?;
        tx.commit()?;
        self.finish_chores();

        let mut project = self.session(actual, row.path, mode, ring, stamp.hash, edit);
        project.outdated = outdated;
        let draft = if mode == Mode::Edit { self.draft(&project, &doc)? } else { None };
        Ok(Opened { project, document: doc, draft, history_locked, migrated_from, newer, repairs })
    }

    /// Gives a protected file, now unlocked, its own id in the catalogue.
    fn claim(&mut self, placeholder: &Id, actual: &Id, path: &Path) -> Result<()> {
        let tx = self.write()?;
        match entry(&tx, actual) {
            Ok(other) if other.path != *path && other.path.exists() => {
                return Err(Error::Copy {
                    path: path.to_owned(),
                    original: other.path,
                    project: actual.clone(),
                });
            }
            // The library knows this project, but had lost its file. This is it.
            Ok(_) => remove(&tx, placeholder)?,
            Err(Error::NotFound(_)) => {
                tx.execute(
                    "UPDATE projects SET id = ?2, known = 1 WHERE id = ?1",
                    [placeholder.as_str(), actual.as_str()],
                )?;
            }
            Err(e) => return Err(e),
        }
        set_unsure(&tx, placeholder, false)?;
        Ok(tx.commit()?)
    }

    pub(crate) fn finish_chores(&mut self) {
        if chore_due(&self.conn, "scrub").unwrap_or(false) {
            // If another window is reading, the next start tries again.
            let _ = self.scrub();
        }
    }

    // ---------- saving ----------

    /// Saves the design to its file, and clears its draft.
    ///
    /// The file is replaced in one step: after a crash it holds the old design or the
    /// new one, never part of either. A file in an older format, or one that had to be
    /// repaired to open, is kept as it was, beside it: see `Saved::original`.
    pub fn save(
        &mut self,
        project: &mut OpenProject,
        document: &Document,
        on_conflict: OnConflict,
    ) -> Result<Saved> {
        project.check(document)?;
        let bytes = contents(document, project.ring.file.as_ref())?;
        let original = self.replace_file(project, &bytes, on_conflict, None)?;
        let renamed = self.name_file(project, document);
        let recorded = self
            .after_save(project, document)
            .and_then(|()| log_original(&self.conn, &project.id, original.as_deref()));
        Ok(Saved { catalogue_error: recorded.err(), old_catalogues: Vec::new(), original, renamed })
    }

    /// Gives a file that was made before its project had a name the first real one, and
    /// returns where it is now. Only for a name chosen here: a file the person named, put
    /// somewhere or protected stays, and so does one that cannot be moved.
    fn name_file(&self, project: &mut OpenProject, document: &Document) -> Option<PathBuf> {
        let stem = files::file_stem(&document.project.name);
        let named = |name: &str| tidy_name(name).is_some_and(|name| name != UNNAMED);
        if stem == UNNAMED || !named(&document.project.name) || project.is_protected() {
            return None;
        }
        let from = project.path.clone();
        let own = from.file_stem().and_then(|s| s.to_str()).is_some_and(|stem| {
            let number = stem.strip_prefix(UNNAMED).map(|rest| rest.strip_prefix(' ').unwrap_or(rest));
            number.is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
        });
        let home = self.library_folder();
        if !own || from.parent() != plain_path(home).ok().as_deref() || files::is_link(&from) {
            return None;
        }
        // A project that had a name before keeps the file it has had under that name.
        let before: String = self
            .conn
            .query_row("SELECT name FROM projects WHERE id = ?1", [project.id.as_str()], |r| r.get(0))
            .ok()?;
        if named(&before) {
            return None;
        }
        let to = (1..1000)
            .map(|n| home.join(if n == 1 { format!("{stem}.nexmap") } else { format!("{stem} {n}.nexmap") }))
            .find(|path| !path.exists())?;
        let to = plain_path(&to).ok()?;
        files::relocate(&from, &to).ok()?;
        project.path.clone_from(&to);
        Some(to)
    }

    /// Writes over the project's own file, minding changes made by anything else. `seal`
    /// is its first password. Returns where the file as it was has been kept, if it
    /// needed that.
    fn replace_file(
        &mut self,
        project: &mut OpenProject,
        bytes: &[u8],
        on_conflict: OnConflict,
        seal: Option<&Lock>,
    ) -> Result<Option<PathBuf>> {
        let (stamp, original) = self.write_over(project, bytes, on_conflict, seal)?;
        (project.hash, project.outdated) = (stamp.hash, None);
        Ok(original)
    }

    fn write_over(
        &mut self,
        project: &OpenProject,
        bytes: &[u8],
        on_conflict: OnConflict,
        seal: Option<&Lock>,
    ) -> Result<(Stamp, Option<PathBuf>)> {
        let staged = files::stage(&project.path, bytes)?;
        let first = match files::read(&project.path) {
            Ok((before, stamp)) if stamp.hash == project.hash => {
                let keep = |why| keep_original(&project.path, why, &before, seal);
                let original = project.outdated.map(keep).transpose()?;
                return Ok((staged.commit(Expect::Unchanged(&stamp.hash))?, original));
            }
            Ok(_) => Error::Conflict { path: project.path.clone() },
            Err(e) => e,
        };
        if on_conflict == OnConflict::Stop {
            return Err(first);
        }
        match first {
            Error::FileMissing { .. } => Ok((staged.commit(Expect::Absent)?, None)),
            Error::Conflict { .. } => {
                let theirs =
                    load(&project.path, Vouched { ours: true, library: Some(&self.conn) }, |envelope| {
                        let lock = project.ring.file.as_ref().filter(|l| l.salt == envelope.salt);
                        let lock = lock.ok_or(Error::PasswordNeeded)?;
                        Ok((envelope.unlock_with(lock)?, lock.clone()))
                    });
                match theirs {
                    Ok(theirs) if theirs.doc.project.id == project.id => {
                        self.add_version(project, &theirs.doc, VersionReason::BeforeOverwrite, None)?;
                        let original = match theirs.outdated() {
                            Some(why) => {
                                let (before, _) = files::read(&project.path)?;
                                Some(keep_original(&project.path, why, &before, seal)?)
                            }
                            None => None,
                        };
                        Ok((staged.commit(Expect::Unchanged(&theirs.stamp.hash))?, original))
                    }
                    // Not something that can be kept, so not something to replace.
                    _ => Err(first),
                }
            }
            e => Err(e),
        }
    }

    fn after_save(&mut self, project: &OpenProject, doc: &Document) -> Result<()> {
        let lock = project.ring.file.as_ref();
        let (_, mtime) = files::glance(&project.path)?;
        let stamp = Stamp {
            hash: project.hash,
            len: fs::metadata(&project.path).map_or(0, |m| m.len() as i64),
            mtime,
        };
        let tx = self.write()?;
        record(&tx, &project.id, &project.path, &stamp, mark(lock).as_deref(), facts(doc, lock))?;
        tx.execute("DELETE FROM drafts WHERE project_id = ?1", [project.id.as_str()])?;
        log(&tx, &project.id, ActivityKind::Saved, "")?;
        Ok(tx.commit()?)
    }

    /// Saves the open project to another file and carries on in that one. The old file
    /// stays, and is listed as a copy. With `replace`, a file already there is replaced:
    /// ask first. A file belonging to another project in the library never is, even when
    /// `path` is a link to it.
    pub fn save_to(
        &mut self,
        project: &mut OpenProject,
        document: &Document,
        path: &Path,
        replace: bool,
    ) -> Result<Saved> {
        project.check(document)?;
        let path = real_path(path)?;
        let taken = path.exists();
        if taken && path == real_path(&project.path)? {
            return self.save(project, document, OnConflict::Stop);
        }
        let expect = if replace && !(taken && self.is_of_another(&path, &project.id)?) {
            Expect::Anything
        } else {
            Expect::Absent
        };
        if replace {
            check_replaceable(&path)?;
        }
        let stamp = files::write(&path, &contents(document, project.ring.file.as_ref())?, expect)?;
        project.path = path;
        // The old file stays as it is, in the format it has.
        (project.hash, project.outdated) = (stamp.hash, None);
        Ok(Saved {
            catalogue_error: self.after_save(project, document).err(),
            old_catalogues: Vec::new(),
            original: None,
            renamed: None,
        })
    }

    /// Writes a design to another file, as a project of its own, under the open
    /// project's password if it has one. The open project carries on where it was.
    /// With `replace`, a file already there is replaced, unless the library knows it
    /// as a project.
    pub fn save_copy(
        &self,
        project: &OpenProject,
        document: &Document,
        path: &Path,
        replace: bool,
    ) -> Result<()> {
        let path = real_path(path)?;
        if path.exists() && self.is_of_another(&path, &Id::from(""))? {
            return Err(Error::BadPath(format!(
                "{} is a project in your library, so it was not replaced. Pick another name.",
                path.display()
            )));
        }
        if replace {
            check_replaceable(&path)?;
        }
        let mut copy = document.clone();
        copy.project.id = Id::new();
        // Otherwise it would be taken for the project itself.
        let lock = project.ring.file.as_ref().map(Lock::for_copy).transpose()?;
        let expect = if replace { Expect::Anything } else { Expect::Absent };
        files::write(&path, &contents(&copy, lock.as_ref())?, expect)?;
        Ok(())
    }

    /// Whether a project other than this one keeps its design in the file at `real`,
    /// by that path or through a link.
    fn is_of_another(&self, real: &Path, project: &Id) -> Result<bool> {
        let mut others = self.conn.prepare_cached("SELECT path FROM projects WHERE id != ?1")?;
        let mut rows = others.query([project.as_str()])?;
        while let Some(r) = rows.next()? {
            let other = PathBuf::from(r.get::<_, String>(0)?);
            if other == real
                || (files::is_link(&other) && dunce::canonicalize(&other).is_ok_and(|o| o == real))
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Changes the name inside a project that is not open. Its file keeps its name.
    /// Returns where the file as it was has been kept, as in `Saved::original`. Say so.
    pub fn rename_project(
        &mut self,
        project: &Id,
        name: &str,
        password: Option<&str>,
    ) -> Result<Option<PathBuf>> {
        let name = tidy_name(name).ok_or(Error::NameNeeded)?;
        let kept = name.clone();
        let edit = move |doc: &mut Document| {
            doc.project.name = kept;
            Ok(())
        };
        self.amend(project, password, (ActivityKind::Renamed, &name), edit)
    }

    /// Gives a project that is not open another logo. Returns the one it had, and where the
    /// file as it was has been kept, as in `Saved::original`. A protected project has to be
    /// opened for it, and so has one with work that was never saved: that would come back
    /// without the logo.
    pub fn set_logo(&mut self, project: &Id, logos: &Logos) -> Result<(Logos, Option<PathBuf>)> {
        let drafts: i64 = self.conn.query_row(
            "SELECT count(*) FROM drafts WHERE project_id = ?1",
            [project.as_str()],
            |r| r.get(0),
        )?;
        if drafts > 0 {
            return Err(Error::BadProject(
                "There is work in this project that was never saved. Open it to change its logo.".into(),
            ));
        }
        let mut before = Logos::default();
        let edit = |doc: &mut Document| {
            before = doc.logos();
            doc.room_for_logos(logos).map_err(|why| Error::BadProject(why.to_string()))?;
            doc.set_logos(logos);
            Ok(())
        };
        let original = self.amend(project, None, (ActivityKind::Saved, ""), edit)?;
        Ok((before, original))
    }

    /// Changes something in the file of a project that is not open, and lists it as `said`.
    fn amend(
        &mut self,
        project: &Id,
        password: Option<&str>,
        (kind, said): (ActivityKind, &str),
        edit: impl FnOnce(&mut Document) -> Result<()>,
    ) -> Result<Option<PathBuf>> {
        // Before reading, so that what is read is not about to be replaced.
        let _edit = self.edit_lock(project)?;
        let row = entry(&self.conn, project)?;
        let loaded = load(&row.path, self.vouched(project, &row)?, with_password(password))?;
        let outdated = loaded.outdated();
        let Loaded { mut doc, stamp: before, lock, .. } = loaded;
        if doc.project.id != *project {
            return Err(Error::FileMissing { path: row.path });
        }
        edit(&mut doc)?;
        doc.project.updated_at = timestamp();
        let lock = lock.as_ref();
        let bytes = contents(&doc, lock)?;
        let original = original_of(&row.path, outdated, &before)?;
        let stamp = files::write(&row.path, &bytes, Expect::Unchanged(&before.hash))?;
        let tx = self.write()?;
        record(&tx, project, &row.path, &stamp, mark(lock).as_deref(), facts(&doc, lock))?;
        // A draft was begun from the file as it was. Little differs, so it still fits.
        tx.execute(
            "UPDATE drafts SET base_hash = ?3 WHERE project_id = ?1 AND base_hash = ?2",
            params![project.as_str(), before.hash, stamp.hash],
        )?;
        log(&tx, project, kind, said)?;
        log_original(&tx, project, original.as_deref())?;
        tx.commit()?;
        Ok(original)
    }

    /// Moves or renames the file of a project that is not open. Never replaces a file.
    /// Where the project's path is a link, the file it names moves and the link goes.
    pub fn move_project_file(&mut self, project: &Id, to: &Path) -> Result<()> {
        let to = plain_path(to)?;
        let text = path_text(&to)?;
        let _edit = self.edit_lock(project)?;
        let row = entry(&self.conn, project)?;
        let from = dunce::canonicalize(&row.path).map_err(|e| Error::io("move", &row.path, e))?;
        files::relocate(&from, &to)?;
        if files::is_link(&row.path) {
            let _ = fs::remove_file(&row.path);
        }
        let stem = to.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let tx = self.write()?;
        tx.execute(
            "UPDATE projects SET path = ?2, missing = 0, name = iif(protected, ?3, name) WHERE id = ?1",
            params![project.as_str(), text, stem],
        )?;
        index_details(&tx, project)?;
        log(&tx, project, ActivityKind::Moved, text)?;
        Ok(tx.commit()?)
    }

    /// Copies a project's design to a new project of its own, under a new name.
    pub fn duplicate_project(&mut self, project: &Id, name: &str, password: Option<&str>) -> Result<Id> {
        let row = entry(&self.conn, project)?;
        let Loaded { mut doc, lock, .. } =
            load(&row.path, self.vouched(project, &row)?, with_password(password))?;
        doc.project.id = Id::new();
        doc.project.name = tidy_name(name).ok_or(Error::NameNeeded)?;
        doc.project.created_at = timestamp();
        doc.project.updated_at.clone_from(&doc.project.created_at);
        let folder = self.project(project)?.folder;
        let password = password.filter(|_| lock.is_some());
        let made = self.create_project(doc, &NewProject { folder: folder.as_ref(), path: None, password })?;
        Ok(made.project.id.clone())
    }

    /// Makes a copy found by a scan into a separate project, by giving the file a new project id
    /// and naming the project after the file, so that no two have one name.
    /// Also returns where the file as it was has been kept, as in `Saved::original`.
    pub fn adopt_copy(&mut self, path: &Path, password: Option<&str>) -> Result<(Id, Option<PathBuf>)> {
        // Through a link this could be a project's own file, which must keep its id.
        let path = &*real_path(path)?;
        let text = path_text(path)?;
        let owner: Option<(Id, bool)> = self
            .conn
            .query_row("SELECT id, known FROM projects WHERE path = ?1 AND missing = 0", [text], |r| {
                Ok((id(r, 0)?, r.get(1)?))
            })
            .optional()?;
        if matches!(owner, Some((_, true))) {
            return Err(Error::BadPath(format!("{text} is already a project of its own.")));
        }
        let vouched = Vouched { ours: false, library: Some(&self.conn) };
        let loaded = load(path, vouched, with_password(password))?;
        let outdated = loaded.outdated();
        let Loaded { mut doc, stamp: before, lock, .. } = loaded;
        let project = Id::new();
        doc.project.id = project.clone();
        if let Some(name) = path.file_stem().and_then(|stem| tidy_name(&stem.to_string_lossy())) {
            doc.project.name = self.free_name(name)?;
        }
        // A new salt too: it is how a protected file is told from its copies.
        let lock = match (lock, password) {
            (Some(_), Some(password)) => Some(Lock::renew(password)?),
            _ => None,
        };
        let lock = lock.as_ref();
        let bytes = contents(&doc, lock)?;
        let original = original_of(path, outdated, &before)?;
        let stamp = files::write(path, &bytes, Expect::Unchanged(&before.hash))?;
        let tx = self.write()?;
        if let Some((placeholder, _)) = owner {
            remove(&tx, &placeholder)?;
        }
        record(&tx, &project, path, &stamp, mark(lock).as_deref(), facts(&doc, lock))?;
        log(&tx, &project, ActivityKind::Added, "")?;
        log_original(&tx, &project, original.as_deref())?;
        tx.commit()?;
        Ok((project, original))
    }

    /// The name, or the name with the first number that no project has yet.
    fn free_name(&self, name: String) -> Result<String> {
        let taken: HashSet<String> = self
            .conn
            .prepare_cached("SELECT name FROM projects WHERE known = 1")?
            .query_map([], |row| row.get::<_, String>(0))?
            .map(|name| name.map(|name| name.to_lowercase()))
            .collect::<rusqlite::Result<_>>()?;
        let numbered = (2..).map(|n| format!("{name} {n}"));
        let free = |name: &String| !taken.contains(&name.to_lowercase());
        Ok(std::iter::once(name.clone()).chain(numbered).find(free).unwrap_or(name))
    }

    // ---------- drafts ----------

    /// Keeps unsaved work in case the app stops. Replaces the draft before it.
    pub fn save_draft(&mut self, project: &OpenProject, document: &Document) -> Result<()> {
        project.check(document)?;
        let key = project.id.as_str();
        let packed = pack(&Zeroizing::new(design::write(document)?))?;
        let body = self.sealer(&project.id)?.bytes_in("drafts.body", key, packed)?;
        self.conn.execute(
            "INSERT INTO drafts VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT DO UPDATE SET saved_at = ?2, base_hash = ?3, body = ?4",
            params![key, now(), project.hash, body],
        )?;
        Ok(())
    }

    /// Throws a project's unsaved work away. Call it when a person chooses not to save.
    pub fn discard_draft(&mut self, project: &Id) -> Result<()> {
        self.conn.execute("DELETE FROM drafts WHERE project_id = ?1", [project.as_str()])?;
        Ok(())
    }

    /// Unsaved work left by a session that ended without saving, newest first.
    /// Projects open in another window are left out.
    pub fn drafts(&self) -> Result<Vec<DraftInfo>> {
        let mut all = self.conn.prepare_cached(
            "SELECT p.id, p.name, d.saved_at FROM drafts d JOIN projects p ON p.id = d.project_id
             WHERE p.trashed_at IS NULL ORDER BY d.saved_at DESC",
        )?;
        let rows = all.query_map([], |r| {
            Ok(DraftInfo { project: id(r, 0)?, project_name: r.get(1)?, saved_at: r.get(2)? })
        })?;
        let mut list: Vec<DraftInfo> = rows.collect::<Result<_, _>>()?;
        list.retain(|d| self.edit_lock_now(&d.project).is_ok());
        Ok(list)
    }

    fn draft(&mut self, project: &OpenProject, current: &Document) -> Result<Option<Draft>> {
        let key = project.id.as_str();
        let row: Option<(i64, Vec<u8>, Vec<u8>)> = self
            .conn
            .query_row("SELECT saved_at, base_hash, body FROM drafts WHERE project_id = ?1", [key], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?;
        let Some((saved_at, base, body)) = row else { return Ok(None) };
        let packed = self.sealer(&project.id)?.bytes_out("drafts.body", key, body);
        // An unreadable draft must not stop the project itself from opening.
        let Some(document) = packed.and_then(|p| design::parse(unpack(&p).ok()?.as_bytes()).ok()) else {
            return Ok(None);
        };
        let document = document.document;
        if document == *current {
            self.discard_draft(&project.id)?;
            return Ok(None);
        }
        Ok(Some(Draft { document, saved_at, file_changed: base != project.hash }))
    }

    // ---------- password ----------

    /// Sets, changes or (with `None`) removes the password, saving the design as it is now.
    ///
    /// Notes, tasks, the cover, drafts and versions already in the catalogue follow suit.
    /// There is no recovery for a lost password: say so before calling this. Damaged
    /// catalogues kept from before do not follow: see `Saved::old_catalogues`.
    pub fn set_password(
        &mut self,
        project: &mut OpenProject,
        document: &Document,
        password: Option<&str>,
    ) -> Result<Saved> {
        project.check(document)?;
        let next = password.map(Lock::new).transpose()?;
        let mut keys = stored_keys(&self.conn, &project.id)?;
        if let Some(next) = &next {
            // If the app stops between the file and the catalogue, either password's
            // key still opens what the catalogue holds.
            project.ring.share_with(next, &mut keys)?;
            store_keys(&self.conn, &project.id, &keys)?;
        }
        let ring = project.ring.rekeyed(next, &mut keys)?;
        let bytes = contents(document, ring.file.as_ref())?;
        let first = ring.file.as_ref().filter(|_| !project.is_protected());
        let original = self.replace_file(project, &bytes, OnConflict::Stop, first)?;
        // From here the file has changed over, so nothing more is written the old way.
        project.ring = Arc::new(ring);
        self.hold_keys(&project.id.clone(), &project.ring);
        let recorded = self
            .after_password(project, document, keys)
            .and_then(|()| log_original(&self.conn, &project.id, original.as_deref()));
        let catalogue_error = recorded.err();
        self.finish_chores();
        let old_catalogues = if project.is_protected() {
            // The password is set either way, so failing to look is not failing.
            self.set_aside_catalogues().unwrap_or_default()
        } else {
            Vec::new()
        };
        Ok(Saved { catalogue_error, old_catalogues, original, renamed: None })
    }

    fn after_password(
        &mut self,
        project: &OpenProject,
        document: &Document,
        keys: Vec<crate::vault::StoredKey>,
    ) -> Result<()> {
        self.after_save(project, document)?;
        let tx = self.write()?;
        settle(&tx, &project.id, &project.ring, keys)?;
        index_details(&tx, &project.id)?;
        let kind = if project.is_protected() { ActivityKind::Protected } else { ActivityKind::Unprotected };
        log(&tx, &project.id, kind, "")?;
        Ok(tx.commit()?)
    }

    /// Opens notes, tasks and versions kept under an earlier password, when the password
    /// was changed or removed outside the app. `WrongPassword` if it opens none of them.
    pub fn unlock_history(&mut self, project: &mut OpenProject, old_password: &str) -> Result<()> {
        let keys = stored_keys(&self.conn, &project.id)?;
        let mut ring = Keyring::clone(&project.ring);
        if !ring.add_older(old_password, &keys) {
            return Err(Error::WrongPassword);
        }
        let tx = self.write()?;
        settle(&tx, &project.id, &ring, keys)?;
        index_details(&tx, &project.id)?;
        tx.commit()?;
        project.ring = Arc::new(ring);
        self.hold_keys(&project.id.clone(), &project.ring);
        Ok(())
    }
}
