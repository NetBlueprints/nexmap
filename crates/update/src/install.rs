//! Putting a new version in place of this one, in the way this one was installed.
//!
//! The order is always the same: check the file again, put the new version beside the old
//! one, see that it starts, and only then let it take the old one's place. Whatever goes
//! wrong before that leaves the old one as it was.

use std::{
    env,
    ffi::OsString,
    fs,
    io::{self, IsTerminal as _, Read as _},
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

use semver::Version;

use crate::{Asset, Error, Kind, Manifest, fetch, manifest::compare_systems, starts};

/// The first word after the app's name when it is opened by the version before it.
const AFTER: &str = "--after-update";
/// The same for the copy that runs the Windows installer.
const FINISH: &str = "--finish-update";
/// What the folder of downloads says about an update under way.
pub(crate) const RECORD: &str = "nexmap-updating-to";
const HELPER: &str = "nexmap-helper.exe";
/// Inno Setup's entry for the app, as `AppId` in `nexmap.iss` names it.
#[cfg(any(windows, test))]
const UNINSTALL: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{6C1C1B0E-6F0B-4B7C-9B0D-0F6E6B2E51A7}_is1";
/// Where every package puts the app.
const PACKAGED: &str = "/usr/bin/nexmap";
/// How long a new version may take to say its name.
const START: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Linux,
    Mac,
    Windows,
}

impl System {
    pub fn here() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else if cfg!(windows) {
            Self::Windows
        } else {
            Self::Linux
        }
    }

    /// The word for it in the list of files.
    pub fn word(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Mac => "macos",
            Self::Windows => "windows",
        }
    }
}

/// The tool that looks after packages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Packager {
    Apt,
    Dnf,
    Zypper,
    Pacman,
}

impl Packager {
    pub(crate) fn tool(self) -> &'static str {
        match self {
            Self::Apt => "apt-get",
            Self::Dnf => "dnf",
            Self::Zypper => "zypper",
            Self::Pacman => "pacman",
        }
    }

    /// What it is told, ahead of the file. The signature on the list of files stands in for
    /// one on the package, so the tools are told not to ask for that.
    pub(crate) fn args(self) -> &'static [&'static str] {
        match self {
            Self::Apt => &["install", "--yes"],
            Self::Dnf => &["install", "--assumeyes"],
            Self::Zypper => &["--non-interactive", "install", "--allow-unsigned-rpm"],
            Self::Pacman => &["--upgrade", "--noconfirm"],
        }
    }
}

/// Whom a copy on Windows was installed for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    /// Only an administrator can change it.
    Everyone,
    Me,
    /// Windows has no entry for it here. The installer looks for itself, and takes what
    /// it was told the last time.
    Unknown,
}

/// How this copy of NexMap came to be on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Install {
    AppImage(PathBuf),
    /// The `.app`. A Mac may run it from a hidden, read-only place until it is moved.
    MacApp {
        bundle: PathBuf,
        hidden: bool,
    },
    Setup {
        exe: PathBuf,
        who: Who,
    },
    Package(Packager),
    /// The Microsoft Store looks after it, new versions and all.
    Store,
    Flatpak,
    /// A system whose own files cannot be changed while it runs.
    Fixed,
    /// Unpacked by hand, or built from source.
    Archive,
}

/// What there is to tell one kind of installation from another.
pub struct Around<'a> {
    pub system: System,
    pub exe: PathBuf,
    /// The top of the file system.
    pub root: PathBuf,
    pub var: &'a dyn Fn(&str) -> Option<OsString>,
    /// Runs a program and gives what it printed, if it succeeded.
    pub ask: &'a dyn Fn(&str, &[&str]) -> Option<String>,
    /// The folder that Windows says NexMap is installed in, for everyone or for this
    /// person. There can be one of each.
    pub entry: &'a dyn Fn(Who) -> Option<String>,
    /// The folder of the package that Windows runs this program as, if it is one.
    pub package: &'a dyn Fn() -> Option<PathBuf>,
}

/// Whether Windows runs this as part of a package, which gives it an AppData of its own. That
/// is so for a NexMap from the Microsoft Store, and could be for any that a packaged program opens.
pub fn is_packaged() -> bool {
    package().is_some()
}

/// Whether this copy came as a package, as the Microsoft Store brings it.
pub fn is_from_store() -> bool {
    package().is_some_and(|folder| {
        env::current_exe().and_then(dunce::canonicalize).is_ok_and(|exe| is_inside(&exe, &folder))
    })
}

