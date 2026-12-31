//! Which ports a cable can join. The one place that says what a port takes, for the racks,
//! the diagram and imports alike.
//!
//! What is recorded about a port decides first, then its name, then its device. A port that
//! says nothing clear may be joined to anything: a guess never becomes a refusal.
//!
//! There are three answers: it fits, it fits with something in between, and it does not.
//! What goes in between is in [`between`], and what each cable is and how far it reaches is
//! in [`cable`], both with the sources of their facts.

use std::collections::HashMap;

use nexmap_model::{CableKind, Device, DeviceType, Document, Id, Interface, Link, PortRef, RackCable};

use crate::topology::display_name;

pub mod between;
pub mod cable;
mod said;

pub use between::{Answer, Between, Case, Caution, Module, Way, What};
pub use said::{Said, said};

/// What a port takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Connector {
    Power(Power),
    /// An RJ45 jack.
    Rj45,
    /// A cage for a module of the SFP family. The module may be fibre or copper.
    Cage(Cage),
    /// A cage for QSFP and larger modules.
    WideCage(Option<WideSize>),
    /// A fixed fibre connector, such as LC, SC or MPO.
    Fibre(Fibre),
    Coax(Option<CoaxPlug>),
    /// A serial or other console port, by its shape if that is known.
    Console(Option<Serial>),
    Usb,
    /// A port that only stacks switches.
    Stack(Option<StackFamily>),
    /// A telephone socket, RJ11 or RJ12.
    Phone,
    /// A network port that does not say whether it is a jack or a cage. `fast` ones most
    /// likely take a module.
    Network {
        fast: bool,
    },
    Unknown,
}

/// A cage of the SFP family, as far as it is known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Cage {
    pub size: Option<CageSize>,
    /// Fibre Channel, for storage, and not Ethernet.
    pub fc: bool,
    /// There is a copper jack too: a combined port, or a copper module that is named.
    pub jack: bool,
}

/// Cages of the SFP family by what they are made for. They are the same size, and each
/// takes the slower ones too if the device lets it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CageSize {
    Sfp,
    SfpPlus,
    Sfp28,
    Sfp56,
}

impl CageSize {
    pub const ALL: [Self; 4] = [Self::Sfp, Self::SfpPlus, Self::Sfp28, Self::Sfp56];

    pub fn name(self) -> &'static str {
        match self {
            Self::Sfp => "SFP",
            Self::SfpPlus => "SFP+",
            Self::Sfp28 => "SFP28",
            Self::Sfp56 => "SFP56",
        }
    }

    pub fn gbps(self) -> f64 {
        match self {
            Self::Sfp => 1.,
            Self::SfpPlus => 10.,
            Self::Sfp28 => 25.,
            Self::Sfp56 => 50.,
        }
    }
}

/// Cages for modules with four lanes and more.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WideSize {
    QsfpPlus,
    Qsfp28,
    Qsfp56,
    QsfpDd,
    /// Larger than the QSFP family, and takes none of its modules.
    Osfp,
}

impl WideSize {
    pub const ALL: [Self; 5] = [Self::QsfpPlus, Self::Qsfp28, Self::Qsfp56, Self::QsfpDd, Self::Osfp];

    pub fn name(self) -> &'static str {
        match self {
            Self::QsfpPlus => "QSFP+",
            Self::Qsfp28 => "QSFP28",
            Self::Qsfp56 => "QSFP56",
            Self::QsfpDd => "QSFP-DD",
            Self::Osfp => "OSFP",
        }
    }

    pub fn gbps(self) -> f64 {
        match self {
            Self::QsfpPlus => 40.,
            Self::Qsfp28 => 100.,
            Self::Qsfp56 => 200.,
            Self::QsfpDd | Self::Osfp => 400.,
        }
    }
}

/// A fixed fibre port: its connector, and the kind of glass behind it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Fibre {
    pub plug: Option<FibrePlug>,
    pub mode: Option<Mode>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FibrePlug {
    Lc,
    Sc,
    St,
    Fc,
    /// Twelve fibres and more in one connector. MTP is a make of it.
    Mpo,
}

