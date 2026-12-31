//! What goes in between two ports that one plain cable does not join: modules, converters,
//! breakout cables and adapters. The desktop and the web app both follow this table.
//!
//! | Ports | Answer | What is offered, best first |
//! | --- | --- | --- |
//! | SFP cage and RJ45 | between | copper module; media converter |
//! | Fibre Channel cage and RJ45 | no | it takes light, and speaks another language |
//! | RJ45 and fixed fibre | between | media converter |
//! | RJ45 and MPO, QSFP | no | nothing small does it |
//! | cage and cage, QSFP and QSFP | fits, with a choice | direct-attach cable; active optical cable; two modules and fibre |
//! | cage and fixed fibre | fits, with a choice | the module for that glass |
//! | QSFP and SFP | between | breakout cable, one to four; adapter |
//! | single-mode and multimode fibre | between, but no for MPO | mode converter only |
//! | MPO and LC, SC, ST or FC | between | fan-out cord |
//! | BNC and F, SMA and N, BNC and SMA or N | between | a lead with both ends |
//! | F and SMA or N | no | 75 ohm and 50 ohm do not mix |
//! | LC and SC and so on, in one kind of glass | fits | a patch cord with both ends |
//! | C19 outlet and C14 inlet, C13 outlet and C16, C6 or C8 inlet | fits | a cord with both ends |
//! | C13 outlet and C20 inlet | no | 16 A on a 10 A cord is not safe |
//! | console and network RJ45 | fits, with a warning | it is no network port |
//! | telephone and network RJ45 | fits, with a warning | the same |
//! | passive PoE and a port that does not say so | fits, with a warning | its power is always on |
//! | Fibre Channel and Ethernet cage | fits, with a warning | the two do not speak |
//! | stacking ports of two families | no | each family has its own cable |
//!
//! A module that is recorded in a port decides what fits there from then on. What is not
//! known fits: a guess never becomes a refusal, and never a question either.
//!
//! Sources, each opened in December 2026. The lengths of cables are in `cable.rs`.
//! - Copper modules: Cisco data sheet c78-455693, SFP-10G-T-X: 10G over Cat 6A up to 30 m at
//!   2.5 W, and 100M and 1G up to 100 m.
//! - Single-mode modules: 1000BASE-LX 5 km: Extreme Networks, "Cable Distances and Types".
//!   10GBASE-LR 10 km: Cisco c78-455693. 25G and 40G, and 16G and 32G Fibre Channel, 10 km:
//!   "Fibre Channel Connectivity", Fibre Channel Industry Association, April 2016. 50G 10 km:
//!   Cisco data sheet of 50GBASE SFP56 modules. 100GBASE-LR4 10 km: Cisco c78-736282.
//!   200GBASE-FR4 2 km: Cisco data sheet of 200G QSFP56 modules. 400GBASE-DR4 500 m and
//!   400GBASE-FR4 2 km: Cisco c78-743172.
//! - Breakout: a QSFP port as four: Juniper, "MX204 Hardware Guide".
//! - Power: a C13 is made for 10 A and a C19 for 16 A by IEC: the table in Wikipedia's "IEC
//!   60320". The names of coax plugs are those in common use.

use nexmap_model::{CableKind, Device, DeviceType, Interface, PortRef};

use super::{
    Cage, CageSize, CoaxPlug, Connector, Fibre, FibrePlug, Misfit, Mode, StackFamily, WideSize,
    bare_connector, both_words, cable, connector, gbps, size_fits,
};

/// What two connectors are to each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rule {
    Fits,
    Between(Case),
    Never,
}

/// The pairs that take something in between.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Case {
    CageJack,
    JackFibre,
    CageCage,
    CageFibre,
    WideCage,
    FibreModes,
    FanOut,
    CoaxPlugs,
}

impl Case {
    pub const ALL: [Self; 8] = [
        Self::CageJack,
        Self::JackFibre,
        Self::CageCage,
        Self::CageFibre,
        Self::WideCage,
        Self::FibreModes,
        Self::FanOut,
        Self::CoaxPlugs,
    ];

    /// The word files keep.
    pub fn key(self) -> &'static str {
        match self {
            Self::CageJack => "cage-jack",
            Self::JackFibre => "jack-fibre",
            Self::CageCage => "cage-cage",
            Self::CageFibre => "cage-fibre",
            Self::WideCage => "wide-cage",
            Self::FibreModes => "fibre-modes",
            Self::FanOut => "fan-out",
            Self::CoaxPlugs => "coax-plugs",
        }
    }

    pub fn of(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|case| case.key() == key)
    }

    /// Whether a cable alone would be wrong. For the others the cable is right, and there
    /// is only a choice of what kind it is.
    pub fn is_needed(self) -> bool {
        !matches!(self, Self::CageCage | Self::CageFibre)
    }

    /// Whether saying what the cable is settles it, as nothing goes in a port.
    fn is_cable(self) -> bool {
        matches!(self, Self::WideCage | Self::FanOut | Self::CoaxPlugs)
    }

    /// "An SFP cage and an RJ45 jack", for the list of answers that are remembered.
    pub fn label(self) -> &'static str {
        match self {
            Self::CageJack => "An SFP port and an RJ45 port",
            Self::JackFibre => "An RJ45 port and a fibre port",
            Self::CageCage => "Two ports for modules",
            Self::CageFibre => "A port for a module and a fibre port",
            Self::WideCage => "A QSFP port and an SFP port",
            Self::FibreModes => "Single-mode and multimode fibre",
            Self::FanOut => "An MPO port and a port for one pair of fibres",
            Self::CoaxPlugs => "Two kinds of coax port",
        }
    }
}

