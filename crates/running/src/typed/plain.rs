//! What people write in notes of their own, put as a list has it: `server "atlas"  ryzen 5600`
//! is `atlas: server, ryzen 5600`, and `p3 nas` below a switch is what is in its port 3.

use nexmap_model::DeviceType;

use super::{address, device_word, host_like, service_word};

/// Makers whose name begins what a thing is, and not what it is called.
const MAKERS: &[&str] = &[
    "unifi",
    "ubiquiti",
    "synology",
    "qnap",
    "tp-link",
    "tplink",
    "netgear",
    "cisco",
    "dell",
    "hp",
    "hpe",
    "apc",
    "mikrotik",
    "juniper",
    "aruba",
    "fortinet",
    "fortigate",
    "zyxel",
    "d-link",
    "dlink",
    "lenovo",
    "supermicro",
    "asus",
    "intel",
    "nvidia",
    "western",
    "wd",
    "seagate",
    "eaton",
    "cyberpower",
    "hikvision",
    "reolink",
    "axis",
    "brother",
    "canon",
    "epson",
    "omada",
    "avm",
    "fritz!box",
    "linksys",
    "raspberry",
    "zebra",
    "samsung",
    "apple",
    "sony",
];

/// Whether a text begins with a maker.
pub fn is_made(text: &str) -> bool {
    text.split_whitespace().next().is_some_and(|w| MAKERS.contains(&w.to_lowercase().as_str()))
}

/// The kind of a thing by a word in its name: "Office computer", "Router from the phone
/// company", "my phone". The word that stands last is what it is, and a "Phone company box" is
/// no phone.
pub fn kind_in(name: &str) -> Option<DeviceType> {
    if let Some(kind) = device_word(name) {
        return Some(kind);
    }
    const TURNS: &[&str] =
        &["from", "in", "of", "for", "by", "on", "at", "with", "near", "behind", "under", "above"];
    // Those that are nothing else, wherever they stand.
    const PLAIN: &[&str] = &[
        "router", "switch", "firewall", "printer", "camera", "nas", "server", "laptop", "till", "ups",
        "wifi", "wi-fi", "ap", "tv", "scanner", "modem",
    ];
    let words: Vec<&str> = name
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|w| !w.is_empty())
        .collect();
    let end = words
        .iter()
        .skip(1)
        .position(|w| TURNS.contains(&w.to_lowercase().as_str()))
        .map_or(words.len(), |i| i + 1);
    let words = &words[..end];
    let last = *words.last()?;
    let two = words.len().checked_sub(2).map(|i| words[i..].join(" "));
    // "Printer 2" and "Desk computer 04" count on.
    let counted = last
        .chars()
        .all(|c| c.is_ascii_digit())
        .then(|| words.len().checked_sub(2).map(|i| words[i]))
        .flatten();
    let first = words[0].to_lowercase();
    two.and_then(|t| device_word(&t))
        .or_else(|| device_word(last))
        .or_else(|| counted.and_then(device_word))
        .or_else(|| device_word(&first).filter(|_| PLAIN.contains(&first.as_str())))
}

/// A line as a list has it, and the port it is about.
pub struct Plain {
    pub text: String,
    /// "p3 nas" and "port 3: nas".
    pub port: Option<String>,
    /// It is about what is to do, and nothing that is there.
    pub is_task: bool,
}

/// `p3 nas` as the port and the rest.
fn in_port(line: &str) -> Option<(String, &str)> {
    let lower = line.to_lowercase();
    let rest = lower.strip_prefix("port ").or_else(|| lower.strip_prefix('p'))?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let after = &line[line.len() - rest.len() + digits.len()..];
    let sound = !digits.is_empty()
        && digits.len() < 3
        && (after.is_empty() || after.starts_with([' ', ':', '-', '=']));
    sound.then(|| (digits, after.trim_start_matches([' ', ':', '-', '=']).trim()))
}

/// Pieces that only stand apart: with commas, or with more than one space between them.
fn apart(text: &str) -> Vec<String> {
    text.split([',', ';'])
        .flat_map(|t| t.split("  "))
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
        .collect()
}

