//! What a device says about others: CDP and LLDP neighbours, and ARP tables.
//!
//! Hosts known only from ARP become generic devices, because an ARP table cannot
//! tell a printer from a server. Their links are marked inferred: they show who
//! can be reached, not how anything is cabled.

use std::collections::{BTreeSet, HashMap, HashSet};

use nexmap_engine::iface;
use nexmap_model::{Device, DeviceType, Id, Interface, Link};

use super::{Command, NAMELESS, address, clean, is_host_mac, lines, mac, prompt, short_name, unquote};
use crate::{
    kinds::{Capabilities, decide_type, vendor},
    limits,
    preview::{grid_in_row, grid_rows, new_device},
    text::{Notes, clip, count, long, pattern, short, thousands, tidy},
};

/// The devices and links a paste describes, laid out in rows: devices that ran a
/// command, their neighbours, then hosts known only from ARP.
#[derive(Clone, Debug, Default)]
pub(crate) struct Neighbours {
    pub devices: Vec<Device>,
    pub links: Vec<Link>,
    pub notes: Notes,
    pub left_out: Notes,
    pub skipped: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Protocol {
    Cdp,
    Lldp,
}

pattern! {
    CDP_HEADER = r"(?i)^\s*device[ -]?id\s+local\s+intrfce\b";
    LLDP_HEADER = r"(?i)^\s*device[ -]?id\s+local\s+intf\b.*hold-?time";
    ARISTA_INTERFACE = r"(?i)^interface\s+(\S+)\s+detected\s+[0-9]+\s+lldp\s+neighbo";
    ARISTA_NEIGHBOUR = r"(?i)^neighbor\s+[^\s/]+/([^\s,]+),\s*age\b";
    LLDPCTL_INTERFACE = r"(?i)^interface:\s*\S+,\s*via:";
    WINDOWS_INTERFACE = r"(?i)^interface:\s*([0-9]{1,3}(?:\.[0-9]{1,3}){3})\s+---";
    TOTAL = r"(?i)^total\s+(?:cdp\s+)?entries\b";
    DIVIDER = r"^-{5,}$";
    ARP_HOST = r"^(\S+)\s+\(([0-9]{1,3}(?:\.[0-9]{1,3}){3})\)\s+at\s+(.+)$";
    LABEL = r"^[a-z][a-z0-9 ()_/-]*$";
    CAPABILITY_WORD = r"^[A-Za-z](?:,[A-Za-z])*,?$";
    PORT_NUMBER = r"^[0-9]+(?:[/.:][0-9]+)+$";
    PORT_KIND = r"(?i)^(?:ifname|local|mac|ifalias|ip)\s+";
    SERIAL_SUFFIX = r"^(.+)\(([A-Za-z0-9]{6,32})\)$";
}

const OUTGOING: &str = "port id (outgoing port)";

/// `key: value` with a short key that reads like a label.
fn key_value(line: &str) -> Option<(String, &str)> {
    let (key, value) = line.split_once(':')?;
    if key.len() > 40 {
        return None;
    }
    let key = key.split_whitespace().collect::<Vec<_>>().join(" ").to_ascii_lowercase();
    LABEL.is_match(&key).then(|| (key, clip(value.trim(), 400)))
}

/// Arista puts "- " in front of each field.
fn without_bullet(line: &str) -> &str {
    line.strip_prefix("- ").map_or(line, str::trim)
}

/// The two protocols use the same letters for different things: S is a switch in
/// CDP and a station in LLDP, T a bridge in one and a telephone in the other.
fn capabilities(text: &str, protocol: Protocol) -> Capabilities {
    let mut can = Capabilities::default();
    let words: Vec<&str> = text.split([' ', '\t', ',']).filter(|w| !w.is_empty()).collect();
    if words.iter().all(|w| w.len() == 1) {
        for word in words {
            match (protocol, word) {
                (_, "R") => can.router = true,
                (_, "B") | (Protocol::Cdp, "S" | "T") => can.switch = true,
                (Protocol::Cdp, "P" | "V") | (Protocol::Lldp, "T") => can.phone = true,
                (Protocol::Lldp, "W") => can.access_point = true,
                (Protocol::Cdp, "H") | (Protocol::Lldp, "S") => can.host = true,
                _ => {}
            }
        }
        return can;
    }
    let text = text.to_ascii_lowercase();
    let has = |word: &str| text.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == word);
    Capabilities {
        router: has("router"),
        switch: has("switch") || text.contains("bridge"),
        phone: has("phone") || text.contains("telephone"),
        access_point: has("wlan") || text.contains("access point"),
        host: has("host") || has("station"),
    }
}

