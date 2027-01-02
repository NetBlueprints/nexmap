//! Reading a pasted list of parts, such as a quote or an order, and planning
//! where each unit goes. Lines that name nothing we know are reported, never
//! guessed at.

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use nexmap_engine::kinds::{named_look, singular};
use nexmap_model::{Device, DeviceType, Document, Id};
use regex::Regex;

use self::cells::{Columns, Row, Told};
use crate::{
    catalogue::{GEAR, Gear, gear},
    gear::{Feed, Names, Side, Width, has_word, home_layer, is_pdu, is_rack_ups, plural},
    models::{Model, find_model},
    placement::{Fixing, Slot, Space, feed_for, next_strip_feed},
};

mod cells;
mod fitting;
mod unused;

/// The most of one line that is mounted, so a stray "1000x" cannot flood a rack.
pub const MAX_QUANTITY: usize = 100;
/// The longest list read, in lines and in bytes.
pub const MAX_LINES: usize = 2_000;
pub const MAX_BYTES: usize = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ListError {
    #[error("This list is over 1 MB. Paste only the part with the gear in it.")]
    TooBig,
    #[error("This list has more than {MAX_LINES} lines. Split it and paste it in parts.")]
    TooManyLines,
}

/// A strip's rating as written, such as "30A 208V 3-phase".
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rating {
    pub amps: f64,
    pub volts: f64,
    pub phases: u8,
}

/// One line of the list.
#[derive(Clone, Debug)]
pub struct Line {
    /// Counting from 1 in the pasted text.
    pub number: usize,
    pub text: String,
    pub quantity: usize,
    /// How many the line says. More than [`MAX_QUANTITY`] are never mounted.
    pub asked: usize,
    /// What the line says that nothing was made of, such as "spare" or a second number.
    pub unused: Vec<String>,
    /// `None` when the line names nothing that mounts in a rack.
    pub gear: Option<&'static Gear>,
    /// It is the nearest there is: the line asks for other ports, PoE or another size.
    pub is_guess: bool,
    /// The particular model, when the line names one we have figures for.
    pub model: Option<&'static Model>,
    pub span: i32,
    /// What to show: the line's own words for a model, otherwise the kind of gear.
    pub label: String,
    pub rating: Option<Rating>,
    /// What a UPS supplies, in watts. A figure in VA is not this.
    pub output_watts: Option<f64>,
    uncertain_watts: bool,
}

impl Line {
    /// What a person should know of how the line was read.
    pub fn remark(&self) -> Option<String> {
        let most = (self.asked > self.quantity)
            .then(|| format!("The list says {}, and {MAX_QUANTITY} is the most", self.asked));
        let unused = (!self.unused.is_empty()).then(|| format!("Not used: {}", self.unused.join(", ")));
        let guess = self.is_guess.then(|| "A guess: the nearest in the library".to_owned());
        let all: Vec<String> = most.into_iter().chain(guess).chain(unused).collect();
        (!all.is_empty()).then(|| all.join(". "))
    }
}

macro_rules! patterns {
    ($($name:ident = $pattern:literal;)*) => {$(
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pattern).expect("the pattern is valid"));
    )*};
}
patterns! {
    HEADER = r"(?i)^(qty|quantity|item|description|part)\b.*\b(description|model|part|qty|quantity|item)\b";
    CELL = r"^(\d{1,4}) *(?:\t\s*(\S.*)|,\s*([A-Za-z].*))$";
    TIMES = r"(?i)^(?:qty[:\s]*)?(\d{1,4})\s*(?:x|×|pcs?\.?|units?|ea\.?)\s+(.+)$";
    QTY = r"(?i)^qty[:\s]*(\d{1,4})\s+(.+)$";
    DASH = r"^(\d{1,4})\s*[-:]\s+(.+)$";
    PARENS = r"^\((\d{1,4})\)\s*(.+)$";
    BARE = r"(?i)^(\d{1,3})\s+([a-z][a-z]*)(.*)$";
    LEADING_COUNT = r#"(?i)^(\d{1,3})\s+(\d+(?:\.\d+)?(?:\s*-\s*[a-z]|[a-z"]|\s+(?:port|ports|u|ru|g|gb|gbe|gige|gbps|gbit|a|amp|amps|v|volt|volts|vac|vdc|va|kva|w|kw|bay|bays|disk|disks|drive|drives|outlet|outlets|socket|sockets|way|ways|channel|channels|ch|phase|phases|ph)\b).*)$"#;
    THOUSANDS_MEASURE = r"(?i)^\d{3}(?:\s+\d{3})*\s*(?:k?va|k?w(?:atts?)?)\b";
    COMMA_TAIL = r"(?i)^(.*[a-z].*?)\s*,\s*(\d{1,2})\s*$";
    TAIL = r"(?i)^(.+?)\s+(?:[x×]\s*(\d{1,4})|\((\d{1,4})\)|qty[:\s]*(\d{1,4}))\s*$";
    COLON_TAIL = r"(?i)^(.*[a-z].*?)\s*:\s*(\d{1,2})$";
    BEFORE = r"^(?:\((\d{1,4})\)\s*|(?:qty[:\s]*)?(\d{1,4})(?:\s*(?:x|pcs?\.?|units?|ea\.?)\s+|\s*[-:]\s+|\s*[,;]\s*|\s+))$";
    AFTER = r"^(?:\s*[,;:]\s*(\d{1,4})|\s+(?:x\s*(\d{1,4})|\((\d{1,4})\)|qty[:\s]*(\d{1,4})))$";
    PORTS = r"(?i)(\d{1,3})\s*-?\s*(?:ports?\b|p\b)";
    HEIGHT = r"(?i)\b(\d{1,2})\s*r?u\b";
    AMPS = r"(?i)\b(\d{1,3}(?:\.\d)?)\s*a(?:mps?)?\b";
    VOLTS = r"(?i)\b(\d{2,3})\s*v(?:olts?|ac)?\b";
    THREE_PHASE = r"(?i)\b(?:3|three)[\s-]*(?:phase|ph)\b";
    WATTS = r"(?i)(\d{1,3}(?:[ ,.]\d{3})+|\d+(?:[.,]\d+)?)\s*(k(?:ilo)?)?w(?:atts?)?\b";
    WATT_MENTION = r"(?i)(?:(?:[~<>±]\s*)?\d+(?:[.,-]\d+| \d{3})*[.,~<>±-]*|\?)\s*(?:k(?:ilo)?)?w(?:atts?)?\b";
    RANGE_BEFORE = r"(?i)(?:\d\s*(?:[-–—]|to)\s*|\b(?:approx\.?|about|ca\.?)\s*)$";
    MANAGER = r"(cable|wire)\s*(manag|mgr|mgmt|organi[sz])";
    LEADS = r"\b(patch|power|network|ethernet|fib(er|re)|cat\s*\d\w?|dac)\b.*\b(cords?|cables?|leads?|jumpers?)\b";
    EXTRAS = r"\brails\b|\brail\s*kit|\bbrackets?\b|\blicen[cs]es?\b|\bwarranty\b|\btransceivers?\b|\bcables?\b|\bcords?\b";
    // A server rack is no server, and the licence of a router no router.
    NO_GEAR = r"\b(racks?|cabinets?|rooms?|licen[cs]es?|warranty|subscriptions?)$";
    FIBRE = r"fib(er|re)|\blc\b|\bsc\b|\bmpo\b";
}

