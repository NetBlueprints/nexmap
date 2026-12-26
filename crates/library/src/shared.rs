//! One library for a NexMap from the installer and one from the Microsoft Store.
//!
//! NexMap from the installer has always kept its own things in `%APPDATA%\nexmap`. An app
//! from the Store must not: Windows may give it an AppData of its own, mixes the files of
//! the two as it sees fit, and deletes that AppData with the app and without a word. Two
//! catalogues mixed that way write over each other. So the app from the Store keeps
//! its things in `.nexmap` in the person's own folder, which Windows leaves alone, and once
//! that is there, NexMap from the installer uses it too.
//!
//! What was in `%APPDATA%\nexmap` until then is brought over at the next start, and again
//! whenever an older version, which knows only that place, has been used since. Nothing is
//! ever taken away from there: that version goes on working with what it had.

use std::{
    fs::{self, File, OpenOptions},
    io::ErrorKind,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use nexmap_model::Id;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

#[cfg(test)]
mod tests;

use crate::{
    CatalogueState, Error, Library, Places, Result, SetAside,
    files::{self, Expect},
    library::{PLACES_FILE, alone, create_private_folder, id, index_details, path_text},
    now,
    origin::{set_unsure, unsure},
    schema,
    seal::{store_keys, stored_keys},
    versions::unpack,
};

/// The folder both use, in the person's own.
const SHARED: &str = ".nexmap";
/// Says what was brought over last, so that it is done once.
const BROUGHT: &str = "brought-over.json";
/// For whoever finds the folder and wonders whether it can go.
const ABOUT: (&str, &str) = (
    "About this folder.txt",
    "NexMap keeps your list of projects, tasks, tags, versions, settings and unsaved work here.\r\n\
     The designs themselves are in Documents, in the folder NexMap.\r\n\r\n\
     Removing NexMap leaves this folder alone. Delete it only if you no longer want what it holds.\r\n",
);

/// Everything this computer has a place for.
#[derive(Clone, Debug)]
pub struct Home {
    pub places: Places,
    /// Where a NexMap that does not know the shared folder keeps its things.
    pub former: Option<PathBuf>,
    /// For downloads of new versions. The installer clears it away.
    pub downloads: PathBuf,
}

impl Home {
    /// This computer's usual places. `packaged` is for an app that Windows runs as a package,
    /// as it does those from the Microsoft Store.
    pub fn system(packaged: bool) -> Result<Self> {
        let places = Places::system()?;
        let person = if cfg!(windows) { dirs::home_dir() } else { None };
        Self::choose(places, person.as_deref(), packaged)
    }

    /// `person` is the person's own folder, where a shared one can be.
    fn choose(places: Places, person: Option<&Path>, packaged: bool) -> Result<Self> {
        let downloads = places.data.join("updates");
        let Some(person) = person else {
            if packaged {
                // Anything else would be lost with the app.
                return Err(Error::BadPath("This computer has no folder of your own set up.".into()));
            }
            return Ok(Self { places, former: None, downloads });
        };
        let shared = person.join(SHARED);
        if !packaged && !shared.join(schema::FILE).is_file() {
            return Ok(Self { places, former: None, downloads });
        }
        let former = Some(places.data);
        Ok(Self { places: Places { data: shared, library: places.library }, former, downloads })
    }
}

/// What bringing an older list over came to.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Brought {
    /// Projects with a password that have unsaved work in both lists. The newer is
    /// recovered. The older can only be read with that password, and stays where it was.
    pub two_drafts: Vec<String>,
}

