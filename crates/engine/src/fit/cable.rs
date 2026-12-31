//! What a cable is, worked out from its ends unless somebody has said, and how far each
//! kind reaches at each speed.
//!
//! Sources of the lengths, each opened in December 2026:
//! - Copper: 100 m at 2.5G over Cat 5e and at 5G over Cat 6: Fluke Networks, "Will My Existing
//!   Cable Plant Support 2.5/5GBASE-T?". 5G over Cat 5e works in most cases, so nothing is said
//!   of it. Cat 6 at 10G: draft of TIA TSB-155 (ieee802.org/3/an, February 2005), 55 m. Cat 8
//!   at 25G and 40G: objectives of IEEE P802.3bq and flukenetworks.com/cat8, 30 m.
//! - Multimode fibre: 1G 550 m, 10G 300 and 400 m, 40G 100 and 150 m, 100G 70 and 100 m: Ideal
//!   Networks, "Fiber Optic Standards Reference Guide". 25G 70 and 100 m: Datwyler data sheet
//!   of multimode fibre, which has OM5 like OM4. 50G and 200G 70 and 100 m: Cisco data sheets
//!   of 50GBASE SFP56 and 200G QSFP56 modules. 400G: D-Link DMT-400G-QSDD-SR8.
//! - Fibre Channel: 8G 150 and 190 m, 16G 100 and 125 m, 32G 70 and 100 m: table 3 of "Fibre
//!   Channel Connectivity", Fibre Channel Industry Association, April 2016.
//! - Single-mode fibre: 10 km for the "LR" kinds, the same paper, and the objectives of IEEE
//!   P802.3cd. What reaches less is said with the module.
//! - Direct-attach copper: 25G 5 m, 40G 7 m, 100G 5 m: the same paper, table 1. 40G also IEEE
//!   P802.3ba, motion of July 2009, and 100G P802.3bj. 50G for each lane, 3 m: objectives of
//!   P802.3cd. 10G: Cisco c78-455693 has 5 m without power, and 7 and 10 m with it. 400G 3 m:
//!   Cisco c78-743172, QDD-400-CU3M. Breakout cables: Cisco c78-736282 (4 of 25G, 5 m), and as
//!   one lane for the rest. Makers sell others, so all of these are said with "usually".
//! - Active optical cables: up to 100 m, Intel's page and FS's data sheet of 100G QSFP28 cables.
//!   USB 2.0: 5 m, Oracle's guide to USB devices. RS-232: 50 feet at 19,200 baud, and more when
//!   slower: Sea-Bird, question 64. These are said with "usually" too.

use nexmap_model::{CableKind, Device, Interface};

use super::{Connector, Flow, Mode, Module, PowerSize, Serial, connector, gbps};

/// Metres in a foot, as files keep lengths in feet.
pub const FOOT: f64 = 0.3048;

/// What cables look like: the kinds that belong together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Family {
    Copper,
    Fibre,
    Dac,
    Aoc,
    Breakout,
    Stacking,
    Power,
    Console,
    Coax,
    Usb,
    Phone,
    /// Nothing is known of either end.
    Unknown,
}

impl Family {
    pub const ALL: [Self; 12] = [
        Self::Copper,
        Self::Fibre,
        Self::Dac,
        Self::Aoc,
        Self::Breakout,
        Self::Stacking,
        Self::Power,
        Self::Console,
        Self::Coax,
        Self::Usb,
        Self::Phone,
        Self::Unknown,
    ];

    pub fn of(kind: Option<&CableKind>) -> Self {
        use CableKind::*;
        match kind {
            Some(Cat5e | Cat6 | Cat6a | Cat8) => Self::Copper,
            Some(Om3 | Om4 | Om5 | Os2) => Self::Fibre,
            Some(Dac) => Self::Dac,
            Some(Aoc) => Self::Aoc,
            Some(Breakout) => Self::Breakout,
            Some(Stacking) => Self::Stacking,
            Some(Power) => Self::Power,
            Some(Console) => Self::Console,
            Some(Coax) => Self::Coax,
            Some(Usb) => Self::Usb,
            Some(Phone) => Self::Phone,
            Some(Other(_)) | None => Self::Unknown,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Copper => "Copper",
            Self::Fibre => "Fibre",
            Self::Dac => "DAC",
            Self::Aoc => "AOC",
            Self::Breakout => "Breakout",
            Self::Stacking => "Stacking",
            Self::Power => "Power cord",
            Self::Console => "Console",
            Self::Coax => "Coax",
            Self::Usb => "USB",
            Self::Phone => "Telephone",
            Self::Unknown => "Not known",
        }
    }

