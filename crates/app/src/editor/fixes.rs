//! Findings that can be put right with one click.

use std::{
    collections::{HashMap, HashSet},
    net::IpAddr,
};

use nexmap_engine::{
    Code, Issue,
    ip::{Cidr, parse_host},
    topology::display_name,
    validate,
};
use nexmap_model::{Document, Id, LinkMode};
use nexmap_plan::{
    address,
    diff::{self, DiffKind, compare},
    naming::new_name,
    repair::{Change, Repair, plan_vlan_numbers, renumber_vlans},
};

/// What the button for each finding says, or `None` when a person has to decide.
pub fn labels(document: &Document, issues: &[Issue]) -> Vec<Option<&'static str>> {
    let shared = |code: Code| issues.iter().any(|i| i.code == code);
    // Worked out once for all of them, and only when there are any.
    let readdressed: HashSet<Id> = if shared(Code::DuplicateIp) {
        address::plan_duplicates(document).assignments.into_iter().map(|a| a.device).collect()
    } else {
        HashSet::new()
    };
    let renumbered: HashSet<Id> = if shared(Code::DuplicateVlan) {
        plan_vlan_numbers(document).into_iter().map(|r| r.vlan).collect()
    } else {
        HashSet::new()
    };
    let coverable: HashSet<IpAddr> = if shared(Code::IpOutsideSubnet) {
        address::plan_covering_subnets(document).into_iter().flat_map(|c| c.addresses).collect()
    } else {
        HashSet::new()
    };
    let any = |issue: &Issue, ids: &HashSet<Id>| issue.objects.iter().any(|id| ids.contains(id));
    issues
        .iter()
        .map(|issue| {
            Some(match issue.code {
                Code::DuplicateIp if any(issue, &readdressed) => "Resolve",
                Code::IpOutsideSubnet if held(document, issue).any(|ip| coverable.contains(&ip)) => {
                    "Add subnet"
                }
                Code::SubnetNoGateway => "Set gateway",
                Code::UnnamedDevice => "Name it",
                Code::DuplicateName => "Rename copies",
                Code::MissingPort => "Unassign port",
                Code::MissingEndpoint => "Remove link",
                Code::AccessWithSeveralVlans => "Make it a trunk",
                Code::DuplicateVlan if any(issue, &renumbered) => "Renumber copies",
                _ => return None,
            })
        })
        .collect()
}

#[cfg(test)]
fn label(document: &Document, issue: &Issue) -> Option<&'static str> {
    labels(document, std::slice::from_ref(issue))[0]
}

/// The addresses of the devices a finding is about.
fn held(document: &Document, issue: &Issue) -> impl Iterator<Item = IpAddr> {
    issue
        .objects
        .iter()
        .filter_map(|id| document.devices.get(id.as_str()))
        .flat_map(|d| d.management_ip.iter().chain(d.interfaces.iter().filter_map(|i| i.ip.as_ref())))
        .filter_map(|ip| parse_host(ip))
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
            | Code::DuplicateVlan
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
            let held: Vec<_> = held(document, issue).collect();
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
                    .filter_map(|ip| parse_host(ip))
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
                let Some(device) = document.devices.get(id.as_str()) else { continue };
                let name = new_name(document, &device.device_type, device.role.as_deref());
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
            let mut plan = plan_vlan_numbers(document);
            plan.retain(|r| about.contains(&r.vlan));
            renumber_vlans(document, &plan);
        }
        _ => {}
    }
}

/// Works out every fix that needs no decision, and says what each would change.
pub fn plan_safe(document: &Document) -> Repair {
    /// Fixing one thing can show another, such as an address that was shared.
    const ROUNDS: usize = 4;
    let mut after = document.clone();
    for _ in 0..ROUNDS {
        let issues = validate(&after);
        let labels = labels(&after, &issues);
        let before = after.clone();
        let mut done = HashSet::new();
        for (issue, _) in issues.iter().zip(labels).filter(|(i, l)| is_safe(i.code) && l.is_some()) {
            // These are planned for the whole design at once.
            match issue.code {
                Code::DuplicateIp | Code::IpOutsideSubnet | Code::DuplicateVlan => {
                    if done.insert(issue.code) {
                        apply_all(&mut after, issue.code);
                    }
                }
                _ => apply(&mut after, issue),
            }
        }
        if after == before {
            break;
        }
    }
    let changes = describe(document, &after);
    Repair { title: "Fix what is safe".into(), changes, left: Vec::new(), document: after }
}

