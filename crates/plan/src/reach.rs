//! Path check: can one device reach another, and by which way?
//!
//! A check of the design as drawn, not a routing simulation. It follows the links,
//! then asks whether the addresses and VLANs on that path make sense together.
//! What a drawing cannot show, such as firewall policy, is said out loud.

use std::{collections::HashSet, net::IpAddr};

use nexmap_engine::{
    graph::Graph,
    ip::{Cidr, CidrIndex, parse_host},
    port_vlan::parse_vlan,
    topology::display_name,
};
use nexmap_model::{Device, DeviceType, Document, Id, Link, LinkMode, Subnet};

use crate::{
    graph::{Tree, carries_traffic, disjoint_paths, walk},
    text::{list_names, plural},
};

/// Shown beside every result, so nobody takes it for a live trace.
pub const SCOPE_NOTE: &str = "This checks the design you drew: its links, addresses and VLANs. \
    NexMap does not know your routing tables or firewall rules.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// There is a path, and the addresses and gateways line up.
    Reachable,
    /// There is a path, but something could not be checked or looks off.
    Likely,
    /// The devices are joined, but the design as drawn stops the traffic.
    Blocked,
    /// The devices are not connected at all.
    NoPath,
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Self::Reachable => "Reachable",
            Self::Likely => "Likely",
            Self::Blocked => "Blocked",
            Self::NoPath => "No path",
        }
    }
}

/// One device on the path. It can appear twice when traffic turns back at a router.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hop {
    pub device: Id,
    pub name: String,
    pub device_type: DeviceType,
    /// The link taken to get here. `None` on the first hop.
    pub via: Option<Id>,
    /// The port that link leaves from on the previous device.
    pub out_port: Option<String>,
    /// The port it arrives at on this device.
    pub in_port: Option<String>,
    /// Whether this device forwards between networks.
    pub routes: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Ok,
    Info,
    Warning,
    Fail,
}

/// One thing that was checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub level: Level,
    /// A stable name for the check, such as `no-gateway`.
    pub code: &'static str,
    pub text: String,
    /// What it is about: devices, links or subnets.
    pub objects: Vec<Id>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reach {
    pub verdict: Verdict,
    /// The result in one sentence.
    pub headline: String,
    pub hops: Vec<Hop>,
    /// The links along the path, one fewer than the hops.
    pub links: Vec<Id>,
    pub checks: Vec<Check>,
    /// How many paths share no link. 1 means a single cable failure parts them.
    pub separate_paths: usize,
}

/// Whether a device forwards between networks. A switch counts only when its role
/// says so ("L3", "layer 3", "multilayer"); the type alone is no evidence.
pub fn routes_between_networks(device: &Device) -> bool {
    match device.device_type {
        DeviceType::Router
        | DeviceType::SdwanEdge
        | DeviceType::CellularRouter
        | DeviceType::Firewall
        | DeviceType::VpnGateway
        | DeviceType::NatGateway
        | DeviceType::InternetGateway => true,
        DeviceType::Switch => device.role.as_deref().is_some_and(is_layer_3),
        _ => false,
    }
}

fn is_layer_3(role: &str) -> bool {
    let role = role.to_lowercase();
    let words: Vec<&str> = role.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    words.iter().any(|w| matches!(*w, "l3" | "layer3" | "multilayer"))
        || words.windows(2).any(|w| matches!(w, ["layer", "3"] | ["multi", "layer"]))
}

/// A route through the graph. `links[i]` joins `nodes[i]` and `nodes[i + 1]`.
struct Path {
    nodes: Vec<usize>,
    links: Vec<usize>,
}

impl Path {
    fn from_tree(tree: &Tree, to: usize) -> Option<Self> {
        tree.hops[to]?;
        let (mut nodes, mut links) = (vec![to], Vec::new());
        while let Some(edge) = nodes.last().and_then(|&at| tree.back[at]) {
            nodes.push(edge.to);
            links.push(edge.link);
        }
        nodes.reverse();
        links.reverse();
        Some(Self { nodes, links })
    }

    fn between(&self) -> &[usize] {
        self.nodes.get(1..self.nodes.len().saturating_sub(1)).unwrap_or(&[])
    }
}

/// One end of the check.
struct End<'a> {
    at: usize,
    device: &'a Device,
    ip: Option<IpAddr>,
    subnet: Option<&'a Subnet>,
}

struct Tracer<'a> {
    graph: Graph<'a>,
    routes: Vec<bool>,
    passes: Vec<bool>,
    checks: Vec<Check>,
}

