//! Stands in for the app when updating is tested. The scripts in `packaging/*/update-test`
//! put it in the place of the installed program, where it goes through the same steps the
//! window does, one word at a time, without needing a screen.
//!
//!     nexmap kind             how this copy came to be here
//!     nexmap go <folder>      look, download, wait for a line, install, open
//!
//! `NEXMAP_TEST_FROM` is the version it says it is. `NEXMAP_TEST_SLOW` makes the download
//! slow enough to be interrupted. `NEXMAP_TEST_STAY` leaves the new version closed.

use std::{
    env, io,
    path::PathBuf,
    process::ExitCode,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    thread,
    time::Duration,
};

use nexmap_update::{Client, Error, Found, Install, Version, install, install::Outcome};

fn main() -> ExitCode {
    if install::begin(env::args_os()) {
        return ExitCode::SUCCESS;
    }
    let from = env::var("NEXMAP_TEST_FROM").ok().and_then(|v| Version::parse(&v).ok());
    let from = from.unwrap_or(Version::new(0, 0, 1));
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--version"] => println!("NexMap {from}"),
        ["kind"] => println!("{}", Install::here().label()),
        ["go", folder] => {
            println!("process {}", std::process::id());
            if let Err(error) = go(from, PathBuf::from(folder)) {
                println!("error {error}");
                return ExitCode::FAILURE;
            }
        }
        _ => {
            eprintln!("update kind | go <folder>");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

fn go(from: Version, folder: PathBuf) -> Result<(), Error> {
    let install = Install::here();
    println!("kind {}", install.label());
    let client = Client::new(from.clone())?;
    let Found::Newer(manifest) = client.look()? else {
        println!("newest");
        return Ok(());
    };
    println!("found {}", manifest.version);
    let asset = install.pick(&manifest)?;
    let slow = env::var_os("NEXMAP_TEST_SLOW").is_some();
    let first = AtomicU64::new(u64::MAX);
    let seen = |have| {
        if first.swap(have, Ordering::Relaxed) == u64::MAX {
            println!("begins at {have}");
        }
        if slow {
            thread::sleep(Duration::from_millis(20));
        }
    };
    let file = client.download(&manifest, asset, &folder, &seen, &AtomicBool::new(false))?;
    println!("ready {}", file.display());
    // The person reads, and presses the button when it suits them.
    let _ = io::stdin().read_line(&mut String::new());
    match install.install(&file, asset, &manifest.version, &from)? {
        Outcome::Restart(restart) => {
            println!("installed");
            if env::var_os("NEXMAP_TEST_STAY").is_some() {
                return Ok(());
            }
            if let Err(error) = restart.start() {
                println!("not opened: {error}");
            }
        }
        Outcome::ByHand { words, command, .. } => {
            println!("by hand {words}");
            println!("command {}", command.unwrap_or_default());
        }
    }
    Ok(())
}
