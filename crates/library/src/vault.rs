//! Password-protected files, and the same key material used to seal a protected
//! project's rows in the catalogue.
//!
//! The file envelope is the web app's: AES-256-GCM under a key stretched from the
//! password with PBKDF2-SHA-256, with the envelope's settings authenticated.
//! There is no recovery: a lost password means a lost file.

use aes_gcm::{
    Aes256Gcm, Nonce,
    aead::{Aead, KeyInit, Payload},
};
use base64::{
    Engine,
    alphabet::STANDARD as ALPHABET,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
};
use nexmap_model::MadeHere;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;
use zeroize::Zeroizing;

use crate::{Error, Result};

const MARK: &str = "nexmap-protected";
const VERSION: u32 = 1;
/// OWASP's 2023 floor for PBKDF2-HMAC-SHA-256.
pub const ITERATIONS: u32 = 600_000;
/// What a file may ask for. Below is a weakened file; far above is one made to hang the app.
const MIN_ITERATIONS: u32 = 100_000;
const MAX_ITERATIONS: u32 = 5_000_000;
/// The shortest password a project can be given.
pub const MIN_PASSWORD: usize = 8;

const BASE64: GeneralPurpose = GeneralPurpose::new(
    &ALPHABET,
    GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

type Key = Zeroizing<[u8; 32]>;

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut out = [0; N];
    getrandom::fill(&mut out).map_err(|_| Error::NoRandom)?;
    Ok(out)
}

fn encrypt(key: &Key, text: &[u8], aad: &[u8]) -> Result<([u8; 12], Vec<u8>)> {
    let iv = random::<12>()?; // fresh for every save
    let cipher = Aes256Gcm::new((&**key).into());
    // The only failure is a message over GCM's 64 GB.
    let data = cipher
        .encrypt(&Nonce::from(iv), Payload { msg: text, aad })
        .map_err(|_| Error::Limit { what: "The project", limit: "64 GB".into() })?;
    Ok((iv, data))
}

fn decrypt(key: &Key, iv: [u8; 12], data: &[u8], aad: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    let cipher = Aes256Gcm::new((&**key).into());
    cipher.decrypt(&Nonce::from(iv), Payload { msg: data, aad }).ok().map(Zeroizing::new)
}

/// A key ready to protect further saves of the same project. Wiped when dropped.
#[derive(Clone)]
pub(crate) struct Lock {
    key: Key,
    pub salt: Vec<u8>,
    iterations: u32,
    /// Tells a file from others under the same key. Empty for the first of them.
    copy: Vec<u8>,
}

impl Lock {
    pub fn new(password: &str) -> Result<Self> {
        if password.chars().count() < MIN_PASSWORD {
            return Err(Error::PasswordTooShort(MIN_PASSWORD));
        }
        Self::renew(password)
    }

    /// A fresh key for a password already in use, however short an older app let it be.
    pub fn renew(password: &str) -> Result<Self> {
        Ok(Self::derive(password, random::<16>()?.to_vec(), ITERATIONS))
    }

    fn derive(password: &str, salt: Vec<u8>, iterations: u32) -> Self {
        // Same letters, same password, however the keyboard composed them.
        let password: Zeroizing<String> = Zeroizing::new(password.nfkc().collect());
        let mut key = Key::default();
        pbkdf2::pbkdf2_hmac::<sha2::Sha256>(password.as_bytes(), &salt, iterations, &mut *key);
        Self { key, salt, iterations, copy: Vec::new() }
    }

    /// For another file under the same password, which is a project of its own.
    pub fn for_copy(&self) -> Result<Self> {
        Ok(Self { copy: random::<16>()?.to_vec(), ..self.clone() })
    }

    /// What a protected file is recognised by without its password.
    pub fn mark(&self) -> Vec<u8> {
        [&*self.salt, &self.copy].concat()
    }

    /// Wraps project text in the envelope a `.nexmap` file holds.
    pub fn protect(&self, text: &str) -> Result<String> {
        let salt = BASE64.encode(&self.salt);
        let (iv, data) = encrypt(&self.key, text.as_bytes(), &context(self.iterations, &salt))?;
        let envelope = EnvelopeOut {
            format: MARK,
            version: VERSION,
            made_with: MadeHere,
            kdf: Kdf { name: "PBKDF2-SHA-256", iterations: self.iterations, salt },
            cipher: Cipher { name: "AES-256-GCM", iv: BASE64.encode(iv) },
            copy: BASE64.encode(&self.copy),
            data: BASE64.encode(data),
        };
        serde_json::to_string_pretty(&envelope).map_err(|e| Error::BadProject(e.to_string()))
    }
}

