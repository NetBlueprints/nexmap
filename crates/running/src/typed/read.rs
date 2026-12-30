//! Takes a list apart: lines, how far in they are, a name, and what is said of it. It takes
//! what people write anyway, with bullets, tabs or a table, and what they paste from a note.

use nexmap_engine::ip::Cidr;
use nexmap_model::DeviceType;

use super::{address, device_word, hardware, host_like, plain::loosen, service_word};

/// Longer than anybody types.
pub const MOST_LINES: usize = 4000;
pub const MOST_CHARS: usize = 400_000;

pub struct Line {
    pub at: usize,
    pub depth: usize,
    /// Several when they are joined with ">".
    pub names: Vec<String>,
    /// The name stood between quotation marks, so nothing in it is anything else.
    pub quoted: bool,
    /// What stands between such a name and the colon.
    pub tail: String,
    pub said: Vec<String>,
    /// The port of the thing above that it is in, where a line begins with it.
    pub port: Option<String>,
    /// It is something to do, and nothing that is there.
    pub is_task: bool,
    /// Its name is a word that could be said of the line above as well, as "wifi" and "storage".
    pub is_word: bool,
    /// It began with "name:", so what stands beside it is said of it.
    pub is_keyed: bool,
}

/// A list in parts: its lines, and those that are neither a thing nor said of one, with what they
/// are. Nothing that somebody typed goes without a trace.
#[derive(Default)]
pub struct List {
    pub lines: Vec<Line>,
    pub beside: Vec<Beside>,
}

pub struct Beside {
    pub at: usize,
    pub depth: usize,
    pub text: String,
    pub what: &'static str,
}

/// Without the quotation marks around all of it.
pub fn unquoted(text: &str) -> String {
    let text = text.trim();
    let bare = text.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
    bare.filter(|t| !t.contains('"')).unwrap_or(text).to_owned()
}

/// Splits at these, but not between quotation marks.
fn split(text: &str, at: &[char]) -> Vec<String> {
    let mut out = vec![String::new()];
    // One mark by itself, as for inches, begins nothing.
    let mut marks = text.matches('"').count() / 2 * 2;
    let mut inside = false;
    for c in text.chars() {
        if c == '"' && marks > 0 {
            inside = !inside;
            marks -= 1;
        }
        if !inside && at.contains(&c) {
            out.push(String::new());
        } else if let Some(last) = out.last_mut() {
            last.push(c);
        }
    }
    out.into_iter().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).collect()
}

/// Splits at a word, but not between quotation marks.
fn split_word(text: &str, word: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut from = 0;
    for (at, _) in text.match_indices(word) {
        if at >= from && text[from..at].matches('"').count().is_multiple_of(2) {
            out.push(text[from..at].trim().to_owned());
            from = at + word.len();
        }
    }
    out.push(text[from..].trim().to_owned());
    out.into_iter().filter(|t| !t.is_empty()).collect()
}

/// "A, B and C", each still between its quotation marks.
pub fn names_in(text: &str) -> Vec<String> {
    split(text, &[',', ';', '+']).iter().flat_map(|t| split_word(t, " and ")).collect()
}

/// "A or B", and whether each stood between quotation marks.
pub fn either(text: &str) -> Vec<(String, bool)> {
    let whole = |t: &String| (unquoted(t), unquoted(t) != *t);
    split_word(text, " or ").iter().map(whole).collect()
}

/// "Postgres on den" as the service and what it runs on.
pub fn on_place(text: &str) -> Option<(String, String)> {
    let mut parts = split_word(text, " on ");
    let place = parts.pop().filter(|_| !parts.is_empty())?;
    Some((unquoted(&parts.join(" on ")), unquoted(&place)))
}

