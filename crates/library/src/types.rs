//! The plain data the library hands out and takes in.

use std::path::PathBuf;

use nexmap_model::{Document, Id};
use time::Date;

use crate::{Ahead, Error, Watch, session::OpenProject};

/// Milliseconds since 1970, UTC.
pub type Millis = i64;

macro_rules! words {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident = $word:literal, $label:literal;)+ }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum $name { $($(#[$vmeta])* $variant,)+ }

        impl $name {
            pub const ALL: &[Self] = &[$(Self::$variant,)+];

            /// The word to show a person.
            pub fn label(self) -> &'static str {
                match self { $(Self::$variant => $label,)+ }
            }

            /// The word the catalogue stores. It never changes, so settings can keep it too.
            pub fn word(self) -> &'static str {
                match self { $(Self::$variant => $word,)+ }
            }

            /// The default for a word it does not know.
            pub fn from_word(word: &str) -> Self {
                match word { $($word => Self::$variant,)+ _ => Self::default() }
            }
        }
    };
}

words! {
    /// How far along a project is.
    Status {
        #[default] Idea = "idea", "Idea";
        Designing = "designing", "Designing";
        InReview = "in-review", "In review";
        Building = "building", "Building";
        Live = "live", "Live";
        Archived = "archived", "Archived";
    }
}

words! {
    TaskState {
        #[default] ToDo = "to-do", "To do";
        Doing = "doing", "Doing";
        Done = "done", "Done";
    }
}

words! {
    Priority {
        Low = "low", "Low";
        #[default] Normal = "normal", "Normal";
        High = "high", "High";
        Urgent = "urgent", "Urgent";
    }
}

words! {
    /// Why a version was kept.
    VersionReason {
        Named = "named", "Saved version";
        #[default] Auto = "auto", "While editing";
        Opened = "opened", "When opened";
        BeforeImport = "before-import", "Before an import";
        BeforeNexText = "before-nextext", "Before applying NexText";
        BeforeTemplate = "before-template", "Before adding a template";
        BeforeFixes = "before-fixes", "Before automatic fixes";
        BeforeRestore = "before-restore", "Before a restore";
        BeforeOverwrite = "before-overwrite", "Before replacing changes on disk";
    }
}

words! {
    ActivityKind {
        #[default] Other = "other", "Changed";
        Created = "created", "Created";
        Added = "added", "Added to the library";
        Opened = "opened", "Opened";
        Saved = "saved", "Saved";
        Renamed = "renamed", "Renamed";
        Moved = "moved", "File moved";
        Status = "status", "Status changed";
        TaskAdded = "task-added", "Task added";
        TaskDone = "task-done", "Task done";
        TaskBack = "task-back", "Task open again";
        Version = "version", "Version saved";
        Protected = "protected", "Password set";
        Unprotected = "unprotected", "Password removed";
        Trashed = "trashed", "Moved to trash";
        Restored = "restored", "Restored from trash";
        OriginalKept = "original-kept", "Original file kept";
    }
}

words! {
    /// What a search matched.
    MatchKind {
        #[default] Project = "project", "Project";
        Notes = "notes", "Notes";
        Tag = "tag", "Tag";
        Task = "task", "Task";
        Device = "device", "Device";
        Rack = "rack", "Rack";
        Subnet = "subnet", "Subnet";
        Service = "service", "Service";
        Person = "person", "Person";
    }
}

words! {
    ProjectSort {
        #[default] LastOpened = "last-opened", "Last opened";
        Name = "name", "Name";
        Modified = "modified", "Last changed";
        Due = "due", "Due date";
        Status = "status", "Status";
    }
}

words! {
    /// One side of a project. Each has a designer of its own. What people call the third and
    /// the fourth is written here and nowhere else in the app. The words that are stored do
    /// not follow it.
    Side {
        #[default] Diagram = "diagram", "Network diagram";
        Racks = "racks", "Rack design";
        Services = "services", "Lifelines";
        Floors = "floor-plans", "Whereabouts";
    }
}

/// Which sides of a project have something on them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shape {
    /// Something is drawn on the diagram, or planned for the network.
    pub network: bool,
    /// There are racks, or gear waiting for one.
    pub racks: bool,
    /// Rack units with something in them, in all racks together.
    pub units: u32,
    /// What runs on the machines, or is needed from outside.
    pub services: u32,
    /// Floors with a plan.
    pub floors: u32,
    /// It is about where things stand: there are floors, and what is drawn elsewhere came from
    /// there, as nothing is joined or in a rack.
    pub placed: bool,
}

impl Shape {
    pub fn has(self, side: Side) -> bool {
        match side {
            Side::Diagram => self.network,
            Side::Racks => self.racks,
            Side::Services => self.services > 0,
            Side::Floors => self.floors > 0,
        }
    }

