//! Reading a Docker Compose file: which services it starts, where they come from, the ports
//! they answer on, what they wait for, and where they keep their data.
//!
//! Passwords and keys live in such files, so the parts that hold them are thrown away as
//! they are met, before anything looks at them. What is read is only what is named here.

use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    rc::Rc,
};

use nexmap_model::{
    Care, Device, DeviceType, Document, Id, Need, Protocol, Service, ServicePort, Target, TargetKind,
    carries_others, hidden, secrets,
};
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

/// A folder that a service uses and that another machine shares.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FarFolder {
    /// The address or the name of that machine.
    pub host: String,
    /// The last part of the way to it, as "media".
    pub share: String,
}

/// Folders under the same place of a machine, such as `/mnt/nas`, where the folders of another
/// one are often put. The file does not say so, so somebody is asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mounted {
    /// The folder, or what several have in common.
    pub place: String,
    /// The services that use it, by their place in [`Compose::services`], with their folders.
    pub used: Vec<(usize, Vec<String>)>,
    /// Where they may be.
    pub device: Id,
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
    /// The name that the file gives its container.
    pub container: Option<String>,
    /// It has neither an image nor a way to build one, as in a file that adds to another one.
    is_part: bool,
    pub needs: Vec<ComposeNeed>,
    /// Folders and volumes, as "/srv/films → /films".
    pub folders: Vec<String>,
    /// Those that are on another machine.
    pub far: Vec<FarFolder>,
    pub networks: Vec<String>,
}

/// Whether a service of the file is in the design already.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum There {
    New,
    Same(Id),
    /// One of its name that may be it, or not. `another` when more speaks for a second one.
    Perhaps {
        id: Id,
        another: bool,
    },
}

/// How well a service of the design fits one of the file.
struct Fit<'a> {
    own: &'a Service,
    /// The file and the design name the same project or container.
    is_named: bool,
    /// Something speaks against it.
    is_odd: bool,
    /// How many services of the file it needs, or is needed by.
    joined: usize,
    /// It is only joined to services that are not in the file.
    is_elsewhere: bool,
}

/// What a Compose file says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compose {
    /// The name of the project, if the file has one.
    pub name: Option<String>,
    pub services: Vec<ComposeService>,
    /// What was left out, and why, to be shown.
    pub left_out: Vec<String>,
    /// Its remarks and names, in which a machine may be named.
    words: Vec<String>,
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

/// Whether a text is a Compose file or a part of one, also with other words before it or with
/// its lines moved about.
pub fn looks_like_compose(text: &str) -> bool {
    let (mut titled, mut images, mut others) = (false, 0, 0);
    for line in text.lines().take(5_000) {
        let Some((key, value)) = key_of(line) else { continue };
        let empty = value.is_empty() || value.starts_with(['#', '{', '&']);
        titled |= key == "services" && empty;
        images += usize::from(matches!(key, "image" | "build") && !value.is_empty());
        others += usize::from(matches!(
            key,
            "ports"
                | "volumes"
                | "environment"
                | "depends_on"
                | "restart"
                | "networks"
                | "container_name"
                | "command"
        ));
    }
    titled && (images > 0 || others > 0) || images > 1 || images > 0 && others > 0
}

/// The key of a line of YAML, and what stands after it.
fn key_of(line: &str) -> Option<(&str, &str)> {
    let line = line.trim().trim_start_matches("- ").trim_start();
    let (key, value) = line.split_once(':')?;
    let key = key.trim().trim_matches(['"', '\'']);
    let sound = !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || "_-.<".contains(c));
    (sound && (value.is_empty() || value.starts_with(char::is_whitespace))).then_some((key, value.trim()))
}

