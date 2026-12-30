//! Rules a design promises to keep.
//!
//! Built-in rules are switched on by id. Custom rules name devices by role; a
//! device without a role goes by its type, under any of its usual names, so "every switch connects to 2
//! routers" works before any role is filled in.

mod explain;
mod naming;
mod parse;
mod repair;
mod stakes;
mod suggest;
mod term;
mod unmatched;

use std::{cell::OnceCell, collections::HashSet};

use nexmap_model::{CustomRule, Device, Document, Id, RuleKind, Subnet};

pub use explain::{Offender, explain, explain_objects};
pub use naming::{NameTemplate, standard_name};
pub use parse::parse_rule;
pub use repair::{
    WrongPort, counted, isolation_route, neighbours_playing, placement_subnets, plays, wrong_ports,
};
pub use stakes::{
    DeleteStake, DeviceStakes, Stake, Support, delete_stakes, device_stakes, has_rules, newly_broken,
    supports,
};
pub use suggest::{Suggested, Suggestion, suggest_rules};
pub use unmatched::{Unmatched, all_checked, unmatched};

use term::Term;

use crate::{
    graph::Graph,
    health::single_points_in,
    ip::{Cidr, parse_host},
    port_vlan::{PortVlans, parse_vlan},
    topology::is_addressable,
};

/// The most a rule may ask for. A typing mistake or hostile file ("at least
/// 20000 firewalls") must not make a repair create that many.
pub const MAX_MINIMUM: usize = 500;

/// The rules every design can switch on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BuiltIn {
    NoSinglePointOfFailure,
    EveryDeviceAddressed,
    EveryDeviceNamed,
    EverySubnetHasGateway,
}

impl BuiltIn {
    pub const ALL: [Self; 4] = [
        Self::NoSinglePointOfFailure,
        Self::EveryDeviceAddressed,
        Self::EveryDeviceNamed,
        Self::EverySubnetHasGateway,
    ];

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|rule| rule.id() == id)
    }

    /// The word stored in `Document::invariants`.
    pub fn id(self) -> &'static str {
        match self {
            Self::NoSinglePointOfFailure => "no-single-point-of-failure",
            Self::EveryDeviceAddressed => "every-device-addressed",
            Self::EveryDeviceNamed => "every-device-named",
            Self::EverySubnetHasGateway => "every-subnet-has-gateway",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::NoSinglePointOfFailure => "No single point of failure",
            Self::EveryDeviceAddressed => "Every device is addressed",
            Self::EveryDeviceNamed => "Every device is named",
            Self::EverySubnetHasGateway => "Every subnet has a gateway",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::NoSinglePointOfFailure => "No device cuts others off from the network when it fails.",
            Self::EveryDeviceAddressed => "Every device that can have a management address has one.",
            Self::EveryDeviceNamed => "No device is left without a name.",
            Self::EverySubnetHasGateway => "Every subnet names a gateway address.",
        }
    }
}

/// A declared rule the design does not keep.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    /// A built-in rule's id or a custom rule's id.
    pub rule: String,
    pub label: String,
    /// The devices or subnets that break it.
    pub objects: Vec<Id>,
    /// How many are missing, for a rule broken by absence: nothing is at fault,
    /// so `objects` is empty.
    pub shortfall: Option<usize>,
}

impl Violation {
    /// What is left to do: "2 to fix" or "1 short".
    pub fn todo(&self) -> String {
        match self.shortfall {
            Some(missing) => format!("{missing} short"),
            None => format!("{} to fix", self.objects.len()),
        }
    }
}

/// Makes a custom rule. `target` is the other role, the subnet or VLAN, or the
/// name template, depending on the kind; a count has none.
pub fn make_rule(kind: RuleKind, role: &str, target: &str, minimum: usize) -> CustomRule {
    let (role, target) = (role.trim(), target.trim());
    let minimum = if has_minimum(&kind) { minimum.clamp(1, MAX_MINIMUM) } else { 0 };
    let mut rule = CustomRule::new(kind, role, "", minimum as f64);
    match rule.kind {
        RuleKind::Placement => {
            // One spelling, so "vlan20" and "VLAN 20" are the same rule.
            rule.subnet = Some(vlan_target(target).map_or(target.to_owned(), |vlan| format!("VLAN {vlan}")));
        }
        RuleKind::Naming => rule.pattern = Some(target.to_owned()),
        RuleKind::Count => {}
        _ => rule.to_role = target.to_owned(),
    }
    rule
}

