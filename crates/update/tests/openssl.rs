//! Releases are signed by a script with openssl, away from anything that is built. What it
//! writes has to be what the app believes.

#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)]

use std::{fs, path::Path, process::Command};

use nexmap_update::{PublicKey, SigningKey, publish};

/// Runs the script with a key of its own, over a source that trusts `trusted`.
fn sign(folder: &Path, what: &str, key: &str, trusted: &[PublicKey]) -> bool {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/release/sign.sh");
    let keys: Vec<String> = trusted.iter().map(|key| format!("\"{key}\"")).collect();
    // As the formatter leaves it.
    let source = format!(
        "// \"{}\"\npub const PUBLIC_KEYS: &[&str] =\n    &[{}];\n\npub const NEXT: &str = \"x\";\n",
        SigningKey::new().unwrap().public().unwrap(),
        keys.join(", ")
    );
    let (lib, list) = (folder.join("lib.rs"), folder.join("update.json"));
    fs::write(&lib, source).unwrap();
    let mut command = Command::new(script);
    command.arg(what).arg(lib).env("UPDATE_SIGNING_KEY", key);
    if what == "sign" {
        command.arg(list);
    }
    let done = command.output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
    assert!(key.is_empty() || !said.contains(key.trim()), "the key is never shown");
    done.status.success()
}

#[test]
fn the_app_believes_what_openssl_signs() {
    let folder = tempfile::tempdir().unwrap();
    let list = folder.path().join("update.json");
    let sig = folder.path().join("update.json.sig");
    let bytes = r#"{"format":1,"version":"1.2.0","date":"2026-02-03","files":[]}"#;
    for size in [0, 5_000, 200_000] {
        fs::write(&list, format!("{bytes}{}", " ".repeat(size))).unwrap();
        let (key, other) = (SigningKey::new().unwrap(), SigningKey::new().unwrap());
        let trusted = [other.public().unwrap(), key.public().unwrap()];
        assert!(sign(folder.path(), "check", &key.secret(), &trusted));
        assert!(sign(folder.path(), "sign", &format!("{}\n", key.secret()), &trusted));
        let (bytes, written) = (fs::read(&list).unwrap(), fs::read_to_string(&sig).unwrap());
        publish::verify(&bytes, &written, &trusted).unwrap();
        // The same as our own tool writes, to the byte.
        assert_eq!(written, key.sign(&bytes));
        assert!(publish::verify(&bytes, &written, &trusted[..1]).is_err());
        fs::remove_file(&sig).unwrap();
    }
}

#[test]
fn a_key_the_app_does_not_know_signs_nothing() {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("update.json"), "{}").unwrap();
    let (key, other) = (SigningKey::new().unwrap(), SigningKey::new().unwrap());
    let (secret, trusted) = (key.secret(), [other.public().unwrap()]);
    for (key, trusted) in
        [(secret.as_str(), &trusted[..]), (&secret, &[]), ("", &trusted), ("AAAA", &trusted), ("!", &trusted)]
    {
        for what in ["check", "sign"] {
            assert!(!sign(folder.path(), what, key, trusted), "{what} {key}");
        }
    }
    assert!(!folder.path().join("update.json.sig").exists());
}
