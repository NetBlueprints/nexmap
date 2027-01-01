//! A VLAN that got another number, and all that still says the old one.

use std::collections::BTreeSet;

use nexmap_model::{Document, Id};

use crate::colour::parse_vlan_list;

/// What says a VLAN by its number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StillOn {
    pub links: usize,
    pub ports: usize,
    pub networks: usize,
    pub subnets: usize,
}

impl StillOn {
    /// "3 links and 2 ports still use 20", or nothing if nothing does.
    pub fn words(&self, number: u16) -> Option<String> {
        let all = [
            (self.links, "link"),
            (self.ports, "port"),
            (self.networks, "Wi-Fi network"),
            (self.subnets, "subnet"),
        ];
        let sum: usize = all.iter().map(|(n, _)| n).sum();
        let named: Vec<String> = all
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, one)| format!("{n} {one}{}", if n == 1 { "" } else { "s" }))
            .collect();
        let (last, rest) = named.split_last()?;
        let who = if rest.is_empty() { last.clone() } else { format!("{} and {last}", rest.join(", ")) };
        Some(format!("{who} still {} {number}", if sum == 1 { "uses" } else { "use" }))
    }
}

pub fn still_on(document: &Document, number: u16) -> StillOn {
    let has = |text: &Option<String>| text.as_deref().is_some_and(|t| names(t, number));
    let devices = || document.devices.iter();
    StillOn {
        links: document.links.iter().filter(|l| has(&l.vlan) || has(&l.native_vlan)).count(),
        ports: devices()
            .flat_map(|d| &d.interfaces)
            .filter(|p| p.vlan == Some(number) || p.tagged_vlans.contains(&number))
            .count(),
        networks: devices().flat_map(|d| &d.wifi).filter(|w| w.vlan == Some(number.into())).count(),
        subnets: document.subnets.iter().filter(|s| s.vlan_id == Some(number.into())).count(),
    }
}

/// Gives all of them the new number.
pub fn take_along(document: &mut Document, from: u16, to: u16) {
    let links: Vec<Id> = document.links.ids().cloned().collect();
    for id in links {
        document.links.update(id.as_str(), |link| {
            for text in [&mut link.vlan, &mut link.native_vlan].into_iter().flatten() {
                if names(text, from) {
                    *text = renumbered(text, from, to);
                }
            }
        });
    }
    let devices: Vec<Id> = document.devices.ids().cloned().collect();
    for id in devices {
        document.devices.update(id.as_str(), |device| {
            for port in &mut device.interfaces {
                if port.vlan == Some(from) {
                    port.vlan = Some(to);
                }
                if port.tagged_vlans.contains(&from) {
                    let old = std::mem::take(&mut port.tagged_vlans);
                    for one in old.into_iter().map(|v| if v == from { to } else { v }) {
                        if !port.tagged_vlans.contains(&one) {
                            port.tagged_vlans.push(one);
                        }
                    }
                }
            }
            for network in device.wifi.iter_mut().filter(|w| w.vlan == Some(from.into())) {
                network.vlan = Some(to.into());
            }
        });
    }
    let subnets: Vec<Id> = document.subnets.ids().cloned().collect();
    for id in subnets {
        document.subnets.update(id.as_str(), |s| {
            if s.vlan_id == Some(from.into()) {
                s.vlan_id = Some(to.into());
            }
        });
    }
}

/// Whether a list says this number. A wide range such as "1-4094" is for whatever there is, and
/// goes on being right.
fn names(text: &str, number: u16) -> bool {
    parse_vlan_list(text, &BTreeSet::new()).contains(&number)
}

