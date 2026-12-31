//! What a device says about itself, from Cisco IOS, IOS-XE and NX-OS and Arista.
//!
//! When two commands disagree, the one closer to the live state wins and the
//! disagreement is reported. Passwords, keys and every setting NexMap has no
//! field for are dropped as they are read. Lines that belong to neighbour or ARP
//! tables are handed on for [`neighbours`](super::neighbours).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use nexmap_engine::{
    fit::{Said, said},
    iface,
    ip::parse_ip_with_prefix,
};

use super::{
    Command, NAMELESS, address, clean, holds_secret, is_host_mac, lines, mac, prompt, same_host, short_name,
};
use crate::{
    kinds::vendor,
    limits,
    text::{Notes, pattern, same_text, short, starts_like, thousands, tidy},
};

/// How far a value can be trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Trust {
    /// Circumstantial. Fills a gap, and never argues.
    Hint,
    Stated,
    /// The best source there is for this field.
    Best,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Fact<T> {
    pub value: T,
    pub source: Command,
    trust: Trust,
}

#[derive(Clone, Debug)]
pub(crate) struct PortFacts {
    pub key: String,
    pub name: String,
    pub vlan: Option<Fact<u16>>,
    pub speed: Option<Fact<String>>,
    pub ip: Option<Fact<String>>,
    pub description: Option<Fact<String>>,
    /// The connector and the module in it.
    pub media: Option<Fact<Said>>,
    /// Carries several VLANs, so it has no access VLAN.
    pub trunk: bool,
    /// The VLANs that go through it with their tags: those a trunk is held to, or that of a phone.
    pub tagged: Option<Fact<Vec<u16>>>,
    /// What the configuration says of a trunk and of a phone, until all of it is read.
    native: Option<u16>,
    allowed: Option<BTreeSet<u16>>,
    voice: Option<u16>,
    /// Belongs to a port-channel.
    pub member: bool,
    /// The first address learned here, and how many there were.
    pub mac: Option<String>,
    pub mac_count: usize,
    /// VLANs whose `show vlan` row lists the port.
    listed_in: BTreeSet<u16>,
    /// VLANs its MAC addresses were learned in.
    learned_in: BTreeSet<u16>,
}

/// Everything one device said about itself.
#[derive(Clone, Debug, Default)]
pub(crate) struct DeviceFacts {
    /// Blank when nothing in the paste says which device this is.
    pub name: String,
    pub vendor: Option<String>,
    pub model: Option<Fact<String>>,
    pub serial: Option<Fact<String>>,
    pub ports: Vec<PortFacts>,
    places: HashMap<String, usize>,
    /// VLAN numbers and names; the name is blank when only the number is known.
    pub vlans: BTreeMap<u16, String>,
    /// The commands read, in the order they appeared.
    pub commands: Vec<Command>,
    units: Vec<Unit>,
}

/// One entry of `show inventory`.
#[derive(Clone, Debug, Default)]
struct Unit {
    name: String,
    product: String,
    serial: String,
}

impl DeviceFacts {
    fn new(name: &str) -> Self {
        Self { name: tidy(name, limits::MAX_NAME), ..Self::default() }
    }

    fn mark(&mut self, command: Command) {
        if !self.commands.contains(&command) {
            self.commands.push(command);
        }
    }

    pub fn display_name(&self) -> &str {
        if self.name.is_empty() { NAMELESS } else { &self.name }
    }
}

pub(crate) struct Facts {
    pub devices: Vec<DeviceFacts>,
    pub notes: Notes,
    /// The lines that were not used, prompts included.
    pub rest: String,
}

impl Facts {
    /// The commands that were recognised.
    pub fn commands(&self) -> Vec<Command> {
        let mut all: Vec<Command> = self.devices.iter().flat_map(|d| d.commands.iter().copied()).collect();
        all.sort_unstable();
        all.dedup();
        all
    }
}

/// Reserved by Cisco for token ring and FDDI. Every switch lists them and nobody
/// uses them.
const LEGACY_VLANS: std::ops::RangeInclusive<u16> = 1002..=1005;
/// Longer than any line these commands print.
const MAX_LINE: usize = 600;

/// What each port or VLAN list may expand to.
const MAX_RANGE: usize = 128;
/// Ports and VLANs that ranges may stand for in one paste, counted each time a line
/// names or changes them. A line of ten letters can stand for four thousand VLANs, so
/// the length of the text alone does not bound the work. Five hundred switches that
/// each list every VLAN stay well within this.
const MAX_EXPANDED: usize = 8_000_000;
/// What a port takes from that. Reading its name is slower than counting a VLAN.
const PORT_WORK: usize = 8;