/// The same file with every line where it belongs, when it cannot be read as it is: a part
/// of one, one with words before it, or one whose spaces were lost on the way.
fn mended(text: &str) -> Option<String> {
    const LISTS: [&str; 5] = ["ports", "expose", "volumes", "depends_on", "links"];
    const ONES: [&str; 8] = ["image", "network_mode", "o", "device", "type", "source", "target", "published"];
    const OTHERS: [&str; 34] = [
        "environment",
        "env_file",
        "restart",
        "container_name",
        "command",
        "entrypoint",
        "labels",
        "networks",
        "healthcheck",
        "cap_add",
        "cap_drop",
        "devices",
        "driver",
        "driver_opts",
        "deploy",
        "build",
        "privileged",
        "user",
        "hostname",
        "logging",
        "security_opt",
        "sysctls",
        "tmpfs",
        "dns",
        "extra_hosts",
        "secrets",
        "configs",
        "profiles",
        "init",
        "tty",
        "stdin_open",
        "working_dir",
        "shm_size",
        "<<",
    ];
    /// A name with the lists and the single values under it.
    type Found<'a> = (&'a str, Vec<(&'a str, Vec<&'a str>)>);
    let mut found: Vec<Found> = Vec::new();
    // The list that lines with a dash belong to. `None` under what is left out.
    let mut list: Option<&str> = None;
    let clean = |t: &str| !t.contains('"') && !t.contains('\n');
    let all: Vec<&str> = text.lines().take(20_000).collect();
    for (at, line) in all.iter().enumerate() {
        let bare = line.trim();
        if bare.is_empty() || bare.starts_with('#') {
            continue;
        }
        if let Some(item) = bare.strip_prefix('-') {
            let item = item.split(" #").next().unwrap_or_default().trim().trim_matches(['"', '\'']);
            if let (Some(list), Some((_, fields))) = (list, found.last_mut())
                && clean(item)
                && let Some((_, items)) = fields.iter_mut().rev().find(|f| f.0 == list)
            {
                items.push(item);
            }
            continue;
        }
        let Some((key, value)) = key_of(bare) else { continue };
        let value = value.split(" #").next().unwrap_or_default().trim();
        if ONES.contains(&key) {
            list = None;
            if let Some((_, fields)) = found.last_mut() {
                let value = value.trim_matches(['"', '\'']);
                if clean(value) && !value.is_empty() {
                    fields.push((key, vec![value]));
                }
            }
        } else if key == "volumes" && value.is_empty() && !line.starts_with([' ', '\t']) {
            // The list at the end, of which each has a name of its own.
            list = None;
        } else if LISTS.contains(&key) {
            list = Some(key);
            if let Some((_, fields)) = found.last_mut() {
                let inline =
                    value.trim_matches(['[', ']']).split(',').map(|t| t.trim().trim_matches(['"', '\'']));
                fields.push((key, inline.filter(|t| !t.is_empty() && clean(t)).collect()));
            }
        } else if OTHERS.contains(&key)
            || key.starts_with("x-")
            || matches!(key, "services" | "version" | "name")
        {
            list = None;
        } else if (value.is_empty() || value.starts_with('&'))
            && all[at + 1..].iter().find(|l| !l.trim().is_empty()).and_then(|l| key_of(l)).is_some_and(
                |(next, _)| {
                    ONES.contains(&next) && next != "type"
                        || LISTS.contains(&next)
                        || OTHERS.contains(&next) && !(next == "restart" && list == Some("depends_on"))
                },
            )
        {
            list = None;
            found.push((key, Vec::new()));
        } else if let (Some("depends_on"), Some((_, fields))) = (list, found.last_mut())
            && value.is_empty()
            && let Some((_, items)) = fields.last_mut()
        {
            items.push(key);
        }
    }
    let has = |own: &Found, key: &str| own.1.iter().any(|f| f.0 == key);
    let mut out = String::from("services:\n");
    for own in found.iter().filter(|f| has(f, "image")) {
        out += &format!("  {}:\n", own.0);
        for (key, items) in &own.1 {
            match items.as_slice() {
                [one] if matches!(*key, "image" | "network_mode") => {
                    out += &format!("    {key}: \"{one}\"\n")
                }
                items if LISTS.contains(key) => {
                    let items: Vec<String> =
                        items.iter().map(|t| format!("\"{}\"", t.replace('\\', "\\\\"))).collect();
                    out += &format!("    {key}: [{}]\n", items.join(", "));
                }
                _ => {}
            }
        }
    }
    if out.lines().count() < 2 {
        return None;
    }
    out += "volumes:\n";
    for own in found.iter().filter(|f| has(f, "device") || has(f, "o")) {
        out += &format!("  {}:\n    driver_opts:\n", own.0);
        for (key, items) in own.1.iter().filter(|(k, _)| matches!(*k, "o" | "device" | "type")) {
            out += &format!("      {key}: \"{}\"\n", items.first().copied().unwrap_or_default());
        }
    }
    Some(out)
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
    type Whole = (Node, Vec<(Rc<str>, Node)>);
    let mut has_more = false;
    let mut whole = |text: &str| -> Result<Whole, ImportError> {
        let (root, more) = parse(text)?;
        has_more = more;
        let listed = root.get("services").map(|n| n.entries()).unwrap_or_default();
        let sound = listed.iter().any(|(_, n)| matches!(n, Node::Map(_)));
        if sound { Ok((root, listed)) } else { Err(ImportError::NoServices) }
    };
    let mut is_mended = false;
    let (root, mut listed) = whole(text).or_else(|why| {
        // What is too deep or too much stays that, however it is read.
        let may = matches!(why, ImportError::BadYaml { .. } | ImportError::NoServices);
        let again = mended(text).filter(|_| may && looks_like_compose(text)).and_then(|t| whole(&t).ok());
        is_mended = again.is_some();
        again.ok_or(why)
    })?;
    if listed.len() > MAX_COMPOSE_SERVICES {
        return Err(ImportError::TooManyServices { limit: MAX_COMPOSE_SERVICES });
    }
    let mut left_out = LeftOut::default();
    if is_mended {
        left_out.say(
            "It is not a whole file, or its spaces are off. It was read line by line, so look it over."
                .into(),
        );
    }
    if has_more {
        left_out.say("Only the first part is read. After the line \"---\" another one begins.".into());
    }
    if let Some(Node::Map(all)) = root.get("services") {
        let twice = |(at, (name, _)): &(usize, &(Rc<str>, Node))| all[..*at].iter().any(|o| o.0 == *name);
        let mut names: Vec<String> = all.iter().enumerate().filter(twice).map(|(_, o)| cut(&o.0)).collect();
        names.dedup();
        for name in names.iter().filter(|n| !n.is_empty()) {
            left_out.say(format!("{name} is in the file more than once. Only the first one is read."));
        }
    }
    let named = listed.len();
    listed.retain(|(name, _)| !cut(name).is_empty());
    if listed.len() < named {
        left_out.say("A service without a name is left out.".into());
    }
    let shares = shares(&root);
    for field in ["include", "extends"] {
        if root.get(field).is_some() {
            left_out.say(format!("\"{field}\" names other files, which NexMap does not read."));
        }
    }
    let keys: Vec<&str> = listed.iter().map(|(name, _)| &**name).collect();
    let boxes: Vec<Option<String>> = listed.iter().map(|(_, node)| word(node, "container_name")).collect();
    let services: Vec<ComposeService> = listed
        .iter()
        .map(|(name, node)| service(name, node, (&keys, &boxes), &shares, &mut left_out))
        .collect();
    Ok(Compose {
        name: word(&root, "name"),
        services,
        left_out: left_out.lines,
        words: text
            .lines()
            .filter_map(|l| l.split_once('#'))
            .map(|(_, words)| words.chars().take(300).collect::<String>().to_lowercase())
            .chain(root.get("name").and_then(|n| n.text()).map(|n| n.to_lowercase()))
            .take(200)
            .collect(),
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

/// The name of a project or a container. One that is only in a variable says nothing.
fn word(node: &Node, field: &str) -> Option<String> {
    let text = cut(&filled(&node.get(field)?.text()?));
    let plain = |c: char| c.is_ascii_alphanumeric() || "_.-".contains(c);
    (!text.is_empty() && text.chars().all(plain)).then_some(text)
}

/// The volumes of the file that are on another machine, by their names, and the folder there.
struct Shares {
    by_name: HashMap<String, (FarFolder, String)>,
}

/// `//server/share` or `server:/share`
fn far_folder(host: &str, path: &str) -> Option<FarFolder> {
    let host = host.trim().trim_matches(['[', ']']);
    let sound = !host.is_empty()
        && host.len() < 254
        && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-_:".contains(c));
    let share = path.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
    sound.then(|| FarFolder { host: cut(host), share: cut(share) })
}

/// `//name:password@server/share` as its server and its way.
fn from_path(text: &str) -> Option<(String, String)> {
    let text = text.replace('\\', "/");
    let text = text.strip_prefix("smb:").or_else(|| text.strip_prefix("cifs:")).unwrap_or(&text);
    if let Some(rest) = text.strip_prefix("//") {
        let (host, path) = rest.split_once('/')?;
        return Some((host.rsplit('@').next().unwrap_or_default().to_owned(), format!("/{path}")));
    }
    let (host, path) = text.split_once(":/")?;
    // `C:/data` is no server.
    (host.len() > 1 && !host.starts_with(['.', '/', '~'])).then(|| (host.to_owned(), format!("/{path}")))
}

fn shares(root: &Node) -> Shares {
    let mut by_name = HashMap::new();
    for (name, node) in root.get("volumes").map(|n| n.entries()).unwrap_or_default() {
        let Some(opts) = node.get("driver_opts") else { continue };
        let one = |key: &str| opts.get(key).and_then(|n| n.text()).map(|t| filled(&t)).unwrap_or_default();
        let device = one("device");
        let path = device.strip_prefix(':').map(str::to_owned);
        let (own, path) = match (path, from_path(&device)) {
            (Some(path), _) => (None, path),
            (None, Some((host, path))) => (Some(host), path),
            _ => (None, device.clone()),
        };
        // Where both are said, the address is the one that is asked.
        let host = Some(address_in(&one("o"))).filter(|h| !h.is_empty()).or(own);
        if let Some(folder) = host.and_then(|h| far_folder(&h, &path)) {
            by_name.insert(name.to_string(), (folder, path.trim_end_matches('/').to_owned()));
        }
    }
    Shares { by_name }
}

impl Shares {
    /// The machine that a volume or a folder of a service is on, if that is another one.
    fn of(&self, from: &str) -> Option<FarFolder> {
        if let Some((folder, _)) = self.by_name.get(from) {
            return Some(folder.clone());
        }
        if let Some((host, path)) = from_path(from) {
            return far_folder(&host, &path);
        }
        // A folder below one that a volume names is on the same machine.
        let within = |path: &str| path.len() > 1 && (from == path || from.starts_with(&format!("{path}/")));
        self.by_name.values().find(|(_, path)| within(path)).map(|(folder, path)| FarFolder {
            share: if from == path {
                folder.share.clone()
            } else {
                cut(from.rsplit('/').next().unwrap_or_default())
            },
            ..folder.clone()
        })
    }
}

fn service(
    name: &str,
    node: &Node,
    (keys, boxes): (&[&str], &[Option<String>]),
    shares: &Shares,
    left_out: &mut LeftOut,
) -> ComposeService {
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
    } else if let Some(mode) = field("network_mode").and_then(|n| n.text())
        && let Some(on) = mode.strip_prefix("container:")
    {
        match boxes.iter().position(|b| b.as_deref() == Some(on)) {
            Some(at) => need(keys[at], false, left_out),
            None => left_out.say(format!(
                "{shown} uses the network of the container {}, which is not in this file.",
                cut(&hidden(on))
            )),
        }
    }
    for from in field("volumes_from").map(|n| n.items()).unwrap_or_default() {
        if let Some(from) = from.text() {
            let from = from.trim_start_matches("container:");
            let from = cut(&hidden(from.split(':').next().unwrap_or_default()));
            left_out.say(format!("{shown} uses the folders of {from}. Which these are is not read."));
        }
    }

    let mut folders: Vec<String> = Vec::new();
    for item in field("volumes").map(|n| n.items()).unwrap_or_default() {
        if let Some(place) = written(&item)
            && (place.contains('@') || !secrets(&place, Care::Strict).is_empty())
        {
            left_out.say(format!(
                "The folder {} of {shown} is left out: there is what looks like a sign-in or a password in it.",
                known_part(&place)
            ));
            continue;
        }
        if let Some(folder) = folder(&item).filter(|f| !folders.contains(f))
            && folders.len() < MAX_COMPOSE_LIST
        {
            folders.push(folder);
        }
    }
    let mut far: Vec<FarFolder> = Vec::new();
    for item in field("volumes").map(|n| n.items()).unwrap_or_default() {
        if let Some(folder) = source(&item).and_then(|from| shares.of(&from))
            && !far.contains(&folder)
        {
            far.push(folder);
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
        container: word(node, "container_name"),
        is_part: image.is_none()
            && !node.entries().iter().any(|(key, _)| matches!(&**key, "image" | "build")),
        kind: image.as_deref().and_then(of_image),
        image,
        version,
        ports,
        needs,
        folders,
        far,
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

/// The place on the outside of a volume, as it is written.
fn source(node: &Node) -> Option<String> {
    match node.text() {
        Some(text) => {
            let text = by_name(&text);
            // `//server/share:/x` and `server:/share:/x` have more than one colon or none that counts.
            let parts = text
                .trim_end_matches(":ro")
                .trim_end_matches(":rw")
                .trim_end_matches(":z")
                .trim_end_matches(":Z");
            parts.rsplit_once(':').map(|(from, _)| from.to_owned())
        }
        None => node.get("source").and_then(|n| n.text()).map(|t| by_name(&t)),
    }
}

/// A volume as it is written, in one line.
fn written(node: &Node) -> Option<String> {
    match node.text() {
        Some(text) => Some(by_name(&text)),
        None => {
            let one = |name: &str| node.get(name).and_then(|n| n.text()).map(|t| by_name(&t));
            Some([one("source"), one("target")].into_iter().flatten().collect::<Vec<_>>().join(":"))
        }
    }
}

/// What may be said of one with a sign-in in it: without what is before the sign, or what looks
/// like a password.
fn known_part(place: &str) -> String {
    let (whole, place) = (place, hidden(place));
    if !place.contains(char::is_alphanumeric) {
        // At least where it is seen.
        return format!("…:{}", cut(&hidden(whole.rsplit(':').next().unwrap_or_default())));
    }
    let place = place.rsplit_once('@').map_or(place.clone(), |(_, host)| format!("…{host}"));
    cut(&place)
}

/// Where something is kept, and where it is seen. Nothing for a source that is an address,
/// which may have a password in it.
fn folder(node: &Node) -> Option<String> {
    let (from, to) = match node.text() {
        Some(text) => {
            let text = by_name(&text);
            // Nobody keeps anything in `PASS=x`, and a server may have its sign-in in front.
            if text.contains('@') || !secrets(&text, Care::Strict).is_empty() {
                return None;
            }
            // `C:\data` has a colon that is no divider.
            let skip = usize::from(text.get(1..3).is_some_and(|t| t == ":\\" || t == ":/")) * 2;
            let (from, rest) = match text.get(skip..)?.split_once(':') {
                Some((from, rest)) => (format!("{}{from}", &text[..skip]), rest.to_owned()),
                None => (String::new(), text.clone()),
            };
            (from, rest.split(':').next().unwrap_or_default().to_owned())
        }
        None => {
            let one = |name: &str| node.get(name).and_then(|n| n.text()).map(|t| by_name(&t));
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

/// A text with its variables by their names: `${DATA:-x}` is `${DATA}`. What a folder is
/// called by default may be anything, a password too.
fn by_name(text: &str) -> String {
    put(text, false)
}

/// Puts the usual value in the place of a variable: `${PORT:-8080}` is 8080. One without
/// stays as it is, and is then no number.
fn filled(text: &str) -> String {
    put(text, true)
}

fn put(text: &str, usual_values: bool) -> String {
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
                Some((_, usual)) if usual_values && !usual.contains('$') => out.push_str(usual),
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
    /// Whether it says where a volume is and how it is opened.
    options: bool,
    what: Holds,
}

enum Holds {
    List(Vec<Node>),
    Map(Vec<(Rc<str>, Node)>, Option<Rc<str>>),
}

/// Of the options of a mount only the address: a name and a password may stand beside it.
fn address_in(options: &str) -> String {
    let address = options.split(',').find_map(|o| o.trim().strip_prefix("addr="));
    address.unwrap_or_default().trim().to_owned()
}

/// `//name:password@server/share` without the name and the password.
fn at_server(text: &str) -> Option<String> {
    let (host, path) = from_path(text)?;
    Some(format!("//{host}{path}"))
}

/// The first document of a file, and whether there is another one.
fn parse(text: &str) -> Result<(Node, bool), ImportError> {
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
        // Of a volume, where it is stays, and with whose password it is opened goes.
        let in_options = open.last().is_some_and(|o| o.options);
        let option = open.last().and_then(|o| match &o.what {
            Holds::Map(_, key) if o.options => Some(key.as_deref().unwrap_or_default().to_owned()),
            _ => None,
        });
        let secret = secret || in_options;
        let (anchor, node) = match event {
            Event::Alias(id) => {
                let node = anchors.get(id).cloned().unwrap_or(Node::Nothing);
                // A value from elsewhere is no name of a network or a volume.
                let list = open.len().checked_sub(2).map(|i| (&open[i].what, &open[i + 1].what));
                let is_name = matches!(list, Some((Holds::Map(_, Some(key)), Holds::List(_)))
                    if matches!(&**key, "networks" | "volumes"));
                (0, if is_name && matches!(node, Node::Text(_)) { Node::Nothing } else { node })
            }
            Event::Scalar(text, _, anchor, _) => {
                let kept = match option.as_deref() {
                    Some("o") => Some(format!("addr={}", address_in(&text))),
                    // The next key.
                    Some("" | "type") => Some(text.to_string()),
                    Some("device") => {
                        at_server(&text).or_else(|| Some(text.to_string()).filter(|t| !t.contains('@')))
                    }
                    _ => (!secret).then(|| text.to_string()),
                };
                (anchor, kept.map_or(Node::Nothing, |t| Node::Text(Rc::from(t))))
            }
            Event::SequenceStart(..) | Event::MappingStart(..) if open.len() >= MAX_YAML_DEPTH => {
                return Err(ImportError::TooDeep { limit: MAX_YAML_DEPTH });
            }
            Event::SequenceStart(anchor, _) => {
                open.push(Open { anchor, secret, options: false, what: Holds::List(Vec::new()) });
                continue;
            }
            Event::MappingStart(anchor, _) => {
                let options = open.last().is_some_and(|o| {
                    !o.secret && matches!(&o.what, Holds::Map(_, Some(key)) if &**key == "driver_opts")
                });
                open.push(Open {
                    anchor,
                    secret: secret && !options,
                    options,
                    what: Holds::Map(Vec::new(), None),
                });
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
            None => {
                // After its own end, the beginning of the next, which may have nothing in it.
                let mut rest = std::iter::from_fn(|| parser.next_event()).skip(2);
                let more = matches!(rest.next(), Some(Ok((Event::MappingStart(..), _))));
                return Ok((node, more));
            }
            Some(Open { what: Holds::List(items), .. }) => items.push(node),
            Some(Open { what: Holds::Map(fields, key), .. }) => match key.take() {
                Some(key) => fields.push((key, node)),
                // A key that is no word is a place to put its value, and no more.
                None => *key = Some(node.text().unwrap_or_else(|| Rc::from(""))),
            },
        }
    }
    Ok((Node::Nothing, false))
}

impl Compose {
    /// Adds services of the file to a design, on a device or on a service such as Docker.
    /// `chosen` are their places in [`Self::services`]. What the image is taken for is marked
    /// as a suggestion. Returns their ids.
    ///
    /// One that is there already is not added again. It gets the ports and the needs that it
    /// does not have. One that is perhaps there is another one when it is chosen.
    pub fn apply(&self, document: &mut Document, chosen: &HashSet<usize>, on: Option<&Target>) -> Vec<Id> {
        self.apply_with(document, chosen, on, &[])
    }

    /// The same, where somebody has said of these folders that they are on that device.
    pub fn apply_with(
        &self,
        document: &mut Document,
        chosen: &HashSet<usize>,
        on: Option<&Target>,
        mounted: &[Mounted],
    ) -> Vec<Id> {
        let on = on.filter(|t| document.has(t));
        let there: Vec<Option<Id>> = self
            .there(document, on)
            .into_iter()
            .enumerate()
            .map(|(i, there)| match there {
                There::Same(id) => Some(id),
                There::Perhaps { id, .. } if !chosen.contains(&i) => Some(id),
                _ => None,
            })
            .collect();
        let ids: Vec<Id> = there.iter().map(|t| t.clone().unwrap_or_else(Id::new)).collect();
        let is_in = |i: usize| chosen.contains(&i) || there[i].is_some();
        let mut out = Vec::new();
        for (i, from) in self.services.iter().enumerate().filter(|(i, _)| is_in(*i)) {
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
                let target = ids.get(n.on).filter(|_| is_in(n.on)).cloned();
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
                needs: from
                    .needs
                    .iter()
                    .map(need)
                    .chain(far_needs(document, &from.far))
                    .chain(mounted_needs(document, mounted, i))
                    .collect(),
                data: some(&from.folders),
                network: some(&from.networks),
                image: from.image.clone(),
                version: from.version.clone(),
                project: self.name.clone(),
                container: from.container.clone(),
                ..Service::new(from.name.clone())
            };
            if there[i].is_none() {
                out.push(made.id.clone());
                document.services.insert(made);
                continue;
            }
            document.services.update(ids[i].as_str(), |own| {
                if own.ports.is_empty() {
                    own.ports = made.ports;
                }
                for need in made.needs {
                    let same = |n: &Need| match need.any_of.first() {
                        Some(target) => {
                            n.any_of.iter().any(|t| (&t.kind, &t.id) == (&target.kind, &target.id))
                        }
                        None => n.any_of.is_empty() && (&n.role, &n.notes) == (&need.role, &need.notes),
                    };
                    if !own.needs.iter().any(same) {
                        own.needs.push(need);
                    }
                }
                own.data = own.data.take().or(made.data);
                own.image = own.image.take().or(made.image);
                own.version = own.version.take().or(made.version);
                own.project = own.project.take().or(made.project);
                own.container = own.container.take().or(made.container);
            });
        }
        out
    }

    /// Folders under `/mnt` and the like that may be on the file server of the design, for the
    /// services in `of`. With several of those only the one that is called like the folder is
    /// asked about, and never the machine `on` which they run.
    pub fn mounted(&self, document: &Document, of: &dyn Fn(usize) -> bool, on: Option<&Id>) -> Vec<Mounted> {
        let servers: Vec<&Device> = document
            .devices
            .iter()
            .filter(|d| matches!(d.device_type, DeviceType::Nas | DeviceType::Storage))
            .collect();
        let mut groups: Vec<Mounted> = Vec::new();
        for (i, service) in self.services.iter().enumerate().filter(|(i, _)| of(*i)) {
            for from in service.folders.iter().filter_map(|f| Some(f.split_once(" → ")?.0)) {
                let Some((base, parts)) = under_mount(from) else { continue };
                // The file says itself where that one is.
                if service.far.iter().any(|f| parts.contains(&f.share.as_str())) {
                    continue;
                }
                let named = servers.iter().find(|d| d.name.trim().eq_ignore_ascii_case(parts[0]));
                let only = servers.first().filter(|_| servers.len() == 1);
                let Some(device) = named.or(only).filter(|d| Some(&d.id) != on) else { continue };
                let place = format!("{base}{}", parts[0]);
                let at = groups.iter().position(|g| g.place == place).unwrap_or_else(|| {
                    groups.push(Mounted { place, used: Vec::new(), device: device.id.clone() });
                    groups.len() - 1
                });
                let used = &mut groups[at].used;
                match used.last_mut().filter(|u| u.0 == i) {
                    Some((_, folders)) if folders.iter().any(|f| f == from) => {}
                    Some((_, folders)) => folders.push(from.to_owned()),
                    None => used.push((i, vec![from.to_owned()])),
                }
            }
        }
        for group in &mut groups {
            let mut all = group.used.iter().flat_map(|(_, folders)| folders);
            if let Some(first) = all.next().filter(|first| all.all(|f| f == *first)) {
                group.place = first.clone();
            }
        }
        groups
    }

    /// For each service whether it is in the design, for those that are to run on this. It is only
    /// the same one if it is on the same machine, and nothing that is known speaks against it.
    pub fn there(&self, document: &Document, on: Option<&Target>) -> Vec<There> {
        let here = floor(document, on);
        let names: HashSet<String> = self.services.iter().map(|s| plain(&s.name)).collect();
        // What each service of the design hangs together with, by name.
        let mut joined: HashMap<&Id, HashSet<String>> = HashMap::new();
        for own in document.services.iter() {
            for to in own.needs.iter().flat_map(|n| &n.any_of).filter_map(Target::service_id) {
                if let Some(far) = document.services.get(to.as_str()) {
                    joined.entry(&own.id).or_default().insert(plain(&far.name));
                    joined.entry(&far.id).or_default().insert(plain(&own.name));
                }
            }
        }
        let fits = |(i, from): (usize, &ComposeService)| -> Vec<Fit> {
            let is_joined =
                !from.needs.is_empty() || self.services.iter().any(|s| s.needs.iter().any(|n| n.on == i));
            let fit = |own| {
                let mut fit = self.fit(from, own, (&here, floor(document, own.runs_on.first())))?;
                let others = joined.get(&own.id);
                fit.joined = others.map_or(0, |o| o.intersection(&names).count());
                fit.is_elsewhere = is_joined && others.is_some() && fit.joined == 0;
                Some(fit)
            };
            document.services.iter().filter_map(fit).collect()
        };
        let all: Vec<Vec<Fit>> = self.services.iter().enumerate().map(fits).collect();
        let mut taken: HashSet<Id> = HashSet::new();
        let one = |(i, (from, fits)): (usize, (&ComposeService, &Vec<Fit>))| {
            // The first of the best.
            let rank = |f: &&Fit| (f.is_named, !f.is_odd, f.joined);
            let free = fits.iter().filter(|f| !taken.contains(&f.own.id));
            let Some(best) = free.rev().max_by_key(rank) else { return There::New };
            taken.insert(best.own.id.clone());
            let has_mates = all.iter().enumerate().any(|(n, fits)| n != i && !fits.is_empty());
            let id = best.own.id.clone();
            let is_same = if best.is_named || from.is_part {
                true
            } else if self.services.len() > 1 {
                has_mates && !best.is_elsewhere
            } else {
                // Nothing beside it tells, so all of it has to be the same.
                best.own.image == from.image
                    && best.own.version == from.version
                    && differ(from, best.own).is_empty()
            };
            if is_same && !best.is_odd {
                return There::Same(id);
            }
            // The database of another stack, as each has its own. What somebody typed is nobody's yet.
            let is_other = self.services.len() > 1 && best.own.image.is_some() && !is_same;
            There::Perhaps { id, another: is_other }
        };
        self.services.iter().zip(&all).enumerate().map(one).collect()
    }

    /// Nothing if the two cannot be the same.
    fn fit<'a>(
        &self,
        from: &ComposeService,
        own: &'a Service,
        (here, there): (&Option<Target>, Option<Target>),
    ) -> Option<Fit<'a>> {
        let differ = |a: &Option<String>, b: &Option<String>| matches!((a, b), (Some(a), Some(b)) if a != b);
        let agree = |a: &Option<String>, b: &Option<String>| a.is_some() && a == b;
        let kinds = matches!((own.kind.as_deref(), from.kind), (Some(a), Some(b)) if a != b.slug);
        let places = matches!((here, &there), (Some(a), Some(b)) if a != b);
        let in_project = agree(&own.project, &self.name);
        let containers = differ(&own.container, &from.container);
        let is_other = plain(&own.name) != plain(&from.name)
            || kinds
            || places
            || differ(&own.image, &from.image)
            || differ(&own.project, &self.name)
            || containers && !in_project;
        (!is_other).then(|| Fit {
            own,
            is_named: in_project || agree(&own.container, &from.container),
            is_odd: containers || differ(&own.version, &from.version) || here.is_some() != there.is_some(),
            joined: 0,
            is_elsewhere: false,
        })
    }

    /// What the file says otherwise of those that are there. The design keeps its own.
    pub fn otherwise(&self, document: &Document, there: &[Option<Id>]) -> Vec<String> {
        let own = |(from, id): (&ComposeService, &Option<Id>)| {
            Some(differ(from, document.services.get(id.as_ref()?.as_str())?))
        };
        self.services.iter().zip(there).filter_map(own).flatten().take(MAX_NOTES).collect()
    }

    /// The machine that the file itself names, in a remark or as its project.
    pub fn names_machine(&self, name: &str) -> bool {
        let own = name.trim().to_lowercase();
        let is_word = |words: &String| {
            words.split(|c: char| !(c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))).any(|w| w == own)
        };
        own.len() > 1 && self.words.iter().any(is_word)
    }

    /// Other machines whose folders are used and that are not in the design, each with how
    /// many services use them.
    pub fn far_missing(&self, document: &Document) -> Vec<(String, usize)> {
        let mut out: Vec<(String, usize)> = Vec::new();
        for service in &self.services {
            let hosts: HashSet<&str> = service.far.iter().map(|f| f.host.as_str()).collect();
            for host in hosts.into_iter().filter(|h| document.device_at(h).is_none()) {
                match out.iter_mut().find(|o| o.0 == host) {
                    Some(own) => own.1 += 1,
                    None => out.push((host.to_owned(), 1)),
                }
            }
        }
        out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        out
    }
}

fn plain(name: &str) -> String {
    name.trim().to_lowercase().replace(['-', '_', ' '], "")
}

/// The machine that something runs on: a device, or a virtual one. An engine such as Docker is on
/// one, and is none itself.
fn floor(document: &Document, on: Option<&Target>) -> Option<Target> {
    let mut at = on.filter(|t| document.has(t) || t.kind == TargetKind::Internet)?;
    for _ in 0..50 {
        let own = at.service_id().and_then(|id| document.services.get(id.as_str()));
        let kind = own.and_then(|s| s.kind.as_deref()).unwrap_or_default();
        let is_engine = carries_others(kind) && !matches!(kind, "virtual-machine" | "container");
        match own.filter(|_| is_engine).and_then(|s| s.runs_on.first()).filter(|t| document.has(t)) {
            Some(below) => at = below,
            None => break,
        }
    }
    Some(at.clone())
}

/// What the file says otherwise than the design, where both say it.
fn differ(from: &ComposeService, own: &Service) -> Vec<String> {
    let mut out = Vec::new();
    let mut say = |what: &str, file: &str, own: &str| {
        out.push(format!("{}: the file has {what} {file}, and your design {own}. Yours stays.", from.name));
    };
    let list = |all: &mut dyn Iterator<Item = u16>| all.map(|n| n.to_string()).collect::<Vec<_>>().join(", ");
    let file: Vec<u16> = from.ports.iter().filter_map(|p| Some(p.outside?.0)).collect();
    let there: Vec<u16> = own.ports.iter().filter_map(|p| p.port).collect();
    let new = file.iter().copied().filter(|n| !there.contains(n));
    if !there.is_empty() && new.clone().next().is_some() {
        say("port", &list(&mut new.clone()), &list(&mut there.iter().copied()));
    }
    if let (Some(file), Some(own)) = (&from.version, &own.version)
        && file != own
    {
        say("version", file, own);
    }
    out
}

/// The place where other disks are put into a system, and the parts of the way below it.
fn under_mount(folder: &str) -> Option<(&'static str, Vec<&str>)> {
    let base = ["/mnt/", "/media/", "/net/"].into_iter().find(|base| folder.starts_with(base))?;
    let parts: Vec<&str> = folder[base.len()..].split('/').filter(|p| !p.is_empty()).collect();
    (!parts.is_empty()).then_some((base, parts))
}

/// The needs of one service for folders that somebody has placed: the share on the way there,
/// or the device.
fn mounted_needs(document: &Document, mounted: &[Mounted], service: usize) -> Vec<Need> {
    let mut targets: Vec<Target> = Vec::new();
    for group in mounted {
        for folder in group.used.iter().filter(|u| u.0 == service).flat_map(|(_, folders)| folders) {
            let parts = under_mount(folder).map(|(_, parts)| parts).unwrap_or_default();
            let shares = parts.iter().map(|p| document.share_on(&group.device, p));
            let target = shares
                .into_iter()
                .find(|t| t.service_id().is_some())
                .unwrap_or_else(|| Target::device(group.device.clone()));
            if !targets.contains(&target) {
                targets.push(target);
            }
        }
    }
    targets.into_iter().map(|t| Need::new([t])).collect()
}

/// What a service needs of other machines: each share, or the machine by its address while it
/// is not in the design.
fn far_needs(document: &Document, far: &[FarFolder]) -> Vec<Need> {
    let mut out = Vec::new();
    let mut hosts: Vec<&str> = Vec::new();
    for folder in far {
        match document.device_at(&folder.host) {
            Some(device) => out.push(Need::new([document.share_on(&device.id, &folder.share)])),
            None if hosts.contains(&folder.host.as_str()) => {}
            None => {
                hosts.push(&folder.host);
                let shares = far.iter().filter(|f| f.host == folder.host).map(|f| f.share.as_str());
                out.push(Need::far(&folder.host, &shares.collect::<Vec<_>>()));
            }
        }
    }
    out
}
