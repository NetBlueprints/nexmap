//! Finding and fetching a new version from a server on this computer that behaves well,
//! badly, or not at all.

#![allow(clippy::unwrap_used)]

use std::{
    collections::HashMap,
    fs,
    io::{BufRead as _, BufReader, Write as _},
    net::{TcpListener, TcpStream},
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
};

use nexmap_update::{Client, Error, Found, Kind, Manifest, SigningKey, Version};
use serde_json::{Value, json};

const LIST: &str = "/releases/latest/download/update.json";
const SIGNATURE: &str = "/releases/latest/download/update.json.sig";
const FILE: &str = "/releases/download/v1.1.0/nexmap-1.1.0-linux-x86_64.AppImage";

/// One answer, written out in full.
#[derive(Clone)]
struct Answer {
    status: &'static str,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
    /// Honours a request for the rest of a file.
    ranges: bool,
}

impl Answer {
    fn ok(body: impl Into<Vec<u8>>) -> Self {
        Self { status: "200 OK", headers: Vec::new(), body: body.into(), ranges: true }
    }

    fn status(status: &'static str) -> Self {
        Self { status, headers: Vec::new(), body: Vec::new(), ranges: false }
    }

    fn to(place: impl Into<String>) -> Self {
        Self { headers: vec![("Location", place.into())], ..Self::status("302 Found") }
    }

    fn with(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }
}

type Answers = HashMap<&'static str, Vec<Answer>>;

struct Server {
    port: u16,
    /// Several answers to one address are given in turn, and the last one from then on.
    answers: Arc<Mutex<Answers>>,
    heard: Arc<Mutex<Vec<String>>>,
    key: SigningKey,
}

impl Server {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (answers, heard) = (Arc::new(Mutex::new(Answers::new())), Arc::new(Mutex::new(Vec::new())));
        let (theirs, listening) = (answers.clone(), heard.clone());
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = answer(stream, &theirs, &listening);
            }
        });
        Self { port, answers, heard, key: SigningKey::new().unwrap() }
    }

    fn on(&self, path: &'static str, answers: impl Into<Vec<Answer>>) -> &Self {
        self.answers.lock().unwrap().insert(path, answers.into());
        self
    }

    /// Offers a list, signed by this server's key.
    fn list(&self, list: &Value) -> &Self {
        let bytes = list.to_string().into_bytes();
        let signature = self.key.sign(&bytes);
        self.on(LIST, [Answer::ok(bytes)]).on(SIGNATURE, [Answer::ok(signature)])
    }

    fn client(&self) -> Client {
        self.client_for("1.0.0")
    }

    fn client_for(&self, version: &str) -> Client {
        let keys = vec![self.key.public().unwrap()];
        Client::on_this_computer(self.port, keys, Version::parse(version).unwrap()).unwrap()
    }

    fn newer(&self) -> Box<Manifest> {
        match self.client().look().unwrap() {
            Found::Newer(manifest) => manifest,
            Found::Newest => panic!("nothing newer"),
        }
    }

    fn heard(&self) -> String {
        self.heard.lock().unwrap().join("\n")
    }
}