/// Something to know about two ports that do fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Caution {
    Console,
    Phone,
    FibreChannel,
    PassivePoe,
}

impl std::fmt::Display for Caution {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Console => {
                "The plug fits, but one of the two is a console port, for setting up a device. No network goes through it."
            }
            Self::Phone => {
                "The plug fits, but one of the two is a telephone port. No network goes through it, and a ringing line can harm a network port."
            }
            Self::PassivePoe => {
                "The plug fits, but one of the two gives passive PoE: its power is always on, and can harm a port that is not made for it."
            }
            Self::FibreChannel => {
                "The plug fits, but one of the two is a Fibre Channel port and the other is not said to be. Fibre Channel and Ethernet do not speak to each other."
            }
        })
    }
}

/// What there is to say about joining two ports.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// One cable joins them.
    Fits(Option<Caution>),
    Between(Between),
    No(Misfit),
}

/// Two ports that take something in between, and what that can be.
#[derive(Clone, Debug, PartialEq)]
pub struct Between {
    pub case: Case,
    /// What each port is called, and what a cable has to fit there.
    pub ends: [(String, Connector); 2],
    /// Best first.
    pub ways: Vec<Way>,
}

/// One way to join them.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    /// The word that files keep for an answer that is remembered.
    pub key: &'static str,
    pub title: String,
    /// One line: what it means, and its limits.
    pub says: String,
    pub what: What,
    /// The longest run it is made for, in metres.
    pub reach_m: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// Modules in the ports, by their order, and the cable where its ends do not tell.
    Cable { modules: [Option<&'static Module>; 2], kind: Option<CableKind> },
    /// A small device with a port for each side. The modules go in the ports it is cabled to.
    Converter { ports: [ConverterPort; 2], modules: [Option<&'static Module>; 2] },
    /// Another free port of one of the two devices that fits as it is. `end` is which.
    Port { end: usize, port: PortRef },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConverterPort {
    pub name: &'static str,
    pub kind: &'static str,
    pub speed: &'static str,
}

/// A module that goes in a cage.
#[derive(Debug, PartialEq)]
pub struct Module {
    /// The word that files keep.
    pub key: &'static str,
    pub name: &'static str,
    pub body: Body,
    /// What a cable then has to fit.
    pub gives: Connector,
    pub gbps: f64,
    /// Over single-mode fibre, in metres. For other cables, [`cable::reach_m`] knows.
    single_m: f64,
}

/// The cage a module is made for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    Small(CageSize),
    Wide(WideSize),
}

impl Body {
    pub fn name(self) -> &'static str {
        match self {
            Self::Small(size) => size.name(),
            Self::Wide(size) => size.name(),
        }
    }
}

const fn lc(mode: Mode) -> Connector {
    Connector::Fibre(Fibre { plug: Some(FibrePlug::Lc), mode: Some(mode) })
}
const fn mpo(mode: Mode) -> Connector {
    Connector::Fibre(Fibre { plug: Some(FibrePlug::Mpo), mode: Some(mode) })
}
const fn module(
    key: &'static str,
    name: &'static str,
    body: Body,
    gives: Connector,
    gbps: f64,
    single_m: f64,
) -> Module {
    Module { key, name, body, gives, gbps, single_m }
}

/// The modules people use to join two devices. Each is a kind and no maker's product.
pub static MODULES: [Module; 26] = {
    use Body::*;
    use CageSize::*;
    use Mode::*;
    use WideSize::*;
    const CAGE: Connector = Connector::Cage(Cage { size: None, fc: false, jack: false });
    [
        module("1000base-t", "SFP copper module, 1G (1000BASE-T)", Small(Sfp), Connector::Rj45, 1., 0.),
        module("10gbase-t", "SFP+ copper module, 10G (10GBASE-T)", Small(SfpPlus), Connector::Rj45, 10., 0.),
        module("1000base-sx", "SFP module, 1G short range (1000BASE-SX)", Small(Sfp), lc(Multi), 1., 0.),
        module("1000base-lx", "SFP module, 1G long range (1000BASE-LX)", Small(Sfp), lc(Single), 1., 5_000.),
        module("10gbase-sr", "SFP+ module, 10G short range (10GBASE-SR)", Small(SfpPlus), lc(Multi), 10., 0.),
        module(
            "10gbase-lr",
            "SFP+ module, 10G long range (10GBASE-LR)",
            Small(SfpPlus),
            lc(Single),
            10.,
            10_000.,
        ),
        module("25gbase-sr", "SFP28 module, 25G short range (25GBASE-SR)", Small(Sfp28), lc(Multi), 25., 0.),
        module(
            "25gbase-lr",
            "SFP28 module, 25G long range (25GBASE-LR)",
            Small(Sfp28),
            lc(Single),
            25.,
            10_000.,
        ),
        module("50gbase-sr", "SFP56 module, 50G short range (50GBASE-SR)", Small(Sfp56), lc(Multi), 50., 0.),
        module(
            "50gbase-lr",
            "SFP56 module, 50G long range (50GBASE-LR)",
            Small(Sfp56),
            lc(Single),
            50.,
            10_000.,
        ),
        module(
            "40gbase-sr4",
            "QSFP+ module, 40G short range (40GBASE-SR4)",
            Wide(QsfpPlus),
            mpo(Multi),
            40.,
            0.,
        ),
        module(
            "40gbase-lr4",
            "QSFP+ module, 40G long range (40GBASE-LR4)",
            Wide(QsfpPlus),
            lc(Single),
            40.,
            10_000.,
        ),
        module(
            "100gbase-sr4",
            "QSFP28 module, 100G short range (100GBASE-SR4)",
            Wide(Qsfp28),
            mpo(Multi),
            100.,
            0.,
        ),
        module(
            "100gbase-lr4",
            "QSFP28 module, 100G long range (100GBASE-LR4)",
            Wide(Qsfp28),
            lc(Single),
            100.,
            10_000.,
        ),
        module(
            "200gbase-sr4",
            "QSFP56 module, 200G short range (200GBASE-SR4)",
            Wide(Qsfp56),
            mpo(Multi),
            200.,
            0.,
        ),
        module(
            "200gbase-fr4",
            "QSFP56 module, 200G long range (200GBASE-FR4)",
            Wide(Qsfp56),
            lc(Single),
            200.,
            2_000.,
        ),
        module(
            "400gbase-sr8",
            "QSFP-DD module, 400G short range (400GBASE-SR8)",
            Wide(QsfpDd),
            mpo(Multi),
            400.,
            0.,
        ),
        module(
            "400gbase-dr4",
            "QSFP-DD module, 400G to 500 m (400GBASE-DR4)",
            Wide(QsfpDd),
            mpo(Single),
            400.,
            500.,
        ),
        module(
            "400gbase-fr4",
            "QSFP-DD module, 400G long range (400GBASE-FR4)",
            Wide(QsfpDd),
            lc(Single),
            400.,
            2_000.,
        ),
        module(
            "400gbase-sr8-osfp",
            "OSFP module, 400G short range (400GBASE-SR8)",
            Wide(Osfp),
            mpo(Multi),
            400.,
            0.,
        ),
        module(
            "400gbase-fr4-osfp",
            "OSFP module, 400G long range (400GBASE-FR4)",
            Wide(Osfp),
            lc(Single),
            400.,
            2_000.,
        ),
        module("16gfc-sw", "SFP+ module, 16G Fibre Channel, short wave", Small(SfpPlus), lc(Multi), 16., 0.),
        module(
            "16gfc-lw",
            "SFP+ module, 16G Fibre Channel, long wave",
            Small(SfpPlus),
            lc(Single),
            16.,
            10_000.,
        ),
        module("32gfc-sw", "SFP28 module, 32G Fibre Channel, short wave", Small(Sfp28), lc(Multi), 32., 0.),
        module(
            "32gfc-lw",
            "SFP28 module, 32G Fibre Channel, long wave",
            Small(Sfp28),
            lc(Single),
            32.,
            10_000.,
        ),
        module("qsfp-sfp-adapter", "QSFP to SFP adapter", Wide(QsfpPlus), CAGE, 25., 0.),
    ]
};

impl Module {
    /// The module a word in a file or a list names, by its key, its name or its standard.
    pub fn find(text: &str) -> Option<&'static Self> {
        let plain = |text: &str| -> String {
            text.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
        };
        let wanted = plain(text);
        MODULES.iter().find(|m| plain(m.key) == wanted || plain(m.name) == wanted)
    }

    /// The most it can reach over a kind of cable, in metres.
    pub fn reach_m(&self, over: &CableKind) -> Option<f64> {
        match over {
            CableKind::Os2 => Some(self.single_m).filter(|m| *m > 0.),
            // Over any copper: the module, and not the cable, is the limit.
            CableKind::Cat6a | CableKind::Cat8 if self.key == "10gbase-t" => Some(30.),
            other => cable::reach_m(other, Some(self.gbps)),
        }
    }

    pub fn is_fc(&self) -> bool {
        self.key.contains("gfc")
    }

    /// Those that go in a port of a device, the ones made for it first.
    pub fn for_port(device: &Device, port: &Interface) -> Vec<&'static Self> {
        let bare = bare_connector(device, port);
        let mut found: Vec<(bool, &Self)> = MODULES
            .iter()
            .filter(|m| m.goes_in(bare))
            .map(|m| {
                let own = match (m.body, bare) {
                    (Body::Small(a), Connector::Cage(Cage { size: Some(b), .. })) => a == b,
                    (Body::Wide(a), Connector::WideCage(Some(b))) => a == b,
                    _ => true,
                };
                (own, m)
            })
            .collect();
        found.sort_by_key(|(own, _)| !own);
        found.into_iter().map(|(_, m)| m).collect()
    }

    /// Whether it goes in a cage and can work there.
    pub fn goes_in(&self, cage: Connector) -> bool {
        match (self.body, cage) {
            (Body::Small(own), Connector::Cage(cage)) => {
                cage.fc == self.is_fc() && cage.size.is_none_or(|size| own <= size)
            }
            (Body::Wide(WideSize::Osfp), Connector::WideCage(size)) => {
                size.is_none_or(|size| size == WideSize::Osfp)
            }
            (Body::Wide(own), Connector::WideCage(size)) => {
                size.is_none_or(|size| size != WideSize::Osfp && own <= size)
            }
            _ => false,
        }
    }
}

