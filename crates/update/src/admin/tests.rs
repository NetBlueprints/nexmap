use std::{cell::Cell, io::Cursor};

use super::*;
use crate::{Asset, FORMAT, SigningKey};

/// A computer in a folder, whose package manager only writes down what it is told.
struct Computer {
    root: tempfile::TempDir,
    key: SigningKey,
}

impl Computer {
    /// One with this version of NexMap as a deb package.
    fn with(version: &str) -> Self {
        let computer = Self { root: tempfile::tempdir().unwrap(), key: SigningKey::new().unwrap() };
        for folder in ["usr/bin", "var/tmp", "var/lib/rpm", "proc"] {
            fs::create_dir_all(computer.path().join(folder)).unwrap();
        }
        computer.tool(
            "dpkg-query",
            &format!("case $1 in --search) echo \"nexmap: $2\";; *) printf '{version}';; esac"),
        );
        computer.apt("exit 0");
        computer
    }

    fn path(&self) -> &Path {
        self.root.path()
    }

    /// Written by another process. A test beside this one that starts a program at that
    /// moment would otherwise hold the file open, and it could not be run.
    fn tool(&self, name: &str, body: &str) {
        let path = self.path().join("usr/bin").join(name);
        let mut install = Command::new("install");
        install.args(["-m755", "/dev/stdin"]).arg(path).stdin(Stdio::piped());
        let mut child = install.spawn().unwrap();
        child.stdin.take().unwrap().write_all(format!("#!/bin/sh\n{body}\n").as_bytes()).unwrap();
        assert!(child.wait().unwrap().success());
    }

    /// The package tool: what it was told, what it was given, and then this.
    fn apt(&self, then: &str) {
        let at = self.path().join("log");
        let said = "for f; do :; done; echo \"$@\"; ls -ld \"${f%/*}\" | cut -c1-10; cat \"$f\"; echo; env | cut -d= -f1 | sort | tr '\\n' ' '; echo; cat";
        self.tool("apt-get", &format!("{{ {said}; }} >>'{}'\n{then}", at.display()));
    }

    fn log(&self) -> String {
        fs::read_to_string(self.path().join("log")).unwrap_or_default()
    }

    fn asset(package: &[u8], version: &str) -> Asset {
        let hash = ring::digest::digest(&ring::digest::SHA256, package);
        Asset {
            name: format!("nexmap-{version}-linux-{}.deb", std::env::consts::ARCH),
            kind: "deb".into(),
            system: "linux".into(),
            processor: std::env::consts::ARCH.into(),
            size: package.len() as u64,
            sha256: hash.as_ref().iter().map(|b| format!("{b:02x}")).collect(),
            needs: None,
        }
    }

    fn list(version: &str, files: Vec<Asset>) -> Vec<u8> {
        let list = Manifest {
            format: FORMAT,
            version: Version::parse(version).unwrap(),
            date: "2026-12-25".into(),
            notes: Vec::new(),
            files,
            signed: None,
        };
        serde_json::to_vec(&list).unwrap()
    }

    /// What the app sends for a list and a package.
    fn sent(&self, list: &[u8], package: &[u8]) -> Vec<u8> {
        stream(&self.key.sign(list), &list.len().to_string(), list, package)
    }

    fn good(&self, version: &str) -> Vec<u8> {
        self.sent(&Self::list(version, vec![Self::asset(PACKAGE, version)]), PACKAGE)
    }

    fn install(&self, sent: &[u8]) -> Result<(), Error> {
        let keys = [self.key.public().unwrap()];
        install(self.path(), &keys, &mut Cursor::new(sent), &|| {}, (2, Duration::ZERO))
    }

    /// Nothing was installed, and nothing is left.
    fn is_untouched(&self) -> bool {
        self.log().is_empty() && self.is_tidy()
    }

    fn is_tidy(&self) -> bool {
        fs::read_dir(self.path().join("var/tmp")).unwrap().next().is_none()
    }
}

const PACKAGE: &[u8] = b"a package";