fn answer(stream: TcpStream, answers: &Mutex<Answers>, heard: &Mutex<Vec<String>>) -> std::io::Result<()> {
    let mut out = stream.try_clone()?;
    let mut lines = BufReader::new(stream).lines();
    let asked = lines.next().unwrap_or(Ok(String::new()))?;
    let mut from = 0;
    let mut said = vec![asked.clone()];
    for line in lines {
        let line = line?;
        if line.is_empty() {
            break;
        }
        if let Some(range) = line.to_lowercase().strip_prefix("range: bytes=") {
            from = range.trim_end_matches('-').parse().unwrap();
        }
        said.push(line);
    }
    heard.lock().unwrap().extend(said);
    let path = asked.split(' ').nth(1).unwrap_or_default().to_owned();
    let answer = match answers.lock().unwrap().get_mut(path.as_str()) {
        Some(list) if list.len() > 1 => list.remove(0),
        Some(list) => list[0].clone(),
        None => Answer::status("404 Not Found"),
    };
    let (mut status, mut headers, mut body) = (answer.status, answer.headers, answer.body);
    if from > 0 && answer.ranges {
        if from >= body.len() {
            (status, body) = ("416 Range Not Satisfiable", Vec::new());
        } else {
            headers.push(("Content-Range", format!("bytes {from}-{}/{}", body.len() - 1, body.len())));
            (status, body) = ("206 Partial Content", body.split_off(from));
        }
    }
    if !headers.iter().any(|(name, _)| ["Content-Length", "Transfer-Encoding"].contains(name)) {
        headers.push(("Content-Length", body.len().to_string()));
    }
    write!(out, "HTTP/1.1 {status}\r\nConnection: close\r\n")?;
    for (name, value) in headers {
        write!(out, "{name}: {value}\r\n")?;
    }
    out.write_all(b"\r\n")?;
    out.write_all(&body)
}

fn contents() -> Vec<u8> {
    (0..300_000_u32).flat_map(|n| n.to_le_bytes()).collect()
}

fn sha256(bytes: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, bytes).as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

fn list(version: &str) -> Value {
    let body = contents();
    json!({
        "format": 1, "version": version, "date": "2026-02-03",
        "notes": [{ "version": version, "text": "- better" }],
        "files": [{
            "name": "nexmap-1.1.0-linux-x86_64.AppImage", "kind": "appimage", "system": "linux",
            "processor": "x86_64", "size": body.len(), "sha256": sha256(&body),
        }],
    })
}

fn fetch(server: &Server, folder: &Path) -> Result<std::path::PathBuf, Error> {
    let manifest = server.newer();
    let asset = manifest.file(Kind::AppImage, "linux", "x86_64").unwrap();
    server.client().download(&manifest, asset, folder, &|_| {}, &AtomicBool::new(false))
}

#[test]
fn what_was_signed_is_kept_beside_a_package() {
    let server = Server::new();
    let mut signed = list("1.1.0");
    signed["files"][0]["kind"] = "deb".into();
    signed["files"][0]["name"] = "nexmap-1.1.0-linux-x86_64.deb".into();
    server
        .list(&signed)
        .on("/releases/download/v1.1.0/nexmap-1.1.0-linux-x86_64.deb", [Answer::ok(contents())]);
    let folder = tempfile::tempdir().unwrap();
    let manifest = server.newer();
    let asset = manifest.file(Kind::Deb, "linux", "x86_64").unwrap();
    // The second time the file is there already.
    for _ in 0..2 {
        server.client().download(&manifest, asset, folder.path(), &|_| {}, &AtomicBool::new(false)).unwrap();
        let kept = |name: &str| fs::read(folder.path().join(name)).unwrap();
        assert_eq!(kept("update.json"), signed.to_string().into_bytes());
        assert_eq!(kept("update.json.sig"), server.key.sign(signed.to_string().as_bytes()).into_bytes());
        fs::remove_file(folder.path().join("update.json")).unwrap();
    }
}

#[test]
fn a_newer_version_is_found_and_fetched() {
    let server = Server::new();
    server.list(&list("1.1.0")).on(FILE, [Answer::to("/elsewhere?token=1")]);
    server.on("/elsewhere?token=1", [Answer::ok(contents())]);
    let folder = tempfile::tempdir().unwrap();
    let manifest = server.newer();
    let asset = manifest.file(Kind::AppImage, "linux", "x86_64").unwrap();
    let seen = AtomicU64::new(0);
    let progress = |n| seen.store(n, Ordering::Relaxed);
    let old = folder.path().join("nexmap-1.0.5-linux-x86_64.AppImage.part");
    fs::write(&old, "left over").unwrap();
    let stop = AtomicBool::new(false);
    let file = server.client().download(&manifest, asset, folder.path(), &progress, &stop).unwrap();
    assert_eq!(fs::read(&file).unwrap(), contents());
    assert_eq!(seen.load(Ordering::Relaxed), asset.size);
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1, "only the file is left");
    // Everyone who has this version looks the same from outside.
    let heard = server.heard().to_lowercase();
    assert!(heard.contains("user-agent: nexmap/1.0.0\n"));
    let expected = ["get ", "host:", "user-agent:", "accept:", "accept-encoding:"];
    for line in heard.lines() {
        assert!(expected.iter().any(|known| line.starts_with(known)), "{line}");
    }
    // It is there already, so nothing is asked for again.
    let before = server.heard().len();
    server.client().download(&manifest, asset, folder.path(), &progress, &stop).unwrap();
    assert_eq!(server.heard().len(), before);
}

