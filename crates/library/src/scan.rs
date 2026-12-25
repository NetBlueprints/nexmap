//! Matching the catalogue to the files that are really there.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use nexmap_model::{Id, Origin};
use rusqlite::{OptionalExtension, params};

use crate::{
    ActivityKind, CopyFile, Error, LeftOut, Library, Result, ScanReport,
    design::Facts,
    files::{self, Stamp},
    library::{ENTRY, Entry, entry, id, log, path_text, plain_path, read_entry, record},
    origin::{self, Vouched, set_unsure},
    vault::{Envelope, is_protected},
};

const MAX_DEPTH: usize = 16;
const MAX_FILES: usize = 50_000;

/// What a file says it is, without a password.
enum Identity {
    Open(Id, Facts),
    /// A protected file shows only its salt, which stays the same until its password
    /// changes, and whether it is marked as ours.
    Protected {
        salt: Vec<u8>,
        marked: bool,
    },
}

/// Refuses a file that is not from this app.
fn identify(path: &Path, vouched: &Vouched) -> Result<(Identity, Stamp)> {
    let (bytes, stamp) = files::read(path)?;
    if is_protected(&bytes) {
        let origin = origin::outside(&bytes);
        let envelope = Envelope::read(&bytes).map(|envelope| envelope.mark());
        vouched.check_outside(origin, path, &stamp.hash, envelope.as_deref().ok())?;
        let salt = envelope?;
        return Ok((Identity::Protected { salt, marked: origin == Origin::Desktop }, stamp));
    }
    let read = origin::parse(&bytes, vouched, path, &stamp.hash)?;
    let project = read.document.project.id.clone();
    vouched.check(read.origin, &project, path)?;
    Ok((Identity::Open(project, Facts::of(&read.document)), stamp))
}

/// A file as a scan sees it. `read` is `None` when it has not changed since last time.
struct Found {
    path: PathBuf,
    read: Option<(Identity, Stamp)>,
}

impl Library {
    /// Looks through the library folder, and at every file known elsewhere.
    ///
    /// New files are added, moved ones matched by the project id inside them, and
    /// lost ones marked missing. Two files with one project id are reported as
    /// copies. Files from the web app are reported and left out. No file is changed.
    /// Quick when little has: unchanged files are not read.
    pub fn rescan(&mut self) -> Result<ScanReport> {
        self.scan(false)
    }

