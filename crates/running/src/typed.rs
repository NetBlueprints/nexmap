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

mod plain;
mod read;
mod write;

pub use write::write;

use plain::kind_in;
use read::{Line, MOST_CHARS, MOST_LINES, lines, names_in, unquoted};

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
    /// Something to do. It is told and not added.
    Todo,
    /// A title, a remark or something without a name. It is told and not added.
    Beside,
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
    /// What nobody here knows and where it is kept, in words.
    pub kept: Vec<String>,
    /// What it needed before, and what it needs now, where the one takes the place of the other.
    pub changed: Vec<(String, String)>,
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
    /// The name is of one, or of what stands before the number of several.
    Ports(usize, Option<String>, String, Option<String>),
    AtPort(String),
    Speed(String),
    UpDown(String, String),
    Vlans(String),
    Poe,
    Wifi(String, Option<i64>),
    Reach(Reach, Option<String>),
    Reaches(Vec<(String, Option<String>)>),
    Needs(Vec<String>),
    /// It goes on without these, with less.
    Better(Vec<String>),
    ServicePort(u16, Protocol),
    Words(String),
    // What is said with a word in front, for what would be read as something else.
    /// Something that runs, and nothing that is plugged in.
    Service,
    Network,
    Role(String),
    Maker(String),
    Model(String),
    Note(String),
    Gateway(String),
    Air,
    /// Joined to another one as well.
    Also(String),
    /// Its own port, at the far end of the cable.
    OwnPort(String),
    /// By its name, how it stands the loss of a disk, and how much fits.
    NamedPool(String, Option<String>, Option<String>),
    OnPool(String),
    Size(String),
    Online,
    /// Nobody has said where it runs, for one of several with the same name.
    Nowhere,
    /// Of several things with one name the second, the third and so on.
    Nth(usize),
    Dhcp,
    Wired,
    /// Who made it, and which one it is.
    Made(String, String),
    /// Folders that it shares, by the kind of the share.
    Shares(&'static str, Vec<String>),
}

/// One thing in words again, for where nothing has a field for it.
fn in_words(said: &Said) -> String {
    let list = |all: &[String]| all.join(", ");
    match said {
        Said::Gateway(text) => format!("gateway {text}"),
        Said::Needs(all) => format!("needs {}", list(all)),
        Said::Better(all) => format!("works better with {}", list(all)),
        Said::Nowhere => "runs nowhere yet".into(),
        Said::Nth(n) => nth_words(*n),
        Said::Reaches(all) => {
            format!("reaches {}", all.iter().map(|a| a.0.as_str()).collect::<Vec<_>>().join(", "))
        }
        Said::Reach(reach, through) => {
            let open = if *reach == Reach::Open { "open to the internet" } else { "only inside" };
            through.as_ref().map_or(open.to_owned(), |t| format!("{open} through {t}"))
        }
        Said::ServicePort(port, protocol) => format!("{port}/{protocol}"),
        Said::OnPool(text) => format!("on pool {text}"),
        Said::Size(text) => format!("size {text}"),
        Said::Hardware(_, count, name, size) => {
            let count = if *count > 1 { format!("{count}x ") } else { String::new() };
            [format!("{count}{name}").trim().to_owned(), size.clone().unwrap_or_default()].join(" ")
        }
        Said::Pool(name, size) => [name.clone(), size.clone().unwrap_or_default()].join(" "),
        Said::NamedPool(name, layout, size) => [Some(name.clone()), layout.clone(), size.clone()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" "),
        Said::Ports(count, kind, speed, _) => {
            format!("{count} ports {} {speed}", kind.as_deref().unwrap_or_default())
        }
        Said::AtPort(text) if text.is_empty() => String::new(),
        Said::AtPort(text) => format!("port {text}"),
        Said::OwnPort(text) => format!("own port {text}"),
        Said::Speed(text) => text.clone(),
        Said::UpDown(down, up) => format!("{down} down, {up} up"),
        Said::Vlans(text) => format!("VLAN {text}"),
        Said::Poe => "power over the cable".into(),
        Said::Air => "Wi-Fi".into(),
        Said::Wired => "by cable".into(),
        Said::Dhcp => "its address by DHCP".into(),
        Said::Online => "on the internet".into(),
        Said::Network => "network".into(),
        Said::Wifi(name, _) => format!("Wi-Fi {name}"),
        Said::Maker(text) | Said::Model(text) | Said::Also(text) => text.clone(),
        Said::Made(maker, model) => format!("{maker} {model}"),
        Said::Shares(_, all) => format!("shares {}", list(all)),
        Said::Address(text)
        | Said::Host(text)
        | Said::Device(_, text)
        | Said::System(text)
        | Said::Words(text)
        | Said::Role(text)
        | Said::Note(text) => text.clone(),
        Said::Kind(slug) => known::find(slug).map(|k| k.name.to_owned()).unwrap_or_default(),
        Said::Service => String::new(),
    }
    .split_whitespace()
    .collect::<Vec<_>>()
    .join(" ")
}

/// "2nd of this name"
fn nth_words(n: usize) -> String {
    let end = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{end} of this name")
}

/// A name as it is looked for: neither capitals nor how it is spaced make another one of it, nor
/// quotation marks, which a list cannot have in a name.
fn key(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").replace('"', "'").to_lowercase()
}

/// The same for somebody who writes "pihole" for "Pi-hole". A sign that says more stays.
fn loose(name: &str) -> String {
    name.chars().filter(|c| !matches!(c, ' ' | '-' | '_' | '.')).flat_map(char::to_lowercase).collect()
}

/// Whether a word means the line to the outside.
fn is_internet(name: &str) -> bool {
    matches!(name.to_lowercase().as_str(), "internet" | "the internet")
}

