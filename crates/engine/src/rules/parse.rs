//! Reading a rule from a sentence: "every camera lives in CCTV", "no guest may
//! reach internal", "at least 2 firewalls".
//!
//! A small fixed grammar. It reads the sentence exactly or not at all; it never
//! guesses. A role or subnet is one word, or several in "quotes"; the name of a type, such as
//! access point, needs none.

use nexmap_model::{CustomRule, DeviceType, Document, RuleKind};

use super::{MAX_MINIMUM, make_rule};
use crate::kinds;

const MAX_LENGTH: usize = 1000;

/// Reads a sentence as a rule. `None` if it is not one. Words take the spelling
/// the design already uses, and "cameras" finds the role "camera".
pub fn parse_rule(document: &Document, sentence: &str) -> Option<CustomRule> {
    if sentence.len() > MAX_LENGTH {
        return None;
    }
    let tokens = tokenise(sentence)?;
    // Forms are tried in order. One that fits but asks for something impossible,
    // such as VLAN 5000, stops the search: a looser form would misread it.
    let forms =
        [naming, naming_order, count, connectivity, no_reach, must_not_reach, isolate, on_vlan, placement];
    let form = forms.into_iter().find_map(|form| form(&mut Words { tokens: &tokens }))??;

    let mut roles: Vec<&str> = document
        .devices
        .iter()
        .filter_map(|d| d.role.as_deref())
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .collect();
    roles.extend(DeviceType::ALL.iter().map(DeviceType::as_str));
    let role = resolve(&form.role, &roles);
    let target = match form.kind {
        RuleKind::Connectivity | RuleKind::Isolation => resolve(&form.target, &roles),
        RuleKind::Placement => {
            let known = document.subnets.iter().flat_map(|s| [s.name.as_deref(), Some(s.cidr.as_str())]);
            known.flatten().find(|name| same(name, &form.target)).map_or(form.target, str::to_owned)
        }
        _ => form.target,
    };
    let complete = !role.trim().is_empty() && (form.kind == RuleKind::Count || !target.trim().is_empty());
    complete.then(|| make_rule(form.kind, &role, &target, form.minimum))
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The design's spelling of a role, also from its plural. Unknown words stay as
/// typed: a rule may name a role before any device has it.
fn resolve(typed: &str, known: &[&str]) -> String {
    let find = |word: &str| known.iter().find(|k| same(k, word)).map(|k| (*k).to_owned());
    let without = |ending: &str| {
        let cut = typed.len().checked_sub(ending.len())?;
        typed.get(cut..)?.eq_ignore_ascii_case(ending).then(|| find(&typed[..cut])).flatten()
    };
    find(typed)
        .or_else(|| without("es"))
        .or_else(|| without("s"))
        .or_else(|| kinds::singular(typed))
        .unwrap_or_else(|| typed.to_owned())
}

struct Form {
    kind: RuleKind,
    role: String,
    target: String,
    minimum: usize,
}

/// `None`: not this form. `Some(None)`: this form, but impossible.
type Parsed = Option<Option<Form>>;

fn form(kind: RuleKind, role: String, target: String) -> Parsed {
    Some(Some(Form { kind, role, target, minimum: 0 }))
}

fn form_with_minimum(kind: RuleKind, role: String, target: String, minimum: usize) -> Parsed {
    Some((1..=MAX_MINIMUM).contains(&minimum).then_some(Form { kind, role, target, minimum }))
}

#[derive(Debug)]
enum Token {
    Word(String),
    Quoted(String),
    AtLeast,
}

fn tokenise(sentence: &str) -> Option<Vec<Token>> {
    let mut rest = sentence.trim().trim_end_matches(['.', '!']).trim_end();
    let mut tokens = Vec::new();
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('"') {
            let (quoted, after) = after.split_once('"')?;
            tokens.push(Token::Quoted(quoted.trim().to_owned()));
            rest = after.trim_start();
            continue;
        }
        if let Some(after) = rest.strip_prefix('≥').or_else(|| rest.strip_prefix(">=")) {
            tokens.push(Token::AtLeast);
            rest = after.trim_start();
            continue;
        }
        let end = rest.find(|c: char| c.is_whitespace() || c == '"').unwrap_or(rest.len());
        tokens.push(Token::Word(rest[..end].replace('’', "'")));
        rest = rest[end..].trim_start();
    }
    Some(tokens)
}