/// Whether a number behind this item may well say its ports, outlets, channels or bays, as in
/// "Patch panel, 24". Behind "1U server" or "24-port switch" it says how many.
fn may_be_ports(item: &str) -> bool {
    let lower = item.to_lowercase();
    let gear = find_model(item).and_then(|m| gear(m.gear)).or_else(|| kind_of(&lower).and_then(gear));
    let has_many =
        |g: &Gear| g.ports >= 8 || matches!(g.key, "kvm" | "recorder" | "recorder-1u" | "storage" | "nas-1u");
    !PORTS.is_match(item) && gear.is_none_or(has_many)
}

/// Splits "2x", "(2)", "qty 2", "2 pcs", "x2" and the like from the rest.
fn split_quantity(line: &str) -> (usize, &str) {
    let number = |text: Option<regex::Match>| text.and_then(|m| m.as_str().parse().ok()).unwrap_or(1);
    for pattern in [&TIMES, &QTY, &DASH, &PARENS] {
        if let Some(found) = pattern.captures(line) {
            return (number(found.get(1)), found.get(2).map_or("", |m| m.as_str()));
        }
    }
    if let Some(found) = BARE.captures(line) {
        // "24 port switch", "16 A PDU" and "3 kVA UPS" describe the item instead.
        const UNITS: [&str; 37] = [
            "bay", "bays", "port", "ports", "u", "ru", "slot", "slots", "g", "gb", "gbps", "gbe", "gige",
            "gbit", "mb", "mbps", "tb", "pb", "va", "kva", "w", "kw", "wh", "kwh", "a", "amp", "amps", "v",
            "volt", "volts", "vac", "vdc", "phase", "phases", "ph", "hz", "inch",
        ];
        // Parts of a single unit are not a quantity of units.
        const ALWAYS_PART: [&str; 9] =
            ["outlet", "outlets", "socket", "sockets", "way", "ways", "channel", "channels", "ch"];
        // "12 disk rackmount NAS" is one unit, while "3 disk shelves" are three.
        const PARTS: [&str; 4] = ["disk", "disks", "drive", "drives"];
        const WHOLE: [&str; 12] = [
            "nas",
            "san",
            "server",
            "array",
            "storage",
            "enclosure",
            "jbod",
            "nvr",
            "dvr",
            "recorder",
            "pdu",
            "appliance",
        ];
        let word = found.get(2).map_or("", |m| m.as_str());
        let tail = found.get(3).map_or("", |m| m.as_str());
        let is = |all: &[&str], word: &str| all.iter().any(|w| w.eq_ignore_ascii_case(word));
        let has_shelf = tail
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w.eq_ignore_ascii_case("shelf") || w.eq_ignore_ascii_case("shelves"));
        let is_part_of_whole = !has_shelf
            && is(&PARTS, word)
            && tail.split(|c: char| !c.is_alphanumeric()).any(|w| is(&WHOLE, w));
        if !is(&UNITS, word) && !is(&ALWAYS_PART, word) && !is_part_of_whole {
            let start = found.get(2).map_or(0, |m| m.start());
            return (number(found.get(1)), &line[start..]);
        }
    }
    if let Some(found) = LEADING_COUNT.captures(line) {
        let rest = found.get(2).map_or("", |m| m.as_str());
        if !THOUSANDS_MEASURE.is_match(rest) {
            return (number(found.get(1)), rest);
        }
    }
    let tail = |pattern: &Regex| {
        let found = pattern.captures(line)?;
        let count = number(found.get(2));
        let item = found.get(1).map_or("", |m| m.as_str());
        let is_ports = [8, 12, 16, 24, 32, 48].contains(&count) && may_be_ports(item);
        (!is_ports).then_some((count, item))
    };
    if let Some(found) = tail(&COMMA_TAIL) {
        return found;
    }
    if let Some(found) = TAIL.captures(line) {
        let count = found.get(2).or(found.get(3)).or(found.get(4));
        return (number(count), found.get(1).map_or("", |m| m.as_str()));
    }
    tail(&COLON_TAIL).unwrap_or((1, line))
}

/// Cords, rail kits, licences and optics: listed beside the gear, but they take
/// no space. "Rail kit for R750" is one, and "R750 with rail kit" is not.
fn is_extra(text: &str) -> bool {
    if let Some(at) = text.find(" for ") {
        let head = &text[..at];
        if EXTRAS.is_match(head) && !MANAGER.is_match(head) {
            return true;
        }
    }
    let gear = has_word(text, "panel") || has_word(text, "with") || MANAGER.is_match(text);
    !gear && (LEADS.is_match(text) || !text.contains(" for ") && NO_GEAR.is_match(text))
}

/// In small letters, and however its times signs are typed.
fn plain(text: &str) -> String {
    text.to_lowercase().replace('×', "x")
}

/// The gear that an item of a list stands for, by its name in the catalogue, a model or the words
/// in it. Imports ask here as well, so that a list says the same whichever way it comes in.
pub fn gear_named(item: &str) -> Option<&'static Gear> {
    Read::line(item.trim()).finish(1, item).gear
}

/// The gear that words describe. The name of a type, such as "NTP" or "cellular router", is that
/// type wherever the catalogue has one of it, and not what a word in it says.
fn by_words(text: &str) -> Option<&'static Gear> {
    let by_kind = kind_of(text).and_then(gear);
    let named = singular(text).and_then(|one| named_look(&one));
    let Some((kind, look)) = named.filter(|(kind, look)| *kind != DeviceType::Generic || look.is_some())
    else {
        return by_kind;
    };
    let is_it = |g: &&Gear| *g.device_type == kind && (look.is_none() || g.look == look.map(|l| l.key));
    by_kind.filter(|g| *g.device_type == kind).or_else(|| GEAR.iter().find(is_it)).or(by_kind)
}

/// The library's own names, as they are compared.
static NAMES: LazyLock<Vec<(String, &Gear)>> =
    LazyLock::new(|| GEAR.iter().map(|g| (plain(g.label), g)).collect());

/// Gear by the library's own name, and how many. A number that is part of a name, as in
/// "Patch panel (48)", is never a quantity.
fn by_name(line: &str) -> Option<(usize, &'static Gear)> {
    let line = plain(line);
    let number = |pattern: &Regex, text: &str| {
        let found = pattern.captures(text)?;
        found.iter().skip(1).flatten().next()?.as_str().parse().ok()
    };
    let alone = NAMES.iter().find(|(name, _)| line == *name).map(|(_, gear)| (1, *gear));
    alone.or_else(|| {
        NAMES.iter().find_map(|(name, gear)| {
            let before = line.strip_suffix(name).and_then(|rest| number(&BEFORE, rest));
            // "Patch panel (48) 2" is two of them, and "Router 2" may well be the second one.
            let after = |rest: &str| {
                let bare = || rest.strip_prefix(' ')?.trim().parse().ok().filter(|_| name.ends_with(')'));
                number(&AFTER, rest).or_else(bare)
            };
            let quantity = before.or_else(|| after(line.strip_prefix(name)?));
            Some((quantity?, *gear))
        })
    })
}

