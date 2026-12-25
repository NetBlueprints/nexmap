//! Which ports a cable can join. The one place that says what a port takes, for the racks,
//! the diagram and imports alike.
//!
//! What is recorded about a port decides first, then its name, then its device. A port that
//! says nothing clear may be joined to anything: a guess never becomes a refusal.

use nexmap_model::{Device, DeviceType, Document, Id, Interface, Link, PortRef};

use crate::topology::display_name;

/// What a port takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Connector {
    Power(Power),
    /// An RJ45 jack.
    Rj45,
    /// A cage for a module up to 25G. The module may be fibre or copper.
    Cage,
    /// A cage for QSFP and larger modules.
    WideCage,
    /// A fixed fibre connector, such as LC, SC or MPO.
    Fibre,
    Coax,
    /// A serial or other console port, whatever its shape.
    Console,
    Usb,
    /// A network port that does not say whether it is a jack or a cage. `fast` ones most
    /// likely take a module.
    Network {
        fast: bool,
    },
    Unknown,
}

/// A power connection: which way the power goes, and its size, as far as they are known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Power {
    pub flow: Option<Flow>,
    pub size: Option<PowerSize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Flow {
    /// Gives power, such as a socket on a strip.
    Outlet,
    /// Takes power, such as the socket in a power supply.
    Inlet,
}

/// Sizes that have to match. Each is an outlet and the inlet that goes with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PowerSize {
    /// C5 and C6.
    C5,
    /// C7 and C8.
    C7,
    /// C13 and C14, the usual one. 10 A.
    C13,
    /// C15 and C16, for hot gear. A C15 cord goes in a C14 inlet as well.
    C15,
    /// C19 and C20. 16 A.
    C19,
    /// The socket of a country, such as Schuko or NEMA. Cords from one to any inlet exist.
    Wall,
    /// Direct current, on terminals.
    Dc,
}

impl PowerSize {
    fn name(self, flow: Flow) -> &'static str {
        match (self, flow) {
            (Self::C5, Flow::Outlet) => "C5",
            (Self::C5, Flow::Inlet) => "C6",
            (Self::C7, Flow::Outlet) => "C7",
            (Self::C7, Flow::Inlet) => "C8",
            (Self::C13, Flow::Outlet) => "C13",
            (Self::C13, Flow::Inlet) => "C14",
            (Self::C15, Flow::Outlet) => "C15",
            (Self::C15, Flow::Inlet) => "C16",
            (Self::C19, Flow::Outlet) => "C19",
            (Self::C19, Flow::Inlet) => "C20",
            (Self::Wall, _) => "mains",
            (Self::Dc, _) => "DC",
        }
    }

    /// Whether an outlet of this size can feed an inlet of that one.
    fn feeds(self, inlet: Self) -> bool {
        match (self, inlet) {
            (Self::Dc, _) | (_, Self::Dc) => self == inlet,
            (Self::Wall, _) => true,
            (Self::C15, Self::C13) => true,
            _ => self == inlet,
        }
    }
}

