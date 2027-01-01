//! What a task says there is to do, for everything NexMap can find. A finding says what is
//! wrong, and a task that is ticked must not read as if the fault were done.
//!
//! Every kind has words of its own: the matches below have no arm for the rest, so a new one
//! does not compile without them.

use nexmap_engine::{
    Code, Issue,
    rules::{self, BuiltIn, Violation},
    topology::display_name,
};
use nexmap_model::{Document, Id, RuleKind};
use nexmap_rack::suggestions::{names, short};

/// What to call one thing of a design.
fn name(document: &Document, id: &Id) -> Option<String> {
    let at = id.as_str();
    let subnet = || document.subnets.get(at).map(|s| s.cidr.clone());
    let vlan = || document.vlans.get(at).map(|v| format!("VLAN {}", v.vlan_id));
    let place = || document.locations.get(at).map(|l| l.name.clone());
    let rack = || document.racks.get(at).map(|r| r.name.clone());
    let device = document.devices.get(at).map(|d| display_name(d).to_owned());
    device.or_else(subnet).or_else(vlan).or_else(place).or_else(rack).map(|name| short(&name))
}

/// "SW-1 and SW-2", or how many when they are more than can be named.
fn all_of(document: &Document, objects: &[Id], many: &str) -> String {
    let named: Vec<String> = objects.iter().filter_map(|id| name(document, id)).collect();
    names(&named, many)
}

/// "the link from A to B", for the link or the cable a finding is about.
fn link(document: &Document, id: Option<&Id>) -> String {
    let Some(id) = id else { return "a link".into() };
    let link = document.links.get(id.as_str());
    if let Some(own) = link.and_then(|l| l.name.as_deref()).map(str::trim).filter(|n| !n.is_empty()) {
        return format!("the link {}", short(own));
    }
    let cable = document.rack_cables.get(id.as_str());
    let ends = link
        .map(|l| (&l.source_id, &l.target_id))
        .or(cable.map(|c| (&c.a_end.device_id, &c.b_end.device_id)));
    let what = if cable.is_some() { "cable" } else { "link" };
    match ends.map(|(a, b)| (name(document, a), name(document, b))) {
        Some((Some(a), Some(b))) => format!("the {what} from {a} to {b}"),
        Some((Some(one), None) | (None, Some(one))) => format!("a {what} on {one}"),
        _ => format!("a {what}"),
    }
}

