//! Letting in projects of ours, and nothing from the web app.
//!
//! A file says itself where it is from, if it is new enough. One that does not is
//! looked at more closely: see [`Origin::Unclear`]. A file that is turned away is
//! never changed.

use std::path::Path;

use nexmap_model::{Id, Loaded, Origin};
use rusqlite::{Connection, OptionalExtension, params};

use crate::{
    Error, Library, Result, design,
    files::{self, Hash},
    library::{Entry, entry},
    vault::is_protected,
};

/// The setting that lists the protected projects in the library whose origin nobody
/// can tell until they are unlocked.
const UNSURE: &str = "unsureProjects";

/// What speaks for a file, apart from the file itself.
#[derive(Clone, Copy, Default)]
pub(crate) struct Vouched<'a> {
    /// The person says that it is a desktop project, or there is no doubt of it. Lets in a file without a mark, but never one with another app's.
    pub ours: bool,
    /// Lets in a file if this library holds its project, whatever it is marked as.
    /// Versions before the mark did not look for one, and kept another app's when they
    /// saved. They may still do so on another computer that shares the folder, and a
    /// backup may hold what they saved, so a known project can carry it at any time.
    pub library: Option<&'a Connection>,
}

impl Vouched<'_> {
    pub const OURS: Self = Self { ours: true, library: None };

    /// Before the project's id can be read, as in front of a password. The file of a known
    /// project gets past here, and [`Self::check`] then sees whether it is that project.
    pub fn check_outside(&self, origin: Origin, path: &Path, hash: &Hash, salt: Option<&[u8]>) -> Result<()> {
        if !origin.is_foreign() {
            return Ok(());
        }
        let is_known = match self.library {
            None => false,
            Some(conn) => conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM projects WHERE known AND (file_hash = ?1 OR salt = ?2 OR path = ?3))",
                params![hash, salt, path.to_str()],
                |r| r.get(0),
            )?,
        };
        if is_known { Ok(()) } else { Err(refusal(origin, path)) }
    }

    pub fn check(&self, origin: Origin, project: &Id, path: &Path) -> Result<()> {
        if origin == Origin::Desktop || (origin == Origin::Unclear && self.ours) {
            return Ok(());
        }
        let row = match self.library.map(|conn| entry(conn, project)) {
            None | Some(Err(Error::NotFound(_))) => None,
            Some(found) => Some(found?),
        };
        match row {
            Some(row) if row.known || origin == Origin::Unclear => Ok(()),
            _ => Err(refusal(origin, path)),
        }
    }
}

/// Why a file that is not known to be ours stays out.
fn refusal(origin: Origin, path: &Path) -> Error {
    let path = path.to_owned();
    match origin {
        Origin::Web => Error::FromWeb { path },
        Origin::Elsewhere => Error::FromElsewhere { path },
        Origin::Desktop | Origin::Unclear => Error::UnclearOrigin { path },
    }
}

/// Reads the design in a file or an unlocked envelope. A damaged or newer one from
/// another app is said to be from there, which is of more use to a person.
pub(crate) fn parse(bytes: &[u8], vouched: &Vouched, path: &Path, hash: &Hash) -> Result<Loaded> {
    design::parse(bytes).map_err(|error| {
        let origin = Origin::glance(bytes).unwrap_or(Origin::Desktop);
        vouched.check_outside(origin, path, hash, None).err().unwrap_or(error)
    })
}

/// What the outside of a protected file says.
pub(crate) fn outside(bytes: &[u8]) -> Origin {
    Origin::glance(bytes).unwrap_or(Origin::Unclear)
}

/// Refuses if the file at `path` is a project from another app, so that saving never
/// replaces one. A person may not know that the file they picked is one.
pub fn check_replaceable(path: &Path) -> Result<()> {
    // One that cannot be read is for the writing to complain about.
    let Ok((bytes, _)) = files::read(path) else { return Ok(()) };
    let is_foreign = match Origin::glance(&bytes) {
        // An earlier version here wrote no mark outside a password.
        Some(Origin::Unclear) => !is_protected(&bytes),
        Some(origin) => origin.is_foreign(),
        None => false,
    };
    if is_foreign { Err(Error::NotReplaced { path: path.to_owned() }) } else { Ok(()) }
}

impl Library {
    /// The person says that this project, turned away with `Error::UnclearOrigin`, was
    /// saved with an early desktop version. It opens from now on.
    pub fn vouch_for(&mut self, project: &Id) -> Result<()> {
        set_unsure(&self.conn, project, false)
    }

    /// For the file of a project in the library.
    pub(crate) fn vouched(&self, project: &Id, row: &Entry) -> Result<Vouched<'_>> {
        let ours = row.known || !unsure(&self.conn)?.contains(project);
        Ok(Vouched { ours, library: Some(&self.conn) })
    }
}

pub(crate) fn unsure(conn: &Connection) -> Result<Vec<Id>> {
    let text: Option<String> =
        conn.query_row("SELECT value FROM settings WHERE key = ?1", [UNSURE], |r| r.get(0)).optional()?;
    let list: Vec<String> = text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    Ok(list.into_iter().map(Id::from).collect())
}

/// Remembers, or forgets, that a protected project may be from the web app.
pub(crate) fn set_unsure(conn: &Connection, project: &Id, on: bool) -> Result<()> {
    let mut list = unsure(conn)?;
    if list.contains(project) == on {
        return Ok(());
    }
    list.retain(|id| id != project);
    list.extend(on.then(|| project.clone()));
    let text = serde_json::Value::from_iter(list.iter().map(Id::as_str)).to_string();
    conn.execute(
        "INSERT INTO settings VALUES (?1, ?2) ON CONFLICT DO UPDATE SET value = ?2",
        params![UNSURE, text],
    )?;
    Ok(())
}