/// What a port takes once a module is in it. `None` if the words name nothing we know.
pub(super) fn in_port(text: &str) -> Option<Connector> {
    if let Some(module) = Module::find(text) {
        return Some(module.gives);
    }
    // One from elsewhere, such as "SFP-10G-SR".
    let lower = text.to_lowercase();
    let words = super::words(&lower);
    let has = |all: &[&str]| words.iter().any(|w| all.contains(&w.as_str()));
    if lower.contains("base-t") || lower.contains("rj45") || has(&["t", "tx", "copper"]) {
        return Some(Connector::Rj45);
    }
    if has(&["sr4", "sr8", "sr10", "psm4", "dr4"]) {
        let single = has(&["psm4", "dr4"]);
        return Some(mpo(if single { Mode::Single } else { Mode::Multi }));
    }
    if has(&["sr", "sx", "srl", "sw", "swl"]) {
        return Some(lc(Mode::Multi));
    }
    has(&["lr", "lx", "lh", "er", "zr", "lw", "lwl", "lr4", "er4", "fr4", "cwdm4", "bx", "bidi"])
        .then_some(lc(Mode::Single))
}

/// The table at the top of this file.
pub fn rule(a: Connector, b: Connector) -> Rule {
    use Connector::*;
    let yes = |fits: bool| if fits { Rule::Fits } else { Rule::Never };
    match (a, b) {
        (Unknown, _) | (_, Unknown) => Rule::Fits,
        (Power(a), Power(b)) => {
            use super::Flow;
            yes(match (a.flow, b.flow) {
                (Some(Flow::Outlet), Some(Flow::Outlet)) | (Some(Flow::Inlet), Some(Flow::Inlet)) => false,
                (Some(Flow::Inlet), _) | (_, Some(Flow::Outlet)) => size_fits(b.size, a.size),
                _ => size_fits(a.size, b.size),
            })
        }
        (Power(_), _) | (_, Power(_)) => Rule::Never,
        // Not known to be a jack, so not known not to be a coax one.
        (Network { .. }, _) | (_, Network { .. }) => Rule::Fits,
        (Stack(a), Stack(b)) => yes(match (a, b) {
            (Some(a), Some(b)) => a == b || wise(a) && wise(b) && [a, b].contains(&StackFamily::StackWise),
            _ => true,
        }),
        // Many switches stack over ordinary ports.
        (Stack(None), _) | (_, Stack(None)) => Rule::Fits,
        (Stack(_), _) | (_, Stack(_)) => Rule::Never,
        (Coax(a), Coax(b)) => {
            use CoaxPlug::*;
            match (a, b) {
                (Some(F), Some(Sma | N)) | (Some(Sma | N), Some(F)) => Rule::Never,
                (Some(a), Some(b)) if a != b => Rule::Between(Case::CoaxPlugs),
                _ => Rule::Fits,
            }
        }
        (Coax(_), _) | (_, Coax(_)) => Rule::Never,
        (Console(_) | Usb, _) | (_, Console(_) | Usb) => {
            let serial = |c| matches!(c, Console(_) | Usb | Rj45);
            yes(serial(a) && serial(b))
        }
        (Phone, _) | (_, Phone) => yes(matches!((a, b), (Phone | Rj45, Phone | Rj45))),
        (Rj45, Rj45) => Rule::Fits,
        (Rj45, Cage(cage)) | (Cage(cage), Rj45) => {
            if cage.jack {
                Rule::Fits
            } else if cage.fc {
                Rule::Never
            } else {
                Rule::Between(Case::CageJack)
            }
        }
        (Rj45, WideCage(_)) | (WideCage(_), Rj45) => Rule::Never,
        (Rj45, Fibre(fibre)) | (Fibre(fibre), Rj45) => {
            // Nobody makes a converter for a plug of twelve fibres.
            if fibre.plug == Some(FibrePlug::Mpo) { Rule::Never } else { Rule::Between(Case::JackFibre) }
        }
        (Cage(_), Cage(_)) | (WideCage(_), WideCage(_)) => Rule::Between(Case::CageCage),
        (Cage(_), WideCage(_)) | (WideCage(_), Cage(_)) => Rule::Between(Case::WideCage),
        (Cage(_) | WideCage(_), Fibre(_)) | (Fibre(_), Cage(_) | WideCage(_)) => {
            Rule::Between(Case::CageFibre)
        }
        (Fibre(a), Fibre(b)) => match (a.mode.zip(b.mode), a.plug.zip(b.plug)) {
            (Some((a, b)), plugs) if a != b => match plugs {
                Some((FibrePlug::Mpo, _) | (_, FibrePlug::Mpo)) => Rule::Never,
                _ => Rule::Between(Case::FibreModes),
            },
            (_, Some((a, b))) if (a == FibrePlug::Mpo) != (b == FibrePlug::Mpo) => {
                Rule::Between(Case::FanOut)
            }
            _ => Rule::Fits,
        },
    }
}

