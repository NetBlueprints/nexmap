//! What a Flatpak may read. Files from other folders reach it only through the system's own window
//! for files. One that is dropped, or named when NexMap starts, looks as if it had gone.

use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};

/// What to say about such a file. The name of the button that helps comes after it.
pub const HIDDEN: &str = "NexMap may not read that folder. Use";

/// The folders it may read, for a NexMap that may not read them all.
static SEEN: OnceLock<Vec<PathBuf>> = OnceLock::new();

/// Finds out whether NexMap is closed off. Call it once, at start-up.
pub fn look() {
    if Path::new("/.flatpak-info").exists() {
        confine_to(nexmap_library::documents().into_iter().collect());
    }
}

/// Takes it that only these folders can be read.
pub fn confine_to(folders: Vec<PathBuf>) {
    let _ = SEEN.set(folders);
}

/// Whether a file is out of reach, rather than gone.
pub fn hides(path: &Path) -> bool {
    SEEN.get().is_some_and(|seen| hidden(path, seen))
}

fn hidden(path: &Path, seen: &[PathBuf]) -> bool {
    !path.exists() && !seen.iter().any(|folder| path.starts_with(folder))
}

#[cfg(test)]
mod tests {
    use super::hidden;

    #[test]
    fn a_file_out_of_reach_is_told_from_one_that_has_gone() {
        let dir = tempfile::tempdir().unwrap();
        let documents = dir.path().join("Documents");
        let seen = [documents.clone()];
        assert!(hidden(&dir.path().join("Pictures/logo.svg"), &seen));
        assert!(!hidden(&documents.join("gone.nexmap"), &seen));
        // What the system's own window gives stands elsewhere, and is there.
        assert!(!hidden(dir.path(), &seen));
    }
}
