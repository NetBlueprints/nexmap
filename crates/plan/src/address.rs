//! Giving out addresses: to devices that have none, to ports, and to devices that
//! share one. Also gateways, and subnets for what is outside the plan.
//!
//! Each plan is a value to preview; `apply` makes the change. Nothing that is
//! already set is overwritten, except a duplicate that is being resolved.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    net::{IpAddr, Ipv4Addr},
};

use nexmap_engine::{
    graph::Graph,
    ip::{Cidr, CidrIndex, HostAllocator, parse_host},
    port_vlan::PortVlans,
    topology::is_addressable,
};
use nexmap_model::{Device, DeviceType, Document, Id, Subnet};

use crate::{reach::routes_between_networks, subnets::prefix_for_hosts};

/// One address to write: to a port, or to the device itself when `port` is `None`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assignment {
    pub device: Id,
    pub port: Option<Id>,
    /// As it will be written, with a prefix length only if it replaces one that had it.
    pub address: String,
}

/// A subnet a plan needs to add.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewSubnet {
    pub cidr: Cidr,
    pub gateway: Option<IpAddr>,
}

impl NewSubnet {
    fn add_to(&self, doc: &mut Document) -> Id {
        let mut subnet = Subnet::new(self.cidr.to_string());
        subnet.gateway = self.gateway.map(|ip| ip.to_string());
        let id = subnet.id.clone();
        doc.subnets.insert(subnet);
        id
    }
}

/// Addresses to give out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AddressPlan {
    /// Added first, when the design has no subnet to use.
    pub new_subnet: Option<NewSubnet>,
    pub assignments: Vec<Assignment>,
    /// Devices left without one because every subnet they could be in is full.
    pub unassigned: Vec<Id>,
}

impl AddressPlan {
    pub fn is_empty(&self) -> bool {
        self.assignments.is_empty() && self.new_subnet.is_none()
    }

    pub fn apply(&self, doc: &mut Document) {
        if let Some(subnet) = &self.new_subnet {
            subnet.add_to(doc);
        }
        assign(doc, &self.assignments);
    }
}

/// Writes addresses to devices and ports. Ones that are gone are skipped.
pub fn assign(doc: &mut Document, assignments: &[Assignment]) {
    for a in assignments {
        doc.devices.update(a.device.as_str(), |device| match &a.port {
            None => device.management_ip = Some(a.address.clone()),
            Some(id) => {
                if let Some(port) = device.interfaces.iter_mut().find(|p| p.id == *id) {
                    port.ip = Some(a.address.clone());
                }
            }
        });
    }
}

/// Every address written in the design, with where it is.
#[derive(Clone, Copy)]
struct Slot<'a> {
    device: &'a Device,
    port: Option<&'a Id>,
    text: &'a str,
}

fn slots(doc: &Document) -> impl Iterator<Item = Slot<'_>> {
    doc.devices.iter().flat_map(|device| {
        let own = device.management_ip.as_deref().map(|text| Slot { device, port: None, text });
        let ports = device
            .interfaces
            .iter()
            .filter_map(move |p| Some(Slot { device, port: Some(&p.id), text: p.ip.as_deref()? }));
        own.into_iter().chain(ports).filter(|slot| !slot.text.trim().is_empty())
    })
}

/// Every address in use: on devices, on ports, and of what runs on them. A virtual machine
/// has an address like any other.
pub fn used(doc: &Document) -> impl Iterator<Item = IpAddr> {
    let services = doc.services.iter().filter_map(|s| parse_host(s.address.as_deref()?));
    slots(doc).filter_map(|slot| parse_host(slot.text)).chain(services)
}

fn has_address(device: &Device) -> bool {
    device.management_ip.as_deref().is_some_and(|ip| !ip.trim().is_empty())
}

/// A subnet with its text read.
struct Range<'a> {
    subnet: &'a Subnet,
    cidr: Cidr,
    gateway: Option<IpAddr>,
}

/// The subnets that can give out addresses, IPv4 first.
fn ranges(doc: &Document) -> Vec<Range<'_>> {
    let mut ranges: Vec<Range> = doc
        .subnets
        .iter()
        .filter_map(|subnet| {
            let gateway = subnet.gateway.as_deref().and_then(parse_host);
            Some(Range { subnet, cidr: Cidr::parse(&subnet.cidr)?, gateway })
        })
        .collect();
    ranges.sort_by_key(|r| !r.cidr.is_ipv4());
    ranges
}

/// Gives free addresses out of a design's subnets.
struct Planner<'a, 'g> {
    ranges: Vec<Range<'a>>,
    allocator: HostAllocator,
    graph: &'g Graph<'a>,
    port_vlans: PortVlans<'a, 'g>,
}

impl<'a, 'g> Planner<'a, 'g> {
    fn new(doc: &'a Document, graph: &'g Graph<'a>) -> Self {
        Self {
            ranges: ranges(doc),
            allocator: HostAllocator::new(used(doc)),
            port_vlans: PortVlans::new(doc, graph),
            graph,
        }
    }