fn wise(family: StackFamily) -> bool {
    use StackFamily::*;
    matches!(family, StackWise | StackWise480 | StackWise320 | StackWise160)
}

/// The answer for two ports that nothing keeps apart.
pub(super) fn answer(a: (&Device, &Interface), b: (&Device, &Interface)) -> Answer {
    let kinds = [a, b].map(|(d, p)| connector(d, p));
    match rule(kinds[0], kinds[1]) {
        Rule::Between(case) => {
            let speeds = [a, b].map(|(d, p)| gbps(d, p));
            let [first, second] = both_words(a, b);
            let ends = [(first, kinds[0]), (second, kinds[1])];
            Answer::Between(Between { case, ways: ways(case, kinds, speeds), ends })
        }
        _ => Answer::Fits(caution([a, b], kinds)),
    }
}

/// What to know of two ports, whatever joins them.
pub fn caution_of(a: (&Device, &Interface), b: (&Device, &Interface)) -> Option<Caution> {
    caution([a, b], [a, b].map(|(d, p)| connector(d, p)))
}

fn caution(ends: [(&Device, &Interface); 2], kinds: [Connector; 2]) -> Option<Caution> {
    use Connector::*;
    // A panel hands anything on, and an outlet in a wall is one too.
    let is_network = |i: usize| {
        let gear = &ends[i].0.device_type;
        let hands_on = matches!(gear, DeviceType::PatchPanel | DeviceType::Generic);
        matches!(kinds[i], Rj45 | Network { .. }) && !hands_on
    };
    let pair = |is: fn(Connector) -> bool| is(kinds[0]) && is_network(1) || is(kinds[1]) && is_network(0);
    if pair(|c| matches!(c, Console(_))) {
        return Some(Caution::Console);
    }
    let speaks_phone = |i: usize| {
        use DeviceType::*;
        matches!(ends[i].0.device_type, PhoneSystem | Dslam | IpPhone | Modem | Isp | Intercom)
    };
    if pair(|c| c == Phone) && !speaks_phone(0) && !speaks_phone(1) {
        return Some(Caution::Phone);
    }
    let bare = ends.map(|(device, port)| bare_connector(device, port));
    if mixes_storage(bare) {
        return Some(Caution::FibreChannel);
    }
    // Said by whoever wrote the kind of the port, and never guessed.
    let said = ends.map(|(_, port)| port.kind.as_deref().unwrap_or_default().to_lowercase());
    let poe = [&said[0], &said[1]].map(|kind| kind.contains("poe"));
    let passive = [0, 1].map(|i| poe[i] && said[i].contains("passive"));
    (passive[0] && !poe[1] || passive[1] && !poe[0]).then_some(Caution::PassivePoe)
}