/// What to do about one finding.
pub fn to_do(document: &Document, issue: &Issue) -> String {
    let first = issue.objects.first();
    let one = || first.and_then(|id| name(document, id)).unwrap_or_else(|| "it".into());
    let both = || all_of(document, &issue.objects, "things");
    let line = || link(document, first);
    let device = first.and_then(|id| document.devices.get(id.as_str()));
    let port = || {
        let port = device.zip(issue.port.as_ref()).and_then(|(d, p)| d.interface(p.as_str()));
        port.map_or_else(|| "a port".into(), |p| format!("port {}", short(&p.name)))
    };
    let rack = || {
        let rack = device.and_then(|d| document.racks.get(d.rack_id.as_ref()?.as_str()));
        rack.map_or_else(|| "the rack".into(), |r| short(&r.name))
    };
    let vlan = || {
        let vlan = first.and_then(|id| document.vlans.get(id.as_str()));
        vlan.map_or_else(|| "a VLAN".into(), |v| format!("VLAN {}", v.vlan_id))
    };
    match issue.code {
        Code::DuplicateIp if issue.objects.len() < 2 => {
            format!("Give the ports of {} different addresses", one())
        }
        Code::DuplicateIp => {
            format!("Give {} different addresses", all_of(document, &issue.objects, "devices"))
        }
        Code::InvalidIp | Code::InvalidCidr => format!("Correct the address of {}", one()),
        Code::IpOutsideSubnet => format!("Put the address of {} in a subnet", one()),
        Code::InvalidSubnet => format!("Correct the range {}", one()),
        Code::OverlappingSubnet => format!("Keep {} apart", both()),
        Code::SubnetNoGateway => format!("Set a gateway for {}", one()),
        Code::GatewayInvalid | Code::GatewayOutside | Code::GatewayUnusable => {
            format!("Correct the gateway of {}", one())
        }
        Code::Ipv6Subnet => format!("Check {} by hand", one()),
        Code::DuplicateVlan => format!("Give each {} a number of its own", vlan()),
        Code::VlanRange => format!("Give {} a number from 1 to 4094", vlan()),
        Code::TrunkWithoutVlans => format!("List the VLANs on {}", line()),
        Code::AccessWithSeveralVlans => format!("Leave one VLAN on {}", line()),
        Code::MissingEndpoint => format!("Connect both ends of {}", line()),
        Code::UnnamedDevice => {
            let what = device.map_or_else(String::new, |d| format!(" ({})", d.device_type.label()));
            format!("Name a device{what}")
        }
        Code::DuplicateName => format!("Give each device called {} its own name", one()),
        Code::DisconnectedDevice => format!("Connect {}", one()),
        Code::CabledNotDrawn if issue.objects.len() > 1 => to_do_all(issue.code, issue.objects.len()),
        Code::CabledNotDrawn => format!("Draw the link of {}", one()),
        Code::FoldersElsewhere => "Add the machine that folders are on".into(),
        Code::MissingPort => format!("Choose another port for {}", line()),
        Code::OverloadedPort => format!("Leave one link on {} of {}", port(), one()),
        Code::PortMisfit => format!("Choose ports that fit for {}", line()),
        Code::PortBetween => format!("Put what is missing into {}", line()),
        Code::RackCollision => format!("Move {} apart in {}", both(), rack()),
        Code::RackOverflow => format!("Move {} inside {}", one(), rack()),
        Code::RackTooDeep => format!("Find a deeper rack for {}", one()),
        Code::RackDepthClash => format!("Make room for {} back to back", both()),
        Code::PanelOverCapacity => format!("Make {} taller, or split it", one()),
        Code::CouplingSelf | Code::CouplingMissing | Code::CouplingCrossDevice | Code::CouplingOneSided => {
            format!("Wire {} of {} through", port(), one())
        }
        Code::LocationLoop => format!("Take {} out of each other", both()),
        Code::LocationOrphan | Code::LocationMissing => format!("Choose a place for {}", one()),
        Code::LocationDuplicate => format!("Give each place called {} its own name", one()),
        Code::LocationNesting => format!("Check where {} belongs", one()),
        Code::MoreFindings => "Look at what is not listed yet".into(),
        // A second one is no answer everywhere: PCs have one cable, and stay on the first.
        Code::SinglePointOfFailure
            if first.is_some_and(|id| !nexmap_advice::Twins::new(document).help(id)) =>
        {
            format!("Decide what to do when {} fails", one())
        }
        Code::SinglePointOfFailure => format!("Add a backup for {}", one()),
        Code::Fragmented => "Join the separate pieces of the network".into(),
        Code::ConflictingParallelLinks => {
            let link = first.and_then(|id| document.links.get(id.as_str()));
            let bundle = link.and_then(|l| l.lacp.as_deref()).unwrap_or("a port channel");
            format!("Set up the links of {} alike", short(bundle.trim()))
        }
        Code::ScanDerived => "Confirm the links a scan has guessed".into(),
    }
}

