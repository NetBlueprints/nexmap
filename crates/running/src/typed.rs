//! A whole design typed as a list: a line for each thing, further in for what hangs on it or
//! runs on it, and whatever else is known of it after a colon.
//!
//! ```text
//! HOME 20 10.0.20.0/24: reaches SERVERS, internet
//! Internet > gate > core
//! core: switch, 8x 2.5G, 2x SFP+ 10G
//!   den 10.0.20.15: workstation, 32 GB
//!   ridge: server, proxmox
//!     Immich 10.0.30.14 photos.example.net: needs pictures, open through Caddy
//! ```
//!
//! A name that is in the design already is that thing, so the same list can be typed again
//! with more in it. Nothing is guessed: what a line says and nobody here understands is kept
//! as a note and told.

use std::collections::{HashMap, HashSet};

use nexmap_engine::{
    iface::normalize_speed,
    ip::{Cidr, parse_ip},
};
use nexmap_model::*;
use nexmap_services as known;

/// Longer than anybody types.
const MOST_LINES: usize = 4000;
const MOST_CHARS: usize = 400_000;

/// What a line came to be.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Network,
    Device(DeviceType),
    /// By the slug of its kind, which is empty for one's own.
    Service(String),
    /// Several things in a row, each joined to the next.
    Chain,
    /// Something that is in the list for what is plugged into it or joined to it.
    Known,
}

/// What was understood of one line.
#[derive(Clone, Debug, PartialEq)]
pub struct Told {
    /// Its number, from 0.
    pub line: usize,
    pub depth: usize,
    pub what: What,
    pub name: String,
    pub is_new: bool,
    /// What it says, one thing each.
    pub said: Vec<String>,
    /// What could not be understood, and what to do about it.
    pub unclear: Option<String>,
}

/// One thing that is said of something.
#[derive(Clone, Debug, PartialEq)]
enum Said {
    Address(String),
    Host(String),
    Device(DeviceType, String),
    /// A kind of service, by its slug.
    Kind(&'static str),
    System(String),
    Hardware(HardwareKind, u32, String, Option<String>),
    Pool(String, Option<String>),
    /// How many, the kind, the speed, and how they are named.
    Ports(usize, String, String),
    AtPort(String),
    Speed(String),
    UpDown(String, String),
    Vlans(String),
    Poe,
    Wifi(String, Option<i64>),
    Reach(Reach, Option<String>),
    Reaches(Vec<(String, Option<String>)>),
    Needs(Vec<String>),
    ServicePort(u16, Protocol),
    Words(String),
}

struct Line {
    at: usize,
    depth: usize,
    names: Vec<String>,
    said: Vec<String>,
}

/// Splits a list into lines with their depth.
fn lines(text: &str) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let text: String = text.chars().take(MOST_CHARS).collect();
    for (at, line) in text.lines().enumerate().take(MOST_LINES) {
        let line = line.replace('\t', "    ");
        let inside = line.trim_start();
        let own = line.len() - inside.len();
        let inside = inside.trim_start_matches(['-', '*', '•']).trim();
        if inside.is_empty() || inside.starts_with('#') {
            continue;
        }
        while open.last().is_some_and(|o| *o >= own) {
            open.pop();
        }
        let depth = open.len();
        open.push(own);
        // The colon of an address or a link is followed by no space.
        let split = inside
            .char_indices()
            .find(|(i, c)| *c == ':' && inside[i + 1..].chars().next().is_none_or(char::is_whitespace));
        let (head, rest) = match split {
            Some((i, _)) => (&inside[..i], &inside[i + 1..]),
            None => inside.split_once(',').unwrap_or((inside, "")),
        };
        let names: Vec<String> = head
            .replace("->", ">")
            .split('>')
            .map(|n| n.trim().chars().take(120).collect::<String>())
            .filter(|n| !n.is_empty())
            .collect();
        if names.is_empty() {
            continue;
        }
        let said = rest.split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();
        out.push(Line { at, depth, names, said });
    }
    out
}

/// Small letters and digits only.
fn plain(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The words people have for a device. The first of each is not said again as what it is for.
fn device_word(text: &str) -> Option<DeviceType> {
    use DeviceType::*;
    const WORDS: &[(&[&str], DeviceType)] = &[
        (&["internet", "internetprovider", "provider", "isp", "internetline", "wanline", "ftth"], Isp),
        (&["ont", "fibremodem", "fibermodem", "fibrebox", "fiberbox"], Ont),
        (&["modem", "cablemodem", "dslmodem"], Modem),
        (&["router", "wifirouter", "gateway"], Router),
        (&["firewall", "routerfirewall", "routerandfirewall", "utm"], Firewall),
        (&["switch", "coreswitch", "poeswitch", "managedswitch"], Switch),
        (&["accesspoint", "ap", "wifiaccesspoint", "wirelessaccesspoint"], AccessPoint),
        (&["server", "host", "hypervisor", "minipc", "homeserver", "blade"], Server),
        (&["nas", "networkstorage", "synology", "qnap"], Nas),
        (&["computer", "workstation", "desktop", "pc", "desktoppc", "mac", "tower"], EndUser),
        (&["laptop", "notebook", "macbook", "dock", "dockingstation"], Laptop),
        (&["kvmswitch", "kvm", "ipkvm", "pikvm"], KvmSwitch),
        (&["iotgateway", "coordinator", "zigbeecoordinator", "smarthomehub", "bridge", "zigbee"], IotGateway),
        (&["ups", "battery", "batterybackup"], Ups),
        (&["printer", "scanner"], Printer),
        (&["camera", "ipcamera", "webcam"], Camera),
        (&["telephone", "ipphone", "voipphone", "deskphone"], IpPhone),
        (&["phone", "smartphone", "tablet", "mobile", "iphone", "ipad"], Mobile),
        (&["tv", "television", "smarttv"], Tv),
        (&["gameconsole", "console", "playstation", "xbox"], GameConsole),
        (&["videorecorder", "nvr", "recorder"], VideoRecorder),
        (&["sensor"], Sensor),
        (&["smartdevice", "iot", "lamp", "light"], Iot),
        (&["loadbalancer"], LoadBalancer),
        (&["storage", "san", "diskshelf"], Storage),
        (&["till", "pos"], PointOfSale),
    ];
    let own = plain(text);
    if own.is_empty() {
        return None;
    }
    let found = WORDS.iter().find(|(words, _)| words.contains(&own.as_str())).map(|(_, kind)| kind.clone());
    found.or_else(|| {
        let named = |k: &&DeviceType| plain(k.label()) == own || plain(k.as_str()) == own;
        DeviceType::ALL.iter().filter(|k| **k != Generic).find(named).cloned()
    })
}

/// The kind of service that a name is, without doubt.
fn service_word(text: &str) -> Option<&'static known::Kind> {
    let own = plain(text);
    if own.len() < 2 {
        return None;
    }
    let first = known::search(text, 1).into_iter().next()?;
    let same = |t: &str| plain(t) == own;
    (same(first.name) || same(first.slug) || first.also.iter().any(|a| same(a))).then_some(first)
}

/// Whether a kind of service carries others, as the system of a machine does.
fn is_platform(kind: &known::Kind) -> bool {
    use known::Group::*;
    matches!(kind.group, Machines | Containers)
        || kind.runs.first() == Some(&known::How::System) && matches!(kind.group, Storage | Files)
}

/// "16 GB" or "4x 12 TB" as the number and its unit, in terabytes to compare them.
fn size_in(text: &str) -> Option<(String, f64)> {
    let words: Vec<&str> = text.split_whitespace().collect();
    for (i, word) in words.iter().enumerate() {
        let digits: String = word.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        let Ok(number) = digits.parse::<f64>() else { continue };
        let rest = &word[digits.len()..];
        let unit = if rest.is_empty() { words.get(i + 1).copied().unwrap_or_default() } else { rest };
        let factor = match unit.trim_end_matches(['.', ';']).to_ascii_uppercase().as_str() {
            "GB" | "GIB" => 0.001,
            "TB" | "TIB" => 1.,
            "PB" => 1000.,
            _ => continue,
        };
        let unit = unit.trim_end_matches(['.', ';']).to_ascii_uppercase();
        return Some((format!("{digits} {unit}"), number * factor));
    }
    None
}

fn has_word(text: &str, words: &[&str]) -> bool {
    let text = text.to_lowercase();
    text.split(|c: char| !c.is_alphanumeric()).any(|w| words.contains(&w))
}

/// "4x something" or "4 × something".
fn counted(text: &str) -> (u32, &str) {
    let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let rest = text[digits..].trim_start();
    let after = rest.strip_prefix('x').or_else(|| rest.strip_prefix('X')).or_else(|| rest.strip_prefix('×'));
    match (text[..digits].parse::<u32>(), after) {
        // "4xyz" is a name.
        (Ok(n), Some(after)) if (1..=512).contains(&n) && !after.starts_with(char::is_alphabetic) => {
            (n, after.trim())
        }
        _ => (1, text),
    }
}

