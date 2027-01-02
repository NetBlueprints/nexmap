//! The words of a table of services: its headings, and what stands in one of its cells.

use nexmap_model::{Protocol, ServicePort};
use nexmap_services::{Kind, search};

use crate::{
    csv::{Field, Headings, heading_key},
    text::short,
};

/// The headings each field goes by, in the languages that such lists are written in most.
pub(crate) const HEADINGS: Headings = &[
    (
        Field::Name,
        &[
            "name",
            "service",
            "service_name",
            "services",
            "application",
            "application_name",
            "app",
            "app_name",
            "system",
            "system_name",
            "software",
            "program",
            "workload",
            "vm",
            "vm_name",
            "virtual_machine",
            "virtual_machine_name",
            "guest",
            "guest_name",
            "container",
            "dienst",
            "anwendung",
            "programm",
            "bezeichnung",
            "applicatie",
            "toepassing",
            "application_métier",
            "logiciel",
            "nom",
            "servicio",
            "aplicación",
            "nombre",
        ],
    ),
    (Field::Type, &["type", "kind", "category", "typ", "art", "kategorie", "soort", "tipo"]),
    (
        Field::RunsOn,
        &[
            "runs_on",
            "running_on",
            "hosted_on",
            "installed_on",
            "deployed_on",
            "host",
            "host_name",
            "vm_host",
            "esxi_host",
            "hypervisor",
            "node",
            "server",
            "server_name",
            "machine",
            "läuft_auf",
            "laeuft_auf",
            "installiert_auf",
            "maschine",
            "wirt",
            "draait_op",
            "serveur",
            "hébergé_sur",
            "tourne_sur",
            "servidor",
            "se_ejecuta_en",
            "hostname",
            "platform",
            "where",
            "location",
        ],
    ),
    (
        Field::MovesTo,
        &[
            "can_move_to",
            "moves_to",
            "failover_to",
            "failover_host",
            "standby_host",
            "secondary_host",
            "ausweichserver",
            "uitwijk",
        ],
    ),
    (
        Field::Needs,
        &[
            "needs",
            "depends_on",
            "dependencies",
            "dependency",
            "dependent_on",
            "requires",
            "required",
            "requirements",
            "relies_on",
            "prerequisites",
            "needs_to_work",
            "braucht",
            "benötigt",
            "benoetigt",
            "abhängig_von",
            "abhaengig_von",
            "abhängigkeiten",
            "voraussetzungen",
            "afhankelijk_van",
            "heeft_nodig",
            "dépend_de",
            "dépendances",
            "nécessite",
            "depende_de",
            "dependencias",
            "necesita",
            "connects_to",
            "uses",
        ],
    ),
    (
        Field::Better,
        &[
            "better_with",
            "works_better_with",
            "nice_to_have",
            "optional_needs",
            "optional_dependencies",
            "goes_on_without",
            "wünschenswert",
        ],
    ),
    (
        Field::Owner,
        &[
            "owner",
            "service_owner",
            "app_owner",
            "business_owner",
            "technical_owner",
            "owned_by",
            "looked_after_by",
            "responsible",
            "responsible_person",
            "maintainer",
            "maintained_by",
            "managed_by",
            "administrator",
            "contact",
            "contact_person",
            "person",
            "team",
            "who",
            "verantwortlich",
            "verantwortliche",
            "verantwortlicher",
            "zuständig",
            "zustaendig",
            "betreuer",
            "ansprechpartner",
            "besitzer",
            "eigenaar",
            "beheerder",
            "responsable",
        ],
    ),
    (
        Field::Priority,
        &[
            "priority",
            "prio",
            "criticality",
            "critical",
            "importance",
            "tier",
            "impact",
            "priorität",
            "prioritaet",
            "wichtigkeit",
            "kritikalität",
            "prioriteit",
            "priorité",
            "prioridad",
        ],
    ),
    (
        Field::StartOrder,
        &["start_again", "start_order", "startup_order", "boot_order", "restart_order", "startreihenfolge"],
    ),
    (
        Field::Address,
        &[
            "address",
            "url",
            "ip",
            "ip_address",
            "ipaddress",
            "ip_addresses",
            "addresses",
            "primary_ip",
            "primary_ip_address",
            "ipv4",
            "link",
            "web_address",
            "fqdn",
            "dns_name",
            "adresse",
            "ip_adresse",
            "adresse_ip",
            "ip_adres",
            "adres",
            "dirección",
            "dirección_ip",
        ],
    ),
    (Field::ServicePorts, &["ports", "port", "tcp_port", "tcp_ports", "listens_on", "puerto", "poort"]),
    (Field::Status, &["status", "state", "lifecycle", "powerstate", "power_state", "zustand", "estado"]),
    (
        Field::Notes,
        &[
            "notes",
            "note",
            "comment",
            "comments",
            "remark",
            "remarks",
            "description",
            "what_it_does",
            "purpose",
            "info",
            "bemerkung",
            "bemerkungen",
            "notiz",
            "notizen",
            "kommentar",
            "beschreibung",
            "zweck",
            "opmerking",
            "opmerkingen",
            "remarque",
            "remarques",
            "commentaire",
            "notas",
        ],
    ),
];

