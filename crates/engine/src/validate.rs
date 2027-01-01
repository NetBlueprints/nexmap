//! Every check on the Validation tab.
//!
//! Each check is linear, or linear plus its findings, so the whole design can be
//! checked after every edit.

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    net::IpAddr,
};

use nexmap_model::{
    Device, DeviceType, Document, Id, Link, LinkMode, LocationKind, Mount, PortRef, Rack, Running, Subnet,
    far_words,
};

use crate::{
    fit::{self, Connector},
    ip::{Cidr, CidrIndex, is_dhcp, is_valid_address, parse_host, parse_ip, strip_prefix},
    issue::{Code, Issue},
    slot::Slot,
    topology::{display_name, expects_logical_links, is_parked},
};

/// Overlaps come in pairs, so a damaged file could hold millions. Past this many
/// of one kind the list says there are more instead of naming them.
const MAX_PAIRS: usize = 1000;
/// Jacks that fit across one row of a 19-inch panel.
const PORTS_PER_ROW: usize = 24;
/// Rows that fit in one rack unit.
const ROWS_PER_UNIT: usize = 2;

/// Checks a whole design. Most serious findings first.
pub fn validate(document: &Document) -> Vec<Issue> {
    let devices = Devices::new(document);
    let mut issues = Vec::new();
    check_locations(document, &mut issues);
    check_couplings(document, &devices, &mut issues);
    check_panels(document, &mut issues);
    let plan = check_subnets(document, &mut issues);
    check_addresses(document, &plan, &mut issues);
    check_vlans(document, &mut issues);
    check_racks(document, &mut issues);
    check_links(document, &devices, &mut issues);
    check_names(document, &mut issues);
    check_connections(document, &mut issues);
    check_folders(document, &mut issues);
    issues.sort_by_key(|issue| Reverse(issue.severity()));
    issues
}

/// Devices by id, and ports by id within a device.
struct Devices<'a> {
    by_id: HashMap<&'a str, &'a Device>,
    /// Only for devices with so many ports that a plain search would add up.
    ports: HashMap<&'a str, HashMap<&'a str, usize>>,
}

impl<'a> Devices<'a> {
    const FEW_PORTS: usize = 64;

    fn new(document: &'a Document) -> Self {
        let ports = document
            .devices
            .iter()
            .filter(|d| d.interfaces.len() > Self::FEW_PORTS)
            .map(|d| {
                // Reversed so the first of a repeated id wins, as in a plain search.
                let ports = d.interfaces.iter().enumerate().rev();
                (d.id.as_str(), ports.map(|(i, port)| (port.id.as_str(), i)).collect())
            })
            .collect();
        Self { by_id: document.devices.iter().map(|d| (d.id.as_str(), d)).collect(), ports }
    }

