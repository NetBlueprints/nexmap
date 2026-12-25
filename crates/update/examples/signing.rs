//! Keys and signatures for releases. `docs/RELEASING.md` says when to use which.
//!
//! signing new-key <file>                             makes a key pair
//! signing check-key                                  UPDATE_SIGNING_KEY is one the app trusts
//! signing describe <folder> <version> <date> <changelog>   writes <folder>/update.json
//! signing sign <update.json>                         writes the signature beside it
//! signing verify <update.json>                       checks both, as the app does

use std::{
    env,
    error::Error,
    fs::{self, OpenOptions},
    io::Write as _,
    path::Path,
};

use nexmap_update::{PublicKey, SigningKey, Version, publish};

const USAGE: &str = "usage: signing new-key <file> | check-key | describe <folder> <version> <date> <changelog> | sign <update.json> | verify <update.json>";

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let trusted = PublicKey::ours();
    match args.as_slice() {
        ["new-key", file] => new_key(file)?,
        ["check-key"] => {
            publish::usable(&secret()?, &trusted)?;
            println!("The signing key is one the app trusts.");
        }
        ["describe", folder, version, date, changelog] => {
            let changelog = fs::read_to_string(changelog)?;
            let folder = Path::new(folder);
            let bytes = publish::describe(folder, &Version::parse(version)?, date, &changelog)?;
            fs::write(folder.join("update.json"), bytes)?;
        }
        ["sign", file] => {
            let signature = publish::sign(&fs::read(file)?, &secret()?, &trusted)?;
            fs::write(format!("{file}.sig"), signature)?;
        }
        ["verify", file] => {
            publish::verify(&fs::read(file)?, &fs::read_to_string(format!("{file}.sig"))?, &trusted)?;
            println!("The app will believe {file}.");
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

fn secret() -> Result<String, Box<dyn Error>> {
    match env::var("UPDATE_SIGNING_KEY") {
        Ok(key) if !key.trim().is_empty() => Ok(key),
        _ => Err("UPDATE_SIGNING_KEY is not set. docs/RELEASING.md says how to make it".into()),
    }
}

fn new_key(file: &str) -> Result<(), Box<dyn Error>> {
    let key = SigningKey::new().ok_or("the system gave no randomness")?;
    let public = key.public().ok_or("the key could not be read back")?;
    // Never over a key that is there: losing that one would strand everybody.
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(file)?.write_all(format!("{}\n", key.secret()).as_bytes())?;
    println!("The private key is in {file}. Keep a copy somewhere safe and offline.\n");
    println!("1. Put the public key in PUBLIC_KEYS in crates/update/src/lib.rs:\n\n    \"{public}\"\n");
    println!("2. Give the private key to the release workflow:\n");
    println!("    gh secret set UPDATE_SIGNING_KEY --env release --repo NetBlueprints/nexmap < {file}");
    Ok(())
}
