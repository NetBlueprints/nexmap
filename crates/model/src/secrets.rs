//! Finds what looks like a password, a token or a private key in text. Nothing here changes
//! what a person has typed: it says where such things are, and whoever asks decides. It is
//! judged by what stands before a word and by its form, so it can neither find all of them
//! nor be right each time.
//!
//! One pass over the text, line by line, in a time that grows with its length only.

mod design;
mod names;

use std::ops::Range;

pub use design::{Found, Place, clear, secrets_in};
use names::{Name, is_harmless_value, is_odd, is_shape, name_of, says_where};

/// How closely it is looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Care {
    /// For what comes in bulk and is looked over before it is added. A doubt counts against it.
    Strict,
    /// For what somebody typed, and for what leaves the house. Only what plainly is one.
    Plain,
}

/// Something in a text that looks like a password.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Secret {
    /// Its line, from 0.
    pub line: usize,
    /// What goes when it is taken out: the secret, and the words that only announce it.
    pub cuts: Vec<Range<usize>>,
    /// What stands before it, such as "DB_PASSWORD=…". Never any of the secret itself.
    pub begins: String,
}

/// Finds what looks like a secret, in the order of the text.
pub fn secrets(text: &str, care: Care) -> Vec<Secret> {
    if has_tags(text) {
        return in_page(text, care);
    }
    Reader::new(text, care).read()
}

/// Whether a column or a field with this name holds secrets.
pub fn is_secret_name(name: &str) -> bool {
    matches!(name_of(name), Some(Name::Strong | Name::Setting)) || is_sign_in(name)
}

/// The text without these, and without lines that then say nothing.
pub fn without(text: &str, found: &[Secret]) -> String {
    cut(text, found, false)
}

/// The same with an empty line for each that goes, so that the others keep their numbers.
pub fn blanked(text: &str, found: &[Secret]) -> String {
    cut(text, found, true)
}

fn cut(text: &str, found: &[Secret], keep_lines: bool) -> String {
    let mut cuts: Vec<Range<usize>> = found.iter().flat_map(|s| s.cuts.iter().cloned()).collect();
    cuts.sort_by_key(|c| c.start);
    let mut cuts = cuts.into_iter().peekable();
    let mut out: Vec<String> = Vec::new();
    let mut at = 0;
    let mut open: Option<Range<usize>> = None;
    for line in text.split('\n') {
        let end = at + line.len();
        let (mut left, mut from, mut any) = (String::new(), at, false);
        while let Some(next) = open.take().or_else(|| cuts.next_if(|c| c.start <= end)) {
            if next.end <= from && !next.is_empty() {
                continue;
            }
            any = true;
            left.push_str(&text[from..next.start.clamp(from, end)]);
            from = next.end.clamp(from, end);
            // "nas: NAS, , 192.0.2.5" has one comma too many.
            let after = text[from..end].trim_start();
            if left.trim_end().ends_with([',', ';', ':']) && after.starts_with([',', ';']) {
                let left_len = left.trim_end().len();
                left.truncate(left_len);
                left.push(' ');
                from = end - after[1..].trim_start().len();
            }
            if next.end > end {
                open = Some(end + 1..next.end);
                break;
            }
        }
        left.push_str(&text[from..end]);
        at = end + 1;
        if !any {
            out.push(line.to_owned());
            continue;
        }
        let left = left.trim_end_matches(is_loose);
        if names::has_words(left) {
            out.push(left.to_owned());
        } else if keep_lines {
            out.push(String::new());
        }
    }
    out.join("\n")
}

/// What only joined something to the rest.
fn is_loose(c: char) -> bool {
    c.is_whitespace() || matches!(c, ',' | ';' | '-' | '(' | '|' | '•' | '*' | '"' | '\'' | '#' | '/')
}

/// "2 lines look like passwords."
pub fn look_like(count: usize) -> String {
    match count {
        1 => "1 line looks like a password.".into(),
        n => format!("{n} lines look like passwords."),
    }
}

/// "2 lines left out: they look like passwords."
pub fn left_out(count: usize) -> String {
    match count {
        1 => "1 line left out: it looks like a password.".into(),
        n => format!("{n} lines left out: they look like passwords."),
    }
}

/// Columns that hold a name and a password together.
fn is_sign_in(name: &str) -> bool {
    let name = name.trim().to_lowercase();
    matches!(name.as_str(), "login" | "logins" | "sign-in" | "signin" | "anmeldung" | "zugangsdaten")
        || name.split(['/', '+', '&']).any(|p| matches!(name_of(p), Some(Name::Strong | Name::Weak)))
}

/// A word of a line, by its bytes in the text.
#[derive(Clone, Copy)]
struct Word<'a> {
    at: usize,
    text: &'a str,
}

impl<'a> Word<'a> {
    /// Without marks around it.
    fn core(self) -> &'a str {
        self.text.trim_matches(|c: char| {
            matches!(c, '"' | '\'' | '`' | ',' | ';' | '(' | ')' | '[' | ']' | '{' | '}' | '*' | '.')
        })
    }

    fn end(self) -> usize {
        self.at + self.text.len()
    }
}