/// What a heading asks, where it is no name but a question: "Where does it live?"
const ASKED: [(&str, &[&str]); 4] = [
    ("runs_on", &["where", "wo", "waar", "où", "dónde"]),
    ("owner", &["who", "wer", "qui", "quién"]),
    ("priority", &["bad", "important", "critical", "matters", "wichtig"]),
    ("needs", &["needs", "need", "depends", "requires", "braucht"]),
];

/// The heading that one is meant as, such as "Dienst / Service" and "Server (host)".
pub(crate) fn heading(text: &str) -> String {
    let own = heading_key(text);
    let is_known = |key: &String| HEADINGS.iter().any(|(_, names)| names.contains(&key.as_str()));
    let mut parts = text.split(['/', '(', ')', ',', ':', '\n']).map(heading_key);
    match parts.find(is_known) {
        _ if is_known(&own) => own,
        Some(part) => part,
        None => {
            let asks = |(_, words): &&(&str, &[&str])| own.split('_').any(|w| words.contains(&w));
            ASKED.iter().find(asks).map_or(own.clone(), |(key, _)| (*key).to_owned())
        }
    }
}

/// Headings that nothing else has than a list of virtual machines.
const MACHINES: [&str; 6] =
    ["vm", "vm_name", "virtual_machine", "virtual_machine_name", "guest", "guest_name"];

pub(crate) fn is_machine_list(heading: &str) -> bool {
    MACHINES.contains(&heading)
}

/// Whether these headings are those of a table of services, and of nothing else.
pub(crate) fn are_these(keys: &[String]) -> bool {
    let has = |names: &[&str]| keys.iter().any(|k| names.contains(&k.as_str()));
    let of = |field: Field| HEADINGS.iter().find(|(f, _)| *f == field).map_or(&[][..], |(_, names)| *names);
    // What has two ends is a cable, and what has a maker or a number of its own is a device.
    if has(&["source", "from", "to", "target", "destination", "serial", "serial_number", "model", "vendor"]) {
        return false;
    }
    // "Uses" and "connects to" are said of devices and their cables as well.
    let needs = of(Field::Needs);
    let needs = has(&needs[..needs.len() - 2]);
    let place = has(&["runs_on", "running_on", "hosted_on", "läuft_auf"]);
    let is_network = has(&["cidr", "subnet", "prefix"]);
    if needs && place || (needs || place) && !is_network {
        return true;
    }
    if is_network {
        return false;
    }
    let names = of(Field::Name);
    let is_service = has(&names[1..13]) || has(&names[19..]);
    let on = has(&of(Field::RunsOn)[..23]);
    is_service && (on || has(of(Field::Owner)) || has(of(Field::Priority)) || has(of(Field::Address)))
        || has(&MACHINES) && (on || has(of(Field::Status)) || has(of(Field::Address)))
}