/// "2 of a or b" as the number and the rest.
pub fn count_of(text: &str) -> Option<(u32, &str)> {
    let bare = |text: &'_ str, word: &str| {
        text.get(..word.len()).is_some_and(|t| t.eq_ignore_ascii_case(word)).then_some(word.len())
    };
    let from = bare(text, "at least ").unwrap_or(0);
    let from =
        from + bare(&text[from..], "any ").filter(|_| bare(&text[from..], "any of ").is_none()).unwrap_or(0);
    let (number, rest) = text[from..].split_once(' ')?;
    let rest = &rest[bare(rest, "of ")?..];
    let words = ["any", "one", "two", "three", "four", "five", "six"];
    let word = words.iter().position(|w| number.eq_ignore_ascii_case(w)).map(|n| n.max(1) as u32);
    let number = word.or_else(|| number.parse().ok()).filter(|n| (1..100).contains(n))?;
    Some((number, rest.trim())).filter(|(_, rest)| !rest.is_empty())
}

/// Adds what is needed to a list. "2 of a, b and c" is one need, so while it is `open` the names
/// after it go into it.
pub fn add_needs(all: &mut Vec<String>, open: &mut bool, text: &str) {
    for name in names_in(text) {
        if count_of(&name).is_some() {
            *open = !name.contains(" or ");
        } else if let Some(last) = all.last_mut().filter(|_| *open) {
            *last += &format!(" or {name}");
            continue;
        }
        all.push(name);
    }
}

/// Whether a line ends in a colon and is only the title of those below it.
fn is_title(name: &str) -> bool {
    const TITLES: &[&str] = &[
        "devices",
        "hosts",
        "machines",
        "servers",
        "services",
        "networks",
        "vlans",
        "subnets",
        "containers",
        "vms",
        "virtual machines",
        "ports",
        "apps",
    ];
    TITLES.contains(&name.to_lowercase().as_str())
}

/// The word that a column or a "key: value" stands for, with nothing for one that says itself
/// what it is.
fn key_word(key: &str) -> Option<&'static str> {
    Some(match key.trim().to_lowercase().replace(['_', '-'], " ").as_str() {
        "ip" | "address" | "ip address" | "management ip" | "ipv4" => "address",
        "hostname" | "fqdn" | "dns" | "dns name" | "domain" => "hostname",
        "os" | "system" | "operating system" => "system",
        "role" | "purpose" | "function" => "role",
        "vendor" | "maker" | "manufacturer" | "make" => "maker",
        "model" => "model",
        "notes" | "note" | "comment" | "comments" | "description" => "note",
        "vlan" | "vlans" | "vlan id" => "vlan",
        "port" | "switch port" => "port",
        "needs" | "depends on" | "requires" => "needs",
        "reaches" | "may reach" => "reaches",
        "ram" | "memory" => "memory",
        "cpu" | "processor" => "cpu",
        "disk" | "disks" | "storage" => "disk",
        "gpu" | "graphics" => "gpu",
        "gateway" => "gateway",
        "size" => "size",
        "type" | "kind" | "what" | "speed" | "ports" | "range" | "subnet" | "cidr" | "network" | "wifi"
        | "ssid" => "",
        _ => return None,
    })
}

/// Whether "key: value" below a thing says something of it. Many of these words are what people
/// call things as well: "wifi: access point", "dns: Pi-hole", "storage: NAS". Then the value says
/// what the thing is, and a property has the form of one.
fn is_property(key: &str, value: &str) -> bool {
    let first = value.split([',', ';']).next().unwrap_or_default();
    let first = unquoted(first);
    let is_thing = || device_word(&first).is_some() || service_word(&first).is_some();
    match key.trim().to_lowercase().replace(['_', '-'], " ").as_str() {
        "gateway" => address(&first).is_some(),
        "ip" | "address" | "ip address" | "management ip" | "ipv4" => {
            address(&first).is_some()
                || matches!(first.to_lowercase().as_str(), "dhcp" | "dynamic" | "static")
        }
        "dns" | "dns name" | "domain" => host_like(&first) || address(&first).is_some(),
        "storage" => !is_thing() && hardware(&first).is_some(),
        "wifi" | "ssid" | "network" | "subnet" | "range" | "ports" | "port" | "switch port" | "speed"
        | "memory" | "disk" | "disks" | "graphics" | "gpu" => !is_thing(),
        _ => true,
    }
}

