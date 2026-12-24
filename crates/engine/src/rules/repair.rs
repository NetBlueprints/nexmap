//! What a repair needs to know about a rule. The repairs themselves change a
//! design, so they are in the plan crate.

use std::collections::HashSet;

use nexmap_model::{CustomRule, Device, Document, Id, RuleKind, Subnet};

use super::{Facts, explain::isolation_path, normal, vlan_target};
use crate::{
    port_vlan::{PortVlan, PortVlans},
    topology::is_addressable,
};

/// Whether a word names a device: its role, or without one its type.
pub fn plays(device: &Device, word: &str) -> bool {
    let word = normal(word);
    match normal(device.role.as_deref().unwrap_or_default()).as_str() {
        "" => !word.is_empty() && device.device_type.as_str() == word,
        role => role == word,
    }
}

/// The devices a count or a naming rule is about, by role or by type.
pub fn counted<'a>(document: &'a Document, word: &str) -> Vec<&'a Device> {
    let facts = Facts::new(document);
    facts.counted(&normal(word)).into_iter().map(|i| facts.device(i)).collect()
}

/// How many different neighbours of a device play a role.
pub fn neighbours_playing(document: &Document, device: &Id, word: &str) -> usize {
    let facts = Facts::new(document);
    let word = normal(word);
    facts.graph.position(device.as_str()).map_or(0, |i| facts.neighbours_playing(i, &word))
}

/// The subnets a placement rule accepts.
pub fn placement_subnets<'a>(document: &'a Document, rule: &CustomRule) -> Vec<&'a Subnet> {
    Facts::new(document).placement_targets(rule.subnet.as_deref().unwrap_or_default())
}

/// The shortest way from a device to what an isolation rule keeps it from.
pub fn isolation_route(document: &Document, rule: &CustomRule, device: &Id) -> Option<Vec<Id>> {
    let facts = Facts::new(document);
    let from = facts.graph.position(device.as_str())?;
    let path = isolation_path(&facts, &normal(&rule.to_role), from)?;
    Some(path.into_iter().map(|i| facts.device(i).id.clone()).collect())
}

/// A port or link that puts a device on another VLAN than its rule wants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrongPort {
    pub device: Id,
    pub port: PortVlan,
    /// The VLAN the rule wants.
    pub wanted: u16,
}

/// Every port and link tag that breaks a rule about a VLAN, each once.
pub fn wrong_ports(document: &Document, rule: &CustomRule) -> Vec<WrongPort> {
    let vlan = rule.subnet.as_deref().and_then(vlan_target).filter(|_| rule.kind == RuleKind::Placement);
    let Some(wanted) = vlan else { return Vec::new() };
    let facts = Facts::new(document);
    let ports = PortVlans::new(document, &facts.graph);
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for position in facts.players(&normal(&rule.from_role)) {
        let device = facts.device(position);
        if !is_addressable(&device.device_type) {
            continue;
        }
        for port in ports.of(position).into_iter().filter(|p| p.vlan != wanted) {
            if seen.insert(port.on.clone()) {
                found.push(WrongPort { device: device.id.clone(), port, wanted });
            }
        }
    }
    found
}
