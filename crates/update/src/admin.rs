//! What runs as the administrator to install a new version on Linux.
//!
//! Any program of the person's can ask for this, and the question for the password then
//! says that NexMap wants to install its new version. So whoever asks, nothing else may
//! come of it. This believes nothing it is told: it takes no arguments and no environment,
//! opens no file it is pointed at, and reads one stream from whoever started it:
//!
//! ```text
//! the signature of update.json, on one line
//! the length of update.json, on one line
//! update.json
//! the package
//! ```
//!
//! The signature has to be by a key that is built in, and the version newer than the one
//! that is installed. Which package it is, how it is checked and what installs it follow
//! from that and from this computer. The package is checked in memory, and written to
//! where only the administrator can write.

use std::{
    fs,
    io::{BufRead, Read as _, Write as _},
    os::unix::fs::{MetadataExt as _, PermissionsExt as _},
    path::Path,
    process::{Command, ExitCode, Output, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

use rustix::process::{Resource, Rlimit};
use semver::Version;

use crate::{
    Error, Manifest, PublicKey, fetch,
    install::{Around, Install, Packager, System, find},
    key,
    manifest::Kind,
};

/// Where the packages put it. `packaging/linux` has the same in two places.
pub const HELPER: &str = "/usr/libexec/nexmap/install-update";
/// What makes the system ask in our words. Without it, it would show the path of the helper.
pub const POLICY: &str = "/usr/share/polkit-1/actions/xyz.nexmap.NexMap.policy";

const LARGEST_MANIFEST: usize = 1 << 20;
/// How long the stream may take. The app has all of it ready.
const PATIENCE: Duration = Duration::from_secs(300);
/// How often it tries while another program is installing something, and how far apart.
const TRIES: (u32, Duration) = (12, Duration::from_secs(5));

/// Files open at once, and bytes for the stack, as a system usually has them.
const FILES: u64 = 1024;
const STACK: u64 = 8 * 1024 * 1024;

/// A limit as it usually is, with at least as much room above it as there was.
fn usually(now: Rlimit, usual: u64) -> Rlimit {
    Rlimit { current: Some(usual), maximum: now.maximum.map(|most| most.max(usual)) }
}

/// The whole program.
pub fn main() -> ExitCode {
    if std::env::args_os().len() > 1 || !rustix::process::geteuid().is_root() {
        eprintln!("NexMap starts this by itself to install a new version. It takes no arguments.");
        return ExitCode::FAILURE;
    }
    // Whoever started this chose these. Closing their terminal must not stop it halfway.
    rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o022));
    let _ = rustix::process::setsid();
    // A limit on what may be written would stop the package tool in the middle of its work.
    let unlimited = Rlimit { current: None, maximum: None };
    let limited = [Resource::Fsize, Resource::Cpu, Resource::As, Resource::Data];
    if limited.into_iter().any(|limit| rustix::process::setrlimit(limit, unlimited).is_err()) {
        println!("This session may not use enough of the computer to install anything.");
        return ExitCode::FAILURE;
    }
    // These have a usual size instead: with no limit at all some tools go through every number
    // that a file could have.
    for (limit, usual) in [(Resource::Nofile, FILES), (Resource::Stack, STACK)] {
        let set = usually(rustix::process::getrlimit(limit), usual);
        if rustix::process::setrlimit(limit, set).is_err() {
            println!("This session may not use enough of the computer to install anything.");
            return ExitCode::FAILURE;
        }
    }
    let _ = std::env::set_current_dir("/");
    static ALL_READ: AtomicBool = AtomicBool::new(false);
    thread::spawn(|| {
        thread::sleep(PATIENCE);
        // Nothing has been written yet, so there is nothing to tidy away.
        if !ALL_READ.load(Ordering::Relaxed) {
            std::process::exit(code(&Error::CutOff).into());
        }
    });
    let all_read = || ALL_READ.store(true, Ordering::Relaxed);
    let input = &mut std::io::stdin().lock();
    match install(Path::new("/"), &PublicKey::ours(), input, &all_read, TRIES) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let words = match &error {
                Error::InstallFailed(said) => said.clone(),
                other => other.to_string(),
            };
            // The app may be gone by now.
            let _ = writeln!(std::io::stdout(), "{words}");
            code(&error).into()
        }
    }
}

/// The same numbers as the way without this helper, which `install::administered` reads.
fn code(error: &Error) -> u8 {
    match error {
        Error::Damaged | Error::CutOff => 113,
        Error::Disk { .. } => 114,
        Error::Busy => 115,
        Error::DiskFull => 116,
        Error::NotSigned => 117,
        _ => 1,
    }
}