/// Whether the kind has a minimum that can be raised or lowered.
pub fn has_minimum(kind: &RuleKind) -> bool {
    matches!(kind, RuleKind::Count | RuleKind::Connectivity)
}

/// The rule as a sentence.
pub fn rule_label(rule: &CustomRule) -> String {
    let (from, to) = (rule.from_role.trim(), rule.to_role.trim());
    let subnet = rule.subnet.as_deref().unwrap_or_default().trim();
    let minimum = minimum(rule).unwrap_or(0);
    match &rule.kind {
        RuleKind::Connectivity => format!("Every “{from}” connects to at least {minimum} “{to}”"),
        RuleKind::Isolation => format!("No “{from}” may reach “{to}”"),
        RuleKind::Placement => match vlan_target(subnet) {
            Some(vlan) => format!("Every “{from}” is on VLAN {vlan}"),
            None => format!("Every “{from}” lives in “{subnet}”"),
        },
        RuleKind::Count => format!("At least {minimum} “{from}”"),
        RuleKind::Naming => {
            format!("Every “{from}” is named like “{}”", rule.pattern.as_deref().unwrap_or_default().trim())
        }
        RuleKind::Other(kind) => format!("A rule this version does not know ({kind})"),
    }
}

/// The rule already declared that `rule` says again, at most with a different
/// minimum. Change that one instead of adding a second.
pub fn find_restated<'a>(document: &'a Document, rule: &CustomRule) -> Option<&'a CustomRule> {
    let same = |a: &str, b: &str| Term::new(a).same(&Term::new(b));
    let same_text = |a: &str, b: &str| normal(a) == normal(b);
    let text = |t: &Option<String>| t.clone().unwrap_or_default();
    document.custom_rules.iter().find(|other| {
        other.kind == rule.kind
            && same(&other.from_role, &rule.from_role)
            && same(&other.to_role, &rule.to_role)
            && same_text(&text(&other.subnet), &text(&rule.subnet))
            // "FW-#" and "fw-#" are different naming standards.
            && text(&other.pattern).trim() == text(&rule.pattern).trim()
    })
}

/// Every declared rule the design does not keep: built-in rules first, then
/// custom ones in the order they were written. The rest is kept only if it is not among
/// the [`unmatched()`].
pub fn evaluate(document: &Document) -> Vec<Violation> {
    if document.invariants.is_empty() && document.custom_rules.is_empty() {
        return Vec::new();
    }
    let facts = Facts::new(document);
    let built_in =
        BuiltIn::ALL.into_iter().filter(|rule| document.invariants.iter().any(|id| id == rule.id()));
    built_in
        .filter_map(|rule| facts.check_built_in(rule))
        .chain(document.custom_rules.iter().filter_map(|rule| facts.check(rule)))
        .collect()
}

/// Checks one custom rule, declared or not. `None` when it is kept, or when it
/// cannot be checked, or finds nothing to check; see [`is_checkable`] and [`unmatched()`].
pub fn evaluate_rule(document: &Document, rule: &CustomRule) -> Option<Violation> {
    Facts::new(document).check(rule)
}

/// The devices that a rule speaks of, so that a part of a design can be told with the rules
/// about that part alone. One against reaching something speaks of all that lies between.
pub fn subjects(document: &Document, rule: &CustomRule) -> Vec<Id> {
    let facts = Facts::new(document);
    let (from, to) = (Term::new(&rule.from_role), Term::new(&rule.to_role));
    let mut own: Vec<usize> = facts.players(&from);
    match rule.kind {
        RuleKind::Count | RuleKind::Naming => own.extend(facts.counted(&from)),
        RuleKind::Connectivity => own.extend(facts.players(&to)),
        RuleKind::Isolation => {
            let components = facts.components();
            let near: HashSet<usize> = own.iter().map(|&i| components[i]).collect();
            own.extend((0..components.len()).filter(|&i| near.contains(&components[i])));
            own.extend(facts.players(&to));
        }
        _ => {}
    }
    own.into_iter().map(|i| facts.device(i).id.clone()).collect()
}

/// False for a half-written rule and for a kind from a newer version. Show those
/// as not checked rather than as kept.
pub fn is_checkable(rule: &CustomRule) -> bool {
    let has = |text: &Option<String>| text.as_deref().is_some_and(|t| !t.trim().is_empty());
    !normal(&rule.from_role).is_empty()
        && match &rule.kind {
            RuleKind::Connectivity => !normal(&rule.to_role).is_empty() && minimum(rule).is_some(),
            RuleKind::Isolation => !normal(&rule.to_role).is_empty(),
            RuleKind::Placement => has(&rule.subnet),
            RuleKind::Naming => has(&rule.pattern),
            RuleKind::Count => minimum(rule).is_some(),
            RuleKind::Other(_) => false,
        }
}

