//! Finds what looks like a password, a token or a private key in text. Nothing here changes
//! what a person has typed: it says where such things are, and whoever asks decides. It is
//! judged by what stands before a word and by its form, so it can neither find all of them
//! nor be right each time.
//!
//! One pass over the text, line by line, in a time that grows with its length only.

mod design;
mod glued;
mod names;
mod quiet;

use std::ops::Range;

pub use design::{Found, Place, clear, secrets_in};
use glued::Kind;
use names::{Cue, Name, begins_shape, is_harmless_value, is_odd, name_of, says_where};

/// How closely it is looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Care {
    /// For imports and exports. A doubt counts against it.
    Strict,
    /// For what somebody typed. Only what plainly is one.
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
    if quiet::says_nothing(text) {
        return Vec::new();
    }
    search(text, care)
}

fn search(text: &str, care: Care) -> Vec<Secret> {
    if has_tags(text) {
        return in_page(text, care);
    }
    Reader::new(text, care).read()
}

/// Whether a column or a field with this name holds secrets.
pub fn is_secret_name(name: &str) -> bool {
    names::secret_setting(name, false) || name_of(name).is_some_and(|n| n != Name::Weak) || is_sign_in(name)
}

/// The text without these, and without lines that then say nothing.
pub fn without(text: &str, found: &[Secret]) -> String {
    cut(text, found, false)
}