/// What is inside a machine, when that is plain.
fn hardware(text: &str) -> Option<Said> {
    let (count, rest) = counted(text);
    let size = size_in(rest);
    // What is left without the size.
    let name = |size: &str| -> String {
        let bare = rest.replace(size, "").replace(&size.replace(' ', ""), "");
        bare.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches(['·', '-', ' ']).to_owned()
    };
    let safe =
        ["raid", "shr", "zfs", "mirror", "mirrored", "raidz", "raidz1", "raidz2", "btrfs", "jbod", "pool"];
    let disks = ["ssd", "hdd", "nvme", "sata", "disk", "disks", "m2", "sas"];
    let memory = ["ram", "memory", "ddr3", "ddr4", "ddr5", "ecc", "dimm", "sodimm", "lpddr5", "lpddr4"];
    let graphics = ["gpu", "rtx", "gtx", "radeon", "geforce", "igpu", "quadro", "nvidia", "graphics"];
    let processors = [
        "cpu",
        "core",
        "cores",
        "ryzen",
        "xeon",
        "epyc",
        "celeron",
        "pentium",
        "i3",
        "i5",
        "i7",
        "i9",
        "threads",
        "athlon",
        "threadripper",
        "n100",
        "n305",
        "processor",
    ];
    if has_word(rest, &disks) {
        let size = size.map(|s| s.0);
        let name = size.as_deref().map_or(rest.to_owned(), name);
        return Some(Said::Hardware(HardwareKind::Disk, count, name, size));
    }
    if has_word(rest, &safe) && (size.is_some() || rest.chars().any(|c| c.is_ascii_digit())) {
        let size = size.map(|s| s.0);
        return Some(Said::Pool(size.as_deref().map_or(rest.to_owned(), name), size));
    }
    if has_word(rest, &graphics) {
        return Some(Said::Hardware(HardwareKind::Graphics, count, rest.to_owned(), None));
    }
    if has_word(rest, &memory) || size.as_ref().is_some_and(|s| s.1 <= 1.5 && name(&s.0).is_empty()) {
        let size = size?;
        // A lone "512 GB" is as likely a disk.
        if !has_word(rest, &memory) && size.1 > 0.2 {
            return Some(Said::Hardware(HardwareKind::Disk, count, String::new(), Some(size.0)));
        }
        return Some(Said::Hardware(HardwareKind::Memory, count, name(&size.0), Some(size.0)));
    }
    if has_word(rest, &processors) {
        return Some(Said::Hardware(HardwareKind::Processor, count, rest.to_owned(), None));
    }
    size.filter(|s| s.1 > 0.2).map(|s| Said::Hardware(HardwareKind::Disk, count, name(&s.0), Some(s.0)))
}

/// A system that is known by its first word.
fn is_system(text: &str) -> bool {
    has_word(
        text,
        &[
            "windows",
            "linux",
            "ubuntu",
            "debian",
            "fedora",
            "macos",
            "arch",
            "nixos",
            "alpine",
            "rhel",
            "rocky",
            "almalinux",
            "centos",
            "suse",
            "opensuse",
            "freebsd",
            "dsm",
            "openwrt",
            "routeros",
            "unraid",
            "proxmox",
            "truenas",
            "opnsense",
            "pfsense",
            "esxi",
            "os",
        ],
    )
}

fn host_like(text: &str) -> bool {
    let sound = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '*');
    let last = text.rsplit('.').next().unwrap_or_default();
    text.contains('.')
        && text.chars().all(sound)
        && last.len() >= 2
        && last.chars().all(|c| c.is_ascii_alphabetic())
        && !text.starts_with('.')
}

fn speed(text: &str) -> Option<String> {
    let bare = text.replace(' ', "");
    let digits = bare.chars().take_while(|c| c.is_ascii_digit() || *c == '.').count();
    let unit = bare[digits..].to_ascii_lowercase();
    let known = ["g", "m", "gb", "mb", "gbps", "mbps", "gbit", "mbit", "gbit/s", "mbit/s", "gbe"];
    (digits > 0 && known.contains(&unit.as_str()) && !text.contains(" GB") && !bare.ends_with("GB"))
        .then(|| normalize_speed(&bare))
        .flatten()
}

fn address(text: &str) -> Option<String> {
    parse_ip(text.split('/').next()?).map(|_| text.to_owned()).filter(|t| !t.contains(' '))
}

/// Everything after a word, when a text begins with it.
fn after<'a>(text: &'a str, words: &[&str]) -> Option<&'a str> {
    let lower = text.to_lowercase();
    let word = words.iter().find(|w| lower == **w || lower.starts_with(&format!("{w} ")))?;
    text.get(word.len()..).map(str::trim)
}

fn names_in(text: &str) -> Vec<String> {
    text.split([',', ';', '+'])
        .flat_map(|t| t.split(" and "))
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty())
        .collect()
}

/// "SERVERS (only DNS)" as the name and the exception.
fn excepted(text: &str) -> (String, Option<String>) {
    match text.split_once('(') {
        Some((name, only)) => {
            let only = only.trim_end_matches(')').trim().trim_start_matches("only ").to_owned();
            (name.trim().to_owned(), Some(only).filter(|o| !o.is_empty()))
        }
        None => (text.trim().to_owned(), None),
    }
}

/// What one piece between two commas says. `nets` are the networks by name.
fn understand(text: &str, nets: &HashMap<String, i64>) -> Said {
    let lower = text.to_lowercase();
    if let Some(found) = address(text) {
        return Said::Address(found);
    }
    if host_like(text) {
        return Said::Host(text.to_owned());
    }
    if let Some(names) = after(text, &["needs", "need", "uses"]) {
        return Said::Needs(names_in(names));
    }
    if let Some(names) = after(text, &["reaches", "may reach"]) {
        let none = matches!(names.to_lowercase().as_str(), "nothing" | "nobody" | "none" | "");
        let all = if none { Vec::new() } else { names_in(names).iter().map(|n| excepted(n)).collect() };
        return Said::Reaches(all);
    }
    if let Some(rest) = after(text, &["open"]) {
        let through = after(rest, &["through", "via", "by"]).map(str::to_owned).filter(|t| !t.is_empty());
        if rest.is_empty() || through.is_some() || rest.starts_with("to the internet") {
            return Said::Reach(Reach::Open, through);
        }
    }
    if matches!(lower.as_str(), "inside" | "lan" | "lan only" | "only lan" | "only inside" | "inside only") {
        return Said::Reach(Reach::Inside, None);
    }
    if matches!(lower.as_str(), "poe" | "poe+" | "poe++" | "power over the cable" | "power over ethernet") {
        return Said::Poe;
    }
    if let Some(rest) = after(text, &["wifi", "wi-fi", "ssid"]).filter(|r| !r.is_empty()) {
        // The last word may be the network that it leads to.
        let last = rest.rsplit_once(' ').map(|(name, last)| (name.trim(), last.trim_matches(['(', ')'])));
        let number = |t: &str| nets.get(&t.to_lowercase()).copied().or_else(|| t.parse().ok());
        return match last.and_then(|(name, last)| Some((name, number(last)?))) {
            Some((name, vlan)) => Said::Wifi(name.trim_end_matches(" on").to_owned(), Some(vlan)),
            None => Said::Wifi(rest.to_owned(), number(rest)),
        };
    }
    if let Some(rest) = after(text, &["vlan", "vlans"]).filter(|r| !r.is_empty()) {
        return Said::Vlans(rest.to_owned());
    }
    if matches!(lower.as_str(), "trunk" | "all networks" | "all vlans") {
        let mut all: Vec<i64> = nets.values().copied().collect();
        all.sort_unstable();
        return Said::Vlans(all.iter().map(i64::to_string).collect::<Vec<_>>().join(", "));
    }
    if let Some(vlan) = nets.get(&lower) {
        return Said::Vlans(vlan.to_string());
    }
    if let Some(rest) = after(text, &["port", "outlet"]).filter(|r| !r.is_empty()) {
        return Said::AtPort(rest.to_owned());
    }
    // "443/tcp"
    if let Some((number, protocol)) = text.split_once('/')
        && let Ok(number) = number.trim().parse::<u16>()
        && Protocol::ALL.contains(&Protocol::from(protocol.trim().to_lowercase()))
    {
        return Said::ServicePort(number, Protocol::from(protocol.trim().to_lowercase()));
    }
    if let Some((down, up)) = text.split_once('/')
        && let (Some(down), Some(up)) = (speed(down.trim()), speed(up.trim()))
    {
        return Said::UpDown(down, up);
    }
    if let Some(found) = speed(text) {
        return Said::Speed(found);
    }
    // "8x 2.5G", "2x SFP+ 10G" and "24 ports"
    let (count, rest) = counted(text);
    let ports = text.split_once(' ').and_then(|(n, rest)| {
        let n = n.parse::<u32>().ok().filter(|n| (1..=512).contains(n))?;
        Some((n, after(rest, &["ports", "port"])?))
    });
    let (count, rest) = ports.unwrap_or((count, rest));
    let fast = rest.split_whitespace().find_map(speed);
    let cage = ["SFP28", "SFP+", "SFP", "QSFP28", "QSFP+"]
        .into_iter()
        .find(|c| rest.split_whitespace().any(|w| w.eq_ignore_ascii_case(c)));
    if ports.is_some() || count > 1 && (fast.is_some() || cage.is_some()) {
        let kind = cage.unwrap_or("RJ45").to_owned();
        return Said::Ports(count as usize, kind, fast.unwrap_or_default());
    }
    if let Some(kind) = device_word(text) {
        return Said::Device(kind, text.to_owned());
    }
    if let Some(kind) = service_word(text) {
        return Said::Kind(kind.slug);
    }
    if let Some(found) = hardware(text) {
        return found;
    }
    if is_system(text) {
        return Said::System(text.to_owned());
    }
    Said::Words(text.to_owned())
}

