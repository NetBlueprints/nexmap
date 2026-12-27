//! Reading a Docker Compose file: which services it starts, where they come from, the ports
//! they answer on, what they wait for, and where they keep their data.
//!
//! Passwords and keys live in such files, so the parts that hold them are thrown away as
//! they are met, before anything looks at them. What is read is only what is named here.

use std::{cell::Cell, collections::HashSet, rc::Rc};

use nexmap_model::{Document, Id, Need, Protocol, Service, ServicePort, Target};
use nexmap_services::{Kind, of_image};
use saphyr_parser::{Event, Parser};

use crate::{
    ImportError,
    limits::{
        MAX_COMPOSE_BYTES, MAX_COMPOSE_LIST, MAX_COMPOSE_SERVICES, MAX_NAME, MAX_NOTES, MAX_YAML_DEPTH,
        MAX_YAML_VALUES,
    },
    text,
};

/// A port as the file has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposePort {
    /// What others connect to. `None` for one that is only open to its neighbours.
    pub outside: Option<(u16, u16)>,
    pub inside: Option<u16>,
    pub protocol: Protocol,
}

/// Another service that has to be there first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposeNeed {
    /// Its place in [`Compose::services`].
    pub on: usize,
    pub optional: bool,
}

/// One service of the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComposeService {
    /// Its key in the file.
    pub name: String,
    /// Without its version, which is beside it.
    pub image: Option<String>,
    pub version: Option<String>,
    /// What the image is known to be.
    pub kind: Option<&'static Kind>,
    pub ports: Vec<ComposePort>,
    pub needs: Vec<ComposeNeed>,
    /// Folders and volumes, as "/srv/films → /films".
    pub folders: Vec<String>,
    pub networks: Vec<String>,
}

/// What a Compose file says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compose {
    /// The name of the project, if the file has one.
    pub name: Option<String>,
    pub services: Vec<ComposeService>,
    /// What was left out, and why, to be shown.
    pub left_out: Vec<String>,
}

/// A value of the file. Aliases share theirs, so that a file that repeats itself a billion
/// times takes no more room than it does on disk.
#[derive(Clone, Debug)]
enum Node {
    Nothing,
    Text(Rc<str>),
    List(Rc<Vec<Node>>),
    Map(Rc<Vec<(Rc<str>, Node)>>),
}

/// Fields of a service that may hold passwords, keys or commands with them. What is in them
/// is dropped as it is read.
const SECRET: [&str; 15] = [
    "environment",
    "env_file",
    "secrets",
    "configs",
    "command",
    "entrypoint",
    "labels",
    "build",
    "healthcheck",
    "credential_spec",
    "driver_opts",
    "args",
    "post_start",
    "pre_stop",
    "annotations",
];

/// Whether a text is worth reading as a Compose file.
pub fn looks_like_compose(text: &str) -> bool {
    let lines = text.lines().take(5_000);
    lines.into_iter().any(|l| {
        l.strip_prefix("services:").is_some_and(|rest| {
            rest.trim_start().is_empty() || rest.trim_start().starts_with(['#', '{', '&'])
        })
    })
}

/// Reads a Compose file, or pasted text.
pub fn read_compose(bytes: &[u8]) -> Result<Compose, ImportError> {
    if bytes.len() > MAX_COMPOSE_BYTES {
        return Err(ImportError::ComposeTooLarge { megabytes: bytes.len().div_ceil(1024 * 1024) });
    }
    let text = text::decode(bytes);
    let text = text.trim_start_matches('\u{feff}');
    if text.trim().is_empty() {
        return Err(ImportError::Empty);
    }
    let root = parse(text)?;
    let Some(listed) = root.get("services") else { return Err(ImportError::NoServices) };
    let listed = listed.entries();
    if listed.is_empty() {
        return Err(ImportError::NoServices);
    }
    if listed.len() > MAX_COMPOSE_SERVICES {
        return Err(ImportError::TooManyServices { limit: MAX_COMPOSE_SERVICES });
    }
    let mut left_out = LeftOut::default();
    for field in ["include", "extends"] {
        if root.get(field).is_some() {
            left_out.say(format!("\"{field}\" names other files, which NexMap does not read."));
        }
    }
    let keys: Vec<&str> = listed.iter().map(|(name, _)| &**name).collect();
    let services: Vec<ComposeService> =
        listed.iter().map(|(name, node)| service(name, node, &keys, &mut left_out)).collect();
    Ok(Compose {
        name: root.get("name").and_then(|n| n.text()).map(|n| cut(&filled(&n))).filter(|n| !n.is_empty()),
        services,
        left_out: left_out.lines,
    })
}