    fn port(&self, device: &'a Device, id: &str) -> Option<&'a nexmap_model::Interface> {
        match self.ports.get(device.id.as_str()) {
            Some(ports) => device.interfaces.get(*ports.get(id)?),
            None => device.interface(id),
        }
    }
}

fn check_locations(document: &Document, issues: &mut Vec<Issue>) {
    let locations = &document.locations;
    let looping = looping_locations(document);
    if !looping.is_empty() {
        let names: Vec<&str> =
            looping.iter().filter_map(|id| locations.get(id.as_str())).map(|l| l.name.as_str()).collect();
        let message = format!(
            "These locations are inside each other: {}. Move one of them to break the loop.",
            names.join(", ")
        );
        issues.push(Issue::new(Code::LocationLoop, message, looping));
    }

    let mut siblings: HashMap<_, Vec<&Id>> = HashMap::new();
    for location in locations.iter() {
        // A location is called by its code where it has one.
        let token =
            location.code.as_deref().map(str::trim).filter(|c| !c.is_empty()).unwrap_or(&location.name);
        siblings.entry((&location.parent_id, token.trim().to_lowercase())).or_default().push(&location.id);

        let Some(parent_id) = &location.parent_id else { continue };
        let Some(parent) = locations.get(parent_id.as_str()) else {
            let message = format!(
                "{} is inside a location that no longer exists, so it is shown at the top level.",
                location.name
            );
            issues.push(Issue::new(Code::LocationOrphan, message, [&location.id]));
            continue;
        };
        if let (Some(inner), Some(outer)) = (rank(&location.kind), rank(&parent.kind))
            && inner < outer
        {
            let message = format!(
                "{} ({}) is inside {} ({}), which is an unusual order.",
                location.name, location.kind, parent.name, parent.kind
            );
            issues.push(Issue::new(Code::LocationNesting, message, [&location.id, parent_id]));
        }
    }
    let mut repeated: Vec<_> = siblings.into_iter().filter(|(_, ids)| ids.len() > 1).collect();
    repeated.sort_by_key(|(_, ids)| locations.position(ids[0].as_str()));
    for ((_, token), ids) in repeated {
        let message = format!(
            "{} locations in the same place are called “{token}”, so their paths look the same.",
            ids.len()
        );
        issues.push(Issue::new(Code::LocationDuplicate, message, ids));
    }

    let gone = |id: &Option<Id>| id.as_ref().is_some_and(|id| !locations.contains(id.as_str()));
    for rack in document.racks.iter().filter(|r| gone(&r.location_id)) {
        let message = format!("Rack {} is in a location that no longer exists.", rack.name);
        issues.push(Issue::new(Code::LocationMissing, message, [&rack.id]));
    }
    for device in document.devices.iter().filter(|d| gone(&d.location_id)) {
        let message = format!("{} is in a location that no longer exists.", display_name(device));
        issues.push(Issue::new(Code::LocationMissing, message, [&device.id]));
    }
}

/// From widest to narrowest. `None` for a kind we do not know.
fn rank(kind: &LocationKind) -> Option<usize> {
    LocationKind::ALL.iter().position(|known| known == kind)
}

/// Locations that are their own ancestor.
fn looping_locations(document: &Document) -> Vec<&Id> {
    let locations = &document.locations;
    let mut settled: HashSet<&Id> = HashSet::new();
    let mut looping = Vec::new();
    for start in locations.iter() {
        let mut path: Vec<&Id> = Vec::new();
        let mut on_path = HashSet::new();
        let mut next = Some(start);
        while let Some(location) = next {
            if settled.contains(&location.id) {
                break;
            }
            if !on_path.insert(&location.id) {
                looping.extend(path.iter().skip_while(|id| **id != &location.id).copied());
                break;
            }
            path.push(&location.id);
            next = location.parent_id.as_ref().and_then(|id| locations.get(id.as_str()));
        }
        settled.extend(path);
    }
    looping
}

/// The two faces of a pass-through port must name each other. Reported, never
/// repaired: choosing which half to believe would rewire someone's records.
fn check_couplings(document: &Document, devices: &Devices, issues: &mut Vec<Issue>) {
    let mut everywhere: Option<HashSet<&str>> = None;
    for device in document.devices.iter() {
        for port in &device.interfaces {
            let Some(target) = &port.through_to else { continue };
            let (code, problem) = if *target == port.id {
                (Code::CouplingSelf, "is wired through to itself")
            } else if let Some(partner) = devices.port(device, target.as_str()) {
                if partner.through_to.as_ref() == Some(&port.id) {
                    continue;
                }
                (Code::CouplingOneSided, "is wired through to a port that is not wired back to it")
            } else {
                let all = everywhere.get_or_insert_with(|| {
                    document.devices.iter().flat_map(|d| &d.interfaces).map(|p| p.id.as_str()).collect()
                });
                if all.contains(target.as_str()) {
                    (
                        Code::CouplingCrossDevice,
                        "is wired through to a port on another device. Both must be on the same panel",
                    )
                } else {
                    (Code::CouplingMissing, "is wired through to a port that no longer exists")
                }
            };
            let message = format!("{} {} {problem}.", display_name(device), port.name);
            issues.push(Issue::new(code, message, [&device.id]).at(Some(&port.id)));
        }
    }
}

fn check_panels(document: &Document, issues: &mut Vec<Issue>) {
    for device in document.devices.iter().filter(|d| d.device_type == DeviceType::PatchPanel) {
        // The back of a port takes no room of its own.
        let (_, ports) = device.count_ports(|_| false);
        let units = device.ru_span.unwrap_or(1).max(1);
        let needed = ports.div_ceil(PORTS_PER_ROW).div_ceil(ROWS_PER_UNIT);
        if needed > units as usize {
            let message = format!(
                "{} has {ports} ports in {units}U. That many need at least {needed}U. Make it taller or split it.",
                display_name(device)
            );
            issues.push(Issue::new(Code::PanelOverCapacity, message, [&device.id]));
        }
    }
}

/// Checks the IP plan and returns the ranges it covers.
fn check_subnets(document: &Document, issues: &mut Vec<Issue>) -> CidrIndex<()> {
    let mut ranges: Vec<(Cidr, usize, &Subnet)> = Vec::new();
    for (position, subnet) in document.subnets.iter().enumerate() {
        match Cidr::parse(&subnet.cidr) {
            Some(cidr) if cidr.is_ipv4() => {
                issues.extend(check_gateway(subnet, cidr));
                ranges.push((cidr, position, subnet));
            }
            Some(_) => {
                let message = format!(
                    "{} is an IPv6 range. Its overlaps and gateway are not checked yet.",
                    subnet.cidr
                );
                issues.push(Issue::new(Code::Ipv6Subnet, message, [&subnet.id]));
            }
            // A line or a VPN may have a name and no range.
            None if subnet.cidr.trim().is_empty()
                && subnet.name.as_deref().is_some_and(|n| !n.trim().is_empty()) => {}
            None => {
                let message = format!("“{}” is not a valid range. Write it like 10.0.0.0/24.", subnet.cidr);
                issues.push(Issue::new(Code::InvalidSubnet, message, [&subnet.id]));
            }
        }
    }
    let covered = ranges.iter().map(|(cidr, ..)| (*cidr, ())).collect();

    // Ranges never partly overlap: they nest or are apart. In order of network,
    // wider first, the ranges still open around each new one all contain it.
    ranges.sort_by_key(|(cidr, position, _)| (*cidr, *position));
    let mut open: Vec<(Cidr, usize, &Subnet)> = Vec::new();
    let mut pairs = Vec::new();
    'sweep: for range in ranges {
        while open.last().is_some_and(|(outer, ..)| !outer.contains(range.0.network())) {
            open.pop();
        }
        for outer in &open {
            if pairs.len() == MAX_PAIRS {
                issues.push(more("overlapping subnets"));
                break 'sweep;
            }
            let (first, second) = if outer.1 < range.1 { (outer, &range) } else { (&range, outer) };
            pairs.push(((first.1, second.1), first.2, second.2));
        }
        open.push(range);
    }
    pairs.sort_by_key(|(order, ..)| *order);
    issues.extend(pairs.into_iter().map(|(_, a, b)| {
        Issue::new(
            Code::OverlappingSubnet,
            format!("Subnets {} and {} overlap.", a.cidr, b.cidr),
            [&a.id, &b.id],
        )
    }));
    covered
}

