//! The catalogue database: opening it, bringing it up to date, and starting
//! again when it is damaged.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use rusqlite::{Connection, TransactionBehavior};

use crate::{Error, Result, SetAside, now};

pub(crate) const FILE: &str = "catalogue.sqlite";

/// Each step takes the catalogue from one version to the next. Never edit one
/// that has shipped: add another, as docs/FORMAT.md says.
pub(crate) const MIGRATIONS: &[&str] = &["
CREATE TABLE folders (
    id TEXT PRIMARY KEY,
    parent_id TEXT REFERENCES folders(id),
    name TEXT NOT NULL,
    position INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE TABLE projects (
    id TEXT PRIMARY KEY,
    -- 0 while a protected file has not been unlocked, so its real id is not known.
    known INTEGER NOT NULL DEFAULT 1,
    path TEXT NOT NULL,
    name TEXT NOT NULL,
    folder_id TEXT REFERENCES folders(id),
    status TEXT NOT NULL DEFAULT 'idea',
    pinned INTEGER NOT NULL DEFAULT 0,
    client ANY,
    notes ANY,
    due TEXT,
    devices INTEGER,
    links INTEGER,
    racks INTEGER,
    issues INTEGER,
    added_at INTEGER NOT NULL,
    modified_at INTEGER NOT NULL,
    opened_at INTEGER,
    trashed_at INTEGER,
    missing INTEGER NOT NULL DEFAULT 0,
    protected INTEGER NOT NULL DEFAULT 0,
    -- The file's password salt: the one thing that identifies a protected file unopened.
    salt BLOB,
    keys TEXT,
    file_hash BLOB,
    file_len INTEGER NOT NULL,
    file_mtime INTEGER NOT NULL
) STRICT;
CREATE INDEX projects_folder ON projects(folder_id);
CREATE TABLE covers (
    project_id TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE ON UPDATE CASCADE,
    body BLOB NOT NULL
) STRICT;
CREATE TABLE copies (
    path TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE ON UPDATE CASCADE,
    file_len INTEGER NOT NULL,
    file_mtime INTEGER NOT NULL
) STRICT;
CREATE INDEX copies_project ON copies(project_id);
CREATE TABLE tags (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    color TEXT NOT NULL
) STRICT;
CREATE TABLE project_tags (
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE ON UPDATE CASCADE,
    tag_id TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (project_id, tag_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX project_tags_tag ON project_tags(tag_id);
-- ANY columns hold text, or a sealed blob for a protected project.
CREATE TABLE tasks (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE ON UPDATE CASCADE,
    title ANY NOT NULL,
    notes ANY NOT NULL,
    object_id ANY,
    state TEXT NOT NULL,
    priority TEXT NOT NULL,
    due TEXT,
    position INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    done_at INTEGER
) STRICT;
CREATE INDEX tasks_project ON tasks(project_id, position);
CREATE TABLE milestones (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE ON UPDATE CASCADE,
    title ANY NOT NULL,
    due TEXT,
    done_at INTEGER
) STRICT;
CREATE INDEX milestones_project ON milestones(project_id);
CREATE TABLE activity (
    id INTEGER PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE ON UPDATE CASCADE,
    at INTEGER NOT NULL,
    kind TEXT NOT NULL,
    detail TEXT NOT NULL
) STRICT;
CREATE INDEX activity_project ON activity(project_id, id);
CREATE TABLE versions (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE ON UPDATE CASCADE,
    created_at INTEGER NOT NULL,
    reason TEXT NOT NULL,
    name ANY,
    counts ANY NOT NULL,
    -- Of the design's text. An unchanged design is not stored twice.
    hash ANY NOT NULL,
    size INTEGER NOT NULL
) STRICT;
CREATE INDEX versions_project ON versions(project_id, created_at);
CREATE TABLE version_bodies (
    version_id TEXT PRIMARY KEY REFERENCES versions(id) ON DELETE CASCADE,
    body BLOB NOT NULL
) STRICT;
CREATE TABLE drafts (
    project_id TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE ON UPDATE CASCADE,
    saved_at INTEGER NOT NULL,
    base_hash BLOB NOT NULL,
    body BLOB NOT NULL
) STRICT;
CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;
-- Chores to finish at the next start if they were interrupted.
CREATE TABLE chores (name TEXT PRIMARY KEY) STRICT;
INSERT INTO chores VALUES ('scan');
CREATE TABLE search_items (
    id INTEGER PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE ON UPDATE CASCADE,
    kind TEXT NOT NULL,
    object_id TEXT NOT NULL,
    name TEXT NOT NULL,
    detail TEXT NOT NULL
) STRICT;
CREATE INDEX search_items_project ON search_items(project_id, kind);
CREATE VIRTUAL TABLE search USING fts5(
    name, detail, content = 'search_items', content_rowid = 'id',
    tokenize = 'unicode61 remove_diacritics 2', prefix = '2 3'
);
INSERT INTO search(search, rank) VALUES ('secure-delete', 1);
INSERT INTO search(search, rank) VALUES ('rank', 'bm25(10.0, 1.0)');
CREATE TRIGGER search_added AFTER INSERT ON search_items BEGIN
    INSERT INTO search(rowid, name, detail) VALUES (new.id, new.name, new.detail);
END;
CREATE TRIGGER search_removed AFTER DELETE ON search_items BEGIN
    INSERT INTO search(search, rowid, name, detail) VALUES ('delete', old.id, old.name, old.detail);
END;
"];

/// Opens the catalogue and says whether it is new. `CatalogueDamaged` when it is beyond use.
pub(crate) fn open(path: &Path) -> Result<(Connection, bool)> {
    open_with(path, MIGRATIONS)
}

fn open_with(path: &Path, steps: &[&str]) -> Result<(Connection, bool)> {
    let mut conn = Connection::open(path)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    // Before anything is set: one from a newer version stays exactly as it is.
    let version = version(&conn)?;
    if version > steps.len() {
        return Err(Error::NewerCatalogue);
    }
    // Deleted text is overwritten, and working copies stay off the disk, so
    // protecting a project does not leave its old words behind.
    conn.execute_batch(
        "PRAGMA secure_delete = ON; PRAGMA temp_store = MEMORY; PRAGMA foreign_keys = ON;
         PRAGMA synchronous = FULL; PRAGMA trusted_schema = OFF;",
    )?;
    conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
    conn.set_prepared_statement_cache_capacity(64);
    if (1..steps.len()).contains(&version) {
        keep_copy(&conn, path)?;
    }
    let before = migrate(&mut conn, steps)?;
    check(&conn)?;
    Ok((conn, before == 0))
}

fn version(conn: &Connection) -> Result<usize> {
    let version: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    Ok(version as usize)
}

/// Returns the version it found.
fn migrate(conn: &mut Connection, steps: &[&str]) -> Result<usize> {
    // One writer at a time, so two windows starting together do not both do it.
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version = version(&tx)?;
    if version > steps.len() {
        return Err(Error::NewerCatalogue);
    }
    for step in steps.iter().skip(version) {
        tx.execute_batch(step)?;
    }
    if version < steps.len() {
        tx.pragma_update(None, "user_version", steps.len() as u32)?;
    }
    tx.commit()?;
    Ok(version)
}

/// Version bodies are left out: they can be large, and damage there costs one
/// version rather than the whole catalogue.
pub(crate) fn check(conn: &Connection) -> Result<()> {
    for table in
        ["folders", "projects", "tags", "project_tags", "tasks", "milestones", "versions", "settings"]
    {
        let verdict: String =
            conn.query_row(&format!("PRAGMA quick_check('{table}')"), [], |r| r.get(0)).map_err(|e| {
                match e {
                    // A table that is not there at all.
                    rusqlite::Error::QueryReturnedNoRows => Error::CatalogueDamaged,
                    e => e.into(),
                }
            })?;
        if verdict != "ok" {
            return Err(Error::CatalogueDamaged);
        }
    }
    Ok(())
}

const ASIDE: (&str, &str) = ("catalogue.damaged-", ".sqlite");
/// A catalogue as it was before a newer version changed its form.
const BEFORE_UPGRADE: &str = "catalogue.before-upgrade-";

/// Keeps the catalogue as it is, beside it, so that an upgrade can never cost anything.
/// The version it was made by can go on using the copy under the old name.
fn keep_copy(conn: &Connection, path: &Path) -> Result<()> {
    let copy = path.with_file_name(format!("{BEFORE_UPGRADE}{}{}", now(), ASIDE.1));
    conn.execute("VACUUM INTO ?1", [crate::library::path_text(&copy)?])
        .map(drop)
        // Half a copy would only mislead.
        .inspect_err(|_| drop(fs::remove_file(&copy)))?;
    Ok(())
}

/// Moves a damaged catalogue out of the way, keeping it.
pub(crate) fn set_aside(path: &Path) -> Result<PathBuf> {
    let kept = path.with_file_name(format!("{}{}{}", ASIDE.0, now(), ASIDE.1));
    fs::rename(path, &kept).map_err(|e| Error::io("move", path, e))?;
    for side in ["-wal", "-shm"] {
        let from = with_suffix(path, side);
        match fs::rename(&from, with_suffix(&kept, side)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(Error::io("move", from, e)),
            _ => {}
        }
    }
    Ok(kept)
}

/// The catalogues kept in this folder, damaged or from before an upgrade, oldest first.
pub(crate) fn kept_aside(folder: &Path) -> Result<Vec<SetAside>> {
    let entries = fs::read_dir(folder).map_err(|e| Error::io("open", folder, e))?;
    let mut list: Vec<SetAside> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = name.to_str()?;
            let at = name.strip_prefix(ASIDE.0).or_else(|| name.strip_prefix(BEFORE_UPGRADE))?;
            let at = at.strip_suffix(ASIDE.1)?.parse().ok()?;
            let path = entry.path();
            // Its log counts too: it can hold the newest words.
            let size = SIDES.iter().filter_map(|side| fs::metadata(with_suffix(&path, side)).ok());
            Some(SetAside { at, size: size.map(|m| m.len()).sum(), path })
        })
        .collect();
    list.sort_by_key(|kept| kept.at);
    Ok(list)
}

/// Deletes one kept catalogue. The log goes first, so that if this stops part way the
/// catalogue itself is still listed and can be asked for again.
pub(crate) fn delete_aside(kept: &SetAside) -> Result<()> {
    for side in SIDES.iter().rev() {
        let path = with_suffix(&kept.path, side);
        match fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(Error::io("delete", path, e));
            }
            _ => {}
        }
    }
    Ok(())
}

