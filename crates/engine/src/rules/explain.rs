//! Why each device breaks a rule, so a broken rule reads as a list of things to do.

use std::collections::{HashMap, VecDeque};

use nexmap_model::{CustomRule, Document, Id, RuleKind};

use super::{BuiltIn, Facts, Violation, minimum, term::Term, vlan_target};
use crate::{
    health::single_points_in,
    ip::{Cidr, parse_host, strip_prefix},
    port_vlan::PortVlans,
    topology::display_name,
};

/// One object that breaks a rule, and what about it does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offender {
    pub id: Id,
    pub name: String,
    pub reason: String,
}

/// Explains each object of a violation. Objects that are gone are left out.
pub fn explain(document: &Document, violation: &Violation) -> Vec<Offender> {
    explain_objects(document, violation, &violation.objects)
}

/// Explains some of a violation's objects.
pub fn explain_objects(document: &Document, violation: &Violation, objects: &[Id]) -> Vec<Offender> {
    let facts = Facts::new(document);
    let reasons = Reasons::new(&facts, violation);
    let mut offenders = Vec::new();
    for id in objects {
        let (name, reason) = if let Some(position) = facts.graph.position(id.as_str()) {
            (display_name(facts.device(position)), reasons.of(position))
        } else if let Some(subnet) = document.subnets.get(id.as_str()) {
            let name = subnet.name.as_deref().map(str::trim).filter(|name| !name.is_empty());
            (name.unwrap_or(&subnet.cidr), "no gateway address".to_owned())
        } else {
            continue;
        };
        offenders.push(Offender { id: id.clone(), name: name.to_owned(), reason });
    }
    offenders
}