/// What a line has said that the next one may answer.
enum Pending {
    Nothing,
    /// The lines of a key, and whether there is a line that ends it.
    Key {
        ends: bool,
    },
    /// So many lines of a key.
    Lines(usize),
    /// Lines further in than this belong to the name above.
    Inset(usize),
    /// "Password:" alone. `many` for "Passwords:", whose list goes on to an empty line.
    Value {
        many: bool,
        begins: String,
    },
    /// `key: ADMIN_PASSWORD`, and `value:` is on the next line.
    Pair(String),
    /// The line goes on below, as the sign at its end says.
    Goes,
    /// Rows under headings, of which these hold secrets.
    Table {
        mark: char,
        columns: Vec<(usize, String)>,
        cells: usize,
    },
}

struct Reader<'a> {
    text: &'a str,
    care: Care,
    found: Vec<Secret>,
    pending: Pending,
    /// No key ends below this line.
    no_end: bool,
}

const OPENINGS: [&str; 4] = ["|", ">", "|-", ">-"];

impl<'a> Reader<'a> {
    fn new(text: &'a str, care: Care) -> Self {
        Self { text, care, found: Vec::new(), pending: Pending::Nothing, no_end: false }
    }

    fn is_strict(&self) -> bool {
        self.care == Care::Strict
    }

    fn read(mut self) -> Vec<Secret> {
        let mut at = 0;
        for (n, line) in self.text.split('\n').enumerate() {
            self.line(n, at, line);
            at += line.len() + 1;
        }
        self.found
    }

    fn add(&mut self, line: usize, cut: Range<usize>, begins: impl Into<String>) {
        self.found.push(Secret { line, cuts: vec![cut], begins: begins.into() });
    }

    /// More of what was found last.
    fn go_on(&mut self, cut: Range<usize>) {
        if let Some(last) = self.found.last_mut() {
            last.cuts.push(cut);
        }
    }

    fn line(&mut self, n: usize, at: usize, line: &'a str) {
        let whole = at..at + line.len();
        let plain = line.trim();
        let inset = line.len() - line.trim_start().len();
        match std::mem::replace(&mut self.pending, Pending::Nothing) {
            Pending::Nothing => {}
            Pending::Key { ends } => {
                let last = line.contains("-----END");
                // Without an end it takes what looks like a key, and nothing that people write.
                if ends || last || names::is_key_data(plain) {
                    if !last {
                        self.pending = Pending::Key { ends };
                    }
                    return self.go_on(whole);
                }
            }
            Pending::Lines(left) => {
                if left > 1 {
                    self.pending = Pending::Lines(left - 1);
                }
                return self.go_on(whole);
            }
            Pending::Inset(from) if plain.is_empty() || inset > from => {
                self.pending = Pending::Inset(from);
                if !plain.is_empty() {
                    self.go_on(whole);
                }
                return;
            }
            Pending::Inset(_) => {}
            Pending::Goes => {
                if plain.ends_with('\\') {
                    self.pending = Pending::Goes;
                }
                return self.go_on(whole);
            }
            Pending::Value { many, begins } => {
                if plain.is_empty() {
                    self.pending = if many { Pending::Nothing } else { Pending::Value { many, begins } };
                    return;
                }
                if self.follows(n, at, line, many, &begins) {
                    if many {
                        self.pending = Pending::Value { many, begins };
                    }
                    return;
                }
            }
            Pending::Pair(name) => {
                if let Some(value) =
                    plain.trim_start_matches("- ").trim_start_matches("\"").strip_prefix("value:")
                    && !is_harmless_value(value)
                {
                    return self.add(n, whole, format!("{name}, value: …"));
                }
            }
            Pending::Table { mark, columns, cells } => {
                let row: Vec<&str> = line.split(mark).take(cells + 1).collect();
                if row.len() > 1 && row.len() <= cells {
                    let mut from = at;
                    for (i, cell) in row.iter().enumerate() {
                        let value = cell.trim();
                        if let Some((_, name)) = columns.iter().find(|(c, _)| *c == i)
                            && !is_harmless_value(value)
                            && names::has_words(value)
                        {
                            let begins = format!("{name}{mark} …").replace('\t', ":");
                            self.add(n, from..from + cell.len(), begins);
                        }
                        from += cell.len() + 1;
                    }
                    self.pending = Pending::Table { mark, columns, cells };
                    return;
                }
            }
        }
        if line.contains("-----BEGIN") && line.contains("PRIVATE KEY") {
            let start = at + line.find("-----BEGIN").unwrap_or_default();
            if !line.contains("-----END") {
                // One that has no end is looked for once.
                let rest = &self.text[whole.end..];
                let ends = !self.no_end && rest.contains("-----END");
                self.no_end = !ends;
                self.pending = Pending::Key { ends };
            }
            return self.add(n, start..whole.end, "-----BEGIN PRIVATE KEY …");
        }
        if let Some(count) = plain.strip_prefix("Private-Lines:").and_then(|c| c.trim().parse().ok()) {
            self.pending = if count > 0 { Pending::Lines(count) } else { Pending::Nothing };
            return self.add(n, whole, "Private-Lines: …");
        }
        if plain.starts_with("Private-MAC:") {
            return self.add(n, whole, "Private-MAC: …");
        }
        if self.is_strict()
            && let Some(name) = keeps(line)
        {
            return self.add(n, whole, format!("{name}: …"));
        }
        if self.is_strict() && self.heads(line) {
            return;
        }
        if self.opens(n, whole.clone(), line, inset) {
            return;
        }
        self.words(n, at, line);
    }