/// The kind of gear a line describes. `text` is in lower case.
fn kind_of(text: &str) -> Option<&'static str> {
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    let word = |words: &[&str]| words.iter().any(|w| has_word(text, w));
    let height = stated_height(text);
    let ports = PORTS.captures(text).and_then(|c| c[1].parse::<u32>().ok());

    // Kinds that hold another kind's word come before it.
    if has(&["transfer switch"]) || word(&["ats"]) {
        return Some("transfer");
    }
    if has(&["finger duct", "wire duct"]) {
        return Some(if height == Some(2) { "duct-2u" } else { "duct" });
    }
    if has(&["lacing bar", "lacer bar"]) {
        return Some("lacing");
    }
    if has(&["battery pack", "battery module", "external battery"]) {
        return Some(if height == Some(3) { "ups-battery-3u" } else { "ups-battery" });
    }
    if has(&["rectifier"]) {
        return Some("dc-shelf");
    }
    if has(&["breaker panel", "fuse panel"]) {
        return Some(if height == Some(2) { "dc-breakers-2u" } else { "dc-breakers" });
    }
    if has(&["fan tray"]) {
        return Some("fans");
    }
    if has(&["packet broker"]) {
        return Some("broker");
    }
    if has(&["media converter"]) {
        return Some("converter");
    }
    if has(&["time server"]) {
        return Some("time");
    }
    if word(&["nvr", "dvr"]) || has(&["video recorder"]) {
        return Some(if height == Some(1) { "recorder-1u" } else { "recorder" });
    }
    if word(&["waf"]) || has(&["web application firewall"]) {
        return Some("waf");
    }
    if word(&["sd-wan", "sdwan"]) || has(&["sd-wan"]) {
        return Some("sdwan");
    }
    if word(&["dslam"]) {
        return Some(if height == Some(2) { "dslam-2u" } else { "dslam" });
    }
    if word(&["olt"]) {
        return Some(if height.is_some_and(|h| h > 1) { "olt" } else { "olt-1u" });
    }
    if MANAGER.is_match(text) {
        if height == Some(2) && !has(&["vertical"]) {
            return Some("cable-mgr-2u");
        }
        return Some(if has(&["vertical"]) || word(&["0u"]) || text.contains("0 u ") {
            "vcm"
        } else {
            "cable-mgr"
        });
    }
    if has(&["patch"]) {
        let many = ports.is_some_and(|p| p > 24);
        if has(&["angled"]) {
            return Some(if many { "patch-48-angled" } else { "patch-24-angled" });
        }
        return Some(match (FIBRE.is_match(text), many) {
            (true, false) => "fibre",
            (true, true) => "fibre-48",
            (false, false) => "patch-24",
            (false, true) => "patch-48",
        });
    }
    if has(&["vented panel", "vented blank"]) {
        return Some(if height == Some(2) { "vented-2u" } else { "vented" });
    }
    if has(&["blank", "filler"]) {
        return Some("blank");
    }
    if word(&["brush"]) {
        return Some("brush");
    }
    if word(&["shelf", "shelves"]) && !has(&["power", "psu", "disk"]) {
        return Some("shelf");
    }
    if word(&["pdu"]) || has(&["power strip", "power distribution"]) {
        return Some(if has(&["full height", "full-height", "vertical"]) { "pdu-full" } else { "pdu" });
    }
    if word(&["ups"]) || has(&["uninterruptible"]) {
        return Some(match height {
            Some(1) => "ups-1u",
            Some(5..) => "ups-6u",
            _ => "ups",
        });
    }
    if word(&["psu"]) || has(&["power shelf"]) {
        return Some("psu");
    }
    if word(&["kvm"]) {
        return Some("kvm");
    }
    if has(&["console server", "terminal server"]) {
        return Some("console");
    }
    if has(&["firewall"]) || word(&["fw", "ngfw", "utm"]) {
        return Some("firewall");
    }
    if has(&["load balancer", "load-balancer"]) || word(&["adc"]) {
        return Some("lb");
    }
    if has(&["wireless controller", "wireless lan controller"]) || word(&["wlc"]) {
        return Some("wlc");
    }
    if has(&["router"]) || word(&["gateway"]) {
        return Some("router");
    }
    if has(&["blade"]) {
        return Some("blade");
    }
    if word(&["tape", "lto"]) {
        return Some("tape");
    }
    if word(&["nas"]) {
        return Some(if height == Some(2) { "nas-2u" } else { "nas-1u" });
    }
    if word(&["san"]) || has(&["storage", "disk shelf", "disk array"]) {
        return Some("storage");
    }
    if has(&["switch"]) {
        let fast = word(&["10g", "25g", "40g", "100g", "10gb", "10gbe", "10gbit"]);
        return Some(match ports {
            _ if has(&["spine"]) => "sw-spine",
            _ if word(&["leaf"]) => "sw-leaf",
            _ if has(&["core"]) || fast => "sw-core",
            Some(..=4) => "sw-4",
            Some(5..=8) => "sw-8",
            Some(9..=16) => "sw-16",
            None | Some(17..=24) => "sw-24",
            Some(25..) => "sw-48",
        });
    }
    if word(&["spine"]) {
        return Some("sw-spine");
    }
    if word(&["gpu"]) {
        return Some("gpu-4u");
    }
    if has(&["server", "hypervisor", "compute node"]) || word(&["host"]) {
        return Some(if height == Some(2) { "server-2u" } else { "server-1u" });
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Watts {
    Known(f64),
    Uncertain,
    None,
}

fn valid_watt_match(text: &str, cap: &regex::Captures<'_>) -> Option<(std::ops::Range<usize>, f64)> {
    let whole = cap.get(0)?;
    let prefix = &text[..whole.start()];
    let before = prefix.chars().next_back();
    let invalid_before = match before {
        Some(c) if c.is_ascii_alphanumeric() || matches!(c, '.' | '~' | '<' | '>' | '±' | '–' | '—') => {
            true
        }
        Some('-') | Some(',') => {
            prefix[..prefix.len() - 1].chars().next_back().is_some_and(|c| c.is_ascii_digit())
        }
        _ => RANGE_BEFORE.is_match(prefix),
    };
    if invalid_before {
        return None;
    }
    let suffix = &text[whole.end()..];
    let after = suffix.chars().next();
    let invalid_after = match after {
        Some(c) if c.is_ascii_alphanumeric() || matches!(c, '.' | '?' | '~' | '–' | '—') => true,
        Some('-') => suffix[1..].chars().next().is_some_and(|c| c.is_ascii_digit()),
        _ => false,
    };
    if invalid_after {
        return None;
    }
    let num = &cap[1];
    let kilo = cap.get(2).is_some();
    let value = if kilo {
        if num.contains(' ') {
            return None;
        }
        if let Some(at) = num.find([',', '.'])
            && num[at + 1..].len() == 3
        {
            return None;
        }
        num.replace(',', ".").parse::<f64>().ok()? * 1000.
    } else if num.contains([' ', ',', '.']) {
        let grouped = num.split([' ', ',', '.']).collect::<Vec<_>>();
        if grouped.len() >= 2
            && grouped[0].len() <= 3
            && grouped[1..].iter().all(|g| g.len() == 3)
            && num.chars().all(|c| c.is_ascii_digit() || matches!(c, ' ' | ',' | '.'))
            && num.matches([',', '.']).count() < grouped.len()
        {
            let digits: String = num.chars().filter(char::is_ascii_digit).collect();
            digits.parse::<f64>().ok()?
        } else if num.contains('.') && !num.contains([',', ' ']) {
            num.parse::<f64>().ok()?
        } else {
            return None;
        }
    } else {
        num.parse::<f64>().ok()?
    };
    (10. ..=500_000.).contains(&value).then_some((whole.start()..whole.end(), value))
}

pub(super) fn watt_spans(text: &str) -> Vec<(std::ops::Range<usize>, f64)> {
    WATTS.captures_iter(text).filter_map(|cap| valid_watt_match(text, &cap)).collect()
}

fn parse_watts(text: &str) -> Watts {
    let valid = watt_spans(text);
    let uncovered_mention = WATT_MENTION.find_iter(text).any(|mention| {
        !valid.iter().any(|(span, _)| mention.start() >= span.start && mention.end() <= span.end)
    });
    if uncovered_mention {
        return Watts::Uncertain;
    }
    let Some(first) = valid.first().map(|(_, v)| *v) else {
        return Watts::None;
    };
    if valid.iter().all(|(_, value)| (*value - first).abs() < 1e-6) {
        Watts::Known(first)
    } else {
        Watts::Uncertain
    }
}

pub(super) fn stated_watts(text: &str) -> Option<f64> {
    match parse_watts(text) {
        Watts::Known(watts) => Some(watts),
        Watts::Uncertain | Watts::None => None,
    }
}

fn stated_height(text: &str) -> Option<i32> {
    HEIGHT.captures(text)?[1].parse().ok().filter(|h| (1..=20).contains(h))
}

/// Both halves of a rating, or nothing.
fn stated_rating(text: &str) -> Option<Rating> {
    let amps: f64 = AMPS.captures(text)?[1].parse().ok()?;
    let volts: f64 = VOLTS.captures(text)?[1].parse().ok()?;
    let phases = if THREE_PHASE.is_match(text) { 3 } else { 1 };
    (amps > 0. && volts > 0.).then_some(Rating { amps, volts, phases })
}

/// Reads a list, one item to a line. Blank lines, comments that start with `#`
/// or `//`, and header rows are skipped. Below headings, their columns decide.
pub fn parse(text: &str) -> Result<Vec<Line>, ListError> {
    if text.len() > MAX_BYTES {
        return Err(ListError::TooBig);
    }
    let mut out = Vec::new();
    let mut columns: Option<Columns> = None;
    for (i, whole) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let raw = whole.trim_start_matches(|c: char| c.is_whitespace() || "*•-–—".contains(c)).trim_end();
        // The rule of a Markdown table: whatever stands right above it are headings.
        if raw.starts_with('|') && raw.chars().all(|c| "|-: ".contains(c)) {
            if let Some(line) = out.pop_if(|line: &mut Line| line.number == i) {
                columns = cells::split(&line.text).map(|row| Columns::above_rule(&row));
            }
            continue;
        }
        // An empty row of a spreadsheet still has its signs.
        let is_blank = raw.chars().all(|c| c.is_whitespace() || ",;|".contains(c));
        if is_blank || raw.starts_with('#') && !raw.contains('\t') || raw.starts_with("//") {
            continue;
        }
        if let Some(found) = cells::split(whole).and_then(|row| Columns::of(&row)) {
            columns = Some(found);
            continue;
        }
        if raw.starts_with('#') || HEADER.is_match(raw) && !raw.contains(|c: char| c.is_ascii_digit()) {
            continue;
        }
        if out.len() == MAX_LINES {
            return Err(ListError::TooManyLines);
        }
        let read = columns.as_ref().and_then(|c| c.read(whole)).map(Read::by_columns);
        out.push(read.unwrap_or_else(|| Read::line(raw)).finish(i + 1, raw));
    }
    Ok(out)
}

