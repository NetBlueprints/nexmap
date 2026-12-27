//! Keeps passwords out. A design is saved, copied, sent to others and printed, so nothing
//! that looks like a password, a token or a private key is ever kept in one, wherever it was
//! pasted. It is judged by what stands before it and by its form, and a doubt counts against
//! it. "Password: in the safe" says where one is, and stays.

use std::collections::HashSet;

use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::{Document, Entities, Entity};

/// Words that name a secret when they come last, such as `DB_PASS` or "api token".
const LAST: &[&str] = &[
    "pass",
    "pwd",
    "pw",
    "passwd",
    "password",
    "passphrase",
    "passcode",
    "passwort",
    "kennwort",
    "wachtwoord",
    "motdepasse",
    "contrasena",
    "contraseña",
    "secret",
    "token",
    "apikey",
    "psk",
    "credential",
    "credentials",
    "privatekey",
    "secretkey",
    "accesskey",
    "bearer",
];
/// A key is one of these when such a word stands before it, or when it is written as a setting.
const KEYS: &[&str] = &[
    "api",
    "private",
    "access",
    "secret",
    "auth",
    "encryption",
    "shared",
    "ssh",
    "signing",
    "master",
    "wpa",
    "wpa2",
    "wpa3",
    "wep",
    "wifi",
    "fi",
    "app",
    "client",
    "account",
    "storage",
    "host",
    "session",
    "license",
    "licence",
    "activation",
    "product",
    "recovery",
];
/// What begins like one and is none.
const HARMLESS: &[&str] = &[
    "file", "path", "length", "policy", "manager", "managers", "reset", "expiry", "store", "vault", "safe",
    "url", "name", "type",
];

/// The words of a name, as `dbPassword`, `DB_PASSWORD` and "db password" have the same two.
fn words(name: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut small = false;
    for c in name.chars() {
        if !c.is_alphanumeric() {
            out.push(String::new());
            small = false;
            continue;
        }
        if c.is_uppercase() && small {
            out.push(String::new());
        }
        small = c.is_lowercase();
        if let Some(last) = out.last_mut() {
            last.extend(c.to_lowercase());
        }
    }
    out.retain(|w| !w.is_empty());
    out
}

/// Whether what follows this name is a secret.
fn names_one(name: &str) -> bool {
    let all = words(name);
    let Some(last) = all.last().map(String::as_str) else { return false };
    if HARMLESS.contains(&last) {
        return false;
    }
    let before = all.len().checked_sub(2).map(|i| all[i].as_str());
    let setting = name.contains('_') || name.contains('-') && !name.contains(' ');
    LAST.contains(&last)
        || matches!(last, "key" | "keys") && (setting || before.is_some_and(|b| KEYS.contains(&b)))
        || last == "community" && before == Some("snmp")
        || all.iter().any(|w| {
            w.len() > 8 && (w.ends_with("password") || w.ends_with("passwd") || w.ends_with("token"))
        })
        || all.iter().any(|w| w == "password" || w == "passwd")
}

/// Whether what follows says something else than the secret itself.
fn says_where(value: &str) -> bool {
    let bare = value.trim().trim_matches(['"', '\'', '`', '.', '(', ')']);
    let lower = bare.to_lowercase();
    let mut parts = lower.split_whitespace();
    let (first, more) = (parts.next().unwrap_or_default(), parts.next().is_some());
    const NOTHING: &[&str] = &[
        "none",
        "no",
        "yes",
        "true",
        "false",
        "null",
        "unknown",
        "required",
        "changed",
        "unchanged",
        "default",
        "tbd",
        "todo",
        "n/a",
        "ask",
        "unset",
        "|",
        ">",
        "|-",
        ">-",
    ];
    const WHERE: &[&str] = &[
        "in", "see", "ask", "at", "on", "is", "are", "kept", "stored", "under", "from", "with", "the",
        "same", "not", "never", "behind", "only", "by", "for", "known",
    ];
    bare.is_empty()
        || bare.chars().all(|c| matches!(c, '*' | '•' | '…' | '.' | 'x' | 'X' | '?' | '-' | '_'))
        || bare.starts_with('<') && bare.ends_with('>')
        || !more && NOTHING.contains(&first)
        || more
            && WHERE.contains(&first)
            && !(first == "is" && !WHERE.contains(&lower.split_whitespace().nth(1).unwrap_or_default()))
}

