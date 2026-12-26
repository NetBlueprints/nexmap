//! What is known about the newest version, as it is written on the release page.

use std::cmp::Ordering;

use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Error;

/// The way this file is written. An app that meets a higher number asks the person to
/// get the new version by hand.
pub const FORMAT: u64 = 1;

/// More than any release has, so that a signed mistake cannot use up memory.
const MOST_FILES: usize = 100;
const MOST_NOTES: usize = 20;
const LARGEST: u64 = 2 << 30;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u64,
    pub version: Version,
    /// The day it was made, as `2026-01-31`.
    pub date: String,
    /// What is new in this version and a few before it, newest first.
    #[serde(default)]
    pub notes: Vec<Note>,
    pub files: Vec<Asset>,
    /// As it was fetched, for whoever has to check the signature again.
    #[serde(skip)]
    pub signed: Option<Signed>,
}

/// The bytes of `update.json` and its signature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signed {
    pub list: Vec<u8>,
    pub signature: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub version: Version,
    /// Written in the Markdown that [`crate::notes`] reads.
    pub text: String,
}

/// A file to download.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asset {
    pub name: String,
    /// One of [`Kind`]'s words. Kinds from later on are passed over.
    pub kind: String,
    pub system: String,
    pub processor: String,
    pub size: u64,
    pub sha256: String,
    /// The oldest system it runs on, such as `15.0` for macOS. On Linux it is the version
    /// of the C library.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs: Option<String>,
}

/// How a file is installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    AppImage,
    Deb,
    Rpm,
    Pacman,
    Flatpak,
    Archive,
    DiskImage,
    Setup,
}

impl Kind {
    /// The kind, its word in the file, and how the names of such files end. A longer
    /// ending comes before a shorter one that it holds.
    const ALL: [(Self, &'static str, &'static str); 8] = [
        (Self::AppImage, "appimage", ".AppImage"),
        (Self::Deb, "deb", ".deb"),
        (Self::Rpm, "rpm", ".rpm"),
        (Self::Pacman, "pacman", ".pkg.tar.zst"),
        (Self::Flatpak, "flatpak", ".flatpak"),
        (Self::Archive, "archive", ".tar.gz"),
        (Self::DiskImage, "dmg", ".dmg"),
        (Self::Setup, "setup", "-setup.exe"),
    ];

    pub fn word(self) -> &'static str {
        Self::ALL.iter().find(|(kind, ..)| *kind == self).map_or("", |(_, word, _)| word)
    }

    /// The kind of a file, and its name without the ending.
    pub(crate) fn of(name: &str) -> Option<(Self, &str)> {
        Self::ALL.iter().find_map(|(kind, _, ending)| Some((*kind, name.strip_suffix(ending)?)))
    }
}

impl Manifest {
    /// Reads the file once its signature has been checked.
    pub(crate) fn read(bytes: &[u8]) -> Result<Self, Error> {
        let unreadable = |e: serde_json::Error| Error::Unreadable(e.to_string());
        let value: Value = serde_json::from_slice(bytes).map_err(unreadable)?;
        match value["format"].as_u64() {
            Some(FORMAT) => {}
            Some(later) if later > FORMAT => return Err(Error::TooOld),
            _ => return Err(Error::Unreadable("its format is not known".into())),
        }
        let manifest: Self = serde_json::from_value(value).map_err(unreadable)?;
        manifest.check()?;
        Ok(manifest)
    }