    /// With `trusting`, a file that does not say where it is from is taken for ours.
    pub(crate) fn scan(&mut self, trusting: bool) -> Result<ScanReport> {
        let mut report = ScanReport::default();
        let root = dunce::canonicalize(self.library_folder()).unwrap_or(self.library_folder().to_owned());
        let mut paths = walk(&root, &mut report);

        let rows: HashMap<Id, Entry> = self
            .conn
            .prepare(&format!("SELECT {ENTRY} FROM projects"))?
            .query_map([], read_entry)?
            .collect::<Result<_, _>>()?;
        let copies: HashMap<PathBuf, (Id, i64, i64)> = self
            .conn
            .prepare("SELECT path, project_id, file_len, file_mtime FROM copies")?
            .query_map([], |r| Ok((r.get::<_, String>(0)?.into(), (id(r, 1)?, r.get(2)?, r.get(3)?))))?
            .collect::<Result<_, _>>()?;
        let seen: HashSet<PathBuf> = paths.iter().cloned().collect();
        let known = rows.values().map(|e| &e.path).chain(copies.keys());
        // A link to a file that is listed anyway is that file, not a copy of it.
        let elsewhere: HashSet<PathBuf> = known
            .filter(|p| !seen.contains(*p) && p.exists())
            .map(|p| {
                if files::is_link(p) {
                    dunce::canonicalize(p).unwrap_or_else(|_| p.clone())
                } else {
                    p.clone()
                }
            })
            .filter(|p| !seen.contains(p))
            .collect();
        paths.extend(elsewhere);
        // Shortest first: "Office.nexmap" is the original, "Office copy.nexmap" the copy.
        paths.sort_by_cached_key(|p| (p.as_os_str().len(), p.clone()));

        // A path that several rows remember belongs to the one that has not lost it.
        let mut by_path: HashMap<&Path, &Id> = HashMap::new();
        for (project, row) in &rows {
            if !row.missing || !by_path.contains_key(&*row.path) {
                by_path.insert(&row.path, project);
            }
        }
        let by_salt: HashMap<&[u8], &Id> =
            rows.iter().filter_map(|(project, row)| Some((row.salt.as_deref()?, project))).collect();

        let mut claims: HashMap<Id, Vec<Found>> = HashMap::new();
        let mut order = Vec::new();
        let mut unreadable = HashSet::new();
        let mut new_salts: HashMap<Vec<u8>, Id> = HashMap::new();
        for path in paths {
            let here = by_path.get(&*path).copied();
            let result = path_text(&path).and_then(|_| files::glance(&path)).and_then(|(len, mtime)| {
                if let Some(project) = here
                    && let Some(row) = rows.get(project)
                    && (row.len, row.mtime, row.missing) == (len, mtime, false)
                {
                    return Ok((project.clone(), None));
                }
                if let Some((project, l, m)) = copies.get(&path)
                    && (*l, *m) == (len, mtime)
                {
                    return Ok((project.clone(), None));
                }
                let vouched = Vouched { ours: trusting, library: Some(&self.conn) };
                let (identity, stamp) = identify(&path, &vouched)?;
                let project = match &identity {
                    Identity::Open(project, _) => project.clone(),
                    Identity::Protected { salt, .. } => by_salt
                        .get(&**salt)
                        .copied()
                        .cloned()
                        .or_else(|| new_salts.get(salt).cloned())
                        // The same place under a new password: most likely the same project.
                        // Opening it checks.
                        .or_else(|| here.cloned())
                        .unwrap_or_else(|| {
                            let project = Id::new();
                            new_salts.insert(salt.clone(), project.clone());
                            project
                        }),
                };
                Ok((project, Some((identity, stamp))))
            });
            match result {
                Ok((project, read)) => {
                    let found = claims.entry(project.clone()).or_default();
                    if found.is_empty() {
                        order.push(project);
                    }
                    found.push(Found { path, read });
                }
                // Gone between listing and reading.
                Err(Error::FileMissing { .. }) => {}
                Err(
                    e @ (Error::FromWeb { .. } | Error::FromElsewhere { .. } | Error::UnclearOrigin { .. }),
                ) => {
                    let unclear = matches!(e, Error::UnclearOrigin { .. });
                    report.left_out.push(LeftOut { path: path.clone(), unclear });
                    unreadable.insert(path);
                }
                Err(e) => {
                    report.problems.push((path.clone(), e.to_string()));
                    unreadable.insert(path);
                }
            }
        }

        // Many small writes: losing the last few to a power cut costs only another scan.
        self.conn.execute_batch("PRAGMA synchronous = NORMAL")?;
        let written = order.iter().try_for_each(|project| {
            let found = claims.remove(project).unwrap_or_default();
            self.settle_claims(project, rows.get(project), found, trusting, &mut report)
        });
        self.conn.execute_batch("PRAGMA synchronous = FULL")?;
        written?;

        let settled: HashSet<&Id> = order.iter().collect();
        let tx = self.write()?;
        for (project, row) in &rows {
            if settled.contains(project) || unreadable.contains(&row.path) {
                continue;
            }
            tx.execute("UPDATE projects SET missing = 1 WHERE id = ?1", [project.as_str()])?;
            report.missing.push(project.clone());
        }
        for (path, _) in copies.iter().filter(|(path, _)| !path.exists()) {
            tx.execute("DELETE FROM copies WHERE path = ?1", [path_text(path)?])?;
        }
        tx.commit()?;
        self.look_at_sides()?;
        self.finish_chores();
        Ok(report)
    }