impl FibrePlug {
    pub fn name(self) -> &'static str {
        match self {
            Self::Lc => "LC",
            Self::Sc => "SC",
            Self::St => "ST",
            Self::Fc => "FC",
            Self::Mpo => "MPO",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Single,
    Multi,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Single => "single-mode",
            Self::Multi => "multimode",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CoaxPlug {
    /// Television, satellite and cable modems (DOCSIS). 75 ohm.
    F,
    /// Video and older networks. Most are 75 ohm.
    Bnc,
    /// Aerials. 50 ohm.
    Sma,
    /// Aerials. 50 ohm.
    N,
}

impl CoaxPlug {
    pub fn name(self) -> &'static str {
        match self {
            Self::F => "F",
            Self::Bnc => "BNC",
            Self::Sma => "SMA",
            Self::N => "N",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Serial {
    Rj45,
    Usb,
    Db9,
}

/// Stacking ports that only take the cables of their own family.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StackFamily {
    StackWise,
    StackWise480,
    StackWise320,
    StackWise160,
    StackPower,
    FlexStack,
    SummitStack,
}

impl StackFamily {
    const NAMED: [(&'static str, Self); 7] = [
        ("stackwise480", Self::StackWise480),
        ("stackwise320", Self::StackWise320),
        ("stackwise160", Self::StackWise160),
        ("stackwise", Self::StackWise),
        ("stackpower", Self::StackPower),
        ("flexstack", Self::FlexStack),
        ("summitstack", Self::SummitStack),
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::StackWise => "StackWise",
            Self::StackWise480 => "StackWise-480",
            Self::StackWise320 => "StackWise-320",
            Self::StackWise160 => "StackWise-160",
            Self::StackPower => "StackPower",
            Self::FlexStack => "FlexStack",
            Self::SummitStack => "SummitStack",
        }
    }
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

    /// Whether an outlet of this size can feed an inlet of that one, with a cord that is
    /// sold for it and is not asked to carry more than it can. The ratings are those of
    /// IEC 60320-1: C5 and C7 2.5 A, C13 and C15 10 A, C19 16 A. A cord from a larger outlet
    /// to a smaller inlet is safe, as the inlet draws no more than its own rating. The other
    /// way round, a C20 inlet may draw 16 A from an outlet made for 10 A.
    fn feeds(self, inlet: Self) -> bool {
        match (self, inlet) {
            (Self::Dc, _) | (_, Self::Dc) => self == inlet,
            (Self::Wall, _) => true,
            (Self::C13 | Self::C15, Self::C13 | Self::C15 | Self::C5 | Self::C7) => true,
            (Self::C19, Self::C13 | Self::C15) => true,
            _ => self == inlet,
        }
    }

    /// The most a cord with this connector carries, in amps. `None` where it depends.
    pub fn amps(self) -> Option<f64> {
        match self {
            Self::C5 | Self::C7 => Some(2.5),
            Self::C13 | Self::C15 => Some(10.),
            Self::C19 => Some(16.),
            Self::Wall | Self::Dc => None,
        }
    }

    /// What the cord's own end is called at a connection of this size: the plug that goes
    /// in an outlet is the shape of the inlet, and the other way round.
    pub fn cord_end(self, at: Flow) -> &'static str {
        self.name(if at == Flow::Outlet { Flow::Inlet } else { Flow::Outlet })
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

/// The connectors to choose from, by the words that are recorded with a port, in the groups
/// a list shows them in. Any other words may be typed.
pub const CONNECTORS: [(&str, &[&str]); 8] = [
    (
        "Network",
        &[
            "RJ45",
            "RJ45 PoE",
            "RJ45 PoE+",
            "SFP",
            "SFP+",
            "SFP28",
            "SFP56",
            "QSFP+",
            "QSFP28",
            "QSFP56",
            "QSFP-DD",
            "OSFP",
        ],
    ),
    (
        "Fibre",
        &[
            "LC",
            "LC multimode",
            "LC single-mode",
            "SC multimode",
            "SC single-mode",
            "ST multimode",
            "MPO multimode",
            "MPO single-mode",
        ],
    ),
    ("Storage network", &["16GFC SFP+", "32GFC SFP28"]),
    ("Console", &["Console RJ45", "Console USB", "Console DB9"]),
    (
        "Stacking",
        &[
            "Stacking",
            "StackWise-480",
            "StackWise-320",
            "StackWise-160",
            "StackPower",
            "FlexStack",
            "SummitStack",
        ],
    ),
    (
        "Power",
        &[
            "C14 inlet",
            "C20 inlet",
            "C16 inlet",
            "C6 inlet",
            "C8 inlet",
            "DC inlet",
            "C13 outlet",
            "C19 outlet",
            "Schuko outlet",
            "NEMA outlet",
        ],
    ),
    ("Coax", &["F-type", "BNC", "SMA", "N-type"]),
    ("Other", &["USB", "RJ11"]),
];

/// `16GFC`, `32G FC` or the words in full. A lone `FC` is a fibre connector of that name.
fn is_fibre_channel(lower: &str, words: &[String]) -> bool {
    ["fibre channel", "fiber channel", "fibrechannel", "fiberchannel", "fibre-channel"]
        .iter()
        .any(|w| lower.contains(w))
        || words.iter().any(|w| w.strip_suffix("gfc").is_some_and(|n| n.parse::<u16>().is_ok()))
        || (words.iter().any(|w| w == "fc") && (lower.contains("sfp") || gigabits(lower) >= 4.))
}

fn cage_size(lower: &str) -> Option<CageSize> {
    if lower.contains("sfp56") {
        Some(CageSize::Sfp56)
    } else if lower.contains("sfp28") {
        Some(CageSize::Sfp28)
    } else if ["sfp+", "sfpp", "sfp-plus", "sfp plus", "sfpplus"].iter().any(|w| lower.contains(w)) {
        Some(CageSize::SfpPlus)
    } else {
        // "SFP" alone is said of every size.
        let bare =
            lower.contains("sfp") && (lower.contains("1000base") || (0.1..=2.5).contains(&gigabits(lower)));
        bare.then_some(CageSize::Sfp)
    }
}

fn wide_size(lower: &str) -> Option<WideSize> {
    let has = |all: &[&str]| all.iter().any(|w| lower.contains(w));
    if has(&["osfp"]) {
        Some(WideSize::Osfp)
    } else if has(&["qsfp-dd", "qsfpdd", "qsfp dd", "qsfp56-dd"]) {
        Some(WideSize::QsfpDd)
    } else if has(&["qsfp56"]) {
        Some(WideSize::Qsfp56)
    } else if has(&["qsfp28"]) {
        Some(WideSize::Qsfp28)
    } else if has(&["qsfp+", "qsfpp", "qsfp-plus", "qsfp plus"]) {
        Some(WideSize::QsfpPlus)
    } else {
        None
    }
}

fn wide_of(gbps: f64) -> Option<WideSize> {
    match gbps {
        40. => Some(WideSize::QsfpPlus),
        100. => Some(WideSize::Qsfp28),
        200. => Some(WideSize::Qsfp56),
        _ => None,
    }
}

fn coax_plug(lower: &str, words: &[String]) -> Option<CoaxPlug> {
    let is = |w: &str| words.iter().any(|x| x == w);
    match () {
        _ if is("bnc") => Some(CoaxPlug::Bnc),
        _ if is("sma") => Some(CoaxPlug::Sma),
        _ if is("f") || is("docsis") => Some(CoaxPlug::F),
        _ if is("n") && !lower.contains("n/a") => Some(CoaxPlug::N),
        _ => None,
    }
}

fn fibre_plug(words: &[String]) -> Option<FibrePlug> {
    words.iter().find_map(|w| match stem(w) {
        "lc" => Some(FibrePlug::Lc),
        "sc" => Some(FibrePlug::Sc),
        "st" => Some(FibrePlug::St),
        "fc" => Some(FibrePlug::Fc),
        "mpo" | "mtp" => Some(FibrePlug::Mpo),
        _ => None,
    })
}

/// The kind of glass a text speaks of. Nothing if it speaks of both.
fn mode_in(lower: &str) -> Option<Mode> {
    let words = words(lower);
    let has = |all: &[&str]| words.iter().any(|w| all.contains(&w.as_str()));
    let any = |all: &[&str]| all.iter().any(|w| lower.contains(w));
    let single = has(&["sm", "smf", "os1", "os2", "singlemode", "gpon", "pon"])
        || any(&["single mode", "single-mode", "base-l", "base-er", "base-zr", "base-dr", "base-fr"]);
    let multi = has(&["mm", "mmf", "om1", "om2", "om3", "om4", "om5", "multimode"])
        || any(&["multi mode", "multi-mode", "base-s"]);
    match (single, multi) {
        (true, false) => Some(Mode::Single),
        (false, true) => Some(Mode::Multi),
        _ => None,
    }
}

/// What a recorded kind of connector is, such as `RJ45`, `SFP+` or `IEC C14`.
fn by_kind(kind: &str, is_source: bool) -> Option<Connector> {
    let lower = kind.to_lowercase();
    let words = words(&lower);
    let any = |parts: &[&str]| parts.iter().any(|p| lower.contains(p));
    let word = |wanted: &[&str]| words.iter().any(|w| wanted.contains(&stem(w)));
    if any(&["stack"]) || lower.contains("vcp") {
        let plain: String = lower.chars().filter(char::is_ascii_alphanumeric).collect();
        let family = StackFamily::NAMED.iter().find(|(name, _)| plain.contains(name));
        return Some(Connector::Stack(family.map(|(_, family)| *family)));
    }
    if any(&["qsfp", "osfp", "cfp"]) {
        return Some(Connector::WideCage(wide_size(&lower)));
    }
    let copper = || any(&["rj45", "rj-45", "copper", "base-t", "baset"]);
    if any(&["sfp", "xfp", "gbic"]) || is_fibre_channel(&lower, &words) {
        let cage = Cage { size: cage_size(&lower), fc: is_fibre_channel(&lower, &words), jack: copper() };
        return Some(Connector::Cage(cage));
    }
    let serial =
        || word(&["console", "serial", "rs", "db"]) || any(&["rs232", "rs-232", "rs485", "db-9", "db9"]);
    if serial() {
        let shape = match () {
            _ if any(&["rj45", "rj-45"]) => Some(Serial::Rj45),
            _ if word(&["usb"]) => Some(Serial::Usb),
            _ if any(&["db9", "db-9", "de9", "de-9"]) => Some(Serial::Db9),
            _ => None,
        };
        return Some(Connector::Console(shape));
    }
    if copper() || any(&["8p8c", "twisted", "keystone", "cat5", "cat6", "cat7", "cat8"]) || word(&["cat"]) {
        return Some(Connector::Rj45);
    }
    if any(&["rj11", "rj-11", "rj12", "rj-12", "6p2c", "6p4c"]) {
        return Some(Connector::Phone);
    }
    if word(&["bnc", "coax", "coaxial", "sma", "docsis"])
        || matches!(lower.trim(), "f" | "n")
        || any(&["f-type", "n-type", "f type", "n type", "f-connector"])
    {
        return Some(Connector::Coax(coax_plug(&lower, &words)));
    }
    if word(&["usb"]) {
        return Some(Connector::Usb);
    }
    if word(&["dac", "aoc"]) {
        return Some(Connector::Cage(Cage::default()));
    }
    if any(&["fibre", "fiber", "optic", "simplex", "base-s", "base-l"])
        || word(&["lc", "sc", "st", "fc", "mpo", "mtp", "pon", "gpon"])
        || mode_in(&lower).is_some() && word(&["sm", "mm", "om", "os", "mode", "singlemode", "multimode"])
    {
        return Some(Connector::Fibre(Fibre { plug: fibre_plug(&words), mode: mode_in(&lower) }));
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

/// What a cable has to fit at a port: the module that is in it, or the port itself.
pub fn connector(device: &Device, port: &Interface) -> Connector {
    let bare = bare_connector(device, port);
    match port.module.as_deref().filter(|m| !m.trim().is_empty()) {
        // A module that is in a port that takes none is a slip, and the port decides.
        Some(module)
            if matches!(
                bare,
                Connector::Cage(_) | Connector::WideCage(_) | Connector::Network { .. } | Connector::Unknown
            ) =>
        {
            between::in_port(module).unwrap_or(bare)
        }
        _ => bare,
    }
}

/// The speed a port says it has, in Gb/s, or the one its connector is made for.
pub fn gbps(device: &Device, port: &Interface) -> Option<f64> {
    let megabits = |text: &str| {
        let lower = text.to_lowercase();
        let at = lower.find('m')?;
        let digits = lower[..at].trim_end();
        let start = digits.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.').len();
        digits[start..].parse::<f64>().ok().map(|m| m / 1000.)
    };
    let said = port.speed.as_deref().unwrap_or_default();
    let said = Some(gigabits(said)).filter(|g| *g > 0.).or_else(|| megabits(said)).filter(|g| *g > 0.);
    said.or_else(|| Some(gigabits(port.kind.as_deref()?)).filter(|g| *g > 0.)).or_else(
        || match bare_connector(device, port) {
            Connector::Cage(cage) => cage.size.map(CageSize::gbps),
            Connector::WideCage(size) => size.map(WideSize::gbps),
            _ => None,
        },
    )
}

/// What a port is in itself, whatever is plugged into it.
pub fn bare_connector(device: &Device, port: &Interface) -> Connector {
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
    if let Some(mut found) = recorded {
        let said = port.speed.as_deref().map_or(0., gigabits).max(gigabits(kind));
        match &mut found {
            Connector::WideCage(size) if size.is_none() => *size = wide_of(said),
            Connector::Cage(cage) if cage.size.is_none() && kind.to_lowercase().contains("sfp") => {
                cage.size = CageSize::ALL.into_iter().find(|s| s.gbps() == said);
            }
            _ => {}
        }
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
        return Connector::Coax(coax_plug(&name, &tokens));
    }
    if word(&["usb"]) {
        return Connector::Usb;
    }
    if word(&["console", "con", "tty", "serial"]) || starts(&["console"]) {
        return Connector::Console(None);
    }
    if word(&["stack", "stacking", "stackwise"]) || name.starts_with("vcp") {
        return Connector::Stack(None);
    }
    if word(&["phone", "tel", "fxs", "fxo"]) || starts(&["rj11"]) {
        return Connector::Phone;
    }
    if is_panel {
        let copper =
            device.look.as_deref().is_some_and(|look| look.starts_with("copper-") || look == "punch-down");
        return match () {
            _ if matches!(prefix, "lc" | "sc" | "st" | "mpo" | "mtp") || word(&["fibre", "fiber"]) => {
                Connector::Fibre(Fibre { plug: fibre_plug(&tokens), mode: mode_in(&name) })
            }
            _ if starts(&["rj"]) || copper => Connector::Rj45,
            _ if device.look.as_deref() == Some("fibre") => Connector::Fibre(Fibre::default()),
            _ => Connector::Network { fast: false },
        };
    }
    let channel = device.device_type == DeviceType::OpticalMux && matches!(prefix, "ch" | "line" | "client");
    if numbered && (channel || matches!(prefix, "pon" | "gpon" | "och" | "lc" | "sc" | "mpo")) {
        let mode = matches!(prefix, "pon" | "gpon" | "och").then_some(Mode::Single);
        return Connector::Fibre(Fibre { plug: fibre_plug(&tokens), mode });
    }
    let wide = numbered
        && (matches!(prefix, "fo" | "hu") || starts(&["forty", "hundred", "fourhundred", "qsfp"]))
        || name.starts_with("et-");
    if wide || speed >= 40. {
        let size = wide_size(&name).or_else(|| wide_of(speed));
        return Connector::WideCage(size);
    }
    if numbered && matches!(prefix, "sfp") || word(&["sfp", "xfp"]) || (numbered && prefix == "fc") {
        let fc = numbered && prefix == "fc";
        let size = cage_size(&name).or_else(|| CageSize::ALL.into_iter().find(|s| s.gbps() == speed));
        return Connector::Cage(Cage { size: size.filter(|_| !fc), fc, jack: false });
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

/// Whether two ports can be joined, with something in between where that takes it. In
/// short, whether nothing says that they cannot.
pub fn fits(a: Connector, b: Connector) -> bool {
    !matches!(between::rule(a, b), between::Rule::Never)
}

/// Whether one plain cable joins the two.
pub fn fits_directly(a: Connector, b: Connector) -> bool {
    match between::rule(a, b) {
        between::Rule::Fits => true,
        between::Rule::Between(case) => !case.is_needed(),
        between::Rule::Never => false,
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

/// How a port is called in a sentence.
pub(crate) fn port_words(device: &Device, port: &Interface) -> String {
    match port.name.trim() {
        "" => format!("A port of {}", display_name(device)),
        // A bare number says little without its device.
        name if name.bytes().all(|b| b.is_ascii_digit()) => format!("{} port {name}", display_name(device)),
        name => name.to_owned(),
    }
}

/// How two ports are called in one sentence. Those of the same name have their devices too.
pub(crate) fn both_words(a: (&Device, &Interface), b: (&Device, &Interface)) -> [String; 2] {
    let words = [a, b].map(|(device, port)| port_words(device, port));
    if words[0] != words[1] {
        return words;
    }
    [a, b].map(|(device, port)| format!("{} of {}", port_words(device, port), display_name(device)))
}

/// Whether these two ports can be joined, and if not, why. Something may have to go in
/// between: [`answer`] says what.
pub fn check(a: (&Device, &Interface), b: (&Device, &Interface)) -> Result<(), Misfit> {
    let kinds = [a, b].map(|(device, port)| connector(device, port));
    if fits(kinds[0], kinds[1]) {
        return Ok(());
    }
    let [first, second] = both_words(a, b);
    Err(Misfit { ends: [(first, kinds[0]), (second, kinds[1])] })
}

/// How many cables one port takes: the legs of a breakout cable share the port of its
/// large plug.
pub fn legs_of(connector: Connector) -> usize {
    match connector {
        Connector::WideCage(_) => 4,
        // Twelve fibres are six pairs.
        Connector::Fibre(fibre) if fibre.plug == Some(FibrePlug::Mpo) => 6,
        _ => 1,
    }
}

/// Which ports have a cable in, for adding many at once without looking through them all
/// for each.
#[derive(Debug, Default)]
pub struct Plugged(HashMap<PortRef, (usize, bool)>);

impl Plugged {
    pub fn new(document: &Document) -> Self {
        let mut plugged = Self::default();
        for cable in document.rack_cables.iter() {
            plugged.add(document, cable);
        }
        plugged
    }

    pub fn add(&mut self, document: &Document, cable: &RackCable) {
        let port = |at: &PortRef| {
            let device = document.devices.get(at.device_id.as_str())?;
            Some((device, device.interface(at.iface_id.as_str())?))
        };
        let leg = port(&cable.a_end).zip(port(&cable.b_end)).is_some_and(|(a, b)| {
            cable::Facts::new(a, b, cable.kind.as_ref(), cable.length_ft).family() == cable::Family::Breakout
        });
        for end in [&cable.a_end, &cable.b_end] {
            let (count, legs) = self.0.entry(end.clone()).or_insert((0, true));
            *count += 1;
            *legs &= leg;
        }
    }

    /// Whether one more cable from `end` to `far` has room at `end`.
    pub fn has_room(&self, document: &Document, end: &PortRef, far: &PortRef) -> bool {
        let Some(&(count, legs)) = self.0.get(end) else { return true };
        let device = document.devices.get(end.device_id.as_str());
        let port = device.and_then(|d| Some((d, d.interface(end.iface_id.as_str())?)));
        legs && port.is_some_and(|(device, port)| count < legs_of(connector(device, port)))
            && matches!(
                answer_ports(document, end, far),
                Answer::Between(b) if matches!(b.case, Case::WideCage | Case::FanOut)
            )
    }
}

/// The whole answer for two ports.
pub fn answer(a: (&Device, &Interface), b: (&Device, &Interface)) -> Answer {
    match check(a, b) {
        Err(misfit) => Answer::No(misfit),
        Ok(()) => between::answer(a, b),
    }
}

/// What two joined ports lack in between, if they lack something. `kind` is what somebody
/// said the cable is.
pub fn needs_between(
    a: (&Device, &Interface),
    b: (&Device, &Interface),
    kind: Option<&CableKind>,
) -> Option<Between> {
    // Most pairs are told by their connectors alone.
    let case = match between::rule(connector(a.0, a.1), connector(b.0, b.1)) {
        between::Rule::Between(case) => case,
        _ => return None,
    };
    if !case.is_needed() {
        return None;
    }
    match between::answer(a, b) {
        Answer::Between(between) if !between.is_settled(kind) => Some(between),
        _ => None,
    }
}

/// [`answer`] for two ports of a design. One that is gone fits anything here.
pub fn answer_ports(document: &Document, a: &PortRef, b: &PortRef) -> Answer {
    let port = |at: &PortRef| {
        let device = document.devices.get(at.device_id.as_str())?;
        Some((device, device.interface(at.iface_id.as_str())?))
    };
    match (port(a), port(b)) {
        (Some(a), Some(b)) => answer(a, b),
        _ => Answer::Fits(None),
    }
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

/// [`needs_between`] for the two ports a link names.
pub fn link_between(document: &Document, link: &Link) -> Option<Between> {
    let find = |id: &Id| document.devices.get(id.as_str());
    let (a, b) = link_ends(find, link)?;
    // A link has no kind of cable to say, so leaving it settles a question about the cable.
    needs_between((a.0, &a.1), (b.0, &b.1), None)
        .filter(|b| link.as_is != Some(true) || !b.is_settled(Some(&CableKind::Breakout)))
}

/// Whether a link is a stacking cable, which makes one switch of two.
pub fn is_stack_link(document: &Document, link: &Link) -> bool {
    link_ends(|id| document.devices.get(id.as_str()), link)
        .is_some_and(|(a, b)| [a, b].iter().any(|(d, p)| matches!(bare_connector(d, p), Connector::Stack(_))))
}

/// The kind of cable a link is: what somebody said of the patch cable between the same two
/// ports, else what the type of the link says, else what the ports take.
pub fn link_kind(document: &Document, link: &Link, cable: Option<&RackCable>) -> Option<CableKind> {
    let said = cable.and_then(|c| c.kind.clone());
    let length = cable.and_then(|c| c.length_ft).map(|feet| feet * cable::FOOT);
    let between = || {
        let (a, b) = link_ends(|id| document.devices.get(id.as_str()), link)?;
        cable::kind_between((a.0, &a.1), (b.0, &b.1), length)
    };
    said.or_else(|| link.link_type.as_deref().and_then(cable::parse)).or_else(between)
}

/// [`check_link`] for devices that are not all in a design yet.
pub fn check_link_among<'a>(find: impl Fn(&Id) -> Option<&'a Device>, link: &Link) -> Result<(), Misfit> {
    link_ends(find, link).map_or(Ok(()), |(a, b)| check((a.0, &a.1), (b.0, &b.1)))
}

/// A device with one of its ports, or with one that is only named.
type LinkEnd<'a> = (&'a Device, Interface);

/// The two ports a link names, where it names both.
fn link_ends<'a>(
    find: impl Fn(&Id) -> Option<&'a Device>,
    link: &Link,
) -> Option<(LinkEnd<'a>, LinkEnd<'a>)> {
    let names = |id: &Option<Id>, typed: &Option<String>| {
        id.is_some() || typed.as_deref().is_some_and(|t| !t.trim().is_empty())
    };
    // Most links name no port, or only one.
    if !names(&link.source_iface_id, &link.source_interface)
        || !names(&link.target_iface_id, &link.target_interface)
    {
        return None;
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
    a.zip(b)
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
    /// Consoles, USB and stacking: for running a device, and not for traffic.
    pub fn is_service(self) -> bool {
        matches!(self, Self::Console(_) | Self::Usb | Self::Stack(_))
    }

    pub fn is_power(self) -> bool {
        matches!(self, Self::Power(_))
    }

    /// "a power inlet", "an RJ45 port".
    pub fn described(self) -> String {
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
            Self::Cage(cage) => return format!("{} port", cage.words()),
            Self::WideCage(Some(size)) => {
                let article = if size == WideSize::Osfp { "an" } else { "a" };
                return format!("{article} {} port", size.name());
            }
            Self::WideCage(None) => "a port for a QSFP module",
            Self::Fibre(Fibre { plug, mode }) => {
                let mode = mode.map(|m| format!("{} ", m.name())).unwrap_or_default();
                let plug = plug.map(|p| format!("{} ", p.name())).unwrap_or_default();
                let article = if mode.is_empty() && !plug.is_empty() { "an" } else { "a" };
                return format!("{article} {mode}{plug}fibre port");
            }
            Self::Coax(Some(plug)) => {
                let article = if plug == CoaxPlug::Bnc { "a" } else { "an" };
                return format!("{article} {} coax port", plug.name());
            }
            Self::Coax(None) => "a coax port",
            Self::Console(_) => "a console port",
            Self::Usb => "a USB port",
            Self::Stack(Some(family)) => return format!("a {} stacking port", family.name()),
            Self::Stack(None) => "a stacking port",
            Self::Phone => "a telephone port",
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
            Self::Cage(_) => "another port for a module, or a fibre or RJ45 port",
            Self::WideCage(_) => "a fibre port, or one that takes a module",
            Self::Fibre(_) => "a fibre port, or one that takes a module",
            Self::Coax(_) => "another coax port of the same kind",
            Self::Console(_) => "a serial, USB or RJ45 port",
            Self::Usb => "a USB or console port",
            Self::Stack(Some(family)) => return format!("another {} port", family.name()),
            Self::Stack(None) => "a stacking port of the same kind",
            Self::Phone => "a telephone port, or a patch panel",
            Self::Network { .. } | Self::Unknown => "a network port",
        };
        text.to_owned()
    }
}

impl Cage {
    /// "an SFP+", "a port for an SFP module" without the noun.
    fn words(self) -> String {
        let name = self.size.map_or("SFP", CageSize::name);
        if self.fc { format!("a Fibre Channel {name}") } else { format!("an {name}") }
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
                // The one mistake that starts fires.
                _ if [(p, q), (q, p)].iter().any(|(out, into)| {
                    into.size == Some(PowerSize::C19)
                        && into.flow == Some(Flow::Inlet)
                        && out.size.and_then(PowerSize::amps).is_some_and(|amps| amps < 16.)
                }) =>
                {
                    let ((inlet, _), (outlet, power)) =
                        if p.flow == Some(Flow::Inlet) { ((a, p), (b, q)) } else { ((b, q), (a, p)) };
                    let size = power.size.unwrap_or(PowerSize::C13);
                    write!(
                        f,
                        "{inlet} is a C20 inlet and may draw 16 A. {outlet} is a {} outlet, made for {} A. \
                         Join {inlet} to a C19 outlet.",
                        size.name(Flow::Outlet),
                        size.amps().unwrap_or(10.)
                    )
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
            (Connector::Stack(_), Connector::Stack(_)) => write!(
                f,
                "{a} is {is} and {b} is {}. Stacking cables only fit their own family. {a} takes {wants}.",
                y.described()
            ),
            (Connector::Fibre(p), Connector::Fibre(_)) => {
                let mode = p.mode.map_or("the same", Mode::name);
                write!(
                    f,
                    "{a} is {is} and {b} is {}. Light does not pass between the two kinds of glass. Join {a} to a {mode} port.",
                    y.described()
                )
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