#[derive(Serialize)]
struct EnvelopeOut {
    format: &'static str,
    version: u32,
    #[serde(rename = "madeWith")]
    made_with: MadeHere,
    kdf: Kdf,
    cipher: Cipher,
    #[serde(skip_serializing_if = "String::is_empty")]
    copy: String,
    data: String,
}
#[derive(Serialize)]
struct Kdf {
    name: &'static str,
    iterations: u32,
    salt: String,
}
#[derive(Serialize)]
struct Cipher {
    name: &'static str,
    iv: String,
}

/// The envelope's settings, bound into the authentication tag.
fn context(iterations: u32, salt: &str) -> Vec<u8> {
    format!("{MARK}|{VERSION}|PBKDF2-SHA-256|{iterations}|{salt}|AES-256-GCM").into_bytes()
}

/// Cheap: an ordinary project, however large, is ruled out by its first characters.
pub(crate) fn is_protected(bytes: &[u8]) -> bool {
    let start = String::from_utf8_lossy(bytes.get(..200).unwrap_or(bytes));
    let mut rest = start.trim_start_matches('\u{feff}');
    for part in ["{", "\"format\"", ":", "\"nexmap-protected\""] {
        let Some(after) = rest.trim_start().strip_prefix(part) else { return false };
        rest = after;
    }
    true
}

/// A protected project file with this app's mark on the outside, for handing to someone
/// else. Versions before the mark wrote none. Only for a project in the library.
pub fn marked(file: Vec<u8>) -> Vec<u8> {
    if !is_protected(&file) {
        return file;
    }
    let mut envelope = match serde_json::from_slice(file.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&file)) {
        Ok(Value::Object(fields)) if !fields.contains_key("madeWith") => fields,
        _ => return file,
    };
    envelope.insert("madeWith".into(), nexmap_model::MADE_WITH.into());
    serde_json::to_vec_pretty(&envelope).unwrap_or(file)
}

/// A protected file whose settings have been checked, waiting for its password.
pub(crate) struct Envelope {
    pub salt: Vec<u8>,
    iterations: u32,
    iv: [u8; 12],
    data: Vec<u8>,
    bound: Vec<u8>,
    copy: Vec<u8>,
}

impl Envelope {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        let e: Value = serde_json::from_slice(bytes).map_err(|_| Error::DamagedEnvelope)?;
        if e["format"] == MARK && e["version"].as_f64().is_some_and(|v| v > f64::from(VERSION)) {
            return Err(Error::NewerEnvelope);
        }
        Self::check(&e).ok_or(Error::DamagedEnvelope)
    }

    fn check(e: &Value) -> Option<Self> {
        let known = e["format"] == MARK
            && e["version"].as_f64() == Some(f64::from(VERSION))
            && e["kdf"]["name"] == "PBKDF2-SHA-256"
            && e["cipher"]["name"] == "AES-256-GCM";
        let bytes = |v: &Value| BASE64.decode(v.as_str()?).ok();
        let salt = bytes(&e["kdf"]["salt"]).filter(|s| (16..=64).contains(&s.len()))?;
        let iv = <[u8; 12]>::try_from(bytes(&e["cipher"]["iv"])?).ok()?;
        let data = bytes(&e["data"]).filter(|d| d.len() >= 16)?;
        let iterations = e["kdf"]["iterations"].as_f64().filter(|n| {
            n.fract() == 0. && (f64::from(MIN_ITERATIONS)..=f64::from(MAX_ITERATIONS)).contains(n)
        })? as u32;
        let bound = context(iterations, e["kdf"]["salt"].as_str()?);
        // Older versions and the web app do not write it, and pass over it.
        let copy = bytes(&e["copy"]).filter(|c| c.len() == 16).unwrap_or_default();
        known.then_some(Self { salt, iterations, iv, data, bound, copy })
    }

    /// The same as [`Lock::mark`].
    pub fn mark(&self) -> Vec<u8> {
        [&*self.salt, &self.copy].concat()
    }

    /// Slow on purpose. A wrong password and an altered file cannot be told apart.
    pub fn unlock(&self, password: &str) -> Result<(Zeroizing<String>, Lock)> {
        let lock =
            Lock { copy: self.copy.clone(), ..Lock::derive(password, self.salt.clone(), self.iterations) };
        Ok((self.unlock_with(&lock)?, lock))
    }

    pub fn unlock_with(&self, lock: &Lock) -> Result<Zeroizing<String>> {
        let mut plain = decrypt(&lock.key, self.iv, &self.data, &self.bound).ok_or(Error::WrongPassword)?;
        let text = String::from_utf8(std::mem::take(&mut *plain)).map_err(|_| Error::DamagedEnvelope)?;
        Ok(Zeroizing::new(text))
    }
}