fn stream(signature: &str, length: &str, list: &[u8], package: &[u8]) -> Vec<u8> {
    [format!("{}\n{length}\n", signature.trim()).as_bytes(), list, package].concat()
}

#[test]
fn a_newer_version_that_is_signed_is_installed_from_where_nobody_else_can_write() {
    let computer = Computer::with("1.0.0");
    computer.install(&computer.good("1.1.0")).unwrap();
    let log = computer.log();
    let lines: Vec<&str> = log.lines().collect();
    let name = format!("nexmap-1.1.0-linux-{}.deb", std::env::consts::ARCH);
    let place = computer.path().join("var/tmp/nexmap.");
    assert!(lines[0].starts_with(&format!("install --yes {}", place.display())), "{log}");
    assert!(lines[0].ends_with(&name) && lines[0].split(' ').count() == 3, "{log}");
    assert_eq!((lines[1], lines[2]), ("drwx------", "a package"));
    // What the shell sets by itself comes on top.
    let told: Vec<&str> =
        lines[3].split(' ').filter(|v| !["", "_", "PWD", "SHLVL", "OLDPWD"].contains(v)).collect();
    assert_eq!(told, ["HOME", "LC_ALL", "PATH"]);
    assert_eq!(lines.len(), 4, "the tool can read nothing of the stream: {log}");
    assert!(computer.is_tidy());
}

#[test]
fn nothing_is_installed_that_our_key_has_not_signed() {
    let computer = Computer::with("1.0.0");
    let list = Computer::list("1.1.0", vec![Computer::asset(PACKAGE, "1.1.0")]);
    let length = list.len().to_string();
    let theirs = SigningKey::new().unwrap();
    let ours = computer.key.sign(&list);
    let evil = Computer::list("1.1.0", vec![Computer::asset(b"evil", "1.1.0")]);
    let cases: [(&str, Vec<u8>); 9] = [
        ("another key", stream(&theirs.sign(&list), &length, &list, PACKAGE)),
        ("another list", stream(&ours, &evil.len().to_string(), &evil, b"evil")),
        ("no signature", stream("", &length, &list, PACKAGE)),
        ("half a signature", stream(&ours[..40], &length, &list, PACKAGE)),
        ("a signature of nothing", stream(&computer.key.sign(b""), &length, &list, PACKAGE)),
        ("another length", stream(&ours, &(list.len() - 1).to_string(), &list, PACKAGE)),
        ("no length", stream(&ours, "-1", &list, PACKAGE)),
        ("nothing at all", Vec::new()),
        ("no end of line", vec![b'A'; 5000]),
    ];
    for (what, sent) in cases {
        let error = computer.install(&sent).unwrap_err();
        assert!(matches!(error, Error::NotSigned), "{what}: {error}");
        assert_eq!(code(&error), 117);
        assert!(computer.is_untouched(), "{what}");
    }
    let huge = stream(&ours, "99999999999", &list, PACKAGE);
    assert!(matches!(computer.install(&huge), Err(Error::TooLarge)));
    // No key at all trusts nothing.
    let sent = computer.good("1.1.0");
    let none = install(computer.path(), &[], &mut Cursor::new(sent), &|| {}, (0, Duration::ZERO));
    assert!(matches!(none, Err(Error::NotSigned)) && computer.is_untouched());
}

#[test]
fn a_package_other_than_the_signed_one_is_refused() {
    let computer = Computer::with("1.0.0");
    let list = Computer::list("1.1.0", vec![Computer::asset(PACKAGE, "1.1.0")]);
    for package in [&b"b package"[..], b"a packag", b"a package and more", b""] {
        let error = computer.install(&computer.sent(&list, package)).unwrap_err();
        assert!(matches!(error, Error::Damaged), "{error}");
        assert_eq!(code(&error), 113);
        assert!(computer.is_untouched());
    }
    let sent = computer.sent(&list, b"");
    let cut = &sent[..sent.len() - 10];
    assert!(matches!(computer.install(cut), Err(Error::CutOff)) && computer.is_untouched());
}

