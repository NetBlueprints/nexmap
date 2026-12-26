//! Writing the list of files for a release. The app does not use this; the release
//! workflow does, through `examples/signing.rs`.

use std::{fs, io, path::Path};

use semver::Version;

use crate::{Asset, FORMAT, Kind, Manifest, Note, PublicKey, SigningKey, fetch, key, notes};

/// How many versions' notes go in, so that someone who skipped a few sees them all.
const NOTES: usize = 10;

/// The oldest systems the files are built for. `Info.plist` and the machines in the
/// release workflow decide these.
const OLDEST_MACOS: &str = "15.0";
const OLDEST_LIBC: &str = "2.35";

#[derive(Debug, thiserror::Error)]
pub enum Problem {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("{0} is not named like the files of version {1}")]
    Name(String, Version),
    #[error("there is no file for {0}")]
    Lacks(&'static str),
    #[error("the changelog has no notes for version {0}")]
    NoNotes(Version),
    #[error("{0}")]
    Unusable(#[from] crate::Error),
    #[error("{0}")]
    Json(#[from] serde_json::Error),
    #[error("the signing key cannot be read")]
    BadKey,
    #[error("no public key is compiled in. See PUBLIC_KEYS in crates/update/src/lib.rs")]
    NoPublicKey,
    #[error("the signing key does not belong to a public key in crates/update/src/lib.rs")]
    WrongKey,
}

/// Describes every package in a folder.
pub fn describe(folder: &Path, version: &Version, date: &str, changelog: &str) -> Result<Vec<u8>, Problem> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        // Anything else, such as the checksums, is not for the app.
        if !name.starts_with("nexmap-") {
            continue;
        }
        let odd = || Problem::Name(name.clone(), version.clone());
        let (kind, stem) = Kind::of(&name).ok_or_else(odd)?;
        let rest = stem.strip_prefix(&format!("nexmap-{version}-")).ok_or_else(odd)?;
        let (system, processor) = rest.split_once('-').ok_or_else(odd)?;
        let processor = match processor {
            "arm64" => "aarch64",
            "x86_64" | "aarch64" => processor,
            _ => return Err(odd()),
        };
        let needs = match kind {
            Kind::DiskImage => Some(OLDEST_MACOS),
            Kind::AppImage => Some(OLDEST_LIBC),
            // The system's own installer checks for the rest.
            _ => None,
        };
        let mut file = fs::File::open(entry.path())?;
        let hash = fetch::hash_file(&mut file)?.finish();
        files.push(Asset {
            kind: kind.word().into(),
            system: system.into(),
            processor: processor.into(),
            size: file.metadata()?.len(),
            sha256: hash.as_ref().iter().map(|b| format!("{b:02x}")).collect(),
            needs: needs.map(str::to_owned),
            name,
        });
    }
    files.sort_by(|a, b| a.name.cmp(&b.name));
    for system in ["linux", "macos", "windows"] {
        if !files.iter().any(|f| f.system == system) {
            return Err(Problem::Lacks(system));
        }
    }
    let notes: Vec<Note> = notes::entries(changelog)
        .into_iter()
        .filter_map(|e| Some(Note { version: Version::parse(e.version).ok()?, text: e.text.to_owned() }))
        .filter(|note| note.version <= *version)
        .take(NOTES)
        .collect();
    if notes.first().is_none_or(|note| note.version != *version) {
        return Err(Problem::NoNotes(version.clone()));
    }
    let manifest = Manifest {
        format: FORMAT,
        version: version.clone(),
        date: date.to_owned(),
        notes,
        files,
        signed: None,
    };
    manifest.check()?;
    let mut bytes = serde_json::to_vec_pretty(&manifest)?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// Signs the list, and makes sure that the apps already out there will believe it.
pub fn sign(bytes: &[u8], secret: &str, trusted: &[PublicKey]) -> Result<String, Problem> {
    let signature = usable(secret, trusted)?.sign(bytes);
    verify(bytes, &signature, trusted)?;
    Ok(signature)
}

/// Reads the signing key, if it is one the app trusts.
pub fn usable(secret: &str, trusted: &[PublicKey]) -> Result<SigningKey, Problem> {
    if trusted.is_empty() {
        return Err(Problem::NoPublicKey);
    }
    let key = SigningKey::read(secret).ok_or(Problem::BadKey)?;
    if key.public().is_some_and(|public| trusted.contains(&public)) {
        Ok(key)
    } else {
        Err(Problem::WrongKey)
    }
}

/// Checks a signature the way the app does, and that the app can read what it signs.
pub fn verify(bytes: &[u8], signature: &str, trusted: &[PublicKey]) -> Result<(), Problem> {
    key::verify(trusted, bytes, signature.as_bytes())?;
    Manifest::read(bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "# Changelog\n\n## 1.2.0\n\n- new\n\n## 1.1.0\n\n- old\n";

    fn folder(names: &[&str]) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        for name in names {
            fs::write(folder.path().join(name), name).unwrap();
        }
        folder
    }

    const ALL: [&str; 9] = [
        "nexmap-1.2.0-linux-x86_64.AppImage",
        "nexmap-1.2.0-linux-aarch64.deb",
        "nexmap-1.2.0-linux-x86_64.rpm",
        "nexmap-1.2.0-linux-x86_64.pkg.tar.zst",
        "nexmap-1.2.0-linux-x86_64.flatpak",
        "nexmap-1.2.0-linux-x86_64.tar.gz",
        "nexmap-1.2.0-macos-arm64.dmg",
        "nexmap-1.2.0-windows-x86_64-setup.exe",
        "SHA256SUMS",
    ];

    #[test]
    fn a_release_is_described_signed_and_read_back() {
        let folder = folder(&ALL);
        let version = Version::new(1, 2, 0);
        let bytes = describe(folder.path(), &version, "2026-02-03", LOG).unwrap();
        let read = Manifest::read(&bytes).unwrap();
        assert_eq!((read.files.len(), read.notes.len()), (8, 2));
        assert_eq!(read.file(Kind::DiskImage, "macos", "aarch64").unwrap().needs.as_deref(), Some("15.0"));
        assert!(read.file(Kind::Setup, "windows", "x86_64").is_some());
        let key = SigningKey::new().unwrap();
        let trusted = [key.public().unwrap()];
        let signature = sign(&bytes, &key.secret(), &trusted).unwrap();
        verify(&bytes, &signature, &trusted).unwrap();

        let other = SigningKey::new().unwrap();
        assert!(matches!(sign(&bytes, &other.secret(), &trusted), Err(Problem::WrongKey)));
        assert!(matches!(sign(&bytes, "", &trusted), Err(Problem::BadKey)));
        assert!(matches!(sign(&bytes, &key.secret(), &[]), Err(Problem::NoPublicKey)));
        assert!(verify(&bytes[1..], &signature, &trusted).is_err());
    }

    #[test]
    fn a_release_with_something_missing_is_refused() {
        let version = Version::new(1, 2, 0);
        let tell = |names: &[&str], log: &str| describe(folder(names).path(), &version, "2026-02-03", log);
        assert!(matches!(tell(&ALL[..7], LOG), Err(Problem::Lacks("windows"))));
        assert!(matches!(tell(&ALL, "## 1.1.0\n\n- old\n"), Err(Problem::NoNotes(_))));
        for odd in ["nexmap-1.1.0-linux-x86_64.deb", "nexmap-1.2.0-linux-mips.deb", "nexmap-1.2.0.zip"] {
            let mut names = ALL.to_vec();
            names.push(odd);
            assert!(matches!(tell(&names, LOG), Err(Problem::Name(..))), "{odd}");
        }
    }

    #[test]
    fn the_oldest_mac_is_the_one_in_the_package() {
        let plist = include_str!("../../../packaging/macos/Info.plist");
        assert!(plist.contains(&format!("<key>LSMinimumSystemVersion</key><string>{OLDEST_MACOS}</string>")));
    }
}