/// Reads tokens from the front. Each method that returns false or `None` leaves
/// the position alone.
struct Words<'t> {
    tokens: &'t [Token],
}

impl Words<'_> {
    /// Takes the next word if it is one of these.
    fn take(&mut self, options: &[&str]) -> bool {
        match self.tokens {
            [Token::Word(word), rest @ ..] if options.iter().any(|o| word.eq_ignore_ascii_case(o)) => {
                self.tokens = rest;
                true
            }
            _ => false,
        }
    }

    fn at_least(&mut self) -> bool {
        match self.tokens {
            [Token::AtLeast, rest @ ..] => {
                self.tokens = rest;
                true
            }
            [Token::Word(at), Token::Word(least), rest @ ..]
                if at.eq_ignore_ascii_case("at") && least.eq_ignore_ascii_case("least") =>
            {
                self.tokens = rest;
                true
            }
            _ => false,
        }
    }

    /// A word made of ordinary characters and `extra`, or anything in quotes.
    fn text(&mut self, extra: &[char]) -> Option<String> {
        let sound = |c: char| c.is_alphanumeric() || "_./:-".contains(c) || extra.contains(&c);
        let (first, rest) = self.tokens.split_first()?;
        let text = match first {
            Token::Quoted(text) => text,
            Token::Word(word) if word.chars().all(sound) => word,
            _ => return None,
        };
        self.tokens = rest;
        Some(text.clone())
    }

    fn term(&mut self) -> Option<String> {
        self.text(&[])
    }

    /// A role, with a general noun after it dropped: "guest devices".
    fn role(&mut self) -> Option<String> {
        let role = self.kind().or_else(|| self.term())?;
        self.take(&["device", "devices", "node", "nodes", "boxes", "unit", "units"]);
        Some(role)
    }

    /// The name of a type in several words, the longest that fits: "access points".
    fn kind(&mut self) -> Option<String> {
        const LONGEST: usize = 4;
        let words: Vec<&str> = self
            .tokens
            .iter()
            .take(LONGEST)
            .map_while(|token| if let Token::Word(word) = token { Some(word.as_str()) } else { None })
            .collect();
        let (length, name) = (2..=words.len())
            .rev()
            .map(|length| (length, words[..length].join(" ")))
            .find(|(_, name)| kinds::singular(name).is_some())?;
        self.tokens = &self.tokens[length..];
        Some(name)
    }

    fn number(&mut self) -> Option<usize> {
        let [Token::Word(word), rest @ ..] = self.tokens else { return None };
        if !word.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        self.tokens = rest;
        // Too many digits to hold is certainly too many devices.
        Some(word.parse().unwrap_or(usize::MAX))
    }

    fn every(&mut self) -> bool {
        self.take(&["every", "each", "all"])
    }

    fn end(&self) -> Option<()> {
        self.tokens.is_empty().then_some(())
    }
}

/// `every firewall is named FW-#`, `firewalls named like FW-#`
fn naming(words: &mut Words) -> Parsed {
    words.every();
    let role = words.role()?;
    if !words.take(&["is", "are"]) && words.take(&["must", "should"]) {
        words.take(&["be"]).then_some(())?;
    }
    words.take(&["named"]).then_some(())?;
    words.take(&["like"]);
    let template = words.text(&['#', '*'])?;
    words.end()?;
    form(RuleKind::Naming, role, template)
}

/// `name every firewall FW-#`
fn naming_order(words: &mut Words) -> Parsed {
    words.take(&["name"]).then_some(())?;
    words.every();
    let role = words.role()?;
    words.take(&["like"]);
    let template = words.text(&['#', '*'])?;
    words.end()?;
    form(RuleKind::Naming, role, template)
}