/// Checks whether `from` can reach `to`.
pub fn trace(doc: &Document, from: &Id, to: &Id) -> Reach {
    let graph = Graph::new(doc);
    let (Some(a), Some(b)) = (graph.position(from.as_str()), graph.position(to.as_str())) else {
        let missing: Vec<Id> =
            [from, to].into_iter().filter(|id| !doc.devices.contains(id.as_str())).cloned().collect();
        let text = match missing.len() {
            1 => "One of the chosen devices is no longer in the design.",
            _ => "The chosen devices are no longer in the design.",
        };
        return Reach {
            verdict: Verdict::NoPath,
            headline: "This path cannot be checked. Choose two devices from the design.".into(),
            hops: Vec::new(),
            links: Vec::new(),
            checks: vec![check(Level::Fail, "unknown-device", text, missing)],
            separate_paths: 0,
        };
    };
    let mut tracer = Tracer {
        routes: graph.devices().iter().map(|d| routes_between_networks(d)).collect(),
        passes: graph.devices().iter().map(|d| carries_traffic(d)).collect(),
        checks: Vec::new(),
        graph,
    };
    tracer.trace(doc, a, b)
}

fn check(
    level: Level,
    code: &'static str,
    text: impl Into<String>,
    objects: impl IntoIterator<Item = Id>,
) -> Check {
    Check { level, code, text: text.into(), objects: objects.into_iter().collect() }
}