/// `below` says whether it is further in than another line.
pub fn loosen(line: &str, below: bool) -> Plain {
    let same = |text: String| Plain { text, port: None, is_task: false };
    let lower = line.to_lowercase();
    if ["todo", "to do", "to-do", "fixme"]
        .iter()
        .any(|w| lower.strip_prefix(w).is_some_and(|r| r.is_empty() || r.starts_with([' ', ':', '-'])))
    {
        return Plain { text: line.to_owned(), port: None, is_task: true };
    }
    if below && let Some((port, rest)) = in_port(line) {
        let bare = rest.trim_end_matches(['?', ' ']);
        let doubt = if bare.len() < rest.len() && !bare.is_empty() { ", note \"not sure\"" } else { "" };
        let inner = loosen(bare, false).text;
        let text = if doubt.is_empty() {
            inner
        } else {
            format!("{inner}{}", if inner.contains(':') { doubt } else { ": note \"not sure\"" })
        };
        return Plain { text, port: Some(port), is_task: false };
    }
    if line.starts_with(['"', '|']) || line.contains('\t') {
        return same(line.to_owned());
    }
    // "fw = OPNsense on a little box"
    let line = match line.split_once(" = ") {
        Some((name, rest)) if !name.contains([',', ':']) => format!("{}: {rest}", name.trim()),
        _ => line.replacen(" : ", ": ", 1),
    };
    // Words in brackets at the end are a remark, unless they say what the thing is.
    let (line, remark) = match line.strip_suffix(')').and_then(|h| h.rsplit_once('(')) {
        Some((head, inside))
            if !head.trim().is_empty()
                && inside.split_whitespace().count() > 1
                && !head.contains("reaches") =>
        {
            let known = apart(inside)
                .iter()
                .all(|t| address(t).is_some() || host_like(t) || device_word(t).is_some());
            if known {
                (line.clone(), String::new())
            } else {
                (head.trim_end().to_owned(), inside.replace('"', "'"))
            }
        }
        _ => (line.clone(), String::new()),
    };
    let noted = |text: String| {
        if remark.is_empty() {
            return text;
        }
        let sign = if text.contains(": ") { "," } else { ":" };
        format!("{} {}note \"{remark}\"", text.trim_end_matches([',', ' ']).to_owned() + sign, "")
    };
    // `server "atlas"  ryzen 5600, 64gb`
    if let Some((kind, rest)) = line.split_once('"')
        && let Some((name, rest)) = rest.split_once('"')
        && let Some(_) = device_word(kind.trim()).filter(|_| !kind.contains(':'))
    {
        let pieces = apart(rest.trim_start_matches([':', ',', ' ']));
        let said = std::iter::once(kind.trim().to_owned()).chain(pieces).collect::<Vec<_>>().join(", ");
        return same(noted(format!("{name}: {said}")));
    }
    let (head, rest) = match line.split_once(": ") {
        Some((head, rest)) => (head, Some(rest)),
        None => (line.as_str(), None),
    };
    // "AP unifi u6 lite 192.168.10.3" and "UPS apc 700: atlas, vault"
    if let Some((kind, made)) = head.split_once(' ')
        && device_word(kind).is_some()
        && is_made(made)
    {
        let mut made: Vec<&str> = made.split_whitespace().collect();
        let mut tail = Vec::new();
        while made.len() > 1 && (address(made[made.len() - 1]).is_some() || host_like(made[made.len() - 1])) {
            tail.extend(made.pop());
        }
        let pieces = std::iter::once(made.join(" ")).chain(tail.into_iter().map(str::to_owned));
        let said: Vec<String> = pieces.chain(rest.map(apart).unwrap_or_default()).collect();
        return same(noted(format!("{kind}: {}", said.join(", "))));
    }
    // "wg vpn 51820"
    if rest.is_none()
        && let Some((name, port)) = head.rsplit_once(' ')
        && port.parse::<u16>().is_ok_and(|p| p > 1024)
        && let Some(kind) =
            service_word(name).or_else(|| service_word(name.split(' ').next().unwrap_or_default()))
    {
        let protocol = if kind.slug == "wireguard" { "udp" } else { "tcp" };
        return same(noted(format!("{}: service, {port}/{protocol}", kind.name)));
    }
    // More than one space stands for a comma, once the name is over.
    match rest {
        Some(rest) if rest.contains("  ") && !rest.contains('"') => {
            same(noted(format!("{head}: {}", apart(rest).join(", "))))
        }
        _ => same(noted(line)),
    }
}

/// A piece that says more than one thing: "OPNsense on a little box", "ups 700VA", "synology
/// ds920+ 4x8tb". The first words are taken as far as they are known.
/// `runs` is for a system or a program, after which nobody writes more of its name.
pub fn parts(text: &str, is_known: &dyn Fn(&str) -> bool, runs: &dyn Fn(&str) -> bool) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() < 2 || words.len() > 14 || text.contains('"') {
        return vec![text.to_owned()];
    }
    // "rack 2 / U14" is where it stands, and "rack 42U" is a rack.
    let counted = words[1].trim_end_matches([',', ';', '/']);
    if words[0].eq_ignore_ascii_case("rack") && counted.bytes().all(|b| b.is_ascii_digit()) {
        return vec![text.to_owned()];
    }
    if let Some(n) = words.iter().position(|w| matches!(*w, "on" | "->" | "with")).filter(|n| *n > 0) {
        let head = words[..n].join(" ");
        if runs(&head) {
            let from = n + usize::from(words[n] == "->");
            return vec![head, words[from..].join(" ")];
        }
    }
    if !is_made(text) && is_known(text) {
        return vec![text.to_owned()];
    }
    // From the back: "synology ds920+ 4x8tb" ends in what is inside it.
    let last = words[words.len() - 1];
    if address(last).is_some()
        || is_known(last)
            && last.starts_with(|c: char| c.is_ascii_digit())
            && last.ends_with(|c: char| c.is_alphabetic())
    {
        let mut out = parts(&words[..words.len() - 1].join(" "), is_known, runs);
        out.push(last.to_owned());
        return out;
    }
    if is_known(text) {
        return vec![text.to_owned()];
    }
    for n in (1..words.len()).rev() {
        let head = words[..n].join(" ");
        // What follows is of the same thing, as in "server room" or "printer paper".
        let next = words[n].to_lowercase();
        let turns = ["on", "with", "in", "->", "and", "+", "from"].contains(&next.as_str())
            || next.starts_with(|c: char| c.is_ascii_digit());
        if turns && is_known(&head) {
            let rest = words[n..].join(" ");
            let rest =
                rest.strip_prefix("-> ").or_else(|| rest.strip_prefix("+ ")).unwrap_or(&rest).to_owned();
            return vec![head, rest];
        }
    }
    vec![text.to_owned()]
}