#[test]
fn an_older_version_never_takes_the_place_of_a_newer_one_however_well_signed() {
    for there in ["1.1.0", "1.1.1", "2.0.0"] {
        let computer = Computer::with(there);
        // Nothing to do, and the app then opens the one that is there.
        computer.install(&computer.good("1.1.0")).unwrap();
        assert!(computer.is_untouched(), "{there}");
    }
    // One that cannot be compared stays as well.
    for there in ["", "1:1.0.0", "unknown", "1.0"] {
        let computer = Computer::with(there);
        assert!(computer.install(&computer.good("1.1.0")).is_err() && computer.is_untouched(), "{there}");
    }
}

#[test]
fn a_newer_one_that_comes_while_this_waits_stays() {
    let computer = Computer::with("1.0.0");
    let there = computer.path().join("there");
    fs::write(&there, "1.0.0").unwrap();
    let show = format!("case $1 in --search) echo \"nexmap: $2\";; *) cat '{}';; esac", there.display());
    computer.tool("dpkg-query", &show);
    computer.apt(&format!("printf 1.2.0 >'{}'; echo 'E: Could not get lock x'; exit 100", there.display()));
    computer.install(&computer.good("1.1.0")).unwrap();
    assert_eq!(computer.log().matches("install --yes").count(), 1);
    assert!(computer.is_tidy());
}

#[test]
fn only_a_file_for_this_kind_of_package_and_processor_will_do() {
    let computer = Computer::with("1.0.0");
    let good = || Computer::asset(PACKAGE, "1.1.0");
    let arch = std::env::consts::ARCH;
    let cases = [
        Asset { kind: "rpm".into(), ..good() },
        Asset { system: "windows".into(), ..good() },
        Asset { processor: "abacus".into(), ..good() },
        Asset { name: format!("nexmap-1.0.9-linux-{arch}.deb"), ..good() },
        Asset { name: format!("other-1.1.0-linux-{arch}.deb"), ..good() },
        Asset { name: "nexmap-1.1.0-linux-abacus.deb".into(), ..good() },
        Asset { name: "--reinstall.deb".into(), ..good() },
        Asset { name: "nexmap".into(), ..good() },
    ];
    for asset in cases {
        let name = format!("{} {} {}", asset.kind, asset.system, asset.name);
        let sent = computer.sent(&Computer::list("1.1.0", vec![asset]), PACKAGE);
        assert!(matches!(computer.install(&sent), Err(Error::NoFile)), "{name}");
        assert!(computer.is_untouched(), "{name}");
    }
    let odd = Asset { name: "../../etc/x.deb".into(), ..good() };
    let sent = computer.sent(&Computer::list("1.1.0", vec![odd]), PACKAGE);
    assert!(matches!(computer.install(&sent), Err(Error::Unreadable(_))) && computer.is_untouched());
}

#[test]
fn a_copy_that_is_not_our_package_is_left_alone() {
    let computer = Computer::with("1.0.0");
    // Another package has the program, or none has it.
    for said in ["echo \"nexmap-fork: $2\"", "exit 1"] {
        computer.tool("dpkg-query", said);
        assert!(matches!(computer.install(&computer.good("1.1.0")), Err(Error::NoFile)), "{said}");
        assert!(computer.is_untouched());
    }
}

#[test]
fn a_busy_package_manager_is_waited_for() {
    let computer = Computer::with("1.0.0");
    computer.apt("echo 'E: Could not get lock /var/lib/dpkg/lock-frontend' >&2; exit 100");
    let error = computer.install(&computer.good("1.1.0")).unwrap_err();
    assert!(matches!(error, Error::Busy) && code(&error) == 115);
    assert_eq!(computer.log().matches("install --yes").count(), 3);
    assert!(computer.is_tidy());

    // Rpm in use by something else shows only in the list of locks.
    computer.apt("echo 'Transaction failed: Rpm transaction failed.'; exit 1");
    let lock = computer.path().join("var/lib/rpm/.rpm.lock");
    fs::write(&lock, "").unwrap();
    let locks = |inode: u64| {
        let line = format!("1: POSIX  ADVISORY  WRITE 42 00:2d:{inode} 0 EOF\n");
        fs::write(computer.path().join("proc/locks"), line).unwrap();
    };
    let inode = fs::metadata(&lock).unwrap().ino();
    locks(inode);
    assert!(matches!(computer.install(&computer.good("1.1.0")), Err(Error::Busy)));
    locks(inode + 1);
    assert!(matches!(computer.install(&computer.good("1.1.0")), Err(Error::InstallFailed(_))));
}