/// Words in lower case, parted where letters stop. `C13-1` is `c13` and `1`, and `PSU2` is
/// `psu2`.
fn words(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

/// A word without the number it ends in: `psu` of `psu2`.
fn stem(word: &str) -> &str {
    word.trim_end_matches(|c: char| c.is_ascii_digit())
}

/// The IEC connector a word names, by its size and the way power goes through it.
fn iec(word: &str) -> Option<Power> {
    let (size, flow) = match word {
        "c5" => (PowerSize::C5, Flow::Outlet),
        "c6" => (PowerSize::C5, Flow::Inlet),
        "c7" => (PowerSize::C7, Flow::Outlet),
        "c8" => (PowerSize::C7, Flow::Inlet),
        "c13" => (PowerSize::C13, Flow::Outlet),
        "c14" => (PowerSize::C13, Flow::Inlet),
        "c15" => (PowerSize::C15, Flow::Outlet),
        "c16" => (PowerSize::C15, Flow::Inlet),
        "c19" => (PowerSize::C19, Flow::Outlet),
        "c20" => (PowerSize::C19, Flow::Inlet),
        _ => return None,
    };
    Some(Power { flow: Some(flow), size: Some(size) })
}

/// What words say about power, if that is what they are about.
fn power(text: &str, is_source: bool) -> Option<Power> {
    let words = words(text);
    let has =
        |wanted: &[&str]| words.iter().any(|w| wanted.contains(&stem(w)) || wanted.contains(&w.as_str()));
    // "Power management" is a network port, and "PoE" is power on one.
    if has(&[
        "management",
        "mgmt",
        "mgt",
        "monitor",
        "monitoring",
        "control",
        "over",
        "poe",
        "ethernet",
        "eth",
        "lan",
        "network",
        "net",
        "nic",
        "snmp",
        "ipmi",
        "oob",
        "rj",
        "sfp",
        "usb",
        "serial",
        "console",
        "sensor",
        "alarm",
        "button",
        "switch",
        "meter",
        "saving",
        "saver",
        "gi",
        "ge",
        "te",
        "fa",
    ]) {
        return None;
    }
    let named = words.iter().find_map(|w| iec(w));
    let supply = has(&["psu", "pwr", "power", "powersupply"]);
    let dc = has(&["dc", "vdc"]) || words.iter().any(|w| w.ends_with("vdc"));
    let ac = has(&["ac", "vac"]);
    let into = has(&["in", "input", "inlet", "inlets"]);
    let out = has(&["out", "output", "outlet", "outlets", "receptacle"]);
    let wall = has(&["schuko", "nema", "mains", "cee", "bs1363", "commando"]);
    let known = named.is_some()
        || supply
        || wall
        || has(&["inlet", "outlet", "outlets", "receptacle", "iec"])
        || ((dc || ac) && (into || out));
    if !known {
        return None;
    }
    let size = named.and_then(|p| p.size).or(match (dc, wall) {
        (true, _) => Some(PowerSize::Dc),
        (_, true) => Some(PowerSize::Wall),
        _ => None,
    });
    let flow = match (into, out) {
        (true, false) => Some(Flow::Inlet),
        (false, true) => Some(Flow::Outlet),
        // People write the plug that goes in as often as the socket, except on what gives
        // power.
        _ if named.is_some() && !is_source => named.and_then(|p| p.flow).filter(|f| *f == Flow::Inlet),
        _ if named.is_some() => named.and_then(|p| p.flow),
        _ if is_source => None,
        // A power supply in gear takes power.
        _ if supply => Some(Flow::Inlet),
        _ => None,
    };
    Some(Power { flow, size })
}

/// The largest "10G", "25 Gb" or similar in a text.
fn gigabits(text: &str) -> f64 {
    let mut best = 0f64;
    for (i, _) in text.match_indices(['g', 'G']) {
        let before = text[..i].trim_end();
        let start = before.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.').len();
        best = best.max(before[start..].parse().unwrap_or(0.));
    }
    best
}

/// What a recorded kind of connector is, such as `RJ45`, `SFP+` or `IEC C14`.
fn by_kind(kind: &str, is_source: bool) -> Option<Connector> {
    let lower = kind.to_lowercase();
    let words = words(&lower);
    let any = |parts: &[&str]| parts.iter().any(|p| lower.contains(p));
    let word = |wanted: &[&str]| words.iter().any(|w| wanted.contains(&stem(w)));
    if any(&["qsfp", "osfp", "cfp"]) {
        return Some(Connector::WideCage);
    }
    if any(&["sfp", "xfp", "gbic"]) {
        return Some(Connector::Cage);
    }
    if any(&[
        "rj45", "rj-45", "8p8c", "copper", "base-t", "baset", "twisted", "keystone", "cat5", "cat6", "cat7",
        "cat8",
    ]) || word(&["cat"])
    {
        return Some(Connector::Rj45);
    }
    if word(&["bnc", "coax", "coaxial", "sma"]) || lower.trim() == "f" || any(&["f-type", "n-type"]) {
        return Some(Connector::Coax);
    }
    if word(&["usb"]) {
        return Some(Connector::Usb);
    }
    if word(&["console", "serial", "rs", "db"]) || any(&["rs232", "rs-232", "rs485", "db9", "db-9"]) {
        return Some(Connector::Console);
    }
    if word(&["dac", "aoc"]) {
        return Some(Connector::Cage);
    }
    if any(&["fibre", "fiber", "optic", "simplex", "base-s", "base-l"])
        || word(&["lc", "sc", "st", "fc", "mpo", "mtp", "pon", "gpon"])
    {
        return Some(Connector::Fibre);
    }
    let bare = words.iter().find_map(|w| iec(w));
    power(kind, is_source).or(bare).map(Connector::Power)
}

/// `Gi1/0/1`, `eth0`, `Port 3`: names that can only be a network port's. Most are, and a
/// large design has tens of thousands.
fn is_plain(name: &str) -> bool {
    let start = name.find(|c: char| c.is_ascii_digit()).unwrap_or(name.len());
    let (word, number) = name.split_at(start);
    ["gi", "fa", "eth", "ge-", "port ", "nic", "gigabitethernet", "ethernet"]
        .iter()
        .any(|known| word.eq_ignore_ascii_case(known))
        && !number.is_empty()
        && number.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'/' | b'.' | b':'))
}