/// Where a table of services begins in some text, which may be a list that somebody types.
pub fn find_services(text: &str) -> Option<usize> {
    let is_known = |key: &String| HEADINGS.iter().any(|(_, names)| names.contains(&key.as_str()));
    let names_columns = |line: &str| {
        ['\t', ';', ','].iter().any(|mark| {
            let cells = line.split(*mark);
            let all = cells.clone().count();
            let known: Vec<String> =
                cells.map(|c| heading_key(c.trim_matches('"'))).filter(is_known).collect();
            all > 1 && (known.len() == all || known.len() > 2) && are_these(&known)
        })
    };
    let mut at = 0;
    for line in text.split_inclusive('\n').take(200) {
        let rest = &text[at + line.len()..];
        if names_columns(line.trim_end()) && !rest.trim().is_empty() {
            return Some(at);
        }
        at += line.len();
    }
    None
}

/// What people write where there is nothing to say.
pub(super) fn is_nothing(text: &str) -> bool {
    let text = text.trim().trim_matches(['(', ')', '.']).to_lowercase();
    const WORDS: [&str; 24] = [
        "", "-", "--", "–", "—", "/", "x", "none", "no", "nothing", "n/a", "na", "n.a", "null", "nil",
        "keine", "keiner", "kein", "nichts", "geen", "aucun", "aucune", "ninguno", "nada",
    ];
    WORDS.contains(&text.as_str())
}

/// What they write where they do not know it.
pub(super) fn is_open(text: &str) -> bool {
    let text = text.trim().trim_matches(['(', ')', '.']).to_lowercase();
    const WORDS: [&str; 12] = [
        "tbd",
        "tbc",
        "todo",
        "to do",
        "unknown",
        "not sure",
        "unclear",
        "unbekannt",
        "unklar",
        "onbekend",
        "inconnu",
        "desconocido",
    ];
    WORDS.contains(&text.as_str()) || !text.is_empty() && text.chars().all(|c| c == '?')
}

pub(super) fn is_internet(text: &str) -> bool {
    let text = text.trim().to_lowercase();
    let text = text.strip_prefix("the ").unwrap_or(&text);
    matches!(text, "internet" | "internet access" | "internet connection" | "wan")
}

/// Where something runs that nobody here has to keep alive.
pub(super) fn is_online(text: &str) -> bool {
    const WORDS: [&str; 9] =
        ["cloud", "saas", "online", "external", "extern", "hosted", "provider", "hoster", "web"];
    let text = text.trim().to_lowercase();
    let text = text.strip_prefix("the ").or(text.strip_prefix("in the ")).unwrap_or(&text);
    is_internet(text) || WORDS.contains(&text)
}

/// A cloud that has a name, which is worth keeping: much stops together with it.
pub(super) fn is_cloud(text: &str) -> bool {
    const NAMES: [&str; 10] = [
        "azure",
        "microsoft azure",
        "aws",
        "amazon web services",
        "microsoft 365",
        "m365",
        "office 365",
        "o365",
        "google cloud",
        "google workspace",
    ];
    NAMES.contains(&text.trim().to_lowercase().as_str())
}

/// The kind that a service called so is. The catalogue has general words for some makes as well,
/// as "ERP" for one of many, and those say nothing here.
pub(super) fn own_kind(name: &str) -> Option<&'static Kind> {
    let plain =
        |t: &str| t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let own = plain(name);
    kind_of(name).filter(|kind| {
        let mut letters =
            kind.name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).peekable();
        // "AD" and "mssql" are short for their names, letter by letter.
        let is_short =
            own.chars().next() == letters.peek().copied() && own.chars().all(|c| letters.any(|l| l == c));
        plain(kind.slug) == own || own.contains(&plain(kind.name)) || is_short && own != "wiki"
    })
}

/// The kind of service that a word names or may stand for.
pub(super) fn kind_of(text: &str) -> Option<&'static Kind> {
    let plain =
        |t: &str| t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let own = plain(text);
    if own == "vm" {
        return nexmap_services::find("virtual-machine");
    }
    let first = search(text, 1).into_iter().next().filter(|_| own.len() > 1)?;
    let is = |t: &str| plain(t) == own;
    (is(first.name) || is(first.slug) || first.also.iter().any(|a| is(a))).then_some(first)
}