impl<'a> Tracer<'a> {
    fn device(&self, i: usize) -> &'a Device {
        self.graph.devices()[i]
    }

    fn id(&self, i: usize) -> Id {
        self.device(i).id.clone()
    }

    fn name(&self, i: usize) -> &'a str {
        display_name(self.device(i))
    }

    fn add(&mut self, level: Level, code: &'static str, text: String, objects: Vec<Id>) {
        self.checks.push(check(level, code, text, objects));
    }

    fn walk(&self, start: usize, passes: impl Fn(usize) -> bool) -> Tree {
        walk(self.passes.len(), |i| self.graph.edges(i), [start], passes)
    }

    fn walk_from(&self, start: usize) -> Tree {
        self.walk(start, |i| self.passes[i])
    }

    fn trace(&mut self, doc: &'a Document, a: usize, b: usize) -> Reach {
        let (name_a, name_b) = (self.name(a), self.name(b));
        if a == b {
            self.add(Level::Ok, "same-device", "Both ends are the same device.".into(), vec![self.id(a)]);
            let headline = format!("{name_a} is both ends of this path. Pick two different devices.");
            return self.finish(Verdict::Reachable, headline, &Path { nodes: vec![a], links: Vec::new() }, 0);
        }

        let from_a = self.walk_from(a);
        let Some(mut path) = Path::from_tree(&from_a, b) else {
            self.explain_no_path(a, b);
            let headline = format!("{name_a} cannot reach {name_b}. Nothing connects them in the design.");
            return self.finish(Verdict::NoPath, headline, &Path { nodes: Vec::new(), links: Vec::new() }, 0);
        };

        let subnets: CidrIndex<&Subnet> =
            doc.subnets.iter().filter_map(|s| Some((Cidr::parse(&s.cidr)?, s))).collect();
        let [end_a, end_b] = [a, b].map(|at| {
            let device = self.device(at);
            let ip = address_of(device);
            End { at, device, ip, subnet: ip.and_then(|ip| subnets.best(ip)).map(|(_, s)| *s) }
        });
        self.check_addresses(&end_a, &end_b);

        let mut addressing_checked = false;
        if let (Some(sub_a), Some(sub_b)) = (end_a.subnet, end_b.subnet) {
            if sub_a.id == sub_b.id {
                addressing_checked = true;
                self.check_same_subnet(sub_a, &path);
            } else if path.nodes.iter().any(|&i| self.routes[i]) || self.detour(&from_a, b, &mut path) {
                addressing_checked = true;
                self.check_routed(doc, [(&end_a, sub_a), (&end_b, sub_b)], &path);
            } else {
                self.add(
                    Level::Fail,
                    "no-router",
                    format!(
                        "{name_a} ({}) and {name_b} ({}) are in different subnets, and no router or \
                         firewall joins them.",
                        sub_a.cidr, sub_b.cidr
                    ),
                    vec![self.id(a), self.id(b), sub_a.id.clone(), sub_b.id.clone()],
                );
            }
        }
        self.check_vlans(&path);
        self.check_unseen(&path);

        // One path still works, and most desks have one cable by design: a note.
        let separate = disjoint_paths(&self.graph, a, b, |i| self.passes[i]);
        if separate == 1 {
            self.add(
                Level::Info,
                "single-path",
                format!(
                    "There is only one path between {name_a} and {name_b}. A single link failure cuts them off."
                ),
                unique(path.links.iter().map(|&l| self.graph.links()[l].id.clone())),
            );
        }

        let any = |level| self.checks.iter().any(|c| c.level == level);
        let verdict = if any(Level::Fail) {
            Verdict::Blocked
        } else if addressing_checked && !any(Level::Warning) {
            Verdict::Reachable
        } else {
            Verdict::Likely
        };
        let hops = plural(path.links.len(), "hop");
        let routers = self.routers_between(&path);
        let through = match self.names(&routers).as_str() {
            "" => String::new(),
            names => format!(", through {names}"),
        };
        let headline = match verdict {
            Verdict::Reachable => format!("{name_a} can reach {name_b} in {hops}{through}."),
            Verdict::Likely if any(Level::Warning) => format!(
                "{name_a} can probably reach {name_b} in {hops}{through}. Look at the warnings below."
            ),
            Verdict::Likely => format!(
                "{name_a} can probably reach {name_b} in {hops}{through}. Some of it could not be checked."
            ),
            Verdict::Blocked | Verdict::NoPath => format!(
                "{name_a} is connected to {name_b}, but they are in different subnets and nothing on the \
                 way routes between them."
            ),
        };
        self.finish(verdict, headline, &path, separate)
    }

    fn finish(&mut self, verdict: Verdict, headline: String, path: &Path, separate_paths: usize) -> Reach {
        let hops = path
            .nodes
            .iter()
            .enumerate()
            .map(|(k, &i)| {
                let via = k.checked_sub(1).map(|p| (self.graph.links()[path.links[p]], path.nodes[p]));
                let port = |i: usize| via.and_then(|(link, _)| port_label(self.device(i), link));
                Hop {
                    device: self.id(i),
                    name: self.name(i).to_owned(),
                    device_type: self.device(i).device_type.clone(),
                    via: via.map(|(link, _)| link.id.clone()),
                    out_port: via.and_then(|(_, previous)| port(previous)),
                    in_port: port(i),
                    routes: self.routes[i],
                }
            })
            .collect();
        Reach {
            verdict,
            headline,
            hops,
            links: path.links.iter().map(|&l| self.graph.links()[l].id.clone()).collect(),
            checks: std::mem::take(&mut self.checks),
            separate_paths,
        }
    }

    fn explain_no_path(&mut self, a: usize, b: usize) {
        let bare: Vec<usize> = [a, b].into_iter().filter(|&i| self.graph.edges(i).is_empty()).collect();
        for &i in &bare {
            let text = format!("{} has no connections at all.", self.name(i));
            self.add(Level::Fail, "isolated", text, vec![self.id(i)]);
        }
        if !bare.is_empty() {
            return;
        }
        let (name_a, name_b) = (self.name(a), self.name(b));
        // Joined only through power or rack gear? Calling that unconnected would be untrue.
        let any = Path::from_tree(&self.walk(a, |_| true), b);
        let blocker = any.and_then(|p| p.between().iter().copied().find(|&i| !self.passes[i]));
        match blocker {
            Some(via) => self.add(
                Level::Fail,
                "through-physical-only",
                format!(
                    "{name_a} and {name_b} are only joined through {}, which is power or rack gear and \
                     carries no traffic.",
                    self.name(via)
                ),
                vec![self.id(via), self.id(a), self.id(b)],
            ),
            None => self.add(
                Level::Fail,
                "separate-parts",
                format!("{name_a} and {name_b} are on separate parts of the design."),
                vec![self.id(a), self.id(b)],
            ),
        }
    }

    fn check_addresses(&mut self, a: &End, b: &End) {
        let bare: Vec<&End> = [a, b].into_iter().filter(|e| e.ip.is_none()).collect();
        if !bare.is_empty() {
            let names: Vec<&str> = bare.iter().map(|e| display_name(e.device)).collect();
            let has = if bare.len() == 1 { "has" } else { "have" };
            let text = format!(
                "{} {has} no IP address, so NexMap can check that they are connected but not that they can talk.",
                list_names(&names)
            );
            self.add(Level::Info, "unaddressed", text, bare.iter().map(|e| e.device.id.clone()).collect());
        }
        for end in [a, b] {
            if let (Some(ip), None) = (end.ip, end.subnet) {
                let name = display_name(end.device);
                let text = format!("{name} has the address {ip}, which is not in any subnet of the design.");
                self.add(Level::Info, "no-subnet", text, vec![end.device.id.clone()]);
            }
        }
        if let (Some(ip), true) = (a.ip, a.ip == b.ip) {
            let (name_a, name_b) = (display_name(a.device), display_name(b.device));
            let text = format!(
                "{name_a} and {name_b} have the same address, {ip}. Only one of them would get the traffic."
            );
            let both = vec![a.device.id.clone(), b.device.id.clone()];
            self.add(Level::Warning, "duplicate-address", text, both);
        }
    }

    fn check_same_subnet(&mut self, subnet: &Subnet, path: &Path) {
        let text = format!("Both are in subnet {}, so no routing is needed.", subnet_label(subnet));
        self.add(Level::Ok, "same-subnet", text, vec![subnet.id.clone()]);
        let routers = self.routers_between(path);
        if !routers.is_empty() {
            // A router keeps each port in a different subnet, so this is more than a note.
            let text = format!(
                "The only way between them goes through {}, but both are in the same subnet. A router or \
                 firewall does not pass traffic within one subnet unless it is set up to bridge. Check the \
                 addresses.",
                self.names(&routers)
            );
            let ids = routers.iter().map(|&i| self.id(i)).collect();
            self.add(Level::Warning, "same-subnet-routed", text, ids);
        }
    }

    /// Different subnets need something that routes. When the shortest path has
    /// nothing, traffic goes to the nearest router both sides can reach, even back
    /// over the same switch.
    fn detour(&mut self, from_a: &Tree, b: usize, path: &mut Path) -> bool {
        let from_b = self.walk_from(b);
        let best = (0..self.routes.len())
            .filter(|&i| self.routes[i] && self.passes[i])
            .filter_map(|i| Some((from_a.hops[i]? + from_b.hops[i]?, i)))
            .min();
        let Some((_, router)) = best else { return false };
        let (Some(mut there), Some(back)) =
            (Path::from_tree(from_a, router), Path::from_tree(&from_b, router))
        else {
            return false;
        };
        there.nodes.extend(back.nodes.iter().rev().skip(1));
        there.links.extend(back.links.iter().rev());
        *path = there;
        let text = format!(
            "The shortest connection has no router, so traffic goes via {} to cross between the subnets.",
            self.name(router)
        );
        self.add(Level::Info, "detour-via-router", text, vec![self.id(router)]);
        true
    }

    fn check_routed(&mut self, doc: &'a Document, ends: [(&End, &Subnet); 2], path: &Path) {
        let routers = unique(path.nodes.iter().copied().filter(|&i| self.routes[i]));
        let text = format!(
            "They are in different subnets ({} and {}), and {} can route between them.",
            ends[0].1.cidr,
            ends[1].1.cidr,
            self.names(&routers)
        );
        self.add(Level::Ok, "routed", text, routers.iter().map(|&i| self.id(i)).collect());
        // Both ends need a gateway: the reply has to find its way back too.
        for (end, subnet) in ends {
            if !self.routes[end.at] {
                self.check_gateway(doc, end, subnet);
            }
        }
    }

    /// Leaving a subnet takes a gateway that is set, belongs to a device, and can be
    /// reached without crossing another router first.
    fn check_gateway(&mut self, doc: &Document, end: &End, subnet: &Subnet) {
        let (name, label) = (display_name(end.device), subnet_label(subnet));
        let written = subnet.gateway.as_deref().map(str::trim).filter(|g| !g.is_empty());
        let Some(written) = written else {
            let text = format!(
                "Subnet {label} has no gateway set, so {name} has nowhere to send traffic for other subnets."
            );
            let about = vec![subnet.id.clone(), end.device.id.clone()];
            return self.add(Level::Warning, "no-gateway", text, about);
        };
        let gateway = parse_host(written);
        let owner = doc.devices.iter().position(|d| gateway.is_some_and(|g| addresses(d).any(|ip| ip == g)));
        let Some(owner) = owner else {
            let text = format!("Gateway {written} for subnet {label} does not belong to any device.");
            return self.add(Level::Warning, "gateway-unassigned", text, vec![subnet.id.clone()]);
        };
        let near = self.walk(end.at, |i| self.passes[i] && !self.routes[i]);
        if near.hops[owner].is_none() {
            let text = format!(
                "{name} cannot reach its gateway {written} on {} without going through another router first.",
                self.name(owner)
            );
            let about = vec![end.device.id.clone(), self.id(owner), subnet.id.clone()];
            self.add(Level::Warning, "gateway-unreachable", text, about);
        }
    }

    /// Between routers, the access VLAN must stay the same. Trunks carry many and
    /// say nothing. One warning per stretch keeps the list readable.
    fn check_vlans(&mut self, path: &Path) {
        let mut seen: Option<(u16, usize)> = None;
        let mut warned = false;
        for (k, &l) in path.links.iter().enumerate() {
            if k > 0 && self.routes[path.nodes[k]] {
                (seen, warned) = (None, false);
            }
            let link = self.graph.links()[l];
            for vlan in self.access_vlans(link) {
                let Some((first, since)) = seen else {
                    seen = Some((vlan, k));
                    continue;
                };
                if vlan == first || warned {
                    continue;
                }
                warned = true;
                let text = format!(
                    "The VLAN changes from {first} to {vlan} between {} and {} with no router in between.",
                    self.name(path.nodes[since]),
                    self.name(path.nodes[k + 1])
                );
                let about = unique([self.graph.links()[path.links[since]].id.clone(), link.id.clone()]);
                self.add(Level::Warning, "vlan-change", text, about);
            }
        }
    }

    fn access_vlans(&self, link: &Link) -> Vec<u16> {
        if link.mode == Some(LinkMode::Trunk) {
            return Vec::new();
        }
        let on_link = link.vlan.as_deref().and_then(parse_vlan);
        let port = |device: &Id, port: &Option<Id>| {
            let device = self.device(self.graph.position(device.as_str())?);
            device.interface(port.as_ref()?.as_str())?.vlan
        };
        let found = [
            on_link,
            port(&link.source_id, &link.source_iface_id),
            port(&link.target_id, &link.target_iface_id),
        ];
        unique(found.into_iter().flatten().filter(|v| (1..=4094).contains(v)))
    }

    /// What the model cannot see: firewall policy, and links nobody confirmed.
    fn check_unseen(&mut self, path: &Path) {
        for i in unique(path.between().iter().copied()) {
            if self.device(i).device_type == DeviceType::Firewall {
                let text = format!(
                    "The path passes through firewall {}. NexMap does not know its rules, so check that its \
                     policy allows this.",
                    self.name(i)
                );
                self.add(Level::Info, "firewall", text, vec![self.id(i)]);
            }
        }
        let guessed = unique(
            path.links
                .iter()
                .map(|&l| self.graph.links()[l])
                .filter(|l| l.inferred == Some(true))
                .map(|l| l.id.clone()),
        );
        if !guessed.is_empty() {
            let were = if guessed.len() == 1 { "was" } else { "were" };
            let text = format!(
                "{} on this path {were} worked out from a scan and not confirmed. The real cabling may differ.",
                plural(guessed.len(), "link")
            );
            self.add(Level::Info, "inferred-link", text, guessed);
        }
    }

    fn routers_between(&self, path: &Path) -> Vec<usize> {
        unique(path.between().iter().copied().filter(|&i| self.routes[i]))
    }

    fn names(&self, of: &[usize]) -> String {
        list_names(&of.iter().map(|&i| self.name(i)).collect::<Vec<_>>())
    }
}