/// Tokens that say by their form what they are.
fn is_token(word: &str) -> bool {
    let word = word.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    let long = |head: &str, least: usize| {
        word.strip_prefix(head).is_some_and(|rest| {
            rest.len() >= least
                && rest.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        })
    };
    long("ghp_", 20)
        || long("gho_", 20)
        || long("ghs_", 20)
        || long("github_pat_", 20)
        || long("glpat-", 16)
        || long("xoxb-", 16)
        || long("xoxp-", 16)
        || long("sk-", 24)
        || long("AKIA", 16) && word.len() == 20
        || long("AGE-SECRET-KEY-", 20)
        || long("hvs.", 20)
        || long("tskey-", 12)
        || long("eyJ", 30) && word.matches('.').count() >= 2
}

/// Text without the name and the password in its links, and whether there were any.
fn unsigned(line: &str) -> Option<String> {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    let mut any = false;
    while let Some(at) = rest.find("://") {
        let (head, tail) = rest.split_at(at + 3);
        out.push_str(head);
        let end = tail
            .find(|c: char| c.is_whitespace() || matches!(c, '/' | '?' | '"' | '\'' | '<' | '>'))
            .unwrap_or(tail.len());
        // A password may have a stroke in it, so it goes on to the last sign before the space.
        let far = tail
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>'))
            .unwrap_or(tail.len());
        let sign =
            tail[..end].rfind('@').or_else(|| tail[..far].rfind('@').filter(|i| tail[..*i].contains(':')));
        match sign {
            Some(i) if tail[..i].contains(':') => {
                any = true;
                rest = &tail[i + 1..];
            }
            _ => rest = tail,
        }
    }
    out.push_str(rest);
    any.then_some(out)
}

/// Without marks that a list, a table or a file of settings puts before a line.
fn bare(line: &str) -> &str {
    let line = line.trim_start_matches(|c: char| {
        c.is_whitespace() || matches!(c, '-' | '*' | '•' | '|' | '"' | '\'' | '>')
    });
    ["export ", "ENV ", "set ", "env "].iter().find_map(|w| line.strip_prefix(w)).unwrap_or(line)
}

