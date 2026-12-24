//! The three syntaxes made of "interface" and indented lines: Cisco IOS and
//! IOS-XE, Arista EOS and Aruba AOS-CX. They differ in words, not in shape.

use std::{collections::HashSet, net::IpAddr};

use nexmap_engine::ip::Cidr;

use super::{
    facts::{Address, Facts, Port, PortKind, Switching},
    sanitise,
    syntax::Role,
    vlans,
    writer::{
        BAD_VLAN, BOTH, Header, NO_LIST, NO_MODE, NO_VLAN, PortNames, Writer, label, no_address, parents,
        vlan_names,
    },
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Dialect {
    Ios,
    Eos,
    Cx,
}

use Dialect::*;

/// Whether a name is one of `kinds`, short forms included, followed by numbers
/// such as "1/0/1", "1/1:2" or "0/0.10".
fn is_interface(name: &str, kinds: &[&str]) -> bool {
    let at = name.find(|c: char| c.is_ascii_digit()).unwrap_or(name.len());
    let (kind, number) = name.split_at(at);
    let kind = kind.to_ascii_lowercase();
    let letters = kind.len() > 1 && kind.starts_with(|c: char| c.is_ascii_lowercase());
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let (number, sub) = number.split_once('.').map_or((number, None), |(n, s)| (n, Some(s)));
    let (number, lane) = number.split_once(':').map_or((number, None), |(n, l)| (n, Some(l)));
    let parts: Vec<&str> = number.split('/').collect();
    // "eth0" is a Linux name, and a CLI would read a plain "port1" as Port-channel1.
    let foreign = matches!(name.to_ascii_lowercase().as_str(), "eth0" | "et0") || kind == "port";
    letters
        && !foreign
        && kinds.iter().any(|k| k.starts_with(&kind))
        && parts.len() <= 4
        && parts.into_iter().chain(lane).chain(sub).all(digits)
}

fn ios_port(name: &str) -> bool {
    is_interface(
        name,
        &[
            "ethernet",
            "fastethernet",
            "gigabitethernet",
            "twogigabitethernet",
            "fivegigabitethernet",
            "tengigabitethernet",
            "twentyfivegige",
            "fortygigabitethernet",
            "hundredgige",
            "appgigabitethernet",
            "port-channel",
            "loopback",
            "tunnel",
            "serial",
            "cellular",
        ],
    )
}

fn eos_port(name: &str) -> bool {
    is_interface(name, &["ethernet", "management", "port-channel", "loopback", "tunnel"])
}

fn cx_port(name: &str) -> bool {
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let lower = name.to_ascii_lowercase();
    if lower == "mgmt" || ["lag", "loopback"].iter().any(|p| lower.strip_prefix(p).is_some_and(digits)) {
        return true;
    }
    let (rest, sub) = lower.split_once('.').map_or((lower.as_str(), None), |(n, s)| (n, Some(s)));
    let (rest, lane) = rest.split_once(':').map_or((rest, None), |(n, l)| (n, Some(l)));
    rest.split('/').count() == 3 && rest.split('/').chain(lane).chain(sub).all(digits)
}

impl Dialect {
    fn platform(self) -> &'static str {
        match self {
            Ios => "Cisco IOS",
            Eos => "Arista EOS",
            Cx => "Aruba AOS-CX",
        }
    }

    fn accepts(self) -> fn(&str) -> bool {
        match self {
            Ios => ios_port,
            Eos => eos_port,
            Cx => cx_port,
        }
    }

    /// What follows "interface".
    fn port(self, name: String) -> String {
        if self != Cx {
            return name;
        }
        let lower = name.to_ascii_lowercase();
        for kind in ["lag", "loopback"] {
            if let Some(number) =
                lower.strip_prefix(kind).filter(|n| n.starts_with(|c: char| c.is_ascii_digit()))
            {
                return format!("{kind} {number}");
            }
        }
        lower
    }

    fn vlan_port(self, id: u16) -> String {
        if self == Cx { format!("vlan {id}") } else { format!("Vlan{id}") }
    }

    /// VLANs the platform makes itself, or refuses.
    fn is_built_in(self, id: u16) -> bool {
        id == 1 || self == Ios && (1002..=1005).contains(&id)
    }

    /// Makes a port a routed one, where it is not already.
    fn routed(self, port: &Port, role: Role) -> Option<&'static str> {
        match self {
            _ if !port.is_physical() => None,
            Ios if role != Role::Switch => None,
            Ios | Eos => Some("no switchport"),
            Cx => Some("routing"),
        }
    }

    fn encapsulation(self, vlan: u16) -> String {
        match self {
            Ios => format!("encapsulation dot1Q {vlan}"),
            Eos => format!("encapsulation dot1q vlan {vlan}"),
            Cx => format!("encapsulation dot1q {vlan}"),
        }
    }

    /// Whether a port needs "no shutdown" to come up.
    fn enables(self, port: &Port, role: Role) -> bool {
        port.kind != PortKind::Loopback
            && match self {
                Ios => port.address.is_some() || role == Role::Router && port.linked,
                Eos => false,
                // Not a switch port whose VLAN is unknown: it would come up in VLAN 1.
                Cx => port.address.is_some() || port.switching.is_some() || role == Role::Router,
            }
    }

    fn gateway(self, ip: IpAddr) -> String {
        if self == Ios { format!("ip default-gateway {ip}") } else { format!("ip route 0.0.0.0/0 {ip}") }
    }
}