    pub fn is_blank(self) -> bool {
        !self.network && !self.racks && self.services == 0 && self.floors == 0
    }

    pub fn is_both(self) -> bool {
        self.network && self.racks
    }

    /// The one side it is about, when it is about one.
    pub fn only(self) -> Option<Side> {
        let mut sides = Side::ALL.iter().copied().filter(|side| self.has(*side));
        sides.next().filter(|_| sides.next().is_none())
    }

    /// The side to open it on: the one used last, unless only the other has anything.
    pub fn opens_on(self, last: Option<Side>) -> Side {
        match (self.only(), last) {
            (Some(only), _) => only,
            // Nothing is on it any more, or it was only looked at.
            (None, Some(last)) if !self.is_blank() && !self.has(last) => {
                Side::ALL.iter().copied().find(|side| self.has(*side)).unwrap_or_default()
            }
            (None, Some(last)) => last,
            (None, None) if self.placed => Side::Floors,
            (None, None) => Side::default(),
        }
    }
}

/// How much a design holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub devices: u32,
    pub links: u32,
    pub racks: u32,
}

impl Counts {
    pub fn of(doc: &Document) -> Self {
        let n = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        Self { devices: n(doc.devices.len()), links: n(doc.links.len()), racks: n(doc.racks.len()) }
    }
}

/// One project as a list or card shows it.
#[derive(Clone, Debug)]
pub struct Project {
    pub id: Id,
    /// The file's name, without its ending, while the project is protected.
    pub name: String,
    pub path: PathBuf,
    pub folder: Option<Id>,
    pub tags: Vec<Id>,
    pub status: Status,
    pub pinned: bool,
    /// Client or site. `None` too while a protected project is locked.
    pub client: Option<String>,
    pub notes: Option<String>,
    pub due: Option<Date>,
    /// `None` for a protected project.
    pub counts: Option<Counts>,
    /// `None` for a protected project.
    pub shape: Option<Shape>,
    /// The side the person was on last. `None` until there was one.
    pub side: Option<Side>,
    pub open_issues: Option<u32>,
    pub has_cover: bool,
    /// Tasks not done, and all tasks.
    pub open_tasks: u32,
    pub tasks: u32,
    pub added_at: Millis,
    pub modified_at: Millis,
    pub opened_at: Option<Millis>,
    pub trashed_at: Option<Millis>,
    pub protected: bool,
    /// Protected, and not open in this window: its notes, tasks and versions cannot be read.
    pub locked: bool,
    /// The file was not where it was last seen.
    pub missing: bool,
    /// Work from a session that did not end with a save.
    pub has_draft: bool,
    /// What its design, as it was saved last, says about the days to come.
    pub ahead: Ahead,
}

/// Which projects to list. The default is everything outside the trash.
#[derive(Clone, Debug, Default)]
pub struct ProjectFilter {
    /// `Some(None)` is projects in no folder.
    pub folder: Option<Option<Id>>,
    pub tag: Option<Id>,
    pub status: Option<Status>,
    pub pinned: Option<bool>,
    /// Only what is in the trash.
    pub trashed: bool,
    pub sort: ProjectSort,
}

/// The details a person sets on a project, apart from its design.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectDetails {
    pub status: Status,
    pub client: Option<String>,
    pub notes: Option<String>,
    pub due: Option<Date>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Folder {
    pub id: Id,
    pub parent: Option<Id>,
    pub name: String,
    pub projects: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    pub id: Id,
    pub name: String,
    pub color: String,
    pub projects: u32,
}

/// A task. `change_task` saves what is changed in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub id: Id,
    pub project: Id,
    pub title: String,
    pub notes: String,
    pub state: TaskState,
    pub priority: Priority,
    pub due: Option<Date>,
    /// The object in the design it is about.
    pub object: Option<Id>,
    /// What NexMap watches for it, if anything.
    pub watch: Option<Watch>,
    pub created_at: Millis,
    pub done_at: Option<Millis>,
}