/// "wifi: Home, Home guests" below what gives it: the names of networks in the air, and not a remark.
fn wifi_names(key: &str, value: &str) -> Option<Vec<String>> {
    let key = key.trim().to_lowercase();
    if !matches!(key.as_str(), "wifi" | "ssid" | "ssids") || !is_property("wifi", value) {
        return None;
    }
    let says_how = |text: &str| {
        let text = text.trim().to_lowercase();
        let starts = text.starts_with(|c: char| c.is_ascii_digit())
            && (text.ends_with("ghz") || text.starts_with("802.11") || text.len() < 3);
        starts
            || matches!(text.as_str(), "yes" | "no" | "on" | "off" | "true" | "false" | "none" | "-" | "n/a")
    };
    let all = split(value, &[',', ';']);
    (!all.is_empty() && !all.iter().any(|name| says_how(name))).then_some(all)
}

/// Whether networks in the air come from such a thing. A laptop only uses them.
fn gives_wifi(kind: &DeviceType) -> bool {
    use DeviceType::{AccessPoint, Firewall, Generic, Modem, Ont, Router};
    matches!(kind, AccessPoint | Firewall | Generic | Modem | Ont | Router)
}

/// Whether a line that begins with it would not be read as a thing of this name.
pub fn has_a_meaning(name: &str) -> bool {
    is_title(name) || is_name_column(name) || key_word(name).is_some()
}

fn is_name_column(key: &str) -> bool {
    matches!(key.trim().to_lowercase().as_str(), "name" | "device" | "host" | "machine" | "service" | "vm")
}

/// Titles of columns that lists of a company have, and that nothing here has a field for.
fn is_other_column(key: &str) -> bool {
    const TITLES: &[&str] = &[
        "#",
        "id",
        "no",
        "nr",
        "tag",
        "asset",
        "asset tag",
        "asset no",
        "serial",
        "serial no",
        "serial number",
        "s/n",
        "location",
        "place",
        "site",
        "building",
        "floor",
        "room",
        "rack",
        "owner",
        "user",
        "username",
        "contact",
        "status",
        "state",
        "url",
        "link",
        "website",
        "mac",
        "mac address",
        "warranty",
        "bought",
        "purchased",
        "price",
        "cost",
        "remarks",
        "remark",
        "info",
        "comment",
        "connected to",
        "dept",
        "department",
    ];
    let key = key.trim().to_lowercase();
    TITLES.contains(&key.as_str()) || nexmap_model::is_secret_name(&key)
}

/// A value under its word.
fn with_key(key: &str, value: &str) -> String {
    let bare = value.trim().trim_matches(['[', ']']);
    let bare = unquoted(bare.trim_matches('\''));
    match key {
        "" => bare,
        // Those that need no word say more by themselves, as "16 GB DDR5".
        _ if bare.is_empty() || matches!(bare.as_str(), "-" | "n/a" | "none") => String::new(),
        "needs" | "reaches" => format!("{key} {bare}"),
        _ if bare.contains(',') => format!("{key} \"{bare}\""),
        _ => format!("{key} {bare}"),
    }
}

/// Without what only makes a list look like one, and how far in the rest is.
fn unbulleted(line: &str) -> (usize, &str) {
    let mut rest = line.trim_start();
    let own = line.len() - rest.len();
    for _ in 0..3 {
        let bare = rest.trim_start_matches(['-', '*', '+', '•', '–', '—', '·', '◦', '▪', '└', '├', '─', '│']);
        // "-5" and "*.example.net" are no bullets.
        if bare.len() < rest.len() && (bare.is_empty() || bare.starts_with(char::is_whitespace)) {
            rest = bare.trim_start();
        }
        let digits = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        let numbered = (1..=3).contains(&(rest.len() - digits.len()));
        if let Some(after) = digits.strip_prefix(['.', ')']).filter(|a| numbered && a.starts_with(' ')) {
            rest = after.trim_start();
        }
        for tick in ["[ ]", "[x]", "[X]"] {
            rest = rest.strip_prefix(tick).unwrap_or(rest).trim_start();
        }
    }
    (own, rest.trim())
}