    /// Decides which of the files holding one project is the project, and records it.
    fn settle_claims(
        &mut self,
        project: &Id,
        row: Option<&Entry>,
        mut found: Vec<Found>,
        trusting: bool,
        report: &mut ScanReport,
    ) -> Result<()> {
        // The file it had, if it is still there. Otherwise it has moved.
        let own = row.and_then(|r| found.iter().position(|f| f.path == r.path));
        let main = found.remove(own.unwrap_or(0));
        let Found { path, read } = main;
        // A copy that takes over was skipped as unchanged, so it has yet to be read.
        let read = match (read, own) {
            // It was let in when it was first seen.
            (None, None) => match identify(&path, &Vouched { ours: true, library: Some(&self.conn) }) {
                Ok(read) => Some(read),
                Err(e) => {
                    report.problems.push((path, e.to_string()));
                    return Ok(());
                }
            },
            (read, _) => read,
        };
        let tx = self.write()?;
        // Another window may have saved the file since it was read, and noted so. What was
        // read is out of date then, and the next scan sees whatever is still to be seen.
        let current = |stamp: &Stamp| files::glance(&path).is_ok_and(|now| now == (stamp.len, stamp.mtime));
        if let Some((identity, stamp)) = read.filter(|(_, stamp)| row.is_none() || current(stamp)) {
            match row {
                None => report.added.push(project.clone()),
                Some(_) if own.is_none() => report.moved.push(project.clone()),
                Some(r) if r.hash.as_deref() != Some(&stamp.hash) => report.changed.push(project.clone()),
                Some(_) => {}
            }
            let is_open = matches!(identity, Identity::Open(..));
            let (salt, marked, facts) = match identity {
                Identity::Open(_, facts) => (None, true, Some(facts)),
                Identity::Protected { salt, marked } => (Some(salt), marked, None),
            };
            record(&tx, project, &path, &stamp, salt.as_deref(), facts)?;
            match row {
                None => {
                    tx.execute(
                        "UPDATE projects SET known = ?2 WHERE id = ?1",
                        params![project.as_str(), is_open],
                    )?;
                    set_unsure(&tx, project, !marked && !trusting)?;
                    log(&tx, project, ActivityKind::Added, "")?;
                }
                Some(_) if own.is_none() => log(&tx, project, ActivityKind::Moved, path_text(&path)?)?,
                Some(_) => {}
            }
        }
        for copy in found {
            if let Some((_, stamp)) = &copy.read {
                add_copy(&tx, project, &copy.path, stamp)?;
            }
            report.copies.push(CopyFile {
                path: copy.path,
                project: project.clone(),
                original: path.clone(),
            });
        }
        Ok(tx.commit()?)
    }

    /// Adds a `.nexmap` file from anywhere on disk to the library, where it is.
    /// Returns its project, which may be one the library already had. Refuses a file from
    /// the web app; `UnclearOrigin` asks whether it is one.
    pub fn add_file(&mut self, path: &Path) -> Result<Id> {
        self.add(path, false)
    }

    /// [`Self::add_file`] for a file the person says is a desktop project.
    pub fn add_own_file(&mut self, path: &Path) -> Result<Id> {
        self.add(path, true)
    }