/// What a port takes.
pub fn connector(device: &Device, port: &Interface) -> Connector {
    let unsaid = |text: &Option<String>| text.as_deref().is_none_or(str::is_empty);
    if unsaid(&port.kind)
        && unsaid(&port.speed)
        && is_plain(&port.name)
        && device.device_type != DeviceType::PatchPanel
    {
        return Connector::Network { fast: false };
    }
    let is_source = device.device_type == DeviceType::Ups;
    let kind = port.kind.as_deref().unwrap_or_default();
    let name = port.name.trim().to_lowercase();
    let recorded = by_kind(kind, is_source);
    if let Some(Connector::Power(mut found)) = recorded {
        // A strip records one kind for all of them, and the name tells the larger ones.
        if let Some(named) = power(&name, is_source) {
            found = Power { flow: named.flow.or(found.flow), size: named.size.or(found.size) };
        }
        if !is_source && found.flow == Some(Flow::Outlet) && !kind.to_lowercase().contains("out") {
            found.flow = power(&name, is_source).and_then(|p| p.flow);
        }
        if is_source && found.flow.is_none() {
            found.flow = Some(Flow::Outlet);
        }
        return Connector::Power(found);
    }
    if let Some(found) = recorded {
        return found;
    }

    let letters = name.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    let prefix = &name[..name.len() - letters.len()];
    let numbered = letters.starts_with(|c: char| c.is_ascii_digit());
    let is_panel = device.device_type == DeviceType::PatchPanel;
    let speed = gigabits(kind).max(gigabits(port.speed.as_deref().unwrap_or_default()));
    let starts = |words: &[&str]| words.iter().any(|w| prefix.starts_with(w));
    let tokens = words(&name);
    let word = |wanted: &[&str]| tokens.iter().any(|w| wanted.contains(&stem(w)));

    // `C13` in a grid of ports from A1 to D24 is a place and not a plug.
    let in_a_grid = || {
        let beside = |p: &Interface| {
            let other = p.name.trim().to_lowercase();
            iec(&other).is_none()
                && other
                    .strip_prefix('c')
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        };
        iec(&name).is_some() && device.interfaces.iter().any(beside)
    };
    if !is_panel
        && let Some(mut found) = power(&name, is_source)
        && !in_a_grid()
    {
        if is_source && found.flow.is_none() {
            found.flow = Some(Flow::Outlet);
        }
        return Connector::Power(found);
    }
    if word(&["bnc", "coax"]) {
        return Connector::Coax;
    }
    if word(&["usb"]) {
        return Connector::Usb;
    }
    if word(&["console", "con", "tty", "serial"]) || starts(&["console"]) {
        return Connector::Console;
    }
    if is_panel {
        let copper =
            device.look.as_deref().is_some_and(|look| look.starts_with("copper-") || look == "punch-down");
        return match () {
            _ if matches!(prefix, "lc" | "sc" | "st" | "mpo" | "mtp") || word(&["fibre", "fiber"]) => {
                Connector::Fibre
            }
            _ if starts(&["rj"]) || copper => Connector::Rj45,
            _ if device.look.as_deref() == Some("fibre") => Connector::Fibre,
            _ => Connector::Network { fast: false },
        };
    }
    let channel = device.device_type == DeviceType::OpticalMux && matches!(prefix, "ch" | "line" | "client");
    if numbered && (channel || matches!(prefix, "pon" | "gpon" | "och" | "lc" | "sc" | "mpo")) {
        return Connector::Fibre;
    }
    let wide = numbered
        && (matches!(prefix, "fo" | "hu") || starts(&["forty", "hundred", "fourhundred", "qsfp"]))
        || name.starts_with("et-");
    if wide || speed >= 40. {
        return Connector::WideCage;
    }
    if numbered && matches!(prefix, "sfp") || word(&["sfp", "xfp"]) || (numbered && prefix == "fc") {
        return Connector::Cage;
    }
    let fast = numbered
        && (matches!(prefix, "te" | "twe" | "fif") || starts(&["tengig", "twentyfive", "fifty"]))
        || name.starts_with("xe-")
        || speed >= 10.;
    let named = matches!(
        stem(prefix),
        "gi" | "ge"
            | "fa"
            | "fe"
            | "te"
            | "twe"
            | "eth"
            | "ether"
            | "et"
            | "en"
            | "eno"
            | "ens"
            | "enp"
            | "em"
            | "nic"
            | "lan"
            | "wan"
            | "port"
            | "net"
            | "mgmt"
            | "mgt"
            | "ipmi"
            | "ilo"
            | "idrac"
            | "oob"
            | "rj"
            | "xe"
            | "po"
            | "vmnic"
            | "igb"
            | "ext"
            | "dsl"
            | "mon"
    ) || starts(&["gig", "fast", "ethernet", "tengig", "twentyfive", "fifty", "management"])
        || word(&[
            "lan",
            "wan",
            "eth",
            "ethernet",
            "mgmt",
            "management",
            "network",
            "snmp",
            "poe",
            "uplink",
            "downlink",
        ]);
    let network = matches!(
        device.device_type,
        DeviceType::Switch
            | DeviceType::Router
            | DeviceType::Firewall
            | DeviceType::AccessPoint
            | DeviceType::LoadBalancer
            | DeviceType::WirelessController
            | DeviceType::PoeInjector
            | DeviceType::NetworkTap
    );
    let counted = !name.is_empty() && name.starts_with(|c: char| c.is_ascii_digit());
    if fast || named || (network && counted) || speed > 0. {
        return Connector::Network { fast };
    }
    // Every other port of a strip or UPS is an outlet, unless it has no name at all.
    if is_source && !tokens.is_empty() {
        return Connector::Power(Power { flow: Some(Flow::Outlet), size: None });
    }
    Connector::Unknown
}