fn apply_all(document: &mut Document, code: Code) {
    match code {
        Code::DuplicateIp => {
            let plan = address::plan_duplicates(document).assignments;
            address::assign(document, &plan);
        }
        Code::IpOutsideSubnet => {
            let plan = address::plan_covering_subnets(document);
            address::add_covering_subnets(document, &plan);
        }
        _ => {
            let plan = plan_vlan_numbers(document);
            renumber_vlans(document, &plan);
        }
    }
}

/// What differs, a line for each thing, read off the result itself.
fn describe(before: &Document, after: &Document) -> Vec<Change> {
    let entries = compare(before, after).entries.into_iter();
    entries
        .map(|entry| {
            let old = before.devices.get(entry.id.as_str()).filter(|_| entry.kind == DiffKind::Device);
            let name = old.map_or_else(|| entry.name.clone(), |d| display_name(d).to_owned());
            let text = match entry.change {
                diff::Change::Added if entry.kind == DiffKind::Subnet => {
                    format!("Add the subnet {}", entry.name)
                }
                diff::Change::Added => format!("Add {}", entry.name),
                diff::Change::Removed => format!("Remove {name}"),
                diff::Change::Changed => {
                    let fields = entry.fields.iter().map(|f| {
                        let label = in_a_sentence(&f.label);
                        match (f.before.is_empty(), f.after.is_empty()) {
                            (true, _) => format!("{label} {}", f.after),
                            (_, true) => format!("no {label}, was {}", f.before),
                            _ => format!("{label} {} to {}", f.before, f.after),
                        }
                    });
                    format!("{name}: {}", fields.collect::<Vec<_>>().join(", "))
                }
            };
            Change { objects: entry.on_canvas().cloned().into_iter().collect(), text }
        })
        .collect()
}

/// "Management IP" gives "management IP", and "VLAN ID" stays as it is.
fn in_a_sentence(label: &str) -> String {
    let mut letters = label.chars();
    match (letters.next(), letters.next()) {
        (Some(first), Some(second)) if second.is_lowercase() => {
            first.to_lowercase().chain([second]).chain(letters).collect()
        }
        _ => label.to_owned(),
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
    use nexmap_model::{Device, DeviceType, Link, Subnet, Vlan};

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

    #[test]
    fn the_preview_says_what_the_fixes_do_and_copies_of_a_vlan_are_kept() {
        let mut document = untidy();
        for name in ["Staff", "Voice"] {
            document.vlans.insert(Vlan::new(10, name));
        }
        let plan = plan_safe(&document);
        let told: Vec<&str> = plan.changes.iter().map(|c| c.text.as_str()).collect();
        for wanted in ["Switch: name Switch", "Add the subnet 192.0.2.0/24", "SW-1: name SW-1 to SW-3"] {
            assert!(told.iter().any(|t| t.starts_with(wanted)), "{wanted} is not in {told:?}");
        }
        assert_eq!(plan.document.vlans.len(), 2);
        let numbers: HashSet<i64> = plan.document.vlans.iter().map(|v| v.vlan_id).collect();
        assert_eq!(numbers, HashSet::from([10, 11]));
        assert!(plan_safe(&plan.document).changes.is_empty(), "nothing safe is left");
    }

    #[test]
    fn a_finding_that_cannot_be_fixed_offers_no_button() {
        let mut document = untidy();
        document.subnets.retain(|_| false);
        // Two devices share an address, and no subnet says where another is free.
        let issues = validate(&document);
        let shared = issues.iter().position(|i| i.code == Code::DuplicateIp).unwrap();
        assert_eq!(labels(&document, &issues)[shared], None);
    }
}