#[test]
fn an_older_or_equal_version_is_never_offered() {
    let server = Server::new();
    server.list(&list("1.1.0"));
    for version in ["1.1.0", "1.2.0", "2.0.0"] {
        assert!(matches!(server.client_for(version).look().unwrap(), Found::Newest), "{version}");
    }
    // Not even when the app asks for it.
    let manifest = server.newer();
    let folder = tempfile::tempdir().unwrap();
    let stop = AtomicBool::new(false);
    let tried =
        server.client_for("1.1.0").download(&manifest, &manifest.files[0], folder.path(), &|_| {}, &stop);
    assert!(matches!(tried, Err(Error::NotNewer(_))));
}

#[test]
fn nothing_unsigned_is_read() {
    let server = Server::new();
    let bytes = list("1.1.0").to_string().into_bytes();
    let stranger = SigningKey::new().unwrap().sign(&bytes);
    server.on(LIST, [Answer::ok(bytes.clone())]);
    for signature in [stranger.into_bytes(), Vec::new(), b"<html>".to_vec()] {
        server.on(SIGNATURE, [Answer::ok(signature)]);
        assert!(matches!(server.client().look(), Err(Error::NotSigned)));
    }
    // Signed by nobody and not even readable: the signature is what it stops at.
    server.on(LIST, [Answer::ok("{")]);
    assert!(matches!(server.client().look(), Err(Error::NotSigned)));
    // Signed and damaged.
    server.on(SIGNATURE, [Answer::ok(server.key.sign(b"{"))]);
    assert!(matches!(server.client().look(), Err(Error::Unreadable(_))));
}

#[test]
fn a_release_made_between_two_reads_is_read_again() {
    let server = Server::new();
    let (old, new) = (list("1.0.0").to_string(), list("1.1.0").to_string());
    server.on(LIST, [Answer::ok(old), Answer::ok(new.clone())]);
    server.on(SIGNATURE, [Answer::ok(server.key.sign(new.as_bytes()))]);
    assert_eq!(server.newer().version, Version::new(1, 1, 0));
}

#[test]
fn a_later_format_sends_people_to_the_page() {
    let server = Server::new();
    server.list(&json!({ "format": 2, "surprise": [] }));
    let error = server.client().look().unwrap_err();
    assert!(matches!(error, Error::TooOld) && error.wants_page());
}

#[test]
fn far_too_much_is_not_read() {
    let server = Server::new();
    server.on(LIST, [Answer::ok(vec![b' '; 3 << 20])]);
    assert!(matches!(server.client().look(), Err(Error::TooLarge)));
    // Nor when the length is not given away.
    let chunk = format!("{:x}\r\n{}\r\n", 2 << 20, " ".repeat(2 << 20));
    server.on(LIST, [Answer::ok(chunk).with("Transfer-Encoding", "chunked")]);
    assert!(matches!(server.client().look(), Err(Error::TooLarge)));
}