impl Library {
    /// Opens the library, with whatever an older NexMap has kept elsewhere since.
    pub fn open_home(home: Home) -> Result<(Self, CatalogueState, Brought)> {
        let Home { places, former, .. } = home;
        let Some(former) = former else {
            return Self::open(places).map(|(library, state)| (library, state, Brought::default()));
        };
        let data = places.data.clone();
        create_private_folder(&data)?;
        // Two windows that start together do this one after the other.
        let turn = File::create(data.join("brought-over.lock")).map_err(|e| Error::io("open", &data, e))?;
        turn.lock().map_err(|e| Error::io("lock", &data, e))?;
        let is_new = !data.join(schema::FILE).exists();
        if is_new {
            let _ = files::write(&data.join(ABOUT.0), ABOUT.1.as_bytes(), Expect::Absent);
            bring_all(&former, &data)?;
        }
        let (mut library, state) = Self::open_beside(places, Some(former.clone()))?;
        if matches!(state, CatalogueState::Rebuilt { .. }) {
            // What came from there is gone again, so it can come once more.
            let _ = fs::remove_file(data.join(BROUGHT));
        }
        // Without it the library is whole, and the next start tries again.
        let brought = if is_new { None } else { library.bring_rest(&former).ok() };
        drop(turn);
        Ok((library, state, brought.unwrap_or_default()))
    }

    /// Adds what the older list has and this one does not.
    fn bring_rest(&mut self, former: &Path) -> Result<Brought> {
        let data = self.data.clone();
        let Some(theirs) = Theirs::of(former) else { return Ok(Brought::default()) };
        if theirs.is_brought(&data) {
            return Ok(Brought::default());
        }
        // Another time, if it is open.
        let Some(_held) = hold(former)? else { return Ok(Brought::default()) };
        let work = tempfile::tempdir_in(&data).map_err(|e| Error::io("write", &data, e))?;
        let copy = work.path().join(schema::FILE);
        if !take_copy(former, &copy)? {
            // Nothing can be read from it, now or later.
            theirs.note(&data)?;
            return Ok(Brought::default());
        }
        // From an older version, perhaps.
        drop(schema::open(&copy)?);
        self.conn.execute("ATTACH ?1 AS former", [path_text(&copy)?])?;
        let brought = self.merge();
        self.conn.execute_batch(
            "DETACH former; DROP TABLE IF EXISTS temp.same; DROP TABLE IF EXISTS temp.turned;",
        )?;
        let brought = brought?;
        theirs.note(&data)?;
        self.rescan()?;
        Ok(brought)
    }

