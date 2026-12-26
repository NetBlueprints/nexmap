//! What other programs say a port is: the last column of a switch's list of ports, the
//! types NetBox has, and what people type in a spreadsheet.

use super::{CONNECTORS, Module, between::Body, by_kind, gigabits};

/// The connector a port has, as we record it, and the module in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    pub kind: Option<String>,
    /// A key of [`Module`].
    pub module: Option<&'static str>,
}

impl Said {
    fn bare(kind: &str) -> Self {
        Self { kind: Some(kind.to_owned()), module: None }
    }
}

/// Words that say that nothing is known, or that nothing is there.
const NOTHING: [&str; 13] = [
    "",
    "-",
    "--",
    "unknown",
    "other",
    "virtual",
    "bridge",
    "lag",
    "not present",
    "no transceiver",
    "no xcvr",
    "none",
    "n/a",
];

fn cage(lower: &str, gbps: f64) -> Option<&'static str> {
    let has = |text: &str| lower.contains(text);
    let found = match () {
        _ if has("osfp") => "OSFP",
        _ if has("qsfpdd") || has("qsfp-dd") => "QSFP-DD",
        _ if has("qsfp56") => "QSFP56",
        _ if has("qsfp28") => "QSFP28",
        _ if has("qsfpp") || has("qsfp+") => "QSFP+",
        _ if has("sfp56") && !has("qsfp") => "SFP56",
        _ if has("sfp28") => "SFP28",
        _ if (has("sfpp") || has("sfp+")) && !has("qsfp") => "SFP+",
        // By how fast it is, where only that is said.
        _ if gbps == 1. => "SFP",
        _ if gbps == 10. => "SFP+",
        _ if gbps == 25. => "SFP28",
        _ if gbps == 50. => "SFP56",
        _ if gbps == 40. => "QSFP+",
        _ if gbps == 100. => "QSFP28",
        _ if gbps == 200. => "QSFP56",
        _ if gbps == 400. => "QSFP-DD",
        _ if has("sfp") && !has("qsfp") => "SFP",
        _ => return None,
    };
    Some(found)
}

fn cage_of(module: &Module) -> &'static str {
    match module.body {
        Body::Small(size) => size.name(),
        Body::Wide(size) => size.name(),
    }
}

/// The connector and the module that a text speaks of. `None` when it names neither.
pub fn said(text: &str) -> Option<Said> {
    let text = text.trim();
    let lower = text.to_lowercase();
    if NOTHING.contains(&lower.as_str()) || text.len() > 200 {
        return None;
    }
    let known = CONNECTORS.iter().flat_map(|(_, kinds)| *kinds);
    if let Some(kind) = known.into_iter().find(|k| k.eq_ignore_ascii_case(text)) {
        return Some(Said::bare(kind));
    }
    // "1000base-t" alone is a jack of its own, and not the module of that standard.
    let jack = lower.ends_with("base-t") && !lower.contains("sfp");
    if let Some(module) = Module::find(text).filter(|_| !jack) {
        return Some(Said { kind: Some(cage_of(module).to_owned()), module: Some(module.key) });
    }
    // Jacks, plugs and connectors of panels, as NetBox has them.
    let netbox = match lower.as_str() {
        "8p8c" | "rj-45" | "110-punch" => "RJ45",
        "rj-11" | "rj-12" => "RJ11",
        "lc" | "lc-pc" | "lc-upc" | "lc-apc" => "LC",
        "sc" | "sc-pc" | "sc-upc" | "sc-apc" => "SC",
        "st" => "ST",
        "mpo" | "mtp" => "MPO",
        "f" => "F-type",
        "n" => "N-type",
        "usb-a" | "usb-b" | "usb-c" | "usb-mini-a" | "usb-mini-b" | "usb-micro-a" | "usb-micro-b" => "USB",
        "dc-terminal" => "DC inlet",
        _ => "",
    };
    if !netbox.is_empty() {
        // Whoever types "USB-C" in a spreadsheet keeps those words.
        return Some(Said::bare(if netbox == "USB" { text } else { netbox }));
    }
    // Power, as NetBox has it.
    if let Some(size) = lower.strip_prefix("iec-60320-c") {
        let end = match size {
            "6" | "8" | "14" | "16" | "20" => "inlet",
            "13" | "19" => "outlet",
            _ => return Some(Said::bare(&format!("C{size}"))),
        };
        return Some(Said::bare(&format!("C{size} {end}")));
    }
    let gbps = match () {
        // "10/100/1000BaseTX" and "1000BASE-SX".
        _ if lower.contains("1000base") => 1.,
        _ if lower.contains("10000base") => 10.,
        _ => gigabits(&lower),
    };
    let words = super::words(&lower);
    let ends = |all: &[&str]| words.iter().any(|w| all.iter().any(|end| w == end || is_base(w, end)));
    let in_cage = lower.contains("sfp");
    if lower.contains("fc-sfp") || lower.contains("gfc") {
        return match cage(&lower, 0.) {
            Some(cage) => Some(Said::bare(&format!("{}GFC {cage}", gigabits_fc(&lower)?))),
            None => None,
        };
    }
    // A twisted pair: a jack of its own, or a copper module in a cage.
    if ends(&["t", "tx"]) {
        if !in_cage {
            return Some(Said::bare("RJ45"));
        }
        let key = if gbps >= 10. { "10gbase-t" } else { "1000base-t" };
        return Module::find(key).map(|m| Said { kind: Some(cage_of(m).to_owned()), module: Some(m.key) });
    }
    // The makers' words for the same standards.
    let standard = match () {
        _ if ends(&["sr", "sx", "srl"]) => ["sr", "sx"],
        _ if ends(&["lr", "lx", "lh", "lrl"]) => ["lr", "lx"],
        _ if ends(&["sr4"]) => ["sr4", "sr4"],
        _ if ends(&["lr4"]) => ["lr4", "lr4"],
        _ if ends(&["fr4"]) => ["fr4", "fr4"],
        _ if ends(&["dr4"]) => ["dr4", "dr4"],
        _ if ends(&["sr8"]) => ["sr8", "sr8"],
        _ => ["", ""],
    };
    if !standard[0].is_empty() {
        let speed = if gbps == 1. { "1000".to_owned() } else { format!("{gbps}g") };
        let module = standard.iter().find_map(|s| Module::find(&format!("{speed}base-{s}")));
        if let Some(module) = module {
            return Some(Said { kind: Some(cage_of(module).to_owned()), module: Some(module.key) });
        }
    }
    // A cable with its ends fixed on, or an empty cage: the port is known, and no module.
    let attached = ends(&["cr", "cr4", "cr8", "cx1", "dac", "aoc", "x"])
        || words
            .iter()
            .any(|w| w.strip_prefix("cu").is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit())));
    if (in_cage || attached)
        && let Some(cage) = cage(&lower, gbps)
    {
        return Some(Said::bare(cage));
    }
    // Words of somebody's own that we understand stay as they are.
    by_kind(text, false).map(|_| Said::bare(text))
}