/// Something that lines refer to.
#[derive(Clone, Debug, PartialEq)]
enum Is {
    Device(Id),
    Service(Id),
}

struct Writer<'a> {
    document: &'a mut Document,
    layer: Id,
    nets: HashMap<String, i64>,
    told: Vec<Told>,
    /// Each of a chain is a device.
    in_chain: bool,
    /// What is said of others, for when all of them are there.
    later: Vec<(usize, Is, Said)>,
    /// By line, the links that were made or named, from where, and at which port there.
    ends: Vec<(usize, Id, Id, Option<String>)>,
    /// By line, what is plugged into a UPS by name, and into which outlet.
    plugs: Vec<(usize, Id, String, Option<String>)>,
}

/// Puts a list into a design, and tells for each line what it understood. The same list gives
/// the same design, and typing it a second time changes nothing.
pub fn enter(document: &mut Document, text: &str) -> Vec<Told> {
    let Some(layer) = document.layers.ids().next().cloned() else { return Vec::new() };
    let nets = document.vlans.iter().map(|v| (v.name.trim().to_lowercase(), v.vlan_id)).collect();
    let mut writer = Writer {
        document,
        layer,
        nets,
        told: Vec::new(),
        in_chain: false,
        later: Vec::new(),
        ends: Vec::new(),
        plugs: Vec::new(),
    };
    let all = lines(text);
    // Networks first, as the other lines name them.
    let mut done: HashSet<usize> = HashSet::new();
    for line in &all {
        if line.depth == 0 && line.names.len() == 1 && writer.network(line) {
            done.insert(line.at);
        }
    }
    let mut above: Vec<Option<Is>> = Vec::new();
    for line in all.iter().filter(|l| !done.contains(&l.at)) {
        above.truncate(line.depth);
        above.resize(line.depth, None);
        let on = above.iter().rev().flatten().next().cloned();
        let made = writer.line(line, on);
        above.push(made);
    }
    writer.finish();
    writer.told.sort_by_key(|t| t.line);
    writer.told
}

fn filled(text: &str) -> Option<String> {
    Some(text.trim().to_owned()).filter(|t| !t.is_empty())
}