/// Whether one of two cages is Fibre Channel and the other does not say so.
fn mixes_storage(kinds: [Connector; 2]) -> bool {
    matches!(kinds, [Connector::Cage(a), Connector::Cage(b)] if a.fc != b.fc)
}

/// The kinds of glass a port can take, the likely one first.
fn glass(kinds: [Connector; 2]) -> Vec<Mode> {
    let known = kinds.iter().find_map(|k| match k {
        Connector::Fibre(fibre) => fibre.mode,
        _ => None,
    });
    known.map_or(vec![Mode::Multi, Mode::Single], |mode| vec![mode])
}

/// The fastest module for a cage that runs at no more than a speed, for a kind of glass, and
/// with a plug if one is asked for.
fn optic(cage: Connector, most: Option<f64>, mode: Mode, plug: Option<FibrePlug>) -> Option<&'static Module> {
    let own = match cage {
        Connector::Cage(cage) => cage.size.map_or(10., CageSize::gbps).max(if cage.fc { 16. } else { 0. }),
        Connector::WideCage(size) => size.map_or(100., WideSize::gbps),
        _ => return None,
    };
    let most = most.unwrap_or(own);
    let suits = |m: &&Module| match m.gives {
        Connector::Fibre(fibre) => {
            fibre.mode == Some(mode)
                && plug.is_none_or(|plug| (plug == FibrePlug::Mpo) == (fibre.plug == Some(FibrePlug::Mpo)))
        }
        _ => false,
    };
    let fitting = || MODULES.iter().filter(|m| m.goes_in(cage)).filter(suits);
    let fast = fitting().filter(|m| m.gbps <= most).max_by(|a, b| a.gbps.total_cmp(&b.gbps));
    fast.or_else(|| fitting().min_by(|a, b| a.gbps.total_cmp(&b.gbps)))
}