/// "10, 20-22" as "10, 21-22, 30". Parts that have nothing to do with it stay as they were written.
fn renumbered(text: &str, from: u16, to: u16) -> String {
    let is_end = |c: char| matches!(c, ',' | ';' | '/') || c.is_whitespace();
    // Mostly it stands there by itself, and then nothing round it changes.
    if !names(text, to) {
        let swap = |part: &str| match part.trim_end_matches(is_end) {
            one if one.parse() == Ok(from) => part.replacen(one, &to.to_string(), 1),
            _ => part.to_owned(),
        };
        let plain: String = text.split_inclusive(is_end).map(swap).collect();
        if !names(&plain, from) {
            return plain;
        }
    }
    let mut out: Vec<String> = Vec::new();
    // A range may be written with spaces round its dash.
    let joined = text.replace('–', "-").replace(" -", "-").replace("- ", "-");
    for part in joined.split(is_end) {
        if part.is_empty() {
            continue;
        }
        if !names(part, from) {
            out.push(part.to_owned());
            continue;
        }
        let all = parse_vlan_list(part, &BTreeSet::new());
        let run = |rest: Vec<u16>| match rest.as_slice() {
            [] => None,
            [one] => Some(one.to_string()),
            [first, .., last] => Some(format!("{first}-{last}")),
        };
        out.extend(run(all.iter().copied().filter(|v| *v < from).collect()));
        if all.len() == 1 {
            out.push(to.to_string());
        }
        out.extend(run(all.iter().copied().filter(|v| *v > from).collect()));
        if all.len() > 1 {
            out.push(to.to_string());
        }
    }
    let mut seen = BTreeSet::new();
    // It may have been there already.
    out.retain(|part| *part != to.to_string() || seen.insert(part.clone()));
    out.join(", ")
}

#[cfg(test)]
mod tests {
    use nexmap_model::{Interface, Subnet, Wifi};

    use super::*;
    use crate::testing::design;

    #[test]
    fn a_list_changes_only_where_it_says_the_number() {
        for (text, wanted) in [
            ("20", "30"),
            ("10, 20", "10, 30"),
            ("10;20 40", "10;30 40"),
            ("vlan 20", "vlan 30"),
            ("19-21", "19, 21, 30"),
            ("18 - 20", "18-19, 30"),
            ("20, 30", "30"),
            ("20-20", "30"),
        ] {
            assert_eq!(renumbered(text, 20, 30), wanted, "{text}");
        }
        for text in ["1-4094", "120, 200", "", "twenty"] {
            assert!(!names(text, 20), "{text}");
        }
    }

    #[test]
    fn all_that_says_the_number_goes_along_and_nothing_else() {
        let mut doc = design("switch:a switch:b switch:c", "a-b b-c");
        let links: Vec<Id> = doc.links.ids().cloned().collect();
        doc.links.update(links[0].as_str(), |l| {
            (l.vlan, l.native_vlan) = (Some("10, 20".into()), Some("20".into()));
        });
        doc.links.update(links[1].as_str(), |l| l.vlan = Some("1-4094".into()));
        doc.devices.update("a", |d| {
            let access = Interface { vlan: Some(20), ..Interface::new("1") };
            let trunk = Interface { vlan: Some(1), tagged_vlans: vec![20, 30], ..Interface::new("2") };
            d.interfaces = vec![access, trunk, Interface { vlan: Some(200), ..Interface::new("3") }];
            d.wifi = vec![Wifi::new("Office", Some(20))];
        });
        doc.subnets.insert(Subnet { vlan_id: Some(20), ..Subnet::new("10.0.20.0/24") });
        let still = still_on(&doc, 20);
        assert_eq!(still, StillOn { links: 1, ports: 2, networks: 1, subnets: 1 });
        assert_eq!(
            still.words(20).as_deref(),
            Some("1 link, 2 ports, 1 Wi-Fi network and 1 subnet still use 20")
        );
        take_along(&mut doc, 20, 30);
        assert_eq!(still_on(&doc, 20), StillOn::default());
        assert_eq!(still_on(&doc, 20).words(20), None);
        assert_eq!(still_on(&doc, 30), StillOn { links: 1, ports: 2, networks: 1, subnets: 1 });
        let link = doc.links.get(links[0].as_str()).unwrap();
        assert_eq!((link.vlan.as_deref(), link.native_vlan.as_deref()), (Some("10, 30"), Some("30")));
        assert_eq!(doc.links.get(links[1].as_str()).unwrap().vlan.as_deref(), Some("1-4094"));
        let ports = &doc.devices.get("a").unwrap().interfaces;
        assert_eq!((ports[1].tagged_vlans.as_slice(), ports[2].vlan), (&[30][..], Some(200)));
    }

    #[test]
    fn one_thing_uses_and_two_use() {
        let one = StillOn { ports: 1, ..Default::default() };
        assert_eq!(one.words(7).as_deref(), Some("1 port still uses 7"));
    }
}