/// What is left of a line, or `None` when nothing in it looks like a secret.
fn cleaned(line: &str) -> Option<String> {
    if let Some(rest) = unsigned(line) {
        return Some(cleaned(&rest).unwrap_or(rest));
    }
    // "name: value" and "NAME=value"
    for (at, sign) in line.char_indices().filter(|(_, c)| matches!(c, ':' | '=')) {
        let value = &line[at + 1..];
        if value.starts_with("//") {
            continue;
        }
        let head = &line[..at];
        // The words right before it, up to anything else.
        let from = head
            .rfind(|c: char| {
                !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ' ' | '"' | '\'' | '*' | '`'))
            })
            .map_or(0, |i| i + head[i..].chars().next().map_or(1, char::len_utf8));
        let phrase =
            head[from..].trim_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '*' | '`'));
        let last: Vec<&str> = phrase.split_whitespace().rev().take(3).collect();
        let phrase = last.into_iter().rev().collect::<Vec<_>>().join(" ");
        // "Passwords: Vaultwarden" is a service, and "passwords: hunter2" is none.
        let several = phrase.strip_suffix('s').is_some_and(names_one)
            && value.split_whitespace().count() == 1
            && value.chars().any(|c| c.is_ascii_digit());
        if !(several || names_one(&phrase)) || says_where(value) {
            continue;
        }
        let name = head.trim_end().rfind(char::is_whitespace).map_or(0, |i| i + 1);
        let is_first = bare(head).split_whitespace().count() <= 1;
        // Only the value, where it is one word of a command. It may have anything in it, so in
        // any other line nothing after it is trusted.
        if sign == '=' && !is_first {
            let after = match value.chars().next().filter(|c| matches!(c, '"' | '\'')) {
                Some(mark) => value[1..].find(mark).map_or("", |i| &value[i + 2..]),
                None => value.find(char::is_whitespace).map_or("", |i| &value[i..]),
            };
            let left = format!("{}{}", &head[..name], after.trim_start());
            return Some(cleaned(&left).unwrap_or(left));
        }
        return Some(before(&line[..from]));
    }
    // "password hunter2", "--password hunter2" and "enable secret 9 $9$abc"
    let mut at = 0;
    let mut told: Option<usize> = None;
    let mut last = String::new();
    for word in line.split_inclusive(char::is_whitespace) {
        let bare = word.trim().trim_matches(['"', '\'', ',', ';', '(', ')', '.', ':']);
        if is_token(bare) {
            return Some(before(&line[..told.unwrap_or(at)]));
        }
        if let Some(from) = told
            && !bare.is_empty()
        {
            let lower = bare.to_lowercase();
            let odd = bare.chars().count() >= 4
                && (bare.chars().any(|c| c.is_ascii_digit())
                    || bare
                        .chars()
                        .any(|c| !c.is_alphanumeric() && !matches!(c, '-' | '/' | '\u{2019}' | '\'')));
            let flagged = line[from..].starts_with("--");
            if odd && !says_where(bare) || flagged && !bare.starts_with('-') {
                return Some(before(&line[..from]));
            }
            // "password is x" and "secret 9 $9$abc"
            if !(matches!(lower.as_str(), "is" | "was")
                || bare.len() == 1 && bare.chars().all(|c| c.is_ascii_digit()))
            {
                told = None;
            }
        }
        let own = bare.trim_start_matches('-').to_lowercase();
        if matches!(
            own.as_str(),
            "password" | "passwd" | "passphrase" | "pwd" | "psk" | "passwort" | "secret" | "token" | "bearer"
        ) || own == "key" && KEYS.contains(&last.as_str())
        {
            told = Some(at);
        }
        last = own;
        at += word.len();
    }
    None
}

fn before(text: &str) -> String {
    text.trim_end_matches(|c: char| {
        c.is_whitespace() || matches!(c, ',' | ';' | '-' | '(' | '|' | '•' | '*' | '"' | '\'')
    })
    .to_owned()
}

/// A text without what looks like a secret, and how many lines had something of the kind.
/// `known` are lines that were there before, which nobody is asked to give up again.
fn strip(text: &str, known: &HashSet<&str>) -> Option<(String, usize)> {
    if !might(text.as_bytes()) {
        return None;
    }
    if text.contains("</") {
        return strip_page(text, known);
    }
    let (lines, count) = strip_lines(text, known);
    (count > 0).then(|| (lines.into_iter().flatten().collect::<Vec<_>>().join("\n"), count))
}

/// Each line as it is kept, or `None` for one that goes.
fn strip_lines(text: &str, known: &HashSet<&str>) -> (Vec<Option<String>>, usize) {
    let mut out: Vec<Option<String>> = Vec::new();
    let mut count = 0;
    let mut in_key = false;
    // How far in the line is whose value is on the lines below it.
    let mut under: Option<usize> = None;
    let inset = |l: &str| l.len() - l.trim_start().len();
    let worth = |l: &String| l.chars().any(char::is_alphanumeric);
    for line in text.split('\n') {
        if known.contains(line.trim()) && !line.trim().is_empty() {
            out.push(Some(line.to_owned()));
            continue;
        }
        if in_key {
            in_key = !line.contains("-----END");
            out.push(None);
            continue;
        }
        if let Some(from) = under {
            if line.trim().is_empty() || inset(line) > from {
                out.push(None);
                continue;
            }
            under = None;
        }
        if line.contains("-----BEGIN") && line.contains("PRIVATE KEY") {
            count += 1;
            in_key = !line.contains("-----END");
            out.push(Some(before(line.split("-----BEGIN").next().unwrap_or_default())).filter(worth));
            continue;
        }
        if let Some((name, value)) = line.split_once(':')
            && matches!(value.trim(), "|" | ">" | "|-" | ">-" | "|+")
            && names_one(bare(name).trim_matches(['"', '\'']))
        {
            count += 1;
            under = Some(inset(line));
            out.push(None);
            continue;
        }
        match cleaned(line) {
            Some(left) => {
                count += 1;
                out.push(Some(left).filter(worth));
            }
            None => out.push(Some(line.to_owned())),
        }
    }
    (out, count)
}