impl Writer<'_> {
    fn say(&mut self, line: &Line, what: What, name: &str, is_new: bool, said: Vec<String>) -> usize {
        let (line, depth) = (line.at, line.depth);
        self.told.push(Told { line, depth, what, name: name.to_owned(), is_new, said, unclear: None });
        self.told.len() - 1
    }

    /// "HOME 20 10.0.20.0/24", or "HOME vlan 20". Whether the line is a network.
    fn network(&mut self, line: &Line) -> bool {
        let words: Vec<&str> = line.names[0].split_whitespace().collect();
        let range = words.iter().find(|w| w.contains('/') && Cidr::parse(w).is_some()).copied();
        let is_vlan = |w: &str| w.eq_ignore_ascii_case("vlan");
        let mut number = None;
        let mut named: Vec<&str> = Vec::new();
        for (i, word) in words.iter().enumerate() {
            let own = word.parse::<i64>().ok().filter(|n| (1..=4094).contains(n));
            let said = i > 0 && is_vlan(words[i - 1]);
            if own.is_some() && number.is_none() && (said || range.is_some()) {
                number = own;
            } else if Some(*word) != range && !is_vlan(word) {
                named.push(word);
            }
        }
        if range.is_none() && number.is_none() {
            return false;
        }
        let name = named.join(" ");
        let mut said: Vec<String> = Vec::new();
        said.extend(number.map(|n| format!("VLAN {n}")));
        said.extend(range.map(str::to_owned));
        let mut is_new = false;
        let vlan = number.map(|number| {
            let same = |v: &&Vlan| v.vlan_id == number;
            let there = self.document.vlans.iter().find(same).map(|v| v.id.clone());
            match there {
                Some(id) => {
                    self.document.vlans.update(id.as_str(), |v| {
                        if !name.is_empty() {
                            v.name = name.clone();
                        }
                    });
                    id
                }
                None => {
                    let made = Vlan::new(number, name.clone());
                    let id = made.id.clone();
                    self.document.vlans.insert(made);
                    is_new = true;
                    id
                }
            }
        });
        let same = |s: &&Subnet| match range {
            Some(range) => s.cidr.trim() == range,
            None => false,
        };
        let there = self.document.subnets.iter().find(same).map(|s| s.id.clone());
        let subnet = match there {
            Some(id) => Some(id),
            None => range.map(|range| {
                let made = Subnet { vlan_id: number, name: filled(&name), ..Subnet::new(range) };
                let id = made.id.clone();
                self.document.subnets.insert(made);
                is_new = true;
                id
            }),
        };
        if let Some(number) = number {
            self.nets.insert(name.to_lowercase(), number);
        }
        let at = self.say(line, What::Network, if name.is_empty() { "Network" } else { &name }, is_new, said);
        let mut notes: Vec<String> = Vec::new();
        let mut reaches: Option<Vec<(String, Option<String>)>> = None;
        for text in &line.said {
            match understand(text, &HashMap::new()) {
                Said::Reaches(all) => reaches = Some(all),
                // Names after the first belong to what it reaches.
                _ if reaches.is_some() => reaches.get_or_insert_default().push(excepted(text)),
                _ => notes.push(text.clone()),
            }
        }
        if let Some(all) = reaches {
            let id = vlan.clone().or(subnet.clone());
            if let Some(id) = id {
                self.later.push((at, Is::Service(id), Said::Reaches(all)));
            }
        }
        if let Some(notes) = filled(&notes.join(", ")) {
            self.told[at].said.push(notes.clone());
            match (&vlan, &subnet) {
                (Some(id), _) => drop(self.document.vlans.update(id.as_str(), |v| v.notes = Some(notes))),
                (_, Some(id)) => drop(self.document.subnets.update(id.as_str(), |s| s.notes = Some(notes))),
                _ => {}
            }
        }
        true
    }

    fn device_named(&self, name: &str) -> Option<Id> {
        let own = name.trim().to_lowercase();
        self.document.devices.iter().find(|d| d.name.trim().to_lowercase() == own).map(|d| d.id.clone())
    }

    /// A service by its name, one on this machine or service first.
    fn service_named(&self, name: &str, on: Option<&Is>) -> Option<Id> {
        let own = name.trim().to_lowercase();
        let on = match on {
            Some(Is::Device(id) | Is::Service(id)) => Some(id),
            _ => None,
        };
        let same = |s: &&Service| s.name.trim().to_lowercase() == own;
        let here = |s: &&Service| on.is_none() || s.runs_on.first().is_some_and(|t| t.id.as_ref() == on);
        self.document.services.iter().find(|s| same(s) && here(s)).map(|s| s.id.clone())
    }

    /// One line, on what it is under.
    fn line(&mut self, line: &Line, on: Option<Is>) -> Option<Is> {
        let in_chain = self.in_chain;
        if line.names.len() > 1 {
            return self.chain(line, on);
        }
        // An address or a name in the network may stand right after the name.
        let mut words: Vec<&str> = line.names[0].split_whitespace().collect();
        let mut said: Vec<Said> = Vec::new();
        while words.len() > 1 {
            let last = words[words.len() - 1];
            if address(last).is_some() {
                said.push(Said::Address(last.to_owned()));
            } else if host_like(last) {
                said.push(Said::Host(last.to_owned()));
            } else {
                break;
            }
            words.pop();
        }
        let name = words.join(" ");
        for text in &line.said {
            let own = understand(text, &self.nets);
            // Names after the first belong to what it needs.
            match (said.last_mut(), &own) {
                (Some(Said::Needs(all)), Said::Words(_) | Said::Kind(_) | Said::Device(..)) => {
                    all.push(text.clone());
                }
                _ => said.push(own),
            }
        }
        let ups = matches!(&on, Some(Is::Device(id)) if self.kind_of(id) == Some(DeviceType::Ups));
        let kind = said.iter().find_map(|s| if let Said::Device(k, _) = s { Some(k.clone()) } else { None });
        if ups && kind.is_none() {
            // What is under a UPS is plugged into it, and may come further down in the list.
            let outlet =
                said.iter().find_map(|s| if let Said::AtPort(p) = s { Some(p.clone()) } else { None });
            let at = self.say(line, What::Known, &name, false, vec!["plugged into it".into()]);
            if let Some(Is::Device(id)) = &on {
                self.plugs.push((at, id.clone(), name, outlet));
            }
            return None;
        }
        if let Some(id) = self.device_named(&name) {
            return Some(self.device(line, Some(id), &name, None, said, on));
        }
        let service =
            said.iter().find_map(|s| if let Said::Kind(slug) = s { known::find(slug) } else { None });
        let carries = match &on {
            Some(Is::Service(_)) => true,
            Some(Is::Device(id)) => {
                // Anything may run on a computer. A switch or a router runs what is known to run,
                // and joins the rest.
                use DeviceType::*;
                let host = matches!(self.kind_of(id), Some(Server | Nas | Storage | EndUser | Laptop | Vm));
                !in_chain && (host || kind.is_none() && (service.is_some() || service_word(&name).is_some()))
            }
            _ => false,
        };
        let by_name = device_word(&name);
        if kind.is_none()
            && carries
            && (by_name.is_none() || service_word(&name).is_some() || service.is_some())
        {
            return Some(self.service(line, &name, said, on));
        }
        // A firewall that is called by what it runs.
        let system = service_word(&name).filter(|k| k.group == known::Group::Network);
        let guess = kind.or(by_name).or_else(|| system.map(|_| DeviceType::Firewall));
        Some(self.device(line, None, &name, guess, said, on))
    }

    fn kind_of(&self, id: &Id) -> Option<DeviceType> {
        self.document.devices.get(id.as_str()).map(|d| d.device_type.clone())
    }

    /// "Internet > ONT > gate": each is joined to the next.
    fn chain(&mut self, line: &Line, on: Option<Is>) -> Option<Is> {
        let mut last = on;
        let mut said: Vec<String> = Vec::new();
        let mut new = false;
        for (n, name) in line.names.iter().enumerate() {
            let own = Line {
                at: line.at,
                depth: line.depth,
                names: vec![name.clone()],
                // What the line says is of the last.
                said: if n + 1 == line.names.len() { line.said.clone() } else { Vec::new() },
            };
            let from = self.told.len();
            self.in_chain = true;
            last = self.line(&own, last);
            self.in_chain = false;
            for told in self.told.split_off(from) {
                new |= told.is_new;
                said.push(told.name);
                said.extend(told.said.into_iter().filter(|_| n + 1 == line.names.len()));
            }
        }
        self.say(
            line,
            What::Chain,
            &line.names.join(" > "),
            new,
            said.split_off(line.names.len().min(said.len())),
        );
        last
    }

    /// A place near what it hangs on where nothing stands yet.
    fn spot(&self, on: Option<&Id>) -> (f64, f64) {
        const STEP: (f64, f64) = (160., 130.);
        let from = on.and_then(|id| self.document.devices.get(id.as_str())).filter(|d| !d.is_parked());
        let (x, y) = from.map_or((0., 0.), |d| (d.x, d.y + STEP.1));
        let taken = |x: f64, y: f64| {
            self.document
                .devices
                .iter()
                .any(|d| (d.x - x).abs() < STEP.0 * 0.8 && (d.y - y).abs() < STEP.1 * 0.8)
        };
        let mut row = 0.;
        loop {
            for n in 0..24 {
                // To the right and to the left in turns.
                let side = if n % 2 == 0 { n / 2 } else { -(n + 1) / 2 };
                let at = (x + f64::from(side) * STEP.0, y + row * STEP.1);
                if !taken(at.0, at.1) {
                    return at;
                }
            }
            row += 1.;
        }
    }

    fn device(
        &mut self,
        line: &Line,
        found: Option<Id>,
        name: &str,
        kind: Option<DeviceType>,
        said: Vec<Said>,
        on: Option<Is>,
    ) -> Is {
        let is_new = found.is_none();
        let parent = match &on {
            Some(Is::Device(id)) => Some(id.clone()),
            _ => None,
        };
        let id = found.unwrap_or_else(|| {
            let (x, y) = self.spot(parent.as_ref());
            let made = Device {
                name: name.to_owned(),
                ..Device::new(kind.clone().unwrap_or(DeviceType::Generic), x, y, self.layer.clone())
            };
            let id = made.id.clone();
            self.document.devices.insert(made);
            id
        });
        let shown = self.kind_of(&id).unwrap_or(DeviceType::Generic);
        let at = self.say(line, What::Device(shown.clone()), name, is_new, Vec::new());
        if is_new && kind.is_none() {
            self.told[at].unclear =
                Some("Say what it is after its name, such as “switch” or “server”.".into());
        }
        let mut wire: Vec<Said> = Vec::new();
        for own in said {
            if matches!(own, Said::Speed(_) | Said::UpDown(..) | Said::Vlans(_) | Said::Poe | Said::AtPort(_))
            {
                wire.push(own);
                continue;
            }
            let words = self.of_device(&id, &shown, own);
            self.told[at].said.extend(words);
        }
        if let Some(parent) = parent {
            self.join(at, &parent, &id, wire);
        } else if !wire.is_empty() {
            // Of the line itself, for something from outside.
            let up = wire
                .iter()
                .find_map(|s| if let Said::UpDown(d, u) = s { Some((d.clone(), u.clone())) } else { None });
            if let Some((down, up)) = up {
                self.told[at].said.push(format!("{down} down, {up} up"));
                self.later.push((at, Is::Device(id.clone()), Said::UpDown(down, up)));
            }
        }
        Is::Device(id)
    }

    /// Writes one thing that is said of a device, and says it back.
    fn of_device(&mut self, id: &Id, kind: &DeviceType, said: Said) -> Vec<String> {
        let mut out = Vec::new();
        let net = matches!(kind, DeviceType::Switch | DeviceType::Router | DeviceType::Firewall);
        // The system of a machine carries what runs there.
        if let Said::Kind(slug) = &said
            && let Some(own) = known::find(slug)
        {
            if is_platform(own) {
                let there = self.document.services.iter().any(|s| {
                    s.kind.as_deref() == Some(own.slug)
                        && s.runs_on.first().is_some_and(|t| t.device_id() == Some(id))
                });
                if !there {
                    let made = Service {
                        name: own.name.into(),
                        ..known::new_service(own, Some(Target::device(id.clone())))
                    };
                    self.document.services.insert(bare(made));
                }
            }
            self.document.devices.update(id.as_str(), |d| {
                if d.system.is_none() {
                    d.system = Some(own.name.into());
                }
            });
            return vec![own.name.into()];
        }
        self.document.devices.update(id.as_str(), |d| match said {
            Said::Address(text) => {
                out.push(text.clone());
                d.management_ip = Some(text);
            }
            Said::Host(text) => {
                out.push(text.clone());
                d.hostname = Some(text);
            }
            // Makers that say what it is as well.
            Said::Device(kind, text) if matches!(plain(&text).as_str(), "synology" | "qnap") => {
                d.device_type = kind;
                d.vendor = Some(text.clone());
                out.push(text);
            }
            Said::Device(kind, text) => {
                d.device_type = kind;
                if plain(&text) != plain(d.device_type.label())
                    && plain(&text) != plain(d.device_type.as_str())
                {
                    d.role = Some(text.clone());
                }
                out.push(text);
            }
            Said::System(text) => {
                out.push(text.clone());
                d.system = Some(text);
            }
            Said::Hardware(kind, count, name, size) => {
                let own =
                    Hardware { count: Some(count).filter(|n| *n > 1), size, ..Hardware::new(kind, name) };
                out.push(own.words());
                if !d.hardware.iter().any(|h| h.kind == own.kind && h.words() == own.words()) {
                    d.hardware.push(own);
                }
            }
            Said::Pool(layout, size) => {
                out.push(
                    [Some(layout.clone()), size.clone()].into_iter().flatten().collect::<Vec<_>>().join(", "),
                );
                let layout = filled(&layout);
                match d.pools.first_mut() {
                    Some(pool) => (pool.layout, pool.size) = (layout, size),
                    None => d.pools.push(Pool { layout, size, ..Pool::new("Storage") }),
                }
            }
            Said::Ports(count, kind, speed) => {
                let cage = kind != "RJ45";
                let name = |n: usize| if cage { format!("{kind}{n}") } else { n.to_string() };
                for n in 1..=count {
                    if d.interfaces.iter().all(|p| p.name != name(n)) {
                        d.interfaces.push(Interface {
                            kind: Some(kind.clone()),
                            speed: filled(&speed),
                            ..Interface::new(name(n))
                        });
                    }
                }
                out.push(format!("{count} ports {kind} {speed}").trim_end().to_owned());
            }
            Said::Wifi(name, vlan) => {
                out.push(format!("Wi-Fi {name}"));
                match d.wifi.iter_mut().find(|w| w.name == name) {
                    Some(own) => own.vlan = vlan.or(own.vlan),
                    None => d.wifi.push(Wifi::new(name, vlan)),
                }
            }
            Said::Words(text) => {
                out.push(text.clone());
                let words: Vec<&str> = text.split_whitespace().collect();
                let is_made = words.len() >= 2
                    && words.len() <= 5
                    && words[0].starts_with(|c: char| c.is_uppercase())
                    && text.chars().any(|c| c.is_ascii_digit());
                if is_made && d.model.is_none() {
                    (d.vendor, d.model) = (Some(words[0].into()), Some(words[1..].join(" ")));
                } else if d.role.is_none() && words.len() <= 4 && !net {
                    d.role = Some(text);
                } else if d.notes.as_deref().is_none_or(|n| !n.contains(&text)) {
                    d.notes = Some(
                        [d.notes.take(), Some(text)].into_iter().flatten().collect::<Vec<_>>().join("\n"),
                    );
                }
            }
            _ => {}
        });
        out
    }

    /// Joins a device to what it is under, once.
    fn join(&mut self, at: usize, from: &Id, to: &Id, said: Vec<Said>) {
        let name =
            |d: &Document, id: &Id| d.devices.get(id.as_str()).map(|d| d.name.clone()).unwrap_or_default();
        let there =
            self.document.links.iter().find(|l| l.touches(from) && l.touches(to)).map(|l| l.id.clone());
        let id = there.unwrap_or_else(|| {
            let link = Link::new(from.clone(), to.clone(), self.layer.clone());
            let id = link.id.clone();
            self.document.links.insert(link);
            id
        });
        let mut words = vec![format!("on {}", name(self.document, from))];
        // Its ports are given out at the end, when all of them are written down.
        let wanted = said.iter().find_map(|s| if let Said::AtPort(p) = s { Some(p.clone()) } else { None });
        self.ends.push((at, id.clone(), from.clone(), wanted));
        let mut line = None;
        self.document.links.update(id.as_str(), |l| {
            for own in said {
                match own {
                    Said::Speed(speed) => {
                        words.push(speed.clone());
                        l.bandwidth = Some(speed);
                    }
                    // Of the line from outside, wherever on the way in it is said.
                    Said::UpDown(down, up) => {
                        words.push(format!("{down} down, {up} up"));
                        line = Some((down, up));
                    }
                    Said::Vlans(all) => {
                        words.push(format!("VLAN {all}"));
                        l.mode = all.contains([',', '-']).then_some(LinkMode::Trunk);
                        l.vlan = Some(all);
                    }
                    Said::Poe => {
                        words.push("power over the cable".into());
                        l.poe = Some(true);
                    }
                    _ => {}
                }
            }
        });
        self.told[at].said.push(words.join(", "));
        if let Some((down, up)) = line {
            let outside = self.document.devices.iter().find(|d| d.device_type == DeviceType::Isp);
            let outside = outside.and_then(|d| self.document.links.iter().find(|l| l.touches(&d.id)));
            let id = outside.map_or(id, |l| l.id.clone());
            self.document.links.update(id.as_str(), |l| (l.speed_down, l.speed_up) = (Some(down), Some(up)));
        }
    }

    /// Gives each link its ports: first those that somebody named, then the next that are free.
    fn give_ports(&mut self) {
        let ends = std::mem::take(&mut self.ends);
        for named in [true, false] {
            for (at, id, from, wanted) in ends.iter().filter(|e| e.3.is_some() == named) {
                let Some(link) = self.document.links.get(id.as_str()).cloned() else { continue };
                let turned = link.source_id != *from;
                let far = if turned { &link.source_id } else { &link.target_id };
                let (near_now, far_now) = match turned {
                    true => (link.target_iface_id.clone(), link.source_iface_id.clone()),
                    false => (link.source_iface_id.clone(), link.target_iface_id.clone()),
                };
                let asked = wanted.as_deref().and_then(|w| self.free_port(from, Some(w)));
                if let (Some(wanted), None) = (wanted, &asked) {
                    self.unclear(*at, format!("There is no port called {wanted} above it."));
                }
                let near = asked.or(near_now).or_else(|| self.free_port(from, None));
                let far = far_now.or_else(|| self.free_port(far, None));
                let name = near.as_ref().and_then(|p| {
                    Some(self.document.devices.get(from.as_str())?.interface(p.as_str())?.name.clone())
                });
                if let Some(name) = name {
                    self.told[*at].said.push(format!("port {name}"));
                }
                let (source, target) = if turned { (far, near) } else { (near, far) };
                self.document.links.update(id.as_str(), |l| {
                    (l.source_iface_id, l.target_iface_id) = (source, target);
                });
            }
        }
    }

    /// A port by its name, or the first that nothing is in.
    fn free_port(&self, device: &Id, wanted: Option<&str>) -> Option<Id> {
        let own = self.document.devices.get(device.as_str())?;
        if let Some(wanted) = wanted {
            return own.interfaces.iter().find(|p| p.name.eq_ignore_ascii_case(wanted)).map(|p| p.id.clone());
        }
        let used: HashSet<&Id> = self
            .document
            .links
            .iter()
            .flat_map(|l| [&l.source_iface_id, &l.target_iface_id])
            .flatten()
            .collect();
        own.interfaces.iter().find(|p| !used.contains(&p.id)).map(|p| p.id.clone())
    }

    fn service(&mut self, line: &Line, name: &str, said: Vec<Said>, on: Option<Is>) -> Is {
        let kind = said.iter().find_map(|s| if let Said::Kind(slug) = s { known::find(slug) } else { None });
        let kind = kind.or_else(|| service_word(name));
        // On the system of a machine rather than beside it.
        let target = match &on {
            Some(Is::Device(id)) => {
                let system = self.document.services.iter().find(|s| {
                    let here = s.runs_on.first().is_some_and(|t| t.device_id() == Some(id));
                    here && s.kind.as_deref().and_then(known::find).is_some_and(is_platform)
                });
                Some(system.map_or_else(|| Target::device(id.clone()), |s| Target::service(s.id.clone())))
            }
            Some(Is::Service(id)) => Some(Target::service(id.clone())),
            _ => None,
        };
        let host = target.as_ref().and_then(|t| t.id.clone()).map(Is::Service);
        let found = self.service_named(name, host.as_ref().or(on.as_ref()));
        let is_new = found.is_none();
        let id = found.unwrap_or_else(|| {
            let made = match kind {
                Some(kind) => bare(known::new_service(kind, target.clone())),
                None => Service { runs_on: target.clone().into_iter().collect(), ..Service::new(name) },
            };
            // "plex" is written as its makers do, and a name of one's own as it is typed.
            let own = kind.filter(|k| plain(k.name) == plain(name)).map(|k| k.name.to_owned());
            let made = Service { name: own.unwrap_or_else(|| name.to_owned()), ..made };
            let id = made.id.clone();
            self.document.services.insert(made);
            id
        });
        let shown = self.document.services.get(id.as_str());
        let (slug, name) =
            shown.map(|s| (s.kind.clone().unwrap_or_default(), s.name.clone())).unwrap_or_default();
        let at = self.say(line, What::Service(slug), &name, is_new, Vec::new());
        for own in said {
            match own {
                Said::Needs(_) | Said::Reach(_, Some(_)) => {
                    self.later.push((at, Is::Service(id.clone()), own));
                    continue;
                }
                _ => {}
            }
            let words = self.of_service(&id, own);
            self.told[at].said.extend(words);
        }
        Is::Service(id)
    }

    fn of_service(&mut self, id: &Id, said: Said) -> Vec<String> {
        let mut out = Vec::new();
        self.document.services.update(id.as_str(), |s| match said {
            Said::Address(text) => {
                out.push(text.clone());
                if let Some(name) = s.address.take().filter(|a| host_like(a)) {
                    s.public_name = Some(name);
                }
                s.address = Some(text);
            }
            Said::Host(text) => {
                out.push(text.clone());
                s.public_name = Some(text);
            }
            Said::Reach(reach, _) => {
                out.push(if reach == Reach::Open {
                    "open to the internet".into()
                } else {
                    "only inside".into()
                });
                s.reach = Some(reach);
            }
            Said::ServicePort(port, protocol) => {
                out.push(format!("{port}/{protocol}"));
                if s.ports.iter().all(|p| p.port != Some(port)) {
                    s.ports.push(ServicePort::new(port, protocol));
                }
            }
            Said::Kind(slug) => {
                let known = known::find(slug);
                out.extend(known.map(|k| k.name.to_owned()));
                s.kind = Some(slug.to_owned());
            }
            Said::Hardware(_, _, _, Some(size)) => {
                out.push(size.clone());
                s.size = Some(size);
            }
            Said::System(text) | Said::Words(text) | Said::Device(_, text) => {
                out.push(text.clone());
                if s.notes.as_deref().is_none_or(|n| !n.contains(&text)) {
                    s.notes = Some(
                        [s.notes.take(), Some(text)].into_iter().flatten().collect::<Vec<_>>().join("\n"),
                    );
                }
            }
            _ => {}
        });
        out
    }

    /// What refers to other lines, now that all of them are there.
    fn finish(&mut self) {
        self.give_ports();
        for (at, ups, name, outlet) in std::mem::take(&mut self.plugs) {
            let Some(id) = self.device_named(&name) else {
                self.unclear(at, format!("There is no device called {name}."));
                continue;
            };
            let outlet_id = outlet.as_deref().and_then(|o| {
                let ends =
                    |p: &&Interface| p.name.eq_ignore_ascii_case(o) || p.name.ends_with(&format!(" {o}"));
                Some(self.document.devices.get(ups.as_str())?.interfaces.iter().find(ends)?.id.clone())
            });
            let there =
                self.document.plugs.iter().find(|p| p.device_id == id && p.into_id.as_ref() == Some(&ups));
            match there.map(|p| p.id.clone()) {
                Some(plug) => {
                    if outlet_id.is_some() {
                        self.document.plugs.update(plug.as_str(), |p| p.outlet_id = outlet_id);
                    }
                }
                None => {
                    self.told[at].is_new = true;
                    self.document.plugs.insert(Plug { outlet_id, ..Plug::new(id, Some(ups)) });
                }
            }
        }
        for (at, is, said) in std::mem::take(&mut self.later) {
            match (is, said) {
                (Is::Service(id), Said::Needs(all)) => {
                    for name in all {
                        self.need(at, &id, &name);
                    }
                }
                (Is::Service(id), Said::Reach(reach, Some(name))) => {
                    let through = self.any_service(&name);
                    if through.is_none() {
                        self.unclear(at, format!("There is no service called {name}."));
                    }
                    let shown = through.as_ref().and_then(|t| self.document.services.get(t.as_str()));
                    let shown = shown.map(|s| format!(" through {}", s.name)).unwrap_or_default();
                    self.told[at].said.push(format!("open to the internet{shown}"));
                    self.document.services.update(id.as_str(), |s| {
                        (s.reach, s.through_id) = (Some(reach), through.filter(|t| *t != id));
                    });
                }
                (Is::Service(id), Said::Reaches(all)) => self.reaches(at, &id, all),
                (Is::Device(id), Said::UpDown(down, up)) => {
                    let line = self.document.links.iter().find(|l| l.touches(&id)).map(|l| l.id.clone());
                    if let Some(line) = line {
                        self.document.links.update(line.as_str(), |l| {
                            (l.speed_down, l.speed_up) = (Some(down), Some(up));
                        });
                    }
                }
                _ => {}
            }
        }
    }

    /// The first thing that is unclear is told, as the rest often follows from it.
    fn unclear(&mut self, at: usize, why: String) {
        self.told[at].unclear.get_or_insert(why);
    }

    fn any_service(&self, name: &str) -> Option<Id> {
        let own = plain(name);
        let by_name = self.document.services.iter().find(|s| plain(&s.name) == own);
        by_name.map(|s| s.id.clone())
    }

    fn need(&mut self, at: usize, id: &Id, name: &str) {
        let internet = matches!(name.to_lowercase().as_str(), "internet" | "the internet");
        let target = if internet {
            Some(Target::internet())
        } else {
            let service = self.any_service(name).filter(|s| s != id).map(Target::service);
            service.or_else(|| self.device_named(name).map(Target::device))
        };
        let Some(target) = target else {
            self.unclear(at, format!("There is nothing called {name} for it to need."));
            return;
        };
        self.told[at].said.push(format!("needs {name}"));
        self.document.services.update(id.as_str(), |s| {
            let same = |t: &Target| t.kind == target.kind && t.id == target.id;
            if !s.needs.iter().any(|n| n.any_of.iter().any(same)) {
                s.needs.push(Need::new([target.clone()]));
            }
        });
    }

    /// `id` is of a VLAN, or of a range without one.
    fn reaches(&mut self, at: usize, id: &Id, all: Vec<(String, Option<String>)>) {
        let mut out = Vec::new();
        let mut words = Vec::new();
        for (name, only) in all {
            let own = name.to_lowercase();
            let made = if matches!(own.as_str(), "internet" | "the internet") {
                MayReach::new(ReachKind::Internet, None)
            } else if let Some(v) = self.document.vlans.iter().find(|v| v.name.trim().to_lowercase() == own) {
                MayReach::new(ReachKind::Vlan, Some(v.id.clone()))
            } else if let Some(s) = self
                .document
                .subnets
                .iter()
                .find(|s| s.name.as_deref().is_some_and(|n| n.trim().to_lowercase() == own))
            {
                MayReach::new(ReachKind::Subnet, Some(s.id.clone()))
            } else {
                self.unclear(at, format!("There is no network called {name}."));
                continue;
            };
            words.push(name);
            out.push(MayReach { only, ..made });
        }
        let words = if words.is_empty() { "nothing".to_owned() } else { words.join(", ") };
        self.told[at].said.push(format!("reaches {words}"));
        // The same said again keeps its ids.
        let same = |a: &[MayReach], b: &[MayReach]| {
            a.len() == b.len()
                && a.iter().zip(b).all(|(a, b)| (&a.kind, &a.to_id, &a.only) == (&b.kind, &b.to_id, &b.only))
        };
        if self.document.vlans.contains(id.as_str()) {
            self.document.vlans.update(id.as_str(), |v| {
                if !v.may_reach.as_ref().is_some_and(|now| same(now, &out)) {
                    v.may_reach = Some(out);
                }
            });
        } else {
            self.document.subnets.update(id.as_str(), |s| {
                if !s.may_reach.as_ref().is_some_and(|now| same(now, &out)) {
                    s.may_reach = Some(out);
                }
            });
        }
    }
}