pattern! {
    STATUS_HEADER = r"(?i)^ *port +name +status +vlan\b";
    VLAN_HEADER = r"(?i)^ *vlan +name +status\b";
    IP_BRIEF_HEADER = r"(?i)^ *interface +ip[- ]address\b";
    MAC_HEADER = r"(?i)^ *vlan +mac address +type\b";
    INVENTORY_LINE = r#"(?i)^ *name: *"([^"]*)", *descr:"#;
    PRODUCT_LINE = r"(?i)^pid: *([^\s,]*) *,.*?\bsn: *(\S*)";
    VERSION_LINE = r"(?i)^ *(?:cisco (?:ios|nexus)|arista \S*[0-9]|model number *:|system serial number *:|processor board id |hardware version: )";
    CONFIG_INTERFACE = r"(?i)^ *int(?:erface)? +(range +)?([a-z-]+ ?[0-9][^:]*)$";
    CONFIG_START = r"(?i)^(?:hostname +\S+|vlan +[0-9][0-9, -]*|building configuration\.\.\.|current configuration *:.*|!running configuration.*)$";
    NEIGHBOUR_START = r"(?i)^(?:- +)?(?:device[ -]?id\b|local intf:|local port id:|chassis ?id:)|^interface:? +\S+(?: detected |, *via:)";
    RULE = r"^[-\s]+$";

    UPTIME = r"^([A-Za-z0-9][A-Za-z0-9_.-]*) uptime is ";
    DEVICE_NAME = r"(?i)^device name: *(\S+)$";
    CISCO_SOFTWARE = r"(?i)^cisco (?:ios|nexus operating|adaptive)";
    ARISTA_MODEL = r"(?i)^arista (\S*[0-9]\S*)";
    MODEL_NUMBER = r"(?i)^model number *: *(\S+)";
    SERIAL_NUMBER = r"(?i)^(?:system )?serial number *: *(\S+)$";
    BOARD_ID = r"(?i)^processor board id (\S+)$";
    CISCO_MODEL = r"(?i)^cisco (\S+) \([^)]+\) processor";
    NEXUS_MODEL = r"(?i)^cisco nexus\S* (?:\S+ )?(\S*[0-9]\S*) chassis";
    SERIAL = r"^[A-Za-z0-9-]{4,40}$";

    HOSTNAME = r#"(?i)^hostname +"?([A-Za-z0-9_.-]{1,64})"?$"#;
    VLAN_BLOCK = r"(?i)^vlan +([0-9][0-9, -]*)$";
    VLAN_NAME = r"(?i)^name +(.+)$";
    DESCRIPTION = r"(?i)^desc(?:ription)? +(.+)$";
    ACCESS_VLAN = r"(?i)^switchport access vlan +([0-9]+)$";
    VOICE_VLAN = r"(?i)^switchport (?:voice|phone) vlan +([0-9]+)$";
    NATIVE_VLAN = r"(?i)^switchport trunk native vlan +([0-9]+)$";
    ALLOWED_VLANS = r"(?i)^switchport trunk allowed vlan +(.+)$";
    PORT_MODE = r"(?i)^switchport mode +(\S+)";
    CHANNEL = r"(?i)^(?:channel-group|channel-protocol) ";
    SPEED = r"(?i)^speed +(?:forced +)?(\S+)";
    IP_ADDRESS = r"(?i)^ip address +(\S+)(?: +(\S+))?(.*)$";
    NEW_BLOCK = r"(?i)^(?:router|line|ip route|ip access-list|class-map|policy-map|aaa|username)\b";
    BANNER = r"(?i)^banner +\S+ +(\^C|\S)(.*)$";
    RUN_COMMAND = r"(?i)^(?:do +)?sh\w* +run";
    STACK_UNIT = r"(?i)^(?:switch *)?[0-9]$";
    MAIN_UNIT = r"(?i)chassis|^switch *1$|^1$";
    PORT_RANGE = r"^(.*?)([0-9]+) *- *([0-9]+)$";
}

const STATUS_WORDS: &[&str] = &[
    "connected",
    "notconnect",
    "notconnec",
    "disabled",
    "err-disabled",
    "errdisabled",
    "inactive",
    "monitoring",
    "suspended",
    "suspnd",
    "up",
    "down",
    "xcvrabsen",
    "xcvrabsent",
    "sfpabsent",
    "noopermem",
    "channeldo",
    "linkflape",
    "faulty",
    "sfpinval",
    "sfpinvali",
    "nxosbpdu",
];
const VLAN_STATES: &[&str] = &["active", "suspended", "sus/lshut", "act/lshut", "act/unsup", "act/ishut"];

pub(super) fn one_of(words: &[&str], text: &str) -> bool {
    words.iter().any(|w| w.eq_ignore_ascii_case(text))
}

fn is_duplex(text: &str) -> bool {
    one_of(&["full", "half", "auto", "unconf"], text.strip_prefix("a-").unwrap_or(text))
}

fn stated<T>(value: T) -> Fact<T> {
    Fact { value, source: Command::Config, trust: Trust::Stated }
}

fn vlan_number(text: &str) -> Option<u16> {
    let digits = !text.is_empty() && text.len() <= 4 && text.bytes().all(|b| b.is_ascii_digit());
    digits.then(|| text.parse().ok()).flatten().filter(|n| (1..=4094).contains(n))
}

/// `10,20-22` as numbers. Parts that make no sense are ignored. Takes what it reads
/// from `room`, and reads no more once that is gone.
fn vlan_list(text: &str, room: &mut usize) -> BTreeSet<u16> {
    let mut out = BTreeSet::new();
    for part in text.split(',') {
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        if let (Some(first), Some(last)) = (vlan_number(first.trim()), vlan_number(last.trim()))
            && out.len() < 4094
        {
            let size = usize::from((last + 1).saturating_sub(first));
            let Some(left) = room.checked_sub(size) else {
                *room = 0;
                break;
            };
            *room = left;
            out.extend(first..=last);
        }
    }
    out
}

/// `Gi1/0/1 - 24, Gi1/0/30` as every port it names.
fn port_range(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in text.split(',').take(32).map(str::trim).filter(|p| !p.is_empty() && p.len() <= 64) {
        let range = PORT_RANGE.captures(part).and_then(|m| {
            let (_, [stem, first, last]) = m.extract();
            Some((stem.to_owned(), first.parse::<u32>().ok()?, last.parse::<u32>().ok()?))
        });
        match range {
            Some((stem, first, last)) => {
                let room = MAX_RANGE.saturating_sub(out.len());
                out.extend((first..=last).take(room).map(|n| format!("{stem}{n}")));
            }
            None => out.push(part.to_owned()),
        }
    }
    out
}

/// The prefix length of `255.255.255.0`, unless the mask has holes.
fn mask_length(mask: &str) -> Option<u32> {
    let bits = u32::from(mask.parse::<std::net::Ipv4Addr>().ok()?);
    (bits.leading_ones() == bits.count_ones()).then_some(bits.count_ones())
}

