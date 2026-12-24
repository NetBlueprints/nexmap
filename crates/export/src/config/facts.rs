//! What a design says about one device's configuration, before any syntax.
//!
//! It records what the design states, and turns everything the design leaves open
//! into something to do. That becomes a TODO in the output. It never becomes a
//! value that only looks right.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    net::IpAddr,
};

use nexmap_engine::ip::{Cidr, CidrIndex, parse_host, parse_ip_with_prefix};
use nexmap_model::{Device, Document, Id, Interface, Link, LinkMode, PortRef};
use nexmap_rack::trace::Wiring;

use super::{
    sanitise,
    syntax::Role,
    vlans::{self, Range},
};

#[derive(Clone, Copy, Debug)]
struct KnownSubnet {
    cidr: Cidr,
    gateway: Option<IpAddr>,
    vlan: Option<u16>,
}

/// Lookups that every device shares, built once so that a large design stays quick.
pub struct Configs<'a> {
    pub(super) document: &'a Document,
    links: HashMap<&'a Id, Vec<&'a Link>>,
    wiring: Wiring<'a>,
    /// The name the design gives each VLAN, empty when it has none.
    vlans: std::collections::BTreeMap<u16, String>,
    vlan_ids: HashMap<String, u16>,
    subnets: CidrIndex<KnownSubnet>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Address {
    pub ip: IpAddr,
    /// Missing when neither the address nor the IP plan gives one.
    pub prefix: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Switching {
    Access(u16),
    Trunk {
        /// The native VLAN included. `None` when the design lists none.
        allowed: Option<Vec<Range>>,
        native: Option<u16>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PortKind {
    Physical,
    /// A VLAN's own interface. `None` when its number makes no sense.
    Vlan(Option<u16>),
    Loopback,
    /// A sub-interface: its 802.1Q tag, its parent port and the number after the dot.
    Sub {
        vlan: Option<u16>,
        parent: String,
        unit: u32,
    },
    Management,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Todo {
    pub text: String,
    /// Only matters where the port is a switch port.
    pub switching: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Port {
    /// As the design writes it, untrusted. Empty for a VLAN interface that the IP
    /// plan implies.
    pub name: String,
    pub kind: PortKind,
    /// The far end in plain words, already safe: "to core-sw Gi1/0/1".
    pub description: String,
    pub linked: bool,
    pub switching: Option<Switching>,
    pub address: Option<Address>,
    pub todos: Vec<Todo>,
    /// Where an implied value came from, already safe.
    pub note: Option<String>,
}

impl Port {
    pub fn vlan(&self) -> Option<u16> {
        match self.kind {
            PortKind::Vlan(vlan) | PortKind::Sub { vlan, .. } => vlan,
            _ => None,
        }
    }

    pub fn is_physical(&self) -> bool {
        self.kind == PortKind::Physical
    }
}

/// Everything the generators read.
pub(super) struct Facts<'a> {
    pub device: &'a Device,
    pub project: &'a str,
    pub role: Role,
    pub ports: Vec<Port>,
    /// Ports with nothing recorded, already safe.
    pub unused: Vec<String>,
    /// In order, each with its name as the design writes it.
    pub vlans: Vec<(u16, String)>,
    /// The management address when no port or VLAN could be found for it, and why.
    pub unplaced: Option<(Address, String)>,
    pub gateway: Option<IpAddr>,
    /// VLANs its trunks carry that the design never lists: "40-50".
    pub unlisted: Option<String>,
    /// It holds more than one address, or a routed port, so it probably routes.
    pub routes: bool,
    pub todos: Vec<String>,
}

/// The number at the end of `text`, when there is nothing else after `lead`.
fn trailing_number(text: &str) -> Option<u32> {
    (1..=5)
        .contains(&text.len())
        .then(|| text.parse().ok())
        .flatten()
        .filter(|_| text.bytes().all(|b| b.is_ascii_digit()))
}

fn classify(name: &str, role: Role) -> PortKind {
    let lower = name.to_ascii_lowercase();
    for prefix in ["vlan-interface", "vlaninterface", "vlan", "vl", "irb"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            let digits = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '.');
            if let Some(id) = trailing_number(digits) {
                let id = u16::try_from(id).ok().filter(|v| (1..=4094).contains(v));
                return PortKind::Vlan(id);
            }
        }
    }
    let loopback = lower.strip_prefix("loopback").or_else(|| lower.strip_prefix("lo"));
    if loopback.is_some_and(|rest| rest.trim_start().bytes().all(|b| b.is_ascii_digit())) {
        return PortKind::Loopback;
    }
    let numbered =
        |p: &str| lower.strip_prefix(p).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()));
    let managing = ["mgmt", "management", "oob", "vme"].iter().any(|p| lower.starts_with(p))
        || ["ma", "fxp", "me"].into_iter().any(numbered);
    if role != Role::Host && managing {
        return PortKind::Management;
    }
    if let Some((parent, unit)) = name.rsplit_once('.')
        && !parent.is_empty()
        // Unit 0 is Junos for the port itself.
        && let Some(unit) = trailing_number(unit).filter(|u| *u > 0)
    {
        return PortKind::Sub { vlan: None, parent: parent.to_owned(), unit };
    }
    PortKind::Physical
}