// ARP.

struct ArpEntry {
    ip: String,
    mac: String,
    interface: Option<String>,
    name: Option<String>,
    /// Cisco lists the device's own addresses with an age of "-".
    own: bool,
}

enum ArpLine {
    Host(ArpEntry),
    /// Incomplete, broadcast or multicast.
    Useless,
}

/// Addresses that are drawn: not loopback, multicast or reserved.
fn is_host_ip(ip: &str) -> bool {
    let first = ip.split('.').next().and_then(|octet| octet.parse::<u8>().ok());
    first.is_some_and(|octet| (1..224).contains(&octet) && octet != 127)
}

fn after<'a>(words: &[&'a str], marker: &str) -> Option<&'a str> {
    let at = words.iter().position(|w| w.eq_ignore_ascii_case(marker))?;
    words.get(at + 1).copied()
}

/// One line of an ARP table from Cisco, Linux, macOS or Windows; `None` for any
/// other line.
fn arp_line(line: &str) -> Option<ArpLine> {
    let line = line.trim();
    if !(8..=300).contains(&line.len()) {
        return None;
    }
    let useful = |ip: &str, mac: &str| is_host_mac(mac) && is_host_ip(ip);

    if let Some(found) = ARP_HOST.captures(line) {
        let (_, [host, ip, rest]) = found.extract();
        let ip = address(ip)?;
        let rest: Vec<&str> = rest.split_whitespace().collect();
        let first = rest.first()?;
        let Some(mac) = mac(first) else {
            return first.to_ascii_lowercase().contains("incomplete").then_some(ArpLine::Useless);
        };
        if !useful(&ip, &mac) {
            return Some(ArpLine::Useless);
        }
        let name = (host != "?" && address(host).is_none()).then(|| host.to_owned());
        let interface = after(&rest, "on").map(ToOwned::to_owned);
        return Some(ArpLine::Host(ArpEntry { ip, mac, interface, name, own: false }));
    }

    let words: Vec<&str> = line.split_whitespace().take(21).collect();
    if !(2..=20).contains(&words.len()) {
        return None;
    }
    let rest = if words[0].eq_ignore_ascii_case("internet") { &words[1..] } else { &words[..] };
    let (ip, rest) = rest.split_first()?;
    let ip = address(ip)?;
    let Some((at, mac)) = rest.iter().enumerate().find_map(|(i, w)| Some((i, mac(w)?))) else {
        let failed = rest.iter().any(|w| super::facts::one_of(&["incomplete", "failed"], w));
        return failed.then_some(ArpLine::Useless);
    };
    if !useful(&ip, &mac) {
        return Some(ArpLine::Useless);
    }
    let before = at.checked_sub(1).and_then(|i| rest.get(i));
    let next = rest.get(at + 1).copied();
    let kind = |w: &&str| super::facts::one_of(&["dynamic", "static", "invalid", "other"], w);
    let interface = after(rest, "dev").or(after(rest, "arpa")).or(match before {
        // `arp -n`: "10.0.0.1  ether  aa:bb:..  C  eth0".
        Some(word) if word.eq_ignore_ascii_case("ether") => {
            rest.last().copied().filter(|_| at + 1 < rest.len())
        }
        // NX-OS: "10.0.0.5  00:00:12  aabb.ccdd.eeff  Vlan10".
        Some(_) => next.filter(|w| !kind(w)),
        None => None,
    });
    let interface = interface.map(ToOwned::to_owned);
    Some(ArpLine::Host(ArpEntry { ip, mac, interface, name: None, own: rest[0] == "-" }))
}

// Recognising.

/// How much of a text is looked at to recognise it.
const DETECT_LINES: usize = 20_000;

/// The neighbour and ARP commands whose output is in `text`.
pub(crate) fn detect(text: &str) -> Vec<Command> {
    let mut found = BTreeSet::new();
    let (mut device, mut outgoing, mut local, mut chassis) = (false, false, false, false);
    for raw in lines(text).take(DETECT_LINES) {
        let line = clean(raw);
        let trimmed = without_bullet(line.trim());
        if trimmed.is_empty() {
            continue;
        }
        if CDP_HEADER.is_match(&line) {
            found.insert(Command::CdpBrief);
            continue;
        }
        if LLDP_HEADER.is_match(&line) {
            found.insert(Command::LldpBrief);
            continue;
        }
        if ARISTA_INTERFACE.is_match(trimmed) || LLDPCTL_INTERFACE.is_match(trimmed) {
            found.insert(Command::LldpDetail);
        }
        if !found.contains(&Command::Arp) && arp_line(trimmed).is_some() {
            found.insert(Command::Arp);
        }
        match key_value(trimmed).as_ref().map(|(key, _)| key.as_str()) {
            Some("device id") => device = true,
            Some("local intf" | "local port id") => local = true,
            Some("chassis id") => chassis = true,
            _ => {}
        }
        outgoing |= line.to_ascii_lowercase().contains(OUTGOING);
    }
    if device && outgoing {
        found.insert(Command::CdpDetail);
    }
    if local && chassis {
        found.insert(Command::LldpDetail);
    }
    found.into_iter().collect()
}

