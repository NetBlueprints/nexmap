//! Keeping a protected project's rows unreadable in the catalogue.
//!
//! An unprotected value is stored as it is. A protected one is stored as a sealed
//! blob, which also marks it: a row can always tell which it is, even when a
//! password change was interrupted half way.

use std::sync::Arc;

use nexmap_model::Id;
use rusqlite::{Connection, OptionalExtension, params, types::Value};

use crate::{
    Error, Result,
    vault::{Keyring, StoredKey, is_sealed},
};

struct Column {
    table: &'static str,
    key: &'static str,
    column: &'static str,
    /// Which rows belong to project `?1`.
    of_project: &'static str,
    text: bool,
}

const fn column(
    table: &'static str,
    key: &'static str,
    column: &'static str,
    of_project: &'static str,
    text: bool,
) -> Column {
    Column { table, key, column, of_project, text }
}

/// Everything a person typed or drew. Statuses, dates and sizes stay readable.
const COLUMNS: &[Column] = &[
    column("projects", "id", "client", "id = ?1", true),
    column("projects", "id", "notes", "id = ?1", true),
    column("covers", "project_id", "body", "project_id = ?1", false),
    column("tasks", "id", "title", "project_id = ?1", true),
    column("tasks", "id", "notes", "project_id = ?1", true),
    column("tasks", "id", "object_id", "project_id = ?1", true),
    column("milestones", "id", "title", "project_id = ?1", true),
    column("versions", "id", "name", "project_id = ?1", true),
    column("versions", "id", "counts", "project_id = ?1", true),
    column("versions", "id", "hash", "project_id = ?1", true),
    column(
        "version_bodies",
        "version_id",
        "body",
        "version_id IN (SELECT id FROM versions WHERE project_id = ?1)",
        false,
    ),
    column("drafts", "project_id", "body", "project_id = ?1", false),
];

/// Reads and writes one project's values, sealing them when it is protected.
pub(crate) struct Sealer {
    pub protected: bool,
    pub ring: Option<Arc<Keyring>>,
}

fn place(table_column: &str, row: &str) -> String {
    format!("{table_column}|{row}")
}

impl Sealer {
    pub fn is_locked(&self) -> bool {
        self.protected && self.ring.is_none()
    }

    /// `at` is `table.column` as listed in `COLUMNS`.
    pub fn bytes_in(&self, at: &str, row: &str, plain: Vec<u8>) -> Result<Vec<u8>> {
        if !self.protected {
            return Ok(plain);
        }
        self.ring.as_ref().ok_or(Error::Locked)?.seal(&place(at, row), &plain)
    }

    pub fn text_in(&self, at: &str, row: &str, plain: &str) -> Result<Value> {
        if !self.protected {
            return Ok(Value::Text(plain.to_owned()));
        }
        Ok(Value::Blob(self.bytes_in(at, row, plain.as_bytes().to_vec())?))
    }

    pub fn optional_in(&self, at: &str, row: &str, plain: Option<&str>) -> Result<Value> {
        plain.map_or(Ok(Value::Null), |p| self.text_in(at, row, p))
    }

    /// `None` when it is sealed and there is no key for it here.
    pub fn bytes_out(&self, at: &str, row: &str, stored: Vec<u8>) -> Option<Vec<u8>> {
        if !is_sealed(&stored) {
            return Some(stored);
        }
        self.ring.as_ref()?.unseal(&place(at, row), &stored).map(|mut b| std::mem::take(&mut *b))
    }

    pub fn text_out(&self, at: &str, row: &str, stored: Value) -> Option<String> {
        match stored {
            Value::Text(text) => Some(text),
            Value::Blob(bytes) => String::from_utf8(self.bytes_out(at, row, bytes)?).ok(),
            _ => None,
        }
    }
}

/// Brings every value of a project to how `ring` stores them: sealed under its
/// current key, or plain. Returns how many are under keys the ring does not hold.
pub(crate) fn reseal(conn: &Connection, project: &Id, ring: &Keyring) -> Result<usize> {
    let mut left = 0;
    for c in COLUMNS {
        let Column { table, key, column, of_project, text } = c;
        let rows: Vec<String> = conn
            .prepare(&format!("SELECT {key} FROM {table} WHERE {of_project} AND {column} IS NOT NULL"))?
            .query_map([project.as_str()], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let mut get = conn.prepare(&format!("SELECT {column} FROM {table} WHERE {key} = ?1"))?;
        let mut set = conn.prepare(&format!("UPDATE {table} SET {column} = ?2 WHERE {key} = ?1"))?;
        for row in rows {
            let stored = match get.query_row([&row], |r| r.get(0))? {
                Value::Text(t) => t.into_bytes(),
                Value::Blob(b) => b,
                _ => continue,
            };
            if ring.is_settled(&stored) {
                continue;
            }
            let at = place(&format!("{table}.{column}"), &row);
            let plain = if is_sealed(&stored) { ring.unseal(&at, &stored) } else { Some(stored.into()) };
            let Some(plain) = plain else {
                left += 1;
                continue;
            };
            let value = match ring.file {
                Some(_) => Value::Blob(ring.seal(&at, &plain)?),
                None if *text => Value::Text(String::from_utf8_lossy(&plain).into_owned()),
                None => Value::Blob(plain.to_vec()),
            };
            set.execute(params![row, value])?;
        }
    }
    Ok(left)
}

pub(crate) fn stored_keys(conn: &Connection, project: &Id) -> Result<Vec<StoredKey>> {
    let text: Option<Option<String>> = conn
        .query_row("SELECT keys FROM projects WHERE id = ?1", [project.as_str()], |r| r.get(0))
        .optional()?;
    Ok(text.flatten().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default())
}

pub(crate) fn store_keys(conn: &Connection, project: &Id, keys: &[StoredKey]) -> Result<()> {
    let text =
        if keys.is_empty() { None } else { Some(serde_json::to_string(keys).map_err(|_| Error::Locked)?) };
    conn.execute("UPDATE projects SET keys = ?2 WHERE id = ?1", params![project.as_str(), text])?;
    Ok(())
}

/// Reseals a project's rows and forgets the keys nothing needs any more.
/// Returns whether some rows are still under an unknown password.
pub(crate) fn settle(
    conn: &Connection,
    project: &Id,
    ring: &Keyring,
    mut keys: Vec<StoredKey>,
) -> Result<bool> {
    let left = reseal(conn, project, ring)?;
    keys.retain(|k| ring.is_current(k) || (left > 0 && !ring.holds(k)));
    store_keys(conn, project, &keys)?;
    Ok(left > 0)
}