/// The text with a mark where each of these is, to be shown to somebody.
pub fn hidden(text: &str) -> String {
    // Most names are a few plain words, and there are many of them.
    let signs = [':', '=', '@', '\t', '|', ';', '<', '$', '：'];
    if quiet::says_nothing(text)
        || !text.contains(signs) && !text.split_whitespace().any(|w| is_odd(w) || names::is_mixed(w))
    {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    let found = secrets(text, Care::Strict);
    let mut cuts: Vec<Range<usize>> = found.into_iter().flat_map(|s| s.cuts).collect();
    cuts.sort_by_key(|c| c.start);
    for cut in cuts.into_iter().filter(|c| !c.is_empty()) {
        if cut.start >= at {
            out.push_str(&text[at..cut.start]);
            out.push('…');
        }
        at = at.max(cut.end);
    }
    out.push_str(&text[at..]);
    out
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
        // How much of it is more than space at the end.
        let mut bare = 0;
        while let Some(next) = open.take().or_else(|| cuts.next_if(|c| c.start <= end)) {
            if next.end <= from && !next.is_empty() {
                continue;
            }
            any = true;
            let piece = &text[from..next.start.clamp(from, end)];
            if !piece.trim_end().is_empty() {
                bare = left.len() + piece.trim_end().len();
            }
            left.push_str(piece);
            from = next.end.clamp(from, end);
            // "nas: NAS, , 192.0.2.5" has one comma too many.
            let after = text[from..end].trim_start();
            if left[..bare].ends_with([',', ';', ':']) && after.starts_with([',', ';']) {
                left.truncate(bare);
                left.push(' ');
                from = end - after[1..].trim_start().len();
            } else if bare == 0 && after.starts_with([',', ';']) {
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
        // What only led to it goes as well, and an end that was not touched stays.
        let left = if from == end { left.trim_end_matches(is_loose) } else { left.as_str() };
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

/// "Left out of 2 lines: what looks like a password." The rest of a line stays.
pub fn left_out(count: usize) -> String {
    match count {
        1 => "Left out of 1 line: what looks like a password.".into(),
        n => format!("Left out of {n} lines: what looks like a password."),
    }
}

/// Columns that hold a name and a password together.
fn is_sign_in(name: &str) -> bool {
    let name = name.trim().to_lowercase();
    matches!(name.as_str(), "login" | "logins" | "sign-in" | "signin" | "anmeldung" | "zugangsdaten")
        || name
            .split(['/', '+', '&'])
            .any(|p| matches!(name_of(p), Some(Name::Strong | Name::Password | Name::Weak)))
}

fn is_mark(c: char) -> bool {
    matches!(c, '"' | '\'' | '`' | ',' | ';' | '(' | ')' | '[' | ']' | '{' | '}' | '*' | '.')
}

/// Where a quote closes: at the first of its kind that has no stroke before it.
fn closes(text: &str, quote: char) -> Option<usize> {
    let mut escaped = false;
    text.char_indices().find_map(|(at, c)| {
        let here = c == quote && !escaped;
        escaped = c == '\\' && !escaped;
        here.then_some(at)
    })
}

/// So many words are looked at from any one of them, and never the rest of the line. A time that
/// grew with it for each would take minutes for a long one.
const NEAR: usize = 40;
/// Separators used in a list of facts, with and without a following space.
const SEPARATORS: [char; 4] = [',', ';', '，', '；'];
/// The same for the end of a quote. One that is longer goes to the end of its line.
const FAR: usize = 400;

/// A word of a line, by its bytes in the text.
#[derive(Clone, Copy)]
struct Word<'a> {
    at: usize,
    text: &'a str,
}

impl<'a> Word<'a> {
    /// Without marks around it.
    fn core(self) -> &'a str {
        self.text.trim_matches(is_mark)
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
}

const OPENINGS: [&str; 4] = ["|", ">", "|-", ">-"];

impl<'a> Reader<'a> {
    fn new(text: &'a str, care: Care) -> Self {
        Self { text, care, found: Vec::new(), pending: Pending::Nothing }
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
                if !line.contains("-----BEGIN") && (ends || last || names::is_key_data(plain)) {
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
                // Its end stands before the next one begins, or it has none.
                let rest = &self.text[whole.end..];
                let rest = &rest[..rest.find("-----BEGIN").unwrap_or(rest.len())];
                self.pending = Pending::Key { ends: rest.contains("-----END") };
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
            && (names::secret_setting(name.trim(), false)
                || name_of(name).is_some_and(|n| n == Name::Setting || any && n != Name::Weak))
        {
            let name = name.trim();
            self.pending = Pending::Pair(clip(name));
            return true;
        }
        let (name, rest) = match bare.split_once([':', '=', '：']) {
            Some((name, rest)) => (name.trim_end(), rest.trim()),
            None => (bare, ""),
        };
        // A long line says more than a name, and so does one with a bracket.
        if name.contains(['(', '['])
            || name.len() > 80
            || name.split_whitespace().skip(1).any(is_odd)
            || !(rest.is_empty() || OPENINGS.contains(&rest) || rest.starts_with(['|', '>']))
        {
            return false;
        }
        let name = name.trim_matches(['"', '\'', '*', '`', ' ']);
        let many = name.to_lowercase();
        let many = matches!(many.as_str(), "passwords" | "passwörter" | "credentials" | "secrets" | "logins");
        let good = name_of(name).is_some_and(|n| n != Name::Weak)
            || self.is_strict() && names::secret_setting(name, false);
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
        let (mut comma, mut set, mut wide) = (false, false, false);
        for (i, c) in line.char_indices().chain([(line.len(), ' ')]) {
            // {"user":"x","password":"y"} is one word to the eye only.
            // So is `Server=x;Password=y;Database=z`.
            let parts = matches!(c, '"' | '\'' | '{') || set && c.is_alphabetic();
            // Full-width punctuation usually has no space after it.
            if let Some(start) = from.filter(|_| comma && parts || wide && !c.is_whitespace()) {
                all.push(Word { at: at + start, text: &line[start..i] });
                from = Some(i);
                set = false;
            }
            comma = matches!(c, ',' | ';');
            wide = matches!(c, '，' | '；');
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
        // Precompute per-word sentence flags in O(all.len()): questions (`?`) and postal cues.
        let mut in_question = vec![false; all.len()];
        let mut has_postal = vec![false; all.len()];
        let (mut q, mut postal, mut sent_start) = (false, false, 0);
        for (idx, w) in all.iter().enumerate() {
            postal |= names::is_postal_word(w.core());
            if w.text.ends_with(['?', '？']) {
                q = true;
            }
            if w.text.ends_with(['.', '!', '?', '。', '！', '？', ';', '；']) || idx + 1 == all.len() {
                for k in sent_start..=idx {
                    in_question[k] = q;
                    has_postal[k] = postal;
                }
                (q, postal, sent_start) = (false, false, idx + 1);
            }
        }
        let end = at + line.len();
        let mut config = names::is_config(line);
        // The words since anything that parts a line, as "Password for the NAS:" has several.
        let mut since = 0;
        // Nothing before this is looked at twice.
        let mut done = at;
        // Where the last secret began, with what announces it.
        let mut began = at;
        // Active secret cue in the current sentence.
        let mut cue: Option<ActiveCue> = None;
        let mut i = 0;
        while i < all.len() {
            let word = all[i];
            // A sign-in in a link, and one that says by its form what it is.
            if let Some((cut, begins)) = self.linked(word) {
                self.add(n, cut, begins);
                i += 1;
                continue;
            }
            if let Some(begins) = begins_shape(word.core()) {
                let start = self.start_of(&all[since..i], word.at, done);
                // It goes whole, whatever signs are in it, up to a space or a quote.
                let rest = &line[word.at - at..];
                let from = rest.len() - rest.trim_start_matches(is_mark).len();
                let long =
                    rest[from..].find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '<'));
                let to = word.at + long.map_or(rest.len(), |n| from + n);
                let to = to.max(word.at + from + 1);
                self.add(n, start..to, begins);
                (began, done, cue) = (start, to, None);
                while i < all.len() && all[i].at < to {
                    i += 1;
                }
                since = i;
                continue;
            }
            // Of two lines that ran together the second may begin in the last word of a secret.
            let second = if i > 0 && all[i - 1].end() == done {
                let last = all[i - 1];
                // Not in its own name: "--requirepass=x" has "pass" in it.
                let sign = last.text.find([':', '=']).filter(|_| began >= last.at);
                let value = last.at + sign.unwrap_or_default();
                self.glued(&mut all, i - 1, &line[last.at - at..], end, |hit| {
                    hit.from > value && hit.to > done
                })
            } else {
                None
            };
            let hit = match second {
                Some((hit, is_config)) => {
                    config |= is_config;
                    Some(hit)
                }
                None => self.at_word(&all, since, i, end, config, (cue, has_postal[i])),
            };
            let hit = hit.or_else(|| {
                let (hit, is_config) = self.glued(&mut all, i, &line[word.at - at..], end, |_| true)?;
                // A command may have a second one: "auth sha x priv aes 128 y".
                config |= is_config;
                Some(hit)
            });
            let hit =
                hit.or_else(|| self.in_sentence(&all, i, end, &mut cue, (in_question[i], has_postal[i])));
            match hit {
                Some(hit) => {
                    let start = hit.from.max(done);
                    self.add(n, start..hit.to, hit.begins);
                    if hit.goes_on {
                        self.pending = Pending::Goes;
                    }
                    if hit.to >= end {
                        return;
                    }
                    (began, done, cue) = (hit.from, hit.to, None);
                    while i < all.len() && all[i].at < hit.to {
                        i += 1;
                    }
                    since = i;
                }
                None => {
                    let ends_sentence = word.text.ends_with(['.', '!', '?', '。', '！', '？', ';', '；']);
                    if ends_sentence {
                        cue = None;
                        since = i + 1;
                    } else if word.text.ends_with([',', '，', '|', ':', '：', '=']) || word.text == "#" {
                        // A comma followed by an unrelated `label:` ends any earlier cue.
                        if word.text.ends_with([',', '，'])
                            && all.get(i + 1).is_some_and(|next| {
                                next.text.contains([':', '：'])
                                    && !next.text.contains("://")
                                    && !is_cue_word(
                                        next.core(),
                                        None,
                                        None,
                                        has_postal[i + 1],
                                        self.is_strict(),
                                    )
                            })
                        {
                            cue = None;
                        }
                        since = i + 1;
                    }
                    i += 1;
                }
            }
        }
    }

    /// What a word at the end of another one announces, as "Old onepw: x" has it. What stands
    /// before it stays.
    fn glued(
        &self,
        all: &mut [Word<'a>],
        i: usize,
        rest: &'a str,
        end: usize,
        counts: impl Fn(&Hit) -> bool,
    ) -> Option<(Hit, bool)> {
        let whole = all[i];
        let hit = glued::joints(whole.text, rest).into_iter().find_map(|glued::Joint { at, kind }| {
            let own = Word { at: whole.at + at, text: &whole.text[at..] };
            if kind == Kind::Shape {
                let to = own.text.find(['"', '\'', '`', '<']).unwrap_or(own.text.len());
                let begins = begins_shape(own.core())?;
                return Some((Hit::word(own.at, own.at + to, begins.into()), false))
                    .filter(|(h, _)| counts(h));
            }
            all[i] = own;
            // A command has what it announces a few words on: "username robin password x".
            let config = kind == Kind::Config;
            let own = &all[i..];
            let max_n = own.len().min(10);
            let hit = (0..max_n).find_map(|n| self.at_word(own, 0, n, end, config, (None, false))).or_else(
                || {
                    let mut cue = None;
                    for n in 0..max_n {
                        if let Some(h) = self.in_sentence(own, n, end, &mut cue, (false, false)) {
                            return Some(h);
                        }
                        if own[n].text.ends_with(['.', '!', '?', '。', '！', '？', ';', '；', ',', '，'])
                        {
                            break;
                        }
                    }
                    None
                },
            )?;
            Some((hit, config)).filter(|(h, _)| counts(h))
        });
        all[i] = whole;
        // It begins where the other word ends, whatever was found.
        hit.filter(|(h, _)| h.from > whole.at)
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
        config: bool,
        (cue, has_postal): (Option<ActiveCue>, bool),
    ) -> Option<Hit> {
        let word = all[i];
        // `--db-password x`, `--requirepass=x`, `-a x` after redis-cli.
        if let Some(name) = word.text.trim_start_matches(['"', '\'', '[']).strip_prefix("--") {
            let (name, value) = name.split_once('=').map_or((name, None), |(n, v)| (n, Some(v)));
            let name = name.trim_matches(['"', '\'', ',']);
            // `--from-literal=password=x` has a name within.
            if let Some((own, value)) = value.and_then(|v| v.split_once('='))
                && name_of(own).is_some()
            {
                let begins = format!("--{}={}=…", clip(name), clip(own));
                return (!self.is_nothing(value)).then(|| Hit::word(word.at, word.end(), begins));
            }
            let known = name_of(name).is_some()
                || self.is_strict() && names::secret_setting(name, value.is_some())
                || matches!(name, "requirepass" | "masterauth" | "password-command");
            if !known {
                return None;
            }
            let begins = format!("--{} …", clip(name));
            let (at, own) = match value {
                Some(value) => (i, value),
                None => {
                    // In a list of a file each word has its quotes.
                    let at = i + 1 + all[i + 1..].iter().take(NEAR).position(|w| names::has_words(w.text))?;
                    (at, all[at].text)
                }
            };
            let bare = own.trim_matches(is_mark);
            if value.is_none() && bare.starts_with("--") || self.is_nothing(bare) {
                return None;
            }
            // One in quotes ends with them.
            let is_quoted = own.starts_with(['"', '\'']);
            let (to, begins) =
                if is_quoted { (all[at].end(), begins) } else { self.value_end(all, at, end, true, begins) };
            return Some(Hit { from: word.at, to, begins, goes_on: false });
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
                // A line of a list of accounts, where the x stands for it.
                && !["x:", "*:", "!:"].iter().any(|p| value.starts_with(p))
            {
                return Some(Hit::word(word.at, word.end(), format!("{}…", &word.core()[..=user.len()])));
            }
        }
        if let Some(hit) = self.paired(all, i) {
            return Some(hit);
        }
        if let Some(hit) = self.named(all, since, i, end, cue, has_postal) {
            return Some(hit);
        }
        if self.is_strict()
            && let Some(hit) = self.signs_in(all, i, end)
        {
            return Some(hit);
        }
        // Switch/router config lines (`enable secret zebrafinch`, `snmp-server community zebrafinch RO`).
        if config { self.spoken(all, i, end, config) } else { None }
    }

    /// One general sentence rule: a cue earlier in the same sentence + a value that looks made up
    /// (or a capitalized plain word directly after a verb like `is`/`ist`/`=`).
    fn in_sentence(
        &self,
        all: &[Word<'a>],
        i: usize,
        end: usize,
        cue: &mut Option<ActiveCue>,
        (in_question, has_postal): (bool, bool),
    ) -> Option<Hit> {
        let word = all[i];
        let core = word.core();
        let prev = i.checked_sub(1).map(|p| all[p].core());
        let next = all.get(i + 1).map(|n| n.core());
        let ctx = [all.get(i + 2).map_or("", |w| w.core()), all.get(i + 3).map_or("", |w| w.core())];
        let cue_here = names::cue_of(core, prev, next, ctx, false, has_postal, self.is_strict());
        if let Some(active) = *cue {
            if names::is_negation(core) {
                *cue = None;
                return None;
            }
            // Cancel if a harmless noun immediately follows ("Password policy 14characters").
            if i == active.cue_word + 1
                && matches!(
                    core.to_lowercase().as_str(),
                    "policy"
                        | "manager"
                        | "managers"
                        | "server"
                        | "vault"
                        | "store"
                        | "reset"
                        | "expiry"
                        | "rotation"
                        | "field"
                        | "prompt"
                        | "size"
                        | "length"
                        | "header"
                        | "count"
                        | "host"
                )
            {
                *cue = None;
                return None;
            }
            // Check if a stronger cue upgrades an earlier weaker one (e.g. "guest wifi passphrase").
            if let Some(newer) = cue_here {
                let rank = |c: Cue| match c {
                    Cue::Password | Cue::Key => 3,
                    Cue::PinCode => 2,
                    Cue::Typo | Cue::GuestWifi | Cue::Door => 1,
                };
                if rank(newer) > rank(active.kind) {
                    *cue = Some(ActiveCue { kind: newer, cue_word: i, ..active });
                    return None;
                }
            }
            if matches!(
                core.to_lowercase().as_str(),
                "is" | "ist" | "es" | "est" | "è" | "lautet" | "=" | "->" | "→" | "=>" | "–" | "-"
            ) {
                if let Some(c) = cue.as_mut() {
                    c.explicit = matches!(
                        core.to_lowercase().as_str(),
                        "is" | "ist" | "es" | "est" | "è" | "lautet" | "="
                    );
                }
                return None;
            }
            if matches!(
                core.to_lowercase().as_str(),
                "to" | "a"
                    | "zu"
                    | "auf"
                    | "for"
                    | "of"
                    | "für"
                    | "voor"
                    | "de"
                    | "del"
                    | "du"
                    | "des"
                    | "di"
                    | "do"
                    | "da"
            ) {
                return None;
            }
            let matches_value = if self.is_strict() {
                let beside = i == active.cue_word + 1;
                let counts =
                    |w| !names::is_numbered(w) || active.kind == Cue::Password && (beside || active.explicit);
                cue_matches_value(&active, word, &all[i + 1..], self.is_strict(), has_postal) && counts(core)
                    // "guest psk Xyabcq"
                    || active.kind == Cue::Password && !all[active.cue_word].text.ends_with([':', '=', '：']) && beside && names::is_mixed(core) && !is_harmless_value(core)
            } else {
                // Care::Plain: only explicit Password with a clearly made-up token right next.
                active.kind == Cue::Password
                    && (i == active.cue_word + 1 || active.explicit)
                    && is_odd(core)
                    && !is_harmless_value(core)
            };
            if matches_value {
                let raw_name = all[active.cue_word].core().trim_end_matches([':', '=', '：']);
                let begins = format!("{} …", clip(raw_name));
                let (to, begins) = self.value_end(all, i, end, false, begins);
                return Some(Hit { from: active.from, to, begins, goes_on: false });
            }
            if says_where(core) || names::directions(core) {
                if let Some(c) = cue.as_mut() {
                    c.only_made_up = true;
                    c.explicit = false;
                }
            } else if let Some(c) = cue.as_mut() {
                c.explicit = false;
            }
        }
        if in_question {
            return None;
        }
        if let Some(kind) = cue_here {
            if !self.is_strict() && kind != Cue::Password {
                return None;
            }
            // What stands before it, as in "guest psk x", stays.
            *cue = Some(ActiveCue { kind, from: word.at, cue_word: i, explicit: false, only_made_up: false });
        }
        None
    }

    /// "admin / x", "root: x" and "login mira:x": somebody's name for signing in, and one word
    /// after it that looks like nothing else.
    fn signs_in(&self, all: &[Word<'a>], i: usize, end: usize) -> Option<Hit> {
        use names::Account::{Field, Verb, Who};
        let whose = names::account(all[i].core())?;
        let ends = all[i].text.ends_with([':', '/', ',', ';', '.']);
        let from = i + usize::from(whose == Verb && !ends && !all.get(i + 1)?.text.starts_with([':', '/']));
        let (name, sign, value, at) = halves(all, from, 0)?;
        let is_name = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_');
        if name.is_empty() || !name.chars().all(is_name) {
            return None;
        }
        // "user: Mira82" has the name there, and "docker login reg/films2" the place of an image.
        let joined = at == from;
        let sure = match whose {
            Who => false,
            Verb if from > i => joined != (sign == ':'),
            Field | Verb => joined || sign == ':',
        };
        let is_secret = |w: &Word| name_of(w.core()).is_some();
        if !names::is_told(value, sure) || sure && all[at + 1..].iter().take(FAR).any(is_secret) {
            return None;
        }
        let begins = format!("{} …", clip(self.text[all[i].at..all[at].end()].split(value).next()?.trim()));
        let (to, begins) = self.value_end(all, at, end, true, begins);
        Some(Hit { from: all[i].at, to, begins, goes_on: false })
    }

    fn is_nothing(&self, value: &str) -> bool {
        is_harmless_value(value)
    }

    /// `define('DB_PASSWORD', 'x')` and `key="ApiKey" value="x"`.
    fn paired(&self, all: &[Word<'a>], i: usize) -> Option<Hit> {
        let word = all[i];
        let mut at = i + 1;
        let mut next = all.get(at)?;
        let secret = |name: &str| name_of(name).is_some_and(|n| n != Name::Weak);
        let (name, value) = if let Some((_, name)) = word.text.split_once("define(") {
            // With a space after the bracket the name is the next word.
            let name = if names::has_words(name) { name } else { next.text };
            if name.as_ptr() == next.text.as_ptr() {
                at += 1;
                next = all.get(at)?;
            }
            (name, next.text)
        } else {
            let name = ["key=", "name="].iter().find_map(|k| word.core().strip_prefix(k))?;
            (name, next.core().strip_prefix("value=").or_else(|| next.text.strip_prefix("value="))?)
        };
        let name = name.trim_matches(is_mark);
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        if !secret(name) || self.is_nothing(value) {
            return None;
        }
        let from = next.end() - (next.text.len() - next.text.find(quote)?) + 1;
        let to = match closes(&next.text[from - next.at..], quote) {
            Some(n) => from + n,
            None => {
                let later = all[at + 1..].iter().take(FAR);
                later.filter_map(|w| Some(w.at + closes(w.text, quote)?)).next()?
            }
        };
        Some(Hit { from, to, begins: format!("{}: …", clip(name)), goes_on: false })
    }

    /// Where a value without quotes ends, that begins with the word at `first`. After a comma it
    /// goes on, up to something that is known for what it is: nobody can tell "a1, b2" from a
    /// password with a comma in it. `one` ends with its word, as in a command.
    fn value_end(
        &self,
        all: &[Word<'a>],
        first: usize,
        end: usize,
        mut one: bool,
        begins: String,
    ) -> (usize, String) {
        let mut at = first;
        let mut more = false;
        while all[at].text.ends_with(SEPARATORS) {
            let Some(next) = all.get(at + 1) else { return (end, tell_more(begins, more, true)) };
            let joined = next.at == all[at].end();
            // A command has no commas between its words, so this is a list.
            one &= joined;
            if is_fact(&all[at + 1..]) {
                // The comma stays with what is before it.
                return (next.at, tell_more(begins, more, false));
            }
            more = true;
            at += 1;
            // Up to the next comma it is one thing.
            while !all[at].text.ends_with(SEPARATORS) && at + 1 < all.len() {
                if one && all[at + 1].at != all[at].end() {
                    return (all[at].end(), tell_more(begins, more, false));
                }
                at += 1;
            }
        }
        if one {
            return (all[at].end(), tell_more(begins, more, false));
        }
        let more = more || at + 1 < all.len();
        (end, tell_more(begins, more, true))
    }

    /// "name: value", "NAME=value" and "a: b: value", in one word or over several.
    fn named(
        &self,
        all: &[Word<'a>],
        since: usize,
        i: usize,
        end: usize,
        cue: Option<ActiveCue>,
        has_postal: bool,
    ) -> Option<Hit> {
        let word = all[i];
        let text = word.text;
        let sign = text.char_indices().find(|(_, c)| matches!(c, ':' | '=' | '：'))?;
        let (at, sign) = (sign.0, sign.1);
        let after = at + sign.len_utf8();
        // "->" and "=>" part a name from its value as well.
        if at > 0 && text.len() > after && sign == ':' && text[after..].starts_with("//") {
            return None;
        }
        let head = text[..at].trim_matches(['"', '\'', '`', '*', '{', '(', '[', '-', '<']);
        let mut from = i;
        let label = if head.is_empty() && i > since { all[i - 1].core() } else { head };
        let setting = self.is_strict() && names::secret_setting(label, sign == '=');
        // A setting still has a value in "Change TEST_PASS: …".
        if !setting
            && sign != '='
            && all[since.max(i.saturating_sub(NEAR))..i].iter().any(|w| names::is_about(w.core()))
        {
            return None;
        }
        let mut name = if setting {
            from -= usize::from(head.is_empty());
            Some(Name::Setting)
        } else {
            name_of(head).filter(|n| *n != Name::Weak || sign == '=')
        };
        // Check cue_of(label) when `name_of` did not match the whole phrase.
        let (cue_word, cue_prev) = if head.is_empty() && i > since {
            (all[i - 1].core(), i.checked_sub(2).and_then(|p| (p >= since).then(|| all[p].core())))
        } else {
            (head, i.checked_sub(1).and_then(|p| (p >= since).then(|| all[p].core())))
        };
        let head_cue = if cue_word.is_empty() {
            None
        } else {
            let ctx = [
                if since < i { all[since].core() } else { "" },
                if since + 1 < i { all[since + 1].core() } else { "" },
            ];
            names::cue_of(cue_word, cue_prev, None, ctx, true, has_postal, self.is_strict())
        };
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
                    let keep_mot = all[from].core().eq_ignore_ascii_case("mot")
                        && all.get(from + 1).is_some_and(|w| w.core().eq_ignore_ascii_case("de"));
                    if keep_mot {
                        break;
                    }
                    let shorter: Vec<&str> =
                        all[from + 1..i].iter().map(|w| clipped(w.text)).chain([clipped(head)]).collect();
                    if name_of(shorter.join(" ").trim_end()) != name {
                        break;
                    }
                    from += 1;
                }
            } else if let Some(kind) = head_cue
                && !all[since.max(i.saturating_sub(NEAR))..i].iter().any(|w| names::is_about(w.core()))
            {
                name = Some(match kind {
                    Cue::Password | Cue::Key => Name::Strong,
                    Cue::Typo | Cue::PinCode | Cue::GuestWifi | Cue::Door => Name::Weak,
                });
                if head.is_empty() && i > since {
                    from = i - 1;
                } else if let Some(c) = cue.filter(|c| c.kind == kind) {
                    from = from.min(c.cue_word);
                }
            }
        } else {
            while from > phrase_from && name_of(clipped(all[from - 1].core())).is_some() {
                from -= 1;
            }
        }
        // "login: admin / x" has it after the name of somebody.
        let lower = head.to_lowercase();
        // "Usuario: soporte / x" and "账号：ops / x". Require both halves and a
        // separator, so an account name or a service number alone stays.
        if self.is_strict() && names::sign_in_label(&lower) {
            let (user_at, skip) = if after == text.len() { (i + 1, 0) } else { (i, after) };
            if let Some((user, '/', value, index)) = halves(all, user_at, skip)
                && !user.is_empty()
                && names::is_told(value, false)
            {
                let (to, begins) = self.value_end(all, index, end, true, format!("{}: …", clip(head)));
                return Some(Hit { from: word.at, to, begins, goes_on: false });
            }
        }
        if self.is_strict()
            && matches!(
                lower.as_str(),
                "login" | "credentials" | "creds" | "zugangsdaten" | "sign-in" | "anmeldung" | "user"
            )
            && let Some(at) = all[i + 1..].iter().take(4).position(|w| is_odd(w.core()))
            && at > 0
            // "user: joe, password: x" says itself which is which.
            && !all[i + 1..i + 1 + at].iter().any(|w| w.text.ends_with([':', '=']))
        {
            let begins = format!("{}: …", clip(head));
            let (to, begins) = self.value_end(all, i + 1 + at, end, false, begins);
            return Some(Hit { from: word.at, to, begins, goes_on: false });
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
        {
            let label: Vec<&str> = all[since.max(i.saturating_sub(3))..i].iter().map(|w| w.core()).collect();
            let value = if inside.is_empty() { rest_words.first().map_or("", |w| w.text) } else { inside };
            if names::leads_to_field(&format!("{} {head}", label.join(" ")), value) {
                return None;
            }
        }
        // `DB_PASS=x` in a command ends with its word, unless a quote goes on.
        let value = inside.trim_start_matches(['>', ' ']).trim_end_matches(SEPARATORS);
        let in_command =
            sign == '=' && i > 0 && !matches!(all[0].text, "export" | "ENV" | "set" | "env" | "-");
        let label = || all[from..i].iter().map(|w| w.core()).chain([head]).collect::<Vec<_>>().join(" ");
        let check_cue = |val: &str, rest: &[Word]| -> bool {
            if names::is_recovery_code(label, val) {
                return true;
            }
            match head_cue.filter(|_| name != Name::Setting) {
                Some(Cue::GuestWifi) => names::is_guest_key(val),
                Some(Cue::Door) => {
                    val.len() >= 4
                        && val.len() <= 8
                        && val.bytes().all(|b| b.is_ascii_digit())
                        && !names::is_year(val)
                }
                Some(Cue::Typo) => self.is_strict() && is_odd(val) && val.chars().any(char::is_alphabetic),
                Some(Cue::PinCode) if has_postal => false,
                _ => self.is_value(val, rest, (name, head), setting, !rest.is_empty()),
            }
        };
        if names::has_words(value)
            || !value.is_empty() && value.chars().any(|c| !matches!(c, '"' | '\'' | '*' | '`'))
        {
            let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
            let closed = quote.is_none_or(|q| closes(&value[1..], q).is_some());
            let own = inside.trim_start_matches(['>', ' ']);
            if !check_cue(own.trim_matches(is_mark), rest_words) && !check_cue(own, rest_words) {
                return None;
            }
            if value.ends_with('\\') && rest_words.is_empty() {
                return Some(Hit { from: start, to: end, begins, goes_on: true });
            }
            // Behind a setting in a command the rest goes on. In any other line nothing after
            // it is trusted.
            let (to, begins) = match (quote, closed) {
                (Some(_), true) => {
                    (word.end() - (text.len() - text.trim_end_matches(SEPARATORS).len()), begins)
                }
                (Some(q), false) => {
                    let to = quoted_end(rest_words, q).unwrap_or(end);
                    (to, tell_more(begins, to == end && rest_words.len() > 1, true))
                }
                // `a=x;b=y` has the next name after the sign, in the same word.
                (None, _) if is_param(value) && !text.ends_with(SEPARATORS) => (word.end(), begins),
                (None, _) => self.value_end(all, i, end, in_command, begins),
            };
            return Some(Hit { from: start, to, begins, goes_on: false });
        }
        // The value is in the words after it.
        let skip = |w: &Word| {
            let is_kind = |k: &str| w.text.eq_ignore_ascii_case(k);
            matches!(w.text, ">" | "=" | ":" | "\"" | "'" | "**")
                || head.eq_ignore_ascii_case("authorization")
                    && ["basic", "bearer", "token"].iter().any(|k| is_kind(k))
        };
        let first = rest_words.iter().take(NEAR).position(|w| !skip(w))?;
        let rest = &rest_words[first..];
        let value = rest.first()?.text;
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
        if !check_cue(value.trim_matches(is_mark), &rest[1..]) && !check_cue(value, &rest[1..]) {
            return None;
        }
        // Where the value ends for sure, the rest of the line stays.
        let own = rest[0];
        let (to, begins) = match quote {
            Some(q) if closes(&value[1..], q).is_some() => {
                (own.end() - (value.len() - value.trim_end_matches(SEPARATORS).len()), begins)
            }
            Some(q) => {
                let to = quoted_end(&rest[1..], q).unwrap_or(end);
                (to, tell_more(begins, to == end && rest.len() > 1, true))
            }
            None => self.value_end(all, i + 1 + first, end, false, begins),
        };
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
        let bare = first.trim_matches(['"', '\'', '`', ',', ';', '，', '；', '(', ')', '*', '.', '}', ']']);
        // In a setting even "secret" or "x" can be the literal value.
        if self.is_strict() && name == Name::Setting {
            return !names::is_reference_value(first);
        }
        if is_harmless_value(first) || is_harmless_value(bare) || says_where(bare) && more {
            return false;
        }
        let comma = first.ends_with(SEPARATORS);
        if self.is_strict() {
            if setting {
                return true;
            }
            if name == Name::Password && names::directions(bare) {
                return false;
            }
            if name == Name::Password
                && let [second] = rest
                && names::hindi_pair(bare, second.core())
            {
                return true;
            }
            // A single word may be a name, or the password itself. Keep sentences and
            // references to a password manager, but take the word when the label is clear.
            if name == Name::Password
                && (!more || comma)
                && !names::is_keeper(bare)
                && !(comma && bare.eq_ignore_ascii_case("safe"))
                && bare.chars().any(char::is_alphabetic)
                && !bare.contains([':', '='])
            {
                return true;
            }
        }
        // A word in a script without capitals and spaces says something, as 金庫の中 does.
        if !bare.chars().any(|c| c.is_ascii_alphanumeric()) && bare.chars().any(names::is_other_script) {
            return false;
        }
        // "password: tulip, VLAN 20": what follows is no more about it.
        let is_ended = bare.chars().count() > 3
            && is_fact(rest)
            && (comma || !rest.first().is_some_and(|w| w.text.contains([':', '='])));
        let parted =
            comma || rest.first().is_some_and(|w| w.text.starts_with(['(', '#', '-', '|', '/', '·']));
        // "password: zebrafinchUplink: Gi1/0/48" has lost a line break after it.
        if name != Name::Weak && names::before_label(first).is_some_and(|v| !is_harmless_value(v)) {
            return true;
        }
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
            Name::Strong | Name::Password if names::is_keeper(bare) => false,
            Name::Strong | Name::Password => {
                is_odd(bare)
                    || quoted
                    // "Password: safe, envelope 3" says where it is.
                    || (!more || is_ended || parted && bare.chars().count() >= 7)
                        && bare.chars().next().is_some_and(|c| c.is_alphabetic() && !c.is_uppercase())
                    || is_ended && comma
                    || !more
                        && bare.chars().any(char::is_lowercase)
                        && bare.chars().skip(1).any(char::is_uppercase)
                        && !bare.contains('-')
                        && !names::is_keeper(bare)
                    || !more && bare.len() >= 3 && bare.chars().all(|c| c.is_ascii_digit())
            }
            // "user: admin, pass: tulip"
            Name::Weak => {
                // In "compass: north" it is the end of another word.
                let at = first_name.as_ptr() as usize - self.text.as_ptr() as usize;
                let is_word = || !self.text[..at].ends_with(char::is_alphanumeric);
                is_odd(bare)
                    || first_name.eq_ignore_ascii_case("pass")
                        && !more
                        && is_word()
                        && names::is_lone(&bare.to_lowercase())
            }
        }
    }

    /// Switch/router config lines (`enable secret 9 $9$x`, `snmp-server community x`).
    fn spoken(&self, all: &[Word<'a>], i: usize, end: usize, config: bool) -> Option<Hit> {
        let core = clipped(all[i].core()).trim_end_matches([':', '=', '-']);
        let lower = core.to_lowercase();
        let before = i.checked_sub(1).map(|b| clipped(all[b].core()).to_lowercase()).unwrap_or_default();
        let first = names::KEYWORDS.contains(&lower.as_str())
            || lower == "key"
            || lower == "community" && before.starts_with("snmp")
            || matches!(lower.as_str(), "md5" | "sha" | "sha1" | "aes" | "priv" | "auth" | "phash" | "2c")
            || lower.contains(['-', '_']) && name_of(&lower).is_some_and(|n| n != Name::Weak);
        if !first || all[i].text.ends_with([',', ';', '.', ':', '=']) {
            return None;
        }
        for (n, word) in all[i + 1..].iter().take(8).enumerate() {
            let label = names::before_label(word.text);
            let core = label.unwrap_or(word.text).trim_matches(is_mark);
            let core = core.trim_start_matches(['-', '–', '→', '/', '>']);
            let own = clipped(core).to_lowercase();
            let is_step = own.is_empty()
                || own.len() == 1 && own.chars().all(|c| c.is_ascii_digit())
                || names::FILL.contains(&own.as_str())
                || word.text.starts_with('(') && word.text.ends_with(')')
                || matches!(own.trim_end_matches(':'), "is" | "ist" | "was" | "=" | "nas" | "128" | "256");
            if is_step {
                continue;
            }
            if word.text.ends_with(':') && label.is_none() || names::KEYWORDS.contains(&own.as_str()) {
                return None;
            }
            if (is_odd(core) || names::is_mixed(core) || n < 6 && !names::is_config_word(&own))
                && !is_harmless_value(core)
            {
                let begins = format!("{} …", clip(all[i].core()));
                let (to, begins) = self.value_end(all, i + 1 + n, end, config, begins);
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
                && (name_of(name).is_some() || matches!(name, "auth" | "sig" | "signature"))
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
                // "API key for weather, free tier" is a sentence.
                && !(mark == ',' && c.contains(" for "))
                && name_of(c).is_some_and(|n| n != Name::Weak)
        }) else {
            continue;
        };
        let rest = || cells.iter().enumerate().filter(|(i, _)| *i != at).map(|(_, c)| *c);
        // A plain word is one where the last column holds it, as "other" stands before it.
        let last = rest().next_back().filter(|c| mark != ',' && names::is_lone(c));
        let is_one = |c: &str| {
            let mut words = c.split_whitespace();
            !says_where(c.split_whitespace().next().unwrap_or_default())
                && (mark != ',' || c.split_whitespace().nth(1).is_none())
                && words.any(is_odd)
        };
        if rest().any(is_one) || last.is_some() {
            return Some(clip(cells[at]));
        }
    }
    None
}

/// Where a value may go on, what follows it goes too, and that is said.
fn tell_more(begins: String, more: bool, all: bool) -> String {
    match (more, all) {
        (false, _) => begins,
        (true, true) => format!("{begins} (and the rest of the line)"),
        (true, false) => format!("{begins} (and what follows it)"),
    }
}

/// The word with the end of a quote, not too far away.
fn quoted_end(words: &[Word], quote: char) -> Option<usize> {
    let ends = words.iter().take(FAR).find(|w| closes(w.text, quote).is_some())?;
    Some(ends.end() - (ends.text.len() - ends.text.trim_end_matches(SEPARATORS).len()))
}

/// Whether what follows a comma is something that is known for what it is: an address, ports, a
/// type, a link, or another name with its value.
fn is_fact(rest: &[Word]) -> bool {
    let Some(first) = rest.first() else { return false };
    let own = first.text.trim_matches(is_mark);
    let last = first.text.ends_with(SEPARATORS) || rest.len() == 1;
    let is_name = |name: &str| {
        name.chars().count() >= 2 && name.chars().all(|c| c.is_alphabetic() || matches!(c, '_' | '-'))
    };
    // An address, with or without its range or port, or that of a card.
    let host = own.split(['/', '%']).next().unwrap_or_default();
    let v4 = host.split(':').next().unwrap_or_default();
    let card = |sign: char| {
        let mut parts = host.split(sign);
        host.len() == 17 && parts.all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit()))
    };
    if v4.parse::<std::net::Ipv4Addr>().is_ok()
        || host.parse::<std::net::Ipv6Addr>().is_ok()
        || card(':')
        || card('-')
        || own.starts_with("http://")
        || own.starts_with("https://")
        || matches!(own, "->" | "→" | "<->" | "to" | "vlan" | "VLAN" | "port" | "ports")
    {
        return true;
    }
    if (own.eq_ignore_ascii_case("rack") || matches!(own, "机柜" | "機櫃"))
        && rest.get(1).is_some_and(|w| w.core().parse::<u32>().is_ok())
    {
        return true;
    }
    // "4x 1G", "24 ports", "443/tcp", "10G"
    let digits = own.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    if digits.len() < own.len()
        && (matches!(
            digits,
            "x" | "×" | "G" | "M" | "Gb" | "GbE" | "GB" | "TB" | "W" | "U" | "/tcp" | "/udp"
        ) || digits.is_empty()
            && rest.get(1).is_some_and(|w| matches!(w.core(), "ports" | "port" | "GB" | "TB" | "U" | "W")))
    {
        return true;
    }
    if let Some((name, value)) = own.split_once(['=', ':']) {
        // `vers=3.0` and "room: attic"
        return is_name(name) && (!value.is_empty() || rest.len() > 1);
    }
    let of = |text: &str| names::TYPES.iter().any(|t| t.eq_ignore_ascii_case(text));
    of(own) && last
        || rest.get(1).is_some_and(|w| {
            of(&format!("{own} {}", w.core())) && (rest.len() == 2 || w.text.ends_with(SEPARATORS))
        })
}

#[derive(Clone, Copy)]
struct ActiveCue {
    kind: Cue,
    from: usize,
    cue_word: usize,
    explicit: bool,
    only_made_up: bool,
}

fn is_cue_word(text: &str, prev: Option<&str>, next: Option<&str>, has_postal: bool, strict: bool) -> bool {
    let head = text.split([':', '=', '：']).next().unwrap_or(text);
    name_of(head).is_some() || names::cue_of(head, prev, next, ["", ""], true, has_postal, strict).is_some()
}

fn cue_matches_value(
    cue: &ActiveCue,
    word: Word<'_>,
    rest: &[Word<'_>],
    strict: bool,
    has_postal: bool,
) -> bool {
    let core = word.core().trim_end_matches(['?', '？', '。', '！']);
    if core.is_empty() || is_harmless_value(core) || names::is_keeper(core) {
        return false;
    }
    let digits_only = !core.is_empty() && core.bytes().all(|b| b.is_ascii_digit());
    match cue.kind {
        Cue::GuestWifi => names::is_guest_key(core),
        Cue::Door => false,
        Cue::Typo => is_odd(core) && core.chars().any(char::is_alphabetic),
        Cue::PinCode => !has_postal && is_odd(core),
        Cue::Key => !digits_only && is_odd(core),
        Cue::Password => {
            if is_odd(core) && !(digits_only && !cue.explicit && names::is_year(core)) {
                return true;
            }
            if strict && cue.explicit && !cue.only_made_up {
                return rest.is_empty()
                    && core.starts_with(char::is_uppercase)
                    && core.chars().all(char::is_alphabetic)
                    && !says_where(core);
            }
            false
        }
    }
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
    } else if option == "-c" && before.iter().any(|w| w.starts_with("snmp")) {
        next_is(|w| !w.is_empty() && !is_harmless_value(w))
    } else if option == "-u" && after("curl") {
        next_is(|w| w.contains(':'))
    } else if option == "-U" {
        next_is(|w| w.contains('%'))
    } else {
        None
    }?;
    Some(Hit::word(all[i].at, to, format!("{} …", &option[..2])))
}

/// A name and what follows it after a colon or a stroke, close together or apart, and the word
/// that the latter ends in.
fn halves<'a>(all: &[Word<'a>], i: usize, skip: usize) -> Option<(&'a str, char, &'a str, usize)> {
    let word = all.get(i)?.text.get(skip..)?.trim_start_matches(is_mark);
    let (name, sign, rest, at) = match word.find([':', '/']) {
        Some(n) => (&word[..n], word[n..].chars().next()?, &word[n + 1..], i),
        None => {
            let next = all.get(i + 1)?.text;
            let sign = next.chars().next().filter(|c| matches!(c, ':' | '/'))?;
            (word, sign, &next[1..], i + 1)
        }
    };
    let (value, at) = if rest.is_empty() { (all.get(at + 1)?.text, at + 1) } else { (rest, at) };
    Some((name.trim_matches(is_mark), sign, value.trim_matches(is_mark), at))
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
                } else if !tag.starts_with('/') && name_of(name).is_some_and(|n| n != Name::Weak) {
                    plain.push_str(name);
                    plain.push('=');
                }
                let reader = Reader::new(text, care);
                let words: Vec<Word> = tag
                    .split_whitespace()
                    .map(|text_of| Word {
                        at: text_of.as_ptr() as usize - text.as_ptr() as usize,
                        text: text_of,
                    })
                    .collect();
                for (n, word) in words.iter().enumerate() {
                    if let Some((cut, begins)) = reader.linked(*word) {
                        found.push(Secret { line, cuts: vec![cut], begins });
                    } else if let Some(hit) = reader.paired(&words, n) {
                        let cut = hit.from..hit.to;
                        found.push(Secret { line, cuts: vec![cut], begins: hit.begins });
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
