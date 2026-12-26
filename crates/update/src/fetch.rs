//! Reading from the release page. Every step is one that a hostile network could try to
//! bend, so each address, length and hash is checked, and nothing unsigned is believed.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek as _, SeekFrom, Write as _},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use ring::digest::{Context, SHA256};
use semver::Version;
use ureq::{
    Agent, Body,
    config::Config,
    http::{Response, StatusCode, header},
    tls::{Certificate, RootCerts, TlsConfig},
};
use url::Url;

use crate::{Asset, Error, Kind, Manifest, PublicKey, REPOSITORY, Signed, key};

/// What was fetched about the new version, kept beside the download.
pub(crate) const LIST: &str = "update.json";
pub(crate) const LIST_SIGNATURE: &str = "update.json.sig";
const LARGEST_MANIFEST: u64 = 1 << 20;
const LARGEST_SIGNATURE: u64 = 1024;
const MOST_REDIRECTS: usize = 5;
/// How long to wait for the next bytes before giving up.
const QUIET: Duration = Duration::from_secs(20);
/// The most a small file may take in all.
const SMALL: Duration = Duration::from_secs(60);
const CHUNK: usize = 64 * 1024;

/// What looking for a new version came to.
#[derive(Debug)]
pub enum Found {
    /// The version in use is the newest.
    Newest,
    Newer(Box<Manifest>),
}

/// Where new versions are, and which addresses may be asked for them.
#[derive(Clone)]
enum Source {
    GitHub,
    /// A server on this computer, for tests.
    Here(Url),
}

impl Source {
    fn base(&self) -> &str {
        match self {
            Self::GitHub => REPOSITORY,
            Self::Here(url) => url.as_str().trim_end_matches('/'),
        }
    }

    fn allows(&self, url: &Url) -> bool {
        let host = url.host_str().unwrap_or_default();
        let plain = url.username().is_empty() && url.password().is_none();
        plain
            && match self {
                Self::GitHub => {
                    url.scheme() == "https"
                        && url.port().is_none()
                        && (host == "github.com" || host.ends_with(".githubusercontent.com"))
                }
                Self::Here(ours) => {
                    host == "127.0.0.1" && url.scheme() == "http" && url.port() == ours.port()
                }
            }
    }
}

/// Asks GitHub about new versions. Calls block: use a background thread.
#[derive(Clone)]
pub struct Client {
    source: Source,
    keys: Vec<PublicKey>,
    /// The version in use.
    version: Version,
}

impl Client {
    /// For the version in use, trusting the keys compiled into it.
    pub fn new(version: Version) -> Result<Self, Error> {
        let keys = PublicKey::ours();
        if keys.is_empty() {
            return Err(Error::NoKey);
        }
        Ok(Self { source: Source::GitHub, keys, version })
    }

    /// For tests: reads from a port of this computer and from nowhere else.
    #[doc(hidden)]
    pub fn on_this_computer(port: u16, keys: Vec<PublicKey>, version: Version) -> Option<Self> {
        let url = Url::parse(&format!("http://127.0.0.1:{port}")).ok()?;
        Some(Self { source: Source::Here(url), keys, version })
    }

    /// The version in use.
    pub fn version(&self) -> &Version {
        &self.version
    }

    /// Looks for a version newer than the one in use.
    pub fn look(&self) -> Result<Found, Error> {
        let at = format!("{}/releases/latest/download/update.json", self.source.base());
        let agent = self.agent(Some(SMALL))?;
        let both = || -> Result<(Vec<u8>, Vec<u8>), Error> {
            Ok((
                self.small(&agent, &at, LARGEST_MANIFEST)?,
                self.small(&agent, &format!("{at}.sig"), LARGEST_SIGNATURE)?,
            ))
        };
        let (mut bytes, mut signature) = both()?;
        if key::verify(&self.keys, &bytes, &signature).is_err() {
            // A release published between the two reads gives one file of each. Reading
            // again tells that from a file that nobody has signed.
            let again = both()?;
            key::verify(&self.keys, &again.0, &again.1)?;
            (bytes, signature) = again;
        }
        let mut manifest = Manifest::read(&bytes)?;
        manifest.signed = Some(Signed { list: bytes, signature });
        // An older one, however well signed, is never offered.
        Ok(if manifest.version > self.version { Found::Newer(Box::new(manifest)) } else { Found::Newest })
    }

