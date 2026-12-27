//! The library itself: folders, tags, project details, trash and settings.

use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{Arc, Weak},
    time::Duration,
};

use nexmap_model::{Document, Id, Origin, without_secrets};
use rusqlite::{
    Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params, types::Value as Sql,
};
use serde_json::Value;
use time::{Date, format_description::StaticFormatDescription, macros::format_description};

use crate::{
    Activity, ActivityKind, CatalogueState, Counts, Error, Faults, FileFate, Folder, MatchKind, Millis,
    Project, ProjectDetails, ProjectFilter, ProjectSort, Result, SetAside, Shape, Status, Tag, Warranty,
    ahead,
    design::{Facts, tidy_name},
    files::{self, EditLock, Expect, Stamp},
    now, schema,
    seal::Sealer,
    search::{self, Item},
    sides,
    vault::{Envelope, Keyring},
    watch,
};

/// Largest cover picture, in bytes.
const MAX_COVER: usize = 4 * 1024 * 1024;
/// Longest note on a project or task, in bytes.
const MAX_NOTES: usize = 256 * 1024;
/// Activity entries kept per project.
const MAX_ACTIVITY: i64 = 1_000;
pub(crate) const PLACES_FILE: &str = "library.json";

/// Where things are kept.
#[derive(Clone, Debug)]
pub struct Places {
    /// The app's own folder: catalogue and locks.
    pub data: PathBuf,
    /// The folder of `.nexmap` files, unless the person has chosen another.
    pub library: PathBuf,
}

impl Places {
    /// This computer's usual places.
    pub fn system() -> Result<Self> {
        let none = |what: &str| Error::BadPath(format!("This computer has no {what} folder set up."));
        let data = dirs::data_dir().ok_or_else(|| none("application data"))?;
        let documents =
            dirs::document_dir().or_else(dirs::home_dir).ok_or_else(|| none("documents or home"))?;
        Ok(Self { data: data.join("nexmap"), library: documents.join("NexMap") })
    }
}

/// Where to offer to put a file first: this person's documents, or failing that home. The
/// system knows where: on Windows it is often in OneDrive, and on Linux it may go by
/// another name.
pub fn documents() -> Option<PathBuf> {
    dirs::document_dir().filter(|folder| folder.is_dir()).or_else(dirs::home_dir)
}

/// Every project, and everything about them. Calls block: use a background thread.
pub struct Library {
    pub(crate) conn: Connection,
    pub(crate) data: PathBuf,
    /// Where a NexMap that does not know this folder keeps its list: see [`crate::shared`].
    pub(crate) former: Option<PathBuf>,
    folder: PathBuf,
    /// Keys of the protected projects open in this window. Held by their [`crate::OpenProject`].
    pub(crate) keys: HashMap<Id, Weak<Keyring>>,
    /// Shared by every window, so that none replaces a catalogue another is using.
    _in_use: File,
}

/// A project's row as the engine needs it.
pub(crate) struct Entry {
    pub path: PathBuf,
    pub known: bool,
    pub trashed: bool,
    pub missing: bool,
    pub protected: bool,
    /// What a protected file is recognised by: [`Lock::mark`](crate::vault::Lock::mark).
    pub salt: Option<Vec<u8>>,
    pub hash: Option<Vec<u8>>,
    pub len: i64,
    pub mtime: i64,
}

/// Whether nobody else has the catalogue open, by taking the lock for this window alone.
/// A program that is just being started holds it for a moment without meaning to.
pub(crate) fn alone(in_use: &std::fs::File) -> bool {
    for wait in [0, 20, 60, 140, 280] {
        std::thread::sleep(std::time::Duration::from_millis(wait));
        if in_use.try_lock().is_ok() {
            return true;
        }
    }
    false
}

impl Library {
    /// Opens the library. A new or rebuilt catalogue is filled from the library folder first.
    pub fn open(places: Places) -> Result<(Self, CatalogueState)> {
        Self::open_beside(places, None)
    }

    pub(crate) fn open_beside(places: Places, former: Option<PathBuf>) -> Result<(Self, CatalogueState)> {
        let Places { data, library } = places;
        create_private_folder(&data)?;
        create_private_folder(&data.join("locks"))?;
        let path = data.join(schema::FILE);
        let in_use = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(data.join("catalogue.lock"))
            .map_err(|e| Error::io("open", &data, e))?;
        let share = || in_use.lock_shared().map_err(|e| Error::io("lock", &data, e));
        share()?;
        let (conn, state) = match schema::open(&path) {
            Ok((conn, true)) => (conn, CatalogueState::New),
            Ok((conn, false)) => (conn, CatalogueState::Ready),
            Err(Error::CatalogueDamaged) => {
                in_use.unlock().map_err(|e| Error::io("lock", &data, e))?;
                if !alone(&in_use) {
                    return Err(Error::CatalogueDamaged);
                }
                // Another window may have rebuilt it while the lock was free.
                let (conn, state) = match schema::open(&path) {
                    Ok((conn, _)) => (conn, CatalogueState::Ready),
                    Err(Error::CatalogueDamaged) => {
                        let set_aside = schema::set_aside(&path)?;
                        (schema::open(&path)?.0, CatalogueState::Rebuilt { set_aside })
                    }
                    Err(e) => return Err(e),
                };
                in_use.unlock().map_err(|e| Error::io("lock", &data, e))?;
                share()?;
                (conn, state)
            }
            Err(e) => return Err(e),
        };
        let folder = chosen_folder(&data).unwrap_or(library);
        let folder = dunce::canonicalize(&folder).unwrap_or(folder);
        let mut this = Self { conn, data, former, folder, keys: HashMap::new(), _in_use: in_use };
        this.finish_chores();
        if chore_due(&this.conn, "scan")? {
            // A list that stood here before knew which files are the person's own, and an
            // early version could leave the web app's number in one. None of them may be
            // shut out because the list was lost.
            let had_a_list = !this.set_aside_catalogues()?.is_empty();
            this.scan(had_a_list)?;
            this.conn.execute("DELETE FROM chores WHERE name = 'scan'", [])?;
        }
        Ok((this, state))
    }

