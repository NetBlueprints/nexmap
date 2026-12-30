//! Rules the design already keeps, offered so a later edit cannot quietly break
//! them. Every suggestion holds right now, checked the same way as the rules.

use std::collections::{HashMap, HashSet, VecDeque};

use nexmap_model::{CustomRule, DeviceType, Document, RuleKind};

use super::{BuiltIn, Facts, find_restated, make_rule, rule_label, term::Term};
use crate::{
    ip::{Cidr, CidrIndex, parse_host},
    topology::is_addressable,
};

const MAX_SUGGESTIONS: usize = 8;
/// Pairs of roles are compared, so only the most used ones are looked at.
const MAX_ROLES: usize = 24;

#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub label: String,
    pub rule: Suggested,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Suggested {
    BuiltIn(BuiltIn),
    Custom(Box<CustomRule>),
}

/// Devices at the edge of a network, where a second one is real redundancy.
fn is_edge(kind: &DeviceType) -> bool {
    use DeviceType::*;
    matches!(kind, Firewall | Router | SdwanEdge | LoadBalancer | Isp)
}

/// Two cameras are not redundancy; two of these are.
fn is_infrastructure(kind: &DeviceType) -> bool {
    use DeviceType::*;
    is_edge(kind) || matches!(kind, Switch | WirelessController | Storage | Olt | Dns | MessageBroker)
}

/// A role as the design spells it, and the devices that have it.
struct Role<'a> {
    name: &'a str,
    word: String,
    devices: Vec<usize>,
}

/// Up to eight rules the design keeps but does not declare, the most protective
/// of each kind first.
pub fn suggest_rules(document: &Document) -> Vec<Suggestion> {
    if document.devices.len() < 2 {
        return Vec::new();
    }
    let facts = Facts::new(document);
    let roles = roles(&facts);

    let holds = |rule: &CustomRule| {
        find_restated(document, rule).is_none()
            && facts.check(rule).is_none()
            && facts.unmatched(rule).is_none()
    };
    let custom = |rules: Vec<CustomRule>| {
        // Checked only as they are picked.
        rules
            .into_iter()
            .filter(&holds)
            .map(|rule| Suggestion { label: rule_label(&rule), rule: Suggested::Custom(Box::new(rule)) })
    };
    let built_in = BuiltIn::ALL
        .into_iter()
        .filter(|rule| !document.invariants.iter().any(|id| id == rule.id()))
        // With no subnets nothing breaks the rule about them, but it says nothing.
        .filter(|rule| facts.check_built_in(*rule).is_none() && facts.unmatched_built_in(*rule).is_none())
        .map(|rule| Suggestion { label: rule.label().to_owned(), rule: Suggested::BuiltIn(rule) });

    // One of each kind in turn, so a busy kind cannot crowd out the rest.
    let mut kinds: Vec<Box<dyn Iterator<Item = Suggestion> + '_>> = vec![
        Box::new(custom(counts(&facts, &roles))),
        Box::new(custom(uplinks(&facts, &roles))),
        Box::new(custom(placements(&facts, &roles))),
        Box::new(custom(separations(&facts, &roles))),
        Box::new(built_in),
    ];
    let mut picked = Vec::new();
    while picked.len() < MAX_SUGGESTIONS {
        let before = picked.len();
        for kind in &mut kinds {
            picked.extend(kind.next());
        }
        if picked.len() == before {
            break;
        }
    }
    // Names protect the least, so they only fill what room is left.
    picked.extend(custom(names(&facts, &roles)).take(MAX_SUGGESTIONS.saturating_sub(picked.len())));
    picked.truncate(MAX_SUGGESTIONS);
    picked
}

fn roles<'a>(facts: &Facts<'a>) -> Vec<Role<'a>> {
    let mut roles: Vec<Role> = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    for (position, word) in facts.roles.iter().enumerate().filter(|(_, word)| !word.is_empty()) {
        let at = *index.entry(word).or_insert_with(|| {
            let name = facts.device(position).role.as_deref().unwrap_or_default().trim();
            roles.push(Role { name, word: word.clone(), devices: Vec::new() });
            roles.len() - 1
        });
        roles[at].devices.push(position);
    }
    if roles.len() > MAX_ROLES {
        roles.sort_by_key(|role| std::cmp::Reverse(role.devices.len()));
        roles.truncate(MAX_ROLES);
    }
    roles
}