fn install(
    root: &Path,
    keys: &[PublicKey],
    input: &mut impl BufRead,
    all_read: &dyn Fn(),
    (mut tries, pause): (u32, Duration),
) -> Result<(), Error> {
    let signature = line(input)?;
    let length: usize = line(input)?.parse().map_err(|_| Error::NotSigned)?;
    if length > LARGEST_MANIFEST {
        return Err(Error::TooLarge);
    }
    let list = read(input, length as u64)?;
    if list.len() != length {
        return Err(Error::CutOff);
    }
    key::verify(keys, &list, signature.as_bytes())?;
    let manifest = Manifest::read(&list)?;

    let here = Install::tell(&Around {
        system: System::Linux,
        exe: root.join("usr/bin/nexmap"),
        root: root.into(),
        var: &|_| None,
        ask: &|program, args| ask(root, program, args),
        entry: &|_| None,
        package: &|| None,
    });
    let Install::Package(packager) = here else { return Err(Error::NoFile) };
    if installed(root, packager)? >= manifest.version {
        // Somebody was faster, and this never puts an older one in place.
        return Ok(());
    }
    let asset = here.pick(&manifest)?;
    let ending = Kind::of(&asset.name).map(|(_, stem)| stem);
    let ours = format!("nexmap-{}-linux-{}", manifest.version, std::env::consts::ARCH);
    if ending != Some(&ours) {
        return Err(Error::NoFile);
    }

    // One byte more than it should be, so that a longer file does not pass for this one.
    let package = read(input, asset.size + 1)?;
    all_read();
    if !fetch::is_these(&package, asset) {
        return Err(Error::Damaged);
    }
    let copying = "copy the download to a safe place";
    let only_mine = fs::Permissions::from_mode(0o700);
    let folder = tempfile::Builder::new()
        .prefix("nexmap.")
        .permissions(only_mine)
        .tempdir_in(root.join("var/tmp"))
        .map_err(Error::disk(copying))?;
    let file = folder.path().join(&asset.name);
    fs::write(&file, &package).map_err(Error::disk(copying))?;
    drop(package);

    loop {
        // Asked each time: another program may have installed a newer one while this waited.
        if installed(root, packager)? >= manifest.version {
            return Ok(());
        }
        let mut command = tool(root, packager.tool())
            .ok_or_else(|| Error::InstallFailed(format!("It has no {}.", packager.tool())))?;
        let done = command.args(packager.args()).arg(&file).output();
        let done = done.map_err(Error::disk("start the installation"))?;
        if done.status.success() {
            return Ok(());
        }
        let said = words(&done);
        if !is_busy(root, &said) {
            return Err(if is_full(&said) { Error::DiskFull } else { Error::InstallFailed(said) });
        }
        if tries == 0 {
            return Err(Error::Busy);
        }
        tries -= 1;
        thread::sleep(pause);
    }
}

fn line(input: &mut impl BufRead) -> Result<String, Error> {
    let mut line = Vec::new();
    let read = input.take(200).read_until(b'\n', &mut line).map_err(|_| Error::CutOff)?;
    match String::from_utf8(line) {
        Ok(line) if read > 0 && line.ends_with('\n') => Ok(line.trim_end().to_owned()),
        _ => Err(Error::NotSigned),
    }
}

fn read(input: &mut impl BufRead, most: u64) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    input.take(most).read_to_end(&mut bytes).map_err(|_| Error::CutOff)?;
    Ok(bytes)
}

/// A program of the system's, with nothing of ours or of whoever started this.
fn tool(root: &Path, name: &str) -> Option<Command> {
    let mut command = Command::new(find(root, name)?);
    command
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        // So that what it says can be read here, and matches the app's own language.
        .env("LC_ALL", "C.UTF-8")
        .env("HOME", "/root")
        .stdin(Stdio::null());
    Some(command)
}

fn ask(root: &Path, program: &str, args: &[&str]) -> Option<String> {
    let done = tool(root, program)?.args(args).output().ok()?;
    done.status.success().then(|| String::from_utf8_lossy(&done.stdout).into_owned())
}

/// The version the package manager has on record. Without one, nothing is installed.
fn installed(root: &Path, packager: Packager) -> Result<Version, Error> {
    let said = match packager {
        Packager::Apt => ask(root, "dpkg-query", &["-W", "-f", "${Version}", "nexmap"]),
        Packager::Dnf | Packager::Zypper => ask(root, "rpm", &["-q", "--qf", "%{VERSION}", "nexmap"]),
        // "nexmap 1.2.3-1", where the last number counts the packages of one version.
        Packager::Pacman => ask(root, "pacman", &["-Q", "nexmap"])
            .and_then(|said| Some(said.trim().strip_prefix("nexmap ")?.rsplit_once('-')?.0.to_owned())),
    };
    said.and_then(|said| Version::parse(said.trim()).ok())
        .ok_or_else(|| Error::InstallFailed("It does not say which version of NexMap it has.".into()))
}

fn words(done: &Output) -> String {
    [&done.stdout, &done.stderr].map(|bytes| String::from_utf8_lossy(bytes).into_owned()).join("\n")
}

fn has(said: &str, any: &[&str]) -> bool {
    let said = said.to_lowercase();
    any.iter().any(|words| said.contains(words))
}

fn is_busy(root: &Path, said: &str) -> bool {
    let busy = [
        "could not get lock",
        "unable to acquire the dpkg",
        "unable to lock",
        "is locked by",
        "transaction lock",
    ];
    // Dnf does not say that rpm is in use by something else, only that it failed.
    let rpm = || {
        let inode = fs::metadata(root.join("var/lib/rpm/.rpm.lock")).ok()?.ino();
        Some(fs::read_to_string(root.join("proc/locks")).ok()?.contains(&format!(":{inode} ")))
    };
    has(said, &busy) || rpm() == Some(true)
}

fn is_full(said: &str) -> bool {
    has(
        said,
        &[
            "no space left",
            "quota exceeded",
            "enough free space",
            "enough free disk space",
            "not enough space",
            "not enough disk space",
            "more space needed",
        ],
    )
}

#[cfg(test)]
mod tests;