/// Without what the catalogue only supposes: a list says what is so.
fn bare(mut service: Service) -> Service {
    service.ports.clear();
    service.needs.clear();
    service.suggested.clear();
    service
}

/// What is inside a device, a line for each.
pub fn hardware_lines(device: &Device) -> String {
    device.hardware.iter().map(Hardware::words).collect::<Vec<_>>().join("\n")
}

/// Reads those lines again. A line that is as it was keeps its id and its kind.
pub fn set_hardware(device: &mut Device, text: &str) {
    let before = std::mem::take(&mut device.hardware);
    let made =
        text.lines().map(str::trim).filter(|l| !l.is_empty()).take(100).enumerate().map(|(n, line)| {
            if let Some(same) = before.iter().find(|h| h.words() == line) {
                return same.clone();
            }
            let own = match hardware(&line.replace('\u{d7}', "x")) {
                Some(Said::Hardware(kind, count, name, size)) => {
                    Hardware { count: Some(count).filter(|n| *n > 1), size, ..Hardware::new(kind, name) }
                }
                _ => Hardware::new(HardwareKind::from("other"), line),
            };
            let was = before.get(n).filter(|w| text.lines().all(|l| l.trim() != w.words()));
            Hardware {
                id: was.map_or(own.id, |w| w.id.clone()),
                notes: was.and_then(|w| w.notes.clone()),
                ..own
            }
        });
    device.hardware = made.collect();
}