/// What a line was taken apart into.
#[derive(Default)]
struct Read {
    quantity: usize,
    /// The words that say what it is.
    rest: String,
    /// Gear that is called by its name in the library.
    own: Option<&'static Gear>,
    /// Cells that stand beside those words, and numbers that are no quantity.
    beside: Vec<String>,
    /// Those cells may give its height and its rating. Below headings they do not.
    figures: String,
}

impl Read {
    fn line(raw: &str) -> Self {
        let named = by_name(raw);
        if named.is_none_or(|(quantity, _)| quantity == 0)
            && let Some(read) = cells::split(raw).and_then(Self::by_cells)
        {
            return read;
        }
        if let Some((quantity, gear)) = named {
            return Self { rest: gear.label.to_owned(), own: Some(gear), ..Self::counted(quantity) };
        }
        let (quantity, rest) = match CELL.captures(raw) {
            Some(cells) => {
                let rest = cells.get(2).or(cells.get(3)).map_or("", |m| m.as_str());
                (cells[1].parse().unwrap_or(1), rest.replace('\t', " "))
            }
            None => {
                let (quantity, rest) = split_quantity(raw);
                (quantity, rest.to_owned())
            }
        };
        Self { rest, ..Self::counted(quantity) }
    }

    /// A line that is there means one at least. Only a cell with 0 in it means none.
    fn counted(quantity: usize) -> Self {
        let beside = if quantity == 0 { vec!["0".to_owned()] } else { Vec::new() };
        Self { quantity: quantity.max(1), beside, ..Self::default() }
    }

    /// A row without headings: the cell that is only a number says how many. `None` when it
    /// is a sentence that happens to have such a sign in it.
    fn by_cells(row: Row) -> Option<Self> {
        let mut cells: Vec<String> = row.cells.into_iter().filter(|c| !c.is_empty()).collect();
        if let [only] = &cells[..] {
            return row.quoted.then(|| Self::line(only));
        }
        let own = cells.iter().position(|c| by_name(c).is_some());
        if row.sep == ',' && own.is_none() && !row.quoted {
            return None;
        }
        // The first cell, or the only number behind the item. A number deep in a long row is
        // more likely a height in the rack or a VLAN.
        let numbers: Vec<_> =
            cells.iter().enumerate().filter_map(|(i, c)| Some((i, cells::count(c)?))).collect();
        let near = |i: usize| i == 1 || i + 1 == cells.len() || cells.len() <= 4;
        let at = match numbers[..] {
            [(0, _), ..] => Some(0),
            [(i, n)] if n <= MAX_QUANTITY && near(i) => Some(i),
            _ => None,
        };
        if at.is_none() && own != Some(0) && !row.quoted {
            return None;
        }
        let quantity = at.and_then(|at| cells::count(&cells.remove(at)));
        // Other numbers name nothing.
        let (numbers, words): (Vec<_>, Vec<_>) = cells.into_iter().partition(|c| cells::count(c).is_some());
        let figures = words.join(" ");
        let mut read = Self { figures, ..Self::words(quantity, words) };
        read.beside.extend(numbers);
        Some(read)
    }

    /// From the cells with words in them. A model says more than the name of a kind.
    fn words(quantity: Option<usize>, mut words: Vec<String>) -> Self {
        let named = words.iter().enumerate().find_map(|(i, c)| Some((i, by_name(c)?)));
        if let Some((at, (own, gear))) = named
            && find_model(&words.join(" ")).is_none()
        {
            words.remove(at);
            if own > 1 && quantity.is_some() {
                words.push(own.to_string());
            }
            let quantity = quantity.unwrap_or(own);
            return Self {
                quantity,
                rest: gear.label.to_owned(),
                own: Some(gear),
                beside: words,
                ..Self::default()
            };
        }
        let rest = words.join(" ");
        match quantity {
            Some(quantity) => Self { quantity, rest, ..Self::default() },
            None => {
                let (quantity, rest) = split_quantity(&rest);
                Self { rest: rest.to_owned(), ..Self::counted(quantity) }
            }
        }
    }

    fn by_columns(told: Told) -> Self {
        let exact = format!("{} {}", told.make, told.model).trim().to_owned();
        let filled = |cells: Vec<String>| cells.into_iter().filter(|c| !c.is_empty()).collect::<Vec<_>>();
        let mut read = if find_model(&exact).is_some() {
            Self {
                quantity: told.quantity.unwrap_or(1),
                rest: exact,
                beside: filled(vec![told.item]),
                ..Self::default()
            }
        } else if find_model(&told.item).is_some() {
            Self { beside: filled(vec![exact]), ..Self::words(told.quantity, vec![told.item]) }
        } else {
            Self::words(told.quantity, filled(vec![told.item, exact]))
        };
        read.beside.extend(told.others);
        read
    }