/// Windows' own word on it, which a file or a setting cannot copy. A program opened by a
/// packaged one could be given that one's name, so it has to be in the package as well.
/// `exe` is in the plain form. The folder may lead to one on another drive.
fn is_inside(exe: &Path, folder: &Path) -> bool {
    let plain = |path: &Path| dunce::simplified(path).to_string_lossy().replace('/', r"\").to_lowercase();
    [folder.to_owned(), dunce::canonicalize(folder).unwrap_or_default()].iter().any(|folder| {
        let folder = plain(folder);
        let folder = folder.trim_end_matches('\\');
        !folder.is_empty() && plain(exe).strip_prefix(folder).is_some_and(|rest| rest.starts_with('\\'))
    })
}

#[cfg(windows)]
fn package() -> Option<PathBuf> {
    use windows_sys::Win32::{Foundation::ERROR_SUCCESS, Storage::Packaging::Appx::GetCurrentPackagePath};
    /// Longer than any path that Windows gives a package.
    const ROOM: u32 = 4096;
    let (mut path, mut length) = (vec![0u16; ROOM as usize], ROOM);
    #[expect(unsafe_code, reason = "only Windows can say whether this is a package")]
    // SAFETY: `path` has room for `length` letters and both outlive the call.
    let said = unsafe { GetCurrentPackagePath(&mut length, path.as_mut_ptr()) };
    let end = path.iter().position(|letter| *letter == 0)?;
    (said == ERROR_SUCCESS && end > 0).then(|| String::from_utf16_lossy(&path[..end]).into())
}

#[cfg(not(windows))]
fn package() -> Option<PathBuf> {
    None
}

impl Install {
    /// Looks at this computer. It may run a package tool, so use a background thread.
    pub fn here() -> Self {
        // In the plain form on Windows too, to compare with the folders it names.
        let exe = env::current_exe().and_then(dunce::canonicalize).unwrap_or_default();
        Self::tell(&Around {
            system: System::here(),
            exe,
            root: "/".into(),
            var: &|name| env::var_os(name),
            ask: &|program, args| {
                let mut command = Command::new(find(Path::new("/"), program)?);
                let done = command.args(args).env("LC_ALL", "C").stdin(Stdio::null()).output().ok()?;
                done.status.success().then(|| String::from_utf8_lossy(&done.stdout).into_owned())
            },
            entry: &entry,
            package: &package,
        })
    }

    pub fn tell(around: &Around) -> Self {
        match around.system {
            System::Mac => {
                let bundle = around.exe.ancestors().find(|p| p.extension().is_some_and(|e| e == "app"));
                match bundle {
                    Some(bundle) if around.exe.starts_with(bundle.join("Contents/MacOS")) => Self::MacApp {
                        bundle: bundle.into(),
                        hidden: bundle.components().any(|c| c.as_os_str() == "AppTranslocation"),
                    },
                    _ => Self::Archive,
                }
            }
            System::Windows if (around.package)().is_some_and(|folder| is_inside(&around.exe, &folder)) => {
                Self::Store
            }
            System::Windows => {
                let folder = around.exe.parent().unwrap_or(Path::new(""));
                // The installer leaves this beside the app. Without it the app was copied.
                if !folder.join("unins000.exe").is_file() {
                    return Self::Archive;
                }
                let plain = |path: &str| path.replace('/', r"\").trim_end_matches('\\').to_lowercase();
                let here = plain(&folder.to_string_lossy());
                let who = [Who::Everyone, Who::Me]
                    .into_iter()
                    .find(|who| (around.entry)(*who).is_some_and(|place| plain(&place) == here));
                Self::Setup { exe: around.exe.clone(), who: who.unwrap_or(Who::Unknown) }
            }
            System::Linux => Self::tell_linux(around),
        }
    }

    fn tell_linux(around: &Around) -> Self {
        let path = |name| (around.var)(name).map(PathBuf::from).filter(|p| p.is_absolute());
        if around.root.join(".flatpak-info").exists() {
            return Self::Flatpak;
        }
        // Something started from another AppImage finds that one's names here, so ours has
        // to be running from the place it speaks of.
        if let (Some(image), Some(inside)) = (path("APPIMAGE"), path("APPDIR"))
            && image.is_file()
            && around.exe.starts_with(fs::canonicalize(&inside).unwrap_or(inside))
        {
            return Self::AppImage(fs::canonicalize(&image).unwrap_or(image));
        }
        if around.exe != around.root.join("usr/bin/nexmap") {
            return Self::Archive;
        }
        let exe = around.exe.to_string_lossy();
        let ours = |program: &str, args: &[&str]| (around.ask)(program, args);
        let has = |tool: &str| find(&around.root, tool).is_some();
        // Each owner is asked by name: a package by another name comes from somebody
        // else, who also looks after its updates.
        if ours("dpkg-query", &["--search", &exe]).is_some_and(|said| said.starts_with("nexmap:")) {
            return Self::Package(Packager::Apt);
        }
        if ours("pacman", &["-Qqo", &exe]).is_some_and(|said| said.trim() == "nexmap") {
            return Self::Package(Packager::Pacman);
        }
        if ours("rpm", &["-qf", "--queryformat", "%{NAME}", &exe]).is_some_and(|said| said.trim() == "nexmap")
        {
            if around.root.join("run/ostree-booted").exists() {
                return Self::Fixed;
            }
            return Self::Package(if has("zypper") { Packager::Zypper } else { Packager::Dnf });
        }
        Self::Archive
    }

    /// The program that is opened to start NexMap, where it can be put in place from here.
    fn program(&self) -> Option<PathBuf> {
        match self {
            Self::AppImage(image) => Some(image.clone()),
            Self::MacApp { bundle, hidden: false } => Some(bundle.join("Contents/MacOS/nexmap")),
            Self::Setup { exe, .. } => Some(exe.clone()),
            Self::Package(_) => Some(PACKAGED.into()),
            _ => None,
        }
    }

    /// What it is called in a report.
    pub fn label(&self) -> &'static str {
        match self {
            Self::AppImage(_) => "AppImage",
            Self::MacApp { .. } => "disk image",
            Self::Setup { .. } => "installer",
            Self::Package(Packager::Apt) => "deb package",
            Self::Package(Packager::Dnf | Packager::Zypper) => "rpm package",
            Self::Package(Packager::Pacman) => "Arch package",
            Self::Store => "Microsoft Store",
            Self::Flatpak => "Flatpak",
            Self::Fixed => "rpm package on a fixed system",
            Self::Archive => "archive or own build",
        }
    }

    /// Why NexMap cannot put a new version in place by itself, if it cannot.
    pub fn by_hand(&self) -> Option<&'static str> {
        match self {
            Self::Store => {
                Some("The Microsoft Store brings new versions, often later than the download page.")
            }
            Self::Flatpak => Some(
                "Flatpak keeps NexMap away from the network, so it cannot look for new versions. The download page has them.",
            ),
            Self::Fixed => {
                Some("Your system installs its own updates. Get the new version from the download page.")
            }
            Self::Archive => Some(
                "This copy was not put here by an installer, so it cannot replace itself. Get the new version from the download page.",
            ),
            _ => None,
        }
    }

    /// Whether it may ask GitHub at all.
    pub fn may_ask(&self) -> bool {
        !matches!(self, Self::Flatpak | Self::Store)
    }

    /// The file of a new version that suits this computer.
    pub fn pick<'a>(&self, manifest: &'a Manifest) -> Result<&'a Asset, Error> {
        let kind = match self {
            Self::AppImage(_) => Kind::AppImage,
            Self::MacApp { .. } => Kind::DiskImage,
            Self::Setup { .. } => Kind::Setup,
            Self::Package(Packager::Apt) => Kind::Deb,
            Self::Package(Packager::Dnf | Packager::Zypper) => Kind::Rpm,
            Self::Package(Packager::Pacman) => Kind::Pacman,
            Self::Store | Self::Flatpak | Self::Fixed | Self::Archive => return Err(Error::NoFile),
        };
        let system = System::here();
        let asset = manifest.file(kind, system.word(), env::consts::ARCH).ok_or(Error::NoFile)?;
        if let (Some(needs), Some(have)) = (&asset.needs, system_version(system))
            && compare_systems(&have, needs).is_lt()
        {
            let name = if system == System::Mac { "macOS" } else { "the C library" };
            return Err(Error::NeedsSystem(format!("{name} {needs}")));
        }
        Ok(asset)
    }

    /// Puts a downloaded version in place. Everything the person has drawn must be kept
    /// before this. It blocks, and may wait for the person to give a password. `from` is
    /// the version in use.
    pub fn install(
        &self,
        file: &Path,
        asset: &Asset,
        version: &Version,
        from: &Version,
    ) -> Result<Outcome, Error> {
        // It has been lying on the disk since it was fetched.
        if !fetch::is_intact(file, asset) {
            return Err(Error::Damaged);
        }
        let folder = file.parent().unwrap_or(Path::new("."));
        // Updated outside the app since it was opened. An older version never takes the
        // place of a newer one, and there is nothing left to do but open what is there.
        if let Some(program) = self.program()
            && version_of(&program).is_some_and(|there| there >= *version)
        {
            starts::reset(folder);
            let _ = write_record(folder, version, from);
            return Ok(Outcome::Restart(Restart::App(program)));
        }
        let restart = match self {
            Self::AppImage(image) => {
                let Some(()) = replace_file(image, file, version)? else {
                    return Ok(Outcome::ByHand {
                        words: "NexMap may not change the folder it is in. The new version is downloaded: put it where you like, and open that one from now on.".into(),
                        command: None,
                        show: Some(file.into()),
                    });
                };
                Restart::App(image.clone())
            }
            Self::MacApp { bundle, hidden } => {
                let parent = bundle.parent().unwrap_or(Path::new("/"));
                if *hidden || tempfile::tempfile_in(parent).is_err() {
                    run("/usr/bin/open", &[file.as_os_str().into()])?;
                    return Ok(Outcome::ByHand {
                        words: "NexMap cannot replace itself where it is now. The new version is open in Finder: drag NexMap onto Applications, replace the one there, and open it from Applications.".into(),
                        command: None,
                        show: None,
                    });
                }
                replace_bundle(bundle, file, folder, version)?;
                Restart::App(bundle.join("Contents/MacOS/nexmap"))
            }
            Self::Setup { exe, who } => {
                let helper = folder.join(HELPER);
                fs::copy(exe, &helper).map_err(Error::disk("get ready to install"))?;
                let (size, sha256) = (asset.size, asset.sha256.clone());
                Restart::Setup { helper, setup: file.into(), size, sha256, who: *who, reopen: exe.clone() }
            }
            Self::Package(packager) => {
                if let Some(by_hand) = install_package(*packager, file, asset, version)? {
                    // Whoever types the command opens the new version some other time. It
                    // then tidies the download away, as after any update.
                    starts::reset(folder);
                    let _ = write_record(folder, version, from);
                    return Ok(by_hand);
                }
                Restart::App(PACKAGED.into())
            }
            Self::Store | Self::Flatpak | Self::Fixed | Self::Archive => return Err(Error::NoFile),
        };
        // Without it only the tidying afterwards is missed.
        starts::reset(folder);
        let _ = write_record(folder, version, from);
        Ok(Outcome::Restart(restart))
    }

    /// Call once this version has shown its window and gone on working. If it has just taken an older one's
    /// place, the older one and the downloads can go. Gives the version that did not get
    /// installed, if one was on its way.
    pub fn settle(&self, folder: &Path, version: &Version) -> Option<Version> {
        // What is there belongs to a NexMap from the installer.
        if *self == Self::Store {
            return None;
        }
        let record = folder.join(RECORD);
        fs::metadata(&record).ok()?;
        match read_record(folder).map(|(to, _)| to) {
            Some(to) if to > *version => {
                // An older version is running. That is the installer's failure on Windows,
                // and the person's own choice anywhere else.
                if !matches!(self, Self::Setup { .. }) {
                    return None;
                }
                let _ = fs::remove_file(record);
                fetch::clear(folder);
                Some(to)
            }
            _ => {
                match self {
                    Self::AppImage(image) => drop(fs::remove_file(before(image))),
                    Self::MacApp { bundle, .. } => drop(fs::remove_dir_all(before(bundle))),
                    _ => {}
                }
                fetch::clear(folder);
                None
            }
        }
    }
}