/// "Tank, RAID-Z1, 33 TB", a line for each.
pub fn pool_lines(device: &Device) -> String {
    let one = |p: &Pool| {
        let more = [p.layout.as_deref(), p.size.as_deref()].into_iter().flatten();
        std::iter::once(p.name.as_str()).chain(more).collect::<Vec<_>>().join(", ")
    };
    device.pools.iter().map(one).collect::<Vec<_>>().join("\n")
}

pub fn set_pools(device: &mut Device, text: &str) {
    let before = std::mem::take(&mut device.pools);
    let made =
        text.lines().map(str::trim).filter(|l| !l.is_empty()).take(100).enumerate().map(|(n, line)| {
            let mut parts = line.split(',').map(str::trim).filter(|p| !p.is_empty());
            let name = parts.next().unwrap_or_default().to_owned();
            let (sizes, layout): (Vec<&str>, Vec<&str>) = parts
                .partition(|p| size_in(p).is_some() && !p.chars().next().is_some_and(char::is_alphabetic));
            // The shares on it know it by its id.
            let was = before.iter().find(|p| p.name == name).or_else(|| before.get(n));
            let id = was.map_or_else(Id::new, |p| p.id.clone());
            Pool {
                id,
                layout: filled(&layout.join(", ")),
                size: filled(&sizes.join(", ")),
                notes: was.and_then(|p| p.notes.clone()),
                ..Pool::new(name)
            }
        });
    let made: Vec<Pool> = made.collect();
    let mut seen = HashSet::new();
    device.pools = made
        .into_iter()
        .map(|p| if seen.insert(p.id.clone()) { p } else { Pool { id: Id::new(), ..p } })
        .collect();
}