    /// Fetches one file of a newer version into a folder, checks it, and gives its path.
    /// Carries on from where an earlier try stopped. `progress` is told how many bytes
    /// are there.
    pub fn download(
        &self,
        manifest: &Manifest,
        asset: &Asset,
        folder: &Path,
        progress: &dyn Fn(u64),
        stop: &AtomicBool,
    ) -> Result<PathBuf, Error> {
        manifest.check()?;
        if manifest.version <= self.version {
            return Err(Error::NotNewer(manifest.version.to_string()));
        }
        private_folder(folder).map_err(Error::disk("make a folder for the download"))?;
        tidy(folder, &asset.name);
        let done = folder.join(&asset.name);
        if is_intact(&done, asset) {
            progress(asset.size);
            keep_list(manifest, asset, folder);
            return Ok(done);
        }
        let part = folder.join(format!("{}.part", asset.name));
        let url = format!("{}/releases/download/v{}/{}", self.source.base(), manifest.version, asset.name);
        let agent = self.agent(None)?;
        let began_before = fs::metadata(&part).is_ok_and(|m| m.len() > 0);
        let mut fetched = self.fill(&agent, &url, asset, &part, progress, stop);
        if began_before && matches!(fetched, Err(Error::Damaged)) {
            // The start was from another file, so begin again.
            fetched = self.fill(&agent, &url, asset, &part, progress, stop);
        }
        fetched?;
        let _ = fs::remove_file(&done);
        fs::rename(&part, &done).map_err(Error::disk("keep the download"))?;
        keep_list(manifest, asset, folder);
        Ok(done)
    }