#[test]
fn what_went_wrong_is_told() {
    let computer = Computer::with("1.0.0");
    computer.apt("echo 'E: You do not have enough free space in /var/cache/apt/archives/.' >&2; exit 100");
    let error = computer.install(&computer.good("1.1.0")).unwrap_err();
    assert!(matches!(error, Error::DiskFull) && code(&error) == 116);
    computer.apt("echo 'E: Held packages'; exit 100");
    match computer.install(&computer.good("1.1.0")) {
        Err(Error::InstallFailed(said)) => assert!(said.contains("E: Held packages")),
        other => panic!("{other:?}"),
    }
    fs::remove_dir(computer.path().join("var/tmp")).unwrap();
    let error = computer.install(&computer.good("1.1.0")).unwrap_err();
    assert_eq!(code(&error), 114, "{error}");
}

#[test]
fn it_says_when_it_has_read_everything() {
    let computer = Computer::with("1.0.0");
    let done = Cell::new(false);
    let keys = [computer.key.public().unwrap()];
    let mut sent = Cursor::new(computer.good("1.1.0"));
    install(computer.path(), &keys, &mut sent, &|| done.set(true), (0, Duration::ZERO)).unwrap();
    assert!(done.get());
}

#[test]
fn the_other_package_managers_are_asked_in_their_own_way() {
    let computer = Computer::with("1.0.0");
    computer.tool("dpkg-query", "exit 1");
    computer.tool("pacman", "case $1 in -Q) echo 'nexmap 1.0.0-1';; *) echo nexmap;; esac");
    assert_eq!(installed(computer.path(), Packager::Pacman).unwrap(), Version::new(1, 0, 0));
    computer.tool("rpm", "case $1 in -q) printf 1.2.3;; *) echo nexmap;; esac");
    for packager in [Packager::Dnf, Packager::Zypper] {
        assert_eq!(installed(computer.path(), packager).unwrap(), Version::new(1, 2, 3));
    }
    computer.tool("rpm", "echo 'package nexmap is not installed'; exit 1");
    assert!(installed(computer.path(), Packager::Dnf).is_err());
}

#[test]
fn the_policy_asks_every_time_and_only_for_this_helper() {
    let policy = include_str!("../../../../packaging/linux/xyz.nexmap.NexMap.policy");
    assert!(policy.contains(&format!("policykit.exec.path\">{HELPER}</annotate>")));
    assert!(policy.contains("<message>NexMap wants to install its new version</message>"));
    assert_eq!(policy.matches(">auth_admin</allow_").count(), 3);
    assert!(!policy.contains("keep") && !policy.contains(">yes<"));
    assert_eq!((policy.matches("<action ").count(), policy.matches("<annotate").count()), (1, 1));
    let script = include_str!("../../../../packaging/linux/package.sh");
    assert!(script.contains(HELPER.trim_start_matches('/')) && script.contains("usr/share/polkit-1/actions"));
}

#[test]
fn limits_of_whoever_started_it_do_not_reach_the_package_tool() {
    let limit = |current, maximum| Rlimit { current, maximum };
    assert_eq!(usually(limit(Some(20), Some(30)), FILES), limit(Some(1024), Some(1024)));
    assert_eq!(usually(limit(Some(9_999), Some(500_000)), FILES), limit(Some(1024), Some(500_000)));
    assert_eq!(usually(limit(None, None), STACK), limit(Some(STACK), None));
}