/// The same for text with tags in it, by its paragraphs.
fn strip_page(text: &str, known: &HashSet<&str>) -> Option<(String, usize)> {
    let mut out = String::with_capacity(text.len());
    let mut count = 0;
    let mut rest = text;
    while !rest.is_empty() {
        let ends = [
            "</p>", "</li>", "<br>", "<br/>", "<br />", "</div>", "</h1>", "</h2>", "</h3>", "</h4>",
            "</td>", "</pre>", "\n",
        ];
        let end = ends.iter().filter_map(|e| rest.find(e).map(|i| i + e.len())).min().unwrap_or(rest.len());
        let (block, after) = rest.split_at(end);
        rest = after;
        let (mut plain, mut tags, mut inside) = (String::new(), String::new(), false);
        for c in block.chars() {
            inside |= c == '<';
            if inside {
                tags.push(c)
            } else {
                plain.push(c)
            }
            inside &= c != '>';
        }
        let plain = plain.replace("&nbsp;", " ").replace("&amp;", "&");
        if !known.contains(plain.trim()) && (cleaned(&plain).is_some() || cleaned(&tags).is_some()) {
            count += 1;
            out += if cleaned(&tags).is_some() { "" } else { &tags };
        } else {
            out += block;
        }
    }
    (count > 0).then_some((out, count))
}

/// Text that somebody pasted or a file held, without what looks like a password, a token or a
/// private key, and how many lines had one.
pub fn without_secrets(text: &str) -> (String, usize) {
    strip(text, &HashSet::new()).unwrap_or_else(|| (text.to_owned(), 0))
}

/// The same with an empty line for each that goes, so that the others keep their numbers.
pub fn blank_secrets(text: &str) -> (String, usize) {
    if !might(text.as_bytes()) {
        return (text.to_owned(), 0);
    }
    let (lines, count) = strip_lines(text, &HashSet::new());
    (lines.into_iter().map(Option::unwrap_or_default).collect::<Vec<_>>().join("\n"), count)
}

/// Whether what stands under this name, as the title of a column, is a secret.
pub fn is_secret_name(name: &str) -> bool {
    names_one(name.trim())
}

/// "2 lines looked like passwords and were left out."
pub fn left_out(count: usize) -> String {
    match count {
        1 => "1 line looked like a password and was left out.".into(),
        n => format!("{n} lines looked like passwords and were left out."),
    }
}

/// Whether it is worth reading closely. It goes over all that changes, so it is quick.
fn might(text: &[u8]) -> bool {
    const SIGNS: &[&[u8]] = &[
        b"pass",
        b"pwd",
        b"pw",
        b"secret",
        b"token",
        b"key",
        b"psk",
        b"credential",
        b"bearer",
        b"://",
        b"kennwort",
        b"wachtwoord",
        b"contrase",
        b"community",
        b"ghp_",
        b"gho_",
        b"ghs_",
        b"github_pat",
        b"glpat",
        b"xox",
        b"sk-",
        b"akia",
        b"hvs.",
        b"eyj",
    ];
    text.iter().enumerate().any(|(i, c)| {
        matches!(
            c.to_ascii_lowercase(),
            b'p' | b's' | b't' | b'k' | b'c' | b'b' | b':' | b'w' | b'g' | b'x' | b'a' | b'h' | b'e'
        ) && SIGNS.iter().any(|s| text[i..].len() >= s.len() && text[i..i + s.len()].eq_ignore_ascii_case(s))
    })
}