fn address(w: &mut Writer, d: Dialect, port: &Port, a: Address) {
    let Some(prefix) = a.prefix else {
        w.todo(&format!("address {} has no subnet mask in the design", a.ip), Some(&label(port)), "   ");
        return;
    };
    let verb = match a.ip {
        _ if d == Cx && port.kind == PortKind::Management => "ip static",
        IpAddr::V4(_) => "ip address",
        IpAddr::V6(_) => "ipv6 address",
    };
    match Cidr::new(a.ip, prefix).and_then(|c| c.netmask()).filter(|_| d == Ios) {
        Some(mask) => w.line(format!("   {verb} {} {mask}", a.ip)),
        None => w.line(format!("   {verb} {}/{prefix}", a.ip)),
    }
}

fn switch_port(w: &mut Writer, d: Dialect, port: &Port) {
    if d == Cx {
        w.line("   no routing");
    }
    match &port.switching {
        None => w.todo(NO_MODE, Some(&label(port)), "   "),
        Some(Switching::Access(id)) if d == Cx => w.line(format!("   vlan access {id}")),
        Some(Switching::Access(id)) => {
            w.line("   switchport mode access");
            w.line(format!("   switchport access vlan {id}"));
        }
        Some(Switching::Trunk { allowed, native }) => {
            if d != Cx {
                w.line("   switchport mode trunk");
            }
            if let Some(native) = native {
                let verb = if d == Cx { "vlan trunk native" } else { "switchport trunk native vlan" };
                w.line(format!("   {verb} {native}"));
            }
            let Some(allowed) = allowed else { return w.todo(NO_LIST, Some(&label(port)), "   ") };
            // A CLI cuts off a line that is too long.
            for (i, some) in allowed.chunks(16).enumerate() {
                let verb = match (d, i) {
                    (Cx, _) => "vlan trunk allowed",
                    (_, 0) => "switchport trunk allowed vlan",
                    _ => "switchport trunk allowed vlan add",
                };
                w.line(format!("   {verb} {}", vlans::format(some)));
            }
        }
    }
}