/// `at least 2 firewalls`, `we need at least 2 core`, `there must be ≥2 core`
fn count(words: &mut Words) -> Parsed {
    if words.take(&["there"]) {
        if words.take(&["must", "should"]) {
            words.take(&["be"]).then_some(())?;
        } else {
            words.take(&["exist", "exists"]).then_some(())?;
        }
    } else {
        words.take(&["we"]);
        words.take(&["need", "require", "want", "keep", "have"]);
    }
    words.at_least().then_some(())?;
    let minimum = words.number()?;
    let role = words.role()?;
    words.end()?;
    form_with_minimum(RuleKind::Count, role, String::new(), minimum)
}

/// `every access connects to at least 2 core`
fn connectivity(words: &mut Words) -> Parsed {
    words.every().then_some(())?;
    let role = words.role()?;
    words.take(&["connect", "connects", "link", "links", "uplink", "uplinks"]).then_some(())?;
    words.take(&["to"]);
    words.at_least();
    let minimum = words.number()?;
    let target = words.role()?;
    words.end()?;
    form_with_minimum(RuleKind::Connectivity, role, target, minimum)
}

/// `no guest may reach internal`
fn no_reach(words: &mut Words) -> Parsed {
    words.take(&["no"]).then_some(())?;
    let role = words.role()?;
    words.take(&["may", "can", "should", "shall", "must"]).then_some(())?;
    reach(words, role)
}

/// `guests must not reach internal`
fn must_not_reach(words: &mut Words) -> Parsed {
    let role = words.role()?;
    if !words.take(&["cannot", "can't", "mustn't", "shouldn't"]) {
        words.take(&["may", "can", "should", "must", "shall"]).then_some(())?;
        words.take(&["not", "never"]).then_some(())?;
    }
    reach(words, role)
}

fn reach(words: &mut Words, role: String) -> Parsed {
    words.take(&["reach"]).then_some(())?;
    let target = words.role()?;
    words.end()?;
    form(RuleKind::Isolation, role, target)
}

/// `isolate guest from internal`
fn isolate(words: &mut Words) -> Parsed {
    words.take(&["isolate"]).then_some(())?;
    let role = words.role()?;
    words.take(&["from"]).then_some(())?;
    let target = words.role()?;
    words.end()?;
    form(RuleKind::Isolation, role, target)
}

/// `every camera is on VLAN 20`, `cameras on vlan20`
fn on_vlan(words: &mut Words) -> Parsed {
    words.every();
    let role = words.role()?;
    words.take(&[
        "live", "lives", "belong", "belongs", "sit", "sits", "is", "are", "go", "goes", "stay", "stays",
    ]);
    words.take(&["in", "on"]).then_some(())?;
    words.take(&["the"]);
    let number = if words.take(&["vlan"]) {
        let [Token::Word(number)] = words.tokens else { return None };
        number.strip_prefix('-').unwrap_or(number).to_owned()
    } else {
        let [Token::Word(word)] = words.tokens else { return None };
        let number = word.get(..4).filter(|start| start.eq_ignore_ascii_case("vlan")).map(|_| &word[4..])?;
        number.strip_prefix('-').unwrap_or(number).to_owned()
    };
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let vlan: Option<u16> = number.parse().ok().filter(|vlan| (1..=4094).contains(vlan));
    Some(vlan.map(|vlan| Form {
        kind: RuleKind::Placement,
        role,
        target: format!("VLAN {vlan}"),
        minimum: 0,
    }))
}

/// `every camera lives in CCTV`, `all cameras in subnet 10.20.0.0/24`
fn placement(words: &mut Words) -> Parsed {
    words.every().then_some(())?;
    let role = words.role()?;
    words.take(&["live", "lives", "belong", "belongs", "sit", "sits", "is", "are"]);
    words.take(&["in"]).then_some(())?;
    // "in subnet" alone would name a subnet called "subnet".
    if words.tokens.len() > 1 {
        words.take(&["subnet", "the"]);
    }
    let target = words.term()?;
    words.take(&["subnet"]);
    words.end()?;
    form(RuleKind::Placement, role, target)
}