    /// The next free address for a device. Where its switch port puts it on a VLAN
    /// that has subnets, only those will do; anywhere else would never work.
    fn next_for(&mut self, device: &Device) -> Option<IpAddr> {
        let evidence = self.graph.position(device.id.as_str()).map(|i| self.port_vlans.of(i));
        let vlans: HashSet<i64> = evidence.into_iter().flatten().map(|p| i64::from(p.vlan)).collect();
        let on_vlan = |r: &Range| r.subnet.vlan_id.is_some_and(|v| vlans.contains(&v));
        let known = vlans.len() == 1 && self.ranges.iter().any(on_vlan);
        self.ranges
            .iter()
            .filter(|r| !known || on_vlan(r))
            .find_map(|r| self.allocator.next(r.cidr, r.gateway))
    }
}

/// A free address for one device, for the inspector's "Suggest". A design without subnets
/// goes by the addresses it has: beside `192.168.10.1/24` comes `192.168.10.2`.
pub fn suggest_address(doc: &Document, device: &Id) -> Option<IpAddr> {
    if doc.subnets.is_empty() {
        let mut allocator = HostAllocator::new(used(doc));
        return written_networks(doc).into_iter().find_map(|cidr| allocator.next(cidr, None));
    }
    let graph = Graph::new(doc);
    Planner::new(doc, &graph).next_for(doc.devices.get(device.as_str())?)
}

/// The networks of the addresses that are written with a prefix: the most used first, and
/// of two alike the larger, because the smaller is most likely a line to a provider.
fn written_networks(doc: &Document) -> Vec<Cidr> {
    let mut uses: HashMap<Cidr, usize> = HashMap::new();
    for cidr in slots(doc).filter(|slot| slot.text.contains('/')).filter_map(|slot| Cidr::parse(slot.text)) {
        *uses.entry(cidr).or_default() += 1;
    }
    let mut networks: Vec<(Cidr, usize)> = uses.into_iter().collect();
    networks.sort_by_key(|(cidr, uses)| (!cidr.is_ipv4(), std::cmp::Reverse(*uses), cidr.prefix(), *cidr));
    networks.into_iter().map(|(cidr, _)| cidr).collect()
}

/// A free address for one port: from a subnet of its VLAN, or else the subnet its
/// device's own address is in, or else as for the device.
pub fn suggest_port_address(doc: &Document, device: &Id, port: &Id) -> Option<IpAddr> {
    let own = doc.devices.get(device.as_str())?;
    let vlan = own.interface(port.as_str())?.vlan.map(i64::from);
    let ranges = ranges(doc);
    let mut allocator = HostAllocator::new(used(doc));
    let mut on_vlan = ranges.iter().filter(|r| vlan.is_some() && r.subnet.vlan_id == vlan).peekable();
    if on_vlan.peek().is_some() {
        return on_vlan.find_map(|r| allocator.next(r.cidr, r.gateway));
    }
    let index: CidrIndex<&Range> = ranges.iter().map(|r| (r.cidr, r)).collect();
    match own.management_ip.as_deref().and_then(parse_host).and_then(|ip| index.best(ip)) {
        Some((cidr, range)) => allocator.next(cidr, range.gateway),
        None => suggest_address(doc, device),
    }
}

/// Plans an address for every device that can have one and has none, or for those
/// in `only`. A design without subnets gets one big enough for them, with its lone
/// router or firewall as the gateway.
pub fn plan_addresses(doc: &Document, only: Option<&HashSet<Id>>) -> AddressPlan {
    let targets: Vec<&Device> = doc
        .devices
        .iter()
        .filter(|d| is_addressable(&d.device_type) && !has_address(d))
        .filter(|d| only.is_none_or(|ids| ids.contains(&d.id)))
        .collect();
    let mut plan = AddressPlan::default();
    if targets.is_empty() {
        return plan;
    }
    let graph = Graph::new(doc);
    let mut planner = Planner::new(doc, &graph);
    if planner.ranges.is_empty() {
        if !doc.subnets.is_empty() {
            // Subnets are written down but none can be read. Adding another would
            // hide the mistake.
            plan.unassigned = targets.iter().map(|d| d.id.clone()).collect();
            return plan;
        }
        let hosts = targets.len() + slots(doc).count();
        let prefix = prefix_for_hosts(hosts as u64).unwrap_or(8).clamp(8, 24);
        if let Some(cidr) = Cidr::new(Ipv4Addr::new(10, 0, 0, 0).into(), prefix) {
            return fill(cidr, &targets, planner.allocator);
        }
    }
    for device in targets {
        match planner.next_for(device) {
            Some(ip) => plan.assignments.push(to_device(device, ip)),
            None => plan.unassigned.push(device.id.clone()),
        }
    }
    plan
}

fn to_device(device: &Device, ip: IpAddr) -> Assignment {
    Assignment { device: device.id.clone(), port: None, address: ip.to_string() }
}

/// Addresses a group from a new subnet, its gateway first so that takes the lowest.
fn fill(cidr: Cidr, targets: &[&Device], mut allocator: HostAllocator) -> AddressPlan {
    let gateway = only_gateway(targets);
    let mut order = targets.to_vec();
    order.sort_by_key(|d| Some(&d.id) != gateway);
    let mut plan = AddressPlan::default();
    for device in order {
        match allocator.next(cidr, None) {
            Some(ip) => plan.assignments.push(to_device(device, ip)),
            None => plan.unassigned.push(device.id.clone()),
        }
    }
    let first = plan.assignments.first().filter(|a| Some(&a.device) == gateway);
    let gateway = first.and_then(|a| parse_host(&a.address));
    plan.new_subnet = Some(NewSubnet { cidr, gateway });
    plan
}