    /// Whether these are the headings of a table with a column of secrets.
    fn heads(&mut self, line: &str) -> bool {
        for (mark, least) in [('\t', 2), ('|', 3), (';', 2), (',', 3)] {
            let cells = line.matches(mark).take(200).count() + 1;
            if cells < least {
                continue;
            }
            let all: Vec<&str> = line.split(mark).map(str::trim).collect();
            let good = all
                .iter()
                .all(|c| c.split_whitespace().count() <= 4 && !c.contains([':', '=']) && !is_odd(c));
            let columns: Vec<(usize, String)> = all
                .iter()
                .enumerate()
                .filter(|(_, c)| is_secret_name(c))
                .map(|(i, c)| (i, clip(c)))
                .collect();
            // "Password<tab>x" in a line of two says what it is, and is no heading.
            let named = all.iter().filter(|c| names::has_words(c)).count();
            if good && !columns.is_empty() && named > 1 {
                self.pending = Pending::Table { mark, columns, cells };
                return true;
            }
        }
        false
    }

    /// Whether the line only names a secret that is on the lines below.
    fn opens(&mut self, n: usize, whole: Range<usize>, line: &str, inset: usize) -> bool {
        let bare = line.trim().trim_start_matches(['-', '*', '•', '#', '>', ' ']).trim_end();
        let named = bare.strip_prefix("key:").map(|n| (n, true));
        if let Some((name, any)) = named.or_else(|| bare.strip_prefix("name:").map(|n| (n, false)))
            && self.is_strict()
            && name_of(name).is_some_and(|n| n == Name::Setting || any && n == Name::Strong)
        {
            let name = name.trim();
            self.pending = Pending::Pair(clip(name));
            return true;
        }
        let (name, rest) = match bare.split_once([':', '=']) {
            Some((name, rest)) => (name.trim_end(), rest.trim()),
            None => (bare, ""),
        };
        // A long line says more than a name, and so does one with a bracket.
        if name.contains(['(', '['])
            || name.len() > 80
            || !(rest.is_empty() || OPENINGS.contains(&rest) || rest.starts_with(['|', '>']))
        {
            return false;
        }
        let name = name.trim_matches(['"', '\'', '*', '`', ' ']);
        let many = name.to_lowercase();
        let many = matches!(many.as_str(), "passwords" | "passwörter" | "credentials" | "secrets" | "logins");
        let good = matches!(name_of(name), Some(Name::Strong | Name::Setting));
        if !(good || many && self.is_strict()) {
            return false;
        }
        if !rest.is_empty() {
            if rest.len() > 3 {
                return false;
            }
            self.pending = Pending::Inset(inset);
            self.add(n, whole, format!("{}: …", clip(name)));
        } else {
            self.pending = Pending::Value { many, begins: format!("{}: …", clip(name)) };
        }
        true
    }

    /// Whether this line is the answer to "Password:" above it.
    fn follows(&mut self, n: usize, at: usize, line: &str, many: bool, begins: &str) -> bool {
        let whole = at..at + line.len();
        let value = line.trim().trim_start_matches(['-', '*', '•', ' ']);
        let mut words = value.split_whitespace();
        let last = words.next_back().unwrap_or_default();
        let count = words.count() + 1;
        let good = if many {
            count <= 4 && is_odd(last)
        } else {
            count == 1
                && is_odd(last)
                && !last.ends_with(':')
                && !last.split_once([':', '=']).is_some_and(|(n, v)| !n.is_empty() && !v.is_empty())
        };
        if good {
            self.add(n, whole, begins);
        }
        good
    }

    fn words(&mut self, n: usize, at: usize, line: &'a str) {
        let mut all: Vec<Word> = Vec::new();
        let mut from = None;
        let (mut comma, mut set) = (false, false);
        for (i, c) in line.char_indices().chain([(line.len(), ' ')]) {
            // {"user":"x","password":"y"} is one word to the eye only.
            // So is `Server=x;Password=y;Database=z`.
            let parts = matches!(c, '"' | '\'' | '{') || set && c.is_alphabetic();
            if let Some(start) = from.filter(|_| comma && parts) {
                all.push(Word { at: at + start, text: &line[start..i] });
                from = Some(i);
                set = false;
            }
            comma = matches!(c, ',' | ';');
            set = !c.is_whitespace() && (set || c == '=');
            match (c.is_whitespace(), from) {
                (false, None) => from = Some(i),
                (true, Some(start)) => {
                    all.push(Word { at: at + start, text: &line[start..i] });
                    from = None;
                }
                _ => {}
            }
        }
        let end = at + line.len();
        let config = names::is_config(line);
        let indented = line.starts_with([' ', '\t']);
        // The words since anything that parts a line, as "Password for the NAS:" has several.
        let mut since = 0;
        // Nothing before this is looked at twice.
        let mut done = at;
        let mut i = 0;
        while i < all.len() {
            let word = all[i];
            // A sign-in in a link, and one that says by its form what it is.
            if let Some((cut, begins)) = self.linked(word) {
                self.add(n, cut, begins);
                i += 1;
                continue;
            }
            if let Some(begins) = is_shape(word.core()) {
                let start = self.start_of(&all[since..i], word.at, done);
                self.add(n, start..word.end(), begins);
                done = word.end();
                i += 1;
                since = i;
                continue;
            }
            match self.at_word(&all, since, i, end, (config, indented)) {
                Some(hit) => {
                    let start = hit.from.max(done);
                    self.add(n, start..hit.to, hit.begins);
                    if hit.goes_on {
                        self.pending = Pending::Goes;
                    }
                    if hit.to >= end {
                        return;
                    }
                    done = hit.to;
                    while i < all.len() && all[i].at < hit.to {
                        i += 1;
                    }
                    since = i;
                }
                None => {
                    if word.text.ends_with([',', ';', '|', '.', ':', '=']) || word.text == "#" {
                        since = i + 1;
                    }
                    i += 1;
                }
            }
        }
    }