// Building.

struct Entry {
    device: Device,
    is_local: bool,
    arp_only: bool,
    /// Every spelling so far carried a domain: `sw1.corp.example`, never `sw1`.
    qualified: bool,
    model: String,
    about: String,
    chassis: Option<String>,
    can: Capabilities,
    protocols: BTreeSet<&'static str>,
    /// Port keys to places in the device's list of ports.
    ports: HashMap<String, usize>,
    remarks: Vec<String>,
}

/// Collects devices under one name each, and links once however often they are
/// reported.
#[derive(Default)]
struct Builder {
    entries: Vec<Entry>,
    links: Vec<Link>,
    too_many_devices: bool,
    too_many_links: bool,
    by_name: HashMap<String, usize>,
    by_short_name: HashMap<String, usize>,
    by_ip: HashMap<String, usize>,
    link_keys: HashSet<[(usize, String); 2]>,
    pairs: HashSet<(usize, usize)>,
}

/// Drops the serial number some devices add, as in `sw1(FOC1234ABCD)`.
fn clean_name(raw: &str) -> String {
    let name = unquote(raw);
    let bare = SERIAL_SUFFIX.captures(name).and_then(|found| {
        let (_, [bare, serial]) = found.extract();
        let mixed = serial.contains(|c: char| c.is_ascii_digit())
            && serial.contains(|c: char| c.is_ascii_alphabetic());
        mixed.then(|| bare.trim())
    });
    tidy(bare.unwrap_or(name), limits::MAX_NAME)
}