/// The one device that can be a gateway, or `None` when there is a choice to make.
fn only_gateway<'a>(devices: &[&'a Device]) -> Option<&'a Id> {
    let mut found = devices.iter().filter(|d| is_gateway(d));
    let first = found.next()?;
    found.next().is_none().then_some(&first.id)
}

fn is_gateway(device: &Device) -> bool {
    matches!(
        device.device_type,
        DeviceType::Router
            | DeviceType::SdwanEdge
            | DeviceType::CellularRouter
            | DeviceType::Firewall
            | DeviceType::Switch
    ) && routes_between_networks(device)
}

/// Plans a new subnet for the devices in `selection` that have no address: the
/// next free /24 in 10.0.0.0/8, with their lone router or firewall as its gateway.
/// `None` when none of them needs one.
pub fn plan_segment(doc: &Document, selection: &HashSet<Id>) -> Option<AddressPlan> {
    let targets: Vec<&Device> = doc
        .devices
        .iter()
        .filter(|d| selection.contains(&d.id) && is_addressable(&d.device_type) && !has_address(d))
        .collect();
    if targets.is_empty() {
        return None;
    }
    let cidr = next_free_subnet(doc)?;
    Some(fill(cidr, &targets, HostAllocator::default()))
}

/// A subnet to add: for the first VLAN that has none, in the way the others were given out.
/// Where VLAN 10 is 10.20.10.0/24, VLAN 40 is offered 10.20.40.0/24.
pub fn next_subnet(doc: &Document) -> Option<Subnet> {
    let have: HashSet<i64> = doc.subnets.iter().filter_map(|s| s.vlan_id).collect();
    let vlan = doc.vlans.iter().find(|v| (1..=255).contains(&v.vlan_id) && !have.contains(&v.vlan_id));
    let taken: Vec<Cidr> = ranges(doc).into_iter().map(|r| r.cidr).collect();
    let alike = vlan.and_then(|vlan| {
        // Those that carry the number of their VLAN in them, with the first two numbers they share.
        let mut ways: Vec<[u8; 2]> = Vec::new();
        for s in doc.subnets.iter() {
            let Some((IpAddr::V4(net), 24)) = Cidr::parse(&s.cidr).map(|c| (c.network(), c.prefix())) else {
                continue;
            };
            let [a, b, c, _] = net.octets();
            if s.vlan_id == Some(i64::from(c)) {
                ways.push([a, b]);
            }
        }
        let first = ways.iter().copied().max_by_key(|w| ways.iter().filter(|o| *o == w).count())?;
        let third = u8::try_from(vlan.vlan_id).ok()?;
        let cidr = Cidr::new(Ipv4Addr::new(first[0], first[1], third, 0).into(), 24)?;
        (!taken.iter().any(|t| t.overlaps(&cidr)) && !used(doc).any(|ip| cidr.contains(ip))).then_some(cidr)
    });
    let cidr = alike.or_else(|| next_free_subnet(doc))?;
    let mut made = Subnet::new(cidr.to_string());
    if let Some(vlan) = vlan {
        made.vlan_id = Some(vlan.vlan_id);
        made.name = Some(vlan.name.clone()).filter(|n| !n.trim().is_empty());
    }
    Some(made)
}

/// The lowest /24 in 10.0.0.0/8 that no subnet overlaps and no address is in.
pub fn next_free_subnet(doc: &Document) -> Option<Cidr> {
    let taken: Vec<Cidr> = ranges(doc).into_iter().map(|r| r.cidr).filter(Cidr::is_ipv4).collect();
    let used: HashSet<Cidr> = used(doc).filter_map(|ip| Cidr::new(ip, 24)).collect();
    (0..=u16::MAX).find_map(|n| {
        let [b, c] = n.to_be_bytes();
        let cidr = Cidr::new(Ipv4Addr::new(10, b, c, 0).into(), 24)?;
        (!used.contains(&cidr) && !taken.iter().any(|t| t.overlaps(&cidr))).then_some(cidr)
    })
}

/// Plans an address for every port without one, from the subnet its device's own
/// address is in, or for the devices in `only`. Devices whose subnet is not known are
/// left alone.
pub fn plan_port_addresses(doc: &Document, only: Option<&HashSet<Id>>) -> AddressPlan {
    let ranges = ranges(doc);
    let index: CidrIndex<&Range> = ranges.iter().map(|r| (r.cidr, r)).collect();
    let mut allocator = HostAllocator::new(used(doc));
    let mut plan = AddressPlan::default();
    for device in doc.devices.iter().filter(|d| only.is_none_or(|ids| ids.contains(&d.id))) {
        let own = device.management_ip.as_deref().and_then(parse_host);
        let Some((cidr, range)) = own.and_then(|ip| index.best(ip)) else { continue };
        let bare = |ip: &Option<String>| ip.as_deref().is_none_or(|ip| ip.trim().is_empty());
        for port in device.interfaces.iter().filter(|p| bare(&p.ip)) {
            let Some(ip) = allocator.next(cidr, range.gateway) else {
                plan.unassigned.push(device.id.clone());
                break;
            };
            plan.assignments.push(Assignment {
                device: device.id.clone(),
                port: Some(port.id.clone()),
                address: ip.to_string(),
            });
        }
    }
    plan
}