/// What to do about several findings of one kind.
pub fn to_do_all(code: Code, n: usize) -> String {
    match code {
        Code::DuplicateIp => format!("Sort out {n} shared addresses"),
        Code::InvalidIp | Code::InvalidCidr => format!("Correct {n} addresses"),
        Code::IpOutsideSubnet => format!("Put {n} addresses in a subnet"),
        Code::InvalidSubnet => format!("Correct {n} subnet ranges"),
        Code::OverlappingSubnet => format!("Keep {n} pairs of subnets apart"),
        Code::SubnetNoGateway => format!("Set {n} gateways"),
        Code::GatewayInvalid | Code::GatewayOutside | Code::GatewayUnusable => {
            format!("Correct {n} gateways")
        }
        Code::Ipv6Subnet => format!("Check {n} IPv6 ranges by hand"),
        Code::DuplicateVlan => format!("Sort out {n} shared VLAN numbers"),
        Code::VlanRange => format!("Give {n} VLANs a number from 1 to 4094"),
        Code::TrunkWithoutVlans => format!("List the VLANs on {n} trunks"),
        Code::AccessWithSeveralVlans => format!("Leave one VLAN on {n} access links"),
        Code::MissingEndpoint => format!("Connect both ends of {n} links"),
        Code::UnnamedDevice => format!("Name {n} devices"),
        Code::DuplicateName => format!("Sort out {n} shared names"),
        Code::DisconnectedDevice => format!("Connect {n} devices"),
        Code::CabledNotDrawn => format!("Draw the links of {n} devices"),
        Code::FoldersElsewhere => format!("Add {n} machines that folders are on"),
        Code::MissingPort => format!("Choose another port for {n} links"),
        Code::OverloadedPort => format!("Leave one link on each of {n} ports"),
        Code::PortMisfit => format!("Choose ports that fit for {n} links"),
        Code::PortBetween => format!("Put what is missing into {n} links"),
        Code::RackCollision => format!("Move {n} pairs of devices apart"),
        Code::RackOverflow => format!("Move {n} devices inside their racks"),
        Code::RackTooDeep => format!("Find deeper racks for {n} devices"),
        Code::RackDepthClash => format!("Make room for {n} pairs back to back"),
        Code::PanelOverCapacity => format!("Make {n} panels taller, or split them"),
        Code::CouplingSelf | Code::CouplingMissing | Code::CouplingCrossDevice | Code::CouplingOneSided => {
            format!("Wire {n} panel ports through")
        }
        Code::LocationLoop => format!("Take the places in {n} loops out of each other"),
        Code::LocationOrphan => format!("Choose a place for {n} places"),
        Code::LocationMissing => format!("Choose a place for {n} racks and devices"),
        Code::LocationDuplicate => format!("Sort out {n} shared names of places"),
        Code::LocationNesting => format!("Check where {n} places belong"),
        Code::MoreFindings => "Look at what is not listed yet".into(),
        Code::SinglePointOfFailure => format!("Decide what to do when one of {n} devices fails"),
        Code::Fragmented => "Join the separate pieces of the network".into(),
        Code::ConflictingParallelLinks => format!("Set up the links of {n} port channels alike"),
        Code::ScanDerived => "Confirm the links a scan has guessed".into(),
    }
}

/// What to do so that a rule is kept again.
pub fn to_do_rule(document: &Document, broken: &Violation) -> String {
    let who = |many: &str| all_of(document, &broken.objects, many);
    if let Some(rule) = BuiltIn::from_id(&broken.rule) {
        return match rule {
            // As for one finding: a second one is only named where it helps.
            BuiltIn::NoSinglePointOfFailure => {
                let twins = nexmap_advice::Twins::new(document);
                match broken.objects.as_slice() {
                    all if !all.is_empty() && all.iter().all(|id| twins.help(id)) => {
                        format!("Add a backup for {}", who("devices"))
                    }
                    [one] => {
                        let one = name(document, one).unwrap_or_else(|| "it".into());
                        format!("Decide what to do when {one} fails")
                    }
                    all => format!("Decide what to do when one of {} devices fails", all.len()),
                }
            }
            BuiltIn::EveryDeviceAddressed => format!("Give {} an address", who("devices")),
            BuiltIn::EveryDeviceNamed => match broken.objects.len() {
                1 => "Name a device".into(),
                n => format!("Name {n} devices"),
            },
            BuiltIn::EverySubnetHasGateway => format!("Set a gateway for {}", who("subnets")),
        };
    }
    let Some(rule) = document.custom_rules.get(&broken.rule) else {
        return format!("Keep the rule: {}", broken.label);
    };
    let (from, to) = (short(rule.from_role.trim()), short(rule.to_role.trim()));
    let who = who("devices");
    match &rule.kind {
        RuleKind::Connectivity => {
            let least = rules::minimum(rule).unwrap_or(1);
            format!("Connect {who} to at least {least} “{to}”")
        }
        RuleKind::Isolation => format!("Keep {who} away from “{to}”"),
        RuleKind::Placement => {
            let subnet = short(rule.subnet.as_deref().unwrap_or_default().trim());
            let subnet = if subnet.starts_with("VLAN ") { subnet } else { format!("“{subnet}”") };
            format!("Move {who} to {subnet}")
        }
        RuleKind::Naming => {
            format!("Name {who} like “{}”", short(rule.pattern.as_deref().unwrap_or_default().trim()))
        }
        RuleKind::Count => match broken.shortfall.unwrap_or(1) {
            1 => format!("Add one more “{from}”"),
            n => format!("Add {n} more “{from}”"),
        },
        RuleKind::Other(_) => format!("Keep the rule: {}", broken.label),
    }
}

#[cfg(test)]
mod tests {
    use nexmap_engine::{Severity, analyze_health, validate};
    use nexmap_model::{Device, DeviceType, Link, Subnet};

    use super::*;