/// Marks a sealed value. Neither zstd nor any picture format starts this way.
const SEALED: &[u8; 8] = b"NXSEAL1\0";
const HEADER: usize = 8 + 8 + 12;

pub(crate) fn is_sealed(bytes: &[u8]) -> bool {
    bytes.starts_with(SEALED)
}

/// A random key for one project's rows, stored only wrapped by its password's key.
/// Changing the password replaces it, so an old password opens nothing new.
#[derive(Clone)]
struct RowKey {
    id: [u8; 8],
    key: Key,
}

/// How a row key is stored: once per password that can open it.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct StoredKey {
    id: String,
    wraps: Vec<Wrap>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Wrap {
    salt: String,
    iterations: u32,
    iv: String,
    data: String,
}

impl StoredKey {
    fn aad(&self) -> Vec<u8> {
        format!("nexmap-catalogue-key|1|{}", self.id).into_bytes()
    }

    pub fn is(&self, other: &Self) -> bool {
        self.id == other.id
    }

    fn unwrap(&self, lock: &Lock) -> Option<RowKey> {
        let salt = BASE64.encode(&lock.salt);
        let id = BASE64.decode(&self.id).ok()?.try_into().ok()?;
        self.wraps.iter().filter(|w| w.salt == salt).find_map(|w| {
            let iv = BASE64.decode(&w.iv).ok()?.try_into().ok()?;
            let plain = decrypt(&lock.key, iv, &BASE64.decode(&w.data).ok()?, &self.aad())?;
            let mut key = Key::default();
            if plain.len() != key.len() {
                return None;
            }
            key.copy_from_slice(&plain);
            Some(RowKey { id, key })
        })
    }

    /// Lets a second password open this key too, while a password change is under way.
    fn add_wrap(&mut self, row: &RowKey, lock: &Lock) -> Result<()> {
        let (iv, data) = encrypt(&lock.key, &*row.key, &self.aad())?;
        self.wraps.push(Wrap {
            salt: BASE64.encode(&lock.salt),
            iterations: lock.iterations,
            iv: BASE64.encode(iv),
            data: BASE64.encode(data),
        });
        Ok(())
    }

    /// Tries a password against every wrap. Slow on purpose.
    fn unwrap_with_password(&self, password: &str) -> Option<RowKey> {
        self.wraps.iter().find_map(|w| {
            if !(MIN_ITERATIONS..=MAX_ITERATIONS).contains(&w.iterations) {
                return None;
            }
            self.unwrap(&Lock::derive(password, BASE64.decode(&w.salt).ok()?, w.iterations))
        })
    }
}

/// Everything held in memory for one unlocked project. Wiped when the project closes.
#[derive(Clone, Default)]
pub(crate) struct Keyring {
    /// Protects the file. `None` when the file itself is not protected.
    pub file: Option<Lock>,
    current: Option<RowKey>,
    older: Vec<RowKey>,
}

impl Keyring {
    /// The ring for a freshly unlocked file. The flag says whether a new row key had to be made.
    pub fn open(lock: Lock, stored: &mut Vec<StoredKey>) -> Result<(Self, bool)> {
        let mut found: Vec<RowKey> = stored.iter().filter_map(|s| s.unwrap(&lock)).collect();
        // The newest key is last, and is the one to go on using.
        if let Some(current) = found.pop() {
            return Ok((Self { file: Some(lock), current: Some(current), older: found }, false));
        }
        Ok((Self { file: None, current: None, older: found }.rekeyed(Some(lock), stored)?, true))
    }

    /// A ring that seals under a new key for `lock`, or not at all, and still opens the old rows.
    pub fn rekeyed(&self, lock: Option<Lock>, stored: &mut Vec<StoredKey>) -> Result<Self> {
        let mut older = self.older.clone();
        older.extend(self.current.clone());
        let mut current = None;
        if let Some(lock) = &lock {
            let row = RowKey { id: random()?, key: Zeroizing::new(random()?) };
            let mut entry = StoredKey { id: BASE64.encode(row.id), wraps: Vec::new() };
            entry.add_wrap(&row, lock)?;
            stored.push(entry);
            current = Some(row);
        }
        Ok(Self { file: lock, current, older })
    }