/// Out-of-band controllers. An address there belongs to the controller, not to the
/// operating system.
pub(super) fn is_controller(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    ["idrac", "drac", "ilo", "ipmi", "bmc", "imm", "xcc", "cimc"].iter().any(|p| lower.starts_with(p))
}

/// What is at the other end of a port.
struct Far<'a> {
    link: Option<&'a Link>,
    device: &'a Device,
    port: String,
}

fn key(name: &str) -> String {
    name.to_lowercase().split_whitespace().collect()
}

fn trimmed(text: Option<&str>) -> &str {
    text.unwrap_or_default().trim()
}

impl<'a> Configs<'a> {
    pub fn new(document: &'a Document) -> Self {
        let mut links: HashMap<&Id, Vec<&Link>> = HashMap::new();
        for link in document.links.iter().filter(|l| l.source_id != l.target_id) {
            links.entry(&link.source_id).or_default().push(link);
            links.entry(&link.target_id).or_default().push(link);
        }
        let mut names = std::collections::BTreeMap::new();
        let mut ids: HashMap<String, u16> = HashMap::new();
        let mut twice = HashSet::new();
        for vlan in document.vlans.iter() {
            let Some(id) = u16::try_from(vlan.vlan_id).ok().filter(|v| (1..=4094).contains(v)) else {
                continue;
            };
            if names.contains_key(&id) {
                continue;
            }
            let name = vlan.name.trim().to_owned();
            let lower = name.to_lowercase();
            names.insert(id, name);
            if !lower.is_empty() && ids.insert(lower.clone(), id).is_some() {
                twice.insert(lower);
            }
        }
        // A name on two VLANs says neither.
        ids.retain(|name, _| !twice.contains(name));
        let subnets = document
            .subnets
            .iter()
            .filter_map(|s| {
                let cidr = Cidr::parse(&s.cidr)?;
                let gateway = s.gateway.as_deref().and_then(parse_host).filter(|g| cidr.contains(*g));
                let vlan = s.vlan_id.and_then(|v| u16::try_from(v).ok()).filter(|v| (1..=4094).contains(v));
                Some((cidr, KnownSubnet { cidr, gateway, vlan }))
            })
            .collect();
        Self { document, links, wiring: Wiring::new(document), vlans: names, vlan_ids: ids, subnets }
    }

    fn subnet(&self, ip: IpAddr) -> Option<&KnownSubnet> {
        self.subnets.best(ip).map(|(_, s)| s)
    }

