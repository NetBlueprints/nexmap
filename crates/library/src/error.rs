use std::{
    io,
    path::{Path, PathBuf},
};

use nexmap_model::Id;

/// The result of any library call.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Why a library call did not go through. Every message can be shown to a person.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("That {0} is no longer in the library.")]
    NotFound(&'static str),
    #[error("The file {} could not be found. It may have been moved, renamed or deleted.", path.display())]
    FileMissing { path: PathBuf },
    #[error("There is already a file at {}. Choose another name.", path.display())]
    FileExists { path: PathBuf },
    /// The file is not what was last read or written. Nothing was overwritten.
    #[error("{} was changed by something else since you opened it. Nothing was overwritten.", path.display())]
    Conflict { path: PathBuf },
    #[error("This project is open in another NexMap window. Close it there first.")]
    InUse,
    /// The one from the installer, while this one is from the Store, or the other way round.
    #[error(
        "Another NexMap is open that keeps its own list of projects. Close it, then open this one again. Everything in its list comes along."
    )]
    OpenElsewhere,
    #[error("This project is open to view only, so it cannot be changed here.")]
    ViewOnly,
    /// Another file already holds this project.
    #[error("{} is a copy of {}. Make it a separate project to work on both.", path.display(), original.display())]
    Copy { path: PathBuf, original: PathBuf, project: Id },
    #[error("You do not have permission to change {}. Nothing was written. Save it somewhere else.", path.display())]
    ReadOnly { path: PathBuf },
    #[error("There is not enough space to save {}. The file that was there is unchanged.", path.display())]
    DiskFull { path: PathBuf },
    #[error("This project is protected. Enter its password to open it.")]
    PasswordNeeded,
    #[error("That password does not open this file.")]
    WrongPassword,
    #[error("Choose a password of at least {0} characters.")]
    PasswordTooShort(usize),
    /// Marked by the web app. There is no way round it.
    #[error(
        "{} was made with the NexMap web app. Projects from the web app and from NexMap for the desktop do not work with each other. Open it in the web app.",
        name(path)
    )]
    FromWeb { path: PathBuf },
    #[error(
        "{} was made with a different app, so NexMap for the desktop does not open it. Open it in the app it was made with.",
        name(path)
    )]
    FromElsewhere { path: PathBuf },
    /// There is no mark, and it is not in the library. If the person says that it is a
    /// desktop project, `add_own_file`, `read_own_file` or `vouch_for` lets it in.
    #[error(
        "{} was most likely made with the NexMap web app. Projects from the web app and from NexMap for the desktop do not work with each other.",
        name(path)
    )]
    UnclearOrigin { path: PathBuf },
    #[error(
        "{} is a project from the NexMap web app or another app, so it was not replaced. Pick another name.",
        name(path)
    )]
    NotReplaced { path: PathBuf },
    #[error("This protected file is damaged and could not be read.")]
    DamagedEnvelope,
    #[error("This file was protected by a newer NexMap. Update NexMap to open it.")]
    NewerEnvelope,
    #[error("{0}")]
    BadProject(String),
    #[error("{what} is over the limit of {limit}.")]
    Limit { what: &'static str, limit: String },
    #[error("This project is locked. Open it with its password first.")]
    Locked,
    #[error("This project is in the trash. Restore it first.")]
    InTrash,
    #[error("Move the project to the trash before deleting it for good.")]
    NotInTrash,
    #[error("The design has a different project id from the one that is open.")]
    WrongProject,
    #[error("A folder cannot be moved inside itself.")]
    FolderLoop,
    #[error("Enter a name.")]
    NameNeeded,
    #[error("{0}")]
    BadPath(String),
    #[error("The project catalogue is damaged. Close every NexMap window and start again to rebuild it.")]
    CatalogueDamaged,
    #[error("The project catalogue was made by a newer NexMap. Update NexMap to use it.")]
    NewerCatalogue,
    #[error("The project catalogue is busy in another window. Try again.")]
    CatalogueBusy,
    #[error(
        "The list of your projects could not be written, most likely because the disk is full. Your files are as they were. Make room, and try again."
    )]
    CatalogueNoRoom,
    #[error("The project catalogue could not be used: {0}")]
    Catalogue(rusqlite::Error),
    #[error("Could not {action} {}: {source}", path.display())]
    Io { action: &'static str, path: PathBuf, source: io::Error },
    #[error("This computer could not supply random numbers, so nothing was encrypted.")]
    NoRandom,
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        use rusqlite::ErrorCode::*;
        match e.sqlite_error_code() {
            Some(DatabaseCorrupt | NotADatabase) => Self::CatalogueDamaged,
            Some(DatabaseBusy | DatabaseLocked) => Self::CatalogueBusy,
            // Without room for the files beside it, SQLite speaks of the disk and not of the room.
            Some(DiskFull | SystemIoFailure) => Self::CatalogueNoRoom,
            _ => Self::Catalogue(e),
        }
    }
}

/// What the person calls the file.
fn name(path: &Path) -> std::borrow::Cow<'_, str> {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy()
}

impl Error {
    pub(crate) fn io(action: &'static str, path: impl Into<PathBuf>, source: io::Error) -> Self {
        use io::ErrorKind::*;
        let path = path.into();
        match source.kind() {
            NotFound => Self::FileMissing { path },
            AlreadyExists => Self::FileExists { path },
            PermissionDenied | ReadOnlyFilesystem if action != "read" => Self::ReadOnly { path },
            StorageFull | QuotaExceeded | FileTooLarge => Self::DiskFull { path },
            _ => Self::Io { action, path, source },
        }
    }
}