/// "Guests on VISITORS", a line for each.
pub fn wifi_lines(document: &Document, device: &Device) -> String {
    let net = |vlan: i64| {
        let own = document.vlans.iter().find(|v| v.vlan_id == vlan);
        own.map(|v| v.name.trim().to_owned()).filter(|n| !n.is_empty()).unwrap_or_else(|| vlan.to_string())
    };
    let one = |w: &Wifi| w.vlan.map_or(w.name.clone(), |v| format!("{} on {}", w.name, net(v)));
    device.wifi.iter().map(one).collect::<Vec<_>>().join("\n")
}

pub fn set_wifi(document: &mut Document, id: &str, text: &str) {
    let nets: HashMap<String, i64> =
        document.vlans.iter().map(|v| (v.name.trim().to_lowercase(), v.vlan_id)).collect();
    document.devices.update(id, |d| {
        let before = std::mem::take(&mut d.wifi);
        let lines = text.lines().map(str::trim).filter(|l| !l.is_empty()).take(100).enumerate();
        d.wifi = lines
            .map(|(n, line)| {
                let named = line.rsplit_once(" on ").and_then(|(name, net)| {
                    let net = net.trim();
                    Some((name.trim(), nets.get(&net.to_lowercase()).copied().or_else(|| net.parse().ok())?))
                });
                let (name, vlan) = named.map_or((line, None), |(name, vlan)| (name, Some(vlan)));
                let was = before.get(n);
                Wifi {
                    id: was.map_or_else(Id::new, |w| w.id.clone()),
                    guests: was.and_then(|w| w.guests),
                    notes: was.and_then(|w| w.notes.clone()),
                    ..Wifi::new(name, vlan)
                }
            })
            .collect();
    });
}

/// "SERVERS, THINGS (Home Assistant), internet", or "nothing". Empty when nobody has said.
pub fn reach_words(document: &Document, all: Option<&Vec<MayReach>>) -> String {
    let Some(all) = all else { return String::new() };
    if all.is_empty() {
        return "nothing".into();
    }
    let one = |own: &MayReach| {
        let id = own.to_id.as_ref().map(Id::as_str).unwrap_or_default();
        let name = match own.kind {
            ReachKind::Internet => "internet".to_owned(),
            ReachKind::Vlan => {
                let vlan = document.vlans.get(id)?;
                filled(&vlan.name).unwrap_or_else(|| vlan.vlan_id.to_string())
            }
            _ => {
                let subnet = document.subnets.get(id)?;
                subnet.name.as_deref().and_then(filled).unwrap_or_else(|| subnet.cidr.clone())
            }
        };
        Some(own.only.as_ref().map_or(name.clone(), |only| format!("{name} ({only})")))
    };
    all.iter().filter_map(one).collect::<Vec<_>>().join(", ")
}

/// Reads [`reach_words`] again. `Err` has the first name that is no network here.
pub fn read_reach(document: &Document, text: &str) -> Result<Option<Vec<MayReach>>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    if matches!(text.trim().to_lowercase().as_str(), "nothing" | "nobody" | "none") {
        return Ok(Some(Vec::new()));
    }
    let one = |text: &String| {
        let (name, only) = excepted(text);
        let own = name.to_lowercase();
        let made = if matches!(own.as_str(), "internet" | "the internet") {
            MayReach::new(ReachKind::Internet, None)
        } else {
            let vlan = document
                .vlans
                .iter()
                .find(|v| v.name.trim().to_lowercase() == own || v.vlan_id.to_string() == own);
            let subnet = || {
                let same = |s: &&Subnet| {
                    s.cidr.trim() == own || s.name.as_deref().is_some_and(|n| n.trim().to_lowercase() == own)
                };
                document
                    .subnets
                    .iter()
                    .find(same)
                    .map(|s| MayReach::new(ReachKind::Subnet, Some(s.id.clone())))
            };
            let vlan = vlan.map(|v| MayReach::new(ReachKind::Vlan, Some(v.id.clone())));
            vlan.or_else(subnet).ok_or(name)?
        };
        Ok(MayReach { only, ..made })
    };
    names_in(text).iter().map(one).collect::<Result<Vec<_>, String>>().map(Some)
}

/// Something in the notes of a device that has a field of its own by now.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    /// The line of the notes, as it stands there.
    pub line: String,
    /// What it would be, such as "Memory" and "16 GB".
    pub field: &'static str,
    pub value: String,
}

/// What the notes of a device plainly say and its fields do not. Nothing is taken from them
/// until somebody asks for it.
pub fn offers(device: &Device) -> Vec<Offer> {
    let mut out = Vec::new();
    for line in device.notes.as_deref().unwrap_or_default().lines().take(60) {
        let line = line.trim();
        // "Memory: 16 GB" as well as "16 GB".
        let value = line.split_once(':').map_or(line, |(_, v)| v.trim());
        let (field, value) = match understand(value, &HashMap::new()) {
            Said::Address(_) if device.management_ip.is_none() => ("Address", value.to_owned()),
            Said::Host(_) if device.hostname.is_none() => ("Name in the network", value.to_owned()),
            Said::System(_) if device.system.is_none() => ("System", value.to_owned()),
            Said::Kind(slug) if device.system.is_none() && known::find(slug).is_some_and(is_platform) => {
                ("System", value.to_owned())
            }
            Said::Hardware(kind, count, name, size) => {
                let own = Hardware {
                    count: Some(count).filter(|n| *n > 1),
                    size,
                    ..Hardware::new(kind.clone(), name)
                };
                if device.hardware.iter().any(|h| h.kind == kind && h.words() == own.words()) {
                    continue;
                }
                let field = match kind {
                    HardwareKind::Processor => "Processor",
                    HardwareKind::Memory => "Memory",
                    HardwareKind::Graphics => "Graphics",
                    _ => "Disk",
                };
                (field, own.words())
            }
            Said::Pool(..) if device.pools.is_empty() => ("Storage", value.to_owned()),
            _ => continue,
        };
        // One answer to each question, but as many parts as there are.
        let single = matches!(field, "Address" | "Name in the network" | "System" | "Storage");
        if !(single && out.iter().any(|o: &Offer| o.field == field)) {
            out.push(Offer { line: line.to_owned(), field, value });
        }
    }
    out
}