/// The cells of a row, when a line is one: with tabs or bars in it, or with commas and no colon.
/// `"Printer ""Hall, left""",192.0.2.7` as a spreadsheet saves it: what stands in quotes is one
/// cell, and two quotes in it are one.
fn quoted_cells(line: &str) -> Option<Vec<String>> {
    let count = |mark: char| {
        let mut inside = false;
        line.chars()
            .filter(|c| {
                inside ^= *c == '"';
                !inside && *c == mark
            })
            .count()
    };
    let mark = ['\t', ';', ','].into_iter().max_by_key(|m| count(*m)).filter(|m| count(*m) > 0)?;
    let (mut out, mut cell, mut inside) = (Vec::new(), String::new(), false);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if inside && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' => inside = !inside,
            c if c == mark && !inside => out.push(std::mem::take(&mut cell).trim().to_owned()),
            c => cell.push(c),
        }
    }
    out.push(cell.trim().to_owned());
    Some(out)
}

fn cells(line: &str) -> Option<Vec<String>> {
    if let Some(inside) = line.trim().strip_prefix('|') {
        return Some(inside.trim_end_matches('|').split('|').map(|c| c.trim().to_owned()).collect());
    }
    if line.contains('\t') {
        return Some(line.split('\t').map(|c| c.trim().to_owned()).collect());
    }
    if colon(line).is_some() || line.starts_with('"') {
        return None;
    }
    for apart in [",", ";", " - ", " – ", " — ", "  "] {
        if line.contains(apart) {
            return Some(line.split(apart).map(|c| c.trim().to_owned()).collect());
        }
    }
    None
}

/// Where the name ends: a colon with a space after it, or one without after a plain word.
fn colon(text: &str) -> Option<usize> {
    let spaced = text
        .char_indices()
        .find(|(i, c)| *c == ':' && text[i + 1..].chars().next().is_none_or(char::is_whitespace));
    spaced.map(|(i, _)| i).or_else(|| {
        let at = text.find(':')?;
        let (head, rest) = (&text[..at], &text[at + 1..]);
        // Neither an address, nor a link, nor a port.
        let word = head.chars().any(char::is_alphabetic)
            && (!rest.contains(':') || head.chars().any(|c| c.is_alphabetic() && !c.is_ascii_hexdigit()))
            && !head.contains([',', '.', '/'])
            && !rest.starts_with(['/', ':']);
        word.then_some(at)
    })
}