enum Reasons<'a, 'f> {
    SinglePoint(&'f Facts<'a>, HashMap<Id, (usize, usize)>),
    Fixed(&'static str),
    Custom(&'f Facts<'a>, &'a CustomRule),
    Vlan(&'f Facts<'a>, &'a CustomRule, u16, PortVlans<'a, 'f>),
}

impl<'a, 'f> Reasons<'a, 'f> {
    fn new(facts: &'f Facts<'a>, violation: &Violation) -> Self {
        match BuiltIn::from_id(&violation.rule) {
            Some(BuiltIn::NoSinglePointOfFailure) => {
                let points = single_points_in(&facts.graph).into_iter();
                return Self::SinglePoint(
                    facts,
                    points.map(|p| (p.device, (p.isolates, p.theirs))).collect(),
                );
            }
            Some(BuiltIn::EveryDeviceAddressed) => return Self::Fixed("no management address"),
            Some(BuiltIn::EveryDeviceNamed) => return Self::Fixed("no name"),
            Some(BuiltIn::EverySubnetHasGateway) => return Self::Fixed("no gateway address"),
            None => {}
        }
        let Some(rule) = facts.document.custom_rules.get(&violation.rule) else {
            return Self::Fixed("breaks this rule");
        };
        let vlan = rule.subnet.as_deref().and_then(vlan_target).filter(|_| rule.kind == RuleKind::Placement);
        match vlan {
            Some(vlan) => Self::Vlan(facts, rule, vlan, PortVlans::new(facts.document, &facts.graph)),
            None => Self::Custom(facts, rule),
        }
    }

    fn of(&self, position: usize) -> String {
        let reason = match self {
            Self::Fixed(reason) => return (*reason).to_owned(),
            Self::SinglePoint(facts, isolates) => {
                let (count, theirs) = isolates.get(&facts.device(position).id).copied().unwrap_or_default();
                let devices = if count == 1 { "device" } else { "devices" };
                return match theirs {
                    0 => format!("its failure cuts off {count} {devices}"),
                    n => format!("its failure cuts off {count} {devices}, and {n} more at a provider"),
                };
            }
            Self::Vlan(facts, rule, vlan, ports) => {
                // The address can be right while the port is wrong.
                let wrong = ports.of(position).into_iter().filter(|port| port.vlan != *vlan);
                let reasons: Vec<String> = address_reason(facts, rule, position)
                    .into_iter()
                    .chain(wrong.map(|p| p.to_string()))
                    .collect();
                (!reasons.is_empty()).then(|| reasons.join("; "))
            }
            Self::Custom(facts, rule) => match rule.kind {
                RuleKind::Connectivity => {
                    let count = facts.neighbours_playing(position, &Term::new(&rule.to_role));
                    let wanted = minimum(rule).unwrap_or(0);
                    Some(format!("links to {count} “{}”, not {wanted}", rule.to_role.trim()))
                }
                RuleKind::Isolation => Some(route_reason(facts, rule, position)),
                RuleKind::Placement => address_reason(facts, rule, position),
                RuleKind::Naming => {
                    let pattern = rule.pattern.as_deref().unwrap_or_default().trim();
                    Some(match facts.device(position).name.trim() {
                        "" => format!("no name, not “{pattern}”"),
                        name => format!("“{name}” does not match “{pattern}”"),
                    })
                }
                _ => None,
            },
        };
        reason.unwrap_or_else(|| "breaks this rule".to_owned())
    }
}

/// Where a device's address is instead of where the rule wants it. `None` when
/// the address is right.
fn address_reason(facts: &Facts, rule: &CustomRule, position: usize) -> Option<String> {
    let target = rule.subnet.as_deref().unwrap_or_default().trim();
    let vlan = vlan_target(target);
    let wanted = vlan.map_or_else(|| format!("“{target}”"), |vlan| format!("VLAN {vlan}"));

    let raw = facts.device(position).management_ip.as_deref().unwrap_or_default();
    if raw.trim().is_empty() {
        return Some("no management address".to_owned());
    }
    let targets = facts.placement_targets(target);
    if targets.is_empty() {
        return Some(match vlan {
            Some(vlan) => format!("no subnet is on VLAN {vlan}"),
            None => format!("no subnet is named “{target}”"),
        });
    }
    let Some(ip) = parse_host(raw) else {
        return Some(format!("“{}” is not an address", strip_prefix(raw)));
    };
    let holds = |cidr: &str| Cidr::parse(cidr).is_some_and(|range| range.contains(ip));
    if targets.iter().any(|s| holds(&s.cidr)) {
        return None;
    }
    let Some(home) = facts.document.subnets.iter().find(|s| holds(&s.cidr)) else {
        return Some(format!("{ip} is in no subnet, not {wanted}"));
    };
    let name = home.name.as_deref().map(str::trim).filter(|n| !n.is_empty()).unwrap_or(&home.cidr);
    let on = match (vlan, home.vlan_id) {
        (None, _) => String::new(),
        (_, Some(vlan)) => format!(" (VLAN {vlan})"),
        (_, None) => " (no VLAN)".to_owned(),
    };
    Some(format!("{ip} is in “{name}”{on}, not {wanted}"))
}

/// The shortest way to what the device must not reach: which link to cut is the
/// question this answers.
fn route_reason(facts: &Facts, rule: &CustomRule, position: usize) -> String {
    let role = rule.to_role.trim();
    let name = |i: &usize| display_name(facts.device(*i));
    match isolation_path(facts, &Term::new(role), position).as_deref() {
        Some([_, end]) => format!("reaches “{role}” {} directly", name(end)),
        Some([_, via @ .., end]) if via.len() <= 3 => {
            let via = via.iter().map(name).collect::<Vec<_>>().join(", ");
            format!("reaches “{role}” {} through {via}", name(end))
        }
        Some([_, via @ .., end]) => format!("reaches “{role}” {} through {} devices", name(end), via.len()),
        _ => format!("reaches a “{role}”"),
    }
}

pub(super) fn isolation_path(facts: &Facts, role: &Term, from: usize) -> Option<Vec<usize>> {
    let mut previous = vec![usize::MAX; facts.graph.devices().len()];
    previous[from] = from;
    let mut queue = VecDeque::from([from]);
    while let Some(device) = queue.pop_front() {
        for next in facts.graph.neighbours(device) {
            if previous[next] != usize::MAX {
                continue;
            }
            previous[next] = device;
            if facts.plays(next, role) {
                let mut path = vec![next];
                let mut at = next;
                while at != from {
                    at = previous[at];
                    path.push(at);
                }
                path.reverse();
                return Some(path);
            }
            queue.push_back(next);
        }
    }
    None
}