    /// What is here stays as it is. A row that is only there is added, and a blank here
    /// filled in. Something deleted on one side may come back, but nothing is lost.
    fn merge(&mut self) -> Result<Brought> {
        let tx = self.write()?;
        tx.execute_batch(
            "PRAGMA defer_foreign_keys = ON;
             -- A protected project that has been unlocked there and not here: now its id is known.
             CREATE TEMP TABLE same (theirs TEXT PRIMARY KEY, ours TEXT NOT NULL);
             INSERT OR IGNORE INTO same SELECT t.id, o.id FROM former.projects t JOIN main.projects o
                 ON NOT o.known AND t.known AND o.salt = t.salt
                 WHERE t.id NOT IN (SELECT id FROM main.projects) GROUP BY o.id;
             UPDATE main.projects SET known = 1, id = (SELECT theirs FROM same WHERE ours = id)
                 WHERE id IN (SELECT ours FROM same);
             DELETE FROM same;
             -- Which of theirs is which of ours. One not unlocked yet has an id of no meaning.
             INSERT INTO same SELECT id, id FROM former.projects WHERE id IN (SELECT id FROM main.projects);
             INSERT OR IGNORE INTO same SELECT t.id, o.id FROM former.projects t JOIN main.projects o
                 ON o.salt = t.salt WHERE NOT t.known;
             INSERT OR IGNORE INTO same SELECT t.id, o.id FROM former.projects t JOIN main.projects o
                 ON o.path = t.path WHERE NOT t.known;",
        )?;
        let unsure_there: Option<String> = tx
            .query_row("SELECT value FROM former.settings WHERE key = 'unsureProjects'", [], |r| r.get(0))
            .optional()?;
        tx.execute_batch(
            "INSERT OR IGNORE INTO main.folders SELECT * FROM former.folders;
             INSERT OR IGNORE INTO main.tags SELECT * FROM former.tags;
             -- A length no file has makes the next look read it. Of two that name one file, the
             -- one here is right.
             INSERT INTO main.projects (id, known, path, name, folder_id, status, pinned, client, notes, due,
                 devices, links, racks, issues, added_at, modified_at, opened_at, trashed_at, missing,
                 protected, salt, keys, file_hash, file_len, file_mtime)
             SELECT id, known, path, name, folder_id, status, pinned, client, notes, due,
                 devices, links, racks, issues, added_at, modified_at, opened_at, trashed_at,
                 missing OR path IN (SELECT path FROM main.projects),
                 protected, salt, keys, file_hash, -1, file_mtime
             FROM former.projects WHERE id NOT IN (SELECT theirs FROM same);
             UPDATE main.projects AS o SET
                 client = coalesce(o.client, t.client), notes = coalesce(o.notes, t.notes),
                 due = coalesce(o.due, t.due), folder_id = coalesce(o.folder_id, t.folder_id),
                 pinned = max(o.pinned, t.pinned), status = iif(o.status = 'idea', t.status, o.status),
                 added_at = min(o.added_at, t.added_at)
             FROM former.projects t JOIN same ON theirs = t.id WHERE o.id = ours;
             INSERT INTO same SELECT id, id FROM former.projects WHERE id NOT IN (SELECT theirs FROM same);

             INSERT OR IGNORE INTO main.covers SELECT ours, body FROM former.covers JOIN same ON theirs = project_id;
             INSERT OR IGNORE INTO main.project_tags SELECT ours, o.id FROM former.project_tags
                 JOIN same ON theirs = project_id JOIN former.tags t ON t.id = tag_id
                 JOIN main.tags o ON o.name = t.name;
             INSERT OR IGNORE INTO main.tasks SELECT t.id, ours, title, notes, object_id, state, priority, due,
                 position, created_at, done_at FROM former.tasks t JOIN same ON theirs = project_id;
             INSERT OR IGNORE INTO main.milestones SELECT m.id, ours, title, due, done_at
                 FROM former.milestones m JOIN same ON theirs = project_id;
             INSERT INTO main.activity (project_id, at, kind, detail) SELECT ours, at, kind, detail
                 FROM former.activity JOIN same ON theirs = project_id
                 EXCEPT SELECT project_id, at, kind, detail FROM main.activity ORDER BY 2;
             INSERT OR IGNORE INTO main.versions SELECT v.id, ours, created_at, reason, name, counts, hash, size
                 FROM former.versions v JOIN same ON theirs = project_id ORDER BY v.rowid;
             INSERT OR IGNORE INTO main.version_bodies SELECT version_id, body FROM former.version_bodies
                 WHERE version_id IN (SELECT id FROM main.versions);
             INSERT OR IGNORE INTO main.settings SELECT key, value FROM former.settings
                 WHERE key != 'unsureProjects';
             -- The logo for new projects, where only the switch beside it was used here.
             UPDATE main.settings AS o SET value = json_set(o.value, '$.usual', json_extract(t.value, '$.usual'))
                 FROM former.settings t WHERE o.key = 'logo' AND t.key = 'logo'
                 AND json_valid(o.value) AND json_valid(t.value)
                 AND json_type(o.value) = 'object' AND json_type(t.value, '$.usual') = 'object'
                 AND coalesce(json_type(o.value, '$.usual'), 'null') = 'null';",
        )?;
        let all: Vec<(Id, Id)> = tx
            .prepare("SELECT theirs, ours FROM same")?
            .query_map([], |r| Ok((id(r, 0)?, id(r, 1)?)))?
            .collect::<Result<_, _>>()?;
        let unsure_there: Vec<String> =
            unsure_there.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        let unsure_here = unsure(&tx)?;
        let mut brought = Brought::default();
        for (theirs, ours) in &all {
            join_keys(&tx, theirs, ours)?;
            if let Some(name) = join_draft(&tx, theirs, ours)? {
                brought.two_drafts.push(name);
            }
            let known: bool =
                tx.query_row("SELECT known FROM projects WHERE id = ?1", [ours.as_str()], |r| r.get(0))?;
            if !known && !unsure_here.contains(ours) && unsure_there.iter().any(|id| id == theirs.as_str()) {
                set_unsure(&tx, ours, true)?;
            }
            index_details(&tx, ours)?;
        }
        in_order(&tx, "versions", "rowid", "created_at", "project_id IN (SELECT ours FROM same)")?;
        in_order(&tx, "activity", "id", "at", "true")?;
        tx.commit()?;
        Ok(brought)
    }