/// What came of installing.
#[derive(Debug)]
pub enum Outcome {
    /// It is in place, or will be once this app has closed.
    Restart(Restart),
    /// The person has to do the last step.
    ByHand {
        words: String,
        /// What to type in a terminal.
        command: Option<String>,
        /// The file to show in its folder.
        show: Option<PathBuf>,
    },
}

/// Opening the new version once this one has closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Restart {
    App(PathBuf),
    Setup { helper: PathBuf, setup: PathBuf, size: u64, sha256: String, who: Who, reopen: PathBuf },
}

impl Restart {
    /// Call when nothing is left to do but close. What it starts waits until this
    /// process has ended.
    pub fn start(&self) -> io::Result<()> {
        let mut command = match self {
            Self::App(program) => {
                let mut command = Command::new(program);
                command.arg(AFTER);
                command
            }
            Self::Setup { helper, setup, size, sha256, who, reopen } => {
                let mut command = Command::new(helper);
                command.arg(FINISH).arg(setup).args([&size.to_string(), sha256]);
                command.arg(who_switch(*who).unwrap_or("-")).arg(reopen);
                command
            }
        };
        outside(&mut command);
        let mut child = spawn(command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()))?;
        // The other end reads until this pipe closes, which the system does when this
        // process ends, however it ends.
        std::mem::forget(child.stdin.take());
        Ok(())
    }
}

/// Call first thing in `main`. Waits for the version before this one to close, if that
/// is what opened it. True if there is nothing more to do in this process.
pub fn begin(args: impl IntoIterator<Item = OsString>) -> bool {
    // The Store never opens it this way.
    if is_from_store() {
        return false;
    }
    let mut args = args.into_iter().skip(1);
    let Some(first) = args.next() else { return false };
    if first == AFTER {
        wait_for_close();
        if let Install::MacApp { bundle, .. } = Install::here_if_mac() {
            // Opened the usual way, so that the system treats it as it does any app.
            return Command::new("/usr/bin/open").arg(bundle).status().is_ok_and(|s| s.success());
        }
        return false;
    }
    if first == FINISH {
        wait_for_close();
        let args: Vec<OsString> = args.collect();
        if let [setup, size, sha256, who, reopen] = args.as_slice() {
            // If it fails, what reopens is the version from before, which says so.
            let _ = run_setup(Path::new(setup), size, sha256, who);
            let _ = Command::new(reopen).spawn();
        }
        return true;
    }
    false
}

impl Install {
    fn here_if_mac() -> Self {
        if System::here() == System::Mac { Self::here() } else { Self::Archive }
    }
}

fn wait_for_close() {
    let mut input = io::stdin().lock();
    if !input.is_terminal() {
        let mut rest = [0; 64];
        while input.read(&mut rest).is_ok_and(|n| n > 0) {}
    }
}

/// Runs the installer, if it is what the signed list described. It stays open until the
/// installer has finished, so that on Windows nothing can take its place after the check.
fn run_setup(setup: &Path, size: &OsString, sha256: &OsString, who: &OsString) -> Result<(), Error> {
    let action = "start the installation";
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        /// Others may read it, and may not write to it, rename it or delete it.
        const FILE_SHARE_READ: u32 = 1;
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, FILE_SHARE_READ);
    }
    let mut held = options.open(setup).map_err(Error::disk(action))?;
    let (size, sha256) = (size.to_string_lossy(), sha256.to_string_lossy());
    if !size.parse().is_ok_and(|size| fetch::is_this(&mut held, size, &sha256)) {
        return Err(Error::Damaged);
    }
    // Quiet but for a progress window, and no restart of the computer.
    let mut command = Command::new(setup);
    command.args(["/SP-", "/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/NOCANCEL"]);
    command.args([Who::Everyone, Who::Me].into_iter().filter_map(who_switch).filter(|switch| who == *switch));
    let done = spawn(&mut command).and_then(|mut setup| setup.wait()).map_err(Error::disk(action));
    drop(held);
    if done?.success() { Ok(()) } else { Err(Error::InstallFailed(String::new())) }
}

/// Without either of these, Inno Setup goes by its own entry, but only if there is just
/// one: with two it would take the person's own copy for the one to change.
fn who_switch(who: Who) -> Option<&'static str> {
    match who {
        Who::Everyone => Some("/ALLUSERS"),
        Who::Me => Some("/CURRENTUSER"),
        Who::Unknown => None,
    }
}

#[cfg(windows)]
fn entry(who: Who) -> Option<String> {
    let root = match who {
        Who::Everyone => windows_registry::LOCAL_MACHINE,
        Who::Me => windows_registry::CURRENT_USER,
        Who::Unknown => return None,
    };
    root.open(UNINSTALL).and_then(|key| key.get_string("InstallLocation")).ok()
}

#[cfg(not(windows))]
fn entry(_: Who) -> Option<String> {
    None
}

/// Notes that an update is under way, and which version there was before it.
pub(crate) fn write_record(folder: &Path, to: &Version, from: &Version) -> io::Result<()> {
    fs::write(folder.join(RECORD), format!("{to}\n{from}\n"))
}

/// The version on its way, and the one before it.
pub(crate) fn read_record(folder: &Path) -> Option<(Version, Option<Version>)> {
    let text = fs::read_to_string(folder.join(RECORD)).ok()?;
    let mut lines = text.lines().map(|line| Version::parse(line.trim()).ok());
    Some((lines.next()??, lines.next().flatten()))
}

/// Where the old version waits until the new one has started.
pub(crate) fn before(path: &Path) -> PathBuf {
    let mut name = OsString::from(".");
    name.push(path.file_name().unwrap_or_default());
    name.push(".before-update");
    path.with_file_name(name)
}

/// Swaps a program for a new one in a single step, keeping the old one beside it. `None`
/// if its folder cannot be written to.
fn replace_file(old: &Path, new: &Path, version: &Version) -> Result<Option<()>, Error> {
    let action = "put the new version in place";
    let folder = old.parent().unwrap_or(Path::new("."));
    let beside = match tempfile::Builder::new().prefix(".nexmap-new-").tempfile_in(folder) {
        Ok(beside) => beside,
        Err(e) if matches!(e.kind(), io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem) => {
            return Ok(None);
        }
        Err(e) => return Err(Error::disk(action)(e)),
    };
    let copy = || -> io::Result<()> {
        io::copy(&mut fs::File::open(new)?, &mut beside.as_file())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            // As it was, and runnable by whoever could read it.
            let mode = fs::metadata(old)?.permissions().mode() & 0o777;
            let runs = mode | 0o700 | ((mode & 0o044) >> 2);
            beside.as_file().set_permissions(fs::Permissions::from_mode(runs))?;
        }
        beside.as_file().sync_all()
    };
    copy().map_err(Error::disk(action))?;
    // Closed first: a file open for writing cannot be run.
    let beside = beside.into_temp_path();
    says_its_version(&beside, version)?;
    let kept = before(old);
    let _ = fs::remove_file(&kept);
    fs::hard_link(old, &kept).or_else(|_| fs::copy(old, &kept).map(drop)).map_err(Error::disk(action))?;
    if let Err(e) = beside.persist(old) {
        let _ = fs::remove_file(&kept);
        return Err(Error::disk(action)(e.error));
    }
    Ok(Some(()))
}