fn more(what: &str) -> Issue {
    Issue::new(
        Code::MoreFindings,
        format!("There are more {what} than are listed here. Fix some to see the rest."),
        [],
    )
}

fn check_gateway(subnet: &Subnet, cidr: Cidr) -> Option<Issue> {
    let range = &subnet.cidr;
    let issue = |code, message: String| Some(Issue::new(code, message, [&subnet.id]));
    let Some(gateway) = subnet.gateway.as_deref().map(str::trim).filter(|g| !g.is_empty()) else {
        return issue(Code::SubnetNoGateway, format!("Subnet {range} has no gateway."));
    };
    let hosts = cidr.hosts();
    let advice = if hosts.count == 1 {
        format!("Use {}.", hosts.first)
    } else {
        format!("Use an address from {} to {}.", hosts.first, hosts.last)
    };
    let Some(ip) = parse_ip(strip_prefix(gateway)).filter(IpAddr::is_ipv4) else {
        return issue(
            Code::GatewayInvalid,
            format!("Gateway “{gateway}” of {range} is not an IPv4 address. {advice}"),
        );
    };
    if !cidr.contains(ip) {
        return issue(Code::GatewayOutside, format!("Gateway {ip} is outside {range}. {advice}"));
    }
    if !hosts.contains(ip) {
        let kind = if ip == cidr.network() { "network" } else { "broadcast" };
        return issue(
            Code::GatewayUnusable,
            format!("Gateway {ip} is the {kind} address of {range}. {advice}"),
        );
    }
    None
}