/// Two or more edge devices, or of a role made only of network gear.
fn counts(facts: &Facts, roles: &[Role]) -> Vec<CustomRule> {
    let edge_types = [DeviceType::Firewall, DeviceType::Router, DeviceType::LoadBalancer, DeviceType::Isp];
    let edge =
        edge_types.iter().map(DeviceType::as_str).filter(|kind| roles.iter().all(|role| role.word != **kind));
    let mut found: Vec<_> = edge
        .filter(|kind| facts.counted(&Term::new(kind)).len() >= 2)
        .map(|kind| make_rule(RuleKind::Count, kind, "", 2))
        .collect();
    for role in roles {
        let counted = facts.counted(&Term::new(&role.word));
        if counted.len() >= 2 && counted.iter().all(|&i| is_infrastructure(&facts.device(i).device_type)) {
            found.push(make_rule(RuleKind::Count, role.name, "", 2));
        }
    }
    found
}

/// Every device of one role links to one or two of another. The role farther from
/// the edge comes first: "every access connects to 2 core" is worth guarding, and
/// its mirror image is a coincidence.
fn uplinks(facts: &Facts, roles: &[Role]) -> Vec<CustomRule> {
    let hops = hops_from_edge(facts);
    let mean = |role: &Role, value: &dyn Fn(usize) -> usize| {
        role.devices.iter().map(|&i| value(i)).sum::<usize>() as f64 / role.devices.len().max(1) as f64
    };
    let mut lower: Vec<_> = roles
        .iter()
        .filter(|role| role.devices.len() >= 2)
        .map(|role| (mean(role, &|i| hops[i]), mean(role, &|i| facts.graph.edges(i).len()), role))
        .collect();
    lower.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.total_cmp(&b.1)));

    let mut found = Vec::new();
    for (.., role) in lower {
        // The fewest links any of its devices has to each other role.
        let mut weakest: HashMap<&str, usize> = HashMap::new();
        for (n, &device) in role.devices.iter().enumerate() {
            let mut links: HashMap<&str, usize> = HashMap::new();
            for next in facts.graph.neighbours(device) {
                *links.entry(facts.roles[next].as_str()).or_default() += 1;
            }
            if n == 0 {
                weakest = links;
            } else {
                weakest.retain(|other, count| {
                    *count = (*count).min(links.get(other).copied().unwrap_or(0));
                    *count > 0
                });
            }
        }
        for other in roles.iter().filter(|other| other.word != role.word) {
            if let Some(&count) = weakest.get(other.word.as_str()) {
                found.push(make_rule(RuleKind::Connectivity, role.name, other.name, count.min(2)));
            }
        }
    }
    found
}

/// Links to the nearest edge device. 0 for one that cannot reach any.
fn hops_from_edge(facts: &Facts) -> Vec<usize> {
    let count = facts.graph.devices().len();
    let mut queue: VecDeque<usize> = (0..count).filter(|&i| is_edge(&facts.device(i).device_type)).collect();
    let mut hops: Vec<Option<usize>> = vec![None; count];
    queue.iter().for_each(|&i| hops[i] = Some(0));
    while let Some(device) = queue.pop_front() {
        for edge in facts.graph.edges(device) {
            if hops[edge.to].is_none() {
                hops[edge.to] = hops[device].map(|h| h + 1);
                queue.push_back(edge.to);
            }
        }
    }
    hops.into_iter().map(|h| h.unwrap_or(0)).collect()
}