fn ordered(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

impl Builder {
    fn find(&self, name: &str) -> Option<usize> {
        let key = clean_name(name).to_lowercase();
        if key.is_empty() {
            return None;
        }
        self.by_name.get(&key).copied().or_else(|| self.by_short(&key))
    }

    /// `sw1` and `sw1.corp.example` are one device, but `sw1.site-a.example` and
    /// `sw1.site-b.example` are two: a short name only stands in for a full one
    /// when one of the spellings has no domain.
    fn by_short(&self, key: &str) -> Option<usize> {
        let short = short_name(key);
        let place = *self.by_short_name.get(short)?;
        let fits = short.len() == key.len() || !self.entries.get(place)?.qualified;
        fits.then_some(place)
    }

    fn device(&mut self, name: &str, arp_only: bool) -> Option<usize> {
        let name = clean_name(name);
        if name.is_empty() {
            return None;
        }
        let key = name.to_lowercase();
        let short = short_name(&key).to_owned();
        let place = match self.find(&name) {
            Some(place) => place,
            None => {
                if self.entries.len() >= limits::MAX_NEIGHBOURS {
                    self.too_many_devices = true;
                    return None;
                }
                self.entries.push(Entry {
                    device: new_device(DeviceType::Generic, name.clone()),
                    is_local: false,
                    arp_only,
                    qualified: short != key,
                    model: String::new(),
                    about: String::new(),
                    chassis: None,
                    can: Capabilities::default(),
                    protocols: BTreeSet::new(),
                    ports: HashMap::new(),
                    remarks: Vec::new(),
                });
                self.entries.len() - 1
            }
        };
        let entry = self.entries.get_mut(place)?;
        entry.qualified &= short != key;
        // The shorter spelling is the one people type at a prompt.
        if name.len() < entry.device.name.len() {
            entry.device.name = name;
        }
        self.by_name.insert(key, place);
        self.by_short_name.entry(short).or_insert(place);
        Some(place)
    }

    fn local(&mut self, name: &str) -> Option<usize> {
        let place = self.device(name, false)?;
        let entry = self.entries.get_mut(place)?;
        entry.is_local = true;
        entry.arp_only = false;
        Some(place)
    }

    fn set_ip(&mut self, place: usize, ip: &str) {
        let owner = *self.by_ip.entry(ip.to_owned()).or_insert(place);
        if let Some(entry) = self.entries.get_mut(place).filter(|_| owner == place) {
            entry.device.management_ip.get_or_insert_with(|| ip.to_owned());
        }
    }

    fn port(&mut self, place: usize, name: Option<&str>) -> Option<Interface> {
        let name = iface::normalize_name(name?)?;
        let entry = self.entries.get_mut(place)?;
        let key = iface::key(&name);
        let at = match entry.ports.get(&key) {
            Some(&at) => at,
            None => {
                let at = entry.device.interfaces.len();
                if at >= limits::MAX_NEIGHBOUR_PORTS {
                    return None;
                }
                entry.device.interfaces.push(Interface::new(name));
                entry.ports.insert(key, at);
                at
            }
        };
        entry.device.interfaces.get(at).cloned()
    }

    fn link(&mut self, a: usize, b: usize, ports: [Option<Interface>; 2], inferred: bool) -> bool {
        if a == b {
            return false;
        }
        let key = |p: &Option<Interface>| p.as_ref().map(|p| iface::key(&p.name)).unwrap_or_default();
        let mut ends = [(a, key(&ports[0])), (b, key(&ports[1]))];
        ends.sort_unstable();
        if self.link_keys.contains(&ends) {
            return false;
        }
        if self.links.len() >= limits::MAX_NEIGHBOUR_LINKS {
            self.too_many_links = true;
            return false;
        }
        let id = |place: usize| self.entries.get(place).map(|e| e.device.id.clone());
        let (Some(source), Some(target)) = (id(a), id(b)) else { return false };
        self.link_keys.insert(ends);
        self.pairs.insert(ordered(a, b));
        let [source_port, target_port] = ports;
        let mut link = Link::new(source, target, Id::from(""));
        if let Some(port) = source_port {
            link.source_iface_id = Some(port.id);
            link.source_interface = Some(port.name);
        }
        if let Some(port) = target_port {
            link.target_iface_id = Some(port.id);
            link.target_interface = Some(port.name);
        }
        link.inferred = inferred.then_some(true);
        self.links.push(link);
        true
    }
}

// Reading.

/// A neighbour being read, one field at a time.
struct Draft {
    protocol: Protocol,
    device_id: Option<String>,
    system_name: Option<String>,
    chassis: Option<String>,
    local_port: Option<String>,
    remote_port: Option<String>,
    ip: Option<String>,
    ip_is_management: bool,
    /// The next address line gives the management address.
    in_management: bool,
    platform: Option<String>,
    system_can: Option<String>,
    enabled_can: Option<String>,
    about: Option<String>,
    /// The description is on the next line.
    wants_about: bool,
}

impl Draft {
    fn new(protocol: Protocol) -> Self {
        Self {
            protocol,
            device_id: None,
            system_name: None,
            chassis: None,
            local_port: None,
            remote_port: None,
            ip: None,
            ip_is_management: false,
            in_management: false,
            platform: None,
            system_can: None,
            enabled_can: None,
            about: None,
            wants_about: false,
        }
    }
}

/// One neighbour, whichever format it came from.
#[derive(Default)]
struct Sighting<'a> {
    name: &'a str,
    local_port: Option<&'a str>,
    remote_port: Option<&'a str>,
    ip: Option<&'a str>,
    model: &'a str,
    about: &'a str,
    chassis: Option<&'a str>,
    can: Capabilities,
}

struct PendingArp {
    local: usize,
    entry: ArpEntry,
    /// The address of the interface a Windows table belongs to.
    via: Option<String>,
}

struct Reader {
    builder: Builder,
    local_name: String,
    saw_prompt: bool,
    used_nameless: bool,
    draft: Option<Draft>,
    /// Set inside a table of neighbours.
    table: Option<Protocol>,
    /// A long device id on a line of its own; its columns are on the next one.
    wrapped_id: Option<String>,
    windows_interface: Option<String>,
    arista_interface: Option<String>,
    arp: Vec<PendingArp>,
    unread_rows: usize,
    useless_arp: usize,
    dropped_arp: usize,
}

/// Reads neighbour tables and ARP output. `local_name` names the device that ran
/// commands without a prompt.
pub(crate) fn read(text: &str, local_name: &str) -> Neighbours {
    let mut reader = Reader {
        builder: Builder::default(),
        local_name: local_name.to_owned(),
        saw_prompt: false,
        used_nameless: false,
        draft: None,
        table: None,
        wrapped_id: None,
        windows_interface: None,
        arista_interface: None,
        arp: Vec::new(),
        unread_rows: 0,
        useless_arp: 0,
        dropped_arp: 0,
    };
    for raw in lines(text) {
        reader.line(raw);
    }
    reader.finish_draft();
    reader.finish(local_name)
}

impl Reader {
    fn local(&mut self) -> Option<usize> {
        self.used_nameless |= !self.saw_prompt;
        let name = self.local_name.clone();
        self.builder.local(&name)
    }