/// An edit that would break rules the person asked to enforce.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{}", self.message())]
pub struct Blocked {
    pub violations: Vec<Violation>,
}

impl Blocked {
    fn message(&self) -> String {
        const SHOWN: usize = 2;
        let mut names =
            self.violations.iter().take(SHOWN).map(|v| v.label.as_str()).collect::<Vec<_>>().join("; ");
        if self.violations.len() > SHOWN {
            names += &format!(" and {} more", self.violations.len() - SHOWN);
        }
        let (is, it) = if self.violations.len() == 1 { ("is", "it") } else { ("are", "them") };
        format!(
            "This change would break {names}, which {is} enforced. Stop enforcing {it} in the Rules tab to make this change."
        )
    }
}

/// Refuses an edit that breaks an enforced rule. Pass it to `Editor::try_edit`.
///
/// Only a rule that was enforced and kept before the edit, and is still declared
/// the same way after it, can refuse. Changing the rules themselves always works.
pub fn check_enforced(before: &Document, after: &Document) -> Result<(), Blocked> {
    let enforced = |document: &Document| -> HashSet<String> {
        document.enforced_rules.iter().flatten().cloned().collect()
    };
    let mut watched = enforced(before);
    let still = enforced(after);
    watched.retain(|id| {
        let built_in =
            BuiltIn::from_id(id).is_some() && before.invariants.contains(id) && after.invariants.contains(id);
        let custom = before.custom_rules.get(id);
        still.contains(id) && (built_in || (custom.is_some() && custom == after.custom_rules.get(id)))
    });
    if watched.is_empty() {
        return Ok(());
    }
    let broken = |document: &Document| -> Vec<Violation> {
        let facts = Facts::new(document);
        let built_in = BuiltIn::ALL.into_iter().filter(|rule| watched.contains(rule.id()));
        let custom = document.custom_rules.iter().filter(|rule| watched.contains(rule.id.as_str()));
        built_in
            .filter_map(|rule| facts.check_built_in(rule))
            .chain(custom.filter_map(|rule| facts.check(rule)))
            .collect()
    };
    let mut violations = broken(after);
    if !violations.is_empty() {
        let already: HashSet<String> = broken(before).into_iter().map(|v| v.rule).collect();
        violations.retain(|v| !already.contains(&v.rule));
    }
    if violations.is_empty() { Ok(()) } else { Err(Blocked { violations }) }
}

/// Text as roles are compared: any case, no outer spaces.
fn normal(text: &str) -> String {
    text.trim().to_lowercase()
}

/// A usable minimum, or `None` when the rule asks for nothing.
pub fn minimum(rule: &CustomRule) -> Option<usize> {
    (rule.min >= 1.).then(|| rule.min.round().min(MAX_MINIMUM as f64) as usize)
}

/// The VLAN a placement target names: "VLAN 20", "vlan20" or "vlan-20".
fn vlan_target(target: &str) -> Option<u16> {
    let target = normal(target);
    let number = target.strip_prefix("vlan")?.trim_start();
    parse_vlan(number.strip_prefix('-').unwrap_or(number))
}

/// What several rules need to know about one document, worked out once.
struct Facts<'a> {
    document: &'a Document,
    graph: Graph<'a>,
    /// Each device's own role, normalised. Empty without one.
    roles: Vec<String>,
    components: OnceCell<Vec<usize>>,
}

impl<'a> Facts<'a> {
    fn new(document: &'a Document) -> Self {
        Self {
            document,
            graph: Graph::new(document),
            roles: document.devices.iter().map(|d| normal(d.role.as_deref().unwrap_or_default())).collect(),
            components: OnceCell::new(),
        }
    }