pub(super) fn generate(facts: &Facts, d: Dialect, header: &Header) -> Writer {
    let mut w = Writer::new('!');
    w.header(facts, header);
    let hostname = sanitise::hostname(&facts.device.name, if d == Cx { 32 } else { 63 });
    if hostname.is_empty() {
        w.todo("the device has no usable name for a hostname", None, "");
    } else {
        w.line(format!("hostname {hostname}"));
    }
    w.gap();

    let is_switch = facts.role == Role::Switch;
    let names = vlan_names(facts, &["default"], |_| String::new());
    if is_switch {
        for (id, _) in facts.vlans.iter().filter(|(id, _)| !d.is_built_in(*id)) {
            w.line(format!("vlan {id}"));
            match names.get(id) {
                Some(name) => w.line(format!("   name {name}")),
                None => w.todo("the VLAN has no name in the design", Some(&format!("VLAN {id}")), "   "),
            }
            w.line("   exit");
        }
        w.gap();
    }

    let mut ports = PortNames::new(d.accepts(), d.platform());
    let parents = parents(facts);
    let mut seen = HashSet::new();
    let mut gateway = facts.gateway;
    for port in &facts.ports {
        let at = label(port);
        let (token, mut live) = match port.kind {
            PortKind::Vlan(None) => {
                w.todo(BAD_VLAN, Some(&at), "");
                w.gap();
                continue;
            }
            PortKind::Vlan(Some(id)) => {
                // Two spellings of one VLAN interface must not become two blocks.
                let first = seen.insert(id);
                if !first {
                    w.todo("another port has the same name, so its lines are commented out", Some(&at), "");
                }
                (d.vlan_port(id), first)
            }
            _ => {
                let (name, live) = ports.claim(&mut w, port);
                (d.port(name), live)
            }
        };
        if matches!(port.kind, PortKind::Sub { vlan: None, .. }) {
            w.todo(NO_VLAN, Some(&at), "");
            live = false;
        }
        let is_parent = port.is_physical() && parents.contains(&token.to_lowercase().replace(' ', ""));
        let managed = d == Cx && port.kind == PortKind::Management;
        w.block(live, |w| {
            w.line(format!("interface {token}"));
            if !port.description.is_empty() && !managed {
                let most = if d == Cx { 64 } else { 200 };
                let text: String = port.description.chars().take(most).collect();
                w.line(format!("   description {}", text.trim()));
            }
            if let Some(note) = &port.note {
                w.comment(note, "   ");
            }
            w.port_todos(port, port.is_physical() && is_switch && !is_parent, "   ");
            if let PortKind::Sub { vlan: Some(vlan), .. } = port.kind {
                w.line(format!("   {}", d.encapsulation(vlan)));
            }
            if (port.address.is_some() || is_parent || facts.role == Role::Router)
                && let Some(routed) = d.routed(port, facts.role)
            {
                w.line(format!("   {routed}"));
            }
            if let Some(a) = port.address {
                if port.is_physical() && port.switching.is_some() && is_switch {
                    w.todo(BOTH, Some(&at), "   ");
                }
                address(w, d, port, a);
                if managed && let Some(ip) = gateway.take() {
                    w.line(format!("   default-gateway {ip}"));
                }
            } else if is_parent {
                // Its sub-interfaces carry the addresses.
            } else if port.is_physical() && is_switch {
                switch_port(w, d, port);
            } else {
                w.todo(&no_address(port), Some(&at), "   ");
            }
            if d.enables(port, facts.role) {
                w.line("   no shutdown");
            }
            w.line("   exit");
        });
        w.gap();
    }
    if let Some(ip) = gateway {
        w.line(d.gateway(ip));
    }
    if is_switch && facts.routes {
        w.todo("turn on \"ip routing\" if this switch should route between its networks", None, "");
    }
    w.unlisted(facts);
    w.rest(facts);
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_platform_knows_its_own_ports_and_their_short_forms() {
        for name in ["Gi1/0/1", "GigabitEthernet0/0", "Te1/1/4", "Po3", "Loopback0", "Gi0/0/1.10", "Hu1/0/49"]
        {
            assert!(ios_port(name), "{name}");
        }
        for name in
            ["ge-0/0/1", "Port1", "port2", "eth0", "1/1/1", "G", "Gi", "Gi1/", "Gi1/0/1x", "Gi1/0/1/2/3"]
        {
            assert!(!ios_port(name), "{name}");
        }
        assert!(eos_port("Ethernet1") && eos_port("Et49/1") && eos_port("Ma1") && !eos_port("Gi1/0/1"));
        assert!(
            cx_port("1/1/1")
                && cx_port("1/1/2.10")
                && cx_port("lag5")
                && !cx_port("1/1")
                && !cx_port("1/1/x")
        );
    }
}