    fn finish(self, number: usize, raw: &str) -> Line {
        let Self { quantity: asked, own, .. } = self;
        let rest = self.rest.trim();
        let lower = rest.to_lowercase();
        let extra = own.is_none() && is_extra(&lower);
        let model = if extra || own.is_some() { None } else { find_model(rest) };
        let found = match model {
            Some(model) => gear(model.gear),
            None if extra => None,
            None => own.or_else(|| by_words(&lower)),
        };
        let figures = if own.is_some() { format!("{rest} {}", self.figures) } else { rest.to_owned() };
        let (found, fits) = match found {
            Some(found) if model.is_none() && own.is_none() => {
                let (found, fits) = fitting::sized(found, &lower);
                (Some(found), fits)
            }
            other => (other, true),
        };
        let stand_in = |rail: bool| Device {
            name: rest.to_owned(),
            mount: Some(if rail { nexmap_model::Mount::Rail } else { nexmap_model::Mount::Rack }),
            ..Device::new(DeviceType::Ups, 0., 0., Id::from(""))
        };
        let is_ups = found.is_some_and(|g| *g.device_type == DeviceType::Ups);
        let span = match (model, found) {
            (Some(model), _) => model.span,
            (None, Some(g)) if g.rail => g.span,
            (None, g) => stated_height(&figures).unwrap_or(g.map_or(1, |g| g.span)),
        };
        let (output_watts, uncertain_watts) =
            if is_ups && found.is_some_and(|g| !g.rail) && is_rack_ups(&stand_in(false)) {
                match parse_watts(&figures) {
                    Watts::Known(w) => (Some(w), false),
                    Watts::Uncertain => (None, true),
                    Watts::None => (None, false),
                }
            } else {
                (None, false)
            };
        let (words, with) = rest.split_once(" with ").unwrap_or((rest, ""));
        let mut line = Line {
            number,
            text: raw.to_owned(),
            quantity: asked.min(MAX_QUANTITY),
            asked,
            unused: Vec::new(),
            gear: found,
            is_guess: !fits,
            model,
            span,
            label: match (model, found) {
                // The height of the line is the one it gets.
                (None, Some(g)) if !g.rail => g.label.replace(&format!("{}U", g.span), &format!("{span}U")),
                (None, Some(g)) => g.label.to_owned(),
                _ => words.trim_end_matches([',', ' ']).to_owned(),
            },
            rating: found
                .filter(|g| is_ups && (g.rail || g.key.starts_with("pdu")) && is_pdu(&stand_in(g.rail)))
                .and_then(|_| stated_rating(&figures)),
            output_watts,
            uncertain_watts,
        };
        let said = if model.is_some() { with } else { rest };
        if found.is_none() {
            line.unused = self.beside;
            return line;
        }
        line.unused = unused::words(said, &self.beside, &line);
        line
    }
}

/// A unit from the list and where it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mounting {
    /// Its line, as an index into the list.
    pub line: usize,
    /// `None` when there is no room for it.
    pub slot: Option<Slot>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MountPlan {
    /// From the bottom of the rack up, rail gear in its own turn.
    pub units: Vec<Mounting>,
    /// Lines that name nothing we know, as indexes into the list.
    pub unknown: Vec<usize>,
}

impl MountPlan {
    pub fn placed(&self) -> usize {
        self.units.iter().filter(|u| u.slot.is_some()).count()
    }

    pub fn no_room(&self) -> usize {
        self.units.len() - self.placed()
    }

    /// "Mounted 7 devices. 1 did not fit. 2 lines were not recognised.", where `mounted` is how
    /// many there are now.
    pub fn summary(&self, mounted: usize) -> String {
        let mut out = match mounted {
            0 => "Nothing was mounted.".to_owned(),
            n => format!("Mounted {}.", plural(n, "device")),
        };
        if self.no_room() > 0 {
            out += &format!(" {} did not fit.", self.no_room());
        }
        if !self.unknown.is_empty() {
            let verb = if self.unknown.len() == 1 { "was" } else { "were" };
            out += &format!(" {} {verb} not recognised.", plural(self.unknown.len(), "line"));
        }
        out
    }
}

/// Heavy gear goes at the bottom and patching at the top. A vertical manager
/// claims its rail before any strip does.
fn layer(gear: &Gear) -> u8 {
    match gear.device_type {
        _ if gear.full_height && gear.cable_manager => 0,
        DeviceType::Ups => 1,
        DeviceType::Storage | DeviceType::Nas => 2,
        DeviceType::Server => 3,
        DeviceType::Router
        | DeviceType::Firewall
        | DeviceType::LoadBalancer
        | DeviceType::WirelessController
        | DeviceType::SdwanEdge
        | DeviceType::WebFirewall
        | DeviceType::IntrusionDetection
        | DeviceType::AccessControl => 4,
        DeviceType::Switch | DeviceType::Olt | DeviceType::Dslam | DeviceType::OpticalMux => 5,
        DeviceType::PatchPanel => 6,
        DeviceType::Generic => 7,
        _ => 8,
    }
}

/// Plans where each unit of a list goes, around what is already in the rack. It
/// stacks upward, each unit in the lowest place that fits. Strips take the rear
/// rails first, right then left, so two become feeds A and B.
pub fn plan(space: &Space, lines: &[Line]) -> MountPlan {
    let stand_in =
        Device { name: "another unit".into(), ..Device::new(DeviceType::Generic, 0., 0., Id::from("")) };
    let mut space: Space = space.clone();
    let mut units: Vec<(usize, &Line, &Gear)> = Vec::new();
    let mut unknown = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        match line.gear {
            Some(gear) => units.extend(std::iter::repeat_n((i, line, gear), line.quantity.min(MAX_QUANTITY))),
            None => unknown.push(i),
        }
    }
    units.sort_by_key(|(.., gear)| layer(gear));

    // Space only fills up, so gear of one shape never fits lower than the last of
    // its shape did, and once one has no room the rest have none.
    let mut lowest: HashMap<(i32, bool, Option<u64>), Option<i32>> = HashMap::new();
    let mut rails_full: HashSet<(i32, bool)> = HashSet::new();
    let mut out = Vec::with_capacity(units.len());
    for (line_index, line, gear) in units {
        let slot = if gear.rail {
            let span = gear.span_in(space.height());
            let shape = (span, gear.cable_manager);
            let found = if rails_full.contains(&shape) { None } else { free_rail(&space, gear, span) };
            if found.is_none() {
                rails_full.insert(shape);
            }
            found
        } else {
            let depth_mm = line.model.map_or(gear.depth_mm, |m| m.depth_mm);
            let slot = Slot { depth_mm, ..gear.slot(1, line.span) };
            let from =
                lowest.entry((slot.span, slot.full_depth, depth_mm.map(f64::to_bits))).or_insert(Some(1));
            *from = from.and_then(|from| space.lowest_free(&Slot { ru: from, ..slot }));
            from.map(|ru| Slot { ru, ..slot })
        };
        if let Some(slot) = slot {
            space.reserve(slot, &stand_in);
        }
        out.push(Mounting { line: line_index, slot });
    }
    MountPlan { units: out, unknown }
}

/// An empty channel beats stacking above other gear in one that is in use.
fn free_rail(space: &Space, gear: &Gear, span: i32) -> Option<Slot> {
    let first = gear.slot(1, span);
    let channels = [first.side, first.side.opposite()].into_iter().flat_map(|side| {
        [Width::Right, Width::Left].map(|width| Slot { side, width, fixing: Fixing::Rail, ..first })
    });
    let channels: Vec<Slot> = channels.collect();
    let place = |slot: &Slot| Some(Slot { ru: space.lowest_free(slot)?, ..*slot });
    let empty = channels.iter().filter(|s| space.rail_is_empty(s.side, s.width)).find_map(place);
    empty.or_else(|| channels.iter().find_map(place))
}