    fn start(&mut self, protocol: Protocol) -> &mut Draft {
        self.finish_draft();
        self.draft.insert(Draft::new(protocol))
    }

    /// The current draft if `fits`, otherwise a fresh one.
    fn draft_for(&mut self, fits: impl Fn(&Draft) -> bool) -> &mut Draft {
        if !self.draft.as_ref().is_some_and(|d| d.protocol == Protocol::Lldp && fits(d)) {
            self.start(Protocol::Lldp);
        }
        self.draft.get_or_insert_with(|| Draft::new(Protocol::Lldp))
    }

    fn finish_draft(&mut self) {
        let Some(draft) = self.draft.take() else { return };
        let names = match draft.protocol {
            Protocol::Cdp => [&draft.device_id, &draft.system_name, &draft.chassis],
            Protocol::Lldp => [&draft.system_name, &draft.device_id, &draft.chassis],
        };
        let name = names.into_iter().flatten().next().cloned().unwrap_or_default();
        if clean_name(&name).is_empty() {
            let has_more = [&draft.local_port, &draft.remote_port, &draft.chassis, &draft.ip];
            self.unread_rows += usize::from(has_more.iter().any(|field| field.is_some()));
            return;
        }
        let can = draft.enabled_can.or(draft.system_can).unwrap_or_default();
        self.record(
            draft.protocol,
            &Sighting {
                name: &name,
                local_port: draft.local_port.as_deref(),
                remote_port: draft.remote_port.as_deref(),
                ip: draft.ip.as_deref(),
                model: draft.platform.as_deref().unwrap_or_default(),
                about: draft.about.as_deref().unwrap_or_default(),
                chassis: draft.chassis.as_deref(),
                can: capabilities(&can, draft.protocol),
            },
        );
    }

    fn record(&mut self, protocol: Protocol, seen: &Sighting<'_>) {
        let Some(me) = self.local() else { return };
        let Some(them) = self.builder.device(seen.name, false) else { return };
        let name = if protocol == Protocol::Cdp { "CDP" } else { "LLDP" };
        for place in [me, them] {
            if let Some(entry) = self.builder.entries.get_mut(place) {
                entry.protocols.insert(name);
            }
        }
        if let Some(ip) = seen.ip {
            self.builder.set_ip(them, ip);
        }
        if let Some(entry) = self.builder.entries.get_mut(them) {
            if entry.model.is_empty() {
                entry.model = tidy(seen.model, limits::MAX_NAME);
            }
            if entry.about.is_empty() {
                entry.about = tidy(seen.about, 300);
            }
            if entry.chassis.is_none() {
                entry.chassis = seen.chassis.map(|c| tidy(c, 64)).filter(|c| !c.is_empty());
            }
            entry.can.merge(seen.can);
        }
        let ports = [self.builder.port(me, seen.local_port), self.builder.port(them, seen.remote_port)];
        self.builder.link(me, them, ports, false);
    }

    fn line(&mut self, raw: &str) {
        let line = clean(raw);
        let text = without_bullet(line.trim());
        if text.is_empty() {
            self.table = None;
            self.wrapped_id = None;
            return;
        }
        if let Some(prompt) = prompt(text) {
            self.finish_draft();
            self.table = None;
            self.wrapped_id = None;
            self.windows_interface = None;
            self.arista_interface = None;
            self.local_name = prompt.host.to_owned();
            self.saw_prompt = true;
            return;
        }
        if TOTAL.is_match(text) {
            self.finish_draft();
            self.table = None;
            return;
        }
        for (header, protocol) in [(&CDP_HEADER, Protocol::Cdp), (&LLDP_HEADER, Protocol::Lldp)] {
            if header.is_match(&line) {
                self.finish_draft();
                self.table = Some(protocol);
                self.wrapped_id = None;
                return;
            }
        }
        if let Some(protocol) = self.table {
            self.table_row(protocol, text);
            return;
        }
        if DIVIDER.is_match(text) {
            self.finish_draft();
            return;
        }
        if let Some(found) = WINDOWS_INTERFACE.captures(text) {
            self.windows_interface = found.get(1).map(|m| m.as_str().to_owned());
            return;
        }
        match arp_line(text) {
            Some(ArpLine::Useless) => {
                self.useless_arp += 1;
                return;
            }
            Some(ArpLine::Host(entry)) => {
                self.arp_entry(entry);
                return;
            }
            None => {}
        }
        if let Some(found) = ARISTA_INTERFACE.captures(text) {
            self.finish_draft();
            self.arista_interface = found.get(1).map(|m| m.as_str().to_owned());
            return;
        }
        if let Some(found) = ARISTA_NEIGHBOUR.captures(text) {
            let local_port = self.arista_interface.clone();
            let draft = self.start(Protocol::Lldp);
            draft.local_port = local_port;
            draft.remote_port = found.get(1).map(|m| m.as_str().to_owned());
            return;
        }
        if let Some((key, value)) = key_value(text)
            && self.field(&key, value)
        {
            if !is_about(&key)
                && let Some(draft) = &mut self.draft
            {
                draft.wants_about = false;
            }
            return;
        }
        if let Some(draft) = self.draft.as_mut().filter(|d| d.wants_about) {
            draft.about = Some(clip(text, 300).to_owned());
            draft.wants_about = false;
        }
    }