    /// The list an older NexMap has, if it was brought over. It is an older copy like the
    /// others kept: a project that gets a password here does not get it there.
    pub(crate) fn former_list(&self) -> Option<SetAside> {
        let former = self.former.as_deref()?;
        let theirs = Theirs::of(former)?;
        let size = theirs.sizes().iter().sum::<i64>().unsigned_abs();
        let at = fs::metadata(self.data.join(BROUGHT)).and_then(|m| m.modified()).ok();
        let at =
            at.and_then(|at| at.duration_since(UNIX_EPOCH).ok()).map_or_else(now, |d| d.as_millis() as i64);
        Some(SetAside { path: former.join(schema::FILE), at, size })
    }
}

/// Rows stay readable under whichever password's key they were kept. The newest key is last.
fn join_keys(conn: &Connection, theirs: &Id, ours: &Id) -> Result<()> {
    let text: Option<String> =
        conn.query_row("SELECT keys FROM former.projects WHERE id = ?1", [theirs.as_str()], |r| r.get(0))?;
    let mut keys: Vec<crate::vault::StoredKey> =
        text.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    if keys.is_empty() {
        return Ok(());
    }
    let here = stored_keys(conn, ours)?;
    keys.retain(|key| !here.iter().any(|h| h.is(key)));
    keys.extend(here);
    store_keys(conn, ours, &keys)
}