/// Adds the planned units to a rack. Returns their ids.
pub fn mount(document: &mut Document, rack: &str, lines: &[Line], plan: &MountPlan) -> Vec<Id> {
    let Some(rack) = document.racks.get(rack).map(|r| r.id.clone()) else { return Vec::new() };
    let layer = home_layer(document);
    let mut names = Names::of(document);
    let mut strips: Vec<Device> =
        document.devices.iter().filter(|d| is_pdu(d) && d.rack_id.as_ref() == Some(&rack)).cloned().collect();
    let mut added = Vec::new();
    for unit in &plan.units {
        let Some((line, slot)) = lines.get(unit.line).zip(unit.slot) else { continue };
        let Some(gear) = line.gear else { continue };
        let mut device = Device {
            rack_id: Some(rack.clone()),
            ru: Some(slot.ru),
            ru_span: Some(slot.span),
            side: Some(slot.side.into()),
            bay: Some(slot.width.into()),
            ..gear.device(names.claim(gear.base_name()), layer.clone())
        };
        if let Some(model) = line.model {
            device.model = Some(line.label.clone());
            device.watts = model.watts;
            device.weight_kg = Some(model.weight_kg);
            device.depth_mm = model.depth_mm;
            device.rated_watts = model.output_watts;
        }
        // What a UPS of another size gives is not what this one does.
        if line.output_watts.is_some() || line.is_guess || line.uncertain_watts {
            device.rated_watts = line.output_watts;
        }
        if let Some(rating) = line.rating {
            device.rated_amps = Some(rating.amps);
            device.rated_volts = Some(rating.volts);
            device.rated_phases = (rating.phases == 3).then_some(3);
        }
        if is_pdu(&device) {
            let feed: Feed = next_strip_feed(&strips);
            device.power_feed = Some(feed_for(&device, feed));
            strips.push(device.clone());
        }
        added.push(device);
    }
    let ids = added.iter().map(|d| d.id.clone()).collect();
    document.devices.extend(added);
    ids
}

/// The side a slot is on, for the preview.
pub fn where_it_goes(slot: Option<&Slot>) -> String {
    slot.map_or("No room".into(), |s| {
        if s.side == Side::Front && s.fixing == Fixing::Rack { s.units() } else { s.describe() }
    })
}

#[cfg(test)]
mod tests {
    use nexmap_model::{DeviceType::Server, PowerFeed};

    use super::*;
    use crate::{gear::is_cable_manager, testing::*};

    fn one(text: &str) -> Line {
        parse(text).unwrap().remove(0)
    }

    #[test]
    fn a_quantity_is_read_however_it_is_written() {
        for (text, quantity) in [
            ("2x Catalyst 9300-48P", 2),
            ("2 x PowerEdge R750", 2),
            ("3 × firewall", 3),
            ("(4) R650", 4),
            ("qty 2 R650", 2),
            ("Qty: 2 x R650", 2),
            ("2 - R650", 2),
            ("2 PowerEdge R650", 2),
            ("3 units server", 3),
            ("R650 x2", 2),
            ("R650 (3)", 3),
            ("R650", 1),
            ("blanking panel, 4", 4),
            ("patch panel, 24", 1),
            ("Part No. C9300-48P-E  Qty: 2", 2),
            ("2\tR650", 2),
            ("2,PowerEdge R650,spare", 2),
            ("24 port switch", 1),
            ("10 GbE switch", 1),
            ("10 GigE switch", 1),
            ("MX204", 1),
            ("1U cable manager", 1),
            ("0x server", 1),
            ("5000x patch panel", MAX_QUANTITY),
        ] {
            assert_eq!(one(text).quantity, quantity, "{text}");
        }
    }

    #[test]
    fn a_line_is_read_as_the_kind_of_gear_it_describes() {
        for (text, key) in [
            ("48-port switch", "sw-48"),
            ("16 port PoE switch", "sw-24-up"),
            ("52 port switch", "sw-48"),
            ("switch", "sw-24"),
            ("core switch 10G", "sw-core"),
            ("spine switch 32x100G", "sw-spine"),
            ("leaf switch 25G", "sw-leaf"),
            ("24-port Cat6 patch panel", "patch-24"),
            ("48 port patch panel", "patch-48"),
            ("LC fiber patch panel", "fibre"),
            ("fibre patch panel 48 port", "fibre-48"),
            ("1U horizontal cable manager", "cable-mgr"),
            ("vertical cable manager", "vcm"),
            ("0U cable organiser", "vcm"),
            ("blanking panel", "blank"),
            ("2U server", "server-2u"),
            ("server", "server-1u"),
            ("4U GPU server", "gpu-4u"),
            ("NAS", "nas-1u"),
            ("NTP", "time"),
            ("L3 switches", "sw-24"),
            ("cellular router", "cellular"),
            ("1U NAS", "nas-1u"),
            ("UPS", "ups"),
            ("1U UPS", "ups-1u"),
            ("metered PDU", "pdu"),
            ("full height PDU", "pdu-full"),
            ("Automatic transfer switch 1U", "transfer"),
            ("2U battery pack for UPS", "ups-battery"),
            ("48 port angled patch panel", "patch-48-angled"),
            ("NVR 2U", "recorder"),
            ("1U fan tray", "fans"),
            ("edge router", "router"),
            ("console server", "console"),
            ("24-port patch panel for Cat6 cables", "patch-24"),
            ("cable manager for patch cords", "cable-mgr"),
        ] {
            assert_eq!(one(text).gear.map(|g| g.key), Some(key), "{text}");
        }
        assert_eq!(one("shelf 3U").span, 3);
        assert_eq!((one("PDU 2U").gear.unwrap().key, one("PDU 2U").span), ("pdu-2u", 2));
    }

    #[test]
    fn what_a_line_says_of_its_size_is_what_is_taken_or_it_is_a_guess() {
        for (text, key, is_guess) in [
            ("24-port PoE switch", "sw-24-up", false),
            ("48 port switch, PoE+", "sw-48-up", false),
            ("PoE switch", "sw-24-up", false),
            ("16-port PoE switch", "sw-24-up", true),
            ("24-port switch, non-PoE", "sw-24", false),
            ("12-port switch", "sw-16", true),
            ("52 port switch", "sw-48", true),
            ("48-port switch", "sw-48", false),
            ("core switch with PoE", "sw-core", true),
            ("12-port patch panel", "patch-12", false),
            ("2U patch panel 48 port", "patch-48-2u", false),
            ("UPS 1000VA", "ups-1u", false),
            ("UPS 1500VA", "ups-1u", true),
            ("UPS 1,500 VA", "ups-1u", true),
            ("UPS 2.2 kVA", "ups", true),
            ("UPS 3 kVA", "ups", false),
            ("UPS 3,000VA", "ups", false),
            ("UPS 5kVA", "ups-3u", false),
            ("UPS 6000VA 4U", "ups-3u", true),
            ("UPS 10 kVA", "ups-6u", false),
            ("UPS 9000W", "ups-6u", false),
            ("3U UPS", "ups-3u", false),
            ("4U server", "server-4u", false),
            ("3U server", "server-2u", false),
            ("6-port firewall", "firewall", false),
            ("40-port firewall", "firewall", true),
        ] {
            let line = one(text);
            assert_eq!((line.gear.unwrap().key, line.is_guess), (key, is_guess), "{text}");
        }
        assert_eq!(one("UPS 6000VA 4U").span, 4);
        let mut document = document([rack("r1", 42)], [], []);
        let lines = parse("UPS 1500VA").unwrap();
        let plan = plan(&Space::new(document.racks.at(0).unwrap(), &[]), &lines);
        mount(&mut document, "r1", &lines, &plan);
        assert_eq!(document.devices.at(0).unwrap().rated_watts, None);
    }