    fn arp_entry(&mut self, entry: ArpEntry) {
        let Some(local) = self.local() else { return };
        if entry.own {
            self.builder.set_ip(local, &entry.ip);
        } else if self.arp.len() >= limits::MAX_ARP_ENTRIES {
            self.dropped_arp += 1;
        } else {
            self.arp.push(PendingArp { local, entry, via: self.windows_interface.clone() });
        }
    }

    /// One row of `show cdp neighbors` or `show lldp neighbors`.
    fn table_row(&mut self, protocol: Protocol, text: &str) {
        let mut words: Vec<&str> = text.split_whitespace().take(64).collect();
        if let [only] = words.as_slice() {
            self.wrapped_id = Some(clip(only, limits::MAX_NAME).to_owned());
            return;
        }
        let wrapped = self.wrapped_id.take();
        if let Some(id) = &wrapped {
            words.insert(0, id);
        }
        let Some(row) = TableRow::read(&words) else {
            self.unread_rows += 1;
            return;
        };
        self.record(
            protocol,
            &Sighting {
                name: row.name,
                local_port: Some(&row.local_port),
                remote_port: Some(&row.remote_port),
                model: &row.platform,
                can: capabilities(&row.capabilities, protocol),
                ..Sighting::default()
            },
        );
    }

    /// Stores one `key: value` line; false when the key is not one we use.
    fn field(&mut self, key: &str, value: &str) -> bool {
        let owned = || value.to_owned();
        let first_word = value.split_whitespace().next().unwrap_or_default();
        match key {
            "device id" => self.start(Protocol::Cdp).device_id = Some(owned()),
            "system name" | "sysname" => {
                let draft = self.draft.get_or_insert_with(|| Draft::new(Protocol::Lldp));
                draft.system_name = Some(unquote(value).to_owned());
            }
            "local intf" | "local interface" | "local port id" | "local port" => {
                self.draft_for(|d| d.local_port.is_none()).local_port = Some(unquote(value).to_owned());
            }
            "chassis id" => {
                self.draft_for(|d| d.chassis.is_none()).chassis = Some(port_value(value));
            }
            "chassisid" => {
                let draft = self.draft.get_or_insert_with(|| Draft::new(Protocol::Lldp));
                draft.chassis = Some(port_value(value));
            }
            "port id" | "portid" => {
                let draft = self.draft.get_or_insert_with(|| Draft::new(Protocol::Lldp));
                if draft.protocol == Protocol::Lldp {
                    draft.remote_port = Some(port_value(value));
                }
            }
            "interface" => {
                let first = value.split(',').next().unwrap_or_default().trim().to_owned();
                if value.to_ascii_lowercase().contains("via:") {
                    self.start(Protocol::Lldp).local_port = Some(first);
                } else if let Some(draft) = self.draft.as_mut().filter(|d| d.protocol == Protocol::Cdp) {
                    draft.local_port = Some(first);
                    // Lower case has the same length here: only ASCII letters change.
                    if let Some(at) = value.to_ascii_lowercase().find(OUTGOING) {
                        let rest = value.get(at + OUTGOING.len()..).unwrap_or_default();
                        draft.remote_port = Some(rest.trim_start_matches([' ', ':']).to_owned());
                    }
                }
            }
            _ => return self.detail(key, value, first_word),
        }
        true
    }

