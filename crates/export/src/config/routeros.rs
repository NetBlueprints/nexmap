//! MikroTik RouterOS 7: one bridge with VLAN filtering, as a script to review.

use std::{
    collections::{BTreeSet, HashSet},
    net::IpAddr,
};

use super::{
    facts::{Facts, Port, PortKind, Switching},
    sanitise,
    vlans::{self, Range},
    writer::{BAD_VLAN, BOTH, Header, NO_VLAN, PortNames, Writer, label, parents, vlan_names},
};

/// Physical ports, which RouterOS knows by their factory names.
fn is_port(name: &str) -> bool {
    const KINDS: [&str; 12] = [
        "ether",
        "combo",
        "sfp-sfpplus",
        "sfpplus",
        "sfp28",
        "sfp56",
        "sfp",
        "qsfpplus",
        "qsfp28",
        "qsfp56",
        "qsfp",
        "sfp-sfp",
    ];
    if name == "lo" {
        return true;
    }
    let (base, unit) = name.split_once('.').map_or((name, None), |(n, u)| (n, Some(u)));
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    unit.is_none_or(digits)
        && KINDS.iter().filter_map(|k| base.strip_prefix(k)).any(|rest| {
            rest.ends_with(|c: char| c.is_ascii_digit())
                && rest.bytes().all(|b| b.is_ascii_digit() || b == b'-')
        })
}

const BRIDGE: &str = "bridge1";

struct Member {
    port: String,
    tagged: Vec<Range>,
    untagged: Vec<Range>,
}

type BridgeVlan = (Range, Vec<String>, Vec<String>);

/// RouterOS lists ports for each VLAN, not VLANs for each port. The numbers are cut
/// wherever some port's membership changes, so that a range stays one line however
/// wide it is.
fn bridge_vlans(members: &[Member]) -> Vec<BridgeVlan> {
    let ranges = members.iter().flat_map(|m| m.tagged.iter().chain(&m.untagged));
    let cuts: BTreeSet<u16> = ranges.flat_map(|(low, high)| [*low, high + 1]).collect();
    let cuts: Vec<u16> = cuts.into_iter().collect();
    cuts.windows(2)
        .filter_map(|w| {
            let on = |id| move |m: &&Member| vlans::contains(&m.untagged, id);
            let names = |list: Vec<&Member>| list.into_iter().map(|m| m.port.clone()).collect::<Vec<_>>();
            let untagged = names(members.iter().filter(on(w[0])).collect());
            let tagged = names(
                members
                    .iter()
                    .filter(|m| vlans::contains(&m.tagged, w[0]) && !vlans::contains(&m.untagged, w[0]))
                    .collect(),
            );
            (!tagged.is_empty() || !untagged.is_empty()).then_some(((w[0], w[1] - 1), tagged, untagged))
        })
        .collect()
}