/// One thing that is needed: a name, or several of which one will do.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Wanted {
    pub names: Vec<String>,
    /// They stood with strokes between them, which can mean either.
    pub stroke: bool,
    /// How many of them it takes, where that is more than one.
    pub least: u32,
    pub optional: bool,
    /// What stood in brackets.
    pub about: Option<String>,
}

/// The things in a cell, one by one. A text that `is_known` is one name, whatever is in it.
pub(super) fn wanted(cell: &str, is_known: &dyn Fn(&str) -> bool) -> Vec<Wanted> {
    if is_known(cell.trim()) {
        return vec![Wanted { names: vec![cell.trim().to_owned()], ..Wanted::default() }];
    }
    let mut out = Vec::new();
    for part in outside_brackets(cell, &[';', '\n', '\r', '•', '|']) {
        // A name with a comma in it stands between stronger marks.
        let is_name = is_known(part.trim());
        let mut pieces = if is_name { vec![part] } else { outside_brackets(&part, &[',']) };
        // "two of a, b, c" goes on to the end.
        let at = pieces.iter().position(|p| !is_known(p.trim()) && counted(p).is_some());
        let several = at.and_then(|at| Some((at, several_of(&pieces[at..], is_known)?)));
        if let Some((at, _)) = several {
            pieces.truncate(at);
        }
        out.extend(pieces.iter().flat_map(|piece| wanted_in(piece, is_known)));
        out.extend(several.into_iter().flat_map(|(_, all)| all));
    }
    out
}

/// What is needed by a piece of a cell that has no comma in it.
fn wanted_in(piece: &str, is_known: &dyn Fn(&str) -> bool) -> Vec<Wanted> {
    let (name, optional, about) = bare(piece);
    if is_nothing(&name) {
        return Vec::new();
    }
    let one = |names: Vec<String>| Wanted { names, optional, about: about.clone(), ..Wanted::default() };
    let each = |names: Vec<String>| names.into_iter().map(|n| one(vec![n])).collect();
    if is_known(&name) {
        return vec![one(vec![name])];
    }
    let either = between(&name, &EITHER);
    // "Point of sale" has the Dutch word for it in the middle.
    if either.len() > 1 && (!name.contains(" of ") || either.iter().any(|n| is_known(n))) {
        return vec![one(either)];
    }
    let several = between(&name, &BOTH);
    if several.len() > 1 && several.iter().any(|n| is_known(n)) {
        return each(several);
    }
    let strokes = strokes(&name);
    if strokes.len() > 1 && strokes.iter().any(|n| is_known(n)) {
        return vec![Wanted { stroke: true, ..one(strokes) }];
    }
    let words: Vec<String> = name.split_whitespace().map(str::to_owned).collect();
    if words.len() > 1 && words.iter().all(|n| is_known(n)) {
        return each(words);
    }
    vec![one(vec![name])]
}

const EITHER: [&str; 4] = [" or ", " oder ", " ou ", " of "];
const BOTH: [&str; 7] = [" and ", " und ", " et ", " en ", " y ", "&", "+"];

/// The text without this word before it, however that is written.
fn after<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let is_there = text.get(..word.len()).is_some_and(|t| t.eq_ignore_ascii_case(word));
    is_there.then(|| text[word.len()..].trim_start())
}

/// "at least two of DC01" as two, and the rest of it.
fn counted(piece: &str) -> Option<(u32, &str)> {
    const COUNTS: [&[&str]; 6] = [
        &["one", "any", "either", "eine", "einer", "eines", "een", "un", "une", "uno"],
        &["two", "zwei", "twee", "deux", "dos"],
        &["three", "drei", "drie", "trois", "tres"],
        &["four", "vier", "quatre", "cuatro"],
        &["five", "fünf", "vijf", "cinq", "cinco"],
        &["six", "sechs", "zes", "seis"],
    ];
    let text = piece.trim_start_matches(['-', '*', '•', '–', '·', '>', ' ']);
    if let Some(rest) = after(text, "either ") {
        return Some((1, after(rest, "of ").unwrap_or(rest)));
    }
    let ahead = ["at least ", "any ", "mindestens ", "minstens ", "au moins ", "al menos "];
    // "Any of" is a count, and "any two of" has one.
    let text =
        ahead.iter().find_map(|w| after(text, w).filter(|t| after(t, "of ").is_none())).unwrap_or(text);
    let (count, rest) = text.split_once(' ')?;
    let word = count.to_lowercase();
    let is_word = |all: &&[&str]| all.contains(&word.as_str());
    let named = || COUNTS.iter().position(is_word).map(|i| i as u32 + 1);
    let count = word.parse().ok().filter(|n| *n > 0).or_else(named)?;
    let rest = ["out of ", "of ", "von ", "van ", "de "].iter().find_map(|w| after(rest.trim_start(), w))?;
    let rest = ["these ", "these: "].iter().find_map(|w| after(rest, w)).unwrap_or(rest);
    Some((count, rest))
}