/// An address with its prefix when that makes sense, otherwise the address alone.
fn with_prefix(ip: String, prefix: Option<&str>) -> String {
    let full = prefix.map(|p| format!("{ip}/{p}"));
    full.filter(|f| parse_ip_with_prefix(f).is_some()).unwrap_or(ip)
}

/// What the lines being read belong to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    None,
    Neighbours,
    Status,
    Vlans,
    IpBrief,
    Macs,
    Config,
    AristaInventory,
}

/// The heading last seen in Arista's inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AristaHeading {
    None,
    Model,
    Hardware,
}

struct Reader {
    sessions: Vec<DeviceFacts>,
    /// Sessions by short name, so that thousands of prompts stay quick.
    by_name: HashMap<String, Vec<usize>>,
    current: Option<usize>,
    saw_prompt: bool,
    disagreements: Vec<String>,
    rest: String,
    mode: Mode,
    /// The ports or VLANs that indented configuration lines apply to.
    config_ports: Vec<usize>,
    config_vlans: BTreeSet<u16>,
    /// The VLAN whose list of ports carries on over the next line.
    vlan_row: Option<u16>,
    arista: AristaHeading,
    dropped_devices: usize,
    macs: usize,
    /// What is left of [`MAX_EXPANDED`].
    room: usize,
}

/// Reads a paste of any size.
pub(crate) fn read(text: &str) -> Facts {
    read_lines(text).finish()
}

fn read_lines(text: &str) -> Reader {
    let mut reader = Reader {
        sessions: Vec::new(),
        by_name: HashMap::new(),
        current: None,
        saw_prompt: false,
        disagreements: Vec::new(),
        rest: String::new(),
        mode: Mode::None,
        config_ports: Vec::new(),
        config_vlans: BTreeSet::new(),
        vlan_row: None,
        arista: AristaHeading::None,
        dropped_devices: 0,
        macs: 0,
        room: MAX_EXPANDED,
    };
    let mut banner: Option<(String, usize)> = None;
    for raw in lines(text) {
        // Banner text is prose that can look like anything. Skip it, but not forever.
        if let Some((end, seen)) = &mut banner {
            *seen += 1;
            if raw.contains(end.as_str()) || *seen > 200 {
                banner = None;
            }
            continue;
        }
        banner = reader.line(raw).map(|end| (end, 0));
    }
    reader
}

impl Reader {
    /// The device speaking now. Lines before any prompt belong to a nameless one.
    fn session(&mut self) -> Option<&mut DeviceFacts> {
        let index = match self.current {
            Some(index) => index,
            None => self.add_session("")?,
        };
        self.sessions.get_mut(index)
    }

    fn add_session(&mut self, name: &str) -> Option<usize> {
        if self.sessions.len() >= limits::MAX_SPEAKERS {
            self.current = None;
            return None;
        }
        let index = self.sessions.len();
        self.sessions.push(DeviceFacts::new(name));
        self.current = Some(index);
        self.remember(index, name);
        self.current
    }

    fn remember(&mut self, index: usize, name: &str) {
        if !name.is_empty() {
            self.by_name.entry(short_name(name).to_lowercase()).or_default().push(index);
        }
    }

    fn known_session(&self, host: &str) -> Option<usize> {
        let same = self.by_name.get(&short_name(host).to_lowercase())?;
        same.iter().copied().find(|&i| self.sessions.get(i).is_some_and(|s| same_host(&s.name, host)))
    }

    fn current_name(&self) -> &str {
        self.current.and_then(|i| self.sessions.get(i)).map_or("", |s| &s.name)
    }

    fn switch_to(&mut self, host: &str) {
        self.current = self.known_session(host);
        if self.current.is_none() && self.add_session(host).is_none() {
            self.dropped_devices += 1;
        }
    }

    /// A name the output itself gives. Prompts are surer, so it only counts
    /// without them.
    fn name_is(&mut self, host: &str) {
        if self.saw_prompt {
            return;
        }
        let name = self.current_name();
        if !name.is_empty() {
            if !same_host(name, host) {
                self.switch_to(host);
            }
            return;
        }
        let known = self.known_session(host).is_some();
        if let Some(session) = self.session()
            && !known
        {
            session.name = tidy(host, limits::MAX_NAME);
            if let Some(index) = self.current {
                self.remember(index, host);
            }
        }
    }

    fn mark(&mut self, command: Command) {
        if let Some(session) = self.session() {
            session.mark(command);
        }
    }

    fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.config_ports.clear();
        self.config_vlans.clear();
        self.vlan_row = None;
    }

    /// Hands a line on to the neighbour reader, unless it holds a secret.
    fn keep(&mut self, line: &str) {
        if !holds_secret(line) {
            self.rest.push_str(line);
        }
        self.rest.push('\n');
    }

    fn port(&mut self, name: &str) -> Option<usize> {
        let name = iface::normalize_name(name)?;
        let session = self.session()?;
        let key = iface::key(&name);
        if let Some(&place) = session.places.get(&key) {
            return Some(place);
        }
        let place = session.ports.len();
        if place >= limits::MAX_PORTS {
            return None;
        }
        session.places.insert(key.clone(), place);
        session.ports.push(PortFacts {
            key,
            name,
            vlan: None,
            speed: None,
            ip: None,
            description: None,
            media: None,
            trunk: false,
            tagged: None,
            native: None,
            allowed: None,
            voice: None,
            member: false,
            mac: None,
            mac_count: 0,
            listed_in: BTreeSet::new(),
            learned_in: BTreeSet::new(),
        });
        Some(place)
    }

    fn port_mut(&mut self, place: usize) -> Option<&mut PortFacts> {
        self.sessions.get_mut(self.current?)?.ports.get_mut(place)
    }

    /// Settles a value against the one already known, noting a real disagreement.
    fn settle<T: Clone + ToString>(
        &mut self,
        old: Option<Fact<T>>,
        value: T,
        source: Command,
        trust: Trust,
        what: &str,
        same: impl Fn(&T, &T) -> bool,
    ) -> Option<Fact<T>> {
        let new = Fact { value, source, trust };
        let Some(old) = old else { return Some(new) };
        let agree = same(&old.value, &new.value) || old.trust.min(new.trust) == Trust::Hint;
        let (win, lose) = if new.trust >= old.trust { (new, old) } else { (old, new) };
        // Kept as text, so a limit here only bounds memory, not what is counted.
        if !agree && self.disagreements.len() < 10_000 {
            let name = if self.current_name().is_empty() { NAMELESS } else { self.current_name() };
            let line = format!(
                "{name} {what} is {used} in {} but {} in {}. {used} was used.",
                win.source.typed(),
                lose.value.to_string(),
                lose.source.typed(),
                used = win.value.to_string(),
            );
            self.disagreements.push(line);
        }
        Some(win)
    }

    fn set_vlan(&mut self, place: usize, vlan: u16, source: Command, trust: Trust) {
        let Some(port) = self.port_mut(place) else { return };
        let (old, what) = (port.vlan.take(), format!("{} VLAN", port.name));
        let settled = self.settle(old, vlan, source, trust, &what, |a, b| a == b);
        if let Some(port) = self.port_mut(place) {
            port.vlan = settled;
        }
    }

    fn set_description(&mut self, place: usize, text: &str, source: Command, trust: Trust) {
        let Some(text) = short(text) else { return };
        let Some(port) = self.port_mut(place) else { return };
        let (old, what) = (port.description.take(), format!("{} description", port.name));
        // The status table cuts names short, and a cut name is not a different one.
        let settled =
            self.settle(old, text, source, trust, &what, |a, b| starts_like(a, b) || starts_like(b, a));
        if let Some(port) = self.port_mut(place) {
            port.description = settled;
        }
    }

    fn set_ip(&mut self, place: usize, ip: String, source: Command, trust: Trust) {
        let Some(port) = self.port_mut(place) else { return };
        let (old, what) = (port.ip.take(), format!("{} address", port.name));
        let host = |ip: &str| ip.split('/').next().unwrap_or_default().to_owned();
        let settled = self.settle(old, ip, source, trust, &what, |a, b| host(a) == host(b));
        if let Some(port) = self.port_mut(place) {
            port.ip = settled;
        }
    }

    fn set_speed(&mut self, place: usize, text: &str, source: Command, trust: Trust) {
        let Some(speed) = iface::normalize_speed(text) else { return };
        let Some(port) = self.port_mut(place) else { return };
        let (old, what) = (port.speed.take(), format!("{} speed", port.name));
        let settled = self.settle(old, speed, source, trust, &what, |a, b| a == b);
        if let Some(port) = self.port_mut(place) {
            port.speed = settled;
        }
    }

    /// What is said later fills in what is missing, and never argues.
    fn set_media(&mut self, place: usize, text: &str, source: Command) {
        let Some(said) = said(text) else { return };
        let Some(port) = self.port_mut(place).filter(|p| !iface::is_virtual(&p.name)) else { return };
        if port.media.as_ref().is_none_or(|old| old.value.module.is_none() && said.module.is_some()) {
            port.media = Some(Fact { value: said, source, trust: Trust::Stated });
        }
    }

    fn set_model(&mut self, text: &str, source: Command, trust: Trust) {
        let Some(text) = short(text).filter(|t| !one_of(&["n/a", "unspecified"], t)) else { return };
        let Some(session) = self.session() else { return };
        session.mark(source);
        let old = session.model.take();
        let settled = self.settle(old, text, source, trust, "model", |a, b| same_text(a, b));
        if let Some(session) = self.session() {
            session.model = settled;
        }
    }

    fn set_serial(&mut self, text: &str, source: Command, trust: Trust) {
        if !SERIAL.is_match(text) {
            return;
        }
        let Some(session) = self.session() else { return };
        session.mark(source);
        let old = session.serial.take();
        let settled =
            self.settle(old, text.to_owned(), source, trust, "serial number", |a, b| same_text(a, b));
        if let Some(session) = self.session() {
            session.serial = settled;
        }
    }

    fn add_vlan(&mut self, vlan: u16, name: &str) {
        let name = tidy(name, limits::MAX_NAME);
        if let Some(session) = self.session().filter(|_| !LEGACY_VLANS.contains(&vlan)) {
            let have = session.vlans.entry(vlan).or_default();
            if !name.is_empty() {
                *have = name;
            }
        }
    }

    /// Reads one line. Returns the mark that ends a banner, when one starts here.
    fn line(&mut self, raw: &str) -> Option<String> {
        let cleaned = clean(raw);
        let line = crate::text::clip(&cleaned, MAX_LINE);
        let text = line.trim();
        if text.is_empty() {
            self.vlan_row = None;
            // Blank lines inside these are only spacing.
            if !matches!(self.mode, Mode::Config | Mode::Neighbours | Mode::AristaInventory) {
                self.set_mode(Mode::None);
            }
            self.keep("");
            return None;
        }
        if let Some(prompt) = prompt(text) {
            if !self.saw_prompt
                && let Some(last) = self.sessions.last()
                && last.name.is_empty()
                && last.commands.is_empty()
                && self.current == Some(self.sessions.len() - 1)
            {
                self.sessions.pop();
                self.current = None;
            }
            self.saw_prompt = true;
            if self.current_name().is_empty() || !same_host(self.current_name(), prompt.host) {
                self.switch_to(prompt.host);
            }
            if prompt.config {
                // The context carries over from one typed line to the next.
                if self.mode != Mode::Config {
                    self.set_mode(Mode::Config);
                }
                self.config_line(prompt.command);
            } else {
                let config = RUN_COMMAND.is_match(prompt.command);
                self.set_mode(if config { Mode::Config } else { Mode::None });
            }
            // The command is not needed, and one typed here may hold a password.
            self.keep(&format!("{}#", prompt.host));
            return None;
        }

        // Headings start a table whatever came before them.
        for (heading, mode) in [
            (&STATUS_HEADER, Mode::Status),
            (&VLAN_HEADER, Mode::Vlans),
            (&IP_BRIEF_HEADER, Mode::IpBrief),
            (&MAC_HEADER, Mode::Macs),
        ] {
            if heading.is_match(line) {
                self.set_mode(mode);
                return None;
            }
        }
        if INVENTORY_LINE.is_match(line) {
            self.set_mode(Mode::None);
            self.inventory_line(text);
            return None;
        }
        if text.eq_ignore_ascii_case("system information") {
            self.set_mode(Mode::AristaInventory);
            self.arista = AristaHeading::None;
            return None;
        }
        if NEIGHBOUR_START.is_match(text) {
            self.set_mode(Mode::Neighbours);
            self.keep(line);
            return None;
        }
        if self.mode == Mode::Neighbours {
            // Without prompts, the next command starts at a line that no neighbour
            // entry contains.
            if UPTIME.is_match(text) || CONFIG_START.is_match(text) || CONFIG_INTERFACE.is_match(text) {
                self.set_mode(Mode::None);
            } else {
                self.keep(line);
                return None;
            }
        }
        if self.mode == Mode::AristaInventory {
            self.arista_line(text);
            return None;
        }
        if RULE.is_match(text) {
            if self.mode == Mode::None {
                self.keep(line);
            }
            return None;
        }
        if self.mode != Mode::Config && (CONFIG_START.is_match(text) || CONFIG_INTERFACE.is_match(text)) {
            self.set_mode(Mode::Config);
        }
        match self.mode {
            Mode::Config => {
                if let Some(banner) = BANNER.captures(crate::text::clip(raw, MAX_LINE).trim()) {
                    let (_, [mark, after]) = banner.extract();
                    return (!after.contains(mark)).then(|| mark.to_owned());
                }
                // `show version` straight after a configuration, with no prompt between.
                let indented = line.starts_with(char::is_whitespace);
                if !indented && VERSION_LINE.is_match(text) && self.version_line(text) {
                    self.set_mode(Mode::None);
                } else {
                    self.config_line(line);
                }
            }
            Mode::Status => self.status_row(text),
            Mode::Vlans => self.vlan_line(line, text),
            Mode::IpBrief => self.address_row(text),
            Mode::Macs => {
                self.mac_row(text);
            }
            Mode::None | Mode::Neighbours | Mode::AristaInventory => {
                if !self.mac_row(text) && !self.inventory_line(text) && !self.version_line(text) {
                    self.keep(line);
                }
            }
        }
        None
    }

    /// `Gi1/0/1   Reception PC   connected   10   a-full  a-1000 10/100/1000BaseTX`
    fn status_row(&mut self, text: &str) {
        let words: Vec<&str> = text.split_whitespace().take(64).collect();
        let Some(place) = words.first().filter(|w| iface::is_known_name(w)).and_then(|w| self.port(w)) else {
            return;
        };
        // Names may hold anything, "connected" included, so the last status that fits
        // wins. The VLAN is one word, or "in Po1" for a member of a port-channel.
        let duplex = |i: usize| words.get(i).is_some_and(|w| is_duplex(w));
        let found = (1..words.len())
            .rev()
            .filter(|&i| one_of(STATUS_WORDS, words[i]))
            .find_map(|i| if duplex(i + 2) { Some((i, i + 2)) } else { duplex(i + 3).then_some((i, i + 3)) });
        let Some((status, duplex)) = found else { return };
        self.mark(Command::InterfaceStatus);
        let name = words.get(1..status).unwrap_or_default().join(" ");
        if name != "--" {
            self.set_description(place, &name, Command::InterfaceStatus, Trust::Stated);
        }
        let vlan = words.get(status + 1).copied().unwrap_or_default();
        if let Some(number) = vlan_number(vlan) {
            self.set_vlan(place, number, Command::InterfaceStatus, Trust::Best);
        } else if let Some(port) = self.port_mut(place) {
            port.trunk |= vlan.to_ascii_lowercase().starts_with("trunk");
            port.member |= vlan.eq_ignore_ascii_case("in");
        }
        if let Some(speed) = words.get(duplex + 1) {
            self.set_speed(place, speed, Command::InterfaceStatus, Trust::Best);
        }
        let media = words.get(duplex + 2..).unwrap_or_default().join(" ");
        self.set_media(place, &media, Command::InterfaceStatus);
    }

    /// `10   Front desk   active   Gi1/0/1, Gi1/0/4,` and the port lists that wrap
    /// onto the lines below.
    fn vlan_line(&mut self, line: &str, text: &str) {
        let words: Vec<&str> = text.split_whitespace().take(200).collect();
        let number = words.first().and_then(|w| vlan_number(w.trim_end_matches('*')));
        let state = words.iter().skip(1).position(|w| one_of(VLAN_STATES, w)).map(|i| i + 1);
        let indent = line.len() - line.trim_start().len();
        if let (Some(number), Some(state)) = (number, state)
            && indent < 8
        {
            self.mark(Command::Vlans);
            self.vlan_row = Some(number);
            self.add_vlan(number, &words[1..state].join(" "));
            self.list_ports(number, &words[state + 1..]);
        } else if let Some(number) = self.vlan_row
            && indent > 0
        {
            self.list_ports(number, &words);
        }
    }

    fn list_ports(&mut self, vlan: u16, words: &[&str]) {
        for name in words.iter().flat_map(|w| w.split(',')).filter(|w| iface::is_known_name(w)) {
            if let Some(port) = self.port(name).and_then(|place| self.port_mut(place)) {
                port.listed_in.insert(vlan);
            }
        }
    }

    /// `GigabitEthernet1/0/1   10.0.0.1   YES NVRAM  up  up`
    fn address_row(&mut self, text: &str) {
        let mut words = text.split_whitespace();
        let (Some(name), Some(cell)) = (words.next(), words.next()) else { return };
        if !iface::is_known_name(name) {
            return;
        }
        let (host, prefix) = cell.split_once('/').map_or((cell, None), |(host, prefix)| (host, Some(prefix)));
        let ip = address(host);
        if ip.is_none() && !one_of(&["unassigned", "unknown", "--"], cell) {
            return;
        }
        self.mark(Command::IpBrief);
        if let (Some(place), Some(ip)) = (self.port(name), ip) {
            self.set_ip(place, with_prefix(ip, prefix), Command::IpBrief, Trust::Stated);
        }
    }

    /// `10    aabb.cc00.0001    DYNAMIC     Gi1/0/6`, known by its own shape, so no
    /// heading is needed. Returns whether the line was one.
    fn mac_row(&mut self, text: &str) -> bool {
        // NX-OS puts flags such as "*" and "G" in front.
        let text = text.trim_start_matches(|c: char| "*+~()".contains(c) || c.is_whitespace());
        let text = match text.split_once(char::is_whitespace) {
            Some(("G" | "C" | "O", rest)) => rest,
            _ => text,
        };
        let words: Vec<&str> = text.split_whitespace().take(16).collect();
        let [vlan, hardware, kind, after @ ..] = words.as_slice() else { return false };
        // `arp -a` on Windows has the same shape with an address in front.
        if address(vlan).is_some() {
            return false;
        }
        let Some(hardware) = mac(hardware).filter(|_| one_of(&["dynamic", "static", "secure"], kind)) else {
            return false;
        };
        let mut ports = after.iter().filter(|w| iface::is_known_name(w));
        let (Some(port), None, Some(vlan)) = (ports.next(), ports.next(), vlan_number(vlan)) else {
            return true;
        };
        if !is_host_mac(&hardware) {
            return true;
        }
        self.macs += 1;
        if self.macs > limits::MAX_MACS {
            return true;
        }
        self.mark(Command::MacTable);
        if let Some(port) = self.port(port).and_then(|place| self.port_mut(place)) {
            port.mac_count += 1;
            port.mac.get_or_insert(hardware);
            port.learned_in.insert(vlan);
        }
        true
    }

    fn version_line(&mut self, text: &str) -> bool {
        let find =
            |pattern: &regex::Regex| pattern.captures(text).and_then(|m| Some(m.get(1)?.as_str().to_owned()));
        if let Some(name) = find(&UPTIME).or_else(|| find(&DEVICE_NAME)) {
            self.name_is(&name);
        } else if CISCO_SOFTWARE.is_match(text) {
            self.mark(Command::Version);
            self.set_vendor("Cisco");
        } else if let Some(model) = find(&ARISTA_MODEL) {
            self.set_vendor("Arista");
            self.set_model(&model, Command::Version, Trust::Stated);
        } else if let Some(model) = find(&MODEL_NUMBER) {
            self.set_model(&model, Command::Version, Trust::Stated);
        } else if let Some(serial) = find(&SERIAL_NUMBER) {
            self.set_serial(&serial, Command::Version, Trust::Stated);
        } else if let Some(serial) = find(&BOARD_ID) {
            // Often the serial number of the chassis, but not always.
            self.set_serial(&serial, Command::Version, Trust::Hint);
        } else if let Some(model) = find(&CISCO_MODEL).or_else(|| find(&NEXUS_MODEL)) {
            self.set_model(&model, Command::Version, Trust::Hint);
        } else {
            return false;
        }
        true
    }

    fn set_vendor(&mut self, name: &str) {
        if let Some(session) = self.session() {
            session.vendor.get_or_insert_with(|| name.to_owned());
        }
    }

    /// `NAME: "Switch 1", DESCR: "C9300-48P"` and the `PID:` line under it.
    fn inventory_line(&mut self, text: &str) -> bool {
        if let Some(found) = INVENTORY_LINE.captures(text) {
            let (_, [name]) = found.extract();
            let unit = Unit { name: tidy(name, limits::MAX_NAME), ..Unit::default() };
            if let Some(session) = self.session().filter(|s| s.units.len() < 1_000) {
                session.units.push(unit);
            }
            return true;
        }
        let Some(found) = PRODUCT_LINE.captures(text) else { return false };
        let session = self.current.and_then(|i| self.sessions.get_mut(i));
        let Some(unit) = session.and_then(|s| s.units.last_mut()) else { return false };
        let (_, [product, serial]) = found.extract();
        product.clone_into(&mut unit.product);
        serial.clone_into(&mut unit.serial);
        true
    }

    /// Arista prints a small table for the model and another for the serial number.
    fn arista_line(&mut self, text: &str) {
        if RULE.is_match(text) {
            return;
        }
        let mut words = text.split_whitespace();
        let first = words.next().unwrap_or_default();
        let second = words.next().unwrap_or_default();
        if first.eq_ignore_ascii_case("model") {
            self.arista = AristaHeading::Model;
        } else if first.eq_ignore_ascii_case("hw") && second.eq_ignore_ascii_case("version") {
            self.arista = AristaHeading::Hardware;
        } else if self.arista == AristaHeading::Model {
            self.arista = AristaHeading::None;
            self.set_model(first, Command::Inventory, Trust::Best);
        } else if self.arista == AristaHeading::Hardware {
            self.set_serial(second, Command::Inventory, Trust::Best);
            self.set_mode(Mode::None);
        }
    }

    fn config_line(&mut self, line: &str) {
        let text = line.trim();
        let find =
            |pattern: &regex::Regex| pattern.captures(text).and_then(|m| Some(m.get(1)?.as_str().to_owned()));
        if let Some(name) = find(&HOSTNAME) {
            self.config_ports.clear();
            self.config_vlans.clear();
            self.name_is(&name);
            self.mark(Command::Config);
            return;
        }
        if let Some(found) = CONFIG_INTERFACE.captures(text) {
            self.config_vlans.clear();
            let names = found.get(2).map_or("", |m| m.as_str());
            let names = match found.get(1) {
                Some(_) if self.room == 0 => Vec::new(),
                Some(_) => port_range(names),
                None => vec![names.to_owned()],
            };
            let ports =
                names.iter().filter(|n| iface::is_known_name(n)).filter_map(|n| self.port(n)).collect();
            self.config_ports = ports;
            self.spend(self.config_ports.len());
            if !self.config_ports.is_empty() {
                self.mark(Command::Config);
            }
            return;
        }
        if let Some(list) = find(&VLAN_BLOCK) {
            self.config_ports.clear();
            self.config_vlans = vlan_list(&list, &mut self.room);
            if !self.config_vlans.is_empty() {
                self.mark(Command::Config);
            }
            for vlan in self.config_vlans.clone() {
                self.add_vlan(vlan, "");
            }
            return;
        }
        if one_of(&["!", "exit", "end"], text) {
            self.config_ports.clear();
            self.config_vlans.clear();
            if text.eq_ignore_ascii_case("end") {
                self.set_mode(Mode::None);
            }
            return;
        }
        if self.config_vlans.len() == 1
            && let (Some(&vlan), Some(name)) = (self.config_vlans.first(), find(&VLAN_NAME))
        {
            self.add_vlan(vlan, name.trim_matches('"'));
            return;
        }
        // A new block that is not indented ends the one before it.
        if NEW_BLOCK.is_match(line) {
            self.config_ports.clear();
        }
        self.spend(self.config_ports.len());
        for place in self.config_ports.clone() {
            self.port_setting(place, text);
        }
    }

    /// Counts work done for a range. Once there has been too much, ranges are let go;
    /// single ports cost no more than the line that names them, so they carry on.
    fn spend(&mut self, ports: usize) {
        if ports > 1 {
            self.room = self.room.saturating_sub(ports * PORT_WORK);
            if self.room == 0 {
                self.config_ports.clear();
            }
        }
    }

    /// One line under `interface …`. Anything not listed here is not stored.
    fn port_setting(&mut self, place: usize, text: &str) {
        let find =
            |pattern: &regex::Regex| pattern.captures(text).and_then(|m| Some(m.get(1)?.as_str().to_owned()));
        if let Some(description) = find(&DESCRIPTION) {
            self.set_description(place, &description, Command::Config, Trust::Best);
        } else if let Some(vlan) = find(&ACCESS_VLAN).and_then(|v| vlan_number(&v)) {
            self.set_vlan(place, vlan, Command::Config, Trust::Stated);
        } else if let Some(vlan) = find(&VOICE_VLAN).and_then(|v| vlan_number(&v)) {
            self.port_mut(place).into_iter().for_each(|port| port.voice = Some(vlan));
        } else if let Some(vlan) = find(&NATIVE_VLAN).and_then(|v| vlan_number(&v)) {
            self.port_mut(place).into_iter().for_each(|port| port.native = Some(vlan));
        } else if let Some(list) = find(&ALLOWED_VLANS) {
            self.allow(place, &list.to_ascii_lowercase());
        } else if let Some(mode) = find(&PORT_MODE) {
            if let Some(port) = self.port_mut(place) {
                port.trunk = mode.eq_ignore_ascii_case("trunk");
            }
        } else if CHANNEL.is_match(text) {
            if let Some(port) = self.port_mut(place) {
                port.member = true;
            }
        } else if let Some(speed) = find(&SPEED) {
            self.set_speed(place, &speed, Command::Config, Trust::Stated);
        } else if let Some(found) = IP_ADDRESS.captures(text) {
            let part = |i: usize| found.get(i).map_or("", |m| m.as_str());
            if part(3).to_ascii_lowercase().contains("secondary") || part(2).eq_ignore_ascii_case("secondary")
            {
                return;
            }
            let (host, prefix) = match part(1).split_once('/') {
                Some((host, prefix)) => (host, Some(prefix.to_owned())),
                None => (part(1), mask_length(part(2)).map(|n| n.to_string())),
            };
            if let Some(ip) = address(host) {
                let ip = with_prefix(ip, prefix.as_deref());
                self.set_ip(place, ip, Command::Config, Trust::Best);
            }
        }
    }

    /// `10,20-22`, `add 30`, `remove 20`, `all`, `none` or `except 5`: what a trunk is held to.
    fn allow(&mut self, place: usize, list: &str) {
        let (word, rest) = list.split_once(' ').unwrap_or((list, list));
        let read = vlan_list(rest, &mut self.room);
        let Some(port) = self.port_mut(place) else { return };
        match word {
            "add" => port.allowed.iter_mut().for_each(|all| all.extend(&read)),
            "remove" => port.allowed.iter_mut().for_each(|all| all.retain(|v| !read.contains(v))),
            "none" => port.allowed = Some(BTreeSet::new()),
            // It carries whatever there is, and that is not a list.
            "all" | "except" => port.allowed = None,
            _ => port.allowed = Some(read).filter(|all| !all.is_empty() && all.len() < 4094),
        }
    }

    /// Settles what only the whole paste can answer.
    fn finish(mut self) -> Facts {
        let mut notes = Notes::default();
        for index in 0..self.sessions.len() {
            self.current = Some(index);
            self.settle_ports(index);
            self.settle_units(index, &mut notes);
            if let Some(session) = self.sessions.get_mut(index)
                && session.vendor.is_none()
            {
                session.vendor = session.model.as_ref().and_then(|m| vendor(&m.value)).map(ToOwned::to_owned);
            }
        }
        let mut disagreements = std::mem::take(&mut self.disagreements);
        let mut seen = std::collections::HashSet::new();
        disagreements.retain(|line| seen.insert(line.clone()));
        for line in disagreements.iter().take(20) {
            notes.add(line);
        }
        if disagreements.len() > 20 {
            notes
                .add(format!("{} more values differ between commands.", thousands(disagreements.len() - 20)));
        }
        if self.room == 0 {
            notes.add("The ranges of ports and VLANs add up to too many to read, so the last of them were left out.");
        }
        if self.dropped_devices > 0 {
            notes.add(format!("Only the first {} devices were read.", limits::MAX_SPEAKERS));
        }
        if self.macs > limits::MAX_MACS {
            notes.add(format!("Only the first {} MAC addresses were read.", thousands(limits::MAX_MACS)));
        }
        self.sessions.retain(|s| !s.commands.is_empty());
        Facts { devices: self.sessions, notes, rest: self.rest }
    }

    fn settle_ports(&mut self, index: usize) {
        for place in 0..self.sessions.get(index).map_or(0, |s| s.ports.len()) {
            let Some(port) = self.port_mut(place) else { continue };
            // NX-OS lists a trunk under every VLAN it carries; IOS lists access ports only.
            port.trunk |= port.listed_in.len() > 1;
            if port.trunk {
                // The VLAN without a tag alone would look like a port for one device.
                let tagged = port.allowed.take().map(|all| (port.native, all));
                port.vlan = tagged.as_ref().and_then(|(native, _)| *native).map(stated);
                port.tagged = tagged
                    .map(|(native, all)| all.into_iter().filter(|v| Some(*v) != native).collect())
                    .filter(|all: &Vec<u16>| !all.is_empty())
                    .map(stated);
                continue;
            }
            port.tagged = port.voice.map(|v| stated(vec![v]));
            if port.member {
                continue;
            }
            // One device was heard here, so its VLAN is the port's. More could be a trunk.
            let learned = (port.mac_count == 1 && !iface::is_virtual(&port.name))
                .then(|| port.learned_in.first().copied())
                .flatten();
            if let Some(vlan) = port.listed_in.first().copied() {
                self.set_vlan(place, vlan, Command::Vlans, Trust::Stated);
            } else if let Some(vlan) = learned {
                self.set_vlan(place, vlan, Command::MacTable, Trust::Hint);
            }
        }
    }

    /// Picks the chassis out of the inventory, not its power supply.
    fn settle_units(&mut self, index: usize, notes: &mut Notes) {
        // Modules are listed by the port they are in.
        let modules: Vec<(String, String)> = self
            .sessions
            .get(index)
            .into_iter()
            .flat_map(|s| &s.units)
            .filter(|u| iface::is_known_name(&u.name) && !iface::is_virtual(&u.name))
            .map(|u| (u.name.clone(), u.product.clone()))
            .collect();
        for (name, product) in modules {
            if let Some(place) = self.port(&name) {
                self.set_media(place, &product, Command::Inventory);
            }
        }
        let Some(session) = self.sessions.get(index) else { return };
        let units = &session.units;
        let main = units
            .iter()
            .find(|u| MAIN_UNIT.is_match(&u.name) && !u.serial.is_empty())
            .or_else(|| units.iter().find(|u| !u.serial.is_empty() || !u.product.is_empty()));
        let Some(main) = main.cloned() else { return };
        let stacked = units.iter().filter(|u| STACK_UNIT.is_match(&u.name) && !u.serial.is_empty()).count();
        if stacked > 1 {
            let member: String = main.name.chars().filter(char::is_ascii_digit).collect();
            notes.add(format!(
                "{} is a stack of {stacked}. The serial number is that of member {}; the others are not stored.",
                session.display_name(),
                if member.is_empty() { "1" } else { &member },
            ));
        }
        self.set_model(&main.product, Command::Inventory, Trust::Best);
        self.set_serial(&main.serial, Command::Inventory, Trust::Best);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many ports and VLANs were gone through for `text`, and what was made of it.
    fn work(text: &str) -> (usize, Facts) {
        let reader = read_lines(text);
        (MAX_EXPANDED - reader.room, reader.finish())
    }

    #[test]
    fn short_lines_that_stand_for_thousands_of_things_are_bounded() {
        let vlans = "vlan 1-4094\n".repeat(20_000);
        let lists = format!("vlan {}\n", "1-4093,".repeat(500)).repeat(100);
        let ranges = "interface range Gi1/0/1 - 99999999\n".repeat(50_000);
        let settings = format!("interface range Gi1/0/1 - 128\n{}", " speed 100\n".repeat(50_000));
        for text in [vlans, lists, ranges, settings] {
            let (work, facts) = work(&format!("hostname sw1\n{text}interface Gi2/0/1\n description last\n"));
            assert_eq!(work, MAX_EXPANDED);
            assert!(facts.notes.into_lines().iter().any(|n| n.contains("too many to read")));
            // A port named on its own is read whatever came before it.
            let ports = &facts.devices[0].ports;
            assert!(ports.iter().any(|p| p.description.as_ref().is_some_and(|d| d.value == "last")));
        }
    }

    #[test]
    fn five_hundred_switches_with_every_vlan_are_read_whole() {
        let text: String = (0..500)
            .map(|i| format!("sw{i}#show run\nvlan 1-4094\ninterface range Gi1/0/1 - 48\n speed 1000\n"))
            .collect();
        let (work, facts) = work(&text);
        assert_eq!(work, 500 * (4094 + (48 + 48) * PORT_WORK));
        assert_eq!(facts.devices.len(), 500);
        assert!(facts.devices.iter().all(|d| d.vlans.len() > 4000 && d.ports.len() == 48));
        assert!(facts.notes.into_lines().is_empty());
    }
}