/// Splits a list into lines with their depth.
pub fn lines(text: &str) -> List {
    let mut out: Vec<Line> = Vec::new();
    let mut beside: Vec<Beside> = Vec::new();
    // What has no word in it, such as a line of dashes, says nothing that could be lost.
    let mut pass = |at: usize, depth: usize, text: &str, what: &'static str| {
        let text = text.trim();
        if text.chars().any(char::is_alphanumeric) {
            beside.push(Beside { at, depth, text: text.to_owned(), what });
        }
    };
    // How far in the lines above are, and whether they are things rather than titles.
    let mut open: Vec<(usize, bool)> = Vec::new();
    let mut columns: Option<Vec<String>> = None;
    let text: String = text.chars().take(MOST_CHARS).collect();
    for (at, line) in text.lines().enumerate().take(MOST_LINES) {
        // A line that is all in bold is the title of those below it, unless they are further in.
        let bold = line.strip_prefix("**").and_then(|l| l.trim_end_matches([':', ' ']).strip_suffix("**"));
        let next = || text.lines().skip(at + 1).find(|l| !l.trim().is_empty());
        if bold.is_some_and(|b| !b.contains("**")) && next().is_some_and(|l| !l.starts_with([' ', '\t'])) {
            open.clear();
            pass(at, 0, bold.unwrap_or_default(), "A title. It is not added.");
            continue;
        }
        let line = line.trim_end().replace("**", "").replace('`', "").replace(['\u{201c}', '\u{201d}'], "\"");
        // Tabs before it are steps in, and tabs in it are columns.
        let front = line.len() - line.trim_start().len();
        let line = format!("{}{}", line[..front].replace('\t', "    "), &line[front..]);
        let (own, inside) = unbulleted(&line);
        if inside.is_empty() || inside.starts_with('#') {
            columns = columns.filter(|_| !inside.is_empty());
            pass(at, open.iter().filter(|o| o.1 && o.0 < own).count(), inside, "A remark. It is not added.");
            continue;
        }
        let below = open.iter().any(|o| o.1 && o.0 < own);
        let plain = if columns.is_some() { None } else { Some(loosen(inside, below)) };
        let (port, is_task) = plain.as_ref().map_or((None, false), |p| (p.port.clone(), p.is_task));
        if port.is_some() && plain.as_ref().is_some_and(|p| p.text.is_empty()) {
            // Nothing is in it.
            pass(at, open.iter().filter(|o| o.1 && o.0 < own).count(), inside, "Nothing is in it.");
            continue;
        }
        let inside = plain.as_ref().map_or(inside, |p| p.text.as_str());
        // In a list from a spreadsheet, and not in one that somebody types: `"A, B": switch`.
        let is_saved = inside.contains('"') && !is_task && (columns.is_some() || inside.contains("\"\""));
        let row = is_saved.then(|| quoted_cells(inside)).flatten();
        let row = if is_task { None } else { row.or_else(|| cells(inside)) };
        if let Some(row) = &row {
            if row.iter().all(|c| c.chars().all(|c| matches!(c, '-' | ':' | '=' | ' '))) {
                continue;
            }
            let known = |c: &String| is_name_column(c) || key_word(c).is_some();
            let heads = row.len() > 1 && row.iter().all(|c| c.is_empty() || known(c) || is_other_column(c));
            if heads && row.iter().any(|c| is_name_column(c)) {
                columns = Some(row.clone());
                pass(at, 0, &row.join(", "), "The titles of the columns below.");
                continue;
            }
        }
        while open.last().is_some_and(|o| o.0 >= own) {
            open.pop();
        }
        let depth = open.iter().filter(|o| o.1).count();
        let split_at = if row.is_none() && !inside.starts_with('"') { colon(inside) } else { None };
        // "ip: 10.0.0.5" below a thing is said of it.
        // Of what it is further in than, and not of what stands beside it.
        let of = out.iter().rposition(|l| l.depth < depth || l.is_keyed && l.depth == depth);
        if let (Some(i), Some(last)) = (split_at, of.filter(|_| depth > 0).and_then(|n| out.get_mut(n))) {
            let (key, value) = (&inside[..i], inside[i + 1..].trim());
            let of = last.said.iter().chain(&last.names).find_map(|t| device_word(t));
            if let Some(all) = wifi_names(key, value).filter(|_| of.is_none_or(|kind| gives_wifi(&kind))) {
                last.said.extend(all.iter().map(|name| format!("wifi {name}")));
                continue;
            }
            if let Some(word) = key_word(key).filter(|_| !value.is_empty() && is_property(key, value)) {
                last.said.extend(Some(with_key(word, value)).filter(|t| !t.is_empty()));
                continue;
            }
        }
        let titled = split_at.filter(|i| i + 1 == inside.len()).map_or(inside, |i| &inside[..i]);
        // Without a colon only when it stands over something.
        let over = || next().is_some_and(|l| l.len() - l.trim_start().len() > own);
        if is_title(titled) && (titled.len() < inside.len() || over()) {
            open.push((own, false));
            pass(at, depth, titled, "A title. It is not added.");
            continue;
        }
        open.push((own, true));
        let (mut quoted, mut tail) = (false, String::new());
        let (names, said) = if let Some(row) = row.as_ref().filter(|_| is_saved) {
            // A sign in such a name means nothing.
            quoted = true;
            of_row(row, columns.as_deref())
        } else if let Some(rest) = inside.strip_prefix('"').filter(|r| r.contains('"')) {
            let (name, rest) = rest.split_once('"').unwrap_or((rest, ""));
            let (before, after) = match colon(rest) {
                Some(i) => (&rest[..i], &rest[i + 1..]),
                None => rest.split_once(',').unwrap_or((rest, "")),
            };
            (quoted, tail) = (true, before.trim().to_owned());
            (vec![name.trim().to_owned()], split(after, &[',', ';']))
        } else if let Some(row) = row {
            of_row(&row, columns.as_deref())
        } else {
            let (head, rest) = match split_at {
                // "name: den" in a list of things with keys. "host: server" is one of that name.
                Some(i)
                    if is_name_column(&inside[..i])
                        && i + 1 < inside.len()
                        && !(matches!(
                            inside[..i].trim().to_lowercase().as_str(),
                            "host" | "machine" | "vm"
                        ) && device_word(inside[i + 1..].split(',').next().unwrap_or_default())
                            .is_some()) =>
                {
                    (&inside[i + 1..], "")
                }
                Some(i) => (&inside[..i], &inside[i + 1..]),
                None => (inside, ""),
            };
            // "den (10.0.0.5)"
            let (head, more) = match head.trim().strip_suffix(')').and_then(|h| h.rsplit_once('(')) {
                Some((name, more)) if !name.trim().is_empty() => (name, more),
                _ => (head, ""),
            };
            let names = split(&head.replace("->", ">").replace('\u{2192}', ">"), &['>']);
            (names, [split(more, &[',', ';']), split(rest, &[',', ';'])].concat())
        };
        let names: Vec<String> = names.into_iter().filter(|n| !n.is_empty()).collect();
        if names.is_empty() {
            open.pop();
            pass(at, depth, inside, "It has no name, so it is not added.");
            continue;
        }
        let is_word = depth > 0
            && !quoted
            && split_at
                .is_some_and(|i| !inside[i + 1..].trim().is_empty() && key_word(&inside[..i]).is_some());
        let is_keyed = split_at.is_some_and(|i| is_name_column(&inside[..i]));
        out.push(Line { at, depth, names, quoted, tail, said, port, is_task, is_word, is_keyed });
    }
    List { lines: out, beside }
}

