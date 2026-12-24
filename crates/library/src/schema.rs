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
/// that has shipped: add another.
const MIGRATIONS: &[&str] = &["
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
    let mut conn = Connection::open(path)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    // Deleted text is overwritten, and working copies stay off the disk, so
    // protecting a project does not leave its old words behind.
    conn.execute_batch(
        "PRAGMA secure_delete = ON; PRAGMA temp_store = MEMORY; PRAGMA foreign_keys = ON;
         PRAGMA synchronous = FULL; PRAGMA trusted_schema = OFF;",
    )?;
    conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
    conn.set_prepared_statement_cache_capacity(64);
    let before = migrate(&mut conn, MIGRATIONS)?;
    check(&conn)?;
    Ok((conn, before == 0))
}

/// Returns the version it found.
fn migrate(conn: &mut Connection, steps: &[&str]) -> Result<usize> {
    // One writer at a time, so two windows starting together do not both do it.
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version: u32 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let version = version as usize;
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
fn check(conn: &Connection) -> Result<()> {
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

/// The catalogues that `set_aside` has kept in this folder, oldest first.
pub(crate) fn kept_aside(folder: &Path) -> Result<Vec<SetAside>> {
    let entries = fs::read_dir(folder).map_err(|e| Error::io("open", folder, e))?;
    let mut list: Vec<SetAside> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let at = name.to_str()?.strip_prefix(ASIDE.0)?.strip_suffix(ASIDE.1)?.parse().ok()?;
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

    #[test]
    fn a_failed_migration_changes_nothing() {
        let mut conn = Connection::open_in_memory().unwrap();
        assert!(migrate(&mut conn, &["CREATE TABLE a (x)", "nonsense"]).is_err());
        let tables: i64 = conn.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get(0)).unwrap();
        assert_eq!(tables, 0);
    }
}
