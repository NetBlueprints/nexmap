//! Findings that can be put right with one click.

use std::collections::{HashMap, HashSet};

use nexmap_engine::{Code, Issue, ip::Cidr};
use nexmap_model::{Document, Id, LinkMode};
use nexmap_plan::address;

/// What the button for a finding says, or `None` when a person has to decide.
pub fn label(document: &Document, issue: &Issue) -> Option<&'static str> {
    Some(match issue.code {
        Code::DuplicateIp => {
            let plan = address::plan_duplicates(document);
            plan.assignments.iter().any(|a| issue.objects.contains(&a.device)).then_some("Resolve")?
        }
        Code::IpOutsideSubnet => "Add subnet",
        Code::SubnetNoGateway => "Set gateway",
        Code::UnnamedDevice => "Name it",
        Code::DuplicateName => "Rename copies",
        Code::MissingPort => "Unassign port",
        Code::MissingEndpoint => "Remove link",
        Code::AccessWithSeveralVlans => "Make it a trunk",
        Code::DuplicateVlan => "Remove copies",
        _ => return None,
    })
}

/// Whether the fix only fills in or tidies, so it can be done without asking.
pub fn is_safe(code: Code) -> bool {
    matches!(
        code,
        Code::DuplicateIp
            | Code::IpOutsideSubnet
            | Code::SubnetNoGateway
            | Code::UnnamedDevice
            | Code::DuplicateName
            | Code::MissingPort
            | Code::AccessWithSeveralVlans
    )
}

pub fn apply(document: &mut Document, issue: &Issue) {
    let about: HashSet<&Id> = issue.objects.iter().collect();
    match issue.code {
        Code::DuplicateIp => {
            let mut plan = address::plan_duplicates(document).assignments;
            plan.retain(|a| about.contains(&a.device));
            address::assign(document, &plan);
        }
        Code::IpOutsideSubnet => {
            let held: Vec<_> = issue
                .objects
                .iter()
                .filter_map(|id| document.devices.get(id.as_str()))
                .flat_map(|d| d.management_ip.iter().chain(d.interfaces.iter().filter_map(|i| i.ip.as_ref())))
                .filter_map(|ip| nexmap_engine::ip::parse_host(ip))
                .collect();
            let mut plan = address::plan_covering_subnets(document);
            plan.retain(|c| c.addresses.iter().any(|ip| held.contains(ip)));
            address::add_covering_subnets(document, &plan);
        }
        Code::SubnetNoGateway => {
            let mut plan = address::plan_gateways(document);
            plan.retain(|g| about.contains(&g.subnet));
            if plan.is_empty() {
                // Nothing in the design is an obvious gateway, so it gets the usual
                // address for one, unless a device has that already.
                let used: HashSet<_> = document
                    .devices
                    .iter()
                    .flat_map(|d| {
                        d.management_ip.iter().chain(d.interfaces.iter().filter_map(|i| i.ip.as_ref()))
                    })
                    .filter_map(|ip| nexmap_engine::ip::parse_host(ip))
                    .collect();
                for id in &issue.objects {
                    let free = document
                        .subnets
                        .get(id.as_str())
                        .and_then(|s| Cidr::parse(&s.cidr)?.next_free_host(&used, None));
                    if let Some(ip) = free {
                        document.subnets.update(id.as_str(), |s| s.gateway = Some(ip.to_string()));
                    }
                }
            } else {
                address::set_gateways(document, &plan);
            }
        }
        Code::UnnamedDevice => {
            for id in &issue.objects {
                let Some(kind) = document.devices.get(id.as_str()).map(|d| d.device_type.label().to_owned())
                else {
                    continue;
                };
                let name = free_name(document, &kind);
                document.devices.update(id.as_str(), |d| d.name = name);
            }
        }
        Code::DuplicateName => {
            for id in issue.objects.iter().skip(1) {
                let Some(name) = document.devices.get(id.as_str()).map(|d| d.name.trim().to_owned()) else {
                    continue;
                };
                let name = free_name(document, &name);
                document.devices.update(id.as_str(), |d| d.name = name);
            }
        }
        Code::MissingPort => {
            for id in &issue.objects {
                let Some(link) = document.links.get(id.as_str()).cloned() else { continue };
                let there = |device: &Id, port: &Option<Id>| {
                    port.as_ref().is_none_or(|p| {
                        document
                            .devices
                            .get(device.as_str())
                            .is_some_and(|d| d.interface(p.as_str()).is_some())
                    })
                };
                let (source, target) = (
                    there(&link.source_id, &link.source_iface_id),
                    there(&link.target_id, &link.target_iface_id),
                );
                document.links.update(id.as_str(), |l| {
                    if !source {
                        (l.source_iface_id, l.source_interface) = (None, None);
                    }
                    if !target {
                        (l.target_iface_id, l.target_interface) = (None, None);
                    }
                });
            }
        }
        Code::MissingEndpoint => document.links.retain(|l| !about.contains(&l.id)),
        Code::AccessWithSeveralVlans => {
            for id in &issue.objects {
                document.links.update(id.as_str(), |l| l.mode = Some(LinkMode::Trunk));
            }
        }
        Code::DuplicateVlan => {
            let copies: HashSet<Id> = issue.objects.iter().skip(1).cloned().collect();
            document.vlans.retain(|v| !copies.contains(&v.id));
        }
        _ => {}
    }
}