    /// Adds a wrap for `next` to the key in use, before the file changes over to it.
    pub fn share_with(&self, next: &Lock, stored: &mut [StoredKey]) -> Result<()> {
        let Some(row) = &self.current else { return Ok(()) };
        let id = BASE64.encode(row.id);
        match stored.iter_mut().find(|s| s.id == id) {
            Some(entry) => entry.add_wrap(row, next),
            None => Ok(()),
        }
    }

    /// Unlocks rows kept under an earlier password. Returns whether it opened any.
    pub fn add_older(&mut self, password: &str, stored: &[StoredKey]) -> bool {
        let locked = stored.iter().filter(|s| !self.holds(s));
        let opened: Vec<_> = locked.filter_map(|s| s.unwrap_with_password(password)).collect();
        let any = !opened.is_empty();
        self.older.extend(opened);
        any
    }

    pub fn holds(&self, stored: &StoredKey) -> bool {
        self.current.iter().chain(&self.older).any(|k| BASE64.encode(k.id) == stored.id)
    }

    pub fn is_current(&self, stored: &StoredKey) -> bool {
        self.current.as_ref().is_some_and(|k| BASE64.encode(k.id) == stored.id)
    }

    /// Whether `bytes` are already as this ring would store them.
    pub fn is_settled(&self, bytes: &[u8]) -> bool {
        match &self.current {
            Some(key) => is_sealed(bytes) && bytes.get(8..16) == Some(&key.id[..]),
            None => !is_sealed(bytes),
        }
    }

    /// Encrypts one value. `place` names the row, so sealed values cannot be swapped about.
    pub fn seal(&self, place: &str, plain: &[u8]) -> Result<Vec<u8>> {
        let key = self.current.as_ref().ok_or(Error::Locked)?;
        let (iv, data) = encrypt(&key.key, plain, place.as_bytes())?;
        Ok([SEALED.as_slice(), &key.id, &iv, &data].concat())
    }