/// Every device of a role is in one subnet, or in subnets of one VLAN.
fn placements(facts: &Facts, roles: &[Role]) -> Vec<CustomRule> {
    let subnets: Vec<_> = facts.document.subnets.iter().collect();
    let index: CidrIndex<usize> =
        subnets.iter().enumerate().filter_map(|(i, s)| Some((Cidr::parse(&s.cidr)?, i))).collect();
    let mut found = Vec::new();
    for role in roles {
        let addressable: Vec<_> =
            role.devices.iter().filter(|&&i| is_addressable(&facts.device(i).device_type)).collect();
        if addressable.len() < 2 {
            continue;
        }
        let homes: Option<HashSet<usize>> = addressable
            .iter()
            .map(|&&i| Some(*index.best(parse_host(facts.device(i).management_ip.as_deref()?)?)?.1))
            .collect();
        let Some(homes) = homes else { continue };
        let vlans: HashSet<_> = homes.iter().map(|&i| subnets[i].vlan_id).collect();
        let target = match (homes.len(), homes.iter().next(), vlans.iter().next()) {
            (1, Some(&home), _) => {
                let subnet = subnets[home];
                let name = subnet.name.as_deref().map(str::trim).filter(|name| !name.is_empty());
                name.unwrap_or(&subnet.cidr).to_owned()
            }
            (_, _, Some(Some(vlan))) if vlans.len() == 1 && (1..=4094).contains(vlan) => {
                format!("VLAN {vlan}")
            }
            _ => continue,
        };
        // A name two subnets share would promise less than it seems to.
        if homes.len() == 1 && facts.placement_targets(&target).len() != 1 {
            continue;
        }
        found.push(make_rule(RuleKind::Placement, role.name, &target, 0));
    }
    found
}

/// Two roles with no path between them. The one on the smaller island is the one
/// that is walled off, so it comes first.
fn separations(facts: &Facts, roles: &[Role]) -> Vec<CustomRule> {
    // On an unwired canvas nothing reaches anything, and that means nothing.
    if facts.document.links.is_empty() {
        return Vec::new();
    }
    let components = facts.components();
    let mut sizes = vec![0usize; components.len()];
    components.iter().for_each(|&c| sizes[c] += 1);
    let islands: Vec<(usize, HashSet<usize>)> = roles
        .iter()
        .map(|role| {
            let islands: HashSet<_> = role.devices.iter().map(|&i| components[i]).collect();
            (islands.iter().map(|&c| sizes[c]).max().unwrap_or(0), islands)
        })
        .collect();
    let mut found = Vec::new();
    for (a, (size_a, islands_a)) in islands.iter().enumerate() {
        for (b, (size_b, islands_b)) in islands.iter().enumerate() {
            if roles[a].word >= roles[b].word || !islands_a.is_disjoint(islands_b) {
                continue;
            }
            let (from, to) = if size_a <= size_b { (a, b) } else { (b, a) };
            found.push(make_rule(RuleKind::Isolation, roles[from].name, roles[to].name, 0));
        }
    }
    found
}

/// Every device of a type or role is named to one numbered template.
fn names(facts: &Facts, roles: &[Role]) -> Vec<CustomRule> {
    let mut terms: Vec<&str> = Vec::new();
    let kinds = facts.graph.devices().iter().map(|d| &d.device_type).filter(|kind| is_infrastructure(kind));
    for term in kinds.map(DeviceType::as_str).chain(roles.iter().map(|role| role.name)) {
        if !terms.iter().any(|known| Term::new(known).same(&Term::new(term))) {
            terms.push(term);
        }
    }
    let mut found = Vec::new();
    for term in terms {
        let counted = facts.counted(&Term::new(term));
        let mut templates = counted.iter().map(|&i| template(&facts.device(i).name));
        let Some(Some(first)) = templates.next() else { continue };
        if counted.len() >= 2 && first.len() > 1 && templates.all(|t| t.as_ref() == Some(&first)) {
            found.push(make_rule(RuleKind::Naming, term, &first, 0));
        }
    }
    found
}

/// `FW-12` as `FW-#`. `None` without a number, or if the name already holds a
/// sign that a template would read as a wildcard.
fn template(name: &str) -> Option<String> {
    let mut out = String::new();
    for c in name.trim().chars() {
        match c {
            '#' | '*' => return None,
            '0'..='9' if out.ends_with('#') => {}
            '0'..='9' => out.push('#'),
            c => out.push(c),
        }
    }
    out.contains('#').then_some(out)
}