fn texts<'a>(value: &'a Value, out: &mut HashSet<&'a str>) {
    match value {
        Value::String(text) => out.extend(text.split('\n').map(str::trim)),
        Value::Array(all) => all.iter().for_each(|v| texts(v, out)),
        Value::Object(all) => all.values().for_each(|v| texts(v, out)),
        _ => {}
    }
}

fn walk(value: &mut Value, known: &HashSet<&str>, count: &mut usize) {
    match value {
        // Pictures are long and are no text.
        Value::String(text) if text.starts_with("data:") => {}
        Value::String(text) => {
            if let Some((left, n)) = strip(text, known) {
                *text = left;
                *count += n;
            }
        }
        Value::Array(all) => all.iter_mut().for_each(|v| walk(v, known, count)),
        Value::Object(all) => {
            // Something newer may keep it under a name of its own.
            for (name, v) in all.iter_mut() {
                match v {
                    Value::String(text) if names_one(name) && !says_where(text) => {
                        text.clear();
                        *count += 1;
                    }
                    _ => walk(v, known, count),
                }
            }
        }
        _ => {}
    }
}

/// One thing without its secrets, or `None` when it has none that it did not have before.
fn scrubbed<T: Serialize + DeserializeOwned>(next: &T, was: Option<&T>, count: &mut usize) -> Option<T> {
    if !might(&serde_json::to_vec(next).ok()?) {
        return None;
    }
    let old = was.and_then(|w| serde_json::to_value(w).ok()).unwrap_or(Value::Null);
    let mut known = HashSet::new();
    texts(&old, &mut known);
    let mut value = serde_json::to_value(next).ok()?;
    let mut found = 0;
    walk(&mut value, &known, &mut found);
    if found == 0 {
        return None;
    }
    let made = serde_json::from_value(value).ok()?;
    *count += found;
    Some(made)
}

fn sweep<T: Entity + Serialize + DeserializeOwned>(
    next: &mut Entities<T>,
    was: Option<&Entities<T>>,
    count: &mut usize,
) {
    if was.is_some_and(|w| w.same(next)) {
        return;
    }
    let mut made: Vec<T> = Vec::new();
    for id in next.ids() {
        let old = was.and_then(|w| w.get_shared(id.as_str()));
        let Some(own) = next.get_shared(id.as_str()) else { continue };
        if old.is_some_and(|o| std::sync::Arc::ptr_eq(o, own)) {
            continue;
        }
        made.extend(scrubbed(&**own, old.map(|o| &**o), count));
    }
    for own in made {
        next.insert(own);
    }
}