/// The name in a row, and what the other cells say.
fn of_row(row: &[String], columns: Option<&[String]>) -> (Vec<String>, Vec<String>) {
    let columns = columns.filter(|c| c.len() >= row.len());
    let named = columns.and_then(|c| c.iter().position(|c| is_name_column(c))).unwrap_or(0);
    let mut name = row.get(named).cloned().unwrap_or_default();
    let mut said = Vec::new();
    let others = || row.iter().enumerate().filter(|(n, c)| *n != named && !c.is_empty());
    // A network has its number and its range beside its name.
    let range =
        others().find(|(_, c)| Cidr::parse(c).is_some_and(|r| c.contains('/') && r.to_string() == **c));
    let number = |c: &str| {
        let bare = c.to_lowercase();
        bare.trim_start_matches("vlan").trim().parse::<u16>().ok().filter(|n| (1..=4094).contains(n))
    };
    let mut taken = Vec::new();
    if let Some((n, range)) = range {
        let vlan = others().find_map(|(n, c)| Some((n, number(c)?)));
        if let Some((n, vlan)) = vlan {
            name += &format!(" {vlan}");
            taken.push(n);
        }
        name += &format!(" {range}");
        taken.push(n);
    }
    for (n, cell) in others().filter(|(n, _)| !taken.contains(n)) {
        let title = columns.map(|c| c[n].trim()).unwrap_or_default();
        // "4417" says nothing without its title.
        if is_other_column(title) && key_word(title).is_none() {
            let remark = matches!(title.to_lowercase().as_str(), "remarks" | "remark" | "info" | "comment");
            let text = if remark { cell.clone() } else { format!("{title} {cell}") };
            said.push(format!("note \"{}\"", text.replace('"', "'")));
            continue;
        }
        let key = key_word(title).unwrap_or_default();
        said.push(with_key(
            key,
            &if row.len() > 1 && columns.is_some() { cell.replace('"', "'") } else { cell.clone() },
        ));
    }
    let names = split(&name.replace("->", ">"), &['>']);
    (names, said.into_iter().filter(|t| !t.is_empty()).collect())
}