#[derive(Default)]
struct LeftOut {
    lines: Vec<String>,
}

impl LeftOut {
    fn say(&mut self, line: String) {
        if self.lines.len() < MAX_NOTES {
            self.lines.push(line);
        }
    }
}

fn cut(text: &str) -> String {
    text.trim().chars().filter(|c| !c.is_control()).take(MAX_NAME).collect()
}

fn service(name: &str, node: &Node, keys: &[&str], left_out: &mut LeftOut) -> ComposeService {
    let shown = cut(name);
    let field = |field: &str| node.get(field);
    let (image, version) = field("image").and_then(|n| n.text()).map_or((None, None), |i| image(&filled(&i)));
    if field("extends").is_some() {
        left_out.say(format!("{shown} takes part of itself from elsewhere, which NexMap does not read."));
    }

    let mut ports: Vec<ComposePort> = Vec::new();
    for item in field("ports").map(|n| n.items()).unwrap_or_default() {
        match read_port(&item) {
            Some(port) if ports.contains(&port) => {}
            Some(port) if ports.len() < MAX_COMPOSE_LIST => ports.push(port),
            Some(_) => {}
            None => left_out.say(format!("A port of {shown} could not be read.")),
        }
    }
    for item in field("expose").map(|n| n.items()).unwrap_or_default() {
        if let Some((numbers, protocol)) = item.text().and_then(|t| numbers(&filled(&t))) {
            let port = ComposePort { outside: None, inside: Some(numbers.0), protocol };
            let known = ports.iter().any(|p| p.inside == port.inside && p.protocol == port.protocol);
            if !known && ports.len() < MAX_COMPOSE_LIST {
                ports.push(port);
            }
        }
    }

    let mut needs: Vec<ComposeNeed> = Vec::new();
    let mut need = |on: &str, optional: bool, left_out: &mut LeftOut| {
        // A link may give the other a name of its own after a colon.
        let on = on.split(':').next().unwrap_or_default().trim();
        match keys.iter().position(|k| *k == on) {
            Some(at) if keys[at] != name => {
                if !needs.iter().any(|n| n.on == at) && needs.len() < MAX_COMPOSE_LIST {
                    needs.push(ComposeNeed { on: at, optional });
                }
            }
            Some(_) => {}
            None => left_out.say(format!("{shown} waits for {}, which is not in this file.", cut(on))),
        }
    };
    if let Some(on) = field("depends_on") {
        for (on, how) in on.entries() {
            need(&on, how.get("required").and_then(|r| r.text()).as_deref() == Some("false"), left_out);
        }
        for on in on.items() {
            if let Some(on) = on.text() {
                need(&on, false, left_out);
            }
        }
    }
    for link in field("links").map(|n| n.items()).unwrap_or_default() {
        if let Some(on) = link.text() {
            need(&on, false, left_out);
        }
    }
    // It has no network but that of the other, as behind a VPN.
    if let Some(mode) = field("network_mode").and_then(|n| n.text())
        && let Some(on) = mode.strip_prefix("service:")
    {
        need(on, false, left_out);
    }

    let mut folders: Vec<String> = Vec::new();
    for item in field("volumes").map(|n| n.items()).unwrap_or_default() {
        if let Some(folder) = folder(&item).filter(|f| !folders.contains(f))
            && folders.len() < MAX_COMPOSE_LIST
        {
            folders.push(folder);
        }
    }
    let mut networks: Vec<String> = Vec::new();
    if let Some(node) = field("networks") {
        let named = node.entries().into_iter().map(|(name, _)| name);
        let listed = node.items().into_iter().filter_map(|n| n.text());
        networks.extend(named.chain(listed).map(|n| cut(&n)).take(MAX_COMPOSE_LIST));
    }
    ComposeService {
        name: shown,
        kind: image.as_deref().and_then(of_image),
        image,
        version,
        ports,
        needs,
        folders,
        networks,
    }
}