/// Why a shared address could not be resolved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stuck {
    /// No subnet holds it, so there is nowhere to take a free address from.
    NoSubnet,
    SubnetFull,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DuplicatePlan {
    pub assignments: Vec<Assignment>,
    /// Addresses that stay shared, and why.
    pub stuck: Vec<(IpAddr, Stuck)>,
}

/// Plans new addresses for all but one holder of each shared address.
///
/// If it is a subnet's gateway address, a router or firewall keeps it. Otherwise
/// the first in the design does, a device's own address before its ports'.
pub fn plan_duplicates(doc: &Document) -> DuplicatePlan {
    let ranges = ranges(doc);
    let index: CidrIndex<&Range> = ranges.iter().map(|r| (r.cidr, r)).collect();
    let mut holders: HashMap<IpAddr, Vec<Slot>> = HashMap::new();
    let mut order = Vec::new();
    for slot in slots(doc) {
        let Some(ip) = parse_host(slot.text) else { continue };
        let list = holders.entry(ip).or_default();
        list.push(slot);
        if list.len() == 2 {
            order.push(ip);
        }
    }
    let mut allocator = HostAllocator::new(holders.keys().copied());
    let mut plan = DuplicatePlan::default();
    for ip in order {
        let Some((cidr, range)) = index.best(ip) else {
            plan.stuck.push((ip, Stuck::NoSubnet));
            continue;
        };
        let holders = &holders[&ip];
        let keeps = match range.gateway {
            Some(gateway) if gateway == ip => holders.iter().position(|s| is_gateway(s.device)).unwrap_or(0),
            _ => 0,
        };
        for (_, slot) in holders.iter().enumerate().filter(|(i, _)| *i != keeps) {
            let Some(free) = allocator.next(cidr, range.gateway) else {
                plan.stuck.push((ip, Stuck::SubnetFull));
                break;
            };
            let address = match slot.text.split_once('/') {
                Some((_, prefix)) => format!("{free}/{}", prefix.trim()),
                None => free.to_string(),
            };
            plan.assignments.push(Assignment {
                device: slot.device.id.clone(),
                port: slot.port.cloned(),
                address,
            });
        }
    }
    plan
}

/// A gateway to set on a subnet that has none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GatewayAssignment {
    pub subnet: Id,
    pub gateway: IpAddr,
}

/// Finds gateways for subnets without one: the address of the only router,
/// firewall or layer 3 switch inside. With several to choose from, or none, the
/// subnet is left for the user.
///
/// On a line to a provider the gateway is the far end, and never your own equipment.
pub fn plan_gateways(doc: &Document) -> Vec<GatewayAssignment> {
    find_gateways(doc).0
}

/// Subnets on a line to a provider where nothing in the design tells the far end's
/// address. Only the provider knows it, so none is suggested.
pub fn unclear_gateways(doc: &Document) -> HashSet<Id> {
    find_gateways(doc).1
}

fn find_gateways(doc: &Document) -> (Vec<GatewayAssignment>, HashSet<Id>) {
    let ranges = ranges(doc);
    let index: CidrIndex<&Id> = ranges.iter().map(|r| (r.cidr, &r.subnet.id)).collect();
    let mut inside: HashMap<&Id, Vec<(IpAddr, Slot)>> = HashMap::new();
    for slot in slots(doc) {
        let Some(ip) = parse_host(slot.text) else { continue };
        for (_, subnet) in index.matches(ip) {
            inside.entry(*subnet).or_default().push((ip, slot));
        }
    }
    let lines = Lines::new(doc);
    let (mut found, mut unclear) = (Vec::new(), HashSet::new());
    let without = |r: &&Range| r.subnet.gateway.as_deref().is_none_or(|g| g.trim().is_empty());
    for range in ranges.iter().filter(without) {
        let id = &range.subnet.id;
        let Some(held) = inside.get(id) else { continue };
        let ours: HashSet<IpAddr> =
            held.iter().filter(|(_, s)| is_gateway(s.device)).map(|(ip, _)| *ip).collect();
        let all: HashSet<IpAddr> = held.iter().map(|(ip, _)| *ip).collect();
        let hosts = range.cidr.hosts();
        // Only the two ends fit in, and one is yours, so the other is the way on.
        let pair = hosts.count == 2;
        let alone = all.len() == 1 && ours.len() == 1;
        let public = |ip: &IpAddr| matches!(ip, IpAddr::V4(ip) if !ip.is_private());
        let line = held.iter().any(|(ip, slot)| is_gateway(slot.device) && lines.lead_out(slot, public(ip)));
        let gateway = if line || (alone && (pair || all.iter().all(public))) {
            let far: HashSet<IpAddr> =
                held.iter().filter(|(_, s)| is_beyond(&s.device.device_type)).map(|(ip, _)| *ip).collect();
            let other = [hosts.first, hosts.last].into_iter().find(|ip| !all.contains(ip));
            let only = far.iter().next().copied().filter(|_| far.len() == 1);
            let gateway = only.or(other.filter(|_| pair && alone));
            if gateway.is_none() {
                unclear.insert(id.clone());
            }
            gateway
        } else {
            ours.iter().next().copied().filter(|_| ours.len() == 1)
        };
        found.extend(gateway.map(|gateway| GatewayAssignment { subnet: id.clone(), gateway }));
    }
    (found, unclear)
}