/// Whether one cable can join the two.
pub fn fits(a: Connector, b: Connector) -> bool {
    use Connector::*;
    match (a, b) {
        (Unknown, _) | (_, Unknown) => true,
        (Power(a), Power(b)) => match (a.flow, b.flow) {
            (Some(Flow::Outlet), Some(Flow::Outlet)) | (Some(Flow::Inlet), Some(Flow::Inlet)) => false,
            (Some(Flow::Inlet), _) | (_, Some(Flow::Outlet)) => size_fits(b.size, a.size),
            _ => size_fits(a.size, b.size),
        },
        (Power(_), _) | (_, Power(_)) => false,
        // Not known to be a jack, so not known not to be a coax one.
        (Network { .. }, _) | (_, Network { .. }) => true,
        (Coax, _) | (_, Coax) => a == b,
        (Console | Usb, _) | (_, Console | Usb) => {
            let serial = |c| matches!(c, Console | Usb | Rj45);
            serial(a) && serial(b)
        }
        (Rj45, Fibre | WideCage) | (Fibre | WideCage, Rj45) => false,
        (Rj45 | Cage | WideCage | Fibre, _) => true,
    }
}

fn size_fits(outlet: Option<PowerSize>, inlet: Option<PowerSize>) -> bool {
    outlet.zip(inlet).is_none_or(|(outlet, inlet)| outlet.feeds(inlet))
}