/// An image and its version. Neither when it is not a plain name, as it may then hold a
/// password.
fn image(text: &str) -> (Option<String>, Option<String>) {
    // A version that is only in a variable says nothing.
    let text = text.trim();
    let text = text.find(":${").map_or(text, |i| &text[..i]);
    let (name, digest) = text.split_once('@').map_or((text, None), |(name, d)| (name, Some(d)));
    let plain = |t: &str| t.chars().all(|c| c.is_ascii_alphanumeric() || "._-/:".contains(c));
    let sound = digest.is_none_or(|d| d.split_once(':').is_some_and(|(how, _)| how.starts_with("sha")));
    if !sound || !plain(name) || name.contains("://") {
        return (None, None);
    }
    // A colon before the last slash is that of a port.
    let from = name.rfind('/').map_or(0, |i| i + 1);
    let (name, tag) = match name[from..].split_once(':') {
        Some((last, tag)) => (&name[..from + last.len()], Some(tag)),
        None => (name, None),
    };
    let some = |t: &str| Some(cut(t)).filter(|t| !t.is_empty());
    (some(name), tag.and_then(some))
}

/// "8000-8010/udp"
fn numbers(text: &str) -> Option<((u16, u16), Protocol)> {
    let (numbers, protocol) = text.trim().split_once('/').unwrap_or((text.trim(), "tcp"));
    let (first, last) = numbers.split_once('-').unwrap_or((numbers, numbers));
    let port = |t: &str| t.trim().parse::<u16>().ok().filter(|n| *n > 0);
    let (first, last) = (port(first)?, port(last)?);
    let protocol = Protocol::from(protocol.trim().to_ascii_lowercase());
    (first <= last && Protocol::ALL.contains(&protocol)).then_some(((first, last), protocol))
}

fn read_port(node: &Node) -> Option<ComposePort> {
    if let Some(text) = node.text() {
        let text = filled(&text);
        let (whole, protocol) = text.rsplit_once('/').unwrap_or((&text, "tcp"));
        // An address may stand before both, and one of IPv6 has colons of its own.
        let whole = whole.rsplit_once(']').map_or(whole, |(_, rest)| rest.trim_start_matches(':'));
        let mut parts = whole.rsplit(':');
        let (inside, protocol) = numbers(&format!("{}/{protocol}", parts.next()?))?;
        let outside = match parts.next().map(str::trim) {
            None | Some("") => None,
            Some(text) => Some(numbers(text)?.0),
        };
        return Some(ComposePort { outside, inside: Some(inside.0), protocol });
    }
    let one = |name: &str| node.get(name).and_then(|n| n.text()).map(|t| filled(&t));
    let ((inside, _), _) = numbers(&one("target")?)?;
    let outside = match one("published") {
        Some(text) if !text.trim().is_empty() => Some(numbers(&text)?.0),
        _ => None,
    };
    let protocol = Protocol::from(one("protocol").unwrap_or_else(|| "tcp".into()).to_ascii_lowercase());
    Protocol::ALL.contains(&protocol).then_some(ComposePort { outside, inside: Some(inside), protocol })
}

/// Where something is kept, and where it is seen. Nothing for a source that is an address,
/// which may have a password in it.
fn folder(node: &Node) -> Option<String> {
    let (from, to) = match node.text() {
        Some(text) => {
            let text = filled(&text);
            // `C:\data` has a colon that is no divider.
            let skip = usize::from(text.get(1..3).is_some_and(|t| t == ":\\" || t == ":/")) * 2;
            let (from, rest) = match text.get(skip..)?.split_once(':') {
                Some((from, rest)) => (format!("{}{from}", &text[..skip]), rest.to_owned()),
                None => (String::new(), text.clone()),
            };
            (from, rest.split(':').next().unwrap_or_default().to_owned())
        }
        None => {
            let one = |name: &str| node.get(name).and_then(|n| n.text()).map(|t| filled(&t));
            // What is only in memory is no data.
            if one("type").as_deref() == Some("tmpfs") {
                return None;
            }
            (one("source").unwrap_or_default(), one("target")?)
        }
    };
    let (from, to) = (cut(&from), cut(&to));
    // The way to Docker itself is no data either.
    if from.contains(['@']) || from.starts_with("//") || from.ends_with(".sock") || to.is_empty() {
        return None;
    }
    Some(if from.is_empty() { to } else { format!("{from} → {to}") })
}