/// The newer unsaved work is what is recovered. The older becomes a version with a name, so
/// that it is there to go back to. Gives the project's name where a password keeps it from that.
fn join_draft(conn: &Connection, theirs: &Id, ours: &Id) -> Result<Option<String>> {
    type Draft = (i64, Vec<u8>, Vec<u8>);
    let draft = |list: &str, of: &Id| -> Result<Option<Draft>> {
        let sql = format!("SELECT saved_at, base_hash, body FROM {list}.drafts WHERE project_id = ?1");
        Ok(conn.query_row(&sql, [of.as_str()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?)
    };
    let Some(there) = draft("former", theirs)? else { return Ok(None) };
    let here = draft("main", ours)?;
    let (newest, older) = match here {
        None => (there, None),
        Some(here) if here.2 == there.2 => return Ok(None),
        Some(here) if here.0 >= there.0 => (here, Some(there)),
        Some(here) => (there, Some(here)),
    };
    conn.execute(
        "INSERT INTO main.drafts VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT DO UPDATE SET saved_at = ?2, base_hash = ?3, body = ?4",
        params![ours.as_str(), newest.0, newest.1, newest.2],
    )?;
    let Some((at, _, body)) = older else { return Ok(None) };
    let text = if crate::vault::is_sealed(&body) { None } else { unpack(&body).ok() };
    let Some(document) = text.as_ref().and_then(|text| crate::design::parse(text.as_bytes()).ok()) else {
        return Ok(Some(conn.query_row(
            "SELECT name FROM projects WHERE id = ?1",
            [ours.as_str()],
            |r| r.get(0),
        )?));
    };
    let hash: String = files::hash(text.iter().flat_map(|t| t.bytes()).collect::<Vec<_>>().as_slice())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    crate::versions::insert_plain(conn, ours, at, "Unsaved work", &document.document, &hash, &body)?;
    Ok(None)
}

/// Versions and history are listed in the order they came in, so what was added has to be
/// put where it belongs. `of` picks the rows.
fn in_order(conn: &Connection, table: &str, key: &str, at: &str, of: &str) -> Result<()> {
    conn.execute_batch(&format!(
        "DROP TABLE IF EXISTS temp.turned;
         CREATE TEMP TABLE turned (was INTEGER PRIMARY KEY, becomes INTEGER NOT NULL);
         INSERT INTO turned SELECT {key}, row_number() OVER (ORDER BY {at}, {key})
             + (SELECT max({key}) FROM main.{table}) FROM main.{table} WHERE {of};
         UPDATE main.{table} SET {key} = (SELECT becomes FROM turned WHERE was = {table}.{key}) WHERE {of};"
    ))?;
    Ok(())
}

/// The older list, by the look of its files.
#[derive(PartialEq)]
struct Theirs(Value);

impl Theirs {
    fn of(former: &Path) -> Option<Self> {
        let look = |name: &str| {
            let meta = fs::metadata(former.join(name)).ok()?;
            let at = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
            Some(json!([meta.len(), at.as_nanos() as i64]))
        };
        let list = look(schema::FILE)?;
        // After a crash the newest work is only in here.
        let log = look(&format!("{}-wal", schema::FILE)).filter(|log| log[0] != 0);
        Some(Self(json!({ "list": list, "log": log })))
    }

    fn sizes(&self) -> Vec<i64> {
        ["list", "log"].iter().filter_map(|part| self.0[part][0].as_i64()).collect()
    }

    fn is_brought(&self, data: &Path) -> bool {
        let noted =
            fs::read(data.join(BROUGHT)).ok().and_then(|text| serde_json::from_slice::<Value>(&text).ok());
        noted.is_some_and(|noted| noted == self.0)
    }

    fn note(&self, data: &Path) -> Result<()> {
        files::write(&data.join(BROUGHT), self.0.to_string().as_bytes(), Expect::Anything).map(drop)
    }
}

/// Fills a folder that has no list yet with everything the older one has.
fn bring_all(former: &Path, data: &Path) -> Result<()> {
    let Some(theirs) = Theirs::of(former) else { return Ok(()) };
    // To begin without it would look as if everything had gone.
    let _held = hold(former)?.ok_or(Error::OpenElsewhere)?;
    if let Ok(text) = fs::read(former.join(PLACES_FILE)) {
        files::write(&data.join(PLACES_FILE), &text, Expect::Anything)?;
    }
    let work = tempfile::tempdir_in(data).map_err(|e| Error::io("write", data, e))?;
    let copy = work.path().join(schema::FILE);
    let whole = take_copy(former, &copy)?;
    // First, so that stopping in between only means that it is done again.
    theirs.note(data)?;
    if whole {
        fs::rename(&copy, data.join(schema::FILE)).map_err(|e| Error::io("write", data, e))?;
    }
    Ok(())
}

/// Keeps every other NexMap from opening the older list for as long as the file is held.
/// `None` if one has it open.
fn hold(former: &Path) -> Result<Option<Option<File>>> {
    // Not made if it is missing, and only read: nothing here belongs to us.
    match File::open(former.join("catalogue.lock")) {
        Ok(lock) => Ok(alone(&lock).then_some(Some(lock))),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Some(None)),
        Err(e) => Err(Error::io("open", former, e)),
    }
}

/// A sound copy of the older list in one file, or false if it is damaged.
fn take_copy(former: &Path, to: &Path) -> Result<bool> {
    let copy = |side: &str| -> Result<bool> {
        let name = format!("{}{side}", schema::FILE);
        let from = former.join(&name);
        match fs::copy(&from, to.with_file_name(&name)) {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            Err(e) => Err(Error::io("read", from, e)),
        }
    };
    copy("")?;
    copy("-wal")?;
    match settle_copy(to) {
        Ok(()) => Ok(true),
        Err(Error::CatalogueDamaged) => Ok(false),
        Err(e) => Err(e),
    }
}

fn settle_copy(path: &Path) -> Result<()> {
    let conn = Connection::open(path)?;
    schema::check(&conn)?;
    schema::checkpoint(&conn)?;
    drop(conn);
    let file = OpenOptions::new().write(true).open(path).map_err(|e| Error::io("write", path, e))?;
    file.sync_all().map_err(|e| Error::io("write", path, e))
}

/// A project may be open in a NexMap that locks it in the older place.
pub(crate) fn open_there(former: &Path, lock: &str) -> Result<Option<File>> {
    match OpenOptions::new().read(true).open(former.join("locks").join(lock)) {
        Ok(file) => match file.try_lock() {
            Err(fs::TryLockError::WouldBlock) => Err(Error::InUse),
            _ => Ok(Some(file)),
        },
        Err(_) => Ok(None),
    }
}