    /// The folder new projects are saved in and scanned for.
    pub fn library_folder(&self) -> &Path {
        &self.folder
    }

    /// Chooses another library folder. No file is moved. Call `rescan` to fill it in.
    pub fn set_library_folder(&mut self, folder: &Path) -> Result<()> {
        fs::create_dir_all(folder).map_err(|e| Error::io("create", folder, e))?;
        let folder = dunce::canonicalize(folder).map_err(|e| Error::io("open", folder, e))?;
        // Kept beside the catalogue, not in it, so a rebuild knows where to look.
        let text = serde_json::json!({ "folder": path_text(&folder)? }).to_string();
        files::write(&self.data.join(PLACES_FILE), text.as_bytes(), Expect::Anything)?;
        self.folder = folder;
        Ok(())
    }

    /// Catalogues kept from before they were rebuilt or upgraded. Protecting a project does
    /// not reach into them: they are damaged, or meant to stay as they were.
    pub fn set_aside_catalogues(&self) -> Result<Vec<SetAside>> {
        let mut list = schema::kept_aside(&self.data)?;
        list.extend(self.former_list());
        Ok(list)
    }

    /// Deletes every catalogue in `set_aside_catalogues` for good, with the notes, tasks,
    /// versions and drafts only they hold. Ask first.
    pub fn delete_set_aside(&mut self) -> Result<()> {
        self.set_aside_catalogues()?.iter().try_for_each(schema::delete_aside)
    }

    // ---------- settings ----------

    pub fn setting(&self, key: &str) -> Result<Option<Value>> {
        let text: Option<String> = self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
            .optional()?;
        Ok(text.and_then(|t| serde_json::from_str(&t).ok()))
    }

