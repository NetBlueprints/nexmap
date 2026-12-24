//! Netplan YAML for Linux servers.

use nexmap_engine::ip::Cidr;

use super::{
    facts::{Facts, Port, PortKind, Switching, is_controller},
    sanitise, vlans,
    writer::{Header, NO_VLAN, PortNames, Writer, label},
};

/// Names as udev gives them, in lower case. The kernel allows 15 characters.
fn is_port(name: &str) -> bool {
    let (base, vlan) = name.split_once('.').map_or((name, None), |(n, v)| (n, Some(v)));
    let known =
        ["en", "eth", "em", "ib", "wl", "lo", "bond", "br", "team"].iter().any(|p| base.starts_with(p));
    // Older names for add-in cards: "p1p1".
    let card = base.strip_prefix('p').is_some_and(|r| {
        let rest = r.trim_start_matches(|c: char| c.is_ascii_digit());
        rest.len() < r.len() && rest.starts_with('p')
    });
    (2..=15).contains(&name.len())
        && (known || card)
        && base.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
        && vlan.is_none_or(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
}

struct Ports<'a> {
    facts: &'a Facts<'a>,
    names: PortNames,
    /// Names of the ports a VLAN may hang off.
    bases: Vec<String>,
    routed: bool,
}

impl Ports<'_> {
    fn write(&mut self, w: &mut Writer, port: &Port) {
        let at = label(port);
        let (name, live) = self.names.claim(w, port);
        let sub = match &port.kind {
            PortKind::Sub { vlan, parent, .. } => Some((*vlan, sanitise::port_name(parent))),
            _ => None,
        };
        let has_parent =
            sub.as_ref().is_none_or(|(_, parent)| self.bases.contains(parent) && is_port(parent));
        if !has_parent {
            w.todo("its parent port is not in the design, so its lines are commented out", Some(&at), "");
        }
        let has_tag = sub.as_ref().is_none_or(|(vlan, _)| vlan.is_some());
        if !has_tag {
            w.todo(NO_VLAN, Some(&at), "");
        }
        let live = live && has_parent && has_tag;
        w.block(live, |w| {
            let address = port.address.and_then(|a| Some((a.ip, a.prefix?)));
            let empty = address.is_none() && sub.is_none();
            w.line(format!("    \"{name}\":{}", if empty { " {}" } else { "" }));
            if !port.description.is_empty() {
                w.comment(&port.description, "      ");
            }
            w.port_todos(port, false, "      ");
            if let Some(Switching::Trunk { allowed, .. }) = &port.switching {
                let text = match allowed {
                    Some(list) => format!(
                        "the port is a trunk for VLANs {}; add the ones this server uses under \"vlans\"",
                        vlans::format(&list[..list.len().min(16)])
                    ),
                    None => "the port is a trunk; add the VLANs this server uses under \"vlans\"".into(),
                };
                w.todo(&text, Some(&at), "      ");
            }
            if let Some((vlan, parent)) = &sub {
                w.line(format!("      id: {}", vlan.map_or("VLAN-ID".into(), |v| v.to_string())));
                w.line(format!("      link: \"{parent}\""));
            }
            let Some((ip, prefix)) = address else {
                let text = match port.address {
                    None => "the port has no address in the design".into(),
                    Some(a) => format!("address {} has no subnet mask in the design", a.ip),
                };
                return w.todo(&text, Some(&at), "      ");
            };
            w.line("      addresses:");
            w.line(format!("        - \"{ip}/{prefix}\""));
            let gateway = self.facts.gateway.filter(|_| !self.routed);
            if let Some(gateway) = gateway.filter(|g| Cidr::new(ip, prefix).is_some_and(|c| c.contains(*g))) {
                w.line("      routes:");
                w.line("        - to: \"0.0.0.0/0\"");
                w.line(format!("          via: \"{gateway}\""));
                // A block that is commented out has not set the route.
                self.routed = live;
            }
        });
    }
}

pub(super) fn generate(facts: &Facts, header: &Header) -> Writer {
    let mut w = Writer::new('#');
    w.header(facts, header);
    let hostname = sanitise::hostname(&facts.device.name, 63);
    if hostname.is_empty() {
        w.todo("the device has no usable name for a hostname", None, "");
    } else {
        w.comment("Netplan does not set the hostname. Run this once instead:", "");
        w.comment(&format!("hostnamectl set-hostname {hostname}"), "");
    }
    w.gap();

    let (controllers, own): (Vec<&Port>, Vec<&Port>) =
        facts.ports.iter().partition(|p| is_controller(&p.name));
    let (subs, nics): (Vec<&Port>, Vec<&Port>) =
        own.into_iter().partition(|p| matches!(p.kind, PortKind::Sub { .. }));
    let bases: Vec<String> = nics.iter().map(|p| sanitise::port_name(&p.name)).collect();
    let usable = bases.iter().any(|n| is_port(n));
    let mut ports = Ports { facts, names: PortNames::new(is_port, "Linux"), bases, routed: false };

    w.line("network:");
    w.line("  version: 2");
    w.line(if usable { "  ethernets:" } else { "  ethernets: {}" });
    if nics.is_empty() {
        w.todo("the design has no ports for this server", None, "    ");
    }
    nics.iter().for_each(|p| ports.write(&mut w, p));
    if !subs.is_empty() {
        let live = subs.iter().any(|p| {
            let PortKind::Sub { vlan: Some(_), parent, .. } = &p.kind else { return false };
            is_port(&sanitise::port_name(&p.name)) && ports.bases.contains(&sanitise::port_name(parent))
        });
        w.block(live, |w| w.line("  vlans:"));
        subs.iter().for_each(|p| ports.write(&mut w, p));
    }
    w.gap();
    if let Some(gateway) = facts.gateway.filter(|_| !ports.routed) {
        w.todo(&format!("default gateway {gateway} is not set: no port above is in its subnet"), None, "");
    }
    for port in controllers {
        w.comment(&format!("{} is the out-of-band controller; set its address there.", label(port)), "");
    }
    if facts.ports.iter().any(|p| p.address.is_some()) {
        w.todo("the diagram does not record DNS servers", None, "");
    }
    w.rest(facts);
    w
}