/// Two ports that no cable joins. In words, it says why and what would work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Misfit {
    ends: [(String, Connector); 2],
}

/// Whether a cable can join these two ports, and if not, why.
pub fn check(a: (&Device, &Interface), b: (&Device, &Interface)) -> Result<(), Misfit> {
    let kinds = [a, b].map(|(device, port)| connector(device, port));
    if fits(kinds[0], kinds[1]) {
        return Ok(());
    }
    let name = |(device, port): (&Device, &Interface)| match port.name.trim() {
        "" => format!("A port of {}", display_name(device)),
        // A bare number says little without its device.
        name if name.bytes().all(|b| b.is_ascii_digit()) => format!("{} port {name}", display_name(device)),
        name => name.to_owned(),
    };
    Err(Misfit { ends: [(name(a), kinds[0]), (name(b), kinds[1])] })
}

/// [`check`] for two ports of a design. One that is gone fits anything here.
pub fn check_ports(document: &Document, a: &PortRef, b: &PortRef) -> Result<(), Misfit> {
    let port = |at: &PortRef| {
        let device = document.devices.get(at.device_id.as_str())?;
        Some((device, device.interface(at.iface_id.as_str())?))
    };
    match (port(a), port(b)) {
        (Some(a), Some(b)) => check(a, b),
        _ => Ok(()),
    }
}

/// [`check`] for the two ports a link names, by their ids or in words. Fine if it names
/// one or none.
pub fn check_link(document: &Document, link: &Link) -> Result<(), Misfit> {
    check_link_among(|id| document.devices.get(id.as_str()), link)
}

/// [`check_link`] for devices that are not all in a design yet.
pub fn check_link_among<'a>(find: impl Fn(&Id) -> Option<&'a Device>, link: &Link) -> Result<(), Misfit> {
    let names = |id: &Option<Id>, typed: &Option<String>| {
        id.is_some() || typed.as_deref().is_some_and(|t| !t.trim().is_empty())
    };
    // Most links name no port, or only one.
    if !names(&link.source_iface_id, &link.source_interface)
        || !names(&link.target_iface_id, &link.target_interface)
    {
        return Ok(());
    }
    let end = |device: &Id, port: &Option<Id>, typed: &Option<String>| {
        let device = find(device)?;
        let drawn = port.as_ref().and_then(|p| device.interface(p.as_str())).cloned();
        let typed = || {
            let name = typed.as_deref().map(str::trim).filter(|n| !n.is_empty())?;
            let same = device.interfaces.iter().find(|p| p.name.trim().eq_ignore_ascii_case(name)).cloned();
            Some(same.unwrap_or_else(|| Interface { id: Id::from(""), ..Interface::new(name) }))
        };
        Some((device, drawn.or_else(typed)?))
    };
    let a = end(&link.source_id, &link.source_iface_id, &link.source_interface);
    let b = end(&link.target_id, &link.target_iface_id, &link.target_interface);
    match (a, b) {
        (Some((a, p)), Some((b, q))) => check((a, &p), (b, &q)),
        _ => Ok(()),
    }
}