/// Puts the usual value in the place of a variable: `${PORT:-8080}` is 8080. One without
/// stays as it is, and is then no number.
fn filled(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('$') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some(after) = rest.strip_prefix("$$") {
            out.push('$');
            rest = after;
        } else if let Some((inside, after)) = rest.strip_prefix("${").and_then(|r| r.split_once('}')) {
            let usual = inside.split_once('-').map(|(name, usual)| (name.trim_end_matches(':'), usual));
            match usual.filter(|(name, _)| name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')) {
                // One within another is beyond what is worth reading.
                Some((_, usual)) if !usual.contains('$') => out.push_str(usual),
                _ => {
                    let name: String =
                        inside.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                    out.push_str(&format!("${{{name}}}"));
                }
            }
            rest = after;
        } else {
            out.push('$');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

impl Node {
    fn text(&self) -> Option<Rc<str>> {
        if let Self::Text(text) = self { Some(text.clone()) } else { None }
    }

    /// The parts of a list. A single value stands for a list of one.
    fn items(&self) -> Vec<Self> {
        match self {
            Self::List(items) => items.iter().take(MAX_COMPOSE_LIST * 4).cloned().collect(),
            Self::Text(_) => vec![self.clone()],
            _ => Vec::new(),
        }
    }

    /// The fields of a map, those that it takes from others with `<<` included. Its own win.
    fn entries(&self) -> Vec<(Rc<str>, Self)> {
        let mut out: Vec<(Rc<str>, Self)> = Vec::new();
        let mut known: HashSet<Rc<str>> = HashSet::new();
        self.visit(&mut |key, value| {
            if known.insert(key.clone()) {
                out.push((key.clone(), value.clone()));
            }
            out.len() <= MAX_YAML_VALUES
        });
        out
    }

    fn get(&self, name: &str) -> Option<Self> {
        let found = Cell::new(None);
        self.visit(&mut |key, value| {
            let is_it = &**key == name;
            if is_it {
                found.set(Some(value.clone()));
            }
            !is_it
        });
        found.into_inner().filter(|n| !matches!(n, Self::Nothing))
    }

    /// Shows every field, one's own first, until told to stop. A map that is taken in by many
    /// ways is looked at once, whatever a file does to make it more.
    fn visit(&self, show: &mut dyn FnMut(&Rc<str>, &Self) -> bool) {
        let mut seen: HashSet<*const Vec<(Rc<str>, Self)>> = HashSet::new();
        let mut next = vec![self.clone()];
        while let Some(node) = next.pop() {
            match node {
                Self::Map(fields) => {
                    if !seen.insert(Rc::as_ptr(&fields)) {
                        continue;
                    }
                    for (key, value) in fields.iter() {
                        if &**key == "<<" {
                            next.push(value.clone());
                        } else if !show(key, value) {
                            return;
                        }
                    }
                }
                Self::List(nodes) if seen.len() < MAX_YAML_VALUES => {
                    // The first of a list of them wins, so it is looked at first.
                    next.extend(nodes.iter().rev().filter(|n| matches!(n, Self::Map(_))).cloned());
                }
                _ => {}
            }
        }
    }
}

/// A list or a map that has not come to its end.
struct Open {
    anchor: usize,
    /// Whether what is in it is dropped.
    secret: bool,
    what: Holds,
}

enum Holds {
    List(Vec<Node>),
    Map(Vec<(Rc<str>, Node)>, Option<Rc<str>>),
}

/// The first document of a file.
fn parse(text: &str) -> Result<Node, ImportError> {
    let mut parser = Parser::new_from_str(text);
    // By the numbers that the parser gives them. An alias within its own anchor finds none.
    let mut anchors: Vec<Node> = Vec::new();
    let mut open: Vec<Open> = Vec::new();
    let mut values = 0usize;
    while let Some(event) = parser.next_event() {
        let (event, _) = event.map_err(|e| ImportError::BadYaml { line: e.marker().line().max(1) })?;
        // What is under a key that may hold a secret is let go at once.
        let secret = open.last().is_some_and(|o| {
            o.secret || matches!(&o.what, Holds::Map(_, Some(key)) if SECRET.contains(&&**key))
        });
        let (anchor, node) = match event {
            Event::Alias(id) => (0, anchors.get(id).cloned().unwrap_or(Node::Nothing)),
            Event::Scalar(text, _, anchor, _) => {
                let node = if secret { Node::Nothing } else { Node::Text(Rc::from(&*text)) };
                (anchor, node)
            }
            Event::SequenceStart(..) | Event::MappingStart(..) if open.len() >= MAX_YAML_DEPTH => {
                return Err(ImportError::TooDeep { limit: MAX_YAML_DEPTH });
            }
            Event::SequenceStart(anchor, _) => {
                open.push(Open { anchor, secret, what: Holds::List(Vec::new()) });
                continue;
            }
            Event::MappingStart(anchor, _) => {
                open.push(Open { anchor, secret, what: Holds::Map(Vec::new(), None) });
                continue;
            }
            Event::SequenceEnd | Event::MappingEnd => match open.pop() {
                Some(Open { secret: true, anchor, .. }) => (anchor, Node::Nothing),
                Some(Open { anchor, what: Holds::List(items), .. }) => (anchor, Node::List(Rc::new(items))),
                Some(Open { anchor, what: Holds::Map(fields, _), .. }) => {
                    (anchor, Node::Map(Rc::new(fields)))
                }
                None => continue,
            },
            Event::Nothing | Event::StreamStart | Event::DocumentStart(_) => continue,
            Event::DocumentEnd | Event::StreamEnd => break,
        };
        values += 1;
        if values > MAX_YAML_VALUES {
            return Err(ImportError::TooManyElements { limit: MAX_YAML_VALUES });
        }
        if anchor > 0 {
            if anchors.len() <= anchor {
                anchors.resize(anchor + 1, Node::Nothing);
            }
            anchors[anchor] = node.clone();
        }
        match open.last_mut() {
            None => return Ok(node),
            Some(Open { what: Holds::List(items), .. }) => items.push(node),
            Some(Open { what: Holds::Map(fields, key), .. }) => match key.take() {
                Some(key) => fields.push((key, node)),
                // A key that is no word is a place to put its value, and no more.
                None => *key = Some(node.text().unwrap_or_else(|| Rc::from(""))),
            },
        }
    }
    Ok(Node::Nothing)
}

impl Compose {
    /// Adds services of the file to a design, on a device or on a service such as Docker.
    /// `chosen` are their places in [`Self::services`]. What the image is taken for is marked
    /// as a suggestion. Returns their ids.
    pub fn apply(&self, document: &mut Document, chosen: &HashSet<usize>, on: Option<&Target>) -> Vec<Id> {
        let on = on.filter(|t| document.has(t));
        let ids: Vec<Id> = self.services.iter().map(|_| Id::new()).collect();
        let mut out = Vec::new();
        for (i, from) in self.services.iter().enumerate().filter(|(i, _)| chosen.contains(i)) {
            let port = |p: &ComposePort| {
                let number = p.outside.map(|o| o.0).or(p.inside).unwrap_or(1);
                let kind = from.kind.iter().flat_map(|k| &k.ports);
                let named = kind
                    .filter(|k| Some(k.first) == p.inside && k.protocol == p.protocol)
                    .map(|k| k.what.to_owned())
                    .next();
                ServicePort {
                    to: p.outside.filter(|(first, last)| first != last).map(|o| o.1),
                    inside: p.inside.filter(|n| Some(*n) != p.outside.map(|o| o.0)),
                    name: named,
                    ..ServicePort::new(number, p.protocol.clone())
                }
            };
            let need = |n: &ComposeNeed| {
                let target = ids.get(n.on).filter(|_| chosen.contains(&n.on)).cloned();
                let other = self.services.get(n.on);
                let kind = other.and_then(|s| s.kind).map(|k| k.slug.to_owned());
                // Of one that nobody chose, its name is all there is to say.
                let role = kind.or_else(|| other.filter(|_| target.is_none()).map(|s| s.name.clone()));
                Need {
                    optional: n.optional.then_some(true),
                    role,
                    ..Need::new(target.into_iter().map(Target::service))
                }
            };
            let some = |words: &[String]| (!words.is_empty()).then(|| words.join(", "));
            let made = Service {
                id: ids[i].clone(),
                kind: from.kind.map(|k| k.slug.to_owned()),
                suggested: from.kind.map(|_| "kind".to_owned()).into_iter().collect(),
                runs_on: on.cloned().into_iter().collect(),
                ports: from.ports.iter().map(port).collect(),
                needs: from.needs.iter().map(need).collect(),
                data: some(&from.folders),
                network: some(&from.networks),
                image: from.image.clone(),
                version: from.version.clone(),
                ..Service::new(from.name.clone())
            };
            out.push(made.id.clone());
            document.services.insert(made);
        }
        out
    }
}