    /// Many names end in a number, which is not how many there are.
    #[test]
    fn a_name_of_the_library_is_read_as_that_gear_and_any_quantity_beside_it() {
        let forms = [
            ("{}", 1),
            ("- {}", 1),
            ("2x {}", 2),
            ("2 x {}", 2),
            ("3 × {}", 3),
            ("2 pcs {}", 2),
            ("2 pc. {}", 2),
            ("2 units {}", 2),
            ("2 ea {}", 2),
            ("(4) {}", 4),
            ("(4){}", 4),
            ("qty 2 {}", 2),
            ("Qty: 2 x {}", 2),
            ("2 - {}", 2),
            ("2: {}", 2),
            ("24 {}", 24),
            ("2\t{}", 2),
            ("2,{}", 2),
            ("2, {}", 2),
            ("2,{},spare", 2),
            ("2\t{}\tspare", 2),
            ("{}, 4", 4),
            ("{}, 24", 24),
            ("{} x2", 2),
            ("{} x 2", 2),
            ("{} × 2", 2),
            ("{} (3)", 3),
            ("{}  Qty: 2", 2),
            ("{} qty 2", 2),
            // As a spreadsheet writes them.
            ("{}\t2", 2),
            ("{}\t24", 24),
            ("{}\t2 pcs", 2),
            ("{}\tAcme\t2", 2),
            ("{};2", 2),
            ("{}; 2", 2),
            ("2;{}", 2),
            ("{}: 2", 2),
            ("| {} | 2 |", 2),
            ("\"{}\"", 1),
            ("\"{}\",2", 2),
            ("\"{}\",\"2\"", 2),
            ("2,\"{}\"", 2),
            ("\"{}\"\t2", 2),
            ("Item\tQty\n{}\t2", 2),
            ("Qty\tItem\n2\t{}", 2),
            ("Item,Qty\n\"{}\",2", 2),
            ("Item,Qty\n{},2", 2),
            ("Notes;Qty;Item;Serial\nspare 7;2;{};12", 2),
            ("Item\tMake\tModel\tSerial\tQty\tNotes\n{}\tAcme\t\t12\t2\t3 spare", 2),
            ("| Item | Qty |\n| --- | ---: |\n| {} | 2 |", 2),
        ];
        for gear in &GEAR {
            let typed = gear.label.replace('×', "x");
            for name in [gear.label, &typed, &gear.label.to_lowercase(), &gear.label.to_uppercase()] {
                for (form, quantity) in forms {
                    let text = form.replace("{}", name);
                    let line = one(&text);
                    let read = (line.quantity, line.gear.map(|g| g.key), line.span, line.label.as_str());
                    assert_eq!(read, (quantity, Some(gear.key), gear.span, gear.label), "{text}");
                }
            }
        }
        let line = one("2,Firewall,Dell PowerEdge R750");
        assert!(line.model.is_some(), "a model says more than the name of a kind");
    }

    fn read(text: &str) -> Vec<(usize, &'static str, String)> {
        let lines = parse(text).unwrap();
        let key = |l: &Line| l.gear.map_or("-", |g| g.key);
        lines.iter().map(|l| (l.quantity, key(l), l.remark().unwrap_or_default())).collect()
    }

    #[test]
    fn below_headings_their_columns_decide() {
        let said = |text: &str| text.to_owned();
        let table = "Item\tMake\tModel\tSerial\tQty\tNotes\n\
            Server\tDell\tPowerEdge R750\tSN12\t3\tEast\n\
            Patch panel (48)\t\t\t77\t2\t\n\
            Switch, 48 port\t\t\t\t4\t\n\
            Shelf\t\t\t\t0\t\n\
            Shelf\t\t\t\tsome\t\n";
        assert_eq!(
            read(table),
            [
                (3, "server-2u", said("Not used: SN12, East")),
                (2, "patch-48", said("Not used: 77")),
                (4, "sw-48", said("")),
                (0, "shelf", said("")),
                (1, "shelf", said("Not used: some")),
            ]
        );
        // A position is no quantity, and a price may have commas.
        let quote = "Pos,Description,Qty.,Unit price\n1,\"Patch panel (48)\",2,\"1,200.00\"\n,,,\n";
        assert_eq!(read(quote), [(2, "patch-48", said("Not used: 1, 1,200.00"))]);
        // New headings begin a new table, and a line that keeps to none is read as if alone.
        let two = "Qty\tItem\n2\tFan tray\nItem,Qty\nFan tray,3\nItem\tQty\n4\tFan tray\n5x Fan tray";
        assert_eq!(read(two).iter().map(|l| l.0).collect::<Vec<_>>(), [2, 3, 4, 5]);
        // A table of something else has numbers that count nothing here.
        let other = "| Device | Type | Behind it |\n| --- | --- | --- |\n| edge | Router | 13 |";
        assert_eq!(read(other), [(1, "router", said("Not used: edge, 13"))]);
    }

    #[test]
    fn cells_from_a_spreadsheet_keep_their_quantities() {
        let copied = "Item\tQty\nPatch panel (48)\t2\nLeaf switch\t3\n";
        assert_eq!(read(copied), [(2, "patch-48", String::new()), (3, "sw-leaf", String::new())]);
    }

    #[test]
    fn an_x_alone_is_listed_and_one_beside_a_number_counts() {
        let said = |text: &str| one(text).remark();
        let used = Some("Not used: X".to_owned());
        assert_eq!((one("X").gear.is_none(), one("X").text), (true, "X".to_owned()));
        assert_eq!((said("Server\tX"), said("Server X")), (used.clone(), used.clone()));
        assert_eq!(
            (said("X 24-port switch"), said("x 1U server")),
            (used.clone(), Some("Not used: x".into()))
        );
        assert_eq!((said("2 x 24-port switch"), said("2x 24-port switch")), (None, None));
        assert_eq!((said("Server\t2\tX"), said("2 x Server")), (used, None));
        assert_eq!((said("Server x2"), said("Server x 2")), (None, None));
    }

    #[test]
    fn what_is_not_understood_is_said() {
        for (text, quantity, remark) in [
            ("patch panel, 24", 1, ""),
            ("patch panel: 24", 1, ""),
            ("patch panel, 12", 1, ""),
            ("1U server, 12", 12, ""),
            ("1U server: 12", 12, ""),
            ("PowerEdge R750, 24", 24, ""),
            ("24-port switch, 8", 8, ""),
            ("Cable manager: 16", 16, ""),
            ("NAS, 12", 1, "Not used: 12"),
            ("switch, 48", 1, ""),
            ("patch panel\t24", 24, ""),
            ("Server (2U)\t2\t3", 1, "Not used: 2, 3"),
            ("Server (2U)\t500", 1, "Not used: 500"),
            ("Server (2U)\t0", 0, ""),
            ("server, 3 (blue)", 1, "Not used: 3 (blue)"),
            ("5000 servers", 1, "Not used: 5000"),
            ("1000x server", 100, "The list says 1000, and 100 is the most"),
            ("2 x Server (2U), spare", 2, "Not used: spare"),
            ("Core switch East", 1, "Not used: East"),
            ("UPS 3000VA", 1, ""),
            ("UPS 3kVA 2U", 1, ""),
            ("UPS 1.5kVA", 1, "A guess: the nearest in the library. Not used: 1.5kVA"),
            ("12 bay NAS 2U", 1, "A guess: the nearest in the library. Not used: 12"),
            ("12 NAS 2U", 12, ""),
            ("UPS 1500VA", 1, "A guess: the nearest in the library. Not used: 1500VA"),
            ("Patch panel (48)\t48\t2", 1, "Not used: 48, 2"),
            ("2 x PDU 32A 230V", 2, ""),
            ("19\" shelf, 2", 2, ""),
            ("Patch panel (48) 2", 2, ""),
            ("Router 2", 1, "Not used: 2"),
            // A height in the rack, in a long row without headings.
            ("A-1;Firewall;Main;R1;42;1;attic", 1, "Not used: A-1, Main R1 42 1 attic"),
        ] {
            let line = one(text);
            assert!(line.gear.is_some(), "{text}");
            assert_eq!(
                (line.quantity, line.remark().unwrap_or_default().as_str()),
                (quantity, remark),
                "{text}"
            );
        }
    }