fn check_addresses(document: &Document, plan: &CidrIndex<()>, issues: &mut Vec<Issue>) {
    // Text that is not an address is compared as text, so a repeated typing
    // mistake is still a repeat.
    #[derive(PartialEq, Eq, Hash)]
    enum Address<'a> {
        Ip(IpAddr),
        Text(&'a str),
    }
    let mut owners: HashMap<Address, (usize, Vec<&Id>)> = HashMap::new();
    let mut count = 0;
    for device in document.devices.iter() {
        let ports = device.interfaces.iter().map(|p| (Some(&p.id), p.ip.as_deref()));
        let all = std::iter::once((None, device.management_ip.as_deref())).chain(ports);
        let all = all.filter_map(|(port, raw)| Some((port, raw?.trim())));
        for (port, raw) in all.filter(|(_, raw)| !raw.is_empty() && !is_dhcp(raw)) {
            if !is_valid_address(raw) {
                let (code, what) = if raw.contains('/') {
                    (Code::InvalidCidr, "a valid address and prefix")
                } else {
                    (Code::InvalidIp, "a valid IP address")
                };
                let message = format!("“{raw}” on {} is not {what}.", display_name(device));
                issues.push(Issue::new(code, message, [&device.id]).at(port));
            }
            let ip = parse_host(raw);
            if let Some(ip) = ip.filter(|ip| !plan.is_empty() && ip.is_ipv4() && plan.best(*ip).is_none()) {
                let message = format!("{ip} on {} is not in any of your subnets.", display_name(device));
                issues.push(Issue::new(Code::IpOutsideSubnet, message, [&device.id]).at(port));
            }
            let address = ip.map_or(Address::Text(strip_prefix(raw)), Address::Ip);
            owners.entry(address).or_insert_with(|| (count, Vec::new())).1.push(&device.id);
            count += 1;
        }
    }
    let mut repeated: Vec<_> = owners.into_iter().filter(|(_, (_, ids))| ids.len() > 1).collect();
    repeated.sort_by_key(|(_, (first, _))| *first);
    for (address, (_, mut ids)) in repeated {
        let address = match address {
            Address::Ip(ip) => ip.to_string(),
            Address::Text(text) => text.to_owned(),
        };
        let message = format!("{address} is used in {} places.", ids.len());
        // Two ports of one device are next to each other here.
        ids.dedup();
        issues.push(Issue { address: Some(address), ..Issue::new(Code::DuplicateIp, message, ids) });
    }
}

/// Folders on machines that nobody has added. All that is said of what stops is too low then.
fn check_folders(document: &Document, issues: &mut Vec<Issue>) {
    let missing = document.far_missing();
    if missing.is_empty() {
        return;
    }
    let running = Running::new(document);
    for (host, services) in missing {
        let mut on: Vec<&Id> = services.iter().filter_map(|s| Some(&running.machine(s)?.id)).collect();
        on.sort();
        on.dedup();
        let message = format!(
            "{} What stops without it is more than NexMap can say.",
            far_words(&host, services.len())
        );
        issues.push(Issue::new(Code::FoldersElsewhere, message, on));
    }
}