/// What stands at a provider's end of a line.
fn is_beyond(kind: &DeviceType) -> bool {
    use DeviceType::*;
    matches!(kind, Isp | Cloud | Modem | Ont | SatelliteTerminal | InternetGateway)
}

/// The port a line is in, by its id and by its name.
type LineEnd<'a> = (Option<&'a Id>, Option<&'a str>);

/// Where the lines to providers come in.
struct Lines<'a> {
    /// By device.
    ends: HashMap<&'a Id, Vec<LineEnd<'a>>>,
}

impl<'a> Lines<'a> {
    fn new(doc: &'a Document) -> Self {
        let mut ends: HashMap<_, Vec<_>> = HashMap::new();
        let beyond = |id: &Id| doc.devices.get(id.as_str()).is_some_and(|d| is_beyond(&d.device_type));
        for link in doc.links.iter() {
            if beyond(&link.target_id) {
                let port = (link.source_iface_id.as_ref(), link.source_interface.as_deref());
                ends.entry(&link.source_id).or_default().push(port);
            }
            if beyond(&link.source_id) {
                let port = (link.target_iface_id.as_ref(), link.target_interface.as_deref());
                ends.entry(&link.target_id).or_default().push(port);
            }
        }
        Self { ends }
    }

    /// Whether an address is on a line to a provider. Where the drawing does not say which
    /// port the line is in, an address of the public internet is taken to be the one.
    fn lead_out(&self, slot: &Slot, public: bool) -> bool {
        let Some(ends) = self.ends.get(&slot.device.id) else { return false };
        let name = slot.port.and_then(|id| slot.device.interface(id.as_str())).map(|p| p.name.trim());
        ends.iter().any(|(id, typed)| match (id, typed) {
            (Some(id), _) => slot.port == Some(id),
            (None, Some(typed)) if !typed.trim().is_empty() => {
                name.is_some_and(|name| name.eq_ignore_ascii_case(typed.trim()))
            }
            _ => public,
        })
    }
}

pub fn set_gateways(doc: &mut Document, gateways: &[GatewayAssignment]) {
    for g in gateways {
        doc.subnets.update(g.subnet.as_str(), |s| s.gateway = Some(g.gateway.to_string()));
    }
}

/// A subnet to add, with the addresses it takes in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoveringSubnet {
    pub cidr: Cidr,
    pub addresses: Vec<IpAddr>,
}

/// Plans subnets around addresses that are in none: a /24 each, or a /64 for IPv6.
/// One that would overlap a subnet already there is left out. A design with no
/// subnets at all gets none, because nothing in it is out of place yet.
pub fn plan_covering_subnets(doc: &Document) -> Vec<CoveringSubnet> {
    let index: CidrIndex<()> = ranges(doc).into_iter().map(|r| (r.cidr, ())).collect();
    let existing: Vec<Cidr> = ranges(doc).into_iter().map(|r| r.cidr).collect();
    if existing.is_empty() {
        return Vec::new();
    }
    let mut groups: BTreeMap<Cidr, Vec<IpAddr>> = BTreeMap::new();
    for ip in used(doc).filter(|ip| index.best(*ip).is_none()) {
        if let Some(cidr) = Cidr::new(ip, if ip.is_ipv4() { 24 } else { 64 }) {
            groups.entry(cidr).or_default().push(ip);
        }
    }
    groups
        .into_iter()
        .filter(|(cidr, _)| !existing.iter().any(|e| e.overlaps(cidr)))
        .map(|(cidr, mut addresses)| {
            addresses.sort_unstable();
            addresses.dedup();
            CoveringSubnet { cidr, addresses }
        })
        .collect()
}

