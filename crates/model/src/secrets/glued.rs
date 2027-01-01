//! Words that announce a secret and stand glued to the end of another word: "Old onepw: x" and
//! "Sparesnmp-server community x RO". Such lines come about where a line break got lost.

use std::sync::LazyLock;

use super::names::{self, ABROAD, JOINED, KEYS, KEYWORDS, PASSWORD, is_keeper, is_shape};

/// Where in a word something begins that may announce a secret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Joint {
    pub at: usize,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// A name or a command: "onepw: x".
    Name,
    /// The first word of a line of a configuration: "Spareenable secret x".
    Config,
    /// "Rack 4key 7 x"
    Key,
    /// It says by its form what it is: "oneghp_x".
    Shape,
}

/// So far into a word it is looked for, and so many are tried in one. What is longer is no word.
const DEEP: usize = 200;
const TRIES: usize = 6;

/// Words that people say, by what they end in. The end announces nothing in them.
const SAID: &[(&str, &[&str])] = &[
    (
        "pass",
        &[
            "bypass",
            "compass",
            "encompass",
            "overpass",
            "surpass",
            "trespass",
            "underpass",
            "impass",
            "lowpass",
            "highpass",
            "bandpass",
            "allpass",
            "multipass",
            "eurail-pass",
            "skipass",
            "buspass",
            "keepass",
            "lastpass",
            "enpass",
            "nordpass",
            "reisepass",
            "gebirgspass",
            "repass",
            "outpass",
            "gatepass",
            "firstpass",
        ],
    ),
    (
        "pin",
        &[
            "spin",
            "backspin",
            "topspin",
            "tailspin",
            "sidespin",
            "hairpin",
            "linchpin",
            "lynchpin",
            "kingpin",
            "underpin",
            "pushpin",
            "tenpin",
            "ninepin",
            "tiepin",
            "crankpin",
            "clothespin",
            "stickpin",
            "respin",
            "unpin",
            "repin",
            "multipin",
            "singlepin",
            "chopin",
            "turpin",
            "crispin",
            "terrapin",
            "wrestpin",
            "kelpin",
            "pippin",
            "lapin",
            "gratin",
            "dowelpin",
        ],
    ),
    (
        "key",
        &[
            "monkey", "donkey", "turkey", "hockey", "jockey", "whiskey", "turnkey", "passkey", "hotkey",
            "lackey", "mickey", "dickey", "rickey", "smokey", "hokey", "pokey", "flunkey", "latchkey",
            "yubikey", "softkey", "nitrokey", "keykey", "stokey", "darkey", "shakey", "crikey", "cokey",
            "hickey", "buckey", "stuckey", "starkey", "sharkey", "blakey", "oakey", "dankey",
        ],
    ),
    ("clave", &["enclave", "conclave", "autoclave", "exclave", "laclave"]),
    ("senha", &["resenha", "desenha", "ordenha"]),
    ("phrase", &["paraphrase", "rephrase", "catchphrase", "holophrase"]),
    ("token", &["betoken", "foretoken"]),
    ("bearer", &["forbearer", "forebearer", "pallbearer", "overbearer", "standardbearer"]),
    ("secret", &["topsecret", "nosecret"]),
    ("community", &["intercommunity", "intracommunity"]),
    ("root", &["beetroot", "uproot", "taproot", "arrowroot", "bitroot", "chroot", "orrisroot"]),
    ("enable", &["reenable", "wakeable", "tenable"]),
    ("ntp", &["sntp"]),
];
/// How "draws" and "laws" end. After a figure, a sign, or in capitals after small letters it counts.
const SHORT: &str = "aws";
/// Further names of one word.
const MORE: &[&str] = &["pass", "pin", "luks", "snmp", "wpa", "community", "authorization", "schlüssel"];
/// First words of a line of a configuration that nobody has at the end of a word. "user", "set",
/// "line", "ip" and "no" are none: "superuser", "reset", "online", "ship" and "casino" end in them.
const CONFIG: &[&str] = &[
    "enable",
    "username",
    "snmp-server",
    "snmp-agent",
    "neighbor",
    "vtp",
    "crypto",
    "radius-server",
    "tacacs-server",
    "tacacs",
    "ntp",
    "standby",
    "local-user",
    "ikev1",
];
const ACCOUNTS: &[&str] = &[
    "admin",
    "administrator",
    "administrador",
    "administrateur",
    "amministratore",
    "beheerder",
    "root",
    "username",
    "benutzername",
    "login",
    "log-in",
    "sign-in",
    "signin",
];

/// How long the start of a text is that is this word, whatever its capitals are.
fn starts(text: &str, word: &str) -> Option<usize> {
    if word.is_ascii() {
        let own = text.as_bytes().get(..word.len())?;
        return own.eq_ignore_ascii_case(word.as_bytes()).then_some(word.len());
    }
    let mut left = word.chars();
    let mut next = left.next();
    for (at, c) in text.char_indices() {
        for c in c.to_lowercase() {
            match next {
                None => return Some(at),
                // The last letter of a Greek word has a form of its own.
                Some(own) if own == c || (own, c) == ('ς', 'σ') => next = left.next(),
                Some(_) => return None,
            }
        }
    }
    next.is_none().then_some(text.len())
}

/// How a word of the lists is looked for.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Whole,
    /// One of several words, or of a script without spaces.
    Abroad,
    /// With "key" or "community" after it.
    With(&'static str),
    Config,
    Key,
}