/// "two of a, b, c", if that is what these pieces say. `None` where it is only a name.
fn several_of(pieces: &[String], is_known: &dyn Fn(&str) -> bool) -> Option<Vec<Wanted>> {
    let (first, rest) = pieces.split_first()?;
    let (least, first) = counted(first)?;
    let mut all = Wanted::default();
    for piece in [first].into_iter().chain(rest.iter().map(String::as_str)) {
        let (name, optional, about) = bare(piece);
        all.optional |= optional;
        all.about = all.about.or(about);
        // ", or c"
        let parts = if is_known(&name) { vec![name] } else { between(&format!(" {name}"), &EITHER) };
        for part in parts {
            let parts = if is_known(&part) { vec![part] } else { between(&format!(" {part}"), &BOTH) };
            for part in parts {
                all.names.extend(if is_known(&part) { vec![part] } else { strokes(&part) });
            }
        }
    }
    all.names.retain(|n| !is_nothing(n));
    let known = all.names.iter().filter(|n| is_known(n)).count();
    // "One of a kind" is a name.
    let is_first = all.names.first().is_some_and(|n| is_known(n));
    if all.names.len() < 2 || !is_first && known * 2 <= all.names.len() {
        return None;
    }
    if least as usize >= all.names.len() {
        let each = all.names.iter().map(|n| Wanted { names: vec![n.clone()], ..all.clone() });
        return Some(each.collect());
    }
    all.least = least;
    Some(vec![all])
}

/// Splits at these signs where they are not between brackets.
fn outside_brackets(text: &str, at: &[char]) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut depth = 0usize;
    for (i, c) in text.char_indices() {
        match c {
            // One that is never closed begins nothing.
            '(' if text[i..].contains(')') => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 && at.contains(&c) {
            out.push(String::new());
        } else if let Some(last) = out.last_mut() {
            last.push(c);
        }
    }
    out
}

fn between(text: &str, at: &[&str]) -> Vec<String> {
    let mut out = vec![text.to_owned()];
    for sign in at {
        let parts = |t: &String| split_word(t, sign);
        out = out.iter().flat_map(parts).collect();
    }
    out.retain(|t| !t.is_empty());
    out
}

/// Splits at a word, however it is written.
fn split_word(text: &str, word: &str) -> Vec<String> {
    let lower = text.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut from = 0;
    for (at, _) in lower.match_indices(word) {
        out.push(text[from..at].trim().to_owned());
        from = at + word.len();
    }
    out.push(text[from..].trim().to_owned());
    out
}

/// "DC01/DC02" in its parts, and "DC01/02" as well. A link has strokes of its own.
pub(super) fn strokes(text: &str) -> Vec<String> {
    if text.contains("://") || !text.contains('/') {
        return vec![text.to_owned()];
    }
    let mut out: Vec<String> = Vec::new();
    for part in text.split('/').map(str::trim) {
        let is_number = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        let stem = out.first().map(|first| first.trim_end_matches(|c: char| c.is_ascii_digit()).to_owned());
        match stem {
            Some(stem) if is_number && !stem.is_empty() => out.push(format!("{stem}{part}")),
            _ => out.push(part.to_owned()),
        }
    }
    out.retain(|t| !t.is_empty());
    out
}