    /// "10.0.0.2" or "10.0.0.2/24". The prefix falls back to the subnet's.
    fn address(&self, text: &str) -> Option<Address> {
        let (ip, written) = match parse_ip_with_prefix(text) {
            Some((ip, prefix)) if text.contains('/') => (ip, Some(prefix)),
            _ if text.contains('/') => return None,
            _ => (parse_host(text)?, None),
        };
        // A /0 is every address there is, never one interface's network.
        let prefix = written.filter(|p| *p > 0).or_else(|| self.subnet(ip).map(|s| s.cidr.prefix()));
        Some(Address { ip, prefix })
    }

    /// The switch-port settings that the links and the port itself record.
    fn switching(&self, port: Option<&Interface>, links: &[&Link]) -> (Option<Switching>, Vec<Todo>) {
        let mut todos = Vec::new();
        let mut note = |text: String| todos.push(Todo { text, switching: true });
        let own = port.and_then(|p| p.vlan).filter(|v| (1..=4094).contains(v));
        let mut carried = Vec::new();
        for link in links {
            let text = trimmed(link.vlan.as_deref());
            let (ranges, complete) = vlans::parse(text, &self.vlan_ids);
            if !complete {
                note(format!(
                    "the link's VLAN list \"{}\" could not be read in full",
                    sanitise::text(text, 60)
                ));
            }
            carried.extend(ranges);
        }
        let carried = vlans::merge(carried);
        let single = vlans::single(&carried);
        let has = |mode: LinkMode| links.iter().any(|l| l.mode.as_ref() == Some(&mode));
        let (trunk, access) = (has(LinkMode::Trunk), has(LinkMode::Access));
        if trunk && access {
            note("its links disagree on access or trunk".into());
        }
        let several = !carried.is_empty() && single.is_none();
        if trunk || !access && several {
            if !trunk {
                note("the link lists several VLANs but is not marked as a trunk".into());
            }
            let mut natives = BTreeSet::new();
            for link in links {
                let text = trimmed(link.native_vlan.as_deref());
                if text.is_empty() {
                    continue;
                }
                match vlans::single(&vlans::parse(text, &self.vlan_ids).0) {
                    Some(id) => {
                        natives.insert(id);
                    }
                    None => {
                        note(format!("the native VLAN \"{}\" could not be read", sanitise::text(text, 30)))
                    }
                }
            }
            if natives.len() > 1 {
                note("its links disagree on the native VLAN".into());
            }
            let native = match natives.len() {
                0 => own,
                1 => natives.first().copied(),
                _ => None,
            };
            let allowed = (!carried.is_empty()).then(|| {
                // A native VLAN only passes when the trunk carries it.
                vlans::merge(carried.into_iter().chain(native.map(|n| (n, n))))
            });
            return (Some(Switching::Trunk { allowed, native }), todos);
        }
        if let Some(own) = own {
            if let Some(single) = single.filter(|s| *s != own) {
                note(format!("the port says VLAN {own} but its link says VLAN {single}"));
            }
            return (Some(Switching::Access(own)), todos);
        }
        if several {
            note("the link is marked access but lists several VLANs".into());
        }
        (single.map(Switching::Access), todos)
    }

    pub(super) fn facts(&self, device: &'a Device) -> Facts<'a> {
        let role = Role::of(&device.device_type);
        let mut todos = Vec::new();
        let by_id: HashMap<&Id, usize> =
            device.interfaces.iter().enumerate().rev().map(|(i, p)| (&p.id, i)).collect();
        let by_name: HashMap<String, usize> = device
            .interfaces
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, p)| !p.name.trim().is_empty())
            .map(|(i, p)| (key(&p.name), i))
            .collect();