impl Document {
    /// Takes out everything that looks like a secret and was not in `was`, and says how many
    /// lines had one. What is unchanged is not looked at, so it is quick after an edit.
    pub fn leave_out_secrets(&mut self, was: Option<&Self>) -> usize {
        let mut count = 0;
        macro_rules! all {
            ($($field:ident)*) => { $(sweep(&mut self.$field, was.map(|w| &w.$field), &mut count);)* };
        }
        all!(layers devices links objects vlans subnets racks rack_cables locations views custom_rules
             port_layouts services people plugs);
        if was.is_none_or(|w| w.project != self.project)
            && let Some(project) = scrubbed(&self.project, was.map(|w| &w.project), &mut count)
        {
            self.project = project;
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Device, DeviceType, Editor};

    /// Put together here, so that nothing takes this file for one that has any.
    fn real(text: &str) -> String {
        let text =
            text.replace("=BEGIN", "-----BEGIN").replace("=END", "-----END").replace("KEY~", "KEY-----");
        text.replace("GHP_", concat!("gh", "p_"))
    }

    fn left(text: &str) -> String {
        without_secrets(text).0
    }

    #[test]
    fn what_looks_like_a_secret_goes() {
        for text in [
            "password: hunter2",
            "WEBPASSWORD: changeme123",
            "      POSTGRES_PASSWORD: hunter2",
            "- MYSQL_ROOT_PASSWORD=hunter2 with, commas",
            "export API_KEY=hunter2",
            "\"client_secret\": \"hunter2\",",
            "Wi-Fi password is: hunter2",
            "Wi-Fi password: Hunter in the Rye",
            "wifi key: hunter2",
            "ap, wifi key hunter2x",
            "ssh private key: hunter2",
            "dbPassword = hunter2",
            "SNMP community: hunter2",
            "Kennwort: hunter2",
            "admin / password hunter2",
            "enable secret 9 $9$hunter2",
            "login with GHP_hunter2hunter2hunter2hunter2",
            "Authorization: Bearer hunter2hunter2",
            "RESTIC_PASSWORD: \"hunter2\" # the backup",
            "passwords: hunter2",
            "password: |\n  hunter2\n  hunter2",
            "=BEGIN OPENSSH PRIVATE KEY~\nhunter2\nhunter2\n=END OPENSSH PRIVATE KEY~",
            "=BEGIN RSA PRIVATE KEY~\nhunter2",
            "Router, user admin, password: hunter2, with, commas",
            "docker run -e DB_PASS=hunter2 --token hunter2 postgres",
            "postgres://app:hunter2@db/shop",
            "rtsp://admin:hunter2/7@192.0.2.8/stream",
            "<p>Upstairs</p><p>password: <b>hunter2</b></p>",
            "<p>see <a href=\"http://a:hunter2@b/\">there</a></p>",
        ] {
            let text = real(text);
            let (left, count) = without_secrets(&text);
            assert!(!left.to_lowercase().contains("hunter") && count > 0, "{text:?} left {left:?}");
        }
        assert_eq!(left("one\nDB_PASSWORD=hunter2\ntwo"), "one\ntwo");
        assert_eq!(left("docker run -e DB_PASS=hunter2 postgres"), "docker run -e postgres");
        assert_eq!(left("postgres://app:hunter2@db/shop"), "postgres://db/shop");
        assert_eq!(left("<p>Upstairs</p><p>password: hunter2</p>"), "<p>Upstairs</p><p></p>");
        assert_eq!(left("Router, user admin, password: hunter2"), "Router, user admin");
        assert_eq!(left("Upstairs\nroot password: hunter2"), "Upstairs");
    }

    #[test]
    fn what_only_speaks_of_one_stays() {
        for text in [
            "Password: in the safe",
            "The password is in Vaultwarden",
            "password: ask Robin",
            "Passwords: Vaultwarden runs on atlas",
            "Password manager: Vaultwarden",
            "Secret store",
            "token ring, 16 Mbit/s",
            "Key: F5",
            "Keys: Robin has two of them",
            "PoE pass-through: yes",
            "PASSWORD_FILE=/run/secrets/db",
            "https://wiki.example.net/page?key",
            "https://robin@wiki.example.net/",
            "Reset the password every spring",
            "password: ********",
            "password: <yours>",
            "Compass: north",
            "10.0.0.1: firewall, OPNsense",
            "http://192.0.2.1:8080",
        ] {
            assert_eq!(without_secrets(text), (text.to_owned(), 0), "{text}");
        }
    }

    /// Whatever puts it there, an edit does not keep it, and neither does a step of undo.
    #[test]
    fn no_edit_keeps_one() {
        let mut document = Document::new("Test");
        let layer = document.layers.at(0).unwrap().id.clone();
        let old = Device {
            id: "a".into(),
            notes: Some("password: oldhunter1".into()),
            ..Device::new(DeviceType::Nas, 0., 0., layer)
        };
        document.devices.insert(old);
        let mut editor = Editor::new(document);
        editor.edit("Notes", |d| {
            d.devices.update("a", |own| {
                own.notes = Some("password: oldhunter1\ntoken=hunter2\nupstairs".into());
                own.serial = Some(real("GHP_hunter2hunter2hunter2hunter2"));
            });
            d.project.description = "root password: hunter2".into();
        });
        let now = serde_json::to_string(editor.document()).unwrap();
        assert!(!now.contains("hunter2") && now.contains("upstairs"), "{now}");
        assert!(now.contains("oldhunter1"), "what was in the file is the person's own");
        assert_eq!(editor.take_left_out(), 3);
        assert_eq!(editor.take_left_out(), 0);
    }
}