/// A name without its bullet, its brackets and what says that it is only wished for.
pub(super) fn bare(text: &str) -> (String, bool, Option<String>) {
    let mut name = text.trim().trim_start_matches(['-', '*', '•', '–', '·', '>']).trim();
    for word in ["needs ", "requires ", "braucht ", "benötigt "] {
        if name.get(..word.len()).is_some_and(|t| t.eq_ignore_ascii_case(word)) {
            name = name[word.len()..].trim();
        }
    }
    let (mut name, inside) =
        match name.split_once('(').and_then(|(name, rest)| Some((name, rest.split_once(')')?))) {
            Some((before, (inside, after))) if !before.trim().is_empty() => (
                format!("{} {}", before.trim(), after.trim()).trim().to_owned(),
                Some(inside.trim().to_owned()),
            ),
            _ => (name.to_owned(), None),
        };
    const WISHED: [&str; 6] =
        ["optional", "nice to have", "if possible", "optionel", "optioneel", "opcional"];
    let is_wish = |t: &str| WISHED.contains(&t.to_lowercase().as_str());
    let mut optional = false;
    for word in WISHED {
        let rest = name.to_lowercase().strip_suffix(word).map(|r| r.len());
        if let Some(rest) = rest.filter(|r| *r > 0).and_then(|r| name.get(..r)) {
            (name, optional) = (rest.trim_end_matches([' ', ':', '-', '–', ',']).to_owned(), true);
            break;
        }
    }
    let about = inside.filter(|t| {
        optional |= is_wish(t);
        !is_wish(t) && !t.is_empty()
    });
    // "DNS?" is the name all the same.
    let name = if is_open(&name) { name } else { name.trim_end_matches(['?', '.', ' ']).to_owned() };
    (name, optional, about)
}

/// A name in "Runs on", and what that is on in turn.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Spot {
    pub name: String,
    /// What it is on in turn, the nearest first, as far as the cell says.
    pub way: Vec<String>,
}

/// Where a cell says that something runs, the usual place first and then where it moves to.
pub(super) fn spots(cell: &str, is_known: &dyn Fn(&str) -> bool) -> Vec<Spot> {
    let plain = |name: &str| vec![Spot { name: name.to_owned(), way: Vec::new() }];
    if is_known(cell.trim()) {
        return plain(cell.trim());
    }
    let mut out = Vec::new();
    for piece in outside_brackets(cell, &[',', ';', '\n', '\r', '•', '|', '+', '&']) {
        let (name, _, _) = bare(&piece);
        if is_nothing(&name) || is_open(&name) {
            continue;
        }
        if is_known(&name) {
            out.extend(plain(&name));
            continue;
        }
        // From the machine to what is on it.
        let mut way: Vec<String> = name.split(['›', '>', '→']).map(|t| t.trim().to_owned()).collect();
        way.retain(|t| !t.is_empty());
        if way.len() < 2 {
            way = between(&name, &[" on ", " auf ", "@"]);
            way.reverse();
        }
        let parts = strokes(&name);
        if way.len() < 2 && parts.len() > 1 {
            // "pve3/docker" is a way, and "hv1/hv2" are two of a kind.
            if kind_of(&parts[parts.len() - 1]).is_some() {
                way = parts;
            } else if parts.iter().any(|p| is_known(p)) || nexmap_services::apart(&parts[0], &parts[1]) < 2 {
                out.extend(parts.iter().flat_map(|p| plain(p)));
                continue;
            }
        }
        match way.pop().filter(|_| !way.is_empty()) {
            Some(name) => out.push(Spot { name, way: way.into_iter().rev().collect() }),
            None => out.extend(plain(&name)),
        }
    }
    out
}