    fn device(&self, position: usize) -> &'a Device {
        self.graph.devices()[position]
    }

    /// Whether a word names the device: its role, or without one its type.
    fn plays(&self, position: usize, term: &Term) -> bool {
        term.names(self.device(position), &self.roles[position])
    }

    fn players(&self, term: &Term) -> Vec<usize> {
        (0..self.roles.len()).filter(|&i| self.plays(i, term)).collect()
    }

    /// Devices that count as a word by role or by type. "Two firewalls" is about
    /// the kind of box, whatever role it plays.
    fn counted(&self, term: &Term) -> Vec<usize> {
        (0..self.roles.len())
            .filter(|&i| term.is_role(&self.roles[i]) || term.is_kind(self.device(i)))
            .collect()
    }

    fn components(&self) -> &[usize] {
        self.components.get_or_init(|| self.graph.components())
    }

    fn neighbours_playing(&self, position: usize, term: &Term) -> usize {
        self.graph.neighbours(position).into_iter().filter(|&n| self.plays(n, term)).count()
    }

    /// The subnets a placement rule accepts: by name, exact range, or VLAN.
    fn placement_targets(&self, target: &str) -> Vec<&'a Subnet> {
        let vlan = vlan_target(target).map(i64::from);
        let target = normal(target);
        self.document
            .subnets
            .iter()
            .filter(|s| {
                normal(&s.cidr) == target
                    || s.name.as_deref().is_some_and(|name| normal(name) == target)
                    || (vlan.is_some() && s.vlan_id == vlan)
            })
            .collect()
    }

    fn check_built_in(&self, rule: BuiltIn) -> Option<Violation> {
        let blank = |text: &Option<String>| text.as_deref().is_none_or(|t| t.trim().is_empty());
        let devices = self.document.devices.iter();
        let objects: Vec<Id> = match rule {
            BuiltIn::NoSinglePointOfFailure => {
                single_points_in(&self.graph).into_iter().map(|p| p.device).collect()
            }
            BuiltIn::EveryDeviceAddressed => devices
                .filter(|d| is_addressable(&d.device_type) && blank(&d.management_ip))
                .map(|d| d.id.clone())
                .collect(),
            BuiltIn::EveryDeviceNamed => {
                devices.filter(|d| d.name.trim().is_empty()).map(|d| d.id.clone()).collect()
            }
            BuiltIn::EverySubnetHasGateway => {
                self.document.subnets.iter().filter(|s| blank(&s.gateway)).map(|s| s.id.clone()).collect()
            }
        };
        (!objects.is_empty()).then(|| Violation {
            rule: rule.id().to_owned(),
            label: rule.label().to_owned(),
            objects,
            shortfall: None,
        })
    }

    fn check(&self, rule: &CustomRule) -> Option<Violation> {
        if !is_checkable(rule) {
            return None;
        }
        let (from, to) = (Term::new(&rule.from_role), Term::new(&rule.to_role));
        let mut shortfall = None;
        let offenders: Vec<usize> = match &rule.kind {
            RuleKind::Count => {
                let missing = minimum(rule)?.saturating_sub(self.counted(&from).len());
                shortfall = (missing > 0).then_some(missing);
                Vec::new()
            }
            RuleKind::Connectivity => {
                let minimum = minimum(rule)?;
                let mut players = self.players(&from);
                players.retain(|&i| self.neighbours_playing(i, &to) < minimum);
                players
            }
            RuleKind::Isolation => {
                let components = self.components();
                let mut targets = vec![0usize; components.len()];
                for i in self.players(&to) {
                    targets[components[i]] += 1;
                }
                // A device does not reach itself, for "no core may reach a core".
                let mut players = self.players(&from);
                players.retain(|&i| targets[components[i]] > usize::from(self.plays(i, &to)));
                players
            }
            RuleKind::Placement => {
                let target = rule.subnet.as_deref().unwrap_or_default();
                let ranges: Vec<Cidr> =
                    self.placement_targets(target).iter().filter_map(|s| Cidr::parse(&s.cidr)).collect();
                let vlan = vlan_target(target).map(|vlan| (vlan, PortVlans::new(self.document, &self.graph)));
                let mut players = self.players(&from);
                players.retain(|&i| {
                    let device = self.device(i);
                    let ip = device.management_ip.as_deref().and_then(parse_host);
                    let inside = ip.is_some_and(|ip| ranges.iter().any(|range| range.contains(ip)));
                    let wrong_port = || {
                        vlan.as_ref()
                            .is_some_and(|(vlan, ports)| ports.of(i).iter().any(|port| port.vlan != *vlan))
                    };
                    is_addressable(&device.device_type) && (!inside || wrong_port())
                });
                players
            }
            RuleKind::Naming => {
                let template = NameTemplate::new(rule.pattern.as_deref()?)?;
                let mut counted = self.counted(&from);
                counted.retain(|&i| !template.matches(&self.device(i).name));
                counted
            }
            RuleKind::Other(_) => return None,
        };
        (shortfall.is_some() || !offenders.is_empty()).then(|| Violation {
            rule: rule.id.to_string(),
            label: rule_label(rule),
            objects: offenders.into_iter().map(|i| self.device(i).id.clone()).collect(),
            shortfall,
        })
    }
}

#[cfg(test)]
mod tests;