/// Swaps the `.app` for the one in a disk image.
fn replace_bundle(bundle: &Path, image: &Path, work: &Path, version: &Version) -> Result<(), Error> {
    let action = "put the new version in place";
    let mount = tempfile::Builder::new().prefix("mount-").tempdir_in(work).map_err(Error::disk(action))?;
    let at = mount.path().as_os_str().to_owned();
    let words = |words: &[&str]| words.iter().map(OsString::from).collect::<Vec<_>>();
    let mut attach = words(&["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint"]);
    attach.extend([at.clone(), image.into()]);
    let hdiutil = "/usr/bin/hdiutil";
    run(hdiutil, &attach)?;
    let beside = bundle.with_file_name(".NexMap-new.app");
    let _ = fs::remove_dir_all(&beside);
    let copied = run("/usr/bin/ditto", &[mount.path().join("NexMap.app").into(), beside.clone().into()]);
    let _ = run(hdiutil, &[OsString::from("detach"), at, "-force".into()]);
    let ready = copied.and_then(|()| {
        let mut verify = words(&["--verify", "--strict", "--deep"]);
        verify.push(beside.clone().into());
        run("/usr/bin/codesign", &verify)?;
        says_its_version(&beside.join("Contents/MacOS/nexmap"), version)?;
        replace_folder(bundle, &beside).map_err(Error::disk(action))
    });
    if ready.is_err() {
        let _ = fs::remove_dir_all(&beside);
    }
    ready
}

/// Puts a folder in the place of another, which is kept beside it.
fn replace_folder(old: &Path, new: &Path) -> io::Result<()> {
    let kept = before(old);
    if kept.exists() {
        fs::remove_dir_all(&kept)?;
    }
    // Waiting under the name of the kept one, the two change places in a single step.
    fs::rename(new, &kept)?;
    if exchange(old, &kept).is_ok() {
        return Ok(());
    }
    // Some disks cannot do that. Then the old one goes back if the new one fails to take
    // its place.
    fs::rename(&kept, new)?;
    move_folder(old, new, &kept)
}

/// Two steps: `old` to `kept`, then `new` to `old`.
fn move_folder(old: &Path, new: &Path, kept: &Path) -> io::Result<()> {
    fs::rename(old, kept)?;
    fs::rename(new, old).inspect_err(|_| drop(fs::rename(kept, old)))
}

/// Has two files or folders change places at once.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn exchange(a: &Path, b: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    Ok(renameat_with(CWD, a, CWD, b, RenameFlags::EXCHANGE)?)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn exchange(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Undoes an update: `kept` goes where it was, and what took its place is removed.
pub(crate) fn put_back(place: &Path, kept: &Path) -> io::Result<()> {
    if !kept.is_dir() {
        return fs::rename(kept, place);
    }
    if exchange(place, kept).is_err() {
        let aside = place.with_file_name(".NexMap-new.app");
        let _ = fs::remove_dir_all(&aside);
        move_folder(place, kept, &aside)?;
        let _ = fs::remove_dir_all(aside);
    }
    // Only what is left over, so nothing is lost if it stays.
    let _ = fs::remove_dir_all(kept);
    Ok(())
}

/// What runs as the administrator. Everything it is told comes as arguments of its own.
///
/// The download is in a folder that any program of this person's can write to, also while
/// the password is asked for. So it is first copied to where only the administrator can,
/// and that copy is what is checked and installed.
///
/// The question for the password shows the first few words of this, so they say what it is
/// for. While another program is installing something, it tries again for a minute: asking
/// for the password a second time would be worse.
const AS_ADMINISTRATOR: &str = r##"# Install the new NexMap
set -u
umask 077
PATH=/usr/sbin:/usr/bin:/sbin:/bin
# So that what the tools say can be read below, and matches the app's own language.
LC_ALL=C.UTF-8
export PATH LC_ALL
from=$1 name=$2 size=$3 want=$4 tries=$5
shift 5
stop() {
  if printf '%s\n' "$said" | grep -qiE "$full"; then exit 116; fi
  exit "$1"
}
full='no space left|quota exceeded|enough free (disk )?space|not enough (disk )?space|more space needed'
busy='could not get lock|unable to acquire the dpkg|unable to lock|is locked by|transaction lock'
rpm=/var/lib/rpm/.rpm.lock
# Dnf does not say that rpm is in use by something else, only that it failed.
is_busy() {
  printf '%s\n' "$said" | grep -qiE "$busy" ||
    { [ -e "$rpm" ] && grep -q ":$(stat -c %i "$rpm") " /proc/locks; }
}
said=$(mktemp -d /var/tmp/nexmap.XXXXXXXXXX 2>&1) || stop 114
dir=$said
trap 'rm -rf -- "$dir"' EXIT
trap 'exit 114' HUP INT TERM
# One byte more than it should be, so that a longer file does not pass for this one.
said=$({ head -c "$((size + 1))" <"$from" >"$dir/$name"; } 2>&1) || stop 114
got=$(sha256sum <"$dir/$name") || exit 114
[ "${got%% *}" = "$want" ] || exit 113
while :; do
  said=$("$@" "$dir/$name" 2>&1)
  done=$?
  [ "$done" -ne 0 ] || exit 0
  is_busy || break
  [ "$tries" -gt 0 ] || exit 115
  tries=$((tries - 1))
  sleep 5
done
printf '%s\n' "$said"
# pkexec uses 126 and 127 for itself, and the rest of these are used above.
[ "$done" -lt 113 ] || done=1
stop "$done"
"##;
/// How often it tries while another program is installing something, five seconds apart.
const TRIES: u32 = 12;

/// The arguments of `/bin/sh` that install a package with it.
fn as_administrator(tool: &Path, args: &[&str], file: &Path, asset: &Asset, tries: u32) -> Vec<OsString> {
    let mut all: Vec<OsString> = vec!["-c".into(), AS_ADMINISTRATOR.into(), "nexmap".into(), file.into()];
    all.extend([asset.name.clone(), asset.size.to_string(), asset.sha256.to_lowercase()].map(OsString::from));
    all.extend([tries.to_string().into(), tool.into()]);
    all.extend(args.iter().map(OsString::from));
    all
}

/// Has the system's own tool install a package, with the password it asks for. Gives
/// the last step to the person when nothing here can ask for one.
fn install_package(
    packager: Packager,
    file: &Path,
    asset: &Asset,
    version: &Version,
) -> Result<Option<Outcome>, Error> {
    let root = Path::new("/");
    let program = Path::new(PACKAGED);
    let tool = find(root, packager.tool())
        .ok_or_else(|| Error::InstallFailed(format!("It has no {}.", packager.tool())))?;
    let by_hand = Outcome::ByHand {
        words: "Your system did not let NexMap install it. The new version is downloaded and checked: this command installs it. Then close NexMap and open it again.".into(),
        command: Some(by_terminal(packager, file)),
        show: None,
    };
    let Some(pkexec) = find(root, "pkexec") else { return Ok(Some(by_hand)) };
    let mut command = Command::new(pkexec);
    outside(&mut command);
    let done = match through_helper(&mut command, file) {
        Some(done) => done,
        // A package from before the helper, or somebody took it out.
        None => command
            .arg("/bin/sh")
            .args(as_administrator(&tool, packager.args(), file, asset, TRIES))
            .stdin(Stdio::null())
            .output(),
    };
    let done = done.map_err(Error::disk("start the installation"))?;
    let said = [done.stdout, done.stderr].map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    let installed = administered(done.status.code(), &said, version, || version_of(program))?;
    Ok(if installed { None } else { Some(by_hand) })
}