/// "443, 8080/tcp", "53 (UDP)" and "443/tcp the website" as ports, with what could not be read.
/// The ports in a cell, and the words that are none.
pub(super) fn ports(cell: &str) -> (Vec<ServicePort>, Vec<String>) {
    let (mut out, mut odd) = (Vec::<ServicePort>::new(), Vec::new());
    for piece in cell.split([',', ';', '\n', '+']) {
        let first = out.len();
        // "TCP 443"
        let mut ahead = None;
        for word in piece.split_whitespace() {
            let lower = word.trim_matches(['(', ')']).to_lowercase();
            let protocol = |t: &str| Protocol::ALL.iter().find(|p| p.as_str() == t).cloned();
            let (a, b) = lower.split_once(['/', ':']).unwrap_or((&lower, ""));
            // "tcp/443"
            let (number, kind) = if protocol(a).is_some() { (b, a) } else { (a, b) };
            let (from, to) = number.split_once('-').unwrap_or((number, ""));
            let from = from.parse::<u16>().ok().filter(|n| *n > 0 && out.len() < 100);
            if let Some(from) = from {
                // "53/udpp" is none that anybody knows, and no TCP either.
                let is_typo = ["tc", "ud", "sct", "icm"].iter().any(|t| kind.starts_with(t));
                let is_both = ["tcp/udp", "udp/tcp"].contains(&kind);
                if is_typo && protocol(kind).is_none() && !is_both {
                    odd.push(word.to_owned());
                    continue;
                }
                let kind = protocol(kind).or(ahead.clone()).unwrap_or(Protocol::Tcp);
                let end = to.parse::<u16>().ok().filter(|to| *to > from);
                // "90-80" says something else than 90.
                if !to.is_empty() && end.is_none() && to.parse() != Ok(from) {
                    odd.push(word.to_owned());
                    continue;
                }
                let to = end;
                out.push(ServicePort { to, ..ServicePort::new(from, kind) });
                if is_both {
                    out.push(ServicePort { to, ..ServicePort::new(from, Protocol::Udp) });
                }
                continue;
            }
            match (out[first..].last_mut(), protocol(&lower)) {
                (Some(last), Some(kind)) => last.protocol = Some(kind),
                (Some(last), None) => {
                    let name = last.name.take().map_or(String::new(), |n| n + " ") + word;
                    last.name = short(&name);
                }
                (None, Some(kind)) => ahead = Some(kind),
                (None, None) if lower.starts_with("port") => {}
                (None, None) => odd.push(word.to_owned()),
            }
        }
    }
    (out, odd)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(cell: &str) -> Vec<String> {
        let known = |t: &str| {
            ["DC01", "DC02", "Backup and restore", "Mail", "Files", "Files, old", "DNS"]
                .iter()
                .any(|k| k.eq_ignore_ascii_case(t))
        };
        let one = |w: Wanted| {
            let sign = if w.stroke { "/" } else { "|" };
            let least = if w.least > 1 { format!("{}: ", w.least) } else { String::new() };
            format!("{least}{}{}", w.names.join(sign), if w.optional { "?" } else { "" })
        };
        wanted(cell, &known).into_iter().map(one).collect()
    }

    #[test]
    fn a_cell_is_read_the_way_people_write_it() {
        for (cell, all) in [
            ("DNS, DC01; mail", &["DNS", "DC01", "mail"][..]),
            ("Backup and restore, DNS", &["Backup and restore", "DNS"]),
            ("DC01 and SQL", &["DC01", "SQL"]),
            ("Files, old; DNS", &["Files, old", "DNS"]),
            ("Rock & Roll", &["Rock & Roll"]),
            ("- DC01\n- Mail (optional)\n", &["DC01", "Mail?"]),
            ("DC01 or DC02", &["DC01|DC02"]),
            ("DC01/02", &["DC01/DC02"]),
            ("Point of sale", &["Point of sale"]),
            ("DC01 DC02 dns", &["DC01", "DC02", "dns"]),
            ("DNS (DC01, DC02)", &["DNS"]),
            ("none", &[]),
            ("n/a", &[]),
            ("DNS?", &["DNS"]),
            ("???", &["???"]),
            ("Printing - optional", &["Printing?"]),
            ("two of DC01, DC02, DNS; Mail", &["2: DC01|DC02|DNS", "Mail"]),
            ("DNS, 2 of DC01, DC02 or DC03", &["DNS", "2: DC01|DC02|DC03"]),
            ("twee van DC01/DC02/DC03 (optional)", &["2: DC01|DC02|DC03?"]),
            ("one of these: DC01, DC02", &["DC01|DC02"]),
            ("either DC01 or DC02", &["DC01|DC02"]),
            ("two of DC01, DC02", &["DC01", "DC02"]),
            ("One of everything", &["One of everything"]),
            ("One of a kind, DNS", &["One of a kind", "DNS"]),
        ] {
            assert_eq!(said(cell), all, "{cell}");
        }
    }

    #[test]
    fn a_place_may_be_a_way_or_several() {
        let is = |cell: &str| -> Vec<String> {
            let one = |s: Spot| s.way.iter().rev().map(|w| format!("{w}>")).collect::<String>() + &s.name;
            spots(cell, &|t: &str| t == "nas").into_iter().map(one).collect()
        };
        assert_eq!(is("pve3 › docker"), ["pve3>docker"]);
        assert_eq!(is("Docker on pve3"), ["pve3>Docker"]);
        assert_eq!(is("pve3/docker"), ["pve3>docker"]);
        assert_eq!(is("hv1/hv2"), ["hv1", "hv2"]);
        assert_eq!(is("SRV-APP (VM)"), ["SRV-APP"]);
        assert!(is("?").is_empty() && is("-").is_empty());
    }

    #[test]
    fn ports_are_read_with_their_protocol() {
        let (all, odd) = ports("443, 8000-8010/tcp, 53 (UDP), https");
        let all: Vec<String> = all.iter().map(super::super::port_in_words).collect();
        assert_eq!(all, ["443/tcp", "8000-8010/tcp", "53/udp"]);
        assert_eq!(odd, ["https"]);
        assert_eq!(ports("http, 90-80, 443-x, x").1, ["http", "90-80", "443-x", "x"]);
        assert_eq!(ports("tcp/22").0.len(), 1);
        let named = ports("443/tcp the website; 25").0;
        assert_eq!(ports("UDP port 161").0[0].protocol, Some(Protocol::Udp));
        assert_eq!((named.len(), named[0].name.as_deref()), (2, Some("the website")));
    }

    #[test]
    fn a_general_word_is_no_make() {
        let is = |name: &str| own_kind(name).map_or("", |k| k.slug);
        for name in ["ERP", "Single sign-on", "Remote desktop", "Printing", "Wiki"] {
            assert_eq!(is(name), "", "{name}");
        }
        for (name, slug) in [
            ("AD", "active-directory"),
            ("Postgres", "postgresql"),
            ("mssql", "microsoft-sql-server"),
            ("paperless", "paperless-ngx"),
        ] {
            assert_eq!(is(name), slug);
        }
    }

    #[test]
    fn a_table_is_told_from_a_list_that_is_typed() {
        for table in [
            "Service\tRuns on\tNeeds\nMail\tsrv1\tDNS",
            "Our apps\n\nDept;Application;Server;Requires\nFinance;ERP;vm1;DNS",
            "Name,Depends on\nMail,DNS",
        ] {
            assert!(find_services(table).is_some(), "{table}");
        }
        for list in [
            "ridge: server\n  Mail: needs DNS, runs on ridge\n  Files; needs mail",
            "Service, Needs",
            "Name\tType\tIP\nsw1\tswitch\t10.0.0.1",
            "",
        ] {
            assert_eq!(find_services(list), None, "{list}");
        }
    }

    #[test]
    fn headings_tell_services_from_devices_and_cables() {
        let is = |line: &str| are_these(&line.split(',').map(heading).collect::<Vec<_>>());
        for line in [
            "Service,Runs on,Needs",
            "Anwendung,Server,Verantwortlich",
            "VM,Host,IP",
            "Name,Depends on",
            "Dienst,Läuft auf,Benötigt",
            "Application,URL,Owner",
            "Application,Host,Port",
            "Dienst / Service,Server (host)",
            "Application,Where it lives,Who to call",
            "Name,Runs on,Subnet,Needs",
        ] {
            assert!(is(line), "{line}");
        }
        for line in [
            "Name,Type,IP",
            "Host,Port,VLAN",
            "Name,Model,Application,Owner",
            "From,To,Requires",
            "Device,Interface,Connects to",
            "System,Location",
            "Subnet,Service,Requires",
        ] {
            assert!(!is(line), "{line}");
        }
    }
}
