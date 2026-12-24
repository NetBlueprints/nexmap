//! Juniper Junos as `set` commands, in the style of current EX and QFX switches.

use std::{collections::HashSet, net::IpAddr};

use super::{
    facts::{Facts, Port, PortKind, Switching},
    sanitise,
    syntax::Role,
    vlans,
    writer::{
        BAD_VLAN, BOTH, Header, NO_LIST, NO_MODE, NO_VLAN, PortNames, Writer, label, no_address, parents,
        vlan_names,
    },
};

fn is_port(name: &str) -> bool {
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let (name, unit) = name.split_once('.').map_or((name, None), |(n, u)| (n, Some(u)));
    if !unit.is_none_or(digits) {
        return false;
    }
    if matches!(name, "lo0" | "vme") {
        return true;
    }
    if ["ae", "reth", "em", "fxp", "me"].iter().any(|p| name.strip_prefix(p).is_some_and(digits)) {
        return true;
    }
    let slot = ["fe-", "ge-", "mge-", "xe-", "et-"].iter().find_map(|p| name.strip_prefix(p));
    slot.is_some_and(|slot| {
        let (slot, lane) = slot.split_once(':').map_or((slot, None), |(s, l)| (s, Some(l)));
        slot.split('/').count() == 3 && slot.split('/').chain(lane).all(digits)
    })
}

fn address(w: &mut Writer, port: &Port, base: &str, unit: u32) {
    let Some(a) = port.address else { return };
    let family = if matches!(a.ip, IpAddr::V6(_)) { "inet6" } else { "inet" };
    match a.prefix {
        Some(prefix) => {
            w.line(format!("set interfaces {base} unit {unit} family {family} address {}/{prefix}", a.ip))
        }
        None => w.todo(&format!("address {} has no subnet mask in the design", a.ip), Some(&label(port)), ""),
    }
}

pub(super) fn generate(facts: &Facts, header: &Header) -> Writer {
    let mut w = Writer::new('#');
    w.header(facts, header);
    let hostname = sanitise::hostname(&facts.device.name, 63);
    if hostname.is_empty() {
        w.todo("the device has no usable name for a hostname", None, "");
    } else {
        w.line(format!("set system host-name {hostname}"));
    }
    w.gap();

    let is_switch = facts.role == Role::Switch;
    let names = vlan_names(facts, &["default", "all"], |id| format!("vlan{id}"));
    let vlan_name = |id: u16| match id {
        1 => "default".to_owned(),
        id => names.get(&id).cloned().unwrap_or_else(|| format!("vlan{id}")),
    };
    if is_switch {
        for (id, name) in facts.vlans.iter().filter(|v| v.0 != 1) {
            if name.is_empty() {
                w.todo("the VLAN has no name in the design", Some(&format!("VLAN {id}")), "");
            }
            w.line(format!("set vlans {} vlan-id {id}", vlan_name(*id)));
        }
        w.gap();
    }

    let mut ports = PortNames::new(is_port, "Junos");
    let parents = parents(facts);
    let (mut seen, mut tagged) = (HashSet::new(), HashSet::new());
    for port in &facts.ports {
        let at = label(port);
        if let PortKind::Vlan(vlan) = port.kind {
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
                    if !port.description.is_empty() {
                        w.line(format!("set interfaces irb unit {id} description \"{}\"", port.description));
                    }
                    if port.address.is_none() {
                        w.todo(&no_address(port), Some(&at), "");
                    }
                    address(&mut w, port, "irb", id.into());
                    w.line(format!("set vlans {} l3-interface irb.{id}", vlan_name(id)));
                }
            }
            w.gap();
            continue;
        }

        let (name, mut live) = ports.claim(&mut w, port);
        let base = name.split('.').next().unwrap_or(&name).to_owned();
        let (unit, vlan) = match &port.kind {
            PortKind::Sub { vlan, unit, .. } => (Some(*unit), *vlan),
            _ => (None, None),
        };
        if unit.is_some() && vlan.is_none() {
            w.todo(NO_VLAN, Some(&at), "");
            live = false;
        }
        let is_parent = port.is_physical() && parents.contains(&base.to_lowercase());
        let first_tag = vlan.is_some() && live && tagged.insert(base.clone());
        w.block(live, |w| {
            w.port_todos(port, port.is_physical() && is_switch && !is_parent, "");
            if !port.description.is_empty() {
                let unit = unit.map_or(String::new(), |u| format!(" unit {u}"));
                let text: String = port.description.chars().take(200).collect();
                w.line(format!("set interfaces {base}{unit} description \"{}\"", text.trim()));
            }
            if let (Some(unit), Some(vlan)) = (unit, vlan) {
                if first_tag {
                    w.line(format!("set interfaces {base} vlan-tagging"));
                }
                w.line(format!("set interfaces {base} unit {unit} vlan-id {vlan}"));
            }
            if port.address.is_some() {
                if port.is_physical() && port.switching.is_some() && is_switch {
                    w.todo(BOTH, Some(&at), "");
                }
                address(w, port, &base, unit.unwrap_or(0));
            } else if is_parent {
                // Its units carry the addresses.
            } else if port.is_physical() && is_switch {
                let family = format!("set interfaces {base} unit 0 family ethernet-switching");
                match &port.switching {
                    None => w.todo(NO_MODE, Some(&at), ""),
                    Some(Switching::Access(id)) => {
                        w.line(format!("{family} interface-mode access"));
                        w.line(format!("{family} vlan members {id}"));
                    }
                    Some(Switching::Trunk { allowed, native }) => {
                        w.line(format!("{family} interface-mode trunk"));
                        if let Some(native) = native {
                            w.line(format!("set interfaces {base} native-vlan-id {native}"));
                        }
                        match allowed {
                            Some(allowed) => allowed.iter().for_each(|r| {
                                w.line(format!("{family} vlan members {}", vlans::format(&[*r])))
                            }),
                            None => w.todo(NO_LIST, Some(&at), ""),
                        }
                    }
                }
            } else {
                w.todo(&no_address(port), Some(&at), "");
            }
        });
        w.gap();
    }
    if let Some(ip) = facts.gateway {
        w.line(format!("set routing-options static route 0.0.0.0/0 next-hop {ip}"));
    }
    w.unlisted(facts);
    w.rest(facts);
    w
}