/// A database and the files SQLite keeps beside it.
const SIDES: [&str; 3] = ["", "-wal", "-shm"];

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Rewrites the whole catalogue so that nothing deleted can be read back from it.
pub(crate) fn scrub(conn: &Connection) -> Result<()> {
    conn.execute_batch("INSERT INTO search(search) VALUES ('optimize'); VACUUM;")?;
    checkpoint(conn)
}

/// Empties the write-ahead log, which still holds pages as they were.
pub(crate) fn checkpoint(conn: &Connection) -> Result<()> {
    let busy: i64 = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))?;
    if busy == 0 { Ok(()) } else { Err(Error::CatalogueBusy) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_run_once_and_in_order() {
        let mut conn = Connection::open_in_memory().unwrap();
        let steps = ["CREATE TABLE a (x)", "INSERT INTO a VALUES (1)", "INSERT INTO a VALUES (2)"];
        migrate(&mut conn, &steps[..2]).unwrap();
        migrate(&mut conn, &steps).unwrap();
        migrate(&mut conn, &steps).unwrap();
        let sum: i64 = conn.query_row("SELECT sum(x) FROM a", [], |r| r.get(0)).unwrap();
        assert_eq!(sum, 3);
        assert!(matches!(migrate(&mut conn, &steps[..1]), Err(Error::NewerCatalogue)));
    }

    const WHAT_TO_DO: &str = "
The form of the catalogue has changed. Catalogues of every released version must go on
opening, so do these in order. docs/FORMAT.md says more about each.

  1. Put back any step of MIGRATIONS that has been released. Those never change.
  2. Write the change as a new step at the end of MIGRATIONS, and test what it does.
  3. Add the fingerprint below to STEPS, in crates/library/src/schema.rs.
  4. Run `cargo run -p nexmap-app --example corpus -- write` for a sample catalogue.
";

    /// The fingerprint of each step there is. Add one for a new step. Never change the
    /// one of a step that has been released.
    const STEPS: &[&str] = &["538e7d0b4f9af562"];

    fn fingerprint(text: &str) -> String {
        crate::files::hash(text.as_bytes())[..8].iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn the_catalogue_changes_only_by_new_steps() {
        let now: Vec<String> = MIGRATIONS.iter().map(|step| fingerprint(step)).collect();
        assert_eq!(now, STEPS, "{WHAT_TO_DO}");
    }

    #[test]
    fn there_is_a_sample_catalogue_of_every_form() {
        let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
        let folders = fs::read_dir(corpus).unwrap().map(|e| e.unwrap().path().join(FILE));
        let samples: Vec<usize> = folders
            .filter(|path| path.is_file())
            .map(|path| {
                let read_only = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY;
                version(&Connection::open_with_flags(path, read_only).unwrap()).unwrap()
            })
            .collect();
        for form in 1..=MIGRATIONS.len() {
            assert!(samples.contains(&form), "No sample catalogue has form {form}.\n{WHAT_TO_DO}");
        }
    }

    #[test]
    fn a_catalogue_is_kept_as_it_was_before_an_upgrade() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE);
        let (conn, _) = open(&path).unwrap();
        conn.execute("INSERT INTO tags VALUES ('t', 'Urgent', '#e11d48')", []).unwrap();
        // Its newest words may still be in the log, and those count too.
        std::mem::forget(conn);
        let steps =
            [MIGRATIONS, &["ALTER TABLE tags ADD COLUMN shade TEXT; UPDATE tags SET name = 'x'"]].concat();
        let (conn, is_new) = open_with(&path, &steps).unwrap();
        assert!(!is_new);
        let name = |conn: &Connection| -> String {
            conn.query_row("SELECT name FROM tags", [], |r| r.get(0)).unwrap()
        };
        assert_eq!(name(&conn), "x");
        let kept = kept_aside(folder.path()).unwrap();
        let [copy] = kept.as_slice() else { panic!("{kept:?}") };
        let (old, _) = open(&copy.path).unwrap();
        assert_eq!((name(&old), version(&old).unwrap()), ("Urgent".to_owned(), MIGRATIONS.len()));
        // Once is enough.
        drop(conn);
        drop(open_with(&path, &steps).unwrap());
        assert_eq!(kept_aside(folder.path()).unwrap().len(), 1);
    }

    #[test]
    fn an_upgrade_that_cannot_be_undone_is_not_begun() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE);
        drop(open(&path).unwrap());
        // Something is in the way of every copy.
        let conn = Connection::open(&path).unwrap();
        let nowhere = folder.path().join("gone").join(FILE);
        assert!(keep_copy(&conn, &nowhere).is_err());
        assert_eq!(version(&conn).unwrap(), MIGRATIONS.len());
    }

    #[test]
    fn a_failed_migration_changes_nothing() {
        let mut conn = Connection::open_in_memory().unwrap();
        assert!(migrate(&mut conn, &["CREATE TABLE a (x)", "nonsense"]).is_err());
        let tables: i64 = conn.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get(0)).unwrap();
        assert_eq!(tables, 0);
    }
}
