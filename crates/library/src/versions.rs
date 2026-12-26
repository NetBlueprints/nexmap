//! Earlier versions of a design, compressed, and thinned out as they age.

use std::io::Read;

use nexmap_model::{Document, Id};
use rusqlite::{OptionalExtension, params, types::Value};
use zeroize::Zeroizing;

use crate::{
    ActivityKind, Counts, Error, Library, MAX_FILE_BYTES, MAX_NAMED, Millis, OpenProject, Result, Version,
    VersionReason, design,
    design::tidy_name,
    files,
    library::{found, id, log},
    now, retention,
    seal::Sealer,
};

pub(crate) fn pack(text: &str) -> Result<Vec<u8>> {
    zstd::encode_all(text.as_bytes(), 3)
        .map_err(|e| Error::BadProject(format!("The design could not be compressed: {e}.")))
}

pub(crate) fn unpack(packed: &[u8]) -> Result<Zeroizing<String>> {
    let damaged = |_| Error::BadProject("This stored copy is damaged.".into());
    let mut text = Zeroizing::new(String::new());
    let reader = zstd::Decoder::new(packed).map_err(damaged)?;
    reader.take(MAX_FILE_BYTES + 1).read_to_string(&mut text).map_err(damaged)?;
    if text.len() as u64 > MAX_FILE_BYTES {
        return Err(Error::Limit { what: "The stored copy", limit: "256 MB".into() });
    }
    Ok(text)
}

fn counts_text(c: Counts) -> String {
    format!("{} {} {}", c.devices, c.links, c.racks)
}

fn read_counts(text: &str) -> Option<Counts> {
    let mut n = text.split(' ').map(|n| n.parse().ok());
    Some(Counts { devices: n.next()??, links: n.next()??, racks: n.next()?? })
}

impl Library {
    /// A project's versions, the last one added first. Not by their times, as the
    /// computer's clock may have been put back in between.
    pub fn versions(&self, project: &Id) -> Result<Vec<Version>> {
        let sealer = self.sealer(project)?;
        let mut all = self.conn.prepare_cached(
            "SELECT id, created_at, reason, name, counts, size FROM versions WHERE project_id = ?1
             ORDER BY rowid DESC",
        )?;
        let mut rows = all.query([project.as_str()])?;
        let mut list = Vec::new();
        while let Some(r) = rows.next()? {
            let version = id(r, 0)?;
            let key = version.as_str();
            let counts = sealer.text_out("versions.counts", key, r.get(4)?);
            list.push(Version {
                created_at: r.get(1)?,
                reason: VersionReason::from_word(&r.get::<_, String>(2)?),
                name: sealer.text_out("versions.name", key, r.get(3)?),
                locked: counts.is_none(),
                counts: counts.as_deref().and_then(read_counts),
                size: r.get::<_, i64>(5)?.unsigned_abs(),
                id: version,
            });
        }
        Ok(list)
    }

    /// Keeps the design as it is now. With a name it is kept for good; without, it
    /// thins out over time. Returns `None` if nothing changed since the last version.
    pub fn add_version(
        &mut self,
        project: &OpenProject,
        document: &Document,
        reason: VersionReason,
        name: Option<&str>,
    ) -> Result<Option<Id>> {
        self.add_version_at(project, document, reason, name, now())
    }

    /// Keeps work that was never saved, for good, however many versions have names
    /// already: there is nowhere else for it to go.
    pub fn keep_unsaved_work(&mut self, project: &OpenProject, document: &Document) -> Result<Option<Id>> {
        self.put_version(project, document, VersionReason::Named, Some("Unsaved work"), now(), false)
    }

    pub(crate) fn add_version_at(
        &mut self,
        project: &OpenProject,
        document: &Document,
        reason: VersionReason,
        name: Option<&str>,
        at: Millis,
    ) -> Result<Option<Id>> {
        self.put_version(project, document, reason, name, at, true)
    }