/// Small letters and digits only.
fn plain(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The words people have for a device. The first of each is not said again as what it is for.
pub(crate) fn device_word(text: &str) -> Option<DeviceType> {
    use DeviceType::*;
    const WORDS: &[(&[&str], DeviceType)] = &[
        (&["internet", "internetprovider", "provider", "isp", "internetline", "wanline", "ftth"], Isp),
        (&["ont", "fibremodem", "fibermodem", "fibrebox", "fiberbox"], Ont),
        (&["modem", "cablemodem", "dslmodem"], Modem),
        (&["router", "wifirouter", "gateway"], Router),
        (&["firewall", "routerfirewall", "routerandfirewall", "utm", "fw"], Firewall),
        (&["switch", "coreswitch", "poeswitch", "managedswitch", "sw"], Switch),
        (
            &["accesspoint", "ap", "wifiaccesspoint", "wirelessaccesspoint", "wifi", "wlan", "wifipoint"],
            AccessPoint,
        ),
        (&["server", "host", "hypervisor", "minipc", "homeserver", "blade", "raspi", "rpi", "pi"], Server),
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
    // "raspberry pi 4" is a small computer that is always on.
    if own.strip_prefix("raspberrypi").is_some_and(|rest| rest.len() < 3) {
        return Some(Server);
    }
    let found = WORDS.iter().find(|(words, _)| words.contains(&own.as_str())).map(|(_, kind)| kind.clone());
    found.or_else(|| {
        let named = |k: &&DeviceType| plain(k.label()) == own || plain(k.as_str()) == own;
        DeviceType::ALL.iter().filter(|k| **k != Generic).find(named).cloned()
    })
}

/// Whether it is the word for a tablet. It is of the type of the smartphones, and only its look
/// says which of them it is, as in an import.
pub(crate) fn is_tablet(text: &str) -> bool {
    matches!(plain(text).as_str(), "tablet" | "ipad")
}

/// Whether the word that says what it is in a name is that of a tablet: "Staff tablet 2".
fn names_tablet(name: &str) -> bool {
    let word = |w: &&str| w.chars().any(char::is_alphabetic);
    is_tablet(name) || name.split_whitespace().rfind(word).is_some_and(is_tablet)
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
    let name = |size: &str| -> String { without(rest, size) };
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
        // "4 x disks, 12 TB" says it twice, as it stands under Disk.
        let name =
            if matches!(name.to_lowercase().as_str(), "disk" | "disks") { String::new() } else { name };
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

/// Whether anything may run on such a device.
fn is_host(kind: &DeviceType) -> bool {
    use DeviceType::*;
    matches!(kind, Server | Nas | Storage | EndUser | Laptop | Vm)
}

/// Whether the word for a device is one for a program as well.
fn is_program(kind: &DeviceType) -> bool {
    use DeviceType::*;
    matches!(
        kind,
        Dns | Proxy
            | WebApp
            | Cache
            | Queue
            | MessageBroker
            | Identity
            | SecretStore
            | Monitoring
            | MailServer
            | Repository
            | ManagedDb
    )
}

/// Whether two needs say the same, in whatever order.
fn is_same(a: &Need, b: &Need) -> bool {
    a.any_of.len() == b.any_of.len()
        && !a.any_of.is_empty()
        && a.any_of.iter().all(|t| b.any_of.contains(t))
        && a.at_least.unwrap_or(1) == b.at_least.unwrap_or(1)
        && a.is_optional() == b.is_optional()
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
    // "64gb" is memory, and "10gb" is how fast a cable is.
    let is_memory =
        unit == "gb" && !["1", "2.5", "5", "10", "25", "40", "50", "100"].contains(&&bare[..digits]);
    let known = ["g", "m", "gb", "mb", "gbps", "mbps", "gbit", "mbit", "gbit/s", "mbit/s", "gbe"];
    (digits > 0
        && !is_memory
        && known.contains(&unit.as_str())
        && !text.contains(" GB")
        && !bare.ends_with("GB"))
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

/// "SERVERS (only DNS)" as the name and the exception.
fn excepted(text: &str) -> (String, Option<String>) {
    match text.split_once('(') {
        Some((name, only)) => {
            let only = only.trim_end_matches(')').trim().trim_start_matches("only ").to_owned();
            (unquoted(name), Some(only).filter(|o| !o.is_empty()))
        }
        None => (unquoted(text), None),
    }
}

/// What one piece between two commas says. `nets` are the networks by name.
fn understand(text: &str, nets: &HashMap<String, i64>) -> Said {
    if let Some(said) = with_a_word(text) {
        return said;
    }
    let lower = text.to_lowercase();
    if let Some(found) = address(text) {
        return Said::Address(found);
    }
    if host_like(text) {
        return Said::Host(text.to_owned());
    }
    if let Some(names) = after(text, &["works better with", "optional"]).filter(|n| !n.is_empty()) {
        return Said::Better(names_in(names));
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
        if rest.is_empty() || through.is_some() || rest.to_lowercase().starts_with("to the internet") {
            return Said::Reach(Reach::Open, through.map(|t| unquoted(&t)));
        }
    }
    if matches!(lower.as_str(), "inside" | "lan" | "lan only" | "only lan" | "only inside" | "inside only") {
        return Said::Reach(Reach::Inside, None);
    }
    if matches!(lower.as_str(), "poe" | "poe+" | "poe++" | "power over the cable" | "power over ethernet") {
        return Said::Poe;
    }
    if let Some(rest) = after(text, &["wifi", "wi-fi", "ssid"]).filter(|r| !r.is_empty()) {
        if let Some((name, net)) = rest.strip_prefix('"').and_then(|r| r.split_once('"')) {
            let net = net.trim();
            let vlan = nets.get(&net.to_lowercase()).copied().or_else(|| net.parse().ok());
            return Said::Wifi(name.to_owned(), vlan);
        }
        // The last word may be the network that it leads to.
        let last = rest.rsplit_once(' ').map(|(name, last)| (name.trim(), last.trim_matches(['(', ')'])));
        let number = |t: &str| nets.get(&t.to_lowercase()).copied().or_else(|| t.parse().ok());
        return match last.and_then(|(name, last)| Some((name, number(last)?))) {
            Some((name, vlan)) => Said::Wifi(name.trim_end_matches(" on").to_owned(), Some(vlan)),
            None => Said::Wifi(rest.to_owned(), number(rest)),
        };
    }
    if let Some(rest) = after(text, &["vlan", "vlans"]).filter(|r| !r.is_empty()) {
        let rest = unquoted(rest);
        let named = nets.get(&rest.to_lowercase()).map(i64::to_string);
        return Said::Vlans(named.unwrap_or(rest));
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
        return Said::AtPort(unquoted(rest));
    }
    // "VLAN20"
    if let Some(number) =
        lower.strip_prefix("vlan").and_then(|n| n.trim_start_matches('-').parse::<u16>().ok())
    {
        return Said::Vlans(number.to_string());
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
    let (whole, called) = match text.split_once(" called ") {
        Some((whole, name)) => (whole.trim(), Some(unquoted(name)).filter(|n| !n.is_empty())),
        // "8x SFP+ 10G numbered": by their number alone.
        None => match text.strip_suffix(" numbered") {
            Some(whole) => (whole.trim(), Some(String::new())),
            None => (text, None),
        },
    };
    let (count, rest) = counted(whole);
    let ports = whole.split_once(' ').and_then(|(n, rest)| {
        let n = n.parse::<u32>().ok().filter(|n| (1..=512).contains(n))?;
        Some((n, after(rest, &["ports", "port"])?))
    });
    let (count, rest) = ports.unwrap_or((count, rest));
    let fast = rest.split_whitespace().find_map(speed);
    let cage = ["SFP28", "SFP+", "SFP", "QSFP28", "QSFP+", "QSFP-DD", "RJ45", "C13", "C19"]
        .into_iter()
        .find(|c| rest.split_whitespace().any(|w| w.eq_ignore_ascii_case(c)));
    let is_port = has_word(rest, &["port", "ports"]);
    if ports.is_some()
        || called.is_some() && (fast.is_some() || cage.is_some() || is_port)
        || count > 1 && (fast.is_some() || cage.is_some())
    {
        let kind = cage.map(str::to_owned).or_else(|| called.is_none().then(|| "RJ45".to_owned()));
        return Said::Ports(count as usize, kind, fast.unwrap_or_default(), called);
    }
    if let Some(kind) = device_word(text) {
        return Said::Device(kind, text.to_owned());
    }
    if let Some(kind) = service_word(text) {
        return Said::Kind(kind.slug);
    }
    if plain::is_made(text)
        && let Some((maker, model)) = text.split_once(' ')
        && hardware(model).is_none()
    {
        return Said::Made(maker.to_owned(), model.trim().to_owned());
    }
    if let Some(found) = hardware(text) {
        return found;
    }
    if is_system(text) {
        return Said::System(text.to_owned());
    }
    Said::Words(text.to_owned())
}

/// What begins with the word for it, as "role media box". So a thing can be said that would
/// be read as another without it.
fn with_a_word(text: &str) -> Option<Said> {
    let bare = text.to_lowercase();
    match bare.as_str() {
        "service" | "program" | "app" | "container" => return Some(Said::Service),
        "network" | "subnet" => return Some(Said::Network),
        "wifi" | "wi-fi" | "wireless" | "over wi-fi" | "over the air" | "wlan" => return Some(Said::Air),
        "online" | "on the internet" | "in the cloud" => return Some(Said::Online),
        "nowhere yet" | "runs nowhere yet" => return Some(Said::Nowhere),
        "wired" | "cable" | "by cable" | "ethernet" | "lan cable" => return Some(Said::Wired),
        "no port" | "port unknown" => return Some(Said::AtPort(String::new())),
        "dhcp" | "by dhcp" | "dynamic" => return Some(Said::Dhcp),
        "device" | "thing" => return Some(Said::Device(DeviceType::Generic, "device".into())),
        _ => {}
    }
    if let Some(n) = bare.strip_suffix(" of this name") {
        let n = n.trim_end_matches(char::is_alphabetic).parse::<usize>().ok().filter(|n| *n > 0);
        return n.map(Said::Nth);
    }
    let of = |words: &[&str]| after(text, words).map(unquoted).filter(|t| !t.is_empty());
    let part = |kind: HardwareKind, rest: &str| {
        let (count, rest) = counted(rest);
        let (name, size) = match size_in(rest) {
            Some((size, _)) => (without(rest, &size), Some(size)),
            None => (rest.to_owned(), None),
        };
        Said::Hardware(kind, count, name, size)
    };
    if let Some(slug) = of(&["kind"]) {
        return known::find(&slug).map(|k| Said::Kind(k.slug));
    }
    if let Some(rest) = of(&["cpu", "processor"]) {
        return Some(part(HardwareKind::Processor, &rest));
    }
    if let Some(rest) = of(&["ram", "memory"]) {
        return Some(part(HardwareKind::Memory, &rest));
    }
    if let Some(rest) = of(&["disk", "disks", "drive"]) {
        return Some(part(HardwareKind::Disk, &rest));
    }
    if let Some(rest) = of(&["gpu", "graphics"]) {
        return Some(part(HardwareKind::Graphics, &rest));
    }
    if let Some(rest) = of(&["card"]) {
        return Some(part(HardwareKind::Network, &rest));
    }
    if let Some(rest) = of(&["part"]) {
        return Some(part(HardwareKind::from("other"), &rest));
    }
    if let Some(rest) = after(text, &["pool"]).filter(|r| !r.is_empty()) {
        let (name, rest) = match rest.strip_prefix('"').and_then(|r| r.split_once('"')) {
            Some((name, rest)) => (name.to_owned(), rest.trim()),
            None => rest.split_once(' ').map_or((rest.to_owned(), ""), |(n, r)| (n.to_owned(), r.trim())),
        };
        let (layout, size) = match rest.strip_prefix('"').and_then(|r| r.split_once('"')) {
            Some((layout, size)) => (layout.to_owned(), filled(size)),
            None => match size_in(rest) {
                Some((size, _)) => (without(rest, &size), Some(size)),
                None => (rest.to_owned(), None),
            },
        };
        return Some(Said::NamedPool(name, filled(&layout), size));
    }
    for (word, slug) in [("nfs", "nfs-server"), ("smb", "samba"), ("samba", "samba"), ("", "")] {
        let shares = [format!("{word} shares").trim().to_owned(), format!("shares {word}").trim().to_owned()];
        if let Some(rest) = after(text, &[&shares[0], &shares[1]]).filter(|r| !r.is_empty()) {
            return Some(Said::Shares(slug, names_in(rest).iter().map(|n| unquoted(n)).collect()));
        }
    }
    // "700VA" is what a battery is rated for.
    let rated = bare.replace(' ', "");
    if rated
        .strip_suffix("kva")
        .or(rated.strip_suffix("va"))
        .is_some_and(|n| !n.is_empty() && n.parse::<f64>().is_ok())
    {
        return Some(Said::Note(text.trim().to_owned()));
    }
    let one = |words: &[&str], make: fn(String) -> Said| of(words).map(make);
    one(&["system", "os"], Said::System)
        .or_else(|| one(&["role", "for"], Said::Role))
        .or_else(|| one(&["maker", "made by", "vendor"], Said::Maker))
        .or_else(|| one(&["model"], Said::Model))
        .or_else(|| one(&["note", "notes"], Said::Note))
        .or_else(|| one(&["address", "ip"], Said::Address).filter(|_| text.contains(['.', ':'])))
        .or_else(|| one(&["hostname", "called"], Said::Host))
        .or_else(|| one(&["gateway"], Said::Gateway))
        .or_else(|| one(&["also on", "also joined to"], Said::Also))
        .or_else(|| one(&["own port"], Said::OwnPort))
        .or_else(|| one(&["on pool"], Said::OnPool))
        .or_else(|| one(&["size"], Said::Size))
}

/// The rest of a text without the size in it.
fn without(text: &str, size: &str) -> String {
    // "64gb" as well as "64 GB".
    let cut = |text: &str, what: &str| match text.to_ascii_lowercase().find(&what.to_ascii_lowercase()) {
        Some(at) if !what.is_empty() => format!("{}{}", &text[..at], &text[at + what.len()..]),
        _ => text.to_owned(),
    };
    let bare = cut(&cut(text, size), &size.replace(' ', ""));
    bare.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches(['·', '-', ' ', ',']).to_owned()
}

/// How many letters have to change to make one word of another, up to three.
fn apart(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().abs_diff(b.len()) > 2 {
        return 3;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    let mut last = row.clone();
    for i in 0..a.len() {
        let mut next = vec![i + 1];
        for j in 0..b.len() {
            let mut least = (row[j] + usize::from(a[i] != b[j])).min(row[j + 1] + 1).min(next[j] + 1);
            // Two letters that changed places.
            if i > 0 && j > 0 && a[i] == b[j - 1] && a[i - 1] == b[j] {
                least = least.min(last[j - 1] + 1);
            }
            next.push(least);
        }
        last = std::mem::replace(&mut row, next);
    }
    row[b.len()].min(3)
}

/// The word that somebody most likely meant.
fn meant(text: &str) -> Option<&'static str> {
    const WORDS: &[&str] = &[
        "switch",
        "router",
        "firewall",
        "server",
        "workstation",
        "computer",
        "laptop",
        "printer",
        "camera",
        "access point",
        "telephone",
        "television",
        "battery",
        "modem",
        "gateway",
        "sensor",
        "console",
        "needs",
        "reaches",
        "inside",
        "internet",
        "trunk",
        "Proxmox",
        "Debian",
        "Ubuntu",
        "Windows",
        "OPNsense",
        "pfSense",
        "TrueNAS",
        "Docker",
        "Unraid",
        "synology",
    ];
    let own = text.split_whitespace().next()?.to_lowercase();
    let whole = text.to_lowercase();
    WORDS.iter().copied().find(|w| {
        let word = w.to_lowercase();
        let own = if w.contains(' ') { &whole } else { &own };
        let most = match own.chars().count() {
            0..=3 => 0,
            4..=6 => 1,
            _ => 2,
        };
        (1..=most).contains(&apart(own, &word))
    })
}

/// Something that lines refer to.
#[derive(Clone, Debug, PartialEq)]
enum Is {
    Device(Id),
    Service(Id),
}

/// The line, the link, from where, and the ports that were named there and at its other end.
/// And whether it may get others.
type End = (usize, Id, Id, Option<String>, Option<String>, bool);

/// The line, the UPS, what is plugged into it, by itself or by its name, and into which outlet.
type Plugged = (usize, Id, Option<Id>, String, Option<String>);

/// Where a service runs: on something, on the internet, or nobody has said.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Place {
    On(Id),
    Internet,
    Nowhere,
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
    ends: Vec<End>,
    plugs: Vec<Plugged>,
    /// How often each name begins a line.
    typed: HashMap<String, usize>,
    /// The names of all things in the list and in the design. One of them is no other word.
    known: HashSet<String>,
    /// Lines with others below them.
    over: HashSet<usize>,
    /// Names that several things have by what the list says, and those things in their order. Of
    /// services by the place where they run.
    twins: HashSet<String>,
    nth: HashMap<(Option<Place>, String, usize), Id>,
    /// Which one of its name the line in hand is.
    turn: usize,
    /// By line, what each device was said to be.
    kinds: HashMap<Id, (usize, DeviceType)>,
    /// By line, what each service needs.
    needs: Vec<(usize, Id, Need)>,
    /// Lines whose needs come beside those that are there, and not in their place.
    beside: HashSet<usize>,
    /// Devices that got ports or were made here, whose links may be given one.
    fresh: HashSet<Id>,
    /// Devices that this list made, wherever in it.
    made: HashSet<Id>,
    /// What a battery feeds, where that is only a name among other words.
    fed: Vec<(usize, Id, String)>,
    /// What was just said and has no field, and went into the notes.
    odd: Option<String>,
}

/// Puts a list into a design, and tells for each line what it understood. The same list gives
/// the same design, and typing it a second time changes nothing.
pub fn enter(document: &mut Document, text: &str) -> Vec<Told> {
    enter_beside(document, text, &HashSet::new())
}

/// The same, where the needs of these lines come beside those that are there already.
pub fn enter_beside(document: &mut Document, text: &str, beside: &HashSet<usize>) -> Vec<Told> {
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
        fresh: HashSet::new(),
        made: HashSet::new(),
        fed: Vec::new(),
        odd: None,
        typed: HashMap::new(),
        known: HashSet::new(),
        over: HashSet::new(),
        twins: HashSet::new(),
        nth: HashMap::new(),
        turn: 1,
        kinds: HashMap::new(),
        needs: Vec::new(),
        beside: beside.clone(),
    };
    let read::List { lines: all, beside } = lines(text);
    // Networks first, as the other lines name them.
    let mut done: HashSet<usize> = HashSet::new();
    for line in &all {
        if line.names.len() == 1 && writer.network(line) {
            done.insert(line.at);
        }
    }
    let all: Vec<&Line> = all.iter().filter(|l| !done.contains(&l.at)).collect();
    let mut above: Vec<usize> = Vec::new();
    let under: Vec<Option<usize>> = all
        .iter()
        .enumerate()
        .map(|(i, line)| {
            while above.last().is_some_and(|a| all[*a].depth >= line.depth) {
                above.pop();
            }
            let over = above.last().copied();
            writer.over.extend(over.map(|o| all[o].at));
            above.push(i);
            over
        })
        .collect();
    writer.look_ahead(&all);
    // "p3 nas" speaks of a thing that may come further down, so ports are filled last.
    let mut late = vec![false; all.len()];
    for i in 0..all.len() {
        late[i] = all[i].port.is_some() || under[i].is_some_and(|u| late[u]);
    }
    let mut made: Vec<Option<Is>> = vec![None; all.len()];
    for turn in [false, true] {
        for i in (0..all.len()).filter(|i| late[*i] == turn) {
            // Below something that is nothing by itself it belongs to what is above that.
            let mut over = under[i];
            while let Some(at) = over.filter(|at| made[*at].is_none()) {
                over = under[at];
            }
            made[i] = writer.line(all[i], over.and_then(|at| made[at].clone()));
        }
    }
    writer.finish();
    // "wifi: access point" may be meant either way, so it is said which it was.
    for line in all.iter().filter(|l| l.is_word) {
        if let Some(told) = writer.told.iter_mut().find(|t| t.line == line.at) {
            told.kept.push(format!(
                "“{}” is a thing of its own here, and not said of the line above.",
                line.names[0]
            ));
        }
    }
    for own in beside {
        writer.told.push(Told {
            line: own.at,
            depth: own.depth,
            what: What::Beside,
            name: own.text,
            is_new: false,
            said: vec![own.what.to_owned()],
            unclear: None,
            kept: Vec::new(),
            changed: Vec::new(),
        });
    }
    writer.told.sort_by_key(|t| t.line);
    // More than this is not read, and nobody is left to find that out later.
    if text.lines().nth(MOST_LINES).is_some() || text.len() > MOST_CHARS {
        let words = format!("Only the first {MOST_LINES} lines are read. Add the rest as another list.");
        let line = text.lines().count().saturating_sub(1).min(MOST_LINES);
        let what = What::Device(DeviceType::Generic);
        let (name, said, kept) = ("The rest of the list".into(), Vec::new(), Vec::new());
        writer.told.push(Told {
            line,
            depth: 0,
            what,
            name,
            is_new: false,
            said,
            unclear: Some(words),
            kept,
            changed: Vec::new(),
        });
    }
    writer.told
}

fn filled(text: &str) -> Option<String> {
    Some(text.trim().to_owned()).filter(|t| !t.is_empty())
}

impl Writer<'_> {
    /// The names of the whole list, before any of its lines is read.
    fn look_ahead(&mut self, all: &[&Line]) {
        let none = HashMap::new();
        for line in all {
            let several = line.said.iter().any(|t| matches!(understand(t, &none), Said::Nth(2..)));
            for name in &line.names {
                // An address may stand behind it.
                let words: Vec<&str> = name.split_whitespace().collect();
                let end = words.iter().rposition(|w| line.quoted || address(w).is_none() && !host_like(w));
                let own = key(&words[..end.map_or(words.len(), |n| n + 1)].join(" "));
                *self.typed.entry(own.clone()).or_default() += 1;
                if several {
                    self.twins.insert(own);
                }
            }
        }
        self.known = self.typed.keys().cloned().collect();
        let devices = self.document.devices.iter().map(|d| key(&d.name));
        self.known.extend(devices.chain(self.document.services.iter().map(|s| key(&s.name))));
        self.known.remove("");
        let all = self.document.devices.iter().map(|d| (None, key(&d.name), d.id.clone()));
        let services = self.document.services.iter();
        let services = services.map(|s| (Some(self.place_of(s)), key(&s.name), s.id.clone()));
        for (place, own, id) in all.chain(services).collect::<Vec<_>>() {
            if self.twins.contains(&own) {
                self.add_twin(place, &own, id);
            }
        }
    }

    fn add_twin(&mut self, place: Option<Place>, own: &str, id: Id) {
        let free = |n: &usize| !self.nth.contains_key(&(place.clone(), own.to_owned(), *n));
        // The second may well come first.
        let n = Some(self.turn).filter(free).or_else(|| (1..).find(free)).unwrap_or(1);
        self.nth.insert((place, own.to_owned(), n), id);
    }

    fn place_of(&self, service: &Service) -> Place {
        match service.runs_on.first() {
            Some(t) if t.kind == TargetKind::Internet => Place::Internet,
            Some(t) if self.document.has(t) => t.id.clone().map_or(Place::Nowhere, Place::On),
            _ => Place::Nowhere,
        }
    }

    /// Whether a text is only names of things that are there or in the list.
    fn is_listed(&self, text: &str) -> bool {
        let names = names_in(text);
        let there = |name: &str| self.known.contains(&key(name));
        let on = |name: &str| read::on_place(name).is_some_and(|(name, _)| there(&name));
        let known = |name: &String| read::either(name).iter().all(|(n, _)| there(n) || on(n));
        !names.is_empty() && names.iter().all(known)
    }

    fn say(&mut self, line: &Line, what: What, name: &str, is_new: bool, said: Vec<String>) -> usize {
        let (line, depth) = (line.at, line.depth);
        self.told.push(Told {
            line,
            depth,
            what,
            name: name.to_owned(),
            is_new,
            said,
            unclear: None,
            kept: Vec::new(),
            changed: Vec::new(),
        });
        self.told.len() - 1
    }

    /// Says that a text is kept, and which word was meant if it looks like one.
    fn keep(&mut self, at: usize, text: &str, where_to: &str) {
        let short: String = text.chars().take(60).collect();
        match meant(text) {
            // This says more than that something is missing, as it often follows from it.
            Some(word) => {
                self.told[at].unclear = Some(format!("Is “{short}” meant to be “{word}”? It is {where_to}."));
            }
            None => self.told[at].kept.push(format!("“{short}” is {where_to}.")),
        }
    }

    /// "HOME 20 10.0.20.0/24", or "HOME vlan 20". Whether the line is a network.
    fn network(&mut self, line: &Line) -> bool {
        let said: Vec<Said> = line.said.iter().map(|t| understand(t, &HashMap::new())).collect();
        let plainly = said.contains(&Said::Network);
        // Further in it is a network only when it says so, as an address is of what hangs there.
        if line.depth > 0 && !plainly {
            return false;
        }
        let words: Vec<&str> =
            if line.quoted { &line.tail } else { &line.names[0] }.split_whitespace().collect();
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
        if range.is_none() && number.is_none() && !plainly {
            return false;
        }
        let name = if line.quoted { line.names[0].clone() } else { named.join(" ") };
        // Its number may stand after the colon as well.
        let apart =
            said.iter().find_map(|s| if let Said::Vlans(v) = s { v.parse::<i64>().ok() } else { None });
        let vlan_of = number.or(apart);
        let pieces = said;
        let mut said: Vec<String> = Vec::new();
        said.extend(number.map(|n| format!("VLAN {n}")));
        said.extend(range.map(str::to_owned));
        said.extend(apart.map(|n| format!("in VLAN {n}")));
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
            None => {
                number.is_none() && s.name.as_deref().is_some_and(|n| n.trim().eq_ignore_ascii_case(&name))
            }
        };
        let there = self.document.subnets.iter().find(same).map(|s| s.id.clone());
        let subnet = match there {
            Some(id) => Some(id),
            None => range.or(number.is_none().then_some("")).map(|range| {
                let made = Subnet { vlan_id: vlan_of, name: filled(&name), ..Subnet::new(range) };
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
        for (text, own) in line.said.iter().zip(pieces) {
            match own {
                Said::Reaches(all) => reaches = Some(all),
                Said::Network | Said::Vlans(_) => {}
                Said::Gateway(address) => {
                    self.told[at].said.push(format!("gateway {address}"));
                    if let Some(id) = &subnet {
                        self.document.subnets.update(id.as_str(), |s| s.gateway = Some(address));
                    }
                }
                Said::Note(text) => notes.push(text),
                // Names after the first belong to what it reaches.
                _ if reaches.is_some() => reaches.get_or_insert_default().push(excepted(text)),
                _ => {
                    self.keep(at, text, "kept as a note");
                    notes.push(text.clone());
                }
            }
        }
        if let Some(all) = reaches {
            let id = vlan.clone().or(subnet.clone());
            if let Some(id) = id {
                self.later.push((at, Is::Service(id), Said::Reaches(all)));
            }
        }
        if let Some(notes) = filled(&notes.join(", ")) {
            match (&vlan, &subnet) {
                (Some(id), _) => drop(self.document.vlans.update(id.as_str(), |v| v.notes = Some(notes))),
                (_, Some(id)) => drop(self.document.subnets.update(id.as_str(), |s| s.notes = Some(notes))),
                _ => {}
            }
        }
        true
    }

    fn device_named(&self, name: &str) -> Option<Id> {
        self.device_like(name, None, None)
    }

    /// A device by its name. Of two with one name it is the one that is plugged in here, or
    /// the one with this address, and none that has another address elsewhere.
    fn device_like(&self, name: &str, on: Option<&Id>, address: Option<&str>) -> Option<Id> {
        let own = key(name);
        if let Some(id) = self.nth.get(&(None, own.clone(), 1)) {
            return Some(id.clone());
        }
        let all: Vec<&Device> = self.document.devices.iter().filter(|d| key(&d.name) == own).collect();
        let here = |d: &Device| {
            on.is_some_and(|on| self.document.links.iter().any(|l| l.touches(on) && l.touches(&d.id)))
        };
        let same = |d: &Device| address.is_some() && d.management_ip.as_deref() == address;
        let other = |d: &Device| {
            on.is_some()
                && address.is_some()
                && d.management_ip.as_deref().is_some_and(|a| Some(a) != address)
        };
        let found = all.iter().find(|d| same(d)).or_else(|| all.iter().find(|d| here(d)));
        found.or_else(|| all.iter().find(|d| !other(d))).map(|d| d.id.clone())
    }

    /// A service by its name, one on this machine or service first.
    fn service_named(&self, name: &str, on: Option<&Is>) -> Option<Id> {
        let own = key(name);
        let on = match on {
            Some(Is::Device(id) | Is::Service(id)) => Some(id),
            _ => None,
        };
        let same = |s: &&Service| key(&s.name) == own;
        let here = |s: &&Service| on.is_none() || s.runs_on.first().is_some_and(|t| t.id.as_ref() == on);
        self.document.services.iter().find(|s| same(s) && here(s)).map(|s| s.id.clone())
    }

    /// One line, on what it is under.
    fn line(&mut self, line: &Line, on: Option<Is>) -> Option<Is> {
        let in_chain = self.in_chain;
        if line.is_task {
            let words = "Something to do. It is not added here. Make a task of it.";
            let said = std::iter::once(words.to_owned()).chain(line.said.iter().cloned()).collect();
            self.say(line, What::Todo, &line.names.join(" > "), false, said);
            return None;
        }
        if line.names.len() > 1 {
            return self.chain(line, on);
        }
        // An address or a name in the network may stand right after the name.
        let mut words: Vec<&str> =
            if line.quoted { &line.tail } else { &line.names[0] }.split_whitespace().collect();
        let least = usize::from(!line.quoted);
        let mut said: Vec<Said> = Vec::new();
        while words.len() > least {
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
        let name = if line.quoted { line.names[0].clone() } else { words.join(" ") };
        if let Some(port) = &line.port {
            if let Some(Is::Device(over)) = &on
                && self.is_remark(&name, line)
            {
                let over = over.clone();
                return self.port_note(line, &over, port, &name);
            }
            said.push(Said::AtPort(port.clone()));
        }
        let is_known = |t: &str| !matches!(understand(t, &self.nets), Said::Words(_));
        let runs = |t: &str| matches!(understand(t, &self.nets), Said::System(_) | Said::Kind(_));
        let pieces: Vec<String> = line.said.iter().flat_map(|t| plain::parts(t, &is_known, &runs)).collect();
        // What stands after a battery is what it feeds.
        let named: Vec<Option<DeviceType>> = pieces
            .iter()
            .map(|t| if let Said::Device(k, _) = understand(t, &self.nets) { Some(k) } else { None })
            .collect();
        // "UPS: server" is a server of that name, unless there is one called "server" for it to feed.
        let kinds = || pieces.iter().zip(&named).filter_map(|(t, k)| Some((t, k.as_ref()?)));
        let is_other = kinds().any(|(_, k)| *k == DeviceType::Generic)
            || kinds().count() == 1 && kinds().all(|(t, _)| !self.is_listed(t));
        let is_battery =
            named.contains(&Some(DeviceType::Ups)) || kind_in(&name) == Some(DeviceType::Ups) && !is_other;
        let mut open = false;
        let mut feeds: Vec<String> = Vec::new();
        for text in &pieces {
            let own = understand(text, &self.nets);
            let is_name = match &own {
                Said::Words(_) | Said::Kind(_) => true,
                Said::Device(kind, _) => *kind != DeviceType::Ups,
                _ => false,
            };
            if is_battery && is_name {
                feeds.push(text.clone());
                continue;
            }
            // "Shop Wi-Fi: wifi" is what gives it, and "Printer: wifi" is what uses it.
            let own = match own {
                Said::Air
                    if named.iter().all(Option::is_none)
                        && kind_in(&name).is_none_or(|k| k == DeviceType::AccessPoint) =>
                {
                    Said::Device(DeviceType::AccessPoint, text.clone())
                }
                own => own,
            };
            // Names after the first belong to what it needs.
            // So does a name of the list that is a word for something else as well, such as "DHCP".
            let is_name =
                matches!(own, Said::Words(_) | Said::Kind(_) | Said::Device(..)) || self.is_listed(text);
            match (said.last_mut(), own) {
                (_, Said::Needs(all)) => {
                    let mut own = Vec::new();
                    all.iter().for_each(|name| read::add_needs(&mut own, &mut open, name));
                    said.push(Said::Needs(own));
                }
                (_, Said::Better(all)) => {
                    let mut own = Vec::new();
                    all.iter().for_each(|name| read::add_needs(&mut own, &mut open, name));
                    said.push(Said::Better(own));
                }
                (Some(Said::Needs(all) | Said::Better(all)), _) if is_name => {
                    read::add_needs(all, &mut open, text);
                }
                (_, own) => said.push(own),
            }
        }
        let nth = said.iter().find_map(|s| if let Said::Nth(n) = s { Some(*n) } else { None }).unwrap_or(1);
        said.retain(|s| !matches!(s, Said::Nth(_)));
        self.turn = nth;
        let twin = self.twins.contains(&key(&name)).then_some(nth);
        let ups = matches!(&on, Some(Is::Device(id)) if self.kind_of(id) == Some(DeviceType::Ups));
        let plain_thing = |s: &Said| matches!(s, Said::Device(DeviceType::Generic, _));
        let is_thing = said.iter().any(plain_thing);
        if said.iter().any(|s| matches!(s, Said::Device(..)) && !plain_thing(s)) {
            said.retain(|s| !plain_thing(s));
        }
        let kind = said.iter().find_map(|s| if let Said::Device(k, _) = s { Some(k.clone()) } else { None });
        // "pi-hole: DNS" under a server says what the program does, and "Mail gateway: mail server"
        // what runs there. "device" beside it makes a thing of its own of it.
        let host = match &on {
            Some(Is::Device(id)) => self.kind_of(id).as_ref().is_some_and(is_host),
            on => on.is_some(),
        };
        let runs_here = host && !in_chain && !is_thing && kind.as_ref().is_some_and(is_program);
        let kind = kind.filter(|_| !runs_here);
        let mut runs = said.iter().any(|s| matches!(s, Said::Service | Said::Online | Said::Nowhere));
        if runs_here && service_word(&name).is_none() {
            runs = true;
            let what = said.iter_mut().find(|s| matches!(s, Said::Device(..)));
            if let Some(own) = what
                && let Said::Device(_, text) = own
                && let Some(known) = service_word(text)
            {
                *own = Said::Kind(known.slug);
            }
        }
        // Under a UPS: by its name alone, or the thing itself, which is then plugged into it and not
        // joined to it.
        let is_said = said.iter().any(|s| !matches!(s, Said::AtPort(_)))
            || self.over.contains(&line.at)
            || kind_in(&name).is_some();
        let is_elsewhere = self.typed.get(&key(&name)).is_some_and(|n| *n > 1);
        let by_name = match self.device_named(&name) {
            Some(_) => !is_said,
            None => !is_said || is_elsewhere && !self.over.contains(&line.at),
        };
        if ups && !runs && kind.is_none() && by_name {
            // What is under a UPS is plugged into it, and may come further down in the list.
            let outlet =
                said.iter().find_map(|s| if let Said::AtPort(p) = s { Some(p.clone()) } else { None });
            let at = self.say(line, What::Known, &name, false, vec!["plugged into it".into()]);
            for own in said.iter().filter(|s| !matches!(s, Said::AtPort(_))) {
                let text = in_words(own);
                if !text.is_empty() {
                    self.told[at]
                        .kept
                        .push(format!("“{text}” is left out here. Say it where {name} has its own line."));
                }
            }
            if let Some(Is::Device(id)) = &on {
                self.plugs.push((at, id.clone(), None, name, outlet));
            }
            return None;
        }
        if runs {
            return Some(self.service(line, &name, said, on, twin));
        }
        if let Some(Is::Device(id)) = on.as_ref().filter(|_| ups) {
            let outlet =
                said.iter().find_map(|s| if let Said::AtPort(p) = s { Some(p.clone()) } else { None });
            said.retain(|s| !matches!(s, Said::AtPort(_)));
            let guess = kind.or_else(|| kind_in(&name));
            let found = match twin {
                Some(n) => self.nth.get(&(None, key(&name), n)).cloned(),
                None => self.device_named(&name),
            };
            let own = self.device(line, found, &name, guess, said, None);
            let at = self.told.len() - 1;
            self.told[at].said.push("plugged into it".into());
            if let Is::Device(own) = &own {
                self.plugs.push((at, id.clone(), Some(own.clone()), name, outlet));
            }
            return Some(own);
        }
        let address =
            said.iter().find_map(|s| if let Said::Address(a) = s { Some(a.as_str()) } else { None });
        let parent = if let Some(Is::Device(id)) = &on { Some(id) } else { None };
        let found = match twin {
            Some(n) => self.nth.get(&(None, key(&name), n)).cloned(),
            None => self.device_like(&name, parent, address).or_else(|| self.the_only(&name, line)),
        };
        if let Some(id) = found {
            let own = self.device(line, Some(id), &name, None, said, on);
            self.feed(line, &own, feeds);
            return Some(own);
        }
        // A service that is there already, typed at the left edge, is that one.
        if on.is_none() && kind.is_none() && self.service_named(&name, None).is_some() {
            return Some(self.service(line, &name, said, on, twin));
        }
        let service =
            said.iter().find_map(|s| if let Said::Kind(slug) = s { known::find(slug) } else { None });
        let carries = match &on {
            Some(Is::Service(_)) => true,
            Some(Is::Device(id)) => {
                // Anything may run on a computer. A switch or a router runs what is known to run,
                // and joins the rest.
                let host = self.kind_of(id).as_ref().is_some_and(is_host);
                !in_chain
                    && (host
                        || kind.is_none()
                            && device_word(&name).is_none()
                            && (service.is_some() || service_word(&name).is_some()))
            }
            _ => false,
        };
        let by_name = device_word(&name).or_else(|| if carries { None } else { kind_in(&name) });
        // What runs somewhere, and nobody has said where.
        let is_own = |k: &&known::Kind| k.group != known::Group::Network && !is_platform(k);
        if on.is_none()
            && !in_chain
            && kind.is_none()
            && by_name.is_none()
            && service_word(&name).filter(is_own).is_some()
        {
            return Some(self.service(line, &name, said, on, twin));
        }
        if kind.is_none()
            && carries
            && (by_name.is_none() || service_word(&name).is_some() || service.is_some())
        {
            return Some(self.service(line, &name, said, on, twin));
        }
        // A firewall that is called by what it runs.
        let system = service_word(&name).filter(|k| k.group == known::Group::Network);
        let walls = |s: &Said| matches!(s, Said::Kind(slug) if known::find(slug).is_some_and(|k| k.group == known::Group::Network));
        let made = said
            .iter()
            .find_map(|s| if let Said::Made(maker, _) = s { Some(maker.to_lowercase()) } else { None });
        let made = made.and_then(|m| match m.as_str() {
            "synology" | "qnap" => Some(DeviceType::Nas),
            "apc" | "eaton" | "cyberpower" => Some(DeviceType::Ups),
            _ => None,
        });
        let wall = system.is_some() || on.is_none() && said.iter().any(walls);
        let guess = kind.or(by_name).or_else(|| wall.then_some(DeviceType::Firewall)).or(made);
        let own = self.device(line, None, &name, guess, said, on);
        self.feed(line, &own, feeds);
        Some(own)
    }

    /// What is in a port and is nothing that could be plugged in: "p8 broken led but works".
    fn is_remark(&self, name: &str, line: &Line) -> bool {
        name.split_whitespace().count() > 1
            && self.device_named(name).is_none()
            && kind_in(name).is_none()
            && service_word(name).is_none()
            && line.said.iter().all(|t| matches!(understand(t, &self.nets), Said::Words(_) | Said::Note(_)))
    }

    fn port_note(&mut self, line: &Line, over: &Id, port: &str, words: &str) -> Option<Is> {
        let at = self.say(line, What::Known, &format!("Port {port}"), false, Vec::new());
        let text = format!("Port {port}: {words}");
        self.document.devices.update(over.as_str(), |d| {
            match d.interfaces.iter_mut().find(|p| p.name == port) {
                Some(own) => own.notes = Some(words.to_owned()),
                None => add_note(&mut d.notes, text),
            }
        });
        self.told[at].kept.push(format!("“{words}” is kept as a note."));
        for own in &line.said {
            self.told[at].kept.push(format!("“{own}” is left out, as nothing is in this port."));
        }
        None
    }

    /// "p3 nas" is the one there is, whatever it is called.
    fn the_only(&mut self, name: &str, line: &Line) -> Option<Id> {
        line.port.as_ref()?;
        let kind = kind_in(name)?;
        let all: Vec<(Id, String)> = self
            .document
            .devices
            .iter()
            .filter(|d| d.device_type == kind)
            .map(|d| (d.id.clone(), d.name.clone()))
            .collect();
        let [(id, called)] = all.as_slice() else { return None };
        // "AP upstairs" says more than "AP".
        let is_bare = device_word(called) == Some(kind.clone()) && !called.contains(' ');
        if is_bare && name.contains(' ') {
            self.document.devices.update(id.as_str(), |d| d.name = name.to_owned());
        } else if !is_bare && device_word(name) != Some(kind) {
            return None;
        }
        Some(id.clone())
    }

    fn feed(&mut self, line: &Line, ups: &Is, feeds: Vec<String>) {
        let at = self.told.iter().rposition(|t| t.line == line.at);
        if let (Is::Device(ups), Some(at)) = (ups, at) {
            self.fed.extend(feeds.into_iter().map(|name| (at, ups.clone(), name)));
        }
    }

    fn kind_of(&self, id: &Id) -> Option<DeviceType> {
        self.document.devices.get(id.as_str()).map(|d| d.device_type.clone())
    }

    /// "Internet > ONT > gate": each is joined to the next.
    fn chain(&mut self, line: &Line, on: Option<Is>) -> Option<Is> {
        let mut last = on;
        let mut said: Vec<String> = Vec::new();
        let (mut kept, mut unclear) = (Vec::new(), None);
        let mut new = false;
        for (n, name) in line.names.iter().enumerate() {
            let own = Line {
                at: line.at,
                depth: line.depth,
                names: vec![name.clone()],
                quoted: false,
                tail: String::new(),
                port: line.port.clone().filter(|_| n == 0),
                is_task: false,
                is_word: false,
                is_keyed: false,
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
                if n + 1 == line.names.len() && !line.said.is_empty() {
                    kept.extend(told.kept);
                    unclear = unclear.or(told.unclear);
                }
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
        if let Some(told) = self.told.last_mut() {
            (told.kept, told.unclear) = (kept, unclear);
        }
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
            let tablet = kind == Some(DeviceType::Mobile) && names_tablet(name);
            let made = Device {
                name: name.to_owned(),
                look: tablet.then(|| "tablet".into()),
                ..Device::new(kind.clone().unwrap_or(DeviceType::Generic), x, y, self.layer.clone())
            };
            let id = made.id.clone();
            self.document.devices.insert(made);
            id
        });
        let shown = self.kind_of(&id).unwrap_or(DeviceType::Generic);
        if is_new {
            self.made.insert(id.clone());
            if self.twins.contains(&key(name)) {
                self.add_twin(None, &key(name), id.clone());
            }
        }
        // Said to be one thing here and another there, by the same list.
        let what = said.iter().find_map(|s| if let Said::Device(k, _) = s { Some(k.clone()) } else { None });
        let before = what.map(|k| (k.clone(), self.kinds.insert(id.clone(), (line.at, k))));
        let before = before.and_then(|(now, was)| was.filter(|(_, was)| *was != now));
        let ours = self.made.contains(&id);
        let at = self.say(line, What::Device(shown.clone()), name, ours, Vec::new());
        if let Some((other, was)) = before {
            let was = was.label();
            self.unclear(
                at,
                format!(
                    "Line {} says that {name} is a {was}, and it can be only one. If this is another thing of that name, add “2nd of this name”.",
                    other + 1
                ),
            );
        }
        if is_new && kind.is_none() {
            self.told[at].unclear =
                Some("Say what it is after its name, such as “switch” or “server”.".into());
        }
        let mut wire: Vec<Said> = Vec::new();
        for own in said {
            let on_the_wire = matches!(
                own,
                Said::Speed(_)
                    | Said::UpDown(..)
                    | Said::Vlans(_)
                    | Said::Poe
                    | Said::AtPort(_)
                    | Said::OwnPort(_)
                    | Said::Air
            );
            if on_the_wire {
                wire.push(own);
                continue;
            }
            if let Said::Shares(slug, names) = &own {
                for name in names {
                    self.share(at, &id, slug, name);
                }
                continue;
            }
            if let Said::Also(_) = own {
                self.later.push((at, Is::Device(id.clone()), own));
                continue;
            }
            let ports = |s: &Self| s.document.devices.get(id.as_str()).map_or(0, |d| d.interfaces.len());
            let before = ports(self);
            let odd = if let Said::Words(text) = &own { Some(text.clone()) } else { None };
            let words = self.of_device(&id, &shown, own);
            if let Some(text) = self.odd.take() {
                self.told[at].kept.push(format!("“{text}” is kept as a note."));
            }
            if ports(self) != before {
                self.fresh.insert(id.clone());
            }
            match odd.filter(|_| !words.is_empty()) {
                Some(text) => {
                    let own = self.document.devices.get(id.as_str());
                    let is_role = own.is_some_and(|d| d.role.as_deref() == Some(&text));
                    let is_note = own.is_some_and(|d| d.notes.as_deref().is_some_and(|n| n.contains(&text)));
                    match (is_role, is_note) {
                        (true, _) => self.keep(at, &text, "kept as what it is for"),
                        (_, true) => self.keep(at, &text, "kept as a note"),
                        _ => self.told[at].said.extend(words),
                    }
                }
                None => self.told[at].said.extend(words),
            }
        }
        if let Some(kind) = self.kind_of(&id) {
            self.told[at].what = What::Device(kind);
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
            let loose: Vec<String> = wire
                .into_iter()
                .filter_map(|s| match s {
                    Said::Speed(speed) => Some(speed),
                    Said::Vlans(all) => Some(format!("VLAN {all}")),
                    Said::Poe => Some("power over the cable".into()),
                    Said::AtPort(port) if !port.is_empty() => Some(format!("port {port}")),
                    Said::OwnPort(port) => Some(format!("own port {port}")),
                    Said::Air => Some("Wi-Fi".into()),
                    _ => None,
                })
                .collect();
            // It is said of the cable, and there is none.
            if !loose.is_empty() {
                let words = loose.join(", ");
                self.told[at].kept.push(format!(
                    "Nothing says yet what it is joined to, so “{words}” is left out. Put it under that."
                ));
            }
        }
        Is::Device(id)
    }

    /// Writes one thing that is said of a device, and says it back.
    fn of_device(&mut self, id: &Id, kind: &DeviceType, said: Said) -> Vec<String> {
        let (mut out, mut lost) = (Vec::new(), String::new());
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
                // What is said counts for more than what it is called.
                if d.device_type == DeviceType::Mobile {
                    let was = d.look.as_deref() == Some("tablet");
                    if is_tablet(&text) {
                        d.look = Some("tablet".into());
                    } else if was {
                        d.look = None;
                    }
                }
                if d.device_type != DeviceType::Generic
                    && plain(&text) != "tablet"
                    && plain(&text) != plain(d.device_type.label())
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
            Said::Ports(count, kind, speed, called) => {
                let plain = kind.as_deref().unwrap_or("RJ45") == "RJ45";
                let name = |n: usize| match (&called, &kind) {
                    (Some(name), _) if count == 1 && !name.is_empty() => name.clone(),
                    (Some(name), _) => format!("{name}{n}"),
                    (None, Some(kind)) if !plain => format!("{kind}{n}"),
                    _ => n.to_string(),
                };
                for n in 1..=count {
                    if d.interfaces.iter().all(|p| p.name != name(n)) {
                        d.interfaces.push(Interface {
                            kind: kind.clone(),
                            speed: filled(&speed),
                            ..Interface::new(name(n))
                        });
                    }
                }
                let kind = kind.unwrap_or_default();
                let words = if count == 1 { "port" } else { "ports" };
                let called = called.map(|c| format!(" called {c}")).unwrap_or_default();
                let words = format!("{count} {words} {kind} {speed}{called}");
                out.push(words.split_whitespace().collect::<Vec<_>>().join(" "));
            }
            Said::Wifi(name, vlan) => {
                out.push(format!("Wi-Fi {name}"));
                match d.wifi.iter_mut().find(|w| w.name == name) {
                    Some(own) => own.vlan = vlan.or(own.vlan),
                    None => d.wifi.push(Wifi::new(name, vlan)),
                }
            }
            Said::Role(text) => {
                out.push(text.clone());
                d.role = Some(text);
            }
            Said::Maker(text) => {
                out.push(text.clone());
                d.vendor = Some(text);
            }
            Said::Model(text) => {
                out.push(text.clone());
                d.model = Some(text);
            }
            Said::Note(text) => {
                out.push(text.clone());
                add_note(&mut d.notes, text);
            }
            Said::Made(maker, model) => {
                out.push(format!("{maker} {model}"));
                (d.vendor, d.model) = (Some(maker), Some(model));
            }
            Said::Dhcp => out.push("its address by DHCP".into()),
            Said::Wired => out.push("by cable".into()),
            Said::NamedPool(name, layout, size) => {
                let words = [Some(name.clone()), layout.clone(), size.clone()];
                out.push(words.into_iter().flatten().collect::<Vec<_>>().join(", "));
                match d.pools.iter_mut().find(|p| p.name.trim().eq_ignore_ascii_case(&name)) {
                    Some(pool) => (pool.layout, pool.size) = (layout, size),
                    None => d.pools.push(Pool { layout, size, ..Pool::new(name) }),
                }
            }
            // It has it already, wherever it stands.
            Said::Words(text) if has_words(d, &text) => {}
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
                } else {
                    add_note(&mut d.notes, text);
                }
            }
            other => {
                lost = in_words(&other);
                if !lost.is_empty() {
                    add_note(&mut d.notes, lost.clone());
                }
            }
        });
        self.odd = Some(lost).filter(|t| !t.is_empty());
        out
    }

    /// A folder that a machine shares, as a service of it.
    fn share(&mut self, at: usize, on: &Id, slug: &str, name: &str) {
        let there =
            Running::new(self.document).all_on(on).into_iter().any(|(_, s)| plain(&s.name) == plain(name));
        if !there {
            let kind = Some(slug.to_owned()).filter(|k| !k.is_empty());
            let made = Service { kind, runs_on: vec![Target::device(on.clone())], ..Service::new(name) };
            self.document.services.insert(made);
        }
        self.told[at].said.push(format!("shares {name}"));
    }

    /// Joins a device to what it is under, once.
    fn join(&mut self, at: usize, from: &Id, to: &Id, said: Vec<Said>) {
        let name =
            |d: &Document, id: &Id| d.devices.get(id.as_str()).map(|d| d.name.clone()).unwrap_or_default();
        let there =
            self.document.links.iter().find(|l| l.touches(from) && l.touches(to)).map(|l| l.id.clone());
        let is_new = there.is_none();
        let id = there.unwrap_or_else(|| {
            let link = Link::new(from.clone(), to.clone(), self.layer.clone());
            let id = link.id.clone();
            self.document.links.insert(link);
            id
        });
        let mut words = vec![format!("on {}", name(self.document, from))];
        // A phone has no socket for a cable, and what hangs on an access point is on its Wi-Fi.
        let kinds = (self.kind_of(from), self.kind_of(to));
        let mut said = said;
        if is_new
            && !said.iter().any(|s| matches!(s, Said::Air | Said::Speed(_) | Said::AtPort(_) | Said::Poe))
            && (kinds.1 == Some(DeviceType::Mobile)
                || kinds.0 == Some(DeviceType::AccessPoint)
                    && matches!(
                        kinds.1,
                        Some(
                            DeviceType::Laptop
                                | DeviceType::EndUser
                                | DeviceType::Tv
                                | DeviceType::Iot
                                | DeviceType::Printer
                                | DeviceType::Camera
                        )
                    ))
        {
            said.push(Said::Air);
        }
        // One cable is in one port at each end.
        for (at_far, is_one) in [
            (true, |s: &&Said| matches!(s, Said::OwnPort(_))),
            (false, |s: &&Said| matches!(s, Said::AtPort(_))),
        ] as [(bool, fn(&&Said) -> bool); 2]
        {
            for more in said.iter().filter(is_one).skip(1) {
                let end = if at_far { "at its own end" } else { "above it" };
                let text = in_words(more);
                self.told[at]
                    .kept
                    .push(format!("“{text}” is left out, as it is in another port {end} already."));
            }
        }
        // Its ports are given out at the end, when all of them are written down.
        let wanted = said.iter().find_map(|s| if let Said::AtPort(p) = s { Some(p.clone()) } else { None });
        let own = said.iter().find_map(|s| if let Said::OwnPort(p) = s { Some(p.clone()) } else { None });
        // What was joined before and has its ports, or has none, stays as it is.
        let air = said.contains(&Said::Air)
            || self.document.links.get(id.as_str()).is_some_and(|l| l.link_type.as_deref() == Some("Wi-Fi"));
        // Somebody said that it is not known.
        let unknown = wanted.as_deref() == Some("");
        let wanted = wanted.filter(|w| !w.is_empty());
        let open = !air && !unknown && (is_new || self.fresh.contains(from) || self.fresh.contains(to));
        if open || wanted.is_some() || own.is_some() {
            self.ends.push((at, id.clone(), from.clone(), wanted, own, open));
        }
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
                        if l.vlan.as_ref() != Some(&all) {
                            l.mode = all.contains([',', '-']).then_some(LinkMode::Trunk);
                            l.vlan = Some(all);
                        }
                    }
                    Said::Poe => {
                        words.push("power over the cable".into());
                        l.poe = Some(true);
                    }
                    Said::Air => {
                        words.push("over Wi-Fi".into());
                        l.link_type = Some("Wi-Fi".into());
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
            for (at, id, from, wanted, own, open) in ends.iter().filter(|e| e.3.is_some() == named) {
                let Some(link) = self.document.links.get(id.as_str()).cloned() else { continue };
                let turned = link.source_id != *from;
                let far = if turned { &link.source_id } else { &link.target_id };
                let far = far.clone();
                let far = &far;
                let (near_now, far_now) = match turned {
                    true => (link.target_iface_id.clone(), link.source_iface_id.clone()),
                    false => (link.source_iface_id.clone(), link.target_iface_id.clone()),
                };
                let asked = wanted.as_deref().and_then(|w| self.free_port(from, Some(w)));
                if let (Some(wanted), None) = (wanted, &asked) {
                    self.unclear(*at, format!("There is no port called {wanted} above it."));
                }
                let near = asked.or(near_now).or_else(|| self.free_port(from, None).filter(|_| *open));
                let named = own.as_deref().and_then(|w| self.free_port(far, Some(w)));
                if let (Some(own), None) = (own, &named) {
                    self.unclear(*at, format!("It has no port called {own}."));
                }
                let far = named.or(far_now).or_else(|| self.free_port(far, None).filter(|_| *open));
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

    /// `twin` is which one of several with this name it is, where there are several.
    fn service(
        &mut self,
        line: &Line,
        name: &str,
        said: Vec<Said>,
        on: Option<Is>,
        twin: Option<usize>,
    ) -> Is {
        let kind = said.iter().find_map(|s| if let Said::Kind(slug) = s { known::find(slug) } else { None });
        let plainly = said.contains(&Said::Service);
        let kind = kind.or_else(|| service_word(name).filter(|_| !plainly));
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
        let target = match (&on, target) {
            // The system itself is on the machine.
            (Some(Is::Device(id)), Some(_)) if kind.is_some_and(is_platform) => {
                Some(Target::device(id.clone()))
            }
            (_, target) => target,
        };
        let target = if said.contains(&Said::Online) { Some(Target::internet()) } else { target };
        let place = match &target {
            Some(t) if t.kind == TargetKind::Internet => Some(Place::Internet),
            Some(t) => t.id.clone().map(Place::On),
            None => said.contains(&Said::Nowhere).then_some(Place::Nowhere),
        };
        let found = match (twin, &place) {
            (Some(n), Some(place)) => self.nth.get(&(Some(place.clone()), key(name), n)).cloned(),
            _ => self.service_at(name, place.as_ref(), on.as_ref()),
        };
        let is_new = found.is_none();
        let id = found.unwrap_or_else(|| {
            let made = match kind {
                Some(kind) => bare(known::new_service(kind, target.clone())),
                None => Service { runs_on: target.clone().into_iter().collect(), ..Service::new(name) },
            };
            // "plex" is written as its makers do, and a name of one's own as it is typed.
            let own = kind.filter(|k| !line.quoted && plain(k.name) == plain(name));
            let own = own.map(|k| k.name.to_owned());
            let made = Service { name: own.unwrap_or_else(|| name.to_owned()), ..made };
            let id = made.id.clone();
            self.document.services.insert(made);
            if twin.is_some() {
                self.add_twin(Some(place.unwrap_or(Place::Nowhere)), &key(name), id.clone());
            }
            id
        });
        let shown = self.document.services.get(id.as_str());
        let (slug, name) =
            shown.map(|s| (s.kind.clone().unwrap_or_default(), s.name.clone())).unwrap_or_default();
        let at = self.say(line, What::Service(slug), &name, is_new, Vec::new());
        for own in said {
            match own {
                Said::Needs(_) | Said::Better(_) | Said::Reach(_, Some(_)) | Said::OnPool(_) => {
                    self.later.push((at, Is::Service(id.clone()), own));
                    continue;
                }
                _ => {}
            }
            let odd = if let Said::Words(text) = &own { Some(text.clone()) } else { None };
            let words = self.of_service(&id, own);
            if let Some(text) = self.odd.take() {
                self.told[at].kept.push(format!("“{text}” is kept as a note."));
            }
            match odd {
                Some(text) if !words.is_empty() => self.keep(at, &text, "kept as a note"),
                _ => self.told[at].said.extend(words),
            }
        }
        Is::Service(id)
    }

    /// The service of this name that a line means: the one that runs there, else one that is deeper on
    /// that machine, and any when the line does not say where.
    fn service_at(&self, name: &str, place: Option<&Place>, on: Option<&Is>) -> Option<Id> {
        let Some(place) = place else { return self.any_service(name) };
        let own = key(name);
        let here = |s: &&Service| self.place_of(s) == *place;
        if let Some(found) = self.document.services.iter().filter(here).find(|s| key(&s.name) == own) {
            return Some(found.id.clone());
        }
        let Some(Is::Device(id)) = on else { return None };
        let all = Running::new(self.document).all_on(id);
        let exact = all.iter().find(|(_, s)| key(&s.name) == own);
        // One that has a line of its own is another one, and of two lines each is one.
        let exact = exact.filter(|_| self.typed.get(&own).is_none_or(|n| *n < 2));
        let alike = |s: &Service| {
            loose(&s.name) == loose(name) && !own.is_empty() && !self.typed.contains_key(&key(&s.name))
        };
        exact.or_else(|| all.iter().find(|(_, s)| alike(s))).map(|(_, s)| s.id.clone())
    }

    fn of_service(&mut self, id: &Id, said: Said) -> Vec<String> {
        let (mut out, mut lost) = (Vec::new(), String::new());
        self.document.services.update(id.as_str(), |s| match said {
            Said::Address(text) => {
                out.push(text.clone());
                if let Some(name) = s.address.take().filter(|a| host_like(a) && *a != text) {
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
            Said::Size(size) => {
                out.push(size.clone());
                s.size = Some(size);
            }
            Said::Online => out.push("on the internet".into()),
            Said::Nowhere => {}
            // It has it already.
            Said::Words(text) if s.notes.as_deref().is_some_and(|n| n.contains(&text)) => {}
            Said::System(text)
            | Said::Words(text)
            | Said::Device(_, text)
            | Said::Note(text)
            | Said::Role(text) => {
                out.push(text.clone());
                add_note(&mut s.notes, text);
            }
            other => {
                lost = in_words(&other);
                if !lost.is_empty() {
                    add_note(&mut s.notes, lost.clone());
                }
            }
        });
        self.odd = Some(lost).filter(|t| !t.is_empty());
        out
    }

    /// "Internet" and "Router" one below the other are joined, when there is one of each.
    fn join_outside(&mut self) {
        let of = |s: &Self, kinds: &[DeviceType]| -> Vec<Id> {
            let all = s.document.devices.iter().filter(|d| kinds.contains(&d.device_type));
            all.map(|d| d.id.clone()).collect()
        };
        let lines = of(self, &[DeviceType::Isp]);
        let mut edge = of(self, &[DeviceType::Ont, DeviceType::Modem]);
        if edge.is_empty() {
            edge = of(self, &[DeviceType::Firewall, DeviceType::Router]);
        }
        let ([line], [edge]) = (lines.as_slice(), edge.as_slice()) else { return };
        let ours = self.made.contains(line) || self.made.contains(edge);
        if !ours || self.document.links.iter().any(|l| l.touches(line)) {
            return;
        }
        self.document.links.insert(Link::new(line.clone(), edge.clone(), self.layer.clone()));
        let name = self.document.devices.get(line.as_str()).map(|d| d.name.clone()).unwrap_or_default();
        let to = self.document.devices.get(edge.as_str()).map(|d| d.name.clone()).unwrap_or_default();
        if let Some(told) = self.told.iter_mut().find(|t| t.name == to && matches!(t.what, What::Device(_))) {
            told.said.push(format!("on {name}"));
        }
    }

    /// What refers to other lines, now that all of them are there.
    fn finish(&mut self) {
        // "A > B > C" does not say what they are.
        for at in 0..self.told.len() {
            if self.told[at].what != What::Chain || !self.told[at].is_new {
                continue;
            }
            let names: Vec<String> = self.told[at].name.split(" > ").map(str::to_owned).collect();
            let bare = names
                .into_iter()
                .find(|n| self.device_named(n).and_then(|id| self.kind_of(&id)) == Some(DeviceType::Generic));
            if let Some(name) = bare {
                self.unclear(
                    at,
                    format!("Say what {name} is on a line of its own, such as “{name}: firewall”."),
                );
            }
        }
        self.join_outside();
        self.give_ports();
        for (at, ups, name) in std::mem::take(&mut self.fed) {
            if let Some(id) = self.device_named(&name).filter(|id| *id != ups) {
                self.told[at].said.push(format!("feeds {name}"));
                if !self.document.plugs.iter().any(|p| p.device_id == id && p.into_id.as_ref() == Some(&ups))
                {
                    self.document.plugs.insert(Plug::new(id, Some(ups)));
                }
            } else {
                self.told[at].kept.push(format!("“{name}” is kept as a note."));
                self.document.devices.update(ups.as_str(), |d| add_note(&mut d.notes, name));
            }
        }
        for (at, ups, own, name, outlet) in std::mem::take(&mut self.plugs) {
            let Some(id) = own.or_else(|| self.device_named(&name)) else {
                self.unclear(at, format!("There is no device called {name}."));
                if let Some(outlet) = outlet {
                    self.told[at].kept.push(format!("“outlet {outlet}” is left out with it."));
                }
                continue;
            };
            let outlet_id = outlet.as_deref().and_then(|o| {
                let ends =
                    |p: &&Interface| p.name.eq_ignore_ascii_case(o) || p.name.ends_with(&format!(" {o}"));
                Some(self.document.devices.get(ups.as_str())?.interfaces.iter().find(ends)?.id.clone())
            });
            if let Some(outlet) = &outlet {
                if outlet_id.is_some() {
                    self.told[at].said.push(format!("outlet {outlet}"));
                } else {
                    self.told[at].kept.push(format!("The UPS has no outlet called “{outlet}”."));
                }
            }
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
                    all.iter().for_each(|name| self.need(at, &id, name, false));
                }
                (Is::Service(id), Said::Better(all)) => {
                    all.iter().for_each(|name| self.need(at, &id, name, true));
                }
                (Is::Service(id), Said::OnPool(name)) => self.on_pool(at, &id, &name),
                (Is::Device(id), Said::Also(name)) => match self.device_named(&name) {
                    Some(other) if other != id => {
                        if !self.document.links.iter().any(|l| l.touches(&id) && l.touches(&other)) {
                            self.document.links.insert(Link::new(other, id, self.layer.clone()));
                        }
                        self.told[at].said.push(format!("also on {name}"));
                    }
                    _ => self.unclear(at, format!("There is no device called {name}.")),
                },
                (Is::Service(id), Said::Reach(reach, Some(name))) => {
                    let through = self.service_meant(at, &id, &name).or_else(|| self.service_like(&name));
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
        self.settle_needs();
    }

    /// The first thing that is unclear is told first, as the rest often follows from it.
    fn unclear(&mut self, at: usize, why: String) {
        let told = &mut self.told[at];
        match &told.unclear {
            None => told.unclear = Some(why),
            Some(first) if *first == why => {}
            Some(_) => told.kept.push(why),
        }
    }

    /// A service by its name, or by one that is only written in another way.
    fn any_service(&self, name: &str) -> Option<Id> {
        self.service_named(name, None).or_else(|| self.service_like(name))
    }

    /// The service of just this name that another one means, with "Postgres on den" for the one that
    /// runs there. Of several it is the one on the same machine, and that is said.
    fn service_meant(&mut self, at: usize, of: &Id, name: &str) -> Option<Id> {
        let same = |name: &str| -> Vec<Id> {
            let all = self.document.services.iter().filter(|s| key(&s.name) == key(name) && s.id != *of);
            all.map(|s| s.id.clone()).collect()
        };
        let all = same(name);
        let running = Running::new(self.document);
        let machine = |id: &Id| running.machine(id).map(|d| d.id.clone());
        if all.is_empty() {
            let (name, place) = read::on_place(name)?;
            let place = key(&place);
            let on = |id: &Id| self.where_it_runs(id).is_some_and(|on| key(&on) == place);
            let deep = |id: &Id| running.machine(id).is_some_and(|d| key(&d.name) == place);
            let all = same(&name);
            return all.iter().find(|id| on(id)).or_else(|| all.iter().find(|id| deep(id))).cloned();
        }
        let home = machine(of);
        let found = all.iter().find(|id| home.is_some() && machine(id) == home).or(all.first()).cloned()?;
        let place = |id: &Id| self.where_it_runs(id);
        if all.len() > 1 {
            let here = place(&found).map(|on| format!("the one on {on}")).unwrap_or("the first".into());
            let other = all.iter().filter(|id| **id != found).find_map(place);
            let other = other.map(|on| format!(" For another, write “{name} on {on}”.")).unwrap_or_default();
            let words = format!("There are {} called {name}. This is {here}.{other}", all.len());
            self.told[at].kept.push(words);
        }
        Some(found)
    }

    fn where_it_runs(&self, id: &Id) -> Option<String> {
        let on = self.document.services.get(id.as_str())?.runs_on.first()?;
        match (on.device_id(), on.service_id()) {
            (Some(id), _) => self.document.devices.get(id.as_str()).map(|d| d.name.clone()),
            (_, Some(id)) => self.document.services.get(id.as_str()).map(|s| s.name.clone()),
            _ => Some("the internet".into()),
        }
    }

    fn service_like(&self, name: &str) -> Option<Id> {
        let mut all = self.document.services.iter().filter(|s| loose(&s.name) == loose(name));
        let first = all.next().filter(|_| !loose(name).is_empty())?;
        all.next().is_none().then(|| first.id.clone())
    }

    /// Puts a share on a pool of its machine.
    fn on_pool(&mut self, at: usize, id: &Id, name: &str) {
        // Up through what it runs on.
        let mut on = self.document.services.get(id.as_str()).and_then(|s| s.runs_on.first().cloned());
        for _ in 0..50 {
            let Some(up) = on.as_ref().and_then(Target::service_id) else { break };
            on = self.document.services.get(up.as_str()).and_then(|s| s.runs_on.first().cloned());
        }
        let machine =
            on.as_ref().and_then(Target::device_id).and_then(|d| self.document.devices.get(d.as_str()));
        let pool =
            machine.and_then(|d| d.pools.iter().find(|p| p.name.trim().eq_ignore_ascii_case(name.trim())));
        match pool.map(|p| p.id.clone()) {
            Some(pool) => {
                self.told[at].said.push(format!("on {name}"));
                self.document.services.update(id.as_str(), |s| s.pool_id = Some(pool));
            }
            None => self.unclear(at, format!("Its machine has no storage called {name}.")),
        }
    }

    /// Finds what is needed. It is written down when all of the list is read.
    fn need(&mut self, at: usize, id: &Id, text: &str, optional: bool) {
        let (least, names) = read::count_of(text).unwrap_or((1, text));
        let mut all: Vec<Target> = Vec::new();
        // "a or b": either will do.
        for (name, quoted) in read::either(names) {
            let device = self.device_named(&name).map(Target::device);
            let target = if is_internet(&name) && !quoted {
                if self.service_named(&name, None).is_some_and(|s| s != *id) {
                    self.told[at].kept.push(format!(
                        "“{name}” is the line to the outside here. For the service of that name, write “needs \"{name}\"”."
                    ));
                }
                Some(Target::internet())
            } else {
                let named = self.service_meant(at, id, &name).map(Target::service);
                let like = || self.service_like(&name).filter(|s| s != id).map(Target::service);
                named.or(device).or_else(like)
            };
            match target {
                Some(target) if all.contains(&target) => {}
                Some(target) => all.push(target),
                None => self.unclear(at, format!("There is nothing called {name} for it to need.")),
            }
        }
        if all.is_empty() {
            return;
        }
        let most = all.len() as u32;
        if least > most {
            self.unclear(at, format!("It needs {least} of these, and only {most} is there."));
        }
        let least = least.min(most);
        let need = Need {
            at_least: (least > 1).then_some(least),
            optional: optional.then_some(true),
            ..Need::new(all)
        };
        let word = if optional { "works better with" } else { "needs" };
        // As it was typed, but for "2 of a or b or c".
        let text = if least > 1 { text.replace(" or ", ", ") } else { text.to_owned() };
        self.told[at].said.push(format!("{word} {text}"));
        self.needs.push((at, id.clone(), need));
    }

    /// Writes down what was said of needs. One that names something that was needed before takes the
    /// place of that need, as somebody typed it again to put it right.
    fn settle_needs(&mut self) {
        let mut typed: Vec<(Id, Vec<(usize, Need)>)> = Vec::new();
        for (at, id, need) in std::mem::take(&mut self.needs) {
            match typed.iter_mut().find(|t| t.0 == id) {
                Some((_, all)) => all.push((at, need)),
                None => typed.push((id, vec![(at, need)])),
            }
        }
        for (id, all) in typed {
            let Some(mut now) = self.document.services.get(id.as_str()).map(|s| s.needs.clone()) else {
                continue;
            };
            // Those that are there word for word stay, and nothing takes their place.
            let mut settled: HashSet<Id> = HashSet::new();
            let mut left: Vec<(usize, Need)> = Vec::new();
            for (at, need) in all {
                match now.iter_mut().find(|n| is_same(n, &need)) {
                    Some(own) => {
                        own.suggested = None;
                        settled.insert(own.id.clone());
                    }
                    None if left.iter().any(|(_, n)| is_same(n, &need)) => {}
                    None => left.push((at, need)),
                }
            }
            for (at, need) in left {
                let old =
                    |n: &Need| !settled.contains(&n.id) && n.any_of.iter().any(|t| need.any_of.contains(t));
                let was: Vec<Need> = now.iter().filter(|n| old(n)).cloned().collect();
                // What was only proposed is no word of anybody's.
                let said: Vec<String> =
                    was.iter().filter(|n| n.suggested != Some(true)).map(|n| self.need_words(n)).collect();
                if !said.is_empty() {
                    let new = self.need_words(&need);
                    self.told[at].changed.push((said.join(", "), new));
                }
                let own = match was.first().filter(|_| !self.beside.contains(&at)) {
                    Some(first) => {
                        let made = Need { suggested: None, ..first.clone() };
                        let made = Need {
                            any_of: need.any_of,
                            at_least: need.at_least,
                            optional: need.optional,
                            ..made
                        };
                        now.retain(|n| n.id == first.id || !was.iter().any(|w| w.id == n.id));
                        if let Some(at) = now.iter().position(|n| n.id == first.id) {
                            now[at] = made.clone();
                        }
                        made
                    }
                    None => {
                        now.push(need.clone());
                        need
                    }
                };
                settled.insert(own.id);
            }
            if self.document.services.get(id.as_str()).is_some_and(|s| s.needs != now) {
                self.document.services.update(id.as_str(), |s| s.needs = now);
            }
        }
    }

    /// "DNS or DC02", "2 of a, b, c"
    fn need_words(&self, need: &Need) -> String {
        let name = |t: &Target| match (t.service_id(), t.device_id()) {
            (Some(id), _) => self.document.services.get(id.as_str()).map(|s| s.name.clone()),
            (_, Some(id)) => self.document.devices.get(id.as_str()).map(|d| d.name.clone()),
            _ => Some("internet".into()),
        };
        let names: Vec<String> = need.any_of.iter().filter_map(name).collect();
        let words = match need.at_least.filter(|n| *n > 1) {
            Some(least) => format!("{least} of {}", names.join(", ")),
            None => names.join(" or "),
        };
        if need.is_optional() { format!("{words}, and goes on without") } else { words }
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

fn add_note(notes: &mut Option<String>, text: String) {
    if notes.as_deref().is_none_or(|n| !n.contains(&text)) {
        *notes = Some([notes.take(), Some(text)].into_iter().flatten().collect::<Vec<_>>().join("\n"));
    }
}

/// Whether somebody has said this of a device before.
fn has_words(d: &Device, text: &str) -> bool {
    let made = [d.vendor.as_deref(), d.model.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" ");
    d.role.as_deref() == Some(text) || made == text || d.notes.as_deref().is_some_and(|n| n.contains(text))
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
    let made = text.lines().map(str::trim).filter(|l| !l.is_empty()).enumerate().map(|(n, line)| {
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
        Hardware { id: was.map_or(own.id, |w| w.id.clone()), notes: was.and_then(|w| w.notes.clone()), ..own }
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
    let made = text.lines().map(str::trim).filter(|l| !l.is_empty()).enumerate().map(|(n, line)| {
        let mut parts = line.split(',').map(str::trim).filter(|p| !p.is_empty());
        let name = parts.next().unwrap_or_default().to_owned();
        let (sizes, layout): (Vec<&str>, Vec<&str>) =
            parts.partition(|p| size_in(p).is_some() && !p.chars().next().is_some_and(char::is_alphabetic));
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
        let lines = text.lines().map(str::trim).filter(|l| !l.is_empty()).enumerate();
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
    fn a_tablet_is_one_however_it_is_said_and_no_smartphone() {
        let (d, _) =
            entered("Kitchen: tablet\nStaff tablet 2\nHall iPad\nOtto: phone\nOld tablet: smartphone\n");
        for (name, look) in [
            ("Kitchen", Some("tablet")),
            ("Staff tablet 2", Some("tablet")),
            ("Hall iPad", Some("tablet")),
            ("Otto", None),
            ("Old tablet", None),
        ] {
            let own = device(&d, name);
            assert_eq!((&own.device_type, own.look.as_deref()), (&DeviceType::Mobile, look), "{name}");
        }
        assert_eq!(device(&d, "Kitchen").role, None);
        // The list that is written says it as well.
        let list = write(&d);
        assert!(list.contains("Kitchen: tablet"), "{list}");
        let (again, _) = entered(&list);
        assert_eq!(device(&again, "Kitchen").look.as_deref(), Some("tablet"));
        assert_eq!(device(&again, "Old tablet").look, None);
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

    /// What is written goes round: typed in again it is the same list, and typed into the
    /// design it came from it changes nothing there.
    #[test]
    fn a_design_goes_out_as_a_list_and_comes_back() {
        let mut faults = Vec::new();
        for (name, make) in crate::sizes::ALL {
            let d = make();
            let list = write(&d);
            let (again, told) = entered(&list);
            let odd: Vec<&Told> = told.iter().filter(|t| t.unclear.is_some() || !t.kept.is_empty()).collect();
            if let Some(odd) = odd.first() {
                faults.push(format!("{name}: {} odd lines, such as {odd:?}", odd.name.len()));
            }
            let second = write(&again);
            let differs = list.lines().zip(second.lines()).find(|(a, b)| a != b && !a.starts_with('#'));
            if let Some((a, b)) = differs {
                faults.push(format!("{name}:\n  {a}\n  {b}"));
            }
            // A second cable between the same two is not in the list.
            let counts = |d: &Document| (d.devices.len(), d.services.len(), d.vlans.len(), d.subnets.len());
            if counts(&d) != counts(&again) {
                faults.push(format!("{name}: {:?} came back as {:?}", counts(&d), counts(&again)));
            }
            let mut same = d.clone();
            enter(&mut same, &list);
            if same != d {
                let device = d.devices.iter().zip(same.devices.iter()).find(|(a, b)| a != b);
                let link = d.links.iter().zip(same.links.iter()).find(|(a, b)| a != b);
                let service = d.services.iter().zip(same.services.iter()).find(|(a, b)| a != b);
                faults.push(format!(
                    "{name} changed: {:?} {:?}\n{device:?}\n{link:?}\n{service:?}",
                    counts(&d),
                    counts(&same)
                ));
            }
            if std::env::var("SHOW").is_ok_and(|s| name.contains(&s)) {
                println!("{list}");
            }
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    /// Notes of a home as somebody has them, and what each line is.
    const NOTES: &str = include_str!("typed/samples/notes.txt");
    const SHOP: &str = include_str!("typed/samples/shop.txt");
    const LAB: &str = include_str!("typed/samples/lab.txt");

    fn name_of(d: &Document, id: &Id) -> String {
        d.devices.get(id.as_str()).map(|d| d.name.clone()).unwrap_or_default()
    }

    /// "switch-fw", for each link.
    fn pairs(d: &Document) -> Vec<String> {
        let mut out: Vec<String> = d
            .links
            .iter()
            .map(|l| {
                let mut two = [name_of(d, &l.source_id), name_of(d, &l.target_id)];
                two.sort();
                two.join("-")
            })
            .collect();
        out.sort();
        out
    }

    /// How many lines say that something is not clear or not known.
    fn doubts(told: &[Told]) -> usize {
        told.iter().filter(|t| t.unclear.is_some()).count()
    }

    #[test]
    fn notes_of_a_home_come_out_right() {
        let (d, told) = entered(NOTES);
        let things = told.iter().filter(|t| t.what != What::Beside).count();
        assert_eq!((things, doubts(&told)), (19, 0), "{told:#?}");
        assert_eq!(
            d.vlans.iter().map(|v| (v.vlan_id, v.name.as_str())).collect::<Vec<_>>(),
            [(10, "home"), (20, "iot"), (30, "lab")]
        );
        let kinds: Vec<(&str, &str, Option<&str>)> = d
            .devices
            .iter()
            .map(|d| (d.name.as_str(), d.device_type.as_str(), d.management_ip.as_deref()))
            .collect();
        assert_eq!(
            kinds,
            [
                ("fw", "firewall", Some("192.168.1.1")),
                ("switch", "switch", Some("192.168.1.2")),
                ("dock", "server", Some("192.168.30.10")),
                ("vault", "nas", Some("192.168.30.20")),
                ("AP upstairs", "access-point", Some("192.168.10.3")),
                ("desktop", "end-user", Some("192.168.10.50")),
                ("UPS", "ups", None),
                ("tv", "tv", None),
            ]
        );
        assert_eq!(
            pairs(&d),
            ["AP upstairs-switch", "desktop-switch", "dock-switch", "fw-switch", "switch-tv", "switch-vault"]
        );
        // Each in the port that the notes say.
        let switch = device(&d, "switch");
        let port = |name: &str| {
            let to =
                d.links.iter().find(|l| l.touches(&switch.id) && l.touches(&device(&d, name).id)).unwrap();
            let near = if to.source_id == switch.id { &to.source_iface_id } else { &to.target_iface_id };
            switch.interface(near.as_ref().unwrap().as_str()).unwrap().name.clone()
        };
        assert_eq!(
            ["fw", "dock", "vault", "AP upstairs", "desktop", "tv"].map(port),
            ["1", "2", "3", "4", "5", "6"]
        );
        assert_eq!(switch.interfaces[7].notes.as_deref(), Some("broken led but works"));
        let dock = device(&d, "dock");
        assert_eq!(dock.hardware.iter().map(Hardware::words).collect::<Vec<_>>(), ["ryzen 5600", "64 GB"]);
        assert_eq!(service(&d, "Proxmox VE").runs_on[0].device_id(), Some(&dock.id));
        let vault = device(&d, "vault");
        assert_eq!((vault.vendor.as_deref(), vault.model.as_deref()), (Some("synology"), Some("ds920+")));
        assert_eq!(vault.hardware[0].words(), "4 \u{d7} 8 TB");
        assert_eq!(service(&d, "media").kind.as_deref(), Some("nfs-server"));
        assert_eq!(service(&d, "backups").runs_on[0].device_id(), Some(&vault.id));
        let mut fed: Vec<String> = d.plugs.iter().map(|p| name_of(&d, &p.device_id)).collect();
        fed.sort();
        assert_eq!(fed, ["dock", "fw", "vault"]);
        assert_eq!(device(&d, "UPS").notes.as_deref(), Some("switch is NOT on it, todo"));
        assert_eq!(service(&d, "WireGuard").ports[0].port, Some(51820));
        assert_eq!(device(&d, "fw").system.as_deref(), Some("OPNsense"));
        // What is to do is no thing, and is told.
        assert_eq!(told.last().unwrap().what, What::Todo);
    }

    #[test]
    fn a_shop_typed_as_it_comes_to_mind_comes_out_right() {
        let (d, told) = entered(SHOP);
        assert_eq!(doubts(&told), 0, "{told:#?}");
        let kinds: Vec<(&str, &str)> =
            d.devices.iter().map(|d| (d.name.as_str(), d.device_type.as_str())).collect();
        assert_eq!(
            kinds,
            [
                ("Internet", "isp"),
                ("Router from the phone company", "router"),
                ("Till", "pos"),
                ("Office computer", "end-user"),
                ("Back room computer", "end-user"),
                ("Printer", "printer"),
                ("Camera", "camera"),
                ("Wi-Fi", "access-point"),
                ("my phone", "mobile"),
            ]
        );
        assert_eq!(d.links.len(), 8, "the line to the internet as well: {:?}", pairs(&d));
        let phone = device(&d, "my phone");
        let air = d.links.iter().find(|l| l.touches(&phone.id)).unwrap();
        assert_eq!(air.link_type.as_deref(), Some("Wi-Fi"));
    }

    #[test]
    fn a_lab_typed_without_a_word_about_its_words_comes_out_right() {
        let (d, told) = entered(LAB);
        assert_eq!(doubts(&told), 0, "{told:#?}");
        assert_eq!(device(&d, "apc").device_type, DeviceType::Ups);
        assert_eq!(d.plugs.len(), 3);
        assert_eq!(device(&d, "desktop").device_type, DeviceType::EndUser);
        assert!(pairs(&d).contains(&"desktop-switch".to_owned()));
        assert_eq!(device(&d, "dock").hardware[1].words(), "64 GB");
        assert_eq!(device(&d, "upstairs").model.as_deref(), Some("u6 lite"));
        assert!(d.links.iter().all(|l| l.bandwidth.is_none()), "memory is no speed");
    }

    #[test]
    fn a_service_that_is_there_gets_what_a_line_at_the_edge_says() {
        let (mut d, _) = entered("dock: server, proxmox\n  jellyfin\nvault: nas\n  media: NFS");
        let (devices, services) = (d.devices.len(), d.services.len());
        let told = enter(&mut d, "jellyfin: needs media");
        assert_eq!((d.devices.len(), d.services.len()), (devices, services), "{told:?}");
        assert_eq!(service(&d, "Jellyfin").needs.len(), 1);
        let told = enter(&mut d, "dock\n  jellyfin: needs media");
        assert_eq!((d.services.len(), service(&d, "Jellyfin").needs.len()), (services, 1), "{told:?}");
        // One that is not there is something that runs, and no box.
        let (d, _) = entered("sonarr: needs media");
        assert_eq!((d.devices.len(), d.services.len()), (0, 1));
    }

    #[test]
    fn a_name_says_what_a_thing_is() {
        let kind = |t: &str| plain::kind_in(t).map(|k| k.as_str().to_owned()).unwrap_or_default();
        for (name, want) in [
            ("Office computer", "end-user"),
            ("Router from the phone company", "router"),
            ("my phone", "mobile"),
            ("Printer 2", "printer"),
            ("Router hall", "router"),
            ("Kitchen access point", "access-point"),
            ("Phone company box", ""),
            ("Lentil soup", ""),
            ("Ring Marie about Saturday", ""),
        ] {
            assert_eq!(kind(name), want, "{name}");
        }
    }

    /// The same few machines, the way one or another writes them down.
    #[test]
    fn it_takes_what_people_write_anyway() {
        let ways = [
            ("plain", "core: switch\n  den 10.0.20.15: workstation, 32 GB\n  cellar 10.0.30.5: NAS"),
            ("loud", "CORE: SWITCH\n  DEN 10.0.20.15: WORKSTATION, 32 GB\n  CELLAR 10.0.30.5: NAS"),
            (
                "bullets",
                "- core: switch\n  - den (10.0.20.15): workstation, 32 GB\n  - cellar (10.0.30.5): NAS",
            ),
            (
                "other bullets",
                "\u{2022} core - switch\n    \u{2022} den - 10.0.20.15 - workstation - 32 GB\n    \u{2022} cellar - 10.0.30.5 - NAS",
            ),
            (
                "numbers",
                "1. core: switch\n   1. den: 10.0.20.15, workstation, 32 GB\n   2. cellar: 10.0.30.5, NAS",
            ),
            (
                "ticks and bold",
                "- [x] **core**: switch\n\t- [ ] **den**: `10.0.20.15`, workstation, 32 GB\n\t- [ ] **cellar**: `10.0.30.5`, NAS",
            ),
            ("commas only", "core, switch\n\tden, 10.0.20.15, workstation, 32 GB\n\tcellar, 10.0.30.5, NAS,"),
            ("tabs between", "core\tswitch\n\tden\t10.0.20.15\tworkstation\t32 GB\n\tcellar\t10.0.30.5\tNAS"),
            ("no space", "core:switch\n  den:10.0.20.15;workstation;32 GB\n  cellar:10.0.30.5;NAS"),
            (
                "indented YAML",
                "core:\n  type: switch\n  devices:\n    den:\n      ip: 10.0.20.15\n      type: workstation\n      memory: 32 GB\n    cellar:\n      ip: 10.0.30.5\n      type: NAS",
            ),
            (
                "YAML with names",
                "- name: core\n  type: switch\n  devices:\n    - name: den\n      ip: 10.0.20.15\n      type: workstation\n      ram: 32 GB\n    - name: cellar\n      ip: 10.0.30.5\n      type: nas",
            ),
        ];
        for (way, list) in ways {
            let (d, told) = entered(list);
            assert!(told.iter().all(|t| t.unclear.is_none() && t.kept.is_empty()), "{way}: {told:#?}");
            let mut seen: Vec<(String, &str, Option<&str>)> = d
                .devices
                .iter()
                .map(|d| (d.name.to_lowercase(), d.device_type.as_str(), d.management_ip.as_deref()))
                .collect();
            seen.sort();
            let want = [
                ("cellar".to_owned(), "nas", Some("10.0.30.5")),
                ("core".to_owned(), "switch", None),
                ("den".to_owned(), "end-user", Some("10.0.20.15")),
            ];
            assert_eq!(seen, want, "{way}");
            assert_eq!(d.links.len(), 2, "{way}");
            let den = d.devices.iter().find(|d| d.name.eq_ignore_ascii_case("den")).unwrap();
            assert_eq!(den.hardware.len(), 1, "{way}");
        }
        // Out of a table there is nothing further in, and its heads say what is what.
        let tables = [
            "Name\tIP\tType\tVLAN\nHOME\t10.0.20.0/24\t\t20\nden\t10.0.20.15\tworkstation\t20",
            "| Name | VLAN | IP | Type |\n|------|:----:|----|------|\n| HOME | 20 | 10.0.20.0/24 | |\n| den | 20 | 10.0.20.15 | workstation |",
            "name,ip,type,vlan\nHOME,10.0.20.0/24,,20\nden,10.0.20.15,workstation,20",
        ];
        for list in tables {
            let (d, told) = entered(list);
            assert_eq!((d.vlans.len(), d.subnets.len(), d.devices.len()), (1, 1, 1), "{list}\n{told:#?}");
            assert_eq!(device(&d, "den").management_ip.as_deref(), Some("10.0.20.15"));
        }
    }

    #[test]
    fn a_word_that_nobody_knows_is_said_beside_its_line() {
        let (d, told) = entered(
            "**Upstairs**\ncore: swich\nbox: server, twelve monkeys and a great many more words\nVPN 10.9.0.0/24: for the road",
        );
        assert!(told[0].what == What::Beside && told[0].name == "Upstairs", "a title is told as well");
        let told = &told[1..];
        assert!(told[0].unclear.as_ref().is_some_and(|u| u.contains("\u{201c}switch\u{201d}")), "{told:#?}");
        assert!(told[1].kept.iter().any(|k| k.contains("twelve monkeys")), "{told:#?}");
        assert!(told[2].kept.iter().any(|k| k.contains("for the road")), "{told:#?}");
        assert!(device(&d, "box").notes.as_deref().is_some_and(|n| n.contains("twelve monkeys")));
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

    /// A list as a company has it, with titles that nothing here has a field for.
    #[test]
    fn the_titles_of_a_table_are_no_device() {
        let list = "Name\tIP\tType\tPassword\tNotes\tSerial no\nnas\t192.0.2.5\tNAS\t\tupstairs\tA4417\ndoor cam\t192.0.2.6\tcamera\t\t\t";
        let (d, told) = entered(list);
        let names: Vec<&str> = d.devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["nas", "door cam"], "{told:?}");
        let nas = d.devices.at(0).unwrap();
        let notes = nas.notes.clone().unwrap_or_default();
        assert!(notes.contains("Serial no A4417"), "{nas:?}");
    }

    /// What stands in quotes is one cell, with its commas, and two quotes are one.
    #[test]
    fn a_list_saved_from_a_spreadsheet_is_read_by_its_cells() {
        let list = "Name,Type,IP,Notes\n\"Printer \"\"Hall, left\"\"\",printer,192.0.2.7,\"By the door, on the left\"\nfw,firewall,192.0.2.1,\n";
        let (d, told) = entered(list);
        let names: Vec<&str> = d.devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["Printer \"Hall, left\"", "fw"], "{told:?}");
        let own = d.devices.at(0).unwrap();
        assert_eq!(own.device_type, DeviceType::Printer);
        assert_eq!(own.management_ip.as_deref(), Some("192.0.2.7"));
        assert!(own.notes.as_deref().unwrap().contains("By the door, on the left"), "{own:?}");
        assert!(d.services.is_empty());
        let (d, _) = entered("\"Hall, left\": printer\nfw: firewall");
        assert_eq!(d.devices.at(0).unwrap().name, "Hall, left");
    }

    /// The rack that something stands in is not what it is.
    #[test]
    fn a_place_in_a_rack_makes_no_rack() {
        let (d, told) = entered("pi: server, rack 2 / U14\ncellar: rack 42U\nnas: NAS, rack 3");
        let kinds: Vec<&DeviceType> = d.devices.iter().map(|d| &d.device_type).collect();
        assert_eq!(kinds, [&DeviceType::Server, &DeviceType::Rack, &DeviceType::Nas], "{told:#?}");
        assert_eq!(device(&d, "pi").role.as_deref(), Some("rack 2 / U14"));
        assert_eq!(device(&d, "nas").role.as_deref(), Some("rack 3"));
    }

    /// Words that people call things, though they could be said of the line above.
    #[test]
    fn ordinary_names_are_things() {
        let (d, told) = entered(
            "box: router, 192.168.1.1\n  wifi: access point\n  gateway: 192.168.1.254\n  storage: NAS, 4x 4 TB\n\
             pi: server\n  dns: Pi-hole\n  pi-hole: DNS\n  storage: 2x 8 TB\n  wifi: Home, Guests\n\
             shed: raspberry pi\n  host: laptop\n  ip: 192.168.1.9\n",
        );
        let kinds: Vec<(&str, &str)> =
            d.devices.iter().map(|d| (d.name.as_str(), d.device_type.as_str())).collect();
        assert_eq!(
            kinds,
            [
                ("box", "router"),
                ("wifi", "access-point"),
                ("storage", "nas"),
                ("pi", "server"),
                ("shed", "server"),
                ("host", "laptop")
            ],
            "{told:#?}"
        );
        let services: Vec<&str> = d.services.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(services, ["dns", "Pi-hole"], "what runs on the server");
        assert!(d.services.iter().all(|s| s.runs_on.first().and_then(Target::device_id).is_some()));
        assert_eq!(device(&d, "pi").hardware.len(), 1, "a size is what it has");
        assert_eq!(device(&d, "host").management_ip.as_deref(), Some("192.168.1.9"));
        assert!(told.iter().any(|t| t.name == "wifi" && t.kept.iter().any(|k| k.contains("of its own"))));
    }

    /// Under what gives them, and under nothing that only uses them.
    #[test]
    fn names_of_networks_in_the_air_are_no_remark() {
        let (d, told) = entered(
            "box: router\n  hall: access point, 192.168.1.2\n    wifi: Hoppel, Hoppel-Guests\n    ssid: Shed\n\
             ap2: access point\n  wifi: 5 GHz\npad: laptop\n  wifi: Hoppel\n",
        );
        let names: Vec<&str> = device(&d, "hall").wifi.iter().map(|w| w.name.as_str()).collect();
        assert_eq!(names, ["Hoppel", "Hoppel-Guests", "Shed"], "{told:#?}");
        assert_eq!(device(&d, "hall").notes, None);
        assert!(device(&d, "ap2").wifi.is_empty() && device(&d, "pad").wifi.is_empty());
    }

    /// Every line that was typed is a thing, is said of a named one, or is told not to be either.
    #[test]
    fn no_line_goes_without_a_trace() {
        let mut dice = 88_172_645_463_325_252_u64;
        let mut roll = |n: usize| {
            dice ^= dice << 13;
            dice ^= dice >> 7;
            dice ^= dice << 17;
            (dice % n as u64) as usize
        };
        let names = [
            "wifi",
            "dns",
            "gateway",
            "storage",
            "ip",
            "memory",
            "ports",
            "port",
            "host",
            "vm",
            "network",
            "speed",
            "disk",
            "domain",
            "range",
            "den",
            "Hall printer",
            "core",
            "nas",
            "pi-hole",
            "cloud",
            "servers",
            "devices",
            "note",
            "os",
            "role",
            "needs",
            "p3",
            "todo",
            "Internet > gate",
            "switch 2",
            "-",
            "# spare",
            "**Attic**",
        ];
        let values = [
            "access point",
            "Pi-hole",
            "router",
            "NAS",
            "192.168.7.21",
            "4x 4 TB",
            "32 GB",
            "Zebrafinch",
            "10G",
            "Proxmox",
            "switch, 24 ports",
            "Home, Guests",
            "example.net",
            "laptop, 192.168.7.44",
            "UPS",
            "",
            "DNS",
            "Debian 13",
            "camera",
            "nothing much",
            "vlan 20",
        ];
        let small = |t: &str| -> String {
            t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
        };
        for round in 0..4000 {
            let mut list: Vec<String> = Vec::new();
            for _ in 0..2 + roll(7) {
                let inset = "  ".repeat(roll(3));
                let (name, value) = (names[roll(names.len())], values[roll(values.len())]);
                list.push(match roll(5) {
                    0 => format!("{inset}{name}"),
                    1 => format!("{inset}- {name}: {value}"),
                    _ => format!("{inset}{name}: {value}"),
                });
            }
            let text = list.join("\n");
            let (d, told) = entered(&text);
            let design = small(&json(&d));
            for (n, line) in list.iter().enumerate() {
                if small(line).is_empty() || told.iter().any(|t| t.line == n) {
                    continue;
                }
                // Said of something above it: that one says it back.
                let value = line.split_once(": ").map_or("", |(_, v)| v);
                let told: String = told
                    .iter()
                    .filter(|t| t.line < n)
                    .flat_map(|t| t.said.iter().chain(&t.kept).chain(&t.unclear))
                    .map(|t| small(t))
                    .collect();
                // "4x 4 TB" comes back as "4 × 4 TB".
                let mut words: Vec<String> = vec![String::new()];
                for c in value.chars() {
                    let last = words.last().and_then(|w| w.chars().last());
                    if last.is_some_and(|l| l.is_ascii_digit() != c.is_ascii_digit()) || !c.is_alphanumeric()
                    {
                        words.push(String::new());
                    }
                    if c.is_alphanumeric() {
                        words.last_mut().unwrap().extend(c.to_lowercase());
                    }
                }
                words.retain(|w| w.len() > 1 || w.chars().any(|c| c.is_ascii_digit()));
                let there = words.iter().filter(|w| told.contains(*w) || design.contains(*w)).count();
                assert!(
                    !words.is_empty() && there == words.len(),
                    "round {round}, line {}: {line:?} is nowhere in\n{text}",
                    n + 1
                );
            }
        }
    }

    fn json(d: &Document) -> String {
        nexmap_model::to_json(d).unwrap()
    }

    /// What somebody writes is kept to its end, or it is said where the reading stops.
    #[test]
    fn nothing_is_cut_without_a_word() {
        let many = |word: &str| (0..150).map(|n| format!("{word} {n}")).collect::<Vec<_>>().join("\n");
        let mut d = Document::new("Test");
        let long = "a very long name ".repeat(12).trim().to_owned();
        enter(&mut d, &format!("nas: NAS\n\"{long}\": server"));
        assert!(d.devices.iter().any(|d| d.name == long));
        let id = d.devices.iter().find(|d| d.name == "nas").unwrap().id.clone();
        d.devices.update(id.as_str(), |d| {
            set_hardware(d, &many("Card"));
            set_pools(d, &many("Pool"));
        });
        set_wifi(&mut d, id.as_str(), &many("Net"));
        let own = d.devices.get(id.as_str()).unwrap();
        assert_eq!((own.hardware.len(), own.pools.len(), own.wifi.len()), (150, 150, 150));
        let told = enter(&mut Document::new("Test"), &"\n".repeat(5000));
        assert!(told.last().unwrap().unclear.as_ref().unwrap().contains("first 4000 lines"));
        assert!(enter(&mut Document::new("Test"), "nas: NAS").iter().all(|t| t.unclear.is_none()));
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