/// Has the helper that came with the package install it, for which the system asks in our
/// own words. It reads everything it needs from us and checks all of it: see `admin`.
/// `None` if anything it takes is not here.
#[cfg(target_os = "linux")]
fn through_helper(pkexec: &mut Command, file: &Path) -> Option<io::Result<Output>> {
    use std::io::Write as _;

    use crate::admin::{HELPER, POLICY};
    if !Path::new(HELPER).is_file() || !Path::new(POLICY).is_file() {
        return None;
    }
    let folder = file.parent()?;
    let list = fs::read(folder.join(fetch::LIST)).ok()?;
    let signature = fs::read_to_string(folder.join(fetch::LIST_SIGNATURE)).ok()?;
    let head = format!("{}\n{}\n", signature.trim(), list.len());
    let mut package = fs::File::open(file).ok()?;
    Some((|| {
        pkexec.arg(HELPER).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = pkexec.spawn()?;
        let pipe = child.stdin.take();
        thread::scope(|scope| {
            scope.spawn(move || {
                // It stops listening when it has heard enough, and says why as it ends.
                let Some(mut pipe) = pipe else { return };
                let head = pipe.write_all(head.as_bytes()).and_then(|()| pipe.write_all(&list));
                let _ = head.and_then(|()| io::copy(&mut package, &mut pipe));
            });
            child.wait_with_output()
        })
    })())
}

#[cfg(not(target_os = "linux"))]
fn through_helper(_: &mut Command, _: &Path) -> Option<io::Result<Output>> {
    None
}

/// What it means that the administrator's part ended as it did. False if nobody could be
/// asked for a password. `there` tells which version is in
/// place now.
fn administered(
    code: Option<i32>,
    said: &[String],
    version: &Version,
    there: impl Fn() -> Option<Version>,
) -> Result<bool, Error> {
    match code {
        // The person closed the question.
        Some(126) => return Err(Error::NotAllowed),
        // KDE ends so where the person closed the question or did not know the password.
        Some(127) if said.iter().any(|s| s.contains("Not authorized")) => return Err(Error::NotAllowed),
        Some(127) => return Ok(false),
        // It was changed after it was downloaded.
        Some(113) => return Err(Error::Damaged),
        Some(114) => {
            return Err(Error::InstallFailed("The download could not be copied to a safe place.".into()));
        }
        Some(115) => return Err(Error::Busy),
        Some(116) => return Err(Error::DiskFull),
        // Only the helper looks at the signature again.
        Some(117) => return Err(Error::NotSigned),
        _ => {}
    }
    // What is in place counts, and not the tool's word for it. One may succeed without doing
    // anything, when the package is held back, and another report some trouble that has
    // nothing to do with this package.
    match there() {
        Some(there) if there >= *version => Ok(true),
        Some(_) if code == Some(0) => {
            Err(Error::InstallFailed("Its tool for packages kept the version you have.".into()))
        }
        None if code == Some(0) => Err(Error::PackageDoesNotStart),
        _ => Err(Error::InstallFailed(last_words(said))),
    }
}

/// The last thing a tool said that looks like a reason, or else the last thing it said.
fn last_words(said: &[String]) -> String {
    let lines = || said.iter().flat_map(|text| text.lines()).map(str::trim).filter(|line| !line.is_empty());
    let is_reason = |line: &&str| {
        let line = line.to_lowercase();
        ["e: ", "error: ", "failed", "problem: ", "transaction failed"]
            .iter()
            .any(|start| line.starts_with(start))
    };
    match lines().rfind(is_reason).or_else(|| lines().next_back()) {
        Some(line) => {
            format!("It said: {}", line.chars().filter(|c| !c.is_control()).take(200).collect::<String>())
        }
        None => "It did not say why.".into(),
    }
}

/// The command to type, for someone who has to.
fn by_terminal(packager: Packager, file: &Path) -> String {
    let file = file.to_string_lossy().replace('\'', r"'\''");
    format!("sudo {} {} '{file}'", packager.tool(), packager.args().join(" "))
}

/// Finds a system tool in the places only the system can write to.
pub(crate) fn find(root: &Path, tool: &str) -> Option<PathBuf> {
    ["usr/bin", "bin", "usr/sbin", "sbin"].iter().map(|dir| root.join(dir).join(tool)).find(|p| p.is_file())
}

fn run(program: &str, args: &[OsString]) -> Result<(), Error> {
    let done = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(Error::disk("start the installation"))?;
    if done.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&done.stderr).into_owned();
    if said.to_lowercase().contains("no space left on device") {
        return Err(Error::DiskFull);
    }
    Err(Error::InstallFailed(last_words(&[said])))
}

/// Runs a new version just far enough to say its name. That needs every library the app
/// does, so one that cannot run here is found out while the old one is still in place.
fn says_its_version(program: &Path, version: &Version) -> Result<(), Error> {
    if version_of(program).as_ref() == Some(version) { Ok(()) } else { Err(Error::DoesNotStart) }
}

/// Starts a program that may only just have been written. Such a file can be held open for
/// a moment longer, by another program that was starting at the time.
fn spawn(command: &mut Command) -> io::Result<Child> {
    let mut tries = 0;
    loop {
        match command.spawn() {
            Err(e) if e.kind() == io::ErrorKind::ExecutableFileBusy && tries < 40 => {
                tries += 1;
                thread::sleep(Duration::from_millis(50));
            }
            done => return done,
        }
    }
}

/// The version a program says it is, if it runs.
pub(crate) fn version_of(program: &Path) -> Option<Version> {
    let mut command = Command::new(program);
    command.arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    outside(&mut command);
    let mut child = spawn(&mut command).ok()?;
    let began = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if began.elapsed() < START => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut said = String::new();
    if let Some(out) = child.stdout.take() {
        let _ = out.take(1024).read_to_string(&mut said);
    }
    Version::parse(said.trim().strip_prefix("NexMap ")?).ok()
}

/// Starts a program as if this one had not been run from an AppImage, whose own
/// libraries would otherwise follow it.
pub(crate) fn outside(command: &mut Command) {
    let Some(inside) = env::var_os("APPDIR").filter(|dir| !dir.is_empty()) else { return };
    for name in ["APPDIR", "APPIMAGE", "ARGV0", "OWD"] {
        command.env_remove(name);
    }
    if let Some(paths) = env::var_os("LD_LIBRARY_PATH") {
        let rest: Vec<_> = env::split_paths(&paths).filter(|p| !p.starts_with(&inside)).collect();
        match env::join_paths(&rest) {
            Ok(rest) if !rest.is_empty() => command.env("LD_LIBRARY_PATH", rest),
            _ => command.env_remove("LD_LIBRARY_PATH"),
        };
    }
}