/// Moves an offer from the notes to its field.
pub fn accept(document: &mut Document, id: &Id, offer: &Offer) {
    let Some(device) = document.devices.get(id.as_str()) else { return };
    if !offers(device).contains(offer) {
        return;
    }
    let value = offer.line.split_once(':').map_or(offer.line.as_str(), |(_, v)| v.trim()).to_owned();
    document.devices.update(id.as_str(), |d| {
        match understand(&value, &HashMap::new()) {
            Said::Address(text) => d.management_ip = Some(text),
            Said::Host(text) => d.hostname = Some(text),
            Said::System(text) => d.system = Some(text),
            Said::Kind(_) => d.system = Some(value.clone()),
            Said::Hardware(kind, count, name, size) => d.hardware.push(Hardware {
                count: Some(count).filter(|n| *n > 1),
                size,
                ..Hardware::new(kind, name)
            }),
            Said::Pool(layout, size) => {
                d.pools.push(Pool { layout: filled(&layout), size, ..Pool::new("Storage") });
            }
            _ => return,
        }
        let notes = d.notes.take().unwrap_or_default();
        let mut taken = false;
        let left: Vec<&str> = notes
            .lines()
            .filter(|l| {
                let this = !taken && l.trim() == offer.line;
                taken |= this;
                !this
            })
            .collect();
        d.notes = Some(left.join("\n")).filter(|n| !n.trim().is_empty());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "\
# the networks
MGMT 10 10.0.10.0/24
HOME 20 10.0.20.0/24: reaches MGMT, SERVERS, internet
SERVERS 30 10.0.30.0/24: reaches THINGS (Home Assistant), internet
THINGS 40 10.0.40.0/24: reaches nothing

Internet > fibre box > gate 10.0.10.1: firewall, OPNsense 26.7, 4 cores, 16 GB, 1G/500M
gate
  Unbound
  core 10.0.10.2: switch, 8x 2.5G, 2x SFP+ 10G
    den 10.0.20.15: workstation, vlan 20, Fedora 43, 32 GB
    hall 10.0.10.3: access point, PoE, trunk, Wi-Fi Home HOME, Wi-Fi Things THINGS
    ridge 10.0.10.20 ridge.example.net: server, proxmox, port SFP+1, 10G, 2x 2 TB NVMe
      Caddy 10.0.30.2: open, 443/tcp
      immich 10.0.30.14 photos.example.net: needs pictures and Caddy, open through Caddy
      Our own thing: something nobody has heard of
    cellar 10.0.30.5: NAS, 4x 12 TB disks, RAID 5 33 TB
      pictures: NFS
UPS: 2 ports
  ridge: outlet 2
  cellar
";

    fn entered(list: &str) -> (Document, Vec<Told>) {
        let mut document = Document::new("Typed");
        let told = enter(&mut document, list);
        (document, told)
    }

    fn device<'a>(document: &'a Document, name: &str) -> &'a Device {
        document.devices.iter().find(|d| d.name == name).unwrap_or_else(|| panic!("no {name}"))
    }

    fn service<'a>(document: &'a Document, name: &str) -> &'a Service {
        document.services.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("no {name}"))
    }

    #[test]
    fn a_whole_lab_is_typed_as_a_list() {
        let (d, told) = entered(LIST);
        let unclear: Vec<&Told> = told.iter().filter(|t| t.unclear.is_some()).collect();
        assert!(unclear.is_empty(), "{unclear:#?}");
        assert_eq!((d.vlans.len(), d.subnets.len()), (4, 4));
        let kinds: Vec<(&str, &str)> =
            d.devices.iter().map(|d| (d.name.as_str(), d.device_type.as_str())).collect();
        assert_eq!(
            kinds,
            [
                ("Internet", "isp"),
                ("fibre box", "ont"),
                ("gate", "firewall"),
                ("core", "switch"),
                ("den", "end-user"),
                ("hall", "access-point"),
                ("ridge", "server"),
                ("cellar", "nas"),
                ("UPS", "ups"),
            ]
        );
        assert_eq!(d.links.len(), 7);
        let gate = device(&d, "gate");
        assert_eq!(
            (gate.management_ip.as_deref(), gate.system.as_deref()),
            (Some("10.0.10.1"), Some("OPNsense 26.7"))
        );
        assert_eq!(gate.hardware.len(), 2, "{:?}", gate.hardware);
        assert_eq!(device(&d, "core").interfaces.len(), 10);
        let ridge = device(&d, "ridge");
        assert_eq!(ridge.hostname.as_deref(), Some("ridge.example.net"));
        assert_eq!(ridge.hardware[0].words(), "2 \u{d7} NVMe, 2 TB");
        let to = d.links.iter().find(|l| l.touches(&ridge.id)).unwrap();
        assert_eq!(to.bandwidth.as_deref(), Some("10G"));
        let port = device(&d, "core").interface(to.source_iface_id.as_ref().unwrap().as_str()).unwrap();
        assert_eq!(port.name, "SFP+1");
        let wifi = device(&d, "hall");
        assert_eq!(
            wifi.wifi.iter().map(|w| (w.name.as_str(), w.vlan)).collect::<Vec<_>>(),
            [("Home", Some(20)), ("Things", Some(40))]
        );
        assert_eq!(d.links.iter().find(|l| l.touches(&wifi.id)).unwrap().poe, Some(true));
        assert_eq!(device(&d, "cellar").pools[0].size.as_deref(), Some("33 TB"));
        // Services stand on the system of their machine, with what they need.
        let system = service(&d, "Proxmox VE");
        let photos = service(&d, "Immich");
        assert_eq!(photos.runs_on[0].service_id(), Some(&system.id));
        assert_eq!(
            (photos.address.as_deref(), photos.public_name.as_deref()),
            (Some("10.0.30.14"), Some("photos.example.net"))
        );
        assert_eq!(photos.needs.len(), 2);
        assert_eq!(
            (photos.reach.clone(), photos.through_id.as_ref()),
            (Some(Reach::Open), Some(&service(&d, "Caddy").id))
        );
        assert_eq!(service(&d, "Our own thing").kind, None);
        assert_eq!(service(&d, "Unbound").runs_on[0].device_id(), Some(&gate.id));
        assert_eq!(service(&d, "pictures").kind.as_deref(), Some("nfs-server"));
        // Plugs, also of what is said by name only.
        assert_eq!(d.plugs.len(), 2);
        let line = d.links.iter().find(|l| l.touches(&device(&d, "Internet").id)).unwrap();
        assert_eq!((line.speed_down.as_deref(), line.speed_up.as_deref()), (Some("1G"), Some("500M")));
        let things = d.vlans.iter().find(|v| v.name == "THINGS").unwrap();
        assert_eq!(things.may_reach, Some(Vec::new()));
        let servers = d.vlans.iter().find(|v| v.name == "SERVERS").unwrap().may_reach.clone().unwrap();
        assert_eq!((servers.len(), servers[0].only.as_deref()), (2, Some("Home Assistant")));
    }

    #[test]
    fn a_short_list() {
        let list = "Internet > gate > core\ngate 10.0.10.1: firewall\ncore: switch, 8x 2.5G\n  ridge: server, Proxmox\n    Caddy: open\n  cellar: NAS\n    pictures: NFS";
        let (d, told) = entered(list);
        assert_eq!(d.links.len(), 4, "{told:#?}");
        // The way up was joined first, before the switch had any ports.
        let (gate, core) = (device(&d, "gate"), device(&d, "core"));
        let up = d.links.iter().find(|l| l.touches(&gate.id) && l.touches(&core.id)).unwrap();
        let port = core.interface(up.target_iface_id.as_ref().unwrap().as_str()).unwrap();
        assert_eq!(port.name, "1");
    }

    #[test]
    fn the_same_list_again_changes_nothing() {
        let (first, _) = entered(LIST);
        let mut second = first.clone();
        let told = enter(&mut second, LIST);
        assert!(told.iter().all(|t| !t.is_new), "{:?}", told.iter().find(|t| t.is_new));
        assert!(first == second);
    }

    #[test]
    fn what_is_not_understood_is_told_and_kept() {
        let (d, told) =
            entered("thing\n  Plex: needs nowhere\nbox: server\n  Plex: needs nowhere, twelve monkeys\n");
        assert!(told[0].unclear.as_ref().is_some_and(|u| u.contains("switch")), "{told:?}");
        assert!(told[3].unclear.as_ref().is_some_and(|u| u.contains("nowhere")), "{told:?}");
        assert_eq!(d.devices.len(), 2);
        // Text of any kind does no harm.
        let odd = [
            "",
            ":",
            ":::",
            ">",
            "> >",
            "- ",
            "\u{0}",
            "a:\u{202e}b",
            "10.0.0.0/8",
            "vlan",
            "vlan 0",
            "x: ,,,",
            "4x",
            "9x x",
        ];
        for text in odd {
            let mut document = Document::new("Odd");
            enter(&mut document, text);
            enter(&mut document, &format!("box: server\n  {text}\n    {text}: {text}, {text}"));
        }
        let deep: String = (0..3000).map(|n| format!("{}n{n}: server\n", " ".repeat(n % 300))).collect();
        enter(&mut Document::new("Deep"), &deep);
    }

    #[test]
    fn notes_that_plainly_say_it_are_offered_and_not_taken() {
        let mut d = Document::new("Notes");
        let layer = d.layers.ids().next().cloned().unwrap();
        let own = Device {
            notes: Some(
                "vault.example.net\nTrueNAS 25.10\nMemory: 16 GB\n4x 12 TB HDD\nAsk Robin first".into(),
            ),
            ..Device::new(DeviceType::Nas, 0., 0., layer)
        };
        let id = own.id.clone();
        d.devices.insert(own);
        let all = offers(d.devices.get(id.as_str()).unwrap());
        let words: Vec<(&str, &str)> = all.iter().map(|o| (o.field, o.value.as_str())).collect();
        assert_eq!(
            words,
            [
                ("Name in the network", "vault.example.net"),
                ("System", "TrueNAS 25.10"),
                ("Memory", "16 GB"),
                ("Disk", "4 \u{d7} HDD, 12 TB")
            ]
        );
        for offer in &all {
            accept(&mut d, &id, offer);
        }
        let own = d.devices.get(id.as_str()).unwrap();
        assert_eq!(own.notes.as_deref(), Some("Ask Robin first"));
        assert_eq!((own.hardware.len(), own.hostname.is_some(), own.system.is_some()), (2, true, true));
        assert!(offers(own).is_empty());
    }
}