    /// The word settings keep.
    pub fn key(self) -> &'static str {
        match self {
            Self::Copper => "copper",
            Self::Fibre => "fibre",
            Self::Dac => "dac",
            Self::Aoc => "aoc",
            Self::Breakout => "breakout",
            Self::Stacking => "stacking",
            Self::Power => "power",
            Self::Console => "console",
            Self::Coax => "coax",
            Self::Usb => "usb",
            Self::Phone => "phone",
            Self::Unknown => "unknown",
        }
    }

    /// One or two letters, for a sign on the cable that needs no colour.
    pub fn sign(self) -> &'static str {
        match self {
            Self::Copper => "C",
            Self::Fibre => "F",
            Self::Dac => "D",
            Self::Aoc => "A",
            Self::Breakout => "4",
            Self::Stacking => "S",
            Self::Power => "P",
            Self::Console => ">",
            Self::Coax => "X",
            Self::Usb => "U",
            Self::Phone => "T",
            Self::Unknown => "",
        }
    }
}

/// How a kind is written: "Cat 6A", "OM4 fibre".
pub fn name(kind: &CableKind) -> &str {
    use CableKind::*;
    match kind {
        Cat5e => "Cat 5e",
        Cat6 => "Cat 6",
        Cat6a => "Cat 6A",
        Cat8 => "Cat 8",
        Om3 => "OM3 fibre",
        Om4 => "OM4 fibre",
        Om5 => "OM5 fibre",
        Os2 => "OS2 fibre",
        Dac => "DAC",
        Aoc => "AOC",
        Breakout => "Breakout cable",
        Stacking => "Stacking cable",
        Power => "Power cord",
        Console => "Console cable",
        Coax => "Coax",
        Usb => "USB cable",
        Phone => "Telephone lead",
        Other(word) => word,
    }
}

/// The kind a word from another program or a spreadsheet names.
pub fn parse(text: &str) -> Option<CableKind> {
    let plain: String =
        text.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect();
    if plain.is_empty() {
        return None;
    }
    if let Some(kind) = CableKind::ALL.iter().find(|k| k.as_str() == plain || squash(name(k)) == plain) {
        return Some(kind.clone());
    }
    let has = |all: &[&str]| all.iter().any(|w| plain.contains(w));
    Some(match () {
        // The words of NetBox come among these.
        _ if has(&["cat5"]) => CableKind::Cat5e,
        _ if has(&["cat6a", "cat7"]) => CableKind::Cat6a,
        _ if has(&["cat6"]) => CableKind::Cat6,
        _ if has(&["cat8"]) => CableKind::Cat8,
        _ if has(&["om3"]) => CableKind::Om3,
        _ if has(&["om5"]) => CableKind::Om5,
        _ if has(&["om4", "mmf", "multimode"]) => CableKind::Om4,
        _ if has(&["smf", "singlemode", "os1", "os2"]) => CableKind::Os2,
        // A list says of one that it is "AOC, too long for a DAC".
        _ if has(&["aoc", "activeoptical"]) => CableKind::Aoc,
        _ if has(&["dac", "directattach", "twinax"]) => CableKind::Dac,
        _ if has(&["breakout"]) => CableKind::Breakout,
        _ if has(&["stack"]) => CableKind::Stacking,
        _ if has(&["power"]) => CableKind::Power,
        _ if has(&["console", "rollover", "serial"]) => CableKind::Console,
        _ if has(&["coax"]) => CableKind::Coax,
        _ if has(&["usb"]) => CableKind::Usb,
        _ if has(&["telephone", "phone", "rj11"]) => CableKind::Phone,
        _ => return None,
    })
}