    /// Brings `part` to its full length. A file that turns out wrong is deleted.
    fn fill(
        &self,
        agent: &Agent,
        url: &str,
        asset: &Asset,
        part: &Path,
        progress: &dyn Fn(u64),
        stop: &AtomicBool,
    ) -> Result<(), Error> {
        let saving = "save the download";
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(part)
            .map_err(Error::disk(saving))?;
        let mut hash = Context::new(&SHA256);
        let mut have = file.metadata().map_err(Error::disk(saving))?.len();
        if have > asset.size {
            have = 0;
        }
        let mut chunk = vec![0; CHUNK];
        if have > 0 {
            let mut kept = (&file).take(have);
            loop {
                let n = kept.read(&mut chunk).map_err(Error::disk("read the download"))?;
                if n == 0 {
                    break;
                }
                hash.update(chunk.get(..n).unwrap_or_default());
            }
        }
        if have < asset.size {
            let mut response = self.get(agent, url, have)?;
            let carries_on = response.status() == StatusCode::PARTIAL_CONTENT
                && response
                    .headers()
                    .get(header::CONTENT_RANGE)
                    .and_then(|range| range.to_str().ok())
                    .is_some_and(|range| range.starts_with(&format!("bytes {have}-")));
            if have > 0 && !carries_on {
                have = 0;
                hash = Context::new(&SHA256);
            }
            file.set_len(have).map_err(Error::disk(saving))?;
            file.seek(SeekFrom::Start(have)).map_err(Error::disk(saving))?;
            let coming = response.body().content_length();
            if coming.is_some_and(|coming| have.saturating_add(coming) != asset.size) {
                drop(file);
                let _ = fs::remove_file(part);
                return Err(Error::Damaged);
            }
            progress(have);
            let mut body = response.body_mut().as_reader();
            loop {
                if stop.load(Ordering::Relaxed) {
                    return Err(Error::Stopped);
                }
                let n = match body.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => {
                        return Err(lost(trouble(ureq::Error::from(e))));
                    }
                };
                // Asked again, because the read may have waited a long time.
                if stop.load(Ordering::Relaxed) {
                    return Err(Error::Stopped);
                }
                have += n as u64;
                if have > asset.size {
                    drop(file);
                    let _ = fs::remove_file(part);
                    return Err(Error::Damaged);
                }
                let read = chunk.get(..n).unwrap_or_default();
                hash.update(read);
                file.write_all(read).map_err(Error::disk(saving))?;
                progress(have);
            }
            if have < asset.size {
                return Err(Error::CutOff);
            }
            file.sync_all().map_err(Error::disk(saving))?;
        }
        drop(file);
        if !matches(hash, &asset.sha256) {
            let _ = fs::remove_file(part);
            return Err(Error::Damaged);
        }
        Ok(())
    }

    fn small(&self, agent: &Agent, url: &str, most: u64) -> Result<Vec<u8>, Error> {
        let mut response = self.get(agent, url, 0)?;
        let mut bytes = Vec::new();
        let read = response.body_mut().as_reader().take(most + 1).read_to_end(&mut bytes);
        read.map_err(|e| trouble(ureq::Error::from(e)))?;
        if bytes.len() as u64 > most { Err(Error::TooLarge) } else { Ok(bytes) }
    }

    /// Asks for an address, following GitHub to its own file servers and nowhere else.
    fn get(&self, agent: &Agent, url: &str, from: u64) -> Result<Response<Body>, Error> {
        let mut url = Url::parse(url).map_err(|e| Error::Unreadable(e.to_string()))?;
        for _ in 0..=MOST_REDIRECTS {
            if !self.source.allows(&url) {
                return Err(Error::Elsewhere(url.host_str().unwrap_or("nowhere").chars().take(80).collect()));
            }
            let mut request = agent.get(url.as_str());
            if from > 0 {
                request = request.header(header::RANGE, format!("bytes={from}-"));
            }
            let response = request.call().map_err(trouble)?;
            let status = response.status();
            if status.is_redirection() {
                let to = response.headers().get(header::LOCATION).and_then(|to| to.to_str().ok());
                let to = to.and_then(|to| url.join(to).ok());
                url = to.ok_or_else(|| Error::Unreadable("it points nowhere".into()))?;
                continue;
            }
            return match status.as_u16() {
                200 | 206 => Ok(response),
                // More was asked for than there is, so what is here is not from this file.
                416 if from > 0 => self.get(agent, url.as_str(), 0),
                404 | 410 => Err(Error::Missing),
                other => Err(Error::Refused(other)),
            };
        }
        Err(Error::Unreadable("it keeps pointing somewhere else".into()))
    }

    fn agent(&self, whole: Option<Duration>) -> Result<Agent, Error> {
        let mut config = Config::builder()
            .http_status_as_error(false)
            // Each step is looked at first, so they are followed by hand.
            .max_redirects(0)
            .max_redirects_will_error(false)
            // The same for everyone who has this version.
            .user_agent(format!("NexMap/{}", self.version))
            .timeout_resolve(Some(QUIET))
            .timeout_connect(Some(QUIET))
            .timeout_recv_response(Some(QUIET))
            .timeout_per_read(Some(QUIET))
            .timeout_global(whole);
        match self.source {
            Source::Here(_) => config = config.proxy(None),
            Source::GitHub => {
                let roots = roots()?;
                #[expect(
                    deprecated,
                    reason = "it cannot hide this from a future computer, and all of it is public"
                )]
                let provider = Arc::new(rustls::crypto::ring::default_provider());
                let tls = TlsConfig::builder()
                    .root_certs(roots)
                    .unversioned_rustls_crypto_provider(provider)
                    .build();
                config = config.https_only(true).tls_config(tls);
            }
        }
        Ok(config.build().new_agent())
    }
}

/// Who may vouch for a connection: whoever the system trusts, so that a workplace's
/// certificate works too. What is fetched has to be signed whoever does.
fn roots() -> Result<RootCerts, Error> {
    // A new Windows lists only a few, and adds the others as they are needed, so the list
    // does not have GitHub's until something else has asked for it. Windows itself knows.
    if cfg!(windows) {
        return Ok(RootCerts::PlatformVerifier);
    }
    let found = rustls_native_certs::load_native_certs();
    let certs: Vec<_> = found.certs.iter().map(|c| Certificate::from_der(c.as_ref()).to_owned()).collect();
    if certs.is_empty() { Err(Error::NotSecure) } else { Ok(RootCerts::new_with_certs(&certs)) }
}

/// What went wrong with a connection, in terms a person can act on.
fn trouble(error: ureq::Error) -> Error {
    use ureq::{Error as E, Timeout};
    match error {
        E::Timeout(Timeout::Resolve | Timeout::Connect) => Error::Offline,
        E::Timeout(_) => Error::TooSlow,
        E::Tls(_) | E::Rustls(_) | E::Pem(_) | E::TlsRequired | E::RequireHttpsOnly(_) => Error::NotSecure,
        E::BodyExceedsLimit(_) | E::LargeResponseHeader(..) => Error::TooLarge,
        E::Io(e) if e.get_ref().is_some_and(|inner| inner.is::<rustls::Error>()) => Error::NotSecure,
        E::Io(e) if matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock) => Error::TooSlow,
        _ => Error::Offline,
    }
}