/// The next name in a run: "SW-1" gives "SW-2", and "Printer" gives "Printer 2".
fn free_name(document: &Document, name: &str) -> String {
    let taken: HashMap<String, ()> =
        document.devices.iter().map(|d| (d.name.trim().to_lowercase(), ())).collect();
    let base = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let (base, from) = match name[base.len()..].parse::<u64>() {
        Ok(n) if !base.is_empty() => (base.to_owned(), n.saturating_add(1)),
        _ if taken.contains_key(&name.to_lowercase()) => (format!("{name} "), 2),
        _ => return name.to_owned(),
    };
    (from..)
        .map(|n| format!("{base}{n}"))
        .find(|name| !taken.contains_key(&name.to_lowercase()))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use nexmap_engine::validate;
    use nexmap_model::{Device, DeviceType, Link, Subnet};

    use super::*;

    /// Two switches with one name and address, an unnamed one, and an address
    /// that no subnet holds.
    fn untidy() -> Document {
        let mut document = Document::new("Untidy");
        let layer = document.layers.at(0).unwrap().id.clone();
        let mut add = |name: &str, ip: &str| {
            let device = Device::new(DeviceType::Switch, 0., 0., layer.clone());
            document.devices.insert(Device { name: name.into(), management_ip: Some(ip.into()), ..device });
        };
        add("SW-1", "10.0.0.5");
        add("SW-1", "10.0.0.5");
        add("", "10.0.0.6");
        add("SW-2", "192.0.2.9");
        document.subnets.insert(Subnet::new("10.0.0.0/24"));
        document
    }

    #[test]
    fn safe_fixes_leave_nothing_safe_to_fix() {
        let mut document = untidy();
        for _ in 0..10 {
            let issue =
                validate(&document).into_iter().find(|i| is_safe(i.code) && label(&document, i).is_some());
            let Some(issue) = issue else { break };
            let before = document.clone();
            apply(&mut document, &issue);
            assert_ne!(before, document, "{} did nothing", issue.message);
        }
        let left: Vec<String> = validate(&document)
            .into_iter()
            .filter(|i| label(&document, i).is_some())
            .map(|i| i.message)
            .collect();
        assert!(left.is_empty(), "{left:?}");
        let names: HashSet<&str> = document.devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, HashSet::from(["SW-1", "SW-2", "SW-3", "Switch"]));
    }

    #[test]
    fn a_link_to_nowhere_is_removed_but_never_without_asking() {
        let mut document = untidy();
        let layer = document.layers.at(0).unwrap().id.clone();
        let here = document.devices.at(0).unwrap().id.clone();
        document.links.insert(Link::new(here, "gone".into(), layer));
        let issue = validate(&document).into_iter().find(|i| i.code == Code::MissingEndpoint).unwrap();
        assert!(!is_safe(issue.code));
        apply(&mut document, &issue);
        assert!(document.links.is_empty());
    }
}