    /// Words a task never begins with, because then it says what is wrong.
    fn is_to_do(title: &str, what: &str) {
        let first = title.split(' ').next().unwrap_or_default();
        const VERBS: &[&str] = &[
            "Add", "Balance", "Check", "Choose", "Confirm", "Connect", "Correct", "Decide", "Draw", "Fill",
            "Find", "Fit", "Give", "Hang", "Join", "Keep", "Leave", "Let", "List", "Look", "Make", "Measure",
            "Move", "Name", "Put", "Review", "Set", "Sort", "Take", "Turn", "Wire",
        ];
        assert!(VERBS.contains(&first), "{what}: {title}");
        assert!(
            !title.ends_with('.') && !title.contains("  ") && title.chars().count() <= 90,
            "{what}: {title}"
        );
    }

    #[test]
    fn everything_that_can_be_found_says_what_to_do() {
        let design = Document::new("Empty");
        for code in Code::ALL {
            // Even when nothing it is about is there any more.
            let issue = Issue::bare(*code, vec!["gone".into(), "gone too".into()]);
            is_to_do(&to_do(&design, &issue), code.as_str());
            is_to_do(&to_do_all(*code, 3), code.as_str());
            assert!(!to_do(&design, &issue).contains("it's"), "{}", code.as_str());
            assert!(matches!(code.severity(), Severity::Error | Severity::Warning | Severity::Info));
        }
        let broken = |rule: &str| Violation {
            rule: rule.into(),
            label: "A rule".into(),
            objects: vec!["gone".into()],
            shortfall: None,
        };
        for rule in BuiltIn::ALL {
            is_to_do(&to_do_rule(&design, &broken(rule.id())), rule.id());
        }
        is_to_do(&to_do_rule(&design, &broken("from a later version")), "unknown");
    }

    #[test]
    fn names_are_in_it_and_long_ones_are_cut() {
        let mut design = Document::new("Office");
        let layer = design.layers.at(0).unwrap().id.clone();
        let mut add = |name: &str, address: &str| {
            let mut device = Device::new(DeviceType::Switch, 0., 0., layer.clone());
            (device.name, device.management_ip) = (name.into(), Some(address.into()));
            let id = device.id.clone();
            design.devices.insert(device);
            id
        };
        let one = add("ACC-1", "192.0.2.1");
        let two = add("ACC-2", "192.0.2.1");
        add("The switch behind the door of the store on the second floor", "192.0.2.9");
        design.subnets.insert(Subnet::new("192.0.2.0/24"));
        let titles = |design: &Document| -> Vec<String> {
            let all = validate(design).into_iter().chain(analyze_health(design).issues);
            all.map(|issue| to_do(design, &issue)).collect()
        };
        let has =
            |titles: &[String], want: &str| assert!(titles.iter().any(|t| t == want), "{want}: {titles:?}");
        let now = titles(&design);
        has(&now, "Give ACC-1 and ACC-2 different addresses");
        has(&now, "Connect ACC-1");
        has(&now, "Set a gateway for 192.0.2.0/24");
        has(&now, "Connect The switch behind the door of…");
        for id in design.devices.ids().cloned().collect::<Vec<_>>() {
            design.devices.update(id.as_str(), |d| d.management_ip = Some("192.0.2.1".into()));
        }
        has(&titles(&design), "Give 3 devices different addresses");
        design.links.insert(Link::new(one, two, layer));
        assert!(!titles(&design).iter().any(|t| t == "Connect ACC-1"));
    }

    #[test]
    fn a_broken_rule_says_who_has_to_change() {
        let mut design = Document::new("Office");
        let layer = design.layers.at(0).unwrap().id.clone();
        let mut device = Device::new(DeviceType::Camera, 0., 0., layer);
        device.name = "CAM-1".into();
        design.devices.insert(device);
        let title = |design: &mut Document, words: &str| {
            let rule = rules::parse_rule(design, words).expect("a rule");
            design.custom_rules.retain(|_| false);
            design.custom_rules.insert(rule);
            let broken = rules::evaluate(design).remove(0);
            to_do_rule(design, &broken)
        };
        assert_eq!(title(&mut design, "every camera lives in CCTV"), "Move CAM-1 to “CCTV”");
        assert_eq!(
            title(&mut design, "every camera connects to at least 2 switches"),
            "Connect CAM-1 to at least 2 “switch”"
        );
        assert_eq!(title(&mut design, "at least 3 firewalls"), "Add 3 more “firewall”");
    }
}