        // Where each link lands: on the port it names by id, else on the name typed
        // at its end, which may be of a port the device does not list.
        let mut ends: Vec<Vec<Far>> = device.interfaces.iter().map(|_| Vec::new()).collect();
        let mut typed: Vec<(String, String, Vec<Far>)> = Vec::new();
        for link in self.links.get(&device.id).into_iter().flatten() {
            let is_source = link.source_id == device.id;
            let (near, near_iface, near_name, far, far_iface, far_name) = if is_source {
                (
                    &link.source_id,
                    &link.source_iface_id,
                    &link.source_interface,
                    &link.target_id,
                    &link.target_iface_id,
                    &link.target_interface,
                )
            } else {
                (
                    &link.target_id,
                    &link.target_iface_id,
                    &link.target_interface,
                    &link.source_id,
                    &link.source_iface_id,
                    &link.source_interface,
                )
            };
            debug_assert_eq!(near, &device.id);
            let Some(peer) = self.document.devices.get(far.as_str()) else { continue };
            let named = far_iface.as_ref().and_then(|i| peer.interface(i.as_str())).map(|p| p.name.trim());
            let port = named.filter(|n| !n.is_empty()).unwrap_or(trimmed(far_name.as_deref())).to_owned();
            let end = Far { link: Some(link), device: peer, port };
            let label = trimmed(near_name.as_deref());
            let own = near_iface.as_ref().and_then(|i| by_id.get(i)).or_else(|| by_name.get(&key(label)));
            if let Some(own) = own {
                ends[*own].push(end);
            } else if label.is_empty() {
                let name = sanitise::text(&peer.name, 120);
                let name = if name.is_empty() { "an unnamed device" } else { &name };
                todos.push(format!("the link to {name} has no port on this device"));
            } else if let Some(found) = typed.iter_mut().find(|t| t.0 == key(label)) {
                found.2.push(end);
            } else {
                typed.push((key(label), label.to_owned(), vec![end]));
            }
        }
        // The rack's patching fills in a far end that the diagram lacks.
        for (port, ends) in device.interfaces.iter().zip(&mut ends) {
            let start = PortRef { device_id: device.id.clone(), iface_id: port.id.clone() };
            if self.wiring.cables_on(&start).is_empty() {
                continue;
            }
            let trace = self.wiring.trace(&start);
            let Some(far) = trace.far_end().filter(|f| f.device_id != device.id) else { continue };
            let Some(peer) = self.document.devices.get(far.device_id.as_str()) else { continue };
            let name =
                peer.interface(far.iface_id.as_str()).map_or(String::new(), |p| p.name.trim().to_owned());
            if ends.is_empty() {
                ends.push(Far { link: None, device: peer, port: name });
            } else {
                let unnamed = ends.iter_mut().filter(|e| e.device.id == peer.id && e.port.is_empty());
                unnamed.for_each(|e| e.port.clone_from(&name));
            }
        }