/// Whether a word is a standard with this end, such as `10gbasesr` or `1000basetx`.
fn is_base(word: &str, end: &str) -> bool {
    word.split_once("base").is_some_and(|(_, rest)| rest == end)
}

fn gigabits_fc(lower: &str) -> Option<u16> {
    let (before, _) = lower.split_once("gfc")?;
    before.rsplit(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_switches_and_other_programs_say_is_understood() {
        let is = |text: &str, kind: &str, module: Option<&str>| {
            let found = said(text).unwrap_or_else(|| panic!("{text}"));
            assert_eq!((found.kind.as_deref(), found.module), (Some(kind), module), "{text}");
        };
        // As switches print them.
        is("10/100/1000BaseTX", "RJ45", None);
        is("100/1000/2.5G/5G/10GBaseTX", "RJ45", None);
        is("1000BASE-T", "RJ45", None);
        is("10/100/1000BaseTX SFP", "SFP", Some("1000base-t"));
        is("1000BaseSX SFP", "SFP", Some("1000base-sx"));
        is("1000BaseLX SFP", "SFP", Some("1000base-lx"));
        is("SFP-10GBase-SR", "SFP+", Some("10gbase-sr"));
        is("SFP-10GBase-LR", "SFP+", Some("10gbase-lr"));
        is("10Gbase-SR", "SFP+", Some("10gbase-sr"));
        is("SFP-10GBase-CX1", "SFP+", None);
        is("SFP-H10GB-CU3M", "SFP+", None);
        is("QSFP-100G-SR4", "QSFP28", Some("100gbase-sr4"));
        is("QSFP 40G LR4", "QSFP+", Some("40gbase-lr4"));
        is("100GBASE-CR4", "QSFP28", None);
        is("25GBASE-SR", "SFP28", Some("25gbase-sr"));
        // As NetBox has them, by value and by name.
        is("1000base-t", "RJ45", None);
        is("10gbase-t", "RJ45", None);
        is("SFP+ copper module, 10G (10GBASE-T)", "SFP+", Some("10gbase-t"));
        is("2.5gbase-t", "RJ45", None);
        is("1000base-x-sfp", "SFP", None);
        is("10gbase-x-sfpp", "SFP+", None);
        is("25gbase-x-sfp28", "SFP28", None);
        is("40gbase-x-qsfpp", "QSFP+", None);
        is("100gbase-x-qsfp28", "QSFP28", None);
        is("400gbase-x-qsfpdd", "QSFP-DD", None);
        is("400gbase-x-osfp", "OSFP", None);
        is("SFP+ (10GE)", "SFP+", None);
        is("QSFP28 (100GE)", "QSFP28", None);
        is("16gfc-sfpp", "16GFC SFP+", None);
        is("32gfc-sfp28", "32GFC SFP28", None);
        is("iec-60320-c14", "C14 inlet", None);
        is("iec-60320-c19", "C19 outlet", None);
        is("8p8c", "RJ45", None);
        is("lc-upc", "LC", None);
        is("mpo", "MPO", None);
        // As people do.
        is("rj45", "RJ45", None);
        is("lc single-mode", "LC single-mode", None);
        is("USB-C", "USB-C", None);
        for nothing in ["", "--", "unknown", "Virtual", "Not Present", "blue", &"x".repeat(500)] {
            assert_eq!(said(nothing), None, "{nothing}");
        }
    }
}