fn check_vlans(document: &Document, issues: &mut Vec<Issue>) {
    let mut by_number: HashMap<i64, Vec<&Id>> = HashMap::new();
    for vlan in document.vlans.iter() {
        by_number.entry(vlan.vlan_id).or_default().push(&vlan.id);
        if !(1..=4094).contains(&vlan.vlan_id) {
            let message = format!("VLAN {} is out of range. VLAN numbers go from 1 to 4094.", vlan.vlan_id);
            issues.push(Issue::new(Code::VlanRange, message, [&vlan.id]));
        }
    }
    let mut repeated: Vec<_> = by_number.into_iter().filter(|(_, ids)| ids.len() > 1).collect();
    repeated.sort_unstable_by_key(|(number, _)| *number);
    for (number, ids) in repeated {
        let message = format!("VLAN {number} is defined {} times.", ids.len());
        issues.push(Issue::new(Code::DuplicateVlan, message, ids));
    }
}

fn check_racks(document: &Document, issues: &mut Vec<Issue>) {
    let mut contents: Vec<Vec<(Slot, &Device)>> = vec![Vec::new(); document.racks.len()];
    for device in document.devices.iter() {
        let rack = device.rack_id.as_ref().and_then(|id| document.racks.position(id.as_str()));
        if let (Some(rack), Some(slot)) = (rack, Slot::of(device)) {
            contents[rack].push((slot, device));
        }
    }
    let mut pairs = 0;
    for (rack, mut slots) in document.racks.iter().zip(contents) {
        let depth = rack.depth_mm.filter(|depth| *depth > 0.);
        for (slot, device) in &slots {
            if slot.bottom < 1 || slot.top > i64::from(rack.ru_height) {
                let message = format!(
                    "{} takes U{} to U{}, but {} has U1 to U{}.",
                    display_name(device),
                    slot.bottom,
                    slot.top,
                    rack.name,
                    rack.ru_height
                );
                issues.push(Issue::new(Code::RackOverflow, message, [&device.id]));
            }
            if let (Some(needed), Some(depth)) = (slot.depth_mm, depth)
                && needed > depth
                && device.mount != Some(Mount::Rail)
            {
                let message = format!(
                    "{} is {needed} mm deep, but {} fits {depth} mm.",
                    display_name(device),
                    rack.name
                );
                issues.push(Issue::new(Code::RackTooDeep, message, [&device.id]));
            }
        }
        // Bottom up, only devices reaching this unit can meet the next one.
        slots.sort_by_key(|(slot, _)| slot.bottom);
        let mut reaching: Vec<(Slot, &Device)> = Vec::new();
        for (slot, device) in slots {
            reaching.retain(|(below, _)| below.top >= slot.bottom);
            for (other, below) in &reaching {
                let Some(issue) = check_pair(rack, (*other, below), (slot, device)) else { continue };
                if pairs == MAX_PAIRS {
                    issues.push(more("rack overlaps"));
                    return;
                }
                pairs += 1;
                issues.push(issue);
            }
            reaching.push((slot, device));
        }
    }
}

fn check_pair(rack: &Rack, (a, first): (Slot, &Device), (b, second): (Slot, &Device)) -> Option<Issue> {
    let (one, two) = (display_name(first), display_name(second));
    let ids = [&first.id, &second.id];
    if a.collides(&b, rack.depth_mm) {
        let message = format!("{one} and {two} overlap in {} at U{}.", rack.name, a.bottom.max(b.bottom));
        return Some(Issue::new(Code::RackCollision, message, ids));
    }
    let (needed, depth) = a.depths(&b).zip(rack.depth_mm.filter(|depth| *depth > 0.))?;
    (a.rear != b.rear && !a.rail && !b.rail && needed > depth).then(|| {
        let message = format!(
            "{one} and {two} are back to back at U{} and need {needed} mm, but {} fits {depth} mm.",
            a.bottom.max(b.bottom),
            rack.name
        );
        Issue::new(Code::RackDepthClash, message, ids)
    })
}