/// Lets go of the ports a link names if no cable joins them, for links that are made and
/// not chosen port by port, such as copies. The link stays, between the same devices.
pub fn loosen(document: &Document, link: &mut Link) -> bool {
    let loose = check_link(document, link).is_err();
    if loose {
        (link.source_iface_id, link.source_interface) = (None, None);
        (link.target_iface_id, link.target_interface) = (None, None);
    }
    loose
}

impl Connector {
    pub fn is_power(self) -> bool {
        matches!(self, Self::Power(_))
    }

    /// "a power inlet", "an RJ45 port".
    fn described(self) -> String {
        let text = match self {
            Self::Power(Power { flow: Some(flow), size }) => {
                let noun = if flow == Flow::Outlet { "outlet" } else { "inlet" };
                return match size {
                    Some(size) => format!("a {} {noun}", size.name(flow)),
                    None => format!("a power {noun}"),
                };
            }
            Self::Power(_) => "a power connection",
            Self::Rj45 => "an RJ45 port",
            Self::Cage => "a port for an SFP module",
            Self::WideCage => "a port for a QSFP module",
            Self::Fibre => "a fibre port",
            Self::Coax => "a coax port",
            Self::Console => "a console port",
            Self::Usb => "a USB port",
            Self::Network { .. } => "a network port",
            Self::Unknown => "a port",
        };
        text.to_owned()
    }

    /// What to join it to instead.
    fn wants(self) -> String {
        let text = match self {
            Self::Power(Power { flow: Some(flow), size }) => {
                let (other, noun) = match flow {
                    Flow::Outlet => (Flow::Inlet, "inlet"),
                    Flow::Inlet => (Flow::Outlet, "outlet"),
                };
                return match size {
                    Some(size) => format!("a {} {noun}", size.name(other)),
                    None => format!("a power {noun}"),
                };
            }
            Self::Power(_) => "another power connection",
            Self::Rj45 => "an RJ45 port, or one that takes an SFP module",
            Self::Cage => "another port for a module, or a fibre or RJ45 port",
            Self::WideCage => "a fibre port, or one that takes a module",
            Self::Fibre => "a fibre port, or one that takes a module",
            Self::Coax => "another coax port",
            Self::Console => "a serial, USB or RJ45 port",
            Self::Usb => "a USB or console port",
            Self::Network { .. } | Self::Unknown => "a network port",
        };
        text.to_owned()
    }
}

impl std::fmt::Display for Misfit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [(a, x), (b, y)] = &self.ends;
        let (is, wants) = (x.described(), x.wants());
        match (x, y) {
            (Connector::Power(p), Connector::Power(q)) => match (p.flow, q.flow) {
                (Some(one), Some(other)) if one == other => {
                    let noun = if one == Flow::Outlet { "outlets" } else { "inlets" };
                    let need = if one == Flow::Outlet { "inlet" } else { "outlet" };
                    write!(f, "{a} and {b} are both power {noun}. Join one of them to a power {need}.")
                }
                _ => write!(
                    f,
                    "{a} is {is} and {b} is {}, so the plugs do not match. {a} takes {wants}.",
                    y.described()
                ),
            },
            (Connector::Power(_), _) => {
                write!(f, "{a} is {is}. It takes a power cord, not a network cable. Join it to {wants}.")
            }
            (_, Connector::Power(_)) => {
                let (is, wants) = (y.described(), y.wants());
                write!(f, "{b} is {is}. It takes a power cord, not a network cable. Join it to {wants}.")
            }
            _ => write!(
                f,
                "{a} is {is} and {b} is {}, and no cable fits both. Join {a} to {wants}.",
                y.described()
            ),
        }
    }
}

impl std::error::Error for Misfit {}

#[cfg(test)]
mod tests;