fn copper(gbps: f64) -> &'static Module {
    &MODULES[usize::from(gbps >= 10.)]
}

pub fn speed_words(gbps: f64) -> String {
    if gbps < 1. { format!("{} Mb/s", (gbps * 1000.).round()) } else { format!("{gbps}G") }
}

/// "550 m", "10 km".
pub fn metres(m: f64) -> String {
    if m >= 1000. { format!("{} km", m / 1000.) } else { format!("{m} m") }
}

fn ways(case: Case, kinds: [Connector; 2], speeds: [Option<f64>; 2]) -> Vec<Way> {
    let slower = match speeds {
        [Some(a), Some(b)] => Some(a.min(b)),
        _ => None,
    };
    // What each end can do on its own, for an end that says nothing about its speed.
    let either = slower.or(speeds[0]).or(speeds[1]);
    let uneven = match speeds {
        [Some(a), Some(b)] if a != b => {
            format!(" It runs at {} if both devices allow that.", speed_words(a.min(b)))
        }
        _ => String::new(),
    };
    // The modules, put in the order of the ports.
    let pick = |i: usize, mode: Mode, plug| optic(kinds[i], slower, mode, plug);
    match case {
        Case::CageJack => {
            let cage = usize::from(matches!(kinds[1], Connector::Cage(_)));
            let at = |module: &'static Module| if cage == 0 { [Some(module), None] } else { [None, Some(module)] };
            let fast = either.unwrap_or(10.) >= 10.
                && !matches!(kinds[cage], Connector::Cage(Cage { size: Some(CageSize::Sfp), .. }));
            let mut out = Vec::new();
            let mut add = |ten: bool, uneven: &str| {
                let module = copper(if ten { 10. } else { 1. });
                let says = if ten {
                    "A module with an RJ45 jack, then an ordinary cable. It reaches 30 m over Cat 6A and runs hot, so leave the port beside it free in a full switch.".to_owned()
                } else {
                    "A module with an RJ45 jack, then an ordinary cable of up to 100 m. In a faster port it runs at 1G, if the device allows that.".to_owned()
                };
                out.push(Way {
                    key: if ten { "copper-10g" } else { "copper-1g" },
                    title: if ten { "Copper module, 10G" } else { "Copper module, 1G" }.into(),
                    says: says + uneven,
                    what: What::Cable { modules: at(module), kind: None },
                    reach_m: Some(if ten { 30. } else { 100. }),
                });
            };
            if fast {
                add(true, "");
                add(false, "");
            } else {
                add(false, "");
            }
            let gbps = if fast { 10. } else { 1. };
            if let Some(module) = optic(kinds[cage], Some(gbps), Mode::Multi, Some(FibrePlug::Lc)) {
                let (jack, fibre) = converter_ports(gbps, Mode::Multi, FibrePlug::Lc);
                out.push(Way {
                    key: "converter",
                    title: "Media converter".into(),
                    says: "A small box that turns fibre into copper. It needs a module in the port, a fibre cord and power of its own. Use it for a long run.".into(),
                    what: What::Converter {
                        ports: if cage == 0 { [fibre, jack] } else { [jack, fibre] },
                        modules: at(module),
                    },
                    reach_m: module.reach_m(&CableKind::Om4),
                });
            }
            out
        }
        Case::JackFibre => {
            let fibre_end = usize::from(matches!(kinds[1], Connector::Fibre(_)));
            let Connector::Fibre(fibre) = kinds[fibre_end] else { return Vec::new() };
            let gbps = either.unwrap_or(1.);
            let plug = fibre.plug.unwrap_or(FibrePlug::Lc);
            let (jack, own) = converter_ports(gbps, fibre.mode.unwrap_or(Mode::Multi), plug);
            vec![Way {
                key: "converter",
                title: "Media converter".into(),
                says: "A small box with an RJ45 port and a fibre port. It needs power of its own, and the box at the other end of the fibre has to be of the same speed and kind.".into(),
                what: What::Converter {
                    ports: if fibre_end == 0 { [own, jack] } else { [jack, own] },
                    modules: [None, None],
                },
                reach_m: None,
            }]
        }
        Case::CageCage => {
            let mut out = Vec::new();
            let gbps = either;
            if !kinds.iter().any(|k| matches!(k, Connector::Cage(cage) if cage.fc)) {
                let reach = cable::reach_m(&CableKind::Dac, gbps);
                out.push(Way {
                    key: "dac",
                    title: "Direct-attach cable (DAC)".into(),
                    says: format!(
                        "One copper cable with both plugs on it. The cheapest and coolest, usually for up to {}.{uneven}",
                        metres(reach.unwrap_or(5.))
                    ),
                    what: What::Cable { modules: [None, None], kind: Some(CableKind::Dac) },
                    reach_m: reach,
                });
                out.push(Way {
                    key: "aoc",
                    title: "Active optical cable (AOC)".into(),
                    says: format!(
                        "One thin fibre cable with both plugs on it, for longer runs in a room. It is replaced as a whole.{uneven}"
                    ),
                    what: What::Cable { modules: [None, None], kind: Some(CableKind::Aoc) },
                    reach_m: cable::reach_m(&CableKind::Aoc, gbps),
                });
            }
            for mode in glass(kinds) {
                if let (Some(a), Some(b)) = (pick(0, mode, None), pick(1, mode, None)) {
                    out.push(optics_way([Some(a), Some(b)], mode, &uneven, false));
                }
            }
            if mixes_storage(kinds) {
                for way in &mut out {
                    way.says += " One of the two is Fibre Channel, so check that the other is too.";
                }
            }
            out
        }
        Case::CageFibre => {
            let cage = usize::from(matches!(kinds[0], Connector::Fibre(_)));
            let Connector::Fibre(fibre) = kinds[1 - cage] else { return Vec::new() };
            let mut out = Vec::new();
            for mode in glass(kinds) {
                let same = optic(kinds[cage], slower, mode, fibre.plug);
                if let Some(module) = same {
                    let modules = if cage == 0 { [Some(module), None] } else { [None, Some(module)] };
                    let fans = matches!(module.gives, Connector::Fibre(f)
                        if fibre.plug.is_some_and(|p| (p == FibrePlug::Mpo) != (f.plug == Some(FibrePlug::Mpo))));
                    if !fans {
                        out.push(optics_way(modules, mode, "", false));
                    }
                } else if let Some(module) = optic(kinds[cage], slower, mode, None) {
                    // No module has that plug, so the cord fans out.
                    let modules = if cage == 0 { [Some(module), None] } else { [None, Some(module)] };
                    out.push(optics_way(modules, mode, "", true));
                }
            }
            out
        }
        Case::WideCage => {
            let wide = usize::from(matches!(kinds[1], Connector::WideCage(_)));
            let lane = speeds[wide].map(|g| if g >= 400. { 100. } else { g / 4. });
            let small = speeds[1 - wide];
            let gbps = match (lane, small) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            let reach = cable::reach_m(&CableKind::Breakout, gbps);
            let mut out = vec![Way {
                key: "breakout",
                title: "Breakout cable, 1 to 4".into(),
                says: format!(
                    "One QSFP plug and four SFP plugs, so up to four ports share this one. The device has to be set to split the port. Usually up to {}.",
                    metres(reach.unwrap_or(5.))
                ),
                what: What::Cable { modules: [None, None], kind: Some(CableKind::Breakout) },
                reach_m: reach,
            }];
            let osfp = kinds.contains(&Connector::WideCage(Some(WideSize::Osfp)));
            if let Some(adapter) = Module::find("qsfp-sfp-adapter").filter(|_| !osfp) {
                let modules = if wide == 0 { [Some(adapter), None] } else { [None, Some(adapter)] };
                out.push(Way {
                    key: "adapter",
                    title: "QSFP to SFP adapter".into(),
                    says: "An adapter in the QSFP port that takes one SFP plug, then a direct-attach cable. It uses the whole port for one connection.".into(),
                    what: What::Cable { modules, kind: Some(CableKind::Dac) },
                    reach_m: cable::reach_m(&CableKind::Dac, gbps),
                });
            }
            out
        }
        Case::FibreModes => {
            let port = |i: usize| match kinds[i] {
                Connector::Fibre(fibre) => {
                    fibre_port(either.unwrap_or(1.), fibre.mode.unwrap_or(Mode::Multi), fibre.plug.unwrap_or(FibrePlug::Lc))
                }
                _ => fibre_port(1., Mode::Multi, FibrePlug::Lc),
            };
            vec![Way {
                key: "converter",
                title: "Fibre mode converter".into(),
                says: "A small box with a port for each kind of glass and power of its own. A plain cord between the two loses most of the light.".into(),
                what: What::Converter { ports: [port(0), port(1)], modules: [None, None] },
                reach_m: None,
            }]
        }
        Case::FanOut => vec![Way {
            key: "fan-out",
            title: "Fan-out cord".into(),
            says: "An MPO plug at one end and single pairs at the other. One MPO port serves several of them.".into(),
            what: What::Cable { modules: [None, None], kind: Some(CableKind::Breakout) },
            reach_m: None,
        }],
        Case::CoaxPlugs => vec![Way {
            key: "lead",
            title: "Coax lead with both plugs".into(),
            says: "A lead made with one plug of each kind, or a plain lead and an adapter. Check that both ends have the same impedance, 50 or 75 ohm.".into(),
            what: What::Cable { modules: [None, None], kind: Some(CableKind::Coax) },
            reach_m: None,
        }],
    }
}