    pub fn set_setting(&mut self, key: &str, value: &Value) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings VALUES (?1, ?2) ON CONFLICT DO UPDATE SET value = ?2",
            params![key, value.to_string()],
        )?;
        Ok(())
    }

    // ---------- folders ----------

    /// Every folder, in name order. Nesting is by `parent`.
    pub fn folders(&self) -> Result<Vec<Folder>> {
        let mut all = self.conn.prepare_cached(
            "SELECT id, parent_id, name, (SELECT count(*) FROM projects p
             WHERE p.folder_id = folders.id AND p.trashed_at IS NULL)
             FROM folders ORDER BY name COLLATE NOCASE, id",
        )?;
        let rows = all.query_map([], |r| {
            Ok(Folder { id: id(r, 0)?, parent: maybe_id(r, 1)?, name: r.get(2)?, projects: r.get(3)? })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn create_folder(&mut self, name: &str, parent: Option<&Id>) -> Result<Id> {
        let id = Id::new();
        self.create_folder_as(&id, name, parent)?;
        Ok(id)
    }

    /// Makes a folder with an id it had before, so that whatever knew it still does.
    pub fn create_folder_as(&mut self, id: &Id, name: &str, parent: Option<&Id>) -> Result<()> {
        let name = tidy_name(name).ok_or(Error::NameNeeded)?;
        let tx = self.write()?;
        if let Some(parent) = parent {
            folder_parent(&tx, parent)?;
        }
        tx.execute(
            "INSERT INTO folders (id, parent_id, name) VALUES (?1, ?2, ?3)",
            params![id.as_str(), parent.map(Id::as_str), name],
        )?;
        Ok(tx.commit()?)
    }

    pub fn rename_folder(&mut self, folder: &Id, name: &str) -> Result<()> {
        let name = tidy_name(name).ok_or(Error::NameNeeded)?;
        let n = self
            .conn
            .execute("UPDATE folders SET name = ?2 WHERE id = ?1", params![folder.as_str(), name])?;
        found(n, "folder")
    }

    /// Moves a folder, with all it holds, into another or to the top.
    pub fn move_folder(&mut self, folder: &Id, parent: Option<&Id>) -> Result<()> {
        let tx = self.write()?;
        let mut above = parent.cloned();
        while let Some(at) = above {
            if at == *folder {
                return Err(Error::FolderLoop);
            }
            above = folder_parent(&tx, &at)?;
        }
        let n = tx.execute(
            "UPDATE folders SET parent_id = ?2 WHERE id = ?1",
            params![folder.as_str(), parent.map(Id::as_str)],
        )?;
        found(n, "folder")?;
        Ok(tx.commit()?)
    }

    /// Removes a folder. What it held moves up to the folder it was in. No project is touched.
    pub fn delete_folder(&mut self, folder: &Id) -> Result<()> {
        let tx = self.write()?;
        let parent = folder_parent(&tx, folder)?;
        let parent = parent.as_ref().map(Id::as_str);
        tx.execute(
            "UPDATE projects SET folder_id = ?2 WHERE folder_id = ?1",
            params![folder.as_str(), parent],
        )?;
        tx.execute(
            "UPDATE folders SET parent_id = ?2 WHERE parent_id = ?1",
            params![folder.as_str(), parent],
        )?;
        tx.execute("DELETE FROM folders WHERE id = ?1", [folder.as_str()])?;
        Ok(tx.commit()?)
    }

    // ---------- tags ----------

    pub fn tags(&self) -> Result<Vec<Tag>> {
        let mut all = self.conn.prepare_cached(
            "SELECT id, name, color, (SELECT count(*) FROM project_tags t JOIN projects p ON p.id = t.project_id
             WHERE t.tag_id = tags.id AND p.trashed_at IS NULL) FROM tags ORDER BY name",
        )?;
        let rows = all.query_map([], |r| {
            Ok(Tag { id: id(r, 0)?, name: r.get(1)?, color: r.get(2)?, projects: r.get(3)? })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Makes a tag, or returns the one that already has this name.
    pub fn create_tag(&mut self, name: &str, color: &str) -> Result<Id> {
        self.create_tag_as(&Id::new(), name, color)
    }

    /// Like [`Self::create_tag`], with the id it had before if it has to be made.
    pub fn create_tag_as(&mut self, tag: &Id, name: &str, color: &str) -> Result<Id> {
        let name = tidy_name(name).ok_or(Error::NameNeeded)?;
        self.conn.execute(
            "INSERT INTO tags VALUES (?1, ?2, ?3) ON CONFLICT(name) DO NOTHING",
            params![tag.as_str(), name, color],
        )?;
        Ok(self.conn.query_row("SELECT id FROM tags WHERE name = ?1", [name], |r| id(r, 0))?)
    }

    pub fn update_tag(&mut self, tag: &Id, name: &str, color: &str) -> Result<()> {
        let name = tidy_name(name).ok_or(Error::NameNeeded)?;
        let tx = self.write()?;
        let clash: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM tags WHERE name = ?1 AND id != ?2)",
            [name.as_str(), tag.as_str()],
            |r| r.get(0),
        )?;
        if clash {
            return Err(Error::BadPath(format!("There is already a tag called {name}.")));
        }
        let n = tx.execute(
            "UPDATE tags SET name = ?2, color = ?3 WHERE id = ?1",
            params![tag.as_str(), name, color],
        )?;
        found(n, "tag")?;
        for project in tagged(&tx, tag)? {
            index_details(&tx, &project)?;
        }
        Ok(tx.commit()?)
    }

    pub fn delete_tag(&mut self, tag: &Id) -> Result<()> {
        let tx = self.write()?;
        let projects = tagged(&tx, tag)?;
        tx.execute("DELETE FROM tags WHERE id = ?1", [tag.as_str()])?;
        for project in projects {
            index_details(&tx, &project)?;
        }
        Ok(tx.commit()?)
    }

    /// Gives a project exactly these tags.
    pub fn set_project_tags(&mut self, project: &Id, tags: &[Id]) -> Result<()> {
        let tx = self.write()?;
        entry(&tx, project)?;
        tx.execute("DELETE FROM project_tags WHERE project_id = ?1", [project.as_str()])?;
        for tag in tags {
            let n = tx.execute(
                "INSERT OR IGNORE INTO project_tags SELECT ?1, id FROM tags WHERE id = ?2",
                [project.as_str(), tag.as_str()],
            )?;
            if n == 0 && !tagged(&tx, tag)?.contains(project) {
                return Err(Error::NotFound("tag"));
            }
        }
        index_details(&tx, project)?;
        Ok(tx.commit()?)
    }

    // ---------- projects ----------

    /// Projects as a list shows them. Pinned ones come first.
    pub fn projects(&self, filter: &ProjectFilter) -> Result<Vec<Project>> {
        let mut list = self.load_projects(None)?;
        list.retain(|p| {
            p.trashed_at.is_some() == filter.trashed
                && filter.folder.as_ref().is_none_or(|f| p.folder == *f)
                && filter.tag.as_ref().is_none_or(|t| p.tags.contains(t))
                && filter.status.is_none_or(|s| p.status == s)
                && filter.pinned.is_none_or(|pin| p.pinned == pin)
        });
        // Name order first, so ties in the chosen order stay readable.
        list.sort_by_cached_key(|p| (p.name.to_lowercase(), p.path.clone()));
        match filter.sort {
            ProjectSort::Name => {}
            ProjectSort::LastOpened => {
                list.sort_by_key(|p| std::cmp::Reverse(p.opened_at.unwrap_or(p.added_at)));
            }
            ProjectSort::Modified => list.sort_by_key(|p| std::cmp::Reverse(p.modified_at)),
            ProjectSort::Due => list.sort_by_key(|p| (p.due.is_none(), p.due)),
            ProjectSort::Status => list.sort_by_key(|p| p.status),
        }
        list.sort_by_key(|p| !p.pinned);
        Ok(list)
    }

    pub fn project(&self, project: &Id) -> Result<Project> {
        self.load_projects(Some(project))?.pop().ok_or(Error::NotFound("project"))
    }

    fn load_projects(&self, only: Option<&Id>) -> Result<Vec<Project>> {
        let one = if only.is_some() { "WHERE p.id = ?1" } else { "WHERE ?1 IS NULL" };
        let only = only.map(Id::as_str);
        let mut tags: HashMap<String, Vec<Id>> = HashMap::new();
        let mut all = self.conn.prepare_cached(
            "SELECT project_id, tag_id FROM project_tags JOIN tags ON tags.id = tag_id
             WHERE ?1 IS NULL OR project_id = ?1 ORDER BY tags.name",
        )?;
        let mut rows = all.query([only])?;
        while let Some(r) = rows.next()? {
            tags.entry(r.get(0)?).or_default().push(id(r, 1)?);
        }
        let mut all = self.conn.prepare_cached(&format!(
            "SELECT p.id, name, path, folder_id, status, pinned, client, notes, due, devices, links, racks,
             issues, added_at, modified_at, opened_at, trashed_at, protected, missing,
             EXISTS (SELECT 1 FROM covers c WHERE c.project_id = p.id),
             (SELECT count(*) FROM tasks t WHERE t.project_id = p.id AND t.state != 'done'),
             (SELECT count(*) FROM tasks t WHERE t.project_id = p.id),
             EXISTS (SELECT 1 FROM drafts d WHERE d.project_id = p.id),
             (SELECT s.value FROM settings s WHERE s.key = 'design:' || p.id), file_hash
             FROM projects p {one}"
        ))?;
        let mut rows = all.query([only])?;
        let mut list = Vec::new();
        while let Some(r) = rows.next()? {
            let project = id(r, 0)?;
            let key = project.as_str();
            let sealer = self.sealer_for(&project, r.get(17)?);
            let count = |i| r.get::<_, Option<u32>>(i);
            let counts = match (count(9)?, count(10)?, count(11)?) {
                (Some(devices), Some(links), Some(racks)) => Some(Counts { devices, links, racks }),
                _ => None,
            };
            let (row, hash) = (r.get::<_, Option<String>>(23)?, r.get::<_, Option<Vec<u8>>>(24)?);
            let known = sides::read(row.as_deref(), hash.as_deref());
            // Until the file has been looked into, how much it holds has to do.
            let shape = counts.map(|c| {
                known.shape.unwrap_or(Shape {
                    network: c.links > 0 || (c.devices > 0 && c.racks == 0),
                    racks: c.racks > 0,
                    units: 0,
                    services: 0,
                })
            });
            list.push(Project {
                name: r.get(1)?,
                path: r.get::<_, String>(2)?.into(),
                folder: maybe_id(r, 3)?,
                tags: tags.remove(key).unwrap_or_default(),
                status: Status::from_word(&r.get::<_, String>(4)?),
                pinned: r.get(5)?,
                client: sealer.text_out("projects.client", key, r.get(6)?),
                notes: sealer.text_out("projects.notes", key, r.get(7)?),
                due: date(r, 8)?,
                counts,
                shape,
                side: known.side.filter(|_| !sealer.protected),
                ahead: if sealer.protected { Default::default() } else { known.ahead },
                open_issues: r.get(12)?,
                added_at: r.get(13)?,
                modified_at: r.get(14)?,
                opened_at: r.get(15)?,
                trashed_at: r.get(16)?,
                protected: sealer.protected,
                locked: sealer.is_locked(),
                missing: r.get(18)?,
                has_cover: r.get(19)?,
                open_tasks: r.get(20)?,
                tasks: r.get(21)?,
                has_draft: r.get(22)?,
                id: project,
            });
        }
        Ok(list)
    }

    pub fn set_pinned(&mut self, project: &Id, pinned: bool) -> Result<()> {
        let n = self
            .conn
            .execute("UPDATE projects SET pinned = ?2 WHERE id = ?1", params![project.as_str(), pinned])?;
        found(n, "project")
    }

    /// Files a project under a folder in the library. Its file does not move.
    pub fn set_project_folder(&mut self, project: &Id, folder: Option<&Id>) -> Result<()> {
        let tx = self.write()?;
        if let Some(folder) = folder {
            folder_parent(&tx, folder)?;
        }
        let n = tx.execute(
            "UPDATE projects SET folder_id = ?2 WHERE id = ?1",
            params![project.as_str(), folder.map(Id::as_str)],
        )?;
        found(n, "project")?;
        Ok(tx.commit()?)
    }

    pub fn set_status(&mut self, project: &Id, status: Status) -> Result<()> {
        let tx = self.write()?;
        change_status(&tx, project, status)?;
        Ok(tx.commit()?)
    }

    /// Replaces a project's status, client, notes and due date. A protected project
    /// must be open: `Error::Locked` otherwise.
    pub fn set_details(&mut self, project: &Id, details: &ProjectDetails) -> Result<()> {
        let sealer = self.sealer(project)?;
        if sealer.is_locked() {
            return Err(Error::Locked);
        }
        // Neither is kept with a password in it.
        let clean = |text: &Option<String>| text.as_deref().map(|t| without_secrets(t).0);
        let (client, notes) = (clean(&details.client), clean(&details.notes));
        let client = client.as_deref().and_then(tidy_name);
        let notes = notes.as_deref().filter(|n| !n.trim().is_empty());
        check_notes(notes.unwrap_or_default())?;
        let key = project.as_str();
        let tx = self.write()?;
        change_status(&tx, project, details.status)?;
        tx.execute(
            "UPDATE projects SET client = ?2, notes = ?3, due = ?4 WHERE id = ?1",
            params![
                key,
                sealer.optional_in("projects.client", key, client.as_deref())?,
                sealer.optional_in("projects.notes", key, notes)?,
                details.due.map(date_text),
            ],
        )?;
        index_details(&tx, project)?;
        Ok(tx.commit()?)
    }

    /// Forgets every number of problems that another version of the checks found.
    pub fn begin_counting(&mut self, version: &str) -> Result<()> {
        const KEY: &str = "issues-counted-by";
        if self.setting(KEY)?.as_ref().and_then(Value::as_str) != Some(version) {
            self.conn.execute("UPDATE projects SET issues = NULL", [])?;
            self.set_setting(KEY, &version.into())?;
        }
        Ok(())
    }

    /// Projects whose number of problems is not known, or what they are, though it could be:
    /// their file is there and has no password. Those opened last come first.
    pub fn uncounted(&self) -> Result<Vec<Uncounted>> {
        let mut all = self.conn.prepare_cached(
            "SELECT p.id, p.path, p.file_hash, p.issues IS NULL, s.value FROM projects p
             LEFT JOIN settings s ON s.key = 'design:' || p.id
             WHERE NOT p.protected AND NOT p.missing AND p.trashed_at IS NULL AND p.file_hash IS NOT NULL
             ORDER BY coalesce(p.opened_at, p.added_at) DESC",
        )?;
        let rows = all.query_map([], |r| {
            let of = Uncounted { project: id(r, 0)?, path: r.get::<_, String>(1)?.into(), hash: r.get(2)? };
            let row = r.get::<_, Option<String>>(4)?;
            let is_known = !r.get::<_, bool>(3)? && ahead::is_looked_at(row.as_deref(), &of.hash);
            Ok((!is_known).then_some(of))
        })?;
        Ok(rows.filter_map(Result::transpose).collect::<Result<_, _>>()?)
    }

    /// Notes how many problems were found in a file [`Self::uncounted`] named. False if the
    /// project has moved on since, as it does when it is saved or gets a password.
    pub fn count_issues(&mut self, of: &Uncounted, found: &Counted) -> Result<bool> {
        let tx = self.write()?;
        let changed = tx.execute(
            "UPDATE projects SET issues = ?3 WHERE id = ?1 AND file_hash = ?2 AND NOT protected",
            params![of.project.as_str(), of.hash, found.issues],
        )?;
        if changed > 0 {
            ahead::note(&tx, &of.project, &found.warranties, &found.faults, &of.hash)?;
        }
        tx.commit()?;
        Ok(changed > 0)
    }

    /// The number of problems the checks found, for the list to show.
    pub fn set_open_issues(&mut self, project: &Id, issues: Option<u32>) -> Result<()> {
        let n = self
            .conn
            .execute("UPDATE projects SET issues = ?2 WHERE id = ?1", params![project.as_str(), issues])?;
        found(n, "project")
    }

    /// The cover picture's bytes, as given to `set_cover`. `None` too while locked.
    pub fn cover(&self, project: &Id) -> Result<Option<Vec<u8>>> {
        let key = project.as_str();
        let body: Option<Vec<u8>> = self
            .conn
            .query_row("SELECT body FROM covers WHERE project_id = ?1", [key], |r| r.get(0))
            .optional()?;
        let Some(body) = body else { return Ok(None) };
        Ok(self.sealer(project)?.bytes_out("covers.body", key, body))
    }

    pub fn set_cover(&mut self, project: &Id, picture: Option<Vec<u8>>) -> Result<()> {
        let key = project.as_str();
        let Some(picture) = picture else {
            self.conn.execute("DELETE FROM covers WHERE project_id = ?1", [key])?;
            return Ok(());
        };
        if picture.len() > MAX_COVER {
            return Err(Error::Limit { what: "The cover picture", limit: "4 MB".into() });
        }
        if crate::vault::is_sealed(&picture) {
            return Err(Error::BadPath("The cover is not a picture.".into()));
        }
        let body = self.sealer(project)?.bytes_in("covers.body", key, picture)?;
        self.conn.execute(
            "INSERT INTO covers VALUES (?1, ?2) ON CONFLICT DO UPDATE SET body = ?2",
            params![key, body],
        )?;
        Ok(())
    }

    /// The newest activity first, for one project or for all.
    pub fn activity(&self, project: Option<&Id>, limit: usize) -> Result<Vec<Activity>> {
        let mut all = self.conn.prepare_cached(
            "SELECT project_id, at, kind, detail FROM activity
             WHERE ?1 IS NULL OR project_id = ?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows = all.query_map(params![project.map(Id::as_str), limit], |r| {
            Ok(Activity {
                project: id(r, 0)?,
                at: r.get(1)?,
                kind: ActivityKind::from_word(&r.get::<_, String>(2)?),
                detail: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    // ---------- trash ----------

    /// Puts a project in the trash. Its file stays exactly where it is.
    pub fn trash_project(&mut self, project: &Id) -> Result<()> {
        let _lock = self.edit_lock(project)?;
        self.set_trashed(project, Some(now()), ActivityKind::Trashed)
    }

    pub fn restore_project(&mut self, project: &Id) -> Result<()> {
        self.set_trashed(project, None, ActivityKind::Restored)
    }

    fn set_trashed(&mut self, project: &Id, at: Option<Millis>, kind: ActivityKind) -> Result<()> {
        let tx = self.write()?;
        let n =
            tx.execute("UPDATE projects SET trashed_at = ?2 WHERE id = ?1", params![project.as_str(), at])?;
        found(n, "project")?;
        log(&tx, project, kind, "")?;
        Ok(tx.commit()?)
    }

    /// Deletes a project in the trash for good: its file, tasks, versions and drafts.
    ///
    /// The file is deleted only if it still holds this project. Where the path is a link,
    /// the file it names is the project's file, as it is for saving, so both go.
    /// Copies elsewhere are never touched.
    pub fn delete_forever(&mut self, project: &Id) -> Result<FileFate> {
        let row = entry(&self.conn, project)?;
        if !row.trashed {
            return Err(Error::NotInTrash);
        }
        let _lock = self.edit_lock(project)?;
        let real = match dunce::canonicalize(&row.path) {
            Ok(real) => real,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                self.purge(project)?;
                return Ok(FileFate::NotFound(row.path));
            }
            Err(e) => return Err(Error::io("read", row.path, e)),
        };
        let ours = match files::read(&real) {
            Err(e) => return Err(e),
            Ok((_, stamp)) if row.hash.as_deref() == Some(&stamp.hash) => true,
            // The web app saved over it. Files of other apps are never touched.
            Ok((bytes, _)) if Origin::glance(&bytes).is_some_and(Origin::is_foreign) => false,
            Ok((bytes, _)) if crate::vault::is_protected(&bytes) => {
                Envelope::read(&bytes).is_ok_and(|e| Some(e.mark()) == row.salt)
            }
            Ok((bytes, _)) => crate::design::parse(&bytes).is_ok_and(|l| l.document.project.id == *project),
        };
        if ours {
            fs::remove_file(&real).map_err(|e| Error::io("delete", &real, e))?;
            if files::is_link(&row.path) {
                // It leads nowhere now. Left behind, it still would not hold the design.
                let _ = fs::remove_file(&row.path);
            }
        }
        self.purge(project)?;
        Ok(if ours { FileFate::Deleted } else { FileFate::Kept(row.path) })
    }

    /// Takes a project out of the catalogue, with its tasks and versions, and leaves its file alone.
    /// A file in the library folder will be found again by the next scan.
    pub fn forget_project(&mut self, project: &Id) -> Result<()> {
        let _lock = self.edit_lock(project)?;
        self.purge(project)
    }

    fn purge(&mut self, project: &Id) -> Result<()> {
        let tx = self.write()?;
        remove(&tx, project)?;
        tx.commit()?;
        // Empties the log too, so what was deleted is gone from disk.
        let _ = schema::checkpoint(&self.conn);
        Ok(())
    }

    // ---------- shared with the other modules ----------

    pub(crate) fn write(&mut self) -> Result<Transaction<'_>> {
        Ok(self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?)
    }

    pub(crate) fn edit_lock(&self, project: &Id) -> Result<EditLock> {
        // Another window may hold it for an instant, to see whether the project is open.
        for _ in 0..5 {
            match self.edit_lock_now(project) {
                Err(Error::InUse) => std::thread::sleep(Duration::from_millis(20)),
                result => return result,
            }
        }
        self.edit_lock_now(project)
    }

    pub(crate) fn edit_lock_now(&self, project: &Id) -> Result<EditLock> {
        EditLock::take(&self.data.join("locks"), self.former.as_deref(), project)
    }

    pub(crate) fn sealer(&self, project: &Id) -> Result<Sealer> {
        Ok(self.sealer_for(project, entry(&self.conn, project)?.protected))
    }

    fn sealer_for(&self, project: &Id, protected: bool) -> Sealer {
        let ring = self.keys.get(project).and_then(Weak::upgrade);
        // The file may just have been protected and the row not caught up.
        let protected = protected || ring.as_ref().is_some_and(|r| r.file.is_some());
        let usable = ring.filter(|r| !protected || r.file.is_some());
        Sealer { protected, ring: usable }
    }

    pub(crate) fn hold_keys(&mut self, project: &Id, ring: &Arc<Keyring>) {
        self.keys.retain(|_, k| k.strong_count() > 0);
        self.keys.insert(project.clone(), Arc::downgrade(ring));
    }
}

/// What a look at a file has found, for the list to tell later.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counted {
    /// How many problems the list shows.
    pub issues: u32,
    pub faults: Faults,
    warranties: Vec<Warranty>,
}

impl Counted {
    pub fn new(document: &Document, issues: u32, faults: Faults) -> Self {
        Self { issues, faults, warranties: ahead::warranties(document, now()) }
    }
}

/// A project whose problems have not been counted, and its file as the library knows it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Uncounted {
    pub project: Id,
    path: PathBuf,
    hash: Vec<u8>,
}

impl Uncounted {
    /// The design in the file. Needs no library, so others can use it meanwhile. An error if
    /// the file has changed: the next scan sees to it.
    pub fn read(&self) -> Result<Document> {
        let (bytes, stamp) = files::read(&self.path)?;
        if stamp.hash[..] != self.hash[..] {
            return Err(Error::BadProject("It has changed since it was looked at.".into()));
        }
        Ok(crate::design::parse(&bytes)?.document)
    }
}

pub(crate) fn chore_due(conn: &Connection, name: &str) -> Result<bool> {
    Ok(conn.query_row("SELECT EXISTS (SELECT 1 FROM chores WHERE name = ?1)", [name], |r| r.get(0))?)
}

fn chosen_folder(data: &Path) -> Option<PathBuf> {
    let v: Value = serde_json::from_slice(&fs::read(data.join(PLACES_FILE)).ok()?).ok()?;
    Some(v["folder"].as_str()?.into())
}

/// Only this person can look inside: other projects' names are in there.
pub(crate) fn create_private_folder(path: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path).map_err(|e| Error::io("create", path, e))
}

/// One spelling for each file, however its folder was reached, so it is never taken for a copy.
pub(crate) fn plain_path(path: &Path) -> Result<PathBuf> {
    let full = std::path::absolute(path).map_err(|e| Error::io("open", path, e))?;
    let (Some(folder), Some(name)) = (full.parent(), full.file_name()) else {
        return Err(Error::BadPath("Choose a file name.".into()));
    };
    let folder = dunce::canonicalize(folder).map_err(|e| Error::io("open", folder, e))?;
    let plain = folder.join(name);
    path_text(&plain)?;
    Ok(plain)
}

/// [`plain_path`], but for a link the file it names. A path with nothing there yet, or
/// a link that leads nowhere, stays as it is.
pub(crate) fn real_path(path: &Path) -> Result<PathBuf> {
    let plain = plain_path(path)?;
    match dunce::canonicalize(&plain) {
        Ok(real) => path_text(&real).map(PathBuf::from),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(plain),
        Err(e) => Err(Error::io("open", plain, e)),
    }
}

pub(crate) fn path_text(path: &Path) -> Result<&str> {
    path.to_str().ok_or_else(|| {
        Error::BadPath(format!("{} has characters NexMap cannot store. Rename it first.", path.display()))
    })
}

pub(crate) fn id(r: &Row, column: usize) -> rusqlite::Result<Id> {
    Ok(r.get::<_, String>(column)?.into())
}

fn maybe_id(r: &Row, column: usize) -> rusqlite::Result<Option<Id>> {
    Ok(r.get::<_, Option<String>>(column)?.map(Id::from))
}

const DATE: StaticFormatDescription = format_description!("[year]-[month]-[day]");

pub(crate) fn date_text(date: Date) -> String {
    date.format(DATE).unwrap_or_default()
}

pub(crate) fn date(r: &Row, column: usize) -> rusqlite::Result<Option<Date>> {
    Ok(r.get::<_, Option<String>>(column)?.and_then(|t| parse_date(&t)))
}

pub(crate) fn parse_date(text: &str) -> Option<Date> {
    Date::parse(text, DATE).ok()
}

pub(crate) fn found(changed: usize, what: &'static str) -> Result<()> {
    if changed == 0 { Err(Error::NotFound(what)) } else { Ok(()) }
}

pub(crate) fn check_notes(notes: &str) -> Result<()> {
    if notes.len() > MAX_NOTES {
        return Err(Error::Limit { what: "The note", limit: "256 KB".into() });
    }
    Ok(())
}

fn folder_parent(conn: &Connection, folder: &Id) -> Result<Option<Id>> {
    conn.query_row("SELECT parent_id FROM folders WHERE id = ?1", [folder.as_str()], |r| maybe_id(r, 0))
        .optional()?
        .ok_or(Error::NotFound("folder"))
}

fn tagged(conn: &Connection, tag: &Id) -> Result<Vec<Id>> {
    let mut all = conn.prepare_cached("SELECT project_id FROM project_tags WHERE tag_id = ?1")?;
    let rows = all.query_map([tag.as_str()], |r| id(r, 0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn change_status(conn: &Connection, project: &Id, status: Status) -> Result<()> {
    let word = status.word();
    let changed = conn.execute(
        "UPDATE projects SET status = ?2 WHERE id = ?1 AND status != ?2",
        params![project.as_str(), word],
    )?;
    if changed == 0 {
        return entry(conn, project).map(|_| ());
    }
    log(conn, project, ActivityKind::Status, status.label())
}

pub(crate) const ENTRY: &str = "id, path, known, trashed_at IS NOT NULL, missing, protected, salt, file_hash,
    file_len, file_mtime";

pub(crate) fn read_entry(r: &Row) -> rusqlite::Result<(Id, Entry)> {
    let entry = Entry {
        path: r.get::<_, String>(1)?.into(),
        known: r.get(2)?,
        trashed: r.get(3)?,
        missing: r.get(4)?,
        protected: r.get(5)?,
        salt: r.get(6)?,
        hash: r.get(7)?,
        len: r.get(8)?,
        mtime: r.get(9)?,
    };
    Ok((id(r, 0)?, entry))
}

pub(crate) fn entry(conn: &Connection, project: &Id) -> Result<Entry> {
    conn.prepare_cached(&format!("SELECT {ENTRY} FROM projects WHERE id = ?1"))?
        .query_row([project.as_str()], read_entry)
        .optional()?
        .map(|(_, e)| e)
        .ok_or(Error::NotFound("project"))
}

/// Takes a project, and everything kept about it, out of the catalogue.
pub(crate) fn remove(conn: &Connection, project: &Id) -> Result<()> {
    search::sync(conn, project, MatchKind::ALL, Vec::new())?;
    sides::forget(conn, project)?;
    found(conn.execute("DELETE FROM projects WHERE id = ?1", [project.as_str()])?, "project")
}

/// Notes something in a project's history. Details are left out for protected projects.
pub(crate) fn log(conn: &Connection, project: &Id, kind: ActivityKind, detail: &str) -> Result<()> {
    let id = project.as_str();
    if matches!(kind, ActivityKind::Saved | ActivityKind::Opened) {
        // A run of saves is one entry, or they would push everything else out.
        conn.prepare_cached(
            "DELETE FROM activity WHERE kind = ?2 AND at > ?3 AND id =
             (SELECT max(id) FROM activity WHERE project_id = ?1)",
        )?
        .execute(params![id, kind.word(), now() - 10 * 60_000])?;
    }
    conn.prepare_cached(
        "INSERT INTO activity (project_id, at, kind, detail)
         SELECT id, ?2, ?3, iif(protected AND ?3 != 'status', '', ?4) FROM projects WHERE id = ?1",
    )?
    .execute(params![id, now(), kind.word(), detail])?;
    conn.prepare_cached(
        "DELETE FROM activity WHERE project_id = ?1 AND id <=
         (SELECT id FROM activity WHERE project_id = ?1 ORDER BY id DESC LIMIT 1 OFFSET ?2)",
    )?
    .execute(params![id, MAX_ACTIVITY])?;
    Ok(())
}

/// Brings a project's row and index up to date with its file. Makes the row if it is new.
/// `facts` is `None` for a protected file, whose contents must not reach the catalogue.
pub(crate) fn record(
    conn: &Connection,
    project: &Id,
    path: &Path,
    stamp: &Stamp,
    salt: Option<&[u8]>,
    facts: Option<Facts>,
) -> Result<()> {
    let id = project.as_str();
    let path = path_text(path)?;
    let stem = || Path::new(path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let (name, counts, shape, items) = match facts {
        Some(f) => (f.name, Some(f.counts), Some((f.shape, f.warranties)), f.items),
        None => (stem(), None, None, Vec::new()),
    };
    let was_open: Option<bool> =
        conn.query_row("SELECT NOT protected FROM projects WHERE id = ?1", [id], |r| r.get(0)).optional()?;
    conn.prepare_cached(
        "INSERT INTO projects (id, path, name, devices, links, racks, added_at, modified_at, protected,
             salt, file_hash, file_len, file_mtime)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
         ON CONFLICT DO UPDATE SET path = ?2, name = ?3, devices = ?4, links = ?5, racks = ?6,
             issues = iif(file_hash IS ?11, issues, NULL),
             modified_at = ?8, protected = ?9, salt = ?10, file_hash = ?11, file_len = ?12,
             file_mtime = ?13, missing = 0",
    )?
    .execute(params![
        id,
        path,
        name,
        counts.map(|c| c.devices),
        counts.map(|c| c.links),
        counts.map(|c| c.racks),
        now(),
        stamp.mtime / 1_000_000,
        salt.is_some(),
        salt,
        stamp.hash,
        stamp.len,
        stamp.mtime,
    ])?;
    match shape {
        Some((shape, warranties)) => sides::note(conn, project, shape, &warranties, &stamp.hash)?,
        None => sides::forget(conn, project)?,
    }
    conn.execute("DELETE FROM copies WHERE path = ?1", [path])?;
    if salt.is_some() && was_open == Some(true) {
        // It has just become protected. What was typed is sealed once there is a key;
        // what came from the design goes now.
        conn.execute("UPDATE projects SET issues = NULL WHERE id = ?1", [id])?;
        conn.execute("UPDATE activity SET detail = '' WHERE project_id = ?1", [id])?;
        conn.execute("INSERT OR IGNORE INTO chores VALUES ('scrub')", [])?;
    }
    search::sync(conn, project, &FROM_THE_DESIGN, items)?;
    index_details(conn, project)
}

/// Indexes what a person wrote about a project. For a protected one, only its file name and tags.
/// What a search finds that is read from the design itself.
const FROM_THE_DESIGN: [MatchKind; 5] =
    [MatchKind::Device, MatchKind::Rack, MatchKind::Subnet, MatchKind::Service, MatchKind::Person];

pub(crate) fn index_details(conn: &Connection, project: &Id) -> Result<()> {
    let key = project.as_str();
    let mut items = Vec::new();
    let none = std::iter::empty;
    // Sealed values are blobs, so asking for text leaves them out whatever the flag says.
    let text = |v: Sql| if let Sql::Text(t) = v { Some(t) } else { None };
    let (name, client, notes, protected) =
        conn.query_row("SELECT name, client, notes, protected FROM projects WHERE id = ?1", [key], |r| {
            Ok((r.get::<_, String>(0)?, text(r.get(1)?), text(r.get(2)?), r.get::<_, bool>(3)?))
        })?;
    let client = client.filter(|_| !protected);
    items.push(Item::new(MatchKind::Project, None, &name, client.as_deref().into_iter()));
    let mut tags = conn
        .prepare_cached("SELECT id, name FROM tags JOIN project_tags ON tag_id = id WHERE project_id = ?1")?;
    let mut rows = tags.query([key])?;
    while let Some(r) = rows.next()? {
        items.push(Item::new(MatchKind::Tag, Some(&id(r, 0)?), &r.get::<_, String>(1)?, none()));
    }
    if !protected {
        if let Some(notes) = notes {
            items.push(Item::new(MatchKind::Notes, None, "", notes.lines()));
        }
        let mut tasks = conn.prepare_cached("SELECT id, title, notes FROM tasks WHERE project_id = ?1")?;
        let mut rows = tasks.query([key])?;
        while let Some(r) = rows.next()? {
            if let (Some(title), Some(notes)) = (text(r.get(1)?), text(r.get(2)?)) {
                let (notes, _) = watch::split(notes);
                items.push(Item::new(MatchKind::Task, Some(&id(r, 0)?), &title, notes.lines()));
            }
        }
    }
    let kinds = [MatchKind::Project, MatchKind::Notes, MatchKind::Tag, MatchKind::Task];
    search::sync(conn, project, &kinds, items)
}