fn check_links(document: &Document, devices: &Devices, issues: &mut Vec<Issue>) {
    let mut port_use: HashMap<(&Id, &Id), (usize, usize, String)> = HashMap::new();
    for link in document.links.iter() {
        let ends = [(&link.source_id, &link.source_iface_id), (&link.target_id, &link.target_iface_id)]
            .map(|(device, port)| (devices.by_id.get(device.as_str()).copied(), port));
        let missing = match ends {
            [(None, _), (None, _)] => Some("either end"),
            [(None, _), _] => Some("its first end"),
            [_, (None, _)] => Some("its second end"),
            _ => None,
        };
        if let Some(end) = missing {
            let message = format!("{} is not connected to a device at {end}.", describe(link, devices));
            issues.push(Issue::new(Code::MissingEndpoint, message, [&link.id]));
        }

        let vlans =
            link.vlan.as_deref().unwrap_or_default().split(',').filter(|v| !v.trim().is_empty()).count();
        // What a device was set to says it for its port, and a link need not say it again.
        let port_says = ends.iter().any(|(device, port)| {
            let port =
                device.zip(port.as_ref()).and_then(|(device, port)| devices.port(device, port.as_str()));
            port.is_some_and(|port| port.tagged_vlans.iter().any(|v| *v != 0))
        });
        if link.mode == Some(LinkMode::Trunk) && vlans == 0 && !port_says {
            let message =
                format!("{} is a trunk but does not say which VLANs it carries.", describe(link, devices));
            issues.push(Issue::new(Code::TrunkWithoutVlans, message, [&link.id]));
        }
        if link.mode == Some(LinkMode::Access) && vlans > 1 {
            let message = format!(
                "{} is an access link but carries {vlans} VLANs. It should carry one.",
                describe(link, devices)
            );
            issues.push(Issue::new(Code::AccessWithSeveralVlans, message, [&link.id]));
        }

        if let Err(misfit) = fit::check_link(document, link) {
            let message = format!("{} joins ports that do not fit. {misfit}", describe(link, devices));
            issues.push(Issue::new(Code::PortMisfit, message, [&link.id]));
        } else if let Some(between) = fit::link_between(document, link) {
            let how =
                if link.as_is == Some(true) { "is connected as it is" } else { "needs something in between" };
            let message = format!("{} {how}. {}", describe(link, devices), between.why());
            issues.push(Issue::new(Code::PortBetween, message, [&link.id]));
        }

        for (device, port_id) in ends {
            // A missing device is already reported, so its port is not news.
            let (Some(device), Some(port_id)) = (device, port_id) else { continue };
            match devices.port(device, port_id.as_str()) {
                Some(port) => {
                    let order = port_use.len();
                    port_use
                        .entry((&device.id, &port.id))
                        .or_insert_with(|| (order, 0, format!("{} {}", display_name(device), port.name)))
                        .1 += 1;
                }
                None => {
                    let message =
                        format!("A link uses a port that was removed from {}.", display_name(device));
                    issues.push(
                        Issue::new(Code::MissingPort, message, [&link.id, &device.id]).at(Some(port_id)),
                    );
                }
            }
        }
    }
    for cable in document.rack_cables.iter() {
        let port = |end: &'_ PortRef| {
            let device = devices.by_id.get(end.device_id.as_str()).copied()?;
            Some((device, devices.port(device, end.iface_id.as_str())?))
        };
        if let (Some(a), Some(b)) = (port(&cable.a_end), port(&cable.b_end))
            && let Err(misfit) = fit::check(a, b)
        {
            let (from, to) = (display_name(a.0), display_name(b.0));
            let message = format!("The rack cable from {from} to {to} joins ports that do not fit. {misfit}");
            issues.push(Issue::new(Code::PortMisfit, message, [&cable.id, &a.0.id, &b.0.id]));
        } else if let (Some(a), Some(b)) = (port(&cable.a_end), port(&cable.b_end))
            && let Some(between) = fit::needs_between(a, b, cable.kind.as_ref())
        {
            let how = if cable.as_is == Some(true) {
                "is connected as it is"
            } else {
                "needs something in between"
            };
            let (from, to) = (display_name(a.0), display_name(b.0));
            let message = format!("The rack cable from {from} to {to} {how}. {}", between.why());
            issues.push(Issue::new(Code::PortBetween, message, [&cable.id, &a.0.id, &b.0.id]));
        }
    }
    let mut overloaded: Vec<_> = port_use.into_iter().filter(|(_, (_, count, _))| *count > 1).collect();
    overloaded.sort_unstable_by_key(|(_, (order, ..))| *order);
    for ((device, port), (_, count, name)) in overloaded {
        let message = format!("{count} links use the port {name}. A port usually has one.");
        issues.push(Issue::new(Code::OverloadedPort, message, [device]).at(Some(port)));
    }
}