#[derive(Clone, Debug, Default)]
pub struct NewTask {
    pub title: String,
    pub notes: String,
    pub state: TaskState,
    pub priority: Priority,
    pub due: Option<Date>,
    pub object: Option<Id>,
    pub watch: Option<Watch>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Milestone {
    pub id: Id,
    pub project: Id,
    pub title: String,
    pub due: Option<Date>,
    pub done_at: Option<Millis>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    pub project: Id,
    pub at: Millis,
    pub kind: ActivityKind,
    /// Empty for protected projects.
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    pub id: Id,
    pub created_at: Millis,
    pub reason: VersionReason,
    /// Named versions are never dropped automatically.
    pub name: Option<String>,
    pub counts: Option<Counts>,
    /// Bytes it takes up.
    pub size: u64,
    /// Kept under a password this window does not have.
    pub locked: bool,
}

#[derive(Clone, Debug)]
pub struct DraftInfo {
    pub project: Id,
    pub project_name: String,
    pub saved_at: Millis,
}

/// Unsaved work found when a project is opened.
#[derive(Clone, Debug)]
pub struct Draft {
    pub document: Document,
    pub saved_at: Millis,
    /// The file has changed since this work began.
    pub file_changed: bool,
}

/// One thing a search found.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchHit {
    pub project: Id,
    pub project_name: String,
    pub kind: MatchKind,
    /// The device, rack, subnet, task or tag. `None` for the project itself or its notes.
    pub object: Option<Id>,
    pub title: String,
    /// The part that matched, when it was not the title.
    pub detail: Option<String>,
}

/// Another file holding a project the library already has.
#[derive(Clone, Debug, PartialEq)]
pub struct CopyFile {
    pub path: PathBuf,
    pub project: Id,
    pub original: PathBuf,
}

/// What looking through the library folder found.
#[derive(Clone, Debug, Default)]
pub struct ScanReport {
    pub added: Vec<Id>,
    pub moved: Vec<Id>,
    pub changed: Vec<Id>,
    pub missing: Vec<Id>,
    pub copies: Vec<CopyFile>,
    /// Files from the web app or another app. They were not added.
    pub left_out: Vec<LeftOut>,
    /// Files that could not be read, and why, in words for a person.
    pub problems: Vec<(PathBuf, String)>,
}

/// A project file that is not one of ours, lying in the library folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOut {
    pub path: PathBuf,
    /// It has no mark to say so, so the person may know better: `Library::add_own_file`.
    pub unclear: bool,
}

/// How the catalogue came to be when the library was opened.
#[derive(Clone, Debug, PartialEq)]
pub enum CatalogueState {
    Ready,
    /// There was none. It was made from the files in the library folder.
    New,
    /// It was damaged. It was kept at this path and a new one made from the files.
    Rebuilt {
        set_aside: PathBuf,
    },
}

/// Where a new project goes.
#[derive(Clone, Copy, Debug, Default)]
pub struct NewProject<'a> {
    pub folder: Option<&'a Id>,
    /// Absent: a file named after the project in the library folder.
    pub path: Option<&'a std::path::Path>,
    pub password: Option<&'a str>,
}

/// Whether a project is opened to change it or only to look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Edit,
    View,
}

/// A project that has just been opened.
#[derive(Debug)]
pub struct Opened {
    pub project: OpenProject,
    pub document: Document,
    /// Newer unsaved work, if a session ended without saving. Offer it; do not assume it.
    pub draft: Option<Draft>,
    /// Some notes, tasks or versions are kept under an earlier password. See `unlock_history`.
    pub history_locked: bool,
    /// The older file format this was upgraded from. The next save makes that permanent.
    pub migrated_from: Option<u32>,
    /// The newer file format of a later version that lets this one open it. What it does
    /// not know is kept.
    pub newer: Option<u32>,
    /// What had to be repaired to open it, as a sentence to show.
    pub repairs: Option<String>,
}

/// What to do when the file changed on disk since it was opened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OnConflict {
    /// Return `Error::Conflict` and write nothing.
    #[default]
    Stop,
    /// Keep the design on disk as a version, then replace it.
    /// Still stops if that file cannot be read as this project.
    Replace,
}

/// The file is saved.
#[derive(Debug)]
#[must_use]
pub struct Saved {
    /// Set when the file is safe but the catalogue could not be brought up to date.
    pub catalogue_error: Option<Error>,
    /// Set when a password was just given: catalogues kept from before, which
    /// may still hold this project's notes, tasks and versions for anyone to read. Say
    /// so, and offer `Library::delete_set_aside`.
    pub old_catalogues: Vec<SetAside>,
    /// Set when the file was in an older format until now, or had been repaired to open:
    /// where a copy of it is, exactly as it was. Say so.
    pub original: Option<PathBuf>,
    /// Set when the project got its first real name, and its file got it too: where it is now.
    pub renamed: Option<PathBuf>,
}

/// A catalogue kept from before it was replaced or upgraded. It holds whatever it held
/// then, unprotected if it was so at the time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetAside {
    pub path: PathBuf,
    pub at: Millis,
    /// In bytes.
    pub size: u64,
}

/// What became of the file of a project deleted for good.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub enum FileFate {
    Deleted,
    /// There was no file at this path. It may be on a disk that is not connected.
    NotFound(PathBuf),
    /// The file there now holds something else, so it was left alone.
    Kept(PathBuf),
}