    /// Fields that only add to a neighbour that has already begun.
    fn detail(&mut self, key: &str, value: &str, first_word: &str) -> bool {
        let known = matches!(
            key,
            "platform"
                | "capabilities"
                | "system capabilities"
                | "enabled capabilities"
                | "capability"
                | "ip address"
                | "ipv4 address"
                | "ip"
                | "mgmtip"
        ) || is_about(key);
        let management = key.starts_with("management address") || key.starts_with("mgmt address");
        let entry = key.starts_with("entry address") || key.starts_with("interface address");
        if !known && !management && !entry {
            return false;
        }
        let Some(draft) = &mut self.draft else { return true };
        let ip = address(first_word);
        match key {
            _ if management => {
                if ip.is_some() && !draft.ip_is_management {
                    draft.ip = ip;
                    draft.ip_is_management = true;
                } else if value.is_empty() {
                    draft.in_management = true;
                }
            }
            _ if entry => draft.in_management = false,
            _ if is_about(key) => {
                if value.is_empty() {
                    draft.wants_about = true;
                } else {
                    draft.about = Some(unquote(value).to_owned());
                }
            }
            "platform" => match value.to_ascii_lowercase().find("capabilities:") {
                Some(at) => {
                    let (platform, can) = value.split_at(at);
                    draft.platform = Some(platform.trim_end_matches([' ', ',', ';']).to_owned());
                    draft.system_can = can.split_once(':').map(|(_, can)| can.trim().to_owned());
                }
                None => draft.platform = Some(value.to_owned()),
            },
            "capabilities" | "system capabilities" => draft.system_can = Some(value.to_owned()),
            "enabled capabilities" => draft.enabled_can = Some(value.to_owned()),
            // `lldpctl` gives one line each: "Bridge, on".
            "capability" => {
                if let Some((name, state)) = value.split_once(',')
                    && state.trim().eq_ignore_ascii_case("on")
                {
                    let all = draft.enabled_can.get_or_insert_default();
                    if all.len() < 200 {
                        all.push(' ');
                        all.push_str(name);
                    }
                }
            }
            _ => {
                if ip.is_some() && (draft.ip.is_none() || (draft.in_management && !draft.ip_is_management)) {
                    draft.ip = ip;
                    draft.ip_is_management = draft.in_management;
                }
            }
        }
        true
    }

    fn finish(mut self, nameless: &str) -> Neighbours {
        let (inferred, too_many_hosts) = self.place_arp_hosts();
        let Self { builder, saw_prompt, used_nameless, unread_rows, useless_arp, dropped_arp, .. } = self;
        let (mut notes, mut left_out) = (Notes::default(), Notes::default());
        if unread_rows > 0 {
            let rows = count(unread_rows, "line does", "lines do");
            left_out.add(format!("{rows} not look like a neighbour entry, so left out."));
        }
        if useless_arp > 0 {
            let entries = count(useless_arp, "ARP entry is", "ARP entries are");
            left_out.add(format!("{entries} incomplete, broadcast or multicast, so left out."));
        }
        if inferred {
            notes.add(
                "An ARP table shows which addresses were seen, not how they are cabled. Those links are marked inferred.",
            );
        }
        if too_many_hosts > 0 {
            notes.add(format!(
                "Only the first {} hosts known from ARP alone are brought in. {} left out.",
                thousands(limits::MAX_ARP_HOSTS),
                count(too_many_hosts, "more was", "more were")
            ));
        }
        if dropped_arp > 0 {
            notes
                .add(format!("Only the first {} ARP entries were read.", thousands(limits::MAX_ARP_ENTRIES)));
        }
        if builder.too_many_devices {
            notes.add(format!("Only the first {} devices were read.", thousands(limits::MAX_NEIGHBOURS)));
        }
        if builder.too_many_links {
            notes.add(format!("Only the first {} links were read.", thousands(limits::MAX_NEIGHBOUR_LINKS)));
        }
        if !builder.entries.is_empty() && used_nameless && !saw_prompt && nameless == NAMELESS {
            notes.add(format!(
                "There is no prompt line, so the device that ran the command is called \"{NAMELESS}\". Rename it, or paste with the prompt, such as \"core-sw1#show cdp neighbors\"."
            ));
        }

        let row_of = |e: &Entry| if e.is_local { 0 } else { 1 + usize::from(e.arp_only) };
        let mut rows: [Vec<Device>; 3] = Default::default();
        for entry in builder.entries {
            rows[row_of(&entry)].push(finish_device(entry));
        }
        let mut top = 0;
        for row in &mut rows {
            for (i, device) in row.iter_mut().enumerate() {
                (device.x, device.y) = grid_in_row(top, i);
            }
            top += grid_rows(row.len());
        }
        Neighbours {
            devices: rows.into_iter().flatten().collect(),
            links: builder.links,
            notes,
            left_out,
            skipped: unread_rows + useless_arp,
        }
    }