fn squash(text: &str) -> String {
    text.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

/// The kind of cable that belongs between two ports. `None` if neither end tells.
/// `length_m` decides between a direct-attach cable and an optical one.
pub fn kind_between(
    a: (&Device, &Interface),
    b: (&Device, &Interface),
    length_m: Option<f64>,
) -> Option<CableKind> {
    use Connector::*;
    let kinds = [connector(a.0, a.1), connector(b.0, b.1)];
    let any = |is: fn(&Connector) -> bool| kinds.iter().any(is);
    if any(|c| matches!(c, Power(_))) {
        return Some(CableKind::Power);
    }
    if any(|c| matches!(c, Stack(_))) {
        return Some(CableKind::Stacking);
    }
    if any(|c| matches!(c, Coax(_))) {
        return Some(CableKind::Coax);
    }
    if any(|c| matches!(c, Phone)) {
        return Some(CableKind::Phone);
    }
    if any(|c| matches!(c, Usb | Console(Some(Serial::Usb)))) {
        return Some(CableKind::Usb);
    }
    if any(|c| matches!(c, Console(_))) {
        return Some(CableKind::Console);
    }
    let speeds = [gbps(a.0, a.1), gbps(b.0, b.1)];
    let speed = slower(speeds);
    let glass = kinds.iter().find_map(|c| match c {
        Fibre(fibre) => Some(fibre.mode),
        _ => None,
    });
    if glass.is_some() {
        // The other end may know which glass it is.
        let mode = kinds.iter().find_map(|c| if let Fibre(fibre) = c { fibre.mode } else { None });
        return Some(if mode == Some(Mode::Single) { CableKind::Os2 } else { CableKind::Om4 });
    }
    // What a cage on the other side could do says nothing about a jack.
    let jack = |i: usize| matches!(kinds[i], Rj45 | Network { .. });
    let over_copper = match [0, 1].map(|i| speeds[i].filter(|_| jack(i))) {
        [Some(a), Some(b)] => Some(a.min(b)),
        [a, b] => a.or(b),
    };
    let copper = || match over_copper {
        Some(g) if g > 10. => CableKind::Cat8,
        Some(g) if g >= 10. => CableKind::Cat6a,
        _ => CableKind::Cat6,
    };
    if any(|c| matches!(c, Rj45)) {
        return Some(copper());
    }
    let attached = || match (length_m, reach_m(&CableKind::Dac, speed)) {
        (Some(long), Some(reach)) if long > reach + 0.01 => CableKind::Aoc,
        _ => CableKind::Dac,
    };
    match kinds {
        [Cage(_), WideCage(_)] | [WideCage(_), Cage(_)] => Some(CableKind::Breakout),
        [Cage(_) | WideCage(_) | Network { fast: true }, Cage(_) | WideCage(_) | Network { fast: true }] => {
            Some(attached())
        }
        [Network { .. }, _] | [_, Network { .. }] => Some(copper()),
        [Cage(_) | WideCage(_), _] | [_, Cage(_) | WideCage(_)] => Some(attached()),
        _ => None,
    }
}

/// The speed of the slower end, or of the one that says it.
fn slower(speeds: [Option<f64>; 2]) -> Option<f64> {
    match speeds {
        [Some(a), Some(b)] => Some(a.min(b)),
        [a, b] => a.or(b),
    }
}

/// How far a kind of cable reaches at a speed, in metres. 0 if it is not made for that
/// speed at all, and `None` where nobody can say.
pub fn reach_m(kind: &CableKind, gbps: Option<f64>) -> Option<f64> {
    use CableKind::*;
    let g = gbps.unwrap_or(1.);
    let up_to = |steps: &[(f64, f64)]| Some(steps.iter().find(|(most, _)| g <= *most).map_or(0., |s| s.1));
    match kind {
        Cat5e => up_to(&[(5., 100.)]),
        Cat6 => up_to(&[(5., 100.), (10., 55.)]),
        Cat6a => up_to(&[(10., 100.)]),
        Cat8 => up_to(&[(10., 100.), (40., 30.)]),
        Om3 if g == 40. => Some(100.),
        Om4 | Om5 if g == 40. => Some(150.),
        Om3 => up_to(&[(2.5, 550.), (8.5, 150.), (10., 300.), (16., 100.), (400., 70.)]).filter(|m| *m > 0.),
        Om4 | Om5 => {
            up_to(&[(2.5, 550.), (8.5, 190.), (10., 400.), (16., 125.), (400., 100.)]).filter(|m| *m > 0.)
        }
        Os2 => Some(10_000.),
        Dac if gbps.is_none() => Some(7.),
        Dac => {
            up_to(&[(10., 7.), (32., 5.), (40., 7.), (50., 3.), (100., 5.), (800., 3.)]).filter(|m| *m > 0.)
        }
        Breakout => up_to(&[(10., 7.), (32., 5.), (800., 3.)]).filter(|m| *m > 0.),
        Aoc => Some(100.),
        Usb => Some(5.),
        Console => Some(15.),
        Stacking | Power | Coax | Phone | Other(_) => None,
    }
}

/// What a cable's two plugs are called, such as `C14` and `C13`, or `LC` and `SC`. Only
/// where the ends are known and the name says something the kind does not.
pub fn plugs(a: (&Device, &Interface), b: (&Device, &Interface)) -> Option<[&'static str; 2]> {
    let kinds = [connector(a.0, a.1), connector(b.0, b.1)];
    let named = |c: Connector| match c {
        Connector::Power(p) => {
            let (flow, size) = (p.flow?, p.size?);
            (!matches!(size, PowerSize::Dc)).then(|| match size {
                PowerSize::Wall => "wall plug",
                size => size.cord_end(flow),
            })
        }
        Connector::Fibre(f) => f.plug.map(super::FibrePlug::name),
        Connector::Coax(plug) => plug.map(super::CoaxPlug::name),
        Connector::Cage(cage) => cage.size.map(super::CageSize::name),
        Connector::WideCage(size) => size.map(super::WideSize::name),
        _ => None,
    };
    // An outlet that does not say its size takes the usual cord for the inlet, and back.
    let size = |c: Connector| if let Connector::Power(p) = c { p.size } else { None };
    let flow = |c: Connector| if let Connector::Power(p) = c { p.flow } else { None };
    let mut out = kinds.map(named);
    for i in 0..2 {
        if out[i].is_none()
            && let (Some(size), Some(from)) = (size(kinds[1 - i]), flow(kinds[1 - i]))
            && !matches!(size, PowerSize::Dc | PowerSize::Wall)
        {
            let own = if from == Flow::Outlet { Flow::Inlet } else { Flow::Outlet };
            out[i] = Some(size.cord_end(own));
        }
    }
    let out = [out[0]?, out[1]?];
    // One cord has one name, whichever end somebody drew first: from the outlet to the unit.
    Some(if flow(kinds[0]) == Some(Flow::Inlet) || flow(kinds[1]) == Some(Flow::Outlet) {
        [out[1], out[0]]
    } else {
        out
    })
}

/// Everything there is to say about one cable.
#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    /// What somebody said, or else what its ends tell.
    pub kind: Option<CableKind>,
    /// Somebody said so.
    pub said: bool,
    pub plugs: Option<[&'static str; 2]>,
    /// The speed of the slower end, if both say, in Gb/s.
    pub gbps: Option<f64>,
    /// What the modules at its ends reach over it, in metres, if there are any we know.
    pub modules_m: Option<f64>,
    /// Nobody said what it is, and only its length makes an optical cable of it: how far a
    /// direct-attach one reaches, in metres.
    pub past_dac_m: Option<f64>,
}

impl Facts {
    /// `said` is the kind recorded with the cable.
    pub fn new(
        a: (&Device, &Interface),
        b: (&Device, &Interface),
        said: Option<&CableKind>,
        length_ft: Option<f64>,
    ) -> Self {
        let length = length_ft.filter(|l| l.is_finite() && *l > 0.).map(|l| l * FOOT);
        let kind = said.cloned().or_else(|| kind_between(a, b, length));
        let speeds = [gbps(a.0, a.1), gbps(b.0, b.1)];
        let past_dac_m = (said.is_none() && kind == Some(CableKind::Aoc))
            .then(|| reach_m(&CableKind::Dac, slower(speeds)))
            .flatten();
        let gbps = speeds[0].zip(speeds[1]).map(|(a, b)| a.min(b));
        let module = |port: &Interface| Module::find(port.module.as_deref()?)?.reach_m(kind.as_ref()?);
        let modules_m = [module(a.1), module(b.1)].into_iter().flatten().reduce(f64::min);
        // Glass goes into the module in a cage, and not into the cage itself.
        let caged = [a, b]
            .iter()
            .any(|end| matches!(connector(end.0, end.1), Connector::Cage(_) | Connector::WideCage(_)));
        let plugs = plugs(a, b).filter(|_| !caged || Family::of(kind.as_ref()) != Family::Fibre);
        Self { plugs, said: said.is_some(), kind, gbps, modules_m, past_dac_m }
    }

    pub fn family(&self) -> Family {
        Family::of(self.kind.as_ref())
    }

    /// "Power cord, C14 to C13", "OM4 fibre, LC to SC", "Cat 6A".
    pub fn words(&self) -> String {
        let Some(kind) = &self.kind else { return "Cable".into() };
        let name = name(kind);
        match self.plugs {
            Some([a, b]) if a != b || matches!(kind, CableKind::Dac | CableKind::Aoc) => {
                if a == b {
                    format!("{name}, {a}")
                } else {
                    format!("{name}, {a} to {b}")
                }
            }
            _ => name.to_owned(),
        }
    }

    /// The same for a list, which says where the length has changed what it is.
    pub fn words_in_list(&self) -> String {
        let why = if self.past_dac_m.is_some() { ", too long for a DAC" } else { "" };
        format!("{}{why}", self.words())
    }

    /// Why it is an optical cable, where nobody said so.
    pub fn why_optical(&self) -> Option<String> {
        let far = super::between::metres(self.past_dac_m?);
        let speed = self.gbps.map(|g| format!(" at {g}G")).unwrap_or_default();
        Some(format!("It is too long for a DAC, which usually reaches {far}{speed}."))
    }

    /// What to say of a run that is too long for its kind and speed. Lengths are rounded up
    /// to what is sold, so a run has to be clearly over.
    pub fn too_long(&self, length_ft: Option<f64>) -> Option<TooLong> {
        let long = length_ft.filter(|l| l.is_finite() && *l > 0.)? * FOOT;
        let kind = self.kind.clone()?;
        // A speed that is not known is no reason to say anything of copper but that no
        // copper reaches beyond 100 m.
        let reach = reach_m(&kind, self.gbps)?;
        // A module can be the shorter limit: 30 m for 10G over copper, 5 km for 1000BASE-LX.
        let by_modules = self.modules_m.filter(|m| *m > 0. && *m < reach);
        let reach = by_modules.unwrap_or(reach);
        (long > reach + 0.35).then_some(TooLong {
            kind,
            gbps: self.gbps,
            reach,
            long,
            modules: by_modules.is_some(),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TooLong {
    pub kind: CableKind,
    pub gbps: Option<f64>,
    /// Metres. 0 when the kind is not made for the speed.
    pub reach: f64,
    pub long: f64,
    /// The modules are what limits it, and not the cable.
    pub modules: bool,
}

/// Whether a reach is what is sold, or a rule of thumb, and no limit of a standard. It is
/// said with "usually".
pub fn is_usual(kind: &CableKind) -> bool {
    use CableKind::*;
    matches!(kind, Dac | Aoc | Breakout | Usb | Console)
}

impl std::fmt::Display for TooLong {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = name(&self.kind);
        let speed = self.gbps.map(|g| format!(" at {g}G")).unwrap_or_default();
        if self.reach <= 0. {
            return write!(f, "{name} is not made for{}.", speed.replace(" at", ""));
        }
        let far = super::between::metres(self.reach);
        if self.modules {
            return write!(f, "{name} with these modules reaches {far}, and this run is {:.1} m.", self.long);
        }
        let usually = if is_usual(&self.kind) { "usually " } else { "" };
        write!(f, "{name}{speed} {usually}reaches {far}, and this run is {:.1} m.", self.long)?;
        match self.kind {
            CableKind::Cat5e | CableKind::Cat6 => f.write_str(" Use Cat 6A, or fibre for a longer run."),
            CableKind::Dac | CableKind::Breakout => {
                f.write_str(" Use an active optical cable, or modules and fibre.")
            }
            CableKind::Om3 => f.write_str(" Use OM4, or single-mode fibre for a longer run."),
            CableKind::Om4 | CableKind::Om5 | CableKind::Aoc => f.write_str(" Use single-mode fibre."),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests;