    /// Where the words begin that announce a secret of this form, such as "login with".
    fn start_of(&self, before: &[Word], at: usize, done: usize) -> usize {
        let near = &before[before.len().saturating_sub(3)..];
        let named = near.iter().find(|w| {
            let core = w.core().trim_end_matches([':', '=']);
            name_of(core).is_some() || core.eq_ignore_ascii_case("bearer")
        });
        named.map_or(at, |w| w.at).max(done)
    }

    fn at_word(
        &self,
        all: &[Word<'a>],
        since: usize,
        i: usize,
        end: usize,
        (config, indented): (bool, bool),
    ) -> Option<Hit> {
        let word = all[i];
        // `--db-password x`, `--requirepass=x`, `-a x` after redis-cli.
        if let Some(name) = word.text.trim_start_matches(['"', '\'', '[']).strip_prefix("--") {
            let (name, value) = name.split_once('=').map_or((name, None), |(n, v)| (n, Some(v)));
            let name = name.trim_matches(['"', '\'', ',']);
            let known = matches!(name_of(name), Some(Name::Strong | Name::Setting | Name::Weak))
                || matches!(name, "requirepass" | "masterauth" | "password-command");
            if !known {
                return None;
            }
            let begins = format!("--{} …", clip(name));
            return match value {
                Some(value) => (!self.is_nothing(value)).then(|| Hit::word(word.at, word.end(), begins)),
                None => {
                    // In a list of a file each word has its quotes.
                    let next = all[i + 1..].iter().find(|w| names::has_words(w.text))?;
                    (!next.core().starts_with("--") && !self.is_nothing(next.core()))
                        .then(|| Hit::word(word.at, next.end(), begins))
                }
            };
        }
        if self.is_strict() {
            if let Some(hit) = short_option(all, i) {
                return Some(hit);
            }
            // "guest-pw-x", as in the name of a network
            let mut parts = word.core().split(['-', '_']);
            let mut from = 0;
            while let Some(part) = parts.next() {
                from += part.len() + 1;
                let names =
                    matches!(part.to_lowercase().as_str(), "pw" | "pwd" | "pass" | "password" | "psk");
                if names && parts.next().is_some_and(|v| is_odd(v) && !v.contains([':', '='])) {
                    return Some(Hit::word(word.at, word.end(), format!("{}…", clip(&word.core()[..from]))));
                }
                if names {
                    break;
                }
            }
            // "admin:x" and "root/x"
            if let Some((user, value)) = word.core().split_once([':', '/'])
                && matches!(user.to_lowercase().as_str(), "admin" | "root" | "administrator")
                && is_odd(value)
                && !value.contains('/')
            {
                return Some(Hit::word(word.at, word.end(), format!("{}…", &word.core()[..=user.len()])));
            }
        }
        if let Some(hit) = self.named(all, since, i, end) {
            return Some(hit);
        }
        // "password - x" has something between them, and "password x" may be anything.
        let parted = all
            .get(i + 1)
            .is_some_and(|w| matches!(w.text, "-" | "–" | "->" | "→" | "=>" | "=") && all.len() == i + 3);
        if self.is_strict() || config || parted { self.spoken(all, i, end, config, indented) } else { None }
    }

    fn is_nothing(&self, value: &str) -> bool {
        is_harmless_value(value)
    }

    /// "name: value", "NAME=value" and "a: b: value", in one word or over several.
    fn named(&self, all: &[Word<'a>], since: usize, i: usize, end: usize) -> Option<Hit> {
        let word = all[i];
        let text = word.text;
        let sign = text.char_indices().find(|(_, c)| matches!(c, ':' | '=' | '：'))?;
        let (at, sign) = (sign.0, sign.1);
        let after = at + sign.len_utf8();
        // "->" and "=>" part a name from its value as well.
        if at > 0 && text.len() > after && sign == ':' && text[after..].starts_with("//") {
            return None;
        }
        // "Rotate the Wi-Fi password: in March"
        if sign != '=' && all[since..i].iter().any(|w| names::is_about(w.core())) {
            return None;
        }
        let head = text[..at].trim_matches(['"', '\'', '`', '*', '{', '(', '[', '-', '<']);
        let mut from = i;
        let mut name = None;
        if !head.is_empty() {
            name = name_of(head).filter(|n| *n != Name::Weak || sign == '=');
        }
        // Up to nine words before it may belong to the name.
        let phrase_from = since.max(i.saturating_sub(9));
        if name.is_none() && phrase_from <= i {
            let mut phrase = String::new();
            for w in &all[phrase_from..i] {
                phrase.push_str(clipped(w.text));
                phrase.push(' ');
            }
            phrase.push_str(clipped(text[..at].trim_matches(['"', '\'', '`', '*'])));
            name = name_of(phrase.trim_end());
            if name.is_some() {
                // Only the words that say it.
                from = phrase_from;
                while from < i {
                    let shorter: Vec<&str> =
                        all[from + 1..i].iter().map(|w| clipped(w.text)).chain([clipped(head)]).collect();
                    if name_of(shorter.join(" ").trim_end()) != name {
                        break;
                    }
                    from += 1;
                }
            }
        } else {
            while from > phrase_from && name_of(clipped(all[from - 1].core())).is_some() {
                from -= 1;
            }
        }
        // "login: admin / x" has it after the name of somebody.
        let lower = head.to_lowercase();
        if self.is_strict()
            && matches!(
                lower.as_str(),
                "login" | "credentials" | "creds" | "zugangsdaten" | "sign-in" | "anmeldung" | "user"
            )
            && let Some(at) = all[i + 1..].iter().take(4).position(|w| is_odd(w.core()))
            && at > 0
        {
            let begins = format!("{}: …", clip(head));
            return Some(Hit { from: word.at, to: end.max(all[i + 1 + at].end()), begins, goes_on: false });
        }
        // RouterOS calls a community by its name.
        if head == "name" && all[0].text == "/snmp" && self.is_strict() {
            name = Some(Name::Setting);
        }
        let name = name?;
        let setting = name == Name::Setting || sign == '=';
        // "Wi-Fi password: x" is all about it.
        if sign != '=' && i - since <= 2 && !all[since..i].iter().any(|w| is_odd(w.core())) {
            from = since;
        }
        let start = all[from].at;
        let begins = {
            let text: Vec<&str> =
                all[from..i].iter().map(|w| clipped(w.text)).chain([clipped(head)]).collect();
            let space = if sign == '=' { "" } else { " " };
            format!(
                "{}{}{space}…",
                clip(text.join(" ").trim_start_matches(['"', '\'', '`', '*', '{', '-', '(', ' '])),
                if sign == '=' { '=' } else { ':' }
            )
        };
        let inside = &text[after..];
        let rest_words = &all[i + 1..];
        // `DB_PASS=x` in a command ends with its word, unless a quote goes on.
        let value = inside.trim_start_matches(['>', ' ']).trim_end_matches([',', ';']);
        let in_command =
            sign == '=' && i > 0 && !matches!(all[0].text, "export" | "ENV" | "set" | "env" | "-");
        if names::has_words(value)
            || !value.is_empty() && value.chars().any(|c| !matches!(c, '"' | '\'' | '*' | '`'))
        {
            let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
            let closes = quote.is_none_or(|q| value[1..].contains(q));
            let rest = if closes { &[][..] } else { rest_words };
            if !self.is_value(value, rest, (name, head), setting, !rest_words.is_empty()) {
                return None;
            }
            let to = match (quote, closes) {
                (Some(q), false) => match rest_words.iter().find(|w| w.text.contains(q)) {
                    Some(w) => w.end(),
                    None => end,
                },
                _ => word.end(),
            };
            if value.ends_with('\\') && rest_words.is_empty() {
                return Some(Hit { from: start, to: end, begins, goes_on: true });
            }
            // Behind a setting in a command the rest goes on. In any other line nothing after
            // it is trusted.
            let sure =
                in_command || is_param(inside) || quote.is_some() && closes || text.ends_with([',', ';']);
            let to = if !sure {
                end
            } else if text.ends_with([',', ';']) {
                to - 1
            } else {
                to
            };
            let begins = tell_rest(begins, to == end && !rest_words.is_empty());
            return Some(Hit { from: start, to, begins, goes_on: false });
        }
        // The value is in the words after it.
        let skip = |w: &Word| {
            let is_kind = |k: &str| w.text.eq_ignore_ascii_case(k);
            matches!(w.text, ">" | "=" | ":" | "\"" | "'" | "**")
                || head.eq_ignore_ascii_case("authorization")
                    && ["basic", "bearer", "token"].iter().any(|k| is_kind(k))
        };
        let first = rest_words.iter().position(|w| !skip(w))?;
        let rest = &rest_words[first..];
        let value = rest.first()?.text;
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
        if !self.is_value(value, &rest[1..], (name, head), setting, rest.len() > 1) {
            return None;
        }
        // Where the value ends for sure, the rest of the line stays.
        let own = rest[0];
        let to = match quote {
            Some(q) if value[1..].contains(q) => own.end(),
            Some(q) => rest[1..].iter().find(|w| w.text.contains(q)).map_or(end, |w| w.end()),
            None if value.ends_with([',', ';']) => own.end() - 1,
            None => end,
        };
        let begins = tell_rest(begins, rest.last().map_or(end, |w| w.end()) > own.end() && to == end);
        Some(Hit { from: start, to, begins, goes_on: false })
    }

    /// Whether what follows a name is the secret, and not a word about it.
    fn is_value(
        &self,
        first: &str,
        rest: &[Word],
        (name, first_name): (Name, &str),
        setting: bool,
        more: bool,
    ) -> bool {
        let bare = first.trim_matches(['"', '\'', '`', ',', ';', '(', ')', '*', '.', '}', ']']);
        if is_harmless_value(first) || is_harmless_value(bare) || says_where(bare) && more {
            return false;
        }
        // A word in a script without capitals and spaces says something, as 金庫の中 does.
        if !bare.chars().any(|c| c.is_ascii_alphanumeric()) && bare.chars().any(names::is_other_script) {
            return false;
        }
        let parted = first.ends_with([',', ';'])
            || rest.first().is_some_and(|w| w.text.starts_with(['(', '#', '-', '|', '/', '·']));
        // `PGPASSWORD=x psql` goes on with a command.
        let alone = !more || parted || setting;
        let quoted = first.starts_with(['"', '\'']);
        if self.care == Care::Plain {
            // One word that nobody says.
            return alone
                && is_odd(bare)
                && (name != Name::Weak || setting || names::is_plain_weak(first_name));
        }
        match name {
            Name::Setting => true,
            _ if setting => true,
            Name::Strong if names::is_keeper(bare) => false,
            Name::Strong => {
                // "Password: Robin" says who has it, and "password: sunflower" is one.
                is_odd(bare)
                    || quoted
                    || !more && bare.chars().next().is_some_and(|c| !c.is_uppercase())
                    || !more
                        && bare.chars().any(char::is_lowercase)
                        && bare.chars().skip(1).any(char::is_uppercase)
                        && !bare.contains('-')
                        && !names::is_keeper(bare)
                    || !more && bare.len() >= 3 && bare.chars().all(|c| c.is_ascii_digit())
            }
            Name::Weak => is_odd(bare),
        }
    }

    /// "password x", "enable secret 9 $9$x", "snmp-server community x" and the like.
    fn spoken(&self, all: &[Word<'a>], i: usize, end: usize, config: bool, indented: bool) -> Option<Hit> {
        let core = clipped(all[i].core()).trim_end_matches([':', '=', '-']);
        let lower = core.to_lowercase();
        let before = i.checked_sub(1).map(|b| clipped(all[b].core()).to_lowercase()).unwrap_or_default();
        let own = name_of(&lower);
        // "RSA token 300123456" is a thing that somebody has.
        let kind = name_of(&format!("{before} {lower}"));
        let first = names::KEYWORDS.contains(&lower.as_str()) && (kind != Some(Name::Weak) || own == kind)
            || lower == "key" && (config || indented && i == 0 || names::is_key_kind(&before))
            || lower == "community" && before.starts_with("snmp")
            || config
                && matches!(
                    lower.as_str(),
                    "md5" | "sha" | "sha1" | "aes" | "priv" | "auth" | "phash" | "2c"
                )
            || lower.contains(['-', '_']) && matches!(own, Some(Name::Strong | Name::Setting));
        if !first || all[i].text.ends_with([',', ';', '.', ':', '=']) {
            return None;
        }
        // "Password for the NAS upstairs: x" has its colon later, and is read there.
        for (n, word) in all[i + 1..].iter().take(8).enumerate() {
            let core = word.core().trim_start_matches(['-', '–', '→', '/', '>']);
            let own = clipped(core).to_lowercase();
            let is_step = own.is_empty()
                || own.len() == 1 && own.chars().all(|c| c.is_ascii_digit())
                || names::FILL.contains(&own.as_str())
                || word.text.starts_with('(') && word.text.ends_with(')')
                || matches!(own.trim_end_matches(':'), "is" | "ist" | "was" | "=" | "nas" | "128" | "256");
            if is_step {
                continue;
            }
            // One that says it better has its own turn.
            if word.text.ends_with(':') || config && names::KEYWORDS.contains(&own.as_str()) {
                return None;
            }
            if (is_odd(core) || names::is_mixed(core) || config && n < 6 && !names::is_config_word(&own))
                && !is_harmless_value(core)
            {
                let begins = format!("{} …", clip(all[i].core()));
                let last = all.last().is_none_or(|l| l.at == word.at);
                let to = match (word.text.strip_suffix([',', ';']), config) {
                    (Some(own), _) => word.at + own.len(),
                    (None, true) => word.end(),
                    _ => end,
                };
                let begins = tell_rest(begins, to == end && !last && !config);
                return Some(Hit { from: all[i].at, to, begins, goes_on: false });
            }
            return None;
        }
        None
    }

    /// The sign-in in a link, a secret among what it asks for, or the code of a Wi-Fi.
    fn linked(&self, word: Word<'a>) -> Option<(Range<usize>, String)> {
        let text = word.text;
        if let Some(at) = text.find("WIFI:")
            && text[at..].contains("P:")
        {
            return Some((word.at + at..word.end(), "WIFI:…".into()));
        }
        let from = match text.find("://") {
            Some(at) => at + 3,
            None if self.is_strict() => text.find("//").map_or(0, |at| at + 2),
            None => return None,
        };
        let has_scheme = text[..from].ends_with("://");
        let tail = &text[from..];
        let stop = tail.find(['"', '\'', '<', '>']).unwrap_or(tail.len());
        let tail = &tail[..stop];
        let slash = tail.find(['/', '?', '#']).unwrap_or(tail.len());
        // A password may have a stroke in it, but what is behind the host belongs to the path.
        let host_like = |head: &str| {
            let port = head.rsplit_once(':').map(|(_, p)| p);
            port.is_some_and(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        };
        let sign = tail[..slash].rfind('@').or_else(|| {
            let far = tail.rfind('@')?;
            (tail[..slash].contains(':') && !host_like(&tail[..slash])).then_some(far)
        });
        let start = text[..from].find(|c: char| c.is_alphanumeric()).unwrap_or(from.saturating_sub(2));
        let scheme = Some(clip(&text[start..from])).filter(|s| !s.is_empty()).unwrap_or("a sign-in ".into());
        if let Some(sign) = sign {
            let user = &tail[..sign];
            let good = match user.split_once(':') {
                Some((name, pass)) => {
                    !pass.is_empty()
                        && !name.contains(['/', '='])
                        && !pass.starts_with('$')
                        && !name.starts_with("sha")
                        && !matches!(name, "mailto" | "sip" | "sips" | "tel")
                }
                None => has_scheme && self.is_strict() && is_odd(user) && user.len() >= 7,
            };
            if good && (has_scheme || from > 0 || tail[sign + 1..].contains(['.', ':'])) {
                return Some((word.at + from..word.at + from + sign + 1, format!("{scheme}…")));
            }
        }
        if !has_scheme {
            return None;
        }
        // A webhook or a bot: whoever has the link may write there.
        let is_hook = tail.starts_with("hooks.") && tail.contains("/services/")
            || tail.contains("/webhooks/")
            || tail.contains("webhook.") && tail.contains("/webhookb2/")
            || tail[slash..].strip_prefix("/bot").is_some_and(|b| b.contains(':'));
        if is_hook {
            return Some((
                word.at + from + slash..word.at + from + tail.len(),
                format!("{scheme}{}/…", &tail[..slash]),
            ));
        }
        let query = tail.find('?')?;
        let mut at = query + 1;
        for part in tail[query + 1..].split('&') {
            if let Some((name, value)) = part.split_once('=')
                && (matches!(name_of(name), Some(Name::Strong | Name::Setting | Name::Weak))
                    || matches!(name, "auth" | "sig" | "signature"))
                && is_odd(value)
            {
                return Some((
                    word.at + from + at..word.at + from + at + part.len(),
                    format!("{scheme}…{}=…", clip(name)),
                ));
            }
            at += part.len() + 1;
        }
        None
    }
}

/// A row whose name says that it is a secret, with that in another column: "Wi-Fi password |
/// x". The name comes back, and all of the row goes.
fn keeps(line: &str) -> Option<String> {
    for (mark, least) in [('\t', 2), ('|', 2), (';', 2), (',', 3)] {
        if line.matches(mark).take(200).count() + 1 < least {
            continue;
        }
        let cells: Vec<&str> = line.split(mark).map(str::trim).filter(|c| !c.is_empty()).take(60).collect();
        let Some(at) = cells.iter().take(3).position(|c| {
            c.split_whitespace().count() <= 6
                && !c.contains([':', '='])
                && matches!(name_of(c), Some(Name::Strong | Name::Setting))
        }) else {
            continue;
        };
        let rest = || cells.iter().enumerate().filter(|(i, _)| *i != at).map(|(_, c)| *c);
        // A plain word is one where the last column holds it, as "other" stands before it.
        let last = rest().next_back().filter(|c| mark != ',' && names::is_lone(c));
        let is_one = |c: &str| {
            let mut words = c.split_whitespace();
            !says_where(c.split_whitespace().next().unwrap_or_default()) && words.any(is_odd)
        };
        if rest().any(is_one) || last.is_some() {
            return Some(clip(cells[at]));
        }
    }
    None
}

/// Where a value may go on, all of the line after it goes, and that is said.
fn tell_rest(begins: String, more: bool) -> String {
    if more { format!("{begins} (and the rest of the line)") } else { begins }
}

struct Hit {
    from: usize,
    to: usize,
    begins: String,
    /// The value goes on below.
    goes_on: bool,
}

impl Hit {
    fn word(from: usize, to: usize, begins: String) -> Self {
        Self { from, to, begins, goes_on: false }
    }
}

/// `-pX` of mysql, `-a X` of redis-cli, `-u name:X` of curl, `-U name%X` of smbclient.
fn short_option(all: &[Word], i: usize) -> Option<Hit> {
    let option = all[i].core();
    if option.len() < 2 || !option.starts_with('-') || option.starts_with("--") {
        return None;
    }
    let before = all[i.saturating_sub(6)..i].iter().map(|w| clipped(w.core())).collect::<Vec<_>>();
    let after = |name: &str| before.iter().any(|w| w.ends_with(name));
    let next = all.get(i + 1);
    let next_is = |good: fn(&str) -> bool| next.filter(|w| good(w.core())).map(|w| w.end());
    let to = if option.starts_with("-p")
        && option.len() > 2
        && (after("mysql") || after("mysqldump") || after("mariadb"))
    {
        Some(all[i].end())
    } else if option == "-p" && (after("sshpass") || before.contains(&"login"))
        || option == "-a" && after("redis-cli")
    {
        next_is(|w| !w.is_empty())
    } else if option == "-u" && after("curl") {
        next_is(|w| w.contains(':'))
    } else if option == "-U" {
        next_is(|w| w.contains('%'))
    } else {
        None
    }?;
    Some(Hit::word(all[i].at, to, format!("{} …", &option[..2])))
}

/// Whether more settings follow in the same word, as in `a=x,b=y`.
fn is_param(inside: &str) -> bool {
    inside.contains(['&', ';'])
}

fn clipped(text: &str) -> &str {
    match text.char_indices().nth(48) {
        Some((at, _)) => &text[..at],
        None => text,
    }
}

fn clip(text: &str) -> String {
    let text = text.trim();
    let mut out: String = text.chars().filter(|c| !c.is_control()).take(40).collect();
    if out.len() < text.len() {
        out.push('…');
    }
    out
}

fn has_tags(text: &str) -> bool {
    text.contains("</") || text.contains("/>") || text.contains("<br>") || text.contains("<p>")
}

/// Text with tags in it: they part it into lines, and those that name a secret count.
fn in_page(text: &str, care: Care) -> Vec<Secret> {
    const LINES: &[&str] = &[
        "p",
        "li",
        "br",
        "div",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "tr",
        "pre",
        "ul",
        "ol",
        "table",
        "blockquote",
    ];
    // What is read, where each part of it stands in the text, and links inside the tags.
    let mut plain = String::with_capacity(text.len());
    let mut parts: Vec<(usize, usize, usize)> = Vec::new();
    let mut found: Vec<Secret> = Vec::new();
    let mut rest = 0;
    let mut line = 0;
    let bytes = text.as_bytes();
    let push = |plain: &mut String, parts: &mut Vec<(usize, usize, usize)>, from: usize, to: usize| {
        let mut from = from;
        // The few names that a page uses for signs.
        while let Some(at) = text[from..to].find('&').map(|i| from + i) {
            let known = [
                ("&nbsp;", " "),
                ("&amp;", "&"),
                ("&quot;", "\""),
                ("&#39;", "'"),
                ("&lt;", "<"),
                ("&gt;", ">"),
            ];
            let hit = known.iter().find(|(k, _)| text[at..to].starts_with(k));
            let (len, sign) = hit.map_or((1, "&"), |(k, s)| (k.len(), *s));
            if at > from {
                parts.push((plain.len(), from, at));
                plain.push_str(&text[from..at]);
            }
            parts.push((plain.len(), at, at + len));
            plain.push_str(sign);
            from = at + len;
        }
        if to > from {
            parts.push((plain.len(), from, to));
            plain.push_str(&text[from..to]);
        }
    };
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' && bytes.get(i + 1).is_some_and(|b| b.is_ascii_alphabetic() || *b == b'/') {
            // A tag ends before the next begins, so each byte is looked at once.
            let close = bytes[i + 1..].iter().position(|b| matches!(b, b'<' | b'>')).map(|n| i + 1 + n);
            if let Some(close) = close.filter(|c| bytes[*c] == b'>') {
                push(&mut plain, &mut parts, rest, i);
                let tag = &text[i + 1..close];
                let name = tag.trim_start_matches('/');
                let name = name.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or_default();
                let lower = name.to_ascii_lowercase();
                if LINES.contains(&lower.as_str()) {
                    plain.push('\n');
                } else if matches!(lower.as_str(), "td" | "th") {
                    if tag.starts_with('/') {
                        plain.push('\t');
                    }
                } else if !tag.starts_with('/') && matches!(name_of(name), Some(Name::Strong | Name::Setting))
                {
                    plain.push_str(name);
                    plain.push('=');
                }
                let reader = Reader::new(text, care);
                for word in tag.split_whitespace() {
                    let at = word.as_ptr() as usize - text.as_ptr() as usize;
                    if let Some((cut, begins)) = reader.linked(Word { at, text: word }) {
                        found.push(Secret { line, cuts: vec![cut], begins });
                    }
                }
                rest = close + 1;
                i = rest;
                continue;
            }
            if let Some(next) = close {
                i = next;
                continue;
            }
        }
        line += usize::from(bytes[i] == b'\n');
        i += 1;
    }
    push(&mut plain, &mut parts, rest, bytes.len());
    // Back to where it stands, leaving the tags.
    let mut p = 0;
    for own in Reader::new(&plain, care).read() {
        let mut cuts = Vec::new();
        for cut in &own.cuts {
            while p > 0 && parts.get(p).is_none_or(|part| part.0 > cut.start) {
                p -= 1;
            }
            let mut k = p;
            while let Some((at, from, to)) = parts.get(k).copied().filter(|part| part.0 < cut.end) {
                let next = parts.get(k + 1).map_or(plain.len(), |n| n.0);
                let shown = next.min(at + (to - from));
                if shown > cut.start {
                    let is_sign = shown - at != to - from;
                    let a = if is_sign { from } else { from + cut.start.saturating_sub(at) };
                    let b = if is_sign { to } else { (from + cut.end - at).min(to) };
                    if a < b {
                        cuts.push(a..b);
                    }
                }
                p = k;
                k += 1;
            }
        }
        found.push(Secret { cuts, ..own });
    }
    found.sort_by_key(|s| s.cuts.first().map_or(0, |c| c.start));
    found
}

#[cfg(test)]
mod tests;