        let (mut ports, mut unused) = (Vec::new(), Vec::new());
        let own = device.interfaces.iter().zip(&ends).map(|(p, e)| (p.name.trim(), Some(p), e));
        let extra = typed.iter().map(|(_, name, e)| (name.as_str(), None, e));
        for (name, port, ends) in own.chain(extra) {
            let built = self.port(name, role, port, ends);
            let empty = !built.linked
                && built.switching.is_none()
                && built.address.is_none()
                && built.todos.is_empty()
                && built.vlan().is_none();
            if empty && built.kind != PortKind::Management && role != Role::Host {
                let safe = sanitise::text(name, 40);
                unused.push(if safe.is_empty() { "unnamed".into() } else { safe });
            } else {
                ports.push(built);
            }
        }
        let mut facts = Facts {
            device,
            project: &self.document.project.name,
            role,
            ports,
            unused,
            vlans: Vec::new(),
            unplaced: None,
            gateway: None,
            unlisted: None,
            routes: false,
            todos,
        };
        let management = self.place_management(&mut facts);
        // A management port that ended up with nothing is as unused as any other.
        if role != Role::Host {
            let Facts { ports, unused, .. } = &mut facts;
            ports.retain(|p| {
                let keep =
                    p.kind != PortKind::Management || p.address.is_some() || p.linked || !p.todos.is_empty();
                if !keep {
                    unused.push(sanitise::text(&p.name, 40));
                }
                keep
            });
        }
        let addressed: Vec<&Port> = facts.ports.iter().filter(|p| p.address.is_some()).collect();
        let several = addressed.iter().filter(|p| p.kind != PortKind::Management).count() > 1;
        let routed = addressed.iter().any(|p| matches!(p.kind, PortKind::Physical | PortKind::Sub { .. }));
        facts.routes = role == Role::Router || several || routed;
        self.find_gateway(&mut facts, management);
        self.collect_vlans(&mut facts);
        facts
    }

    fn port(&self, name: &str, role: Role, port: Option<&Interface>, ends: &[Far]) -> Port {
        let links: Vec<&Link> = ends.iter().filter_map(|e| e.link).collect();
        let (mut switching, mut todos) = self.switching(port, &links);
        let mut kind = classify(name, role);
        if let PortKind::Sub { vlan, .. } = &mut kind {
            if let Some(Switching::Access(id)) = switching {
                *vlan = Some(id);
            }
            switching = None;
        }
        let mut note = |text: String| todos.push(Todo { text, switching: false });
        if ends.len() > 1 {
            note("several links end on this port".into());
        }
        for link in &links {
            let bundle = trimmed(link.lacp.as_deref());
            if !bundle.is_empty() {
                let bundle = sanitise::text(bundle, 30);
                note(format!("the link belongs to port-channel \"{bundle}\", which is not set up here"));
            }
        }
        let text = trimmed(port.and_then(|p| p.ip.as_deref()));
        let address = self.address(text);
        if !text.is_empty() && address.is_none() {
            note(format!("\"{}\" is not a valid IP address", sanitise::text(text, 40)));
        }
        let describe = |e: &Far| {
            let device = e.device.name.trim();
            let device = if device.is_empty() { "unnamed device" } else { device };
            sanitise::text(&format!("to {device} {}", e.port), 120)
        };
        Port {
            name: name.to_owned(),
            kind,
            description: ends.iter().map(describe).collect::<Vec<_>>().join(", "),
            linked: !ends.is_empty(),
            switching,
            address,
            todos,
            note: None,
        }
    }

    /// Puts the management address on the port or VLAN the design points to, if it
    /// points to one.
    fn place_management(&self, facts: &mut Facts) -> Option<Address> {
        let text = trimmed(facts.device.management_ip.as_deref());
        if text.is_empty() {
            if facts.ports.iter().all(|p| p.address.is_none()) {
                facts.todos.push("no management IP is set".into());
            }
            return None;
        }
        let Some(address) = self.address(text) else {
            facts
                .todos
                .push(format!("the management IP \"{}\" is not a valid address", sanitise::text(text, 40)));
            return None;
        };
        if let Some(same) =
            facts.ports.iter_mut().filter_map(|p| p.address.as_mut()).find(|a| a.ip == address.ip)
        {
            same.prefix = same.prefix.or(address.prefix);
            return Some(*same);
        }
        let mut free: Vec<&mut Port> = facts
            .ports
            .iter_mut()
            .filter(|p| p.kind == PortKind::Management && p.address.is_none())
            .collect();
        if let [only] = free.as_mut_slice() {
            only.address = Some(address);
            return Some(address);
        }
        let mut unplaced = |why: &str| facts.unplaced = Some((address, why.to_owned()));
        match facts.role {
            Role::Host if facts.ports.iter().any(|p| is_controller(&p.name)) => {
                unplaced("it may belong to the out-of-band controller");
            }
            Role::Host => {
                let physical: Vec<usize> =
                    (0..facts.ports.len()).filter(|i| facts.ports[*i].is_physical()).collect();
                let linked: Vec<usize> =
                    physical.iter().copied().filter(|i| facts.ports[*i].linked).collect();
                let only = match (physical.as_slice(), linked.as_slice()) {
                    ([one], _) | (_, [one]) => Some(*one),
                    _ => None,
                };
                match only.filter(|i| facts.ports[*i].address.is_none()) {
                    Some(i) => facts.ports[i].address = Some(address),
                    None => unplaced("the diagram does not say which port holds it"),
                }
            }
            Role::Router => unplaced("the diagram does not say which port holds it"),
            Role::Switch => {
                let subnet = self.subnet(address.ip).copied();
                let Some((subnet, vlan)) = subnet.and_then(|s| Some((s, s.vlan?))) else {
                    unplaced("the diagram does not say which VLAN or port holds it");
                    return Some(address);
                };
                let note = Some(format!("VLAN {vlan} comes from subnet {} in the IP plan", subnet.cidr));
                match facts.ports.iter_mut().find(|p| p.kind == PortKind::Vlan(Some(vlan))) {
                    Some(own) if own.address.is_some() => {
                        unplaced(&format!("VLAN {vlan} already has another address here"));
                    }
                    Some(own) => {
                        own.address = Some(address);
                        own.note = note;
                    }
                    None => facts.ports.push(Port {
                        name: String::new(),
                        kind: PortKind::Vlan(Some(vlan)),
                        description: "Management".into(),
                        linked: false,
                        switching: None,
                        address: Some(address),
                        todos: Vec::new(),
                        note,
                    }),
                }
            }
        }
        Some(address)
    }

    fn find_gateway(&self, facts: &mut Facts, management: Option<Address>) {
        // A device that routes needs a real next hop. Its management subnet's
        // gateway is not one.
        if facts.routes && facts.role != Role::Host {
            facts.todos.push("no default route: the diagram does not record the next hop".into());
            return;
        }
        let addresses: Vec<IpAddr> = management
            .into_iter()
            .chain(facts.ports.iter().filter_map(|p| p.address))
            .map(|a| a.ip)
            .collect();
        let mut is_gateway = false;
        for ip in addresses.iter().filter(|ip| ip.is_ipv4()) {
            let Some(gateway) = self.subnet(*ip).and_then(|s| s.gateway) else { continue };
            if !addresses.contains(&gateway) {
                facts.gateway = Some(gateway);
                return;
            }
            is_gateway = true;
        }
        if is_gateway {
            facts.todos.push("no default route: this device is its own subnet's gateway".into());
        } else if !addresses.is_empty() {
            facts.todos.push("no default gateway is set for its subnet".into());
        }
    }

    /// The VLANs a device needs: those on its ports, and the named ones its trunks
    /// carry.
    fn collect_vlans(&self, facts: &mut Facts) {
        if facts.role == Role::Host {
            return;
        }
        let mut ids: BTreeSet<u16> = BTreeSet::new();
        let mut carried = Vec::new();
        for port in &facts.ports {
            if let PortKind::Vlan(Some(id)) = port.kind {
                ids.insert(id);
            }
            if !port.is_physical() || port.address.is_some() {
                continue;
            }
            match &port.switching {
                Some(Switching::Access(id)) => {
                    ids.insert(*id);
                }
                Some(Switching::Trunk { allowed, native }) => {
                    ids.extend(native);
                    carried.extend(allowed.iter().flatten().copied());
                }
                None => {}
            }
        }
        let carried = vlans::merge(carried);
        ids.extend(self.vlans.keys().filter(|id| vlans::contains(&carried, **id)));
        if facts.role == Role::Switch {
            let missing = carried.iter().flat_map(|(low, high)| *low..=*high).filter(|id| !ids.contains(id));
            let missing = vlans::merge(missing.map(|id| (id, id)));
            if !missing.is_empty() {
                facts.unlisted = Some(vlans::format(&missing[..missing.len().min(16)]));
            }
        }
        let name = |id: u16| self.vlans.get(&id).cloned().unwrap_or_default();
        facts.vlans = ids.into_iter().map(|id| (id, name(id))).collect();
    }
}