    #[test]
    fn a_known_model_brings_its_figures_and_keeps_its_owners_words() {
        let line = one("2x Dell PowerEdge R750 with rail kit");
        assert_eq!((line.label.as_str(), line.span), ("Dell PowerEdge R750", 2));
        assert_eq!(line.model.unwrap().depth_mm, Some(758.));
        assert_eq!(one("Part No. C9300-48P-E  Qty: 2").gear.unwrap().key, "sw-48");
        assert_eq!(one("Smart-UPS SRT 2200VA").span, 2);
    }

    #[test]
    fn cords_and_kits_take_no_space_so_they_are_reported() {
        for text in [
            "10x Cat6 patch cord 3m",
            "5 x patch cable 2m",
            "LC fiber patch leads x12",
            "power cord C13 x20",
            "Rack rails for R750",
            "2x rail kit for PowerEdge R750",
            "mystery widget",
        ] {
            assert!(one(text).gear.is_none(), "{text}");
        }
        let lines = parse("Qty\tDescription\n\n# rack 1\n- 2x R650\nmystery widget\n").unwrap();
        assert_eq!(
            lines.iter().map(|l| (l.number, l.gear.is_some())).collect::<Vec<_>>(),
            [(4, true), (5, false)]
        );
    }

    #[test]
    fn a_strip_keeps_its_rating_and_a_ups_its_output() {
        let rating = |text: &str| one(text).rating.map(|r| (r.amps, r.volts, r.phases));
        assert_eq!(rating("2x vertical PDU 30A 208V"), Some((30., 208., 1)));
        assert_eq!(rating("PDU, 16 A, 230 V"), Some((16., 230., 1)));
        assert_eq!(rating("PDU 30A 208V 3-phase"), Some((30., 208., 3)));
        assert_eq!(rating("PDU three phase 16A 400V"), Some((16., 400., 3)));
        assert_eq!(rating("PDU 3ph 32A 400V"), Some((32., 400., 3)));
        assert_eq!(rating("3x PDU 30A 208V"), Some((30., 208., 1)));
        assert_eq!(rating("PDU 30A"), None);
        assert_eq!(rating("server 2U 208V 10A"), None);
        assert_eq!(one("UPS 3000VA/2700W 2U").output_watts, Some(2700.));
        assert_eq!(one("rack UPS 1500VA").output_watts, None);
        assert_eq!(one("server 750W").output_watts, None);
    }

    fn placed(height: i32, occupants: &[Device], text: &str) -> (Vec<(String, String)>, MountPlan) {
        let rack = rack("r1", height);
        let lines = parse(text).unwrap();
        let plan = plan(&Space::new(&rack, occupants), &lines);
        let at = |u: &Mounting| (lines[u.line].label.clone(), where_it_goes(u.slot.as_ref()));
        (plan.units.iter().map(at).collect(), plan)
    }

    #[test]
    fn the_heaviest_gear_goes_at_the_bottom_and_patching_on_top() {
        let (at, plan) =
            placed(42, &[], "24-port patch panel\n2x 48 port switch\nfirewall\nR750\nUPS\nmetered PDU");
        let expected = [
            ("UPS (2U, 3 kVA)", "U1–U2"),
            ("PDU (0U rail)", "U1–U6 · rear · right rail"),
            ("R750", "U3–U4"),
            ("Firewall", "U5"),
            ("48-port switch", "U6"),
            ("48-port switch", "U7"),
            ("Patch panel (24)", "U8"),
        ];
        assert_eq!(at, expected.map(|(a, b)| (a.to_owned(), b.to_owned())));
        assert_eq!(plan.summary(7), "Mounted 7 devices.");
    }

    #[test]
    fn it_fills_around_what_is_there_and_says_what_does_not_fit() {
        let (at, plan) = placed(4, &[racked("o", Server, 1, 2)], "3x R650\nwidget");
        assert_eq!(at.iter().map(|(_, at)| at.as_str()).collect::<Vec<_>>(), ["U3", "U4", "No room"]);
        assert_eq!(plan.summary(2), "Mounted 2 devices. 1 did not fit. 1 line was not recognised.");
    }

    #[test]
    fn rail_gear_uses_every_channel_before_it_stacks() {
        let spots =
            |height, text| placed(height, &[], text).0.into_iter().map(|(_, at)| at).collect::<Vec<_>>();
        assert_eq!(
            spots(24, "5x metered PDU"),
            [
                "U1–U6 · rear · right rail",
                "U1–U6 · rear · left rail",
                "U1–U6 · front · right rail",
                "U1–U6 · front · left rail",
                "U7–U12 · rear · right rail"
            ]
        );
        assert_eq!(
            spots(12, "PDU\n5x vertical cable manager"),
            [
                "U1–U12 · front · right rail",
                "U1–U12 · front · left rail",
                "U1–U12 · rear · right rail",
                "U1–U12 · rear · left rail",
                "No room",
                "No room"
            ]
        );
    }

    #[test]
    fn mounted_units_get_names_feeds_and_figures() {
        let mut doc = document([rack("r1", 42)], [], []);
        let lines = parse("2x PDU 30A 208V 3-phase\n2x Dell R650\nUPS 900W\nvertical cable manager").unwrap();
        let plan = plan(&Space::in_document(&doc, "r1").unwrap(), &lines);
        let ids = mount(&mut doc, "r1", &lines, &plan);
        assert_eq!((ids.len(), doc.devices.len()), (6, 6));
        let named = |name: &str| doc.devices.iter().find(|d| d.name == name).unwrap();
        assert_eq!(
            (&named("PDU").power_feed, &named("PDU 2").power_feed),
            (&Some(PowerFeed::A), &Some(PowerFeed::B))
        );
        assert_eq!((named("PDU").rated_amps, named("PDU").rated_phases), (Some(30.), Some(3)));
        let server = named("Server 2");
        assert_eq!(
            (server.model.as_deref(), server.watts, server.depth_mm),
            (Some("Dell R650"), Some(700.), Some(758.))
        );
        assert_eq!(named("UPS").rated_watts, Some(900.));
        assert!(is_cable_manager(named("Vertical manager")));
        let space = Space::in_document(&doc, "r1").unwrap();
        for d in doc.devices.iter() {
            assert_eq!(space.fit(&Slot::of(d), Some(&d.id)), Ok(()));
        }
    }

    #[test]
    fn a_huge_or_odd_list_is_refused_or_read_without_harm() {
        assert_eq!(parse(&"x".repeat(MAX_BYTES + 1)).unwrap_err(), ListError::TooBig);
        assert_eq!(parse(&"server\n".repeat(MAX_LINES + 1)).unwrap_err(), ListError::TooManyLines);
        for text in [
            "",
            "\0",
            "é×2",
            "×",
            "((((",
            "2x ",
            "9999",
            "x9999",
            "日本語 x2",
            "- - -",
            ",,,,1",
            "\t\t2\t",
            "99999999999999 U",
        ] {
            parse(text).unwrap();
        }
        let many = parse(&"100x server\n100x PDU\n100x 3U shelf\n".repeat(600)).unwrap();
        let start = std::time::Instant::now();
        placed(1000, &[], &"100x server\n100x PDU\n100x 3U shelf\n".repeat(600));
        assert_eq!(many.len(), 1800);
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    }
}