    /// Adds the ARP hosts last, so that one also seen by CDP or LLDP is joined to
    /// it. Returns whether any link was added and how many hosts were too many.
    fn place_arp_hosts(&mut self) -> (bool, usize) {
        let builder = &mut self.builder;
        let (mut hosts, mut too_many, mut any) = (0, 0, false);
        for PendingArp { local, entry, via } in std::mem::take(&mut self.arp) {
            let known = builder.by_ip.get(&entry.ip).copied();
            let known = known.or_else(|| builder.find(entry.name.as_deref()?));
            let place = match known {
                Some(place) => place,
                None if hosts >= limits::MAX_ARP_HOSTS => {
                    too_many += 1;
                    continue;
                }
                None => {
                    let name = entry.name.as_deref().unwrap_or(&entry.ip);
                    let Some(place) = builder.device(name, true) else { continue };
                    hosts += 1;
                    place
                }
            };
            if place == local {
                continue;
            }
            builder.set_ip(place, &entry.ip);
            let seen_on = entry.interface.clone().or_else(|| via.map(|ip| format!("interface {ip}")));
            if let Some(target) = builder.entries.get_mut(place).filter(|e| e.remarks.len() < 20) {
                let on = seen_on.map(|on| format!(", seen on {}", tidy(&on, 64))).unwrap_or_default();
                let remark = format!("{MAC_REMARK}{}{on}", entry.mac);
                if !target.remarks.contains(&remark) {
                    target.remarks.push(remark);
                }
            }
            if !builder.pairs.contains(&ordered(local, place)) {
                let port = builder.port(local, entry.interface.as_deref());
                any |= builder.link(local, place, [port, None], true);
            }
        }
        (any, too_many)
    }
}

/// How a remark about a hardware address begins, in the notes of a device.
pub(crate) const MAC_REMARK: &str = "MAC ";

fn is_about(key: &str) -> bool {
    matches!(key, "system description" | "sysdescr" | "version")
}

/// The value of an id that may say what kind it is: `ifname Ethernet12`.
fn port_value(value: &str) -> String {
    PORT_KIND.replace(unquote(value), "").into_owned()
}

fn finish_device(entry: Entry) -> Device {
    let mut device = entry.device;
    device.device_type = decide_type(&device.name, &entry.model, &entry.about, entry.can);
    device.vendor = vendor(&format!("{} {}", entry.model, entry.about)).map(ToOwned::to_owned);
    let model = match entry.model.get(..6) {
        Some(maker) if maker.eq_ignore_ascii_case("cisco ") => &entry.model[6..],
        _ => &entry.model,
    };
    device.model = short(model);
    let mut notes = Vec::new();
    if !entry.protocols.is_empty() {
        let protocols: Vec<&str> = entry.protocols.into_iter().collect();
        notes.push(format!("Learned from {} neighbour output.", protocols.join(" and ")));
    }
    if !entry.about.is_empty() {
        notes.push(entry.about);
    }
    if let Some(chassis) = entry.chassis {
        notes.push(format!("Chassis ID {chassis}"));
    }
    notes.extend(entry.remarks);
    device.notes = long(&notes.join("\n"));
    device
}

struct TableRow<'a> {
    name: &'a str,
    local_port: String,
    remote_port: String,
    capabilities: String,
    platform: String,
}

impl<'a> TableRow<'a> {
    fn read(words: &[&'a str]) -> Option<Self> {
        let letters = |w: &str| w.bytes().all(|b| b.is_ascii_alphabetic());
        let (name, rest) = words.split_first()?;
        // IOS prints "Gig 1/0/1" as two columns.
        let (local_port, rest) = match rest {
            [kind, number, rest @ ..] if letters(kind) && PORT_NUMBER.is_match(number) => {
                (format!("{kind}{number}"), rest)
            }
            [port, rest @ ..] => ((*port).to_owned(), rest),
            [] => return None,
        };
        let (hold, rest) = rest.split_first()?;
        if hold.len() > 6 || !hold.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let digits = |w: &str| w.len() <= 4 && w.bytes().all(|b| b.is_ascii_digit());
        let (remote_port, middle) = match rest {
            [middle @ .., kind, number] if letters(kind) && PORT_NUMBER.is_match(number) => {
                (format!("{kind}{number}"), middle)
            }
            // "Port 1" on a phone, or a bare "Gig 0" on an access point.
            [middle @ .., kind, number]
                if digits(number)
                    && (kind.eq_ignore_ascii_case("port") || iface::short_prefix(kind).is_some()) =>
            {
                (format!("{kind} {number}"), middle)
            }
            [middle @ .., port] => ((*port).to_owned(), middle),
            [] => return None,
        };
        let split = middle.iter().take_while(|w| CAPABILITY_WORD.is_match(w)).count();
        let (capabilities, platform) = middle.split_at(split);
        Some(Self {
            name,
            local_port,
            remote_port,
            capabilities: capabilities.join(" "),
            platform: platform.join(" "),
        })
    }
}