/// The version of the system that files are matched against. `None` lets anything try.
fn system_version(system: System) -> Option<String> {
    let (program, args) = match system {
        System::Mac => ("/usr/bin/sw_vers", ["-productVersion"]),
        System::Linux => ("/usr/bin/getconf", ["GNU_LIBC_VERSION"]),
        System::Windows => return None,
    };
    let done = Command::new(program).args(args).env_clear().stdin(Stdio::null()).output().ok()?;
    let said = String::from_utf8_lossy(&done.stdout).into_owned();
    said.split_whitespace().last().filter(|v| v.starts_with(|c: char| c.is_ascii_digit())).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    struct Place {
        root: tempfile::TempDir,
        vars: HashMap<&'static str, OsString>,
        answers: Vec<(&'static str, &'static str)>,
        entries: Vec<(Who, String)>,
        package: Option<PathBuf>,
    }

    impl Place {
        fn new() -> Self {
            Self {
                root: tempfile::tempdir().unwrap(),
                vars: HashMap::new(),
                answers: Vec::new(),
                entries: Vec::new(),
                package: None,
            }
        }

        fn file(&self, path: &str) -> PathBuf {
            let path = fs::canonicalize(self.root.path()).unwrap().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "x").unwrap();
            path
        }

        fn tell(&self, system: System, exe: &Path) -> Install {
            Install::tell(&Around {
                system,
                exe: exe.into(),
                root: fs::canonicalize(self.root.path()).unwrap(),
                var: &|name| self.vars.get(name).cloned(),
                ask: &|program, _| {
                    self.answers.iter().find(|(p, _)| *p == program).map(|(_, said)| (*said).to_owned())
                },
                entry: &|who| self.entries.iter().find(|(w, _)| *w == who).map(|(_, place)| place.clone()),
                package: &|| self.package.clone(),
            })
        }
    }

    #[test]
    fn one_from_the_store_is_known_by_the_package_it_runs_in() {
        let mut place = Place::new();
        let exe = place.file("WindowsApps/NexMap_1.6.0.0_x64__abc/nexmap.exe");
        // The folder's name proves nothing.
        assert_eq!(place.tell(System::Windows, &exe), Install::Archive);
        place.package = Some(place.root.path().join("windowsapps/NexMap_1.6.0.0_x64__abc/"));
        // One of the installer's, opened by a program from the Store.
        let own = place.file("Programs/NexMap/nexmap.exe");
        place.file("Programs/NexMap/unins000.exe");
        assert!(matches!(place.tell(System::Windows, &own), Install::Setup { .. }));
        let near = place.file("WindowsApps/NexMap_1.6.0.0_x64__abcd/nexmap.exe");
        assert_eq!(place.tell(System::Windows, &near), Install::Archive);
        assert_eq!(place.tell(System::Windows, &exe), Install::Store);
        assert_eq!(place.tell(System::Linux, &exe), Install::Archive);
        assert!(!Install::Store.may_ask() && !is_packaged() && !is_from_store());

        // It keeps its hands off what the installer's is doing.
        let folder = tempfile::tempdir().unwrap();
        write_record(folder.path(), &Version::new(2, 0, 0), &Version::new(1, 0, 0)).unwrap();
        assert_eq!(Install::Store.settle(folder.path(), &Version::new(1, 0, 0)), None);
        assert!(folder.path().join(RECORD).exists());
    }

    #[test]
    fn an_appimage_is_known_by_where_it_runs_from() {
        let mut place = Place::new();
        let image = place.file("apps/NexMap.AppImage");
        let exe = place.file("mount/usr/bin/nexmap");
        place.vars.insert("APPIMAGE", image.clone().into());
        place.vars.insert("APPDIR", place.root.path().join("mount").into());
        assert_eq!(place.tell(System::Linux, &exe), Install::AppImage(image.clone()));
        // Another AppImage, such as a terminal, started this copy.
        let own = place.file("home/build/nexmap");
        assert_eq!(place.tell(System::Linux, &own), Install::Archive);
        // The file has been moved away since.
        fs::remove_file(image).unwrap();
        assert_eq!(place.tell(System::Linux, &exe), Install::Archive);
    }

    #[test]
    fn a_package_is_known_by_its_owner() {
        for (asked, said, tool, expected) in [
            ("dpkg-query", "nexmap: /usr/bin/nexmap\n", "apt-get", Install::Package(Packager::Apt)),
            ("pacman", "nexmap\n", "pacman", Install::Package(Packager::Pacman)),
            ("rpm", "nexmap", "dnf", Install::Package(Packager::Dnf)),
            ("rpm", "nexmap", "zypper", Install::Package(Packager::Zypper)),
            // Somebody else's package, with updates of its own.
            ("pacman", "nexmap-git\n", "pacman", Install::Archive),
            ("dpkg-query", "nexmap-extra: /usr/bin/nexmap\n", "apt-get", Install::Archive),
        ] {
            let mut place = Place::new();
            let exe = place.file("usr/bin/nexmap");
            place.file(&format!("usr/bin/{tool}"));
            place.answers.push((asked, said));
            assert_eq!(place.tell(System::Linux, &exe), expected, "{asked} {said}");
            let elsewhere = place.file("opt/nexmap/usr/bin/nexmap");
            assert_eq!(place.tell(System::Linux, &elsewhere), Install::Archive);
        }
        let mut place = Place::new();
        let exe = place.file("usr/bin/nexmap");
        place.answers.push(("rpm", "nexmap"));
        place.file("run/ostree-booted");
        assert_eq!(place.tell(System::Linux, &exe), Install::Fixed);
    }

    #[test]
    fn a_flatpak_never_asks_the_network() {
        let place = Place::new();
        place.file(".flatpak-info");
        let found = place.tell(System::Linux, &place.file("app/bin/nexmap"));
        assert_eq!(found, Install::Flatpak);
        assert!(!found.may_ask() && found.by_hand().is_some());
    }

    #[test]
    fn a_mac_app_is_known_even_where_the_system_hides_it() {
        let place = Place::new();
        let normal = Path::new("/Applications/NexMap.app/Contents/MacOS/nexmap");
        let hidden =
            Path::new("/private/var/folders/ab/T/AppTranslocation/1234/d/NexMap.app/Contents/MacOS/nexmap");
        assert_eq!(
            place.tell(System::Mac, normal),
            Install::MacApp { bundle: "/Applications/NexMap.app".into(), hidden: false }
        );
        assert!(matches!(place.tell(System::Mac, hidden), Install::MacApp { hidden: true, .. }));
        assert_eq!(place.tell(System::Mac, Path::new("/files/target/release/nexmap")), Install::Archive);
    }

    #[test]
    fn a_windows_copy_without_its_uninstaller_was_not_installed() {
        let mut place = Place::new();
        let exe = place.file("Programs/NexMap/nexmap.exe");
        assert_eq!(place.tell(System::Windows, &exe), Install::Archive);
        place.file("Programs/NexMap/unins000.exe");
        let found = |place: &Place| place.tell(System::Windows, &exe);
        let as_who = |who| Install::Setup { exe: exe.clone(), who };
        assert_eq!(found(&place), as_who(Who::Unknown));
        // For everyone, in a folder of the administrator's choosing.
        let folder = exe.parent().unwrap().to_string_lossy().to_uppercase();
        place.entries = vec![(Who::Everyone, format!("{folder}\\"))];
        assert_eq!(found(&place), as_who(Who::Everyone));
        // With both there, it is the one this copy runs from that counts.
        place.entries = vec![(Who::Everyone, r"D:\Apps\NexMap\".into()), (Who::Me, format!("{folder}\\"))];
        assert_eq!(found(&place), as_who(Who::Me));
        let id = UNINSTALL.split(r"\").last().unwrap().strip_suffix("_is1").unwrap();
        assert!(include_str!("../../../packaging/windows/nexmap.iss").contains(id));
    }

    #[test]
    fn a_command_to_type_survives_an_odd_folder() {
        let shown = by_terminal(Packager::Apt, Path::new("/tmp/it's here/nexmap.deb"));
        assert_eq!(shown, r"sudo apt-get install --yes '/tmp/it'\''s here/nexmap.deb'");
        for packager in [Packager::Apt, Packager::Dnf, Packager::Zypper, Packager::Pacman] {
            assert!(packager.args().iter().all(|a| !a.contains(' ')));
        }
    }

    #[test]
    fn what_is_in_place_counts_and_not_what_the_tool_says() {
        let (old, new, newer) = (Version::new(1, 0, 0), Version::new(1, 1, 0), Version::new(1, 2, 0));
        let ended = |code: i32, there: Option<&Version>| {
            administered(Some(code), &["E: some trouble".into(), String::new()], &new, || there.cloned())
        };
        assert!(ended(0, Some(&new)).unwrap());
        // Zypper's way of saying that something should be started again.
        assert!(ended(102, Some(&new)).unwrap());
        assert!(ended(1, Some(&newer)).unwrap());
        let words = |ended: Result<bool, Error>| ended.unwrap_err().to_string();
        assert!(words(ended(0, Some(&old))).ends_with("kept the version you have."));
        assert!(words(ended(100, Some(&old))).ends_with("It said: E: some trouble"));
        assert!(matches!(ended(0, None), Err(Error::PackageDoesNotStart)));
        assert!(!ended(127, Some(&old)).unwrap());
        assert!(matches!(ended(126, Some(&old)), Err(Error::NotAllowed)));
        let refused =
            "Error executing command as another user: Not authorized\n\nThis incident has been reported.";
        let refused = administered(Some(127), &[String::new(), refused.into()], &new, || Some(old.clone()));
        assert!(matches!(refused, Err(Error::NotAllowed)));
        assert!(matches!(ended(115, Some(&old)), Err(Error::Busy)));
        assert!(matches!(ended(116, Some(&old)), Err(Error::DiskFull)));
    }

    #[test]
    fn a_reason_is_told_from_the_rest_of_what_a_tool_says() {
        let said = |text: &str| last_words(&[text.into(), "Warning: something else\n".into()]);
        assert_eq!(said("reading\nE: Held packages\nbye\n"), "It said: E: Held packages");
        assert_eq!(
            said("error: could not open file\nErrors occurred, no packages were upgraded.\n"),
            "It said: error: could not open file"
        );
        assert_eq!(said("nothing"), "It said: Warning: something else");
        assert_eq!(last_words(&[String::new()]), "It did not say why.");
    }

    #[test]
    fn a_folder_goes_back_if_the_new_one_cannot_take_its_place() {
        let place = Place::new();
        let old = place.file("NexMap.app/old").parent().unwrap().to_owned();
        assert!(replace_folder(&old, &old.with_file_name("missing.app")).is_err());
        assert!(old.join("old").exists());
        let new = place.file("new.app/new").parent().unwrap().to_owned();
        replace_folder(&old, &new).unwrap();
        assert!(old.join("new").exists() && before(&old).join("old").exists() && !new.exists());
        // In two steps, on a disk that cannot do it in one.
        let (first, kept) = (place.file("1.app/one"), old.with_file_name("kept.app"));
        let first = first.parent().unwrap();
        assert!(move_folder(&old, &old.with_file_name("missing.app"), &kept).is_err());
        assert!(old.join("new").exists());
        move_folder(&old, first, &kept).unwrap();
        assert!(old.join("one").exists() && kept.join("new").exists());
    }

    #[cfg(unix)]
    mod files {
        use std::os::unix::fs::PermissionsExt as _;

        use super::*;

        fn script(path: &Path, version: &str) {
            fs::write(path, format!("#!/bin/sh\necho 'NexMap {version}'\n")).unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }

        fn asset(file: &Path) -> Asset {
            let hash = fetch::hash_file(&mut fs::File::open(file).unwrap()).unwrap().finish();
            Asset {
                name: "nexmap-1.1.0-linux-x86_64.AppImage".into(),
                kind: "appimage".into(),
                system: "linux".into(),
                processor: "x86_64".into(),
                size: fs::metadata(file).unwrap().len(),
                sha256: hash.as_ref().iter().map(|b| format!("{b:02x}")).collect(),
                needs: None,
            }
        }

        #[test]
        fn an_appimage_is_swapped_and_the_old_one_goes_once_the_new_one_works() {
            let folder = tempfile::tempdir().unwrap();
            let (image, downloads) = (folder.path().join("NexMap.AppImage"), folder.path().join("updates"));
            fs::create_dir(&downloads).unwrap();
            let new = downloads.join("nexmap-1.1.0-linux-x86_64.AppImage");
            script(&image, "1.0.0");
            script(&new, "1.1.0");
            fs::set_permissions(&new, fs::Permissions::from_mode(0o600)).unwrap();
            let install = Install::AppImage(image.clone());
            let (old, next) = (Version::new(1, 0, 0), Version::new(1, 1, 0));
            let done = install.install(&new, &asset(&new), &next, &Version::new(1, 0, 0)).unwrap();
            assert!(matches!(done, Outcome::Restart(Restart::App(p)) if p == image));
            says_its_version(&image, &next).unwrap();
            let kept = before(&image);
            says_its_version(&kept, &old).unwrap();
            assert_eq!(fs::metadata(&image).unwrap().permissions().mode() & 0o777, 0o755);
            // The old one again, by the person's choice: nothing is tidied away.
            assert_eq!(install.settle(&downloads, &old), None);
            assert!(kept.exists());
            assert_eq!(install.settle(&downloads, &next), None);
            assert!(!kept.exists() && !new.exists() && image.exists());
            // An ordinary start later on touches nothing.
            fs::write(&kept, "mine").unwrap();
            install.settle(&downloads, &next);
            assert!(kept.exists());
        }

        /// Runs what the administrator would, as this person, with a tool that only looks.
        #[cfg(target_os = "linux")]
        fn administer(folder: &Path, file: &Path, asset: &Asset, says: &str) -> (Option<i32>, String) {
            let tool = folder.join("tool");
            let log = folder.join("log");
            let _ = fs::remove_file(&log);
            // What it was told, who may see the copy, and what is in it.
            let body = format!(
                "#!/bin/sh\n{{ echo \"$1 $2 $#\"; for f; do :; done; ls -ld \"${{f%/*}}\" | cut -c1-10; echo \"$f\"; cat \"$f\"; }} >'{}'\n{says}\n",
                log.display()
            );
            fs::write(&tool, body).unwrap();
            fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
            let args = as_administrator(&tool, &["install", "--yes"], file, asset, 0);
            let done = Command::new("/bin/sh").args(args).output().unwrap();
            (done.status.code(), fs::read_to_string(log).unwrap_or_default())
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn the_administrator_installs_a_copy_nobody_else_can_change() {
            let folder = tempfile::tempdir().unwrap();
            let odd = folder.path().join("it's $(here) \"now\"");
            fs::create_dir(&odd).unwrap();
            let file = odd.join("nexmap.deb");
            fs::write(&file, "package").unwrap();
            let asset = Asset { name: "nexmap-1.1.0-linux-x86_64.deb".into(), ..asset(&file) };
            let (code, log) = administer(folder.path(), &file, &asset, "exit 0");
            let lines: Vec<&str> = log.lines().collect();
            assert_eq!(
                (code, lines[0], lines[1], lines[3]),
                (Some(0), "install --yes 3", "drwx------", "package")
            );
            let copy = Path::new(lines[2]);
            assert!(copy.starts_with("/var/tmp") && copy.ends_with("nexmap-1.1.0-linux-x86_64.deb"));
            assert!(!copy.parent().unwrap().exists(), "the copy is cleaned up");

            // The tool's own failure is told from pkexec's.
            assert_eq!(administer(folder.path(), &file, &asset, "exit 100").0, Some(100));
            assert_eq!(administer(folder.path(), &file, &asset, "exit 126").0, Some(1));
            assert_eq!(administer(folder.path(), &file, &asset, "exit 113").0, Some(1));
            assert_eq!(administer(folder.path(), &file, &asset, "exit 4").0, Some(4), "zypper's own");
            for (says, code) in [
                ("E: Could not get lock /var/lib/dpkg/lock-frontend. It is held by process 1 (apt)", 115),
                ("error: failed to init transaction (unable to lock database)", 115),
                ("System management is locked by the application with pid 1 (zypper).", 115),
                ("tar: write error: No space left on device", 116),
                ("error: failed to commit transaction (not enough free disk space)", 116),
                ("E: You don't have enough free space in /var/cache/apt/archives/.", 116),
                ("E: Unable to correct problems", 100),
            ] {
                let says = format!("echo \"{says}\" >&2; exit 100");
                assert_eq!(administer(folder.path(), &file, &asset, &says).0, Some(code), "{says}");
            }
            // Swapped while the password was asked for: the tool never runs.
            for other in ["packagf", "package and more", "", "p"] {
                fs::write(&file, other).unwrap();
                assert_eq!(administer(folder.path(), &file, &asset, "exit 0"), (Some(113), String::new()));
            }
            fs::remove_file(&file).unwrap();
            assert_eq!(administer(folder.path(), &file, &asset, "exit 0"), (Some(114), String::new()));
        }

        #[test]
        fn an_installer_only_runs_if_it_is_the_right_one() {
            let folder = tempfile::tempdir().unwrap();
            let (setup, log) = (folder.path().join("setup"), folder.path().join("log"));
            fs::write(&setup, format!("#!/bin/sh\necho \"$@\" >'{}'\n", log.display())).unwrap();
            fs::set_permissions(&setup, fs::Permissions::from_mode(0o755)).unwrap();
            let right = asset(&setup);
            let run = |who: &str, size: u64| {
                run_setup(&setup, &size.to_string().into(), &right.sha256.clone().into(), &who.into())
            };
            assert!(matches!(run("-", right.size + 1), Err(Error::Damaged)) && !log.exists());
            let quiet = "/SP- /SILENT /SUPPRESSMSGBOXES /NORESTART /NOCANCEL";
            for (who, more) in
                [("-", ""), ("/ALLUSERS", " /ALLUSERS"), ("/CURRENTUSER", " /CURRENTUSER"), ("/X", "")]
            {
                run(who, right.size).unwrap();
                assert_eq!(fs::read_to_string(&log).unwrap(), format!("{quiet}{more}\n"));
            }
        }

        #[test]
        fn two_folders_change_places_at_once() {
            let place = Place::new();
            let (a, b) = (place.file("a.app/x"), place.file("b.app/y"));
            let (a, b) = (a.parent().unwrap(), b.parent().unwrap());
            // Not every disk can; the other way is tested above.
            if exchange(a, b).is_ok() {
                assert!(a.join("y").exists() && b.join("x").exists());
            }
        }

        /// Runs as the old version in a process of its own, and as the test otherwise.
        #[test]
        fn the_new_version_waits_until_the_old_one_has_gone() {
            const OLD: &str = "NEXMAP_TEST_OLD_VERSION";
            if let Some(folder) = env::var_os(OLD).map(PathBuf::from) {
                Restart::App(folder.join("new")).start().unwrap();
                thread::sleep(Duration::from_millis(400));
                fs::write(folder.join("log"), "old closes\n").unwrap();
                return;
            }
            let folder = tempfile::tempdir().unwrap();
            let (new, log) = (folder.path().join("new"), folder.path().join("log"));
            let line = format!("#!/bin/sh\ncat >/dev/null\necho \"new opens $1\" >>'{}'\n", log.display());
            fs::write(&new, line).unwrap();
            fs::set_permissions(&new, fs::Permissions::from_mode(0o755)).unwrap();
            let name = "install::tests::files::the_new_version_waits_until_the_old_one_has_gone";
            let mut old = Command::new(env::current_exe().unwrap());
            assert!(old.args([name, "--exact"]).env(OLD, folder.path()).output().unwrap().status.success());
            let began = Instant::now();
            let said = || fs::read_to_string(&log).unwrap_or_default();
            while !said().contains("new") && began.elapsed() < Duration::from_secs(10) {
                thread::sleep(Duration::from_millis(20));
            }
            assert_eq!(said(), "old closes\nnew opens --after-update\n");
        }

        #[test]
        fn a_new_version_that_does_not_start_changes_nothing() {
            let folder = tempfile::tempdir().unwrap();
            let image = folder.path().join("NexMap.AppImage");
            script(&image, "1.0.0");
            let install = Install::AppImage(image.clone());
            let new = folder.path().join("nexmap-1.1.0-linux-x86_64.AppImage");
            for body in ["#!/bin/sh\nexit 1\n", "#!/bin/sh\necho 'NexMap 0.9.0'\n", "not a program"] {
                fs::write(&new, body).unwrap();
                let tried =
                    install.install(&new, &asset(&new), &Version::new(1, 1, 0), &Version::new(1, 0, 0));
                assert!(matches!(tried, Err(Error::DoesNotStart)), "{body}");
            }
            // Changed since it was checked.
            let right = asset(&new);
            fs::write(&new, "something else").unwrap();
            assert!(matches!(
                install.install(&new, &right, &Version::new(1, 1, 0), &Version::new(1, 0, 0)),
                Err(Error::Damaged)
            ));
            says_its_version(&image, &Version::new(1, 0, 0)).unwrap();
            assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2, "nothing is left behind");
        }

        #[test]
        fn a_tool_that_runs_out_of_room_is_understood() {
            let sh =
                |words: &str| run("/bin/sh", &["-c".into(), format!("echo '{words}' >&2; exit 1").into()]);
            assert!(matches!(sh("ditto: /x/nexmap: No space left on device"), Err(Error::DiskFull)));
            assert!(matches!(sh("ditto: no such thing"), Err(Error::InstallFailed(_))));
        }

        #[test]
        fn an_older_version_never_takes_the_place_of_a_newer_one() {
            let folder = tempfile::tempdir().unwrap();
            let bundle = folder.path().join("NexMap.app");
            let inside = bundle.join("Contents/MacOS/nexmap");
            let new = folder.path().join("nexmap-1.1.0");
            fs::create_dir_all(inside.parent().unwrap()).unwrap();
            script(&new, "1.1.0");
            for (install, place) in [
                (Install::AppImage(folder.path().join("a")), folder.path().join("a")),
                (Install::MacApp { bundle, hidden: false }, inside),
                (Install::Setup { exe: folder.path().join("s"), who: Who::Me }, folder.path().join("s")),
            ] {
                for there in ["1.1.0", "2.0.0"] {
                    script(&place, there);
                    let done =
                        install.install(&new, &asset(&new), &Version::new(1, 1, 0), &Version::new(1, 0, 0));
                    assert!(matches!(done, Ok(Outcome::Restart(Restart::App(p))) if p == place), "{there}");
                    says_its_version(&place, &Version::parse(there).unwrap()).unwrap();
                }
            }
        }

        #[test]
        fn a_folder_that_cannot_be_written_to_is_left_to_the_person() {
            let folder = tempfile::tempdir().unwrap();
            let shut = folder.path().join("shut");
            fs::create_dir(&shut).unwrap();
            let (image, new) = (shut.join("NexMap.AppImage"), folder.path().join("new.AppImage"));
            script(&image, "1.0.0");
            script(&new, "1.1.0");
            fs::set_permissions(&shut, fs::Permissions::from_mode(0o500)).unwrap();
            // Someone who may write anywhere cannot see this.
            if tempfile::tempfile_in(&shut).is_err() {
                let done = Install::AppImage(image)
                    .install(&new, &asset(&new), &Version::new(1, 1, 0), &Version::new(1, 0, 0))
                    .unwrap();
                assert!(matches!(done, Outcome::ByHand { show: Some(_), .. }));
            }
            fs::set_permissions(&shut, fs::Permissions::from_mode(0o700)).unwrap();
        }
    }

    #[test]
    fn an_installer_that_did_not_finish_is_told_of_once() {
        let folder = tempfile::tempdir().unwrap();
        let setup = Install::Setup { exe: "nexmap.exe".into(), who: Who::Me };
        fs::write(folder.path().join(RECORD), "1.1.0").unwrap();
        let now = Version::new(1, 0, 0);
        assert_eq!(setup.settle(folder.path(), &now), Some(Version::new(1, 1, 0)));
        assert_eq!(setup.settle(folder.path(), &now), None);
    }
}