fn optics_way(modules: [Option<&'static Module>; 2], mode: Mode, uneven: &str, fans: bool) -> Way {
    let kind = if mode == Mode::Multi { CableKind::Om4 } else { CableKind::Os2 };
    let slowest = modules.iter().flatten().min_by(|a, b| a.gbps.total_cmp(&b.gbps));
    let reach = slowest.and_then(|m| m.reach_m(&kind));
    let one = modules.iter().flatten().count() == 1;
    let what =
        if one { "A module in the port and a fibre cord" } else { "A module at each end and a fibre cord" };
    let far = reach.map(|m| format!(", for up to {}", metres(m))).unwrap_or_default();
    let glass = if mode == Mode::Multi { "OM4" } else { "OS2" };
    let fan = if fans { " The cord fans out from the MPO port." } else { "" };
    Way {
        key: if mode == Mode::Multi { "optics-multi" } else { "optics-single" },
        title: format!("Fibre, {}", mode.name()),
        says: format!("{what} ({glass}){far}.{fan}{uneven}"),
        what: What::Cable { modules, kind: fans.then_some(CableKind::Breakout) },
        reach_m: reach,
    }
}

fn converter_ports(gbps: f64, mode: Mode, plug: FibrePlug) -> (ConverterPort, ConverterPort) {
    let speed = if gbps >= 10. { "10G" } else { "1G" };
    (ConverterPort { name: "RJ45", kind: "RJ45", speed }, fibre_port(gbps, mode, plug))
}

fn fibre_port(gbps: f64, mode: Mode, plug: FibrePlug) -> ConverterPort {
    let speed = if gbps >= 10. { "10G" } else { "1G" };
    let (name, kind) = match (mode, plug) {
        (Mode::Multi, FibrePlug::Sc) => ("SC multimode", "SC multimode"),
        (Mode::Multi, FibrePlug::St) => ("ST multimode", "ST multimode"),
        (Mode::Single, FibrePlug::Sc) => ("SC single-mode", "SC single-mode"),
        (Mode::Single, FibrePlug::St) => ("ST single-mode", "ST single-mode"),
        (Mode::Single, FibrePlug::Fc) => ("FC single-mode", "FC single-mode"),
        (Mode::Single, _) => ("LC single-mode", "LC single-mode"),
        (Mode::Multi, _) => ("LC multimode", "LC multimode"),
    };
    ConverterPort { name, kind, speed }
}

impl Between {
    /// One sentence on why a plain cable does not do.
    pub fn why(&self) -> String {
        let [(a, x), (b, y)] = &self.ends;
        let (is, other) = (x.described(), y.described());
        let start = format!("{a} is {is} and {b} is {other}");
        match self.case {
            Case::CageJack => {
                format!(
                    "{start}. An SFP port is empty until a module is in it, so an RJ45 plug has nothing to go in."
                )
            }
            Case::JackFibre => {
                format!("{start}. One is copper and the other is light, so no one cable joins them.")
            }
            Case::CageCage => {
                format!("{start}. Both are empty until a module or a cable with its own plugs is in them.")
            }
            Case::CageFibre => format!(
                "{start}. A module in {} turns the signal into light.",
                if matches!(x, Connector::Fibre(_)) { b } else { a }
            ),
            Case::WideCage => {
                format!("{start}. A QSFP plug is wider and has four lanes, and an SFP plug has one.")
            }
            Case::FibreModes => {
                format!(
                    "{start}. The two kinds of glass have cores of different widths, so light does not pass from one to the other as it should."
                )
            }
            Case::FanOut => format!("{start}. MPO has many fibres in one plug, and the other has one pair."),
            Case::CoaxPlugs => format!("{start}. The plugs are different."),
        }
    }

    /// The way a remembered answer names.
    pub fn way(&self, key: &str) -> Option<&Way> {
        self.ways.iter().find(|w| w.key == key)
    }

    /// Puts what reaches far enough before what does not. A length that is not known
    /// changes nothing.
    pub fn for_length(mut self, metres_long: Option<f64>) -> Self {
        if let Some(long) = metres_long {
            self.ways.sort_by_key(|w| w.reach_m.is_some_and(|reach| reach < long));
        }
        self
    }

    /// Whether the cable that is there settles it: it is said to be of a kind that does.
    pub fn is_settled(&self, kind: Option<&CableKind>) -> bool {
        !self.case.is_needed() || self.case.is_cable() && kind.is_some()
    }
}

#[cfg(test)]
mod tests;