fn unique<T: Clone + Eq + std::hash::Hash>(items: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut seen = HashSet::new();
    items.into_iter().filter(|i| seen.insert(i.clone())).collect()
}

/// Every address a device holds, its management address first.
fn addresses(device: &Device) -> impl Iterator<Item = IpAddr> {
    let ports = device.interfaces.iter().filter_map(|p| p.ip.as_deref());
    device.management_ip.as_deref().into_iter().chain(ports).filter_map(parse_host)
}

/// The address to check with. IPv4 first, as that is what most plans describe.
fn address_of(device: &Device) -> Option<IpAddr> {
    addresses(device).find(IpAddr::is_ipv4).or_else(|| addresses(device).next())
}

fn subnet_label(subnet: &Subnet) -> String {
    match subnet.name.as_deref().map(str::trim) {
        Some(name) if !name.is_empty() => format!("{name} ({})", subnet.cidr),
        _ => subnet.cidr.clone(),
    }
}

/// The port a link uses on a device: the port's own name, else the link's label.
fn port_label(device: &Device, link: &Link) -> Option<String> {
    let (port, label) = if link.source_id == device.id {
        (&link.source_iface_id, &link.source_interface)
    } else {
        (&link.target_iface_id, &link.target_interface)
    };
    let named = port.as_ref().and_then(|id| device.interface(id.as_str())).map(|p| p.name.as_str());
    [named, label.as_deref()].into_iter().flatten().map(str::trim).find(|t| !t.is_empty()).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::*;

    fn go(doc: &Document, from: &str, to: &str) -> Reach {
        trace(doc, &from.into(), &to.into())
    }

    fn names(r: &Reach) -> String {
        r.hops.iter().map(|h| h.name.as_str()).collect::<Vec<_>>().join(" ")
    }

    fn codes(r: &Reach) -> Vec<&'static str> {
        r.checks.iter().map(|c| c.code).collect()
    }

    fn find<'a>(r: &'a Reach, code: &str) -> &'a Check {
        r.checks.iter().find(|c| c.code == code).unwrap_or_else(|| panic!("{code} in {:?}", codes(r)))
    }

    fn address(doc: &mut Document, device: &str, management: &str, ports: &[&str]) {
        doc.devices.update(device, |d| {
            d.management_ip = (!management.is_empty()).then(|| management.into());
            d.interfaces = ports.iter().map(|ip| port(ip, |p| p.ip = Some((*ip).into()))).collect();
        });
    }

    fn subnet(doc: &mut Document, cidr: &str, name: &str, gateway: &str) {
        let mut s = Subnet::new(cidr);
        s.id = cidr.into();
        s.name = (!name.is_empty()).then(|| name.into());
        s.gateway = (!gateway.is_empty()).then(|| gateway.into());
        doc.subnets.insert(s);
    }

    /// A PC and a server in different subnets.
    fn two_subnets(devices: &str, links: &str) -> Document {
        let mut doc = design(&format!("end-user:PC server:SRV {devices}"), links);
        address(&mut doc, "PC", "10.0.1.10", &[]);
        address(&mut doc, "SRV", "10.0.2.10", &[]);
        subnet(&mut doc, "10.0.1.0/24", "Users", "10.0.1.1");
        subnet(&mut doc, "10.0.2.0/24", "Servers", "10.0.2.1");
        doc
    }

    #[test]
    fn the_same_device_and_missing_devices_are_answered_plainly() {
        let doc = design("end-user:PC", "");
        let same = go(&doc, "PC", "PC");
        assert_eq!((same.verdict, names(&same).as_str()), (Verdict::Reachable, "PC"));
        let gone = go(&doc, "PC", "ghost");
        assert_eq!(gone.verdict, Verdict::NoPath);
        assert_eq!(find(&gone, "unknown-device").objects, [Id::from("ghost")]);
    }

    #[test]
    fn no_path_says_why() {
        let doc = design("end-user:PC switch:SW server:SRV switch:X switch:Y", "SW-SRV X-Y");
        let bare = go(&doc, "PC", "SRV");
        assert_eq!((bare.verdict, codes(&bare)), (Verdict::NoPath, vec!["isolated"]));
        assert_eq!(codes(&go(&doc, "SRV", "X")), ["separate-parts"]);
        let power = design("server:A ups:UPS server:B", "A-UPS UPS-B");
        assert_eq!(codes(&go(&power, "A", "B")), ["through-physical-only"]);
        assert_eq!(go(&power, "A", "UPS").hops.len(), 2, "power gear can still be an end");
    }

    #[test]
    fn takes_the_fewest_hops_and_the_first_drawn_link() {
        let ring = design("switch:A switch:B switch:C switch:D switch:E", "A-B B-C C-D D-E E-A");
        let r = go(&ring, "A", "D");
        assert_eq!((names(&r).as_str(), r.links), ("A E D", vec!["E-A".into(), "D-E".into()]));
        let tie = "switch:A switch:X switch:Y switch:B";
        assert_eq!(names(&go(&design(tie, "A-Y Y-B A-X X-B"), "A", "B")), "A Y B");
        assert_eq!(names(&go(&design(tie, "A-X X-B A-Y Y-B"), "A", "B")), "A X B");
        let panel = design("end-user:PC patch-panel:PP switch:SW", "PC-PP PP-SW");
        assert_eq!(names(&go(&panel, "PC", "SW")), "PC PP SW");
    }

    #[test]
    fn hops_name_the_ports_used() {
        let mut doc = design("end-user:PC switch:SW", "");
        doc.devices.update("PC", |d| d.interfaces = vec![port("eth0", |_| {})]);
        join_with(&mut doc, "PC", "SW", |l| {
            l.source_iface_id = Some("eth0".into());
            l.source_interface = Some("stale".into());
            l.target_interface = Some("Gi0/3".into());
        });
        let hop = go(&doc, "SW", "PC").hops.pop().unwrap();
        assert_eq!((hop.out_port.as_deref(), hop.in_port.as_deref()), (Some("Gi0/3"), Some("eth0")));
    }

    #[test]
    fn one_subnet_needs_no_routing() {
        let mut doc = design("end-user:PC switch:SW printer:PRN", "PC-SW SW-PRN");
        address(&mut doc, "PC", "10.0.1.10", &[]);
        address(&mut doc, "PRN", "", &["10.0.1.20/24"]);
        subnet(&mut doc, "10.0.0.0/16", "Site", "");
        subnet(&mut doc, "10.0.1.0/24", "Users", "");
        let r = go(&doc, "PC", "PRN");
        assert_eq!((r.verdict, r.headline.as_str()), (Verdict::Reachable, "PC can reach PRN in 2 hops."));
        assert_eq!(find(&r, "same-subnet").objects, [Id::from("10.0.1.0/24")], "most specific wins");
        doc.devices.update("SW", |d| d.device_type = DeviceType::Router);
        let routed = go(&doc, "PC", "PRN");
        assert_eq!(find(&routed, "same-subnet-routed").level, Level::Warning);
        assert_eq!(routed.verdict, Verdict::Likely);
    }

    #[test]
    fn ipv6_subnets_are_checked_the_same_way() {
        let mut doc = design("end-user:A end-user:B", "A-B");
        address(&mut doc, "A", "2001:db8:1::10/64", &[]);
        address(&mut doc, "B", "2001:0db8:1::20", &[]);
        subnet(&mut doc, "2001:db8:1::/64", "", "");
        assert_eq!(go(&doc, "A", "B").verdict, Verdict::Reachable);
    }

    #[test]
    fn a_router_on_the_way_joins_two_subnets() {
        let mut doc = two_subnets("router:Core switch:SW", "PC-Core Core-SW SW-SRV");
        address(&mut doc, "Core", "10.0.1.1", &["10.0.2.1/24"]);
        let r = go(&doc, "PC", "SRV");
        assert_eq!(r.verdict, Verdict::Reachable, "{:?}", r.checks);
        assert_eq!(r.headline, "PC can reach SRV in 3 hops, through Core.");
        assert_eq!(r.hops.iter().map(|h| h.routes).collect::<Vec<_>>(), [false, true, false, false]);
    }

    #[test]
    fn traffic_turns_back_at_a_router_on_a_stick() {
        let mut doc = two_subnets("switch:SW router:R1", "PC-SW SW-SRV SW-R1");
        address(&mut doc, "R1", "10.0.1.1", &["10.0.2.1"]);
        let r = go(&doc, "PC", "SRV");
        assert_eq!(names(&r), "PC SW R1 SW SRV");
        assert_eq!(r.links, ["PC-SW", "SW-R1", "SW-R1", "SW-SRV"].map(Id::from));
        assert_eq!(r.verdict, Verdict::Reachable);
        find(&r, "detour-via-router");
    }

    #[test]
    fn different_subnets_without_a_router_are_blocked() {
        let mut doc = two_subnets("switch:SW", "PC-SW SW-SRV");
        let r = go(&doc, "PC", "SRV");
        assert_eq!((r.verdict, find(&r, "no-router").level), (Verdict::Blocked, Level::Fail));
        assert_eq!(names(&r), "PC SW SRV");
        doc.devices.update("SW", |d| d.role = Some("Core L3".into()));
        assert_ne!(go(&doc, "PC", "SRV").verdict, Verdict::Blocked);
    }

    #[test]
    fn a_switch_routes_only_when_its_role_says_so() {
        let doc = design("switch:S load-balancer:LB vpn-gateway:V", "");
        let mut s = doc.devices.get("S").unwrap().clone();
        for (role, routes) in [
            ("", false),
            ("access", false),
            ("Core L3", true),
            ("layer-3 distribution", true),
            ("Multilayer", true),
            ("hall3", false),
        ] {
            s.role = Some(role.into());
            assert_eq!(routes_between_networks(&s), routes, "{role}");
        }
        assert!(!routes_between_networks(doc.devices.get("LB").unwrap()));
        assert!(routes_between_networks(doc.devices.get("V").unwrap()));
    }

    #[test]
    fn gateways_must_be_set_owned_and_near() {
        let mut doc = two_subnets("router:R1 router:Far", "PC-R1 R1-SRV R1-Far");
        address(&mut doc, "R1", "10.0.2.1", &[]);
        let r = go(&doc, "PC", "SRV");
        assert_eq!(
            find(&r, "gateway-unassigned").text,
            "Gateway 10.0.1.1 for subnet Users (10.0.1.0/24) does not belong to any device."
        );
        address(&mut doc, "Far", "10.0.1.1", &[]);
        find(&go(&doc, "PC", "SRV"), "gateway-unreachable");
        doc.subnets.update("10.0.1.0/24", |s| s.gateway = None);
        let r = go(&doc, "PC", "SRV");
        assert_eq!(find(&r, "no-gateway").objects, ["10.0.1.0/24", "PC"].map(Id::from));
        assert_eq!(r.verdict, Verdict::Likely);
    }

    #[test]
    fn what_cannot_be_checked_keeps_the_verdict_at_likely() {
        let mut doc = two_subnets("", "PC-SRV");
        address(&mut doc, "PC", "", &[]);
        let r = go(&doc, "PC", "SRV");
        assert_eq!((r.verdict, find(&r, "unaddressed").level), (Verdict::Likely, Level::Info));
        address(&mut doc, "PC", "192.168.9.9", &[]);
        assert_eq!(go(&doc, "PC", "SRV").verdict, Verdict::Likely);
        find(&go(&doc, "PC", "SRV"), "no-subnet");
        address(&mut doc, "PC", "10.0.2.10/24", &[]);
        let r = go(&doc, "PC", "SRV");
        assert_eq!((r.verdict, find(&r, "duplicate-address").level), (Verdict::Likely, Level::Warning));
    }

    #[test]
    fn the_access_vlan_must_not_change_without_a_router() {
        let build = |last: &str, middle: &str| {
            let mut doc = design(&format!("end-user:PC switch:S1 {middle}:S2 end-user:PC2"), "");
            address(&mut doc, "PC", "10.0.1.10", &[]);
            address(&mut doc, "PC2", "10.0.1.11", &[]);
            subnet(&mut doc, "10.0.1.0/24", "", "");
            join_with(&mut doc, "PC", "S1", |l| l.vlan = Some("10".into()));
            join_with(&mut doc, "S1", "S2", |l| {
                l.mode = Some(LinkMode::Trunk);
                l.vlan = Some("99".into());
            });
            let port = port("p", |p| p.vlan = last.parse().ok());
            doc.devices.update("S2", |d| d.interfaces = vec![port]);
            join_with(&mut doc, "S2", "PC2", |l| l.source_iface_id = Some("p".into()));
            go(&doc, "PC", "PC2")
        };
        let changed = build("20", "switch");
        let warning = find(&changed, "vlan-change");
        assert_eq!(warning.objects, ["PC-S1", "S2-PC2"].map(Id::from));
        assert_eq!(
            warning.text,
            "The VLAN changes from 10 to 20 between PC and PC2 with no router in between."
        );
        assert_eq!(build("10", "switch").verdict, Verdict::Reachable);
        assert!(!codes(&build("20", "router")).contains(&"vlan-change"));
    }

    #[test]
    fn firewalls_and_guessed_links_are_said_out_loud() {
        let mut doc = two_subnets("firewall:FW", "PC-FW FW-SRV");
        address(&mut doc, "FW", "10.0.1.1", &["10.0.2.1"]);
        doc.links.update("PC-FW", |l| l.inferred = Some(true));
        let r = go(&doc, "PC", "SRV");
        assert_eq!(find(&r, "firewall").objects, [Id::from("FW")]);
        assert_eq!(find(&r, "inferred-link").objects, [Id::from("PC-FW")]);
        assert_eq!(r.verdict, Verdict::Reachable, "notes do not lower the verdict");
    }

    #[test]
    fn counts_separate_paths_without_power_gear() {
        let chain = go(&design("switch:A switch:B switch:C", "A-B B-C"), "A", "C");
        assert_eq!((chain.separate_paths, find(&chain, "single-path").level), (1, Level::Info));
        let ring = go(&design("switch:A switch:B switch:C", "A-B B-C C-A"), "A", "C");
        assert_eq!(ring.separate_paths, 2);
        let ups = go(&design("server:A server:B ups:U", "A-B A-U U-B"), "A", "B");
        assert_eq!(ups.separate_paths, 1);
    }
}