    fn put_version(
        &mut self,
        project: &OpenProject,
        document: &Document,
        reason: VersionReason,
        name: Option<&str>,
        at: Millis,
        limited: bool,
    ) -> Result<Option<Id>> {
        project.check(document)?;
        let name = name.map(|n| tidy_name(n).ok_or(Error::NameNeeded)).transpose()?;
        let text = Zeroizing::new(design::write(document)?);
        let hash: String = files::hash(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        let sealer = self.sealer(&project.id)?;
        let key = project.id.as_str();
        let newest: Option<(Id, Value, Value)> = self
            .conn
            .query_row(
                "SELECT id, hash, name FROM versions WHERE project_id = ?1
                 ORDER BY rowid DESC LIMIT 1",
                [key],
                |r| Ok((id(r, 0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        if let Some((newest, stored, named)) = newest
            && sealer.text_out("versions.hash", newest.as_str(), stored).as_ref() == Some(&hash)
        {
            match &name {
                None => return Ok(None),
                Some(name) if named == Value::Null => {
                    self.name_version(&project.id, &newest, Some(name))?;
                    return Ok(Some(newest));
                }
                // The same design under a second name is worth keeping as asked.
                Some(_) => {}
            }
        }

        let version = Id::new();
        let row = version.as_str();
        let body = sealer.bytes_in("version_bodies.body", row, pack(&text)?)?;
        let tx = self.write()?;
        if limited && name.is_some() {
            check_named(&tx, &project.id)?;
        }
        tx.execute(
            "INSERT INTO versions (id, project_id, created_at, reason, name, counts, hash, size)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                row,
                key,
                at,
                reason.word(),
                sealer.optional_in("versions.name", row, name.as_deref())?,
                sealer.text_in("versions.counts", row, &counts_text(Counts::of(document)))?,
                sealer.text_in("versions.hash", row, &hash)?,
                body.len() as i64,
            ],
        )?;
        tx.execute("INSERT INTO version_bodies VALUES (?1, ?2)", params![row, body])?;
        if let Some(name) = &name {
            log(&tx, &project.id, ActivityKind::Version, name)?;
        }
        thin(&tx, &project.id)?;
        tx.commit()?;
        Ok(Some(version))
    }

    /// The design as a version holds it.
    ///
    /// To restore one, first keep the present design with `VersionReason::BeforeRestore`,
    /// then put this in its place as an edit, so Undo takes it back.
    pub fn load_version(&self, project: &Id, version: &Id) -> Result<Document> {
        let body: Vec<u8> = self
            .conn
            .query_row(
                "SELECT body FROM version_bodies JOIN versions ON id = version_id
                 WHERE id = ?1 AND project_id = ?2",
                [version.as_str(), project.as_str()],
                |r| r.get(0),
            )
            .optional()?
            .ok_or(Error::NotFound("version"))?;
        let sealer = self.sealer(project)?;
        let packed = sealer.bytes_out("version_bodies.body", version.as_str(), body).ok_or(Error::Locked)?;
        Ok(design::parse(unpack(&packed)?.as_bytes())?.document)
    }

    /// Names a version, which keeps it for good, or takes its name away.
    pub fn name_version(&mut self, project: &Id, version: &Id, name: Option<&str>) -> Result<()> {
        let name = name.map(|n| tidy_name(n).ok_or(Error::NameNeeded)).transpose()?;
        let sealer: Sealer = self.sealer(project)?;
        let value = sealer.optional_in("versions.name", version.as_str(), name.as_deref())?;
        let tx = self.write()?;
        let had_name: bool = tx
            .query_row(
                "SELECT name IS NOT NULL FROM versions WHERE id = ?1 AND project_id = ?2",
                [version.as_str(), project.as_str()],
                |r| r.get(0),
            )
            .optional()?
            .ok_or(Error::NotFound("version"))?;
        if name.is_some() && !had_name {
            check_named(&tx, project)?;
        }
        tx.execute("UPDATE versions SET name = ?2 WHERE id = ?1", params![version.as_str(), value])?;
        Ok(tx.commit()?)
    }

    /// Deletes one version, named or not.
    pub fn delete_version(&mut self, project: &Id, version: &Id) -> Result<()> {
        let n = self.conn.execute(
            "DELETE FROM versions WHERE id = ?1 AND project_id = ?2",
            [version.as_str(), project.as_str()],
        )?;
        found(n, "version")
    }
}

/// Keeps a stored design as a version for good, as it is. For one without a password.
pub(crate) fn insert_plain(
    conn: &rusqlite::Connection,
    project: &Id,
    at: Millis,
    name: &str,
    document: &Document,
    hash: &str,
    body: &[u8],
) -> Result<()> {
    let version = Id::new();
    conn.execute(
        "INSERT INTO versions (id, project_id, created_at, reason, name, counts, hash, size)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            version.as_str(),
            project.as_str(),
            at,
            VersionReason::Named.word(),
            name,
            counts_text(Counts::of(document)),
            hash,
            body.len() as i64,
        ],
    )?;
    conn.execute("INSERT INTO version_bodies VALUES (?1, ?2)", params![version.as_str(), body])?;
    Ok(())
}

fn check_named(conn: &rusqlite::Connection, project: &Id) -> Result<()> {
    let named: i64 = conn.query_row(
        "SELECT count(*) FROM versions WHERE project_id = ?1 AND name IS NOT NULL",
        [project.as_str()],
        |r| r.get(0),
    )?;
    if named >= MAX_NAMED as i64 {
        return Err(Error::Limit { what: "The number of named versions", limit: MAX_NAMED.to_string() });
    }
    Ok(())
}

fn thin(conn: &rusqlite::Connection, project: &Id) -> Result<()> {
    let mut all = conn.prepare_cached(
        "SELECT rowid, created_at FROM versions WHERE project_id = ?1 AND name IS NULL
         ORDER BY rowid DESC",
    )?;
    let rows = all.query_map([project.as_str()], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Millis>(1)?)))?;
    let (rows, times): (Vec<_>, Vec<_>) = rows.collect::<Result<Vec<_>, _>>()?.into_iter().unzip();
    for i in retention::to_drop(&times, now()) {
        conn.execute("DELETE FROM versions WHERE rowid = ?1", [rows.get(i)])?;
    }
    Ok(())
}