type Known = (&'static str, Way);

/// All of them, by their first letters. Few words of a text have any, and there are many words.
static KNOWN: LazyLock<[Vec<Known>; 27]> = LazyLock::new(|| {
    let mut out = [const { Vec::new() }; 27];
    let mut add = |word: &'static str, way: Way| out[letter(word)].push((word, way));
    CONFIG.iter().for_each(|w| add(w, Way::Config));
    [PASSWORD, JOINED, KEYWORDS, MORE, ACCOUNTS].into_iter().flatten().for_each(|w| add(w, Way::Whole));
    ABROAD.iter().for_each(|w| add(w, Way::Abroad));
    KEYS.iter().chain(&["wi-fi", "pre-shared"]).for_each(|w| add(w, Way::With("key")));
    add("snmp", Way::With("community"));
    add("key", Way::Key);
    out
});

fn letter(text: &str) -> usize {
    match text.bytes().next().map(|c| c.to_ascii_lowercase()) {
        Some(c @ b'a'..=b'z') => usize::from(c - b'a'),
        _ => 26,
    }
}

/// Whether a word is over here: figures may follow it, as in `password2`, and no letters.
fn is_over(rest: &str) -> bool {
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    rest.chars().next().is_none_or(|c| !c.is_alphanumeric() && !matches!(c, '-' | '_' | '.' | '/'))
        || rest.starts_with("->")
        || matches!(rest, "-" | "." | "/")
}

/// Where in this word another one begins that announces a secret, in order. `rest` is the line
/// from the start of the word.
pub(super) fn joints(word: &str, rest: &str) -> Vec<Joint> {
    let mut out = Vec::new();
    if word.len() < 3 || is_keeper(word.trim_start_matches(|c: char| !c.is_alphanumeric())) {
        return out;
    }
    // "wifi key: x" is known by both of its words, and not as "fi key".
    if KEYS.iter().any(|w| w.eq_ignore_ascii_case(word)) {
        return out;
    }
    let mut before = None;
    for (at, c) in word.char_indices().take_while(|(at, _)| *at < DEEP) {
        let last = before.replace(c);
        let Some(last) = last else { continue };
        // After a stroke or a space it is a word by itself, and the search knows those.
        if last.is_whitespace()
            || matches!(last, '-' | '_' | '/' | '\\' | '@' | '$')
            || !c.is_alphanumeric() && c != '$'
        {
            continue;
        }
        if let Some(kind) = begins(&word[..at], last, &word[at..], &rest[at..]) {
            out.push(Joint { at, kind });
            if out.len() == TRIES {
                break;
            }
        }
    }
    out
}

/// What begins at the start of `own`, the rest of a word, and of `rest`, that of its line.
fn begins(before: &str, last: char, own: &str, rest: &str) -> Option<Kind> {
    // Its first letter, or that of the word before, says that these are two.
    let first = own.chars().next()?;
    let parted = !last.is_alphabetic()
        || last.is_lowercase() && first.is_uppercase()
        || names::is_other_script(first) != names::is_other_script(last);
    let is_said = |word: &str, len: usize| {
        if word == SHORT {
            return !parted;
        }
        let Some((_, all)) = SAID.iter().find(|(end, _)| *end == word) else { return false };
        // The word that ends here, by its letters.
        let from = before
            .rfind(|c: char| !c.is_alphabetic())
            .map_or(0, |at| at + before[at..].chars().next().map_or(1, char::len_utf8));
        let whole = format!("{}{}", &before[from..], &own[..len]).to_lowercase();
        // "8pin" is a plug.
        all.iter().any(|w| whole == *w || whole.ends_with("spin") && word == "pin")
            || word == "pin" && last.is_ascii_digit()
    };
    let has = |(word, way): &Known| {
        let Some(len) = starts(rest, word) else { return false };
        let is_end = own.len() == len;
        match way {
            Way::Abroad => is_over(&rest[len..]),
            Way::Whole => own.len() >= len && is_over(&own[len..]) && !is_said(word, len),
            Way::With(next) => {
                let after = rest[len..].trim_start_matches([' ', '-', '_']);
                after.len() < rest.len() - len
                    && starts(after, next).is_some_and(|len| is_over(&after[len..]))
                    && !is_said(word, len)
            }
            Way::Config => {
                let line = || rest.chars().take(200).collect::<String>().to_lowercase();
                let is_one = |line: String| names::is_config(&line) && names::may_announce(&line);
                is_end && !is_said(word, len) && is_one(line())
            }
            // A figure for how it is written, and what nobody says.
            Way::Key => {
                let mut next = rest[len..].split_whitespace();
                let is_kind = |w: &str| w.len() == 1 && w.bytes().all(|c| c.is_ascii_digit());
                is_end
                    && !is_said(word, len)
                    && next.next().is_some_and(is_kind)
                    && next.next().is_some_and(|w| names::is_odd(w) && w.len() >= 6)
            }
        }
    };
    let second = own.as_bytes().get(1).map(u8::to_ascii_lowercase);
    let may = |(word, _): &&Known| first.len_utf8() > 1 || word.as_bytes().get(1).copied() == second;
    if let Some((_, way)) = KNOWN[letter(own)].iter().filter(may).find(|known| has(known)) {
        return Some(match way {
            Way::Config => Kind::Config,
            Way::Key => Kind::Key,
            _ => Kind::Name,
        });
    }
    // "sk-" is how "desk-" and "disk-" end.
    let is_new = !last.is_ascii_digit() || !first.is_ascii_digit();
    let may = own.len() >= 12 && is_new && matches!(first, '$' | '0'..='9' | 'A'..='Z' | 'a'..='z');
    (may && !own.starts_with("sk-") && is_shape(own.trim_end_matches(super::is_mark)).is_some())
        .then_some(Kind::Shape)
}