fn describe(link: &Link, devices: &Devices) -> String {
    if let Some(name) = link.name.as_deref().map(str::trim).filter(|name| !name.is_empty()) {
        return format!("Link “{name}”");
    }
    let name = |id: &Id| devices.by_id.get(id.as_str()).map(|d| display_name(d));
    match (name(&link.source_id), name(&link.target_id)) {
        (Some(a), Some(b)) => format!("The link from {a} to {b}"),
        (Some(one), None) | (None, Some(one)) => format!("A link on {one}"),
        (None, None) => "A link".to_owned(),
    }
}

fn check_names(document: &Document, issues: &mut Vec<Issue>) {
    let mut by_name: HashMap<String, (usize, &str, Vec<&Id>)> = HashMap::new();
    for (position, device) in document.devices.iter().enumerate() {
        let name = device.name.trim();
        if name.is_empty() {
            let message = format!("A device has no name ({}).", device.device_type.label());
            issues.push(Issue::new(Code::UnnamedDevice, message, [&device.id]));
        } else {
            by_name
                .entry(name.to_lowercase())
                .or_insert_with(|| (position, name, Vec::new()))
                .2
                .push(&device.id);
        }
    }
    let mut shared: Vec<_> = by_name.into_values().filter(|(.., ids)| ids.len() > 1).collect();
    shared.sort_unstable_by_key(|(first, ..)| *first);
    for (_, name, ids) in shared {
        let message = format!("{} devices are called “{name}”.", ids.len());
        issues.push(Issue::new(Code::DuplicateName, message, ids));
    }
}

fn check_connections(document: &Document, issues: &mut Vec<Issue>) {
    if document.devices.len() < 2 {
        return;
    }
    let linked: HashSet<&Id> = document.links.iter().flat_map(|l| [&l.source_id, &l.target_id]).collect();
    // A power cord or a console cable is no link that is missing from the diagram.
    let network = |at: &PortRef| {
        let port = document
            .devices
            .get(at.device_id.as_str())
            .and_then(|d| Some((d, d.interface(at.iface_id.as_str())?)));
        port.is_none_or(|(d, p)| {
            !matches!(fit::bare_connector(d, p), Connector::Power(_) | Connector::Console(_) | Connector::Usb)
        })
    };
    let cabled: HashSet<&Id> = document
        .rack_cables
        .iter()
        .flat_map(|c| [&c.a_end, &c.b_end])
        .filter(|end| !linked.contains(&end.device_id) && network(end))
        .map(|end| &end.device_id)
        .collect();
    let mut undrawn: Vec<&Device> = Vec::new();
    // Parked devices are not on the diagram yet, and the diagram offers to add them.
    for device in document.devices.iter().filter(|d| !linked.contains(&d.id) && !is_parked(d)) {
        let name = display_name(device);
        // What is only in the rack needs none.
        if !expects_logical_links(device) {
            continue;
        }
        if cabled.contains(&device.id) {
            undrawn.push(device);
        } else {
            issues.push(Issue::new(Code::DisconnectedDevice, format!("{name} has no links."), [&device.id]));
        }
    }
    // One press draws them all, so they are one finding.
    if let [first, rest @ ..] = undrawn.as_slice() {
        let name = display_name(first);
        let (who, them) = match rest {
            [] => (format!("{name} has a cable, but no link"), "it"),
            [other] => (format!("{name} and {} have a cable, but no link", display_name(other)), "both"),
            _ => (format!("{name} and {} more devices have a cable, but no link", rest.len()), "them all"),
        };
        let message = format!(
            "{who} on the diagram. “Add rack gear to the diagram” draws {them}. Where no link belongs there, set Belongs to the rack."
        );
        issues.push(Issue::new(Code::CabledNotDrawn, message, undrawn.iter().map(|d| &d.id)));
    }
}

#[cfg(test)]
mod tests;
