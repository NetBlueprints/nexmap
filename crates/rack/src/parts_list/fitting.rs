//! Which size of a kind a line asks for: its ports, its PoE, its VA or watts, and its height.

use std::sync::LazyLock;

use regex::Regex;

use super::{COLON_TAIL, COMMA_TAIL, PORTS, may_be_ports, stated_height, stated_watts};
use crate::catalogue::{Gear, gear};

/// The sizes that one kind comes in.
const SIZES: [&[&str]; 8] = [
    &["sw-4", "sw-8", "sw-16", "sw-24", "sw-48", "sw-24-up", "sw-48-up"],
    &["patch-12", "patch-24", "patch-48", "patch-48-2u"],
    &["patch-24-angled", "patch-48-angled"],
    &["fibre-12", "fibre", "fibre-48", "fibre-144"],
    &["ups-1u", "ups", "ups-3u", "ups-6u"],
    &["pdu", "pdu-half", "pdu-full", "pdu-1u", "pdu-2u"],
    &["server-1u", "server-2u", "server-4u"],
    &["nas-1u", "nas-2u"],
];

pub(super) static VA: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(\d{1,3}(?:[ ,.]\d{3})+|\d+(?:[.,]\d+)?)\s*(k?)va\b").expect("the pattern is valid")
});
pub(super) static OUTLETS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(\d{1,2})\s*-?\s*(?:outlets?|sockets?|ways?)\b").expect("the pattern is valid")
});
pub(super) static BAYS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(\d{1,3})\s*-?\s*(?:bays?|disks?|drives?)\b").expect("the pattern is valid")
});
static NO_POE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(?:no|non|without)[\s-]*poe\b").expect("the pattern is valid"));

/// The kVA that a text says first.
pub(super) fn kva(text: &str) -> Option<f64> {
    let found = VA.captures(text)?;
    let (number, kilo) = (&found[1], !found[2].is_empty());
    let whole = number.len() > 4 && !kilo;
    let number: String =
        if whole { number.chars().filter(char::is_ascii_digit).collect() } else { number.replace(',', ".") };
    let value: f64 = number.parse().ok()?;
    Some(if kilo { value } else { value / 1000. }).filter(|v| *v > 0.)
}

/// What a line says of the size.
struct Asked {
    ports: Option<usize>,
    bays: Option<usize>,
    poe: bool,
    kva: Option<f64>,
    watts: Option<f64>,
    height: Option<i32>,
}

/// Whether a gear has as many ports as were asked for, with its uplinks or without.
pub(super) fn has_ports(gear: &Gear, ports: usize) -> bool {
    gear.ports == ports || gear.ports - gear.uplink_count().min(gear.ports) == ports
}

fn gear_bays(gear: &Gear) -> Option<usize> {
    BAYS.captures(gear.label)?[1].parse().ok()
}

pub(super) fn has_bays(gear: &Gear, bays: usize) -> bool {
    gear_bays(gear) == Some(bays)
}

impl Asked {
    fn of(text: &str, kind: &str) -> Self {
        let number = |pattern: &Regex, at: usize| pattern.captures(text)?.get(at)?.as_str().parse().ok();
        let is_strip = kind.starts_with("pdu");
        let is_ups = kind.starts_with("ups");
        let is_nas = kind.starts_with("nas");
        // "Patch panel, 24" gives its ports.
        let behind = || {
            [&*COMMA_TAIL, &*COLON_TAIL].into_iter().find_map(|tail| {
                let found = tail.captures(text)?;
                may_be_ports(&found[1]).then(|| found[2].parse().ok()).flatten()
            })
        };
        let counted = kind.starts_with("sw-") || kind.contains("patch") || kind.starts_with("fibre");
        Self {
            ports: if is_strip { number(&OUTLETS, 1) } else { number(&PORTS, 1) }
                .or_else(|| if counted { behind() } else { None }),
            bays: is_nas.then(|| number(&BAYS, 1)).flatten(),
            poe: kind.starts_with("sw-")
                && text.split(|c: char| !c.is_alphanumeric()).any(|w| w == "poe")
                && !NO_POE.is_match(text),
            kva: is_ups.then(|| kva(text)).flatten(),
            watts: is_ups.then(|| stated_watts(text)).flatten(),
            height: stated_height(text),
        }
    }

    /// How far a gear is from it, the most important first. All 0 where it fits.
    fn distance(&self, gear: &Gear) -> [f64; 3] {
        let apart = |a: f64, b: f64| (a.max(0.1) / b.max(0.1)).ln().abs();
        // Nor is PoE taken where nobody has said it.
        let poe = gear.key.starts_with("sw-") && self.poe != gear.label.contains("PoE");
        let height = self.height.map_or(0., |h| f64::from((h - gear.span).abs()));
        let size = match (self.ports, self.bays, self.kva, self.watts) {
            (Some(ports), ..) if has_ports(gear, ports) => 0.,
            // Too few are no help, so the next larger one is nearer than any smaller one.
            (Some(ports), ..) => {
                apart(ports as f64, gear.ports as f64) + if gear.ports < ports { 10. } else { 0. }
            }
            (_, Some(bays), ..) => match gear_bays(gear) {
                Some(own) if own == bays => 0.,
                Some(own) => apart(bays as f64, own as f64) + if own < bays { 10. } else { 0. },
                None => 10.,
            },
            (_, _, Some(asked), _) => kva(gear.label).map_or(10., |own| apart(asked, own)),
            (_, _, _, Some(asked)) => gear.output_watts.map_or(10., |own| apart(asked, own)),
            _ => 0.,
        };
        // A strip on the rail has a length, and no height in units.
        let height = if gear.rail && self.height.is_some() { 99. } else { height };
        if self.kva.is_some() { [f64::from(poe), size, height] } else { [f64::from(poe), height, size] }
    }

    /// Whether what was asked for is what is taken. A height is taken over as it stands, and so are
    /// the watts of a UPS.
    fn is_met(&self, gear: &Gear) -> bool {
        let [poe, a, b] = self.distance(gear);
        let size = if self.kva.is_some() { a } else { b };
        let is_rail = gear.rail && self.height.is_some();
        poe == 0.
            && !is_rail
            && (size < 1e-6 || self.ports.is_none() && self.bays.is_none() && self.kva.is_none())
    }
}

/// The size of this kind that the words ask for, or the nearest there is, and whether it fits them.
pub(super) fn sized(found: &'static Gear, text: &str) -> (&'static Gear, bool) {
    let asked = Asked::of(text, found.key);
    let sizes = SIZES.iter().find(|all| all.contains(&found.key)).copied().unwrap_or_default();
    let mut best = found;
    for other in sizes.iter().filter_map(|key| gear(key)) {
        if asked.distance(other).partial_cmp(&asked.distance(best)).is_some_and(|o| o.is_lt()) {
            best = other;
        }
    }
    (best, asked.is_met(best))
}