    fn add(&mut self, path: &Path, ours: bool) -> Result<Id> {
        // A link is followed, so that the project is the file and not the link.
        let path = plain_path(&dunce::canonicalize(path).map_err(|e| Error::io("open", path, e))?)?;
        let vouched = Vouched { ours, library: Some(&self.conn) };
        let (identity, stamp) = identify(&path, &vouched)?;
        let tx = self.write()?;
        let here = |sql: &str, key: &dyn rusqlite::ToSql| tx.query_row(sql, [key], |r| id(r, 0)).optional();
        let (project, salt, marked, facts) = match identity {
            Identity::Open(project, facts) => (project, None, true, Some(facts)),
            Identity::Protected { salt, marked } => {
                let project = here("SELECT id FROM projects WHERE salt = ?1", &salt)?;
                let project = match project {
                    Some(project) => project,
                    None => {
                        here("SELECT id FROM projects WHERE path = ?1 AND missing = 0", &path_text(&path)?)?
                            .unwrap_or_default()
                    }
                };
                (project, Some(salt), marked, None)
            }
        };
        let is_new = match entry(&tx, &project) {
            Err(Error::NotFound(_)) => true,
            Err(e) => return Err(e),
            Ok(row) if row.path != path && row.path.exists() => {
                add_copy(&tx, &project, &path, &stamp)?;
                tx.commit()?;
                return Err(Error::Copy { path, original: row.path, project });
            }
            Ok(_) => false,
        };
        let known = facts.is_some();
        record(&tx, &project, &path, &stamp, salt.as_deref(), facts)?;
        if is_new {
            tx.execute("UPDATE projects SET known = ?2 WHERE id = ?1", params![project.as_str(), known])?;
            set_unsure(&tx, &project, !marked && !ours)?;
            log(&tx, &project, ActivityKind::Added, "")?;
        }
        tx.commit()?;
        self.finish_chores();
        Ok(project)
    }

    /// Files found to hold a project that another file already holds.
    pub fn copies(&self) -> Result<Vec<CopyFile>> {
        let mut all = self.conn.prepare_cached(
            "SELECT c.path, c.project_id, p.path FROM copies c JOIN projects p ON p.id = c.project_id
             ORDER BY c.path",
        )?;
        let rows = all.query_map([], |r| {
            Ok(CopyFile {
                path: r.get::<_, String>(0)?.into(),
                project: id(r, 1)?,
                original: r.get::<_, String>(2)?.into(),
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

fn add_copy(conn: &rusqlite::Connection, project: &Id, path: &Path, stamp: &Stamp) -> Result<()> {
    conn.execute(
        "INSERT INTO copies VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT DO UPDATE SET project_id = ?2, file_len = ?3, file_mtime = ?4",
        params![path_text(path)?, project.as_str(), stamp.len, stamp.mtime],
    )?;
    Ok(())
}

/// Every `.nexmap` file under `root`. Hidden folders and links are not followed.
fn walk(root: &Path, report: &mut ScanReport) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut folders = vec![(root.to_owned(), 0)];
    while let Some((folder, depth)) = folders.pop() {
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            // The library folder is made when the first project is.
            Err(e) if depth == 0 && e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                report.problems.push((folder, format!("This folder could not be opened: {e}.")));
                continue;
            }
        };
        for entry in entries.flatten() {
            let (Ok(kind), name) = (entry.file_type(), entry.file_name()) else { continue };
            let name = name.to_string_lossy();
            if kind.is_dir() {
                if name.starts_with('.') {
                    continue;
                }
                if depth == MAX_DEPTH {
                    let why = format!("Folders more than {MAX_DEPTH} deep are not searched.");
                    report.problems.push((entry.path(), why));
                } else {
                    folders.push((entry.path(), depth + 1));
                }
            } else if kind.is_file() && files::is_temp(&name) {
                remove_leftover(&entry.path());
            } else if kind.is_file()
                && entry.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("nexmap"))
            {
                if files.len() == MAX_FILES {
                    let why = format!("Only the first {MAX_FILES} files were looked at.");
                    report.problems.push((root.to_owned(), why));
                    return files;
                }
                files.push(entry.path());
            }
        }
    }
    files
}

/// Clears away our own temporary file from a save that was cut short. Such a save
/// never reported success, and its design is in the draft. An hour's grace leaves
/// alone a save another window is making now.
fn remove_leftover(path: &Path) {
    let age = fs::metadata(path).and_then(|m| m.modified()).map(|t| SystemTime::now().duration_since(t));
    if matches!(age, Ok(Ok(age)) if age > Duration::from_secs(3600)) {
        let _ = fs::remove_file(path);
    }
}