    /// `None` when this ring has no key for the value, or it was altered.
    pub fn unseal(&self, place: &str, sealed: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
        let id = sealed.get(8..16)?;
        let iv = sealed.get(16..HEADER)?.try_into().ok()?;
        let key = self.current.iter().chain(&self.older).find(|k| k.id == id)?;
        decrypt(&key.key, iv, sealed.get(HEADER..)?, place.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = r#"{"schemaVersion":8,"project":{"name":"Head office — čšž 東京"},"ip":"10.1.2.3"}"#;

    fn altered(file: &str, change: impl FnOnce(&mut Value)) -> String {
        let mut v: Value = serde_json::from_str(file).unwrap();
        change(&mut v);
        v.to_string()
    }

    #[test]
    fn opens_with_the_password_and_nothing_else() {
        let file = Lock::new("correct horse").unwrap().protect(SECRET).unwrap();
        assert!(is_protected(file.as_bytes()));
        for word in ["office", "10.1.2.3", "schemaVersion", "correct"] {
            assert!(!file.contains(word));
        }
        let envelope = Envelope::read(file.as_bytes()).unwrap();
        assert_eq!(*envelope.unlock("correct horse").unwrap().0, SECRET);
        assert!(matches!(envelope.unlock("correct horsf"), Err(Error::WrongPassword)));
        assert!(matches!(envelope.unlock(""), Err(Error::WrongPassword)));
    }

    #[test]
    fn opens_a_file_the_web_app_protected() {
        // Typed with a combining mark there and a composed letter here.
        let file = include_str!("../tests/data/web-protected.nexmap");
        let (text, _) = Envelope::read(file.as_bytes()).unwrap().unlock("Zo\u{eb} password").unwrap();
        assert!(text.contains("Café lab"));
    }

    #[test]
    fn writes_the_envelope_at_full_strength() {
        let file = Lock::new("correct horse").unwrap().protect(SECRET).unwrap();
        let v: Value = serde_json::from_str(&file).unwrap();
        assert_eq!(v["kdf"]["iterations"], 600_000);
        assert_eq!(v.as_object().unwrap().keys().next().unwrap(), "format");
        // For checking by hand that the web app opens our files.
        if let Ok(path) = std::env::var("NEXMAP_WRITE_ENVELOPE") {
            std::fs::write(path, file).unwrap();
        }
    }

    /// Files and catalogues of every released version hold these. To change them, read
    /// docs/FORMAT.md: it takes a new `VERSION`, and going on reading the old one.
    #[test]
    fn what_protects_a_file_keeps_its_shape() {
        fn names(value: &Value) -> String {
            let Value::Object(fields) = value else { return String::new() };
            let inside = fields.iter().map(|(name, value)| format!("{name}{}", names(value)));
            format!("({})", inside.collect::<Vec<_>>().join(" "))
        }
        let mut stored = Vec::new();
        let lock = Lock::new("correct horse").unwrap().for_copy().unwrap();
        let file: Value = serde_json::from_str(&lock.protect(SECRET).unwrap()).unwrap();
        assert_eq!(
            names(&file),
            "(format version madeWith kdf(name iterations salt) cipher(name iv) copy data)"
        );
        Keyring::open(lock, &mut stored).unwrap();
        let key = serde_json::to_value(&stored).unwrap();
        assert_eq!(
            (names(&key[0]), names(&key[0]["wraps"][0])),
            ("(id wraps)".into(), "(salt iterations iv data)".into())
        );
    }

    #[test]
    fn two_saves_with_one_key_share_no_nonce() {
        let lock = Lock::new("correct horse").unwrap();
        let read = |_| serde_json::from_str::<Value>(&lock.protect(SECRET).unwrap()).unwrap();
        let [a, b] = [0, 1].map(read);
        assert_ne!(a["cipher"]["iv"], b["cipher"]["iv"]);
        assert_ne!(a["data"], b["data"]);
    }

    #[test]
    fn refuses_a_file_altered_in_any_part() {
        let file = Lock::new("correct horse").unwrap().protect(SECRET).unwrap();
        let flip = |v: &mut Value| {
            let mut s: Vec<char> = v.as_str().unwrap().chars().collect();
            s[5] = if s[5] == 'A' { 'B' } else { 'A' };
            *v = s.into_iter().collect::<String>().into();
        };
        for file in [
            altered(&file, |v| flip(&mut v["data"])),
            altered(&file, |v| flip(&mut v["cipher"]["iv"])),
            altered(&file, |v| flip(&mut v["kdf"]["salt"])),
            altered(&file, |v| v["kdf"]["iterations"] = 100_000.into()),
        ] {
            assert!(matches!(
                Envelope::read(file.as_bytes()).unwrap().unlock("correct horse"),
                Err(Error::WrongPassword)
            ));
        }
    }

    #[test]
    fn explains_damage_and_a_newer_format() {
        let file = include_str!("../tests/data/web-protected.nexmap");
        for bad in [
            r#"{"format":"nexmap-protected","#.to_owned(),
            altered(file, |v| v["data"] = 7.into()),
            altered(file, |v| v["cipher"]["iv"] = "AAAA".into()),
            altered(file, |v| v["kdf"]["iterations"] = 1e12.into()),
            altered(file, |v| v["kdf"]["iterations"] = 1.into()),
            altered(file, |v| v["kdf"] = Value::Null),
        ] {
            assert!(matches!(Envelope::read(bad.as_bytes()), Err(Error::DamagedEnvelope)));
        }
        let newer = altered(file, |v| v["version"] = 2.into());
        assert!(matches!(Envelope::read(newer.as_bytes()), Err(Error::NewerEnvelope)));
        assert!(!is_protected(br#"{"project":{"name":"\"format\":\"nexmap-protected\""}}"#));
        assert!(!is_protected(b""));
    }

    #[test]
    fn a_sealed_value_opens_only_in_its_own_place() {
        let mut stored = Vec::new();
        let (ring, made) = Keyring::open(Lock::new("correct horse").unwrap(), &mut stored).unwrap();
        assert!(made);
        let sealed = ring.seal("tasks|1", b"swap the core").unwrap();
        assert_eq!(&**ring.unseal("tasks|1", &sealed).unwrap(), b"swap the core");
        assert!(ring.unseal("tasks|2", &sealed).is_none());
        assert!(ring.unseal("tasks|1", &sealed[..20]).is_none());
        assert!(ring.unseal("tasks|1", b"NXSEAL1\0").is_none());
    }

    #[test]
    fn a_short_password_is_refused() {
        assert!(matches!(Lock::new("seven77"), Err(Error::PasswordTooShort(8))));
    }
}