/// Adds the planned subnets and returns their ids.
pub fn add_covering_subnets(doc: &mut Document, plan: &[CoveringSubnet]) -> Vec<Id> {
    plan.iter().map(|c| NewSubnet { cidr: c.cidr, gateway: None }.add_to(doc)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::*;

    fn with_subnets(mut doc: Document, subnets: &[(&str, &str)]) -> Document {
        for (cidr, gateway) in subnets {
            let mut s = Subnet::new(*cidr);
            s.id = (*cidr).into();
            s.gateway = (!gateway.is_empty()).then(|| (*gateway).into());
            doc.subnets.insert(s);
        }
        doc
    }

    fn set(doc: &mut Document, device: &str, ip: &str) {
        doc.devices.update(device, |d| d.management_ip = Some(ip.into()));
    }

    fn set_ports(doc: &mut Document, device: &str, ips: &[&str]) {
        doc.devices.update(device, |d| {
            d.interfaces = ips
                .iter()
                .enumerate()
                .map(|(i, ip)| port(&format!("p{i}"), |p| p.ip = (!ip.is_empty()).then(|| (*ip).into())))
                .collect();
        });
    }

    fn show(assignments: &[Assignment]) -> Vec<String> {
        assignments
            .iter()
            .map(|a| match &a.port {
                Some(port) => format!("{}:{port} {}", a.device, a.address),
                None => format!("{} {}", a.device, a.address),
            })
            .collect()
    }

    #[test]
    fn a_port_is_offered_an_address_that_suits_it() {
        let mut doc = with_subnets(Document::new("t"), &[("10.0.0.0/24", "10.0.0.1"), ("10.0.20.0/24", "")]);
        add(&mut doc, DeviceType::Switch, "sw");
        set_ports(&mut doc, "sw", &["10.0.20.1", "", ""]);
        doc.subnets.update("10.0.20.0/24", |s| s.vlan_id = Some(20));
        doc.devices.update("sw", |d| d.interfaces[1].vlan = Some(20));
        set(&mut doc, "sw", "10.0.0.2");
        let offer = |doc: &Document, port: &str| {
            suggest_port_address(doc, &"sw".into(), &port.into()).map(|ip| ip.to_string())
        };
        assert_eq!(offer(&doc, "p1").as_deref(), Some("10.0.20.2"));
        assert_eq!(offer(&doc, "p2").as_deref(), Some("10.0.0.3"));
        assert_eq!(offer(&doc, "gone"), None);
        assert_eq!(offer(&with_subnets(Document::new("t"), &[]), "p1"), None);
    }

    #[test]
    fn a_design_without_subnets_gets_one_with_its_router_as_gateway() {
        let mut doc = design("isp:ISP end-user:PC router:R switch:S", "");
        let plan = plan_addresses(&doc, None);
        assert_eq!(show(&plan.assignments), ["R 10.0.0.1", "PC 10.0.0.2", "S 10.0.0.3"]);
        plan.apply(&mut doc);
        let subnet = doc.subnets.at(0).unwrap();
        assert_eq!((subnet.cidr.as_str(), subnet.gateway.as_deref()), ("10.0.0.0/24", Some("10.0.0.1")));
        assert!(plan_addresses(&doc, None).is_empty(), "nothing left to do");
        // With two routers there is no telling which one is the gateway.
        let two = plan_addresses(&design("router:A router:B", ""), None);
        assert_eq!(two.new_subnet.unwrap().gateway, None);
    }

    #[test]
    fn the_new_subnet_is_big_enough() {
        let mut doc = Document::new("Big");
        for i in 0..600 {
            add(&mut doc, DeviceType::Server, &format!("s{i}"));
        }
        let plan = plan_addresses(&doc, None);
        assert_eq!(plan.new_subnet.unwrap().cidr.to_string(), "10.0.0.0/22");
        assert!(plan.unassigned.is_empty());
        assert_eq!(plan.assignments.iter().map(|a| &a.address).collect::<HashSet<_>>().len(), 600);
    }

    #[test]
    fn existing_addresses_and_the_gateway_are_never_given_out() {
        let doc = design("server:A server:B server:C server:D", "");
        let mut doc = with_subnets(doc, &[("10.0.0.0/24", "10.0.0.1")]);
        set(&mut doc, "A", "10.0.0.2/24");
        set_ports(&mut doc, "A", &["10.0.0.3"]);
        let plan = plan_addresses(&doc, None);
        assert_eq!(show(&plan.assignments), ["B 10.0.0.4", "C 10.0.0.5", "D 10.0.0.6"]);
        let only = plan_addresses(&doc, Some(&ids("C")));
        assert_eq!(show(&only.assignments), ["C 10.0.0.4"]);
        assert_eq!(suggest_address(&doc, &"D".into()).unwrap().to_string(), "10.0.0.4");
    }

    #[test]
    fn without_subnets_a_suggestion_goes_by_the_addresses_there_are() {
        let mut doc = design("firewall:FW switch:SW server:SRV", "");
        let suggested = |doc: &Document| suggest_address(doc, &"SW".into()).map(|ip| ip.to_string());
        assert_eq!(suggested(&doc), None);
        set(&mut doc, "SRV", "10.0.0.9");
        assert_eq!(suggested(&doc), None, "an address alone does not say how large its network is");
        set(&mut doc, "FW", "192.168.10.1/24");
        set_ports(&mut doc, "FW", &["203.0.113.2/30"]);
        assert_eq!(suggested(&doc).as_deref(), Some("192.168.10.2"));
        set(&mut doc, "SRV", "192.168.10.2/24");
        assert_eq!(suggested(&doc).as_deref(), Some("192.168.10.3"));
    }

    #[test]
    fn a_full_subnet_overflows_into_the_next_and_then_says_so() {
        let doc = design("server:A server:B server:C server:D", "");
        let doc = with_subnets(doc, &[("10.0.0.0/30", ""), ("10.0.1.0/32", "")]);
        let plan = plan_addresses(&doc, None);
        assert_eq!(show(&plan.assignments), ["A 10.0.0.1", "B 10.0.0.2", "C 10.0.1.0"]);
        assert_eq!(plan.unassigned, [Id::from("D")]);
    }

    #[test]
    fn a_device_on_a_vlan_is_addressed_in_that_vlans_subnet() {
        let doc = design("switch:SW camera:CAM", "");
        let mut doc = with_subnets(doc, &[("10.0.10.0/24", ""), ("10.0.20.0/24", "")]);
        for (cidr, vlan) in [("10.0.10.0/24", 10), ("10.0.20.0/24", 20)] {
            doc.subnets.update(cidr, |s| s.vlan_id = Some(vlan));
        }
        join_with(&mut doc, "SW", "CAM", |l| l.vlan = Some("20".into()));
        assert_eq!(suggest_address(&doc, &"CAM".into()).unwrap().to_string(), "10.0.20.1");
    }

    #[test]
    fn unreadable_subnets_are_not_papered_over() {
        let doc = with_subnets(design("server:A", ""), &[("ten dot nothing", "")]);
        let plan = plan_addresses(&doc, None);
        assert_eq!((plan.new_subnet, plan.unassigned.len()), (None, 1));
    }

    #[test]
    fn a_segment_takes_the_next_free_block() {
        let doc = design("firewall:FW server:A server:B isp:ISP", "");
        let mut doc = with_subnets(doc, &[("10.0.0.0/23", "")]);
        set(&mut doc, "B", "10.0.2.9");
        let plan = plan_segment(&doc, &ids("FW A B ISP")).unwrap();
        assert_eq!(show(&plan.assignments), ["FW 10.0.3.1", "A 10.0.3.2"]);
        let subnet = plan.new_subnet.unwrap();
        assert_eq!((subnet.cidr.to_string().as_str(), subnet.gateway.is_some()), ("10.0.3.0/24", true));
        assert_eq!(plan_segment(&doc, &ids("B ISP")), None);
    }

    #[test]
    fn ports_take_addresses_from_their_devices_subnet() {
        let doc = design("router:R server:LOST server:NONE", "");
        let mut doc = with_subnets(doc, &[("10.0.0.0/8", ""), ("10.0.5.0/24", "10.0.5.1")]);
        set(&mut doc, "R", "10.0.5.2");
        set(&mut doc, "LOST", "192.168.0.5");
        for device in ["R", "LOST", "NONE"] {
            set_ports(&mut doc, device, &["", "10.0.5.3", ""]);
        }
        doc.devices.update("LOST", |d| d.interfaces[1].ip = None);
        doc.devices.update("NONE", |d| d.interfaces[1].ip = None);
        let plan = plan_port_addresses(&doc, None);
        assert_eq!(show(&plan.assignments), ["R:p0 10.0.5.4", "R:p2 10.0.5.5"]);
        assert!(plan_port_addresses(&doc, Some(&ids("LOST NONE"))).is_empty());
    }

    #[test]
    fn all_but_one_holder_of_a_shared_address_move() {
        let doc = design("server:A server:B server:C", "");
        let mut doc = with_subnets(doc, &[("10.0.0.0/24", "10.0.0.1")]);
        set(&mut doc, "A", "10.0.0.5");
        set(&mut doc, "B", "10.0.0.5/24");
        set_ports(&mut doc, "C", &["10.0.0.5", "10.0.0.2"]);
        let plan = plan_duplicates(&doc);
        assert_eq!(show(&plan.assignments), ["B 10.0.0.3/24", "C:p0 10.0.0.4"]);
        assign(&mut doc, &plan.assignments);
        assert_eq!(plan_duplicates(&doc), DuplicatePlan::default());
    }

    #[test]
    fn the_router_keeps_a_shared_gateway_address() {
        let mut doc = with_subnets(design("server:A router:R", ""), &[("10.0.0.0/24", "10.0.0.1")]);
        set(&mut doc, "A", "10.0.0.1");
        set(&mut doc, "R", "10.0.0.1");
        assert_eq!(show(&plan_duplicates(&doc).assignments), ["A 10.0.0.2"]);
    }

    #[test]
    fn a_duplicate_that_cannot_be_fixed_says_why() {
        let mut doc = with_subnets(design("server:A server:B server:C", ""), &[("10.0.0.4/31", "")]);
        for device in ["A", "B", "C"] {
            set(&mut doc, device, "10.0.0.5");
        }
        let plan = plan_duplicates(&doc);
        assert_eq!(show(&plan.assignments), ["B 10.0.0.4"]);
        assert_eq!(plan.stuck, [(parse_host("10.0.0.5").unwrap(), Stuck::SubnetFull)]);
        doc.subnets.retain(|_| false);
        assert_eq!(plan_duplicates(&doc).stuck[0].1, Stuck::NoSubnet);
        // One address, two spellings.
        set(&mut doc, "A", "2001:db8::1");
        set(&mut doc, "B", "2001:0db8:0::1/64");
        assert_eq!(plan_duplicates(&doc).stuck.len(), 1);
    }

    #[test]
    fn gateways_are_adopted_only_when_there_is_no_choice() {
        let doc = design("router:R1 router:R2 server:S switch:L3", "");
        let subnets =
            [("10.0.0.0/24", ""), ("10.0.1.0/24", ""), ("10.0.2.0/24", "10.0.2.254"), ("10.0.3.0/24", "")];
        let mut doc = with_subnets(doc, &subnets);
        set(&mut doc, "R1", "10.0.0.1/24");
        set_ports(&mut doc, "R1", &["10.0.1.1", "10.0.2.1"]);
        set(&mut doc, "R2", "10.0.1.2");
        set(&mut doc, "S", "10.0.0.9");
        set(&mut doc, "L3", "10.0.3.1");
        let plan = plan_gateways(&doc);
        assert_eq!(plan.iter().map(|g| g.subnet.as_str()).collect::<Vec<_>>(), ["10.0.0.0/24"]);
        doc.devices.update("L3", |d| d.role = Some("L3 core".into()));
        let plan = plan_gateways(&doc);
        set_gateways(&mut doc, &plan);
        let gateways: Vec<_> = doc.subnets.iter().map(|s| s.gateway.as_deref()).collect();
        assert_eq!(gateways, [Some("10.0.0.1"), None, Some("10.0.2.254"), Some("10.0.3.1")]);
    }

    #[test]
    fn a_line_to_a_provider_has_its_gateway_at_the_far_end() {
        let line = |cidr: &str, ours: &str, theirs: &str, port: bool| {
            let mut doc = with_subnets(
                design("isp:ISP firewall:FW", "ISP-FW"),
                &[(cidr, ""), ("10.0.0.0/24", ""), ("192.0.2.0/29", "")],
            );
            set_ports(&mut doc, "FW", &[ours, "10.0.0.1/24"]);
            if !theirs.is_empty() {
                set(&mut doc, "ISP", theirs);
            }
            if port {
                let id = doc.devices.get("FW").unwrap().interfaces[0].id.clone();
                let link = doc.links.at(0).unwrap().id.clone();
                doc.links.update(link.as_str(), |l| {
                    let end = if l.source_id == "FW".into() {
                        &mut l.source_iface_id
                    } else {
                        &mut l.target_iface_id
                    };
                    *end = Some(id);
                });
            }
            let found =
                plan_gateways(&doc).into_iter().map(|g| (g.subnet.to_string(), g.gateway.to_string()));
            let mut found: Vec<_> = found.collect();
            found.sort();
            // The network behind it still has the firewall for its gateway.
            assert_eq!(found.remove(0), ("10.0.0.0/24".to_owned(), "10.0.0.1".to_owned()));
            (found.pop().map(|(_, gateway)| gateway), unclear_gateways(&doc).contains(cidr))
        };
        for port in [true, false] {
            let far = |ip: &str| (Some(ip.to_owned()), false);
            assert_eq!(line("203.0.113.0/30", "203.0.113.2/30", "", port), far("203.0.113.1"));
            assert_eq!(line("203.0.113.0/30", "203.0.113.1/30", "", port), far("203.0.113.2"));
            assert_eq!(line("203.0.113.0/31", "203.0.113.1/31", "", port), far("203.0.113.0"));
            assert_eq!(line("203.0.113.0/29", "203.0.113.2/29", "203.0.113.6", port), far("203.0.113.6"));
            // One of several, and only the provider knows which.
            assert_eq!(line("203.0.113.0/29", "203.0.113.2/29", "", port), (None, true));
        }
        // A private line to a carrier, by the port it is in.
        assert_eq!(line("172.16.0.0/29", "172.16.0.2/29", "", true), (None, true));
    }

    #[test]
    fn stray_addresses_get_a_subnet_that_overlaps_nothing() {
        let doc = design("server:A server:B server:C server:D", "");
        let mut doc = with_subnets(doc, &[("10.0.0.0/25", "")]);
        set(&mut doc, "A", "10.0.0.200"); // its /24 would overlap the /25
        set(&mut doc, "B", "192.0.2.9");
        set_ports(&mut doc, "B", &["192.0.2.4/24"]);
        set(&mut doc, "C", "10.0.0.7");
        set(&mut doc, "D", "2001:db8:0:5::1");
        let plan = plan_covering_subnets(&doc);
        let shown: Vec<_> = plan.iter().map(|c| (c.cidr.to_string(), c.addresses.len())).collect();
        assert_eq!(shown, [("192.0.2.0/24".to_owned(), 2), ("2001:db8:0:5::/64".to_owned(), 1)]);
        add_covering_subnets(&mut doc, &plan);
        assert_eq!(doc.subnets.len(), 3);
        doc.subnets.retain(|_| false);
        assert!(plan_covering_subnets(&doc).is_empty());
    }

    #[test]
    fn a_new_subnet_follows_the_way_the_others_were_given_out() {
        let mut doc = Document::new("Lab");
        for (vlan, name) in [(10, "Office"), (40, "Things"), (300, "Far")] {
            doc.vlans.insert(nexmap_model::Vlan::new(vlan, name));
        }
        assert_eq!(next_subnet(&doc).map(|s| s.vlan_id), Some(Some(10)), "the first VLAN without one");
        doc.subnets.insert(Subnet { vlan_id: Some(10), ..Subnet::new("10.20.10.0/24") });
        let made = next_subnet(&doc).unwrap();
        assert_eq!(
            (made.cidr.as_str(), made.vlan_id, made.name.as_deref()),
            ("10.20.40.0/24", Some(40), Some("Things"))
        );
        // What runs in a range keeps it from being given away.
        doc.services.insert(nexmap_model::Service {
            address: Some("10.20.40.2".into()),
            ..nexmap_model::Service::new("Hub")
        });
        assert_ne!(next_subnet(&doc).unwrap().cidr, "10.20.40.0/24");
    }

    #[test]
    fn an_address_of_a_service_is_not_given_out_again() {
        let mut doc = Document::new("Lab");
        doc.subnets.insert(Subnet::new("192.168.7.0/24"));
        let layer = doc.layers.at(0).unwrap().id.clone();
        let device = Device::new(DeviceType::Server, 0., 0., layer);
        let id = device.id.clone();
        doc.devices.insert(device);
        let first = suggest_address(&doc, &id).unwrap();
        doc.services.insert(nexmap_model::Service {
            address: Some(first.to_string()),
            ..nexmap_model::Service::new("Hub")
        });
        assert_ne!(suggest_address(&doc, &id), Some(first));
    }
}