/// The same once a download is under way. Silence is then a lost connection too, and what
/// there is of the file is kept.
fn lost(error: Error) -> Error {
    match error {
        Error::Offline | Error::TooSlow => Error::CutOff,
        other => other,
    }
}

fn matches(hash: Context, sha256: &str) -> bool {
    let hex: String = hash.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect();
    hex.eq_ignore_ascii_case(sha256)
}

/// Whether a file on disk is, right now, exactly what the signed list describes.
pub(crate) fn is_intact(path: &Path, asset: &Asset) -> bool {
    let Ok(mut file) = File::open(path) else { return false };
    is_this(&mut file, asset.size, &asset.sha256)
}

/// The same for bytes in memory.
#[cfg(target_os = "linux")]
pub(crate) fn is_these(bytes: &[u8], asset: &Asset) -> bool {
    let mut hash = Context::new(&SHA256);
    hash.update(bytes);
    bytes.len() as u64 == asset.size && matches(hash, &asset.sha256)
}

/// The same for a file that is open already.
pub(crate) fn is_this(file: &mut File, size: u64, sha256: &str) -> bool {
    file.metadata().is_ok_and(|m| m.is_file() && m.len() == size)
        && hash_file(file).is_ok_and(|hash| matches(hash, sha256))
}

pub(crate) fn hash_file(file: &mut File) -> io::Result<Context> {
    let mut hash = Context::new(&SHA256);
    let mut chunk = vec![0; CHUNK];
    loop {
        match file.read(&mut chunk)? {
            0 => return Ok(hash),
            n => hash.update(chunk.get(..n).unwrap_or_default()),
        }
    }
}

/// Keeps what was signed beside a package, for the administrator's part to check again.
/// Without it the package can still be installed, but the question for the password is
/// harder to understand.
fn keep_list(manifest: &Manifest, asset: &Asset, folder: &Path) {
    let is_package = [Kind::Deb, Kind::Rpm, Kind::Pacman].iter().any(|kind| kind.word() == asset.kind);
    if let Some(signed) = manifest.signed.as_ref().filter(|_| is_package) {
        let _ = fs::write(folder.join(LIST), &signed.list);
        let _ = fs::write(folder.join(LIST_SIGNATURE), &signed.signature);
    }
}

/// A folder only this person can write to, because what is in it gets installed.
fn private_folder(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Removes downloads of other versions. Only files named as ours are touched.
fn tidy(folder: &Path, keep: &str) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if name.starts_with("nexmap-") && name.strip_suffix(".part").unwrap_or(name) != keep {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Removes every download.
pub(crate) fn clear(folder: &Path) {
    tidy(folder, "");
    for name in [LIST, LIST_SIGNATURE] {
        let _ = fs::remove_file(folder.join(name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_githubs_own_addresses_over_https_are_asked() {
        let allows = |url: &str| Source::GitHub.allows(&Url::parse(url).unwrap());
        for good in [
            "https://github.com/NetBlueprints/nexmap/releases/latest/download/update.json",
            "https://release-assets.githubusercontent.com/x?sig=1",
            "https://objects.githubusercontent.com/x",
        ] {
            assert!(allows(good), "{good}");
        }
        for bad in [
            "http://github.com/x",
            "https://github.com.example.net/x",
            "https://githubusercontent.com.example.net/x",
            "https://evilgithubusercontent.com/x",
            "https://example.net/github.com",
            "https://someone@github.com/x",
            "https://github.com:8443/x",
            "https://192.0.2.7/x",
            "ftp://github.com/x",
            "file:///x",
        ] {
            assert!(!allows(bad), "{bad}");
        }
    }

    #[test]
    fn a_download_that_falls_silent_has_lost_its_connection() {
        let silent = || trouble(ureq::Error::Timeout(ureq::Timeout::RecvBody));
        assert!(matches!(silent(), Error::TooSlow));
        assert!(matches!(lost(silent()), Error::CutOff));
        assert!(matches!(lost(Error::NotSecure), Error::NotSecure));
    }

    #[test]
    fn without_a_key_there_is_no_client() {
        let made = Client::new(Version::new(0, 2, 0));
        assert_eq!(matches!(made, Err(Error::NoKey)), crate::PUBLIC_KEYS.is_empty());
    }
}