    /// The names become addresses and file names, so they hold nothing surprising.
    pub(crate) fn check(&self) -> Result<(), Error> {
        let wrong = |what: &str| Err(Error::Unreadable(what.into()));
        if self.files.len() > MOST_FILES || self.notes.len() > MOST_NOTES {
            return wrong("it lists too many files or versions");
        }
        let plain = |c: char| c.is_ascii_alphanumeric() || "._-+".contains(c);
        for file in &self.files {
            if file.name.is_empty()
                || file.name.len() > 200
                || file.name.starts_with('.')
                || !file.name.chars().all(plain)
            {
                return wrong("a file has an unusable name");
            }
            if file.size == 0 || file.size > LARGEST {
                return wrong("a file has an unlikely size");
            }
            if file.sha256.len() != 64 || !file.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
                return wrong("a file has no usable checksum");
            }
        }
        Ok(())
    }

    /// The file for a system, such as `linux` on `x86_64`.
    pub fn file(&self, kind: Kind, system: &str, processor: &str) -> Option<&Asset> {
        self.files.iter().find(|f| f.kind == kind.word() && f.system == system && f.processor == processor)
    }

    /// What is new for someone who has `version`.
    pub fn notes_since<'a>(&'a self, version: &'a Version) -> impl Iterator<Item = &'a Note> {
        self.notes.iter().filter(move |note| note.version > *version && note.version <= self.version)
    }
}

/// Compares versions of systems, such as `15.0` and `15.1.2`.
pub(crate) fn compare_systems(a: &str, b: &str) -> Ordering {
    let parts = |text: &str| text.split('.').map(|p| p.parse().unwrap_or(0)).collect::<Vec<u64>>();
    let (mut a, mut b) = (parts(a), parts(b));
    let longest = a.len().max(b.len());
    a.resize(longest, 0);
    b.resize(longest, 0);
    a.cmp(&b)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn good() -> Value {
        json!({
            "format": 1, "version": "1.2.0", "date": "2026-02-03", "later": { "ignored": true },
            "notes": [
                { "version": "1.2.0", "text": "c" }, { "version": "1.1.0", "text": "b" },
                { "version": "1.0.0", "text": "a" },
            ],
            "files": [
                { "name": "nexmap-1.2.0-linux-x86_64.hologram", "kind": "hologram", "system": "linux",
                  "processor": "x86_64", "size": 5, "sha256": "ab".repeat(32) },
                { "name": "nexmap-1.2.0-linux-x86_64.deb", "kind": "deb", "system": "linux",
                  "processor": "x86_64", "size": 5, "sha256": "ab".repeat(32) },
            ],
        })
    }

    fn read(value: &Value) -> Result<Manifest, Error> {
        Manifest::read(value.to_string().as_bytes())
    }

    #[test]
    fn what_is_new_is_what_came_after_the_version_someone_has() {
        let manifest = read(&good()).unwrap();
        let since = |v: &str| {
            let v = Version::parse(v).unwrap();
            manifest.notes_since(&v).map(|n| n.text.clone()).collect::<String>()
        };
        assert_eq!((since("1.0.0").as_str(), since("1.2.0").as_str()), ("cb", ""));
        assert!(manifest.file(Kind::Deb, "linux", "x86_64").is_some());
        assert!(manifest.file(Kind::Deb, "linux", "aarch64").is_none());
    }

    #[test]
    fn a_format_from_the_future_sends_people_to_the_download_page() {
        // Even when nothing else in it is as this version knows it.
        assert!(matches!(read(&json!({ "format": 2, "files": 3 })), Err(Error::TooOld)));
        for odd in [json!({}), json!([]), json!({ "format": 0 }), json!({ "format": "1" }), json!(null)] {
            assert!(matches!(read(&odd), Err(Error::Unreadable(_))), "{odd}");
        }
    }

    #[test]
    fn names_that_could_leave_the_folder_are_refused() {
        for name in ["../nexmap", "a/b", "", ".hidden", "a b", "a\\b", "nexmap?x=1", "C:x"] {
            let mut value = good();
            value["files"][1]["name"] = name.into();
            assert!(matches!(read(&value), Err(Error::Unreadable(_))), "{name}");
        }
        for (key, bad) in [("size", json!(0)), ("size", json!(u64::MAX)), ("sha256", json!("12"))] {
            let mut value = good();
            value["files"][0][key] = bad;
            assert!(read(&value).is_err());
        }
    }

    #[test]
    fn systems_are_compared_by_number() {
        assert_eq!(compare_systems("15.0", "15"), Ordering::Equal);
        assert_eq!(compare_systems("2.35", "2.4"), Ordering::Greater);
        assert_eq!(compare_systems("14.7.1", "15.0"), Ordering::Less);
    }
}