#[test]
fn being_sent_elsewhere_is_refused() {
    let server = Server::new();
    for place in ["http://192.0.2.7/x", "http://localhost/x", "https://127.0.0.1/x", "file:///etc/hosts"] {
        server.on(LIST, [Answer::to(place)]);
        assert!(matches!(server.client().look(), Err(Error::Elsewhere(_))), "{place}");
    }
    server.on(LIST, [Answer::to(LIST)]);
    assert!(matches!(server.client().look(), Err(Error::Unreadable(_))), "round and round");
    server.on(LIST, [Answer::status("302 Found")]);
    assert!(matches!(server.client().look(), Err(Error::Unreadable(_))));
}

#[test]
fn trouble_at_the_other_end_is_told_apart() {
    let server = Server::new();
    assert!(matches!(server.client().look(), Err(Error::Missing)));
    server.on(LIST, [Answer::status("503 Service Unavailable")]);
    assert!(matches!(server.client().look(), Err(Error::Refused(503))));
    let nobody = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let client = Client::on_this_computer(nobody, Vec::new(), Version::new(1, 0, 0)).unwrap();
    assert!(matches!(client.look(), Err(Error::Offline)));
}

#[test]
fn a_download_carries_on_where_it_stopped() {
    let server = Server::new();
    let whole = contents();
    let mut cut = Answer::ok(whole[..500_000].to_vec());
    cut.ranges = false;
    let cut = cut.with("Content-Length", whole.len().to_string());
    server.list(&list("1.1.0")).on(FILE, [cut, Answer::ok(whole.clone())]);
    let folder = tempfile::tempdir().unwrap();
    assert!(matches!(fetch(&server, folder.path()), Err(Error::CutOff)));
    let file = fetch(&server, folder.path()).unwrap();
    assert_eq!(fs::read(file).unwrap(), whole);
    assert!(server.heard().contains("bytes=500000-"));
}

#[test]
fn a_start_from_another_file_is_begun_again() {
    let part = "nexmap-1.1.0-linux-x86_64.AppImage.part";
    let whole = contents();
    let mut deaf = Answer::ok(whole.clone());
    deaf.ranges = false;
    // A server that sends the rest, and one that only ever sends all of it.
    for answer in [Answer::ok(whole.clone()), deaf] {
        let server = Server::new();
        server.list(&list("1.1.0")).on(FILE, [answer]);
        for start in [vec![7; 1000], vec![7; whole.len()], vec![7; whole.len() + 5]] {
            let folder = tempfile::tempdir().unwrap();
            fs::write(folder.path().join(part), start).unwrap();
            let file = fetch(&server, folder.path()).unwrap();
            assert_eq!(fs::read(file).unwrap(), whole);
        }
    }
}

#[test]
fn a_wrong_file_is_thrown_away() {
    let server = Server::new();
    let mut changed = contents();
    changed[1234] ^= 1;
    let longer = [contents(), vec![0]].concat();
    let endless = format!("{:x}\r\n", 4 << 20).into_bytes();
    let endless = Answer::ok([endless, vec![0; 4 << 20], b"\r\n0\r\n\r\n".to_vec()].concat());
    server.list(&list("1.1.0"));
    for answer in [
        Answer::ok(changed),
        Answer::ok(longer),
        Answer::ok("short"),
        endless.with("Transfer-Encoding", "chunked"),
    ] {
        server.on(FILE, [answer]);
        let folder = tempfile::tempdir().unwrap();
        assert!(matches!(fetch(&server, folder.path()), Err(Error::Damaged)));
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }
}

#[test]
fn stopping_keeps_what_there_is() {
    let server = Server::new();
    server.list(&list("1.1.0")).on(FILE, [Answer::ok(contents())]);
    let manifest = server.newer();
    let folder = tempfile::tempdir().unwrap();
    let stop = AtomicBool::new(false);
    let progress = |n| stop.store(n > 100_000, Ordering::Relaxed);
    let tried = server.client().download(&manifest, &manifest.files[0], folder.path(), &progress, &stop);
    assert!(matches!(tried, Err(Error::Stopped)));
    assert!(fetch(&server, folder.path()).is_ok());
    assert!(server.heard().to_lowercase().contains("range: bytes="));
}