pub(super) fn generate(facts: &Facts, header: &Header) -> Writer {
    let mut w = Writer::new('#');
    w.header(facts, header);
    let hostname = sanitise::hostname(&facts.device.name, 63);
    if hostname.is_empty() {
        w.todo("the device has no usable name for an identity", None, "");
    } else {
        w.line(format!("/system identity set name=\"{hostname}\""));
    }
    w.gap();

    let names = vlan_names(facts, &[], |_| String::new());
    let mut ports = PortNames::new(is_port, "RouterOS");
    let parents = parents(facts);
    let is_parent = |p: &Port| parents.contains(&sanitise::port_name(&p.name).to_lowercase());
    // A port in the bridge cannot carry VLAN interfaces of its own.
    let bridges = |p: &Port| p.is_physical() && p.address.is_none() && p.switching.is_some() && !is_parent(p);
    let bridged = facts.ports.iter().any(|p| bridges(p) || matches!(p.kind, PortKind::Vlan(Some(_))));
    if bridged {
        w.comment("VLAN filtering stays off until the end, so a mistake does not lock you out.", "");
        w.line(format!("/interface bridge add name={BRIDGE} vlan-filtering=no"));
        w.gap();
    }

    let mut members: Vec<Member> = Vec::new();
    let mut addresses: Vec<(&Port, String, bool)> = Vec::new();
    for port in facts.ports.iter().filter(|p| !matches!(p.kind, PortKind::Vlan(_))) {
        let at = label(port);
        let (name, mut live) = ports.claim(&mut w, port);
        let sub = match &port.kind {
            PortKind::Sub { vlan, .. } => Some(*vlan),
            _ => None,
        };
        if sub == Some(None) {
            w.todo(NO_VLAN, Some(&at), "");
            live = false;
        }
        w.block(live, |w| {
            w.port_todos(port, true, "");
            let text: String = port.description.chars().take(200).collect();
            let comment =
                if text.is_empty() { String::new() } else { format!(" comment=\"{}\"", text.trim()) };
            if let Some(vlan) = sub {
                let parent = name.split('.').next().unwrap_or(&name);
                let id = vlan.map_or("VLAN-ID".to_owned(), |v| v.to_string());
                w.line(format!("/interface vlan add name={name} interface={parent} vlan-id={id}{comment}"));
            } else if !comment.is_empty() {
                w.line(format!("/interface ethernet set [ find default-name={name} ]{comment}"));
            }
            match &port.switching {
                Some(switching) if bridges(port) => {
                    let (untagged, frames, tagged) = match switching {
                        Switching::Access(id) => {
                            (Some(*id), " frame-types=admit-only-untagged-and-priority-tagged", Vec::new())
                        }
                        Switching::Trunk { allowed, native } => {
                            let frames =
                                if native.is_none() { " frame-types=admit-only-vlan-tagged" } else { "" };
                            (*native, frames, allowed.clone().unwrap_or_default())
                        }
                    };
                    let pvid = untagged.map_or(String::new(), |id| format!(" pvid={id}"));
                    w.line(format!(
                        "/interface bridge port add bridge={BRIDGE} interface={name}{pvid}{frames}"
                    ));
                    if matches!(switching, Switching::Trunk { allowed: None, .. }) {
                        w.todo("the trunk lists no VLANs in the design", Some(&at), "");
                    }
                    if live {
                        let untagged = untagged.map(|id| (id, id)).into_iter().collect();
                        members.push(Member { port: name.clone(), tagged, untagged });
                    }
                }
                Some(_) if port.address.is_some() => w.todo(BOTH, Some(&at), ""),
                None if port.is_physical() && port.address.is_none() && port.linked && !is_parent(port) => {
                    w.todo("access VLAN, trunk or address is not set in the design", Some(&at), "");
                }
                _ => {}
            }
        });
        if port.address.is_some() {
            addresses.push((port, name, live));
        }
        w.gap();
    }

    let mut seen = HashSet::new();
    for port in &facts.ports {
        let PortKind::Vlan(vlan) = port.kind else { continue };
        let at = label(port);
        match vlan {
            None => w.todo(BAD_VLAN, Some(&at), ""),
            Some(id) if !seen.insert(id) => {
                w.todo("another port has the same name, so it is left out", Some(&at), "");
            }
            Some(id) => {
                if let Some(note) = &port.note {
                    w.comment(note, "");
                }
                w.port_todos(port, false, "");
                w.line(format!("/interface vlan add name=vlan{id} interface={BRIDGE} vlan-id={id}"));
                members.push(Member { port: BRIDGE.into(), tagged: vec![(id, id)], untagged: Vec::new() });
                if port.address.is_some() {
                    addresses.push((port, format!("vlan{id}"), true));
                } else {
                    w.todo("the interface has no address in the design", Some(&at), "");
                }
            }
        }
    }
    w.gap();

    for (ids, tagged, untagged) in bridge_vlans(&members) {
        let list = |key: &str, on: &[String]| {
            if on.is_empty() { String::new() } else { format!(" {key}={}", on.join(",")) }
        };
        let name = vlans::single(&[ids]).and_then(|id| names.get(&id));
        w.line(format!(
            "/interface bridge vlan add bridge={BRIDGE} vlan-ids={}{}{}{}",
            vlans::format(&[ids]),
            list("tagged", &tagged),
            list("untagged", &untagged),
            name.map_or(String::new(), |n| format!(" comment=\"{n}\"")),
        ));
    }
    w.gap();

    for (port, name, live) in addresses {
        let Some(a) = port.address else { continue };
        w.block(live, |w| match a.prefix {
            Some(prefix) => {
                let family = if matches!(a.ip, IpAddr::V6(_)) { "ipv6" } else { "ip" };
                w.line(format!("/{family} address add address={}/{prefix} interface={name}", a.ip));
            }
            None => {
                w.todo(&format!("address {} has no subnet mask in the design", a.ip), Some(&label(port)), "")
            }
        });
    }
    if let Some(ip) = facts.gateway {
        w.line(format!("/ip route add dst-address=0.0.0.0/0 gateway={ip}"));
    }
    if bridged {
        w.gap();
        w.todo(
            "VLAN filtering is off, so VLANs are not separated yet; check the VLANs above, then turn it on",
            None,
            "",
        );
        w.comment(&format!("/interface bridge set {BRIDGE} vlan-filtering=yes"), "");
    }
    w.rest(facts);
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_is_split_only_where_membership_changes() {
        let member = |port: &str, tagged, untagged| Member { port: port.into(), tagged, untagged };
        let rows = bridge_vlans(&[
            member("ether1", vec![(1, 4094)], vec![]),
            member("ether2", vec![], vec![(10, 10)]),
        ]);
        let one = |t: &str| vec![t.to_owned()];
        assert_eq!(
            rows,
            [
                ((1, 9), one("ether1"), vec![]),
                ((10, 10), one("ether1"), one("ether2")),
                ((11, 4094), one("ether1"), vec![]),
            ]
        );
    }

    #[test]
    fn factory_names_are_known() {
        for name in ["ether1", "sfp-sfpplus1", "qsfp28-1-1", "combo1", "sfp-sfpplus1.10", "lo"] {
            assert!(is_port(name), "{name}");
        }
        for name in ["ether", "Gi1/0/1", "ether1x", "bridge1", "ether1.x"] {
            assert!(!is_port(name), "{name}");
        }
    }
}
