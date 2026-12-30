//! What a device means to the rules: which it breaks, which it holds up, and what
//! deleting something would break.
//!
//! "Holds up" is found by taking the device away and checking again, so it cannot
//! disagree with what happens after a real delete.

use std::collections::{HashMap, HashSet};

use nexmap_model::{Document, Id, RuleKind};

use super::{BuiltIn, Facts, Violation, evaluate, explain_objects, minimum, term::Term};
use crate::health::weak_points_without;

/// Past this many devices, [`supports`] leaves out the rule about single points of
/// failure. Its cost grows with the square of the design.
const MOST_FOR_SINGLE_POINTS: usize = 1000;
/// Past this many things, a delete is not taken apart to see what matters alone.
const MOST_APART: usize = 40;

/// One rule, and what a device or a delete does to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stake {
    pub rule: String,
    pub label: String,
    /// Why it is broken, or what would be left: "1 short".
    pub detail: String,
    pub enforced: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceStakes {
    pub breaks: Vec<Stake>,
    /// Rules that are kept now and would not be without this device.
    pub holds_up: Vec<Stake>,
}

/// How much rests on one device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Support {
    pub rules: usize,
    /// One of them is enforced, so deleting the device would be refused.
    pub enforced: bool,
}

/// A rule that a delete would break.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeleteStake {
    pub stake: Stake,
    /// No one of the things holds it up alone. Only losing them together breaks it.
    pub together: bool,
}

/// The rules broken in `after` that were kept in `before`.
pub fn newly_broken(before: &[Violation], after: &[Violation]) -> Vec<Violation> {
    let already: HashSet<&str> = before.iter().map(|v| v.rule.as_str()).collect();
    after.iter().filter(|v| !already.contains(v.rule.as_str())).cloned().collect()
}

/// Whether anything is declared that a design could break.
pub fn has_rules(document: &Document) -> bool {
    !document.invariants.is_empty() || !document.custom_rules.is_empty()
}

/// The design without some devices and links, as deleting them leaves it.
fn without(document: &Document, gone: &HashSet<Id>) -> Document {
    let mut left = document.clone();
    left.remove_devices(gone);
    left.links.retain(|l| !gone.contains(&l.id));
    left
}

fn stake(document: &Document, violation: &Violation, detail: String) -> Stake {
    Stake {
        rule: violation.rule.clone(),
        label: violation.label.clone(),
        detail,
        enforced: is_enforced(document, &violation.rule),
    }
}

fn is_enforced(document: &Document, rule: &str) -> bool {
    document.enforced_rules.iter().flatten().any(|id| id == rule)
}

/// What the declared rules make of one device.
pub fn device_stakes(document: &Document, device: &Id) -> DeviceStakes {
    if !has_rules(document) {
        return DeviceStakes::default();
    }
    let now = evaluate(document);
    let breaks = now
        .iter()
        .filter(|v| v.objects.contains(device))
        .map(|v| {
            let why = explain_objects(document, v, std::slice::from_ref(device)).pop();
            stake(document, v, why.map_or_else(|| "breaks this rule".into(), |o| o.reason))
        })
        .collect();
    let after = evaluate(&without(document, &HashSet::from([device.clone()])));
    let holds_up = newly_broken(&now, &after).iter().map(|v| stake(document, v, v.todo())).collect();
    DeviceStakes { breaks, holds_up }
}

/// The rules kept now that deleting `gone` would break.
pub fn delete_stakes(document: &Document, gone: &HashSet<Id>) -> Vec<DeleteStake> {
    if gone.is_empty() || !has_rules(document) {
        return Vec::new();
    }
    let now = evaluate(document);
    let broke = newly_broken(&now, &evaluate(&without(document, gone)));
    let apart = (2..=MOST_APART).contains(&gone.len()) && !broke.is_empty();
    let mut alone: HashSet<String> = HashSet::new();
    if apart {
        for id in gone {
            let after = evaluate(&without(document, &HashSet::from([id.clone()])));
            alone.extend(newly_broken(&now, &after).into_iter().map(|v| v.rule));
        }
    }
    broke
        .iter()
        .map(|v| DeleteStake {
            stake: stake(document, v, v.todo()),
            together: apart && !alone.contains(&v.rule),
        })
        .collect()
}

/// Every device that a kept rule cannot lose, for marking them on the drawing.
///
/// Answers what [`device_stakes`] does, without checking every rule again for every
/// device. Only two kinds of rule can be broken by taking a device away, besides
/// the one about single points of failure.
pub fn supports(document: &Document, broken: &[Violation]) -> HashMap<Id, Support> {
    let mut found: HashMap<Id, Support> = HashMap::new();
    if !has_rules(document) {
        return found;
    }
    let facts = Facts::new(document);
    let kept = |rule: &str| broken.iter().all(|v| v.rule != rule);
    let mut add = |position: usize, rule: &str| {
        let support = found.entry(facts.device(position).id.clone()).or_default();
        support.rules += 1;
        support.enforced |= is_enforced(document, rule);
    };

    let single = BuiltIn::NoSinglePointOfFailure.id();
    let devices = facts.graph.devices().len();
    if devices <= MOST_FOR_SINGLE_POINTS && document.invariants.iter().any(|id| id == single) && kept(single)
    {
        for position in (0..devices).filter(|&i| !facts.graph.edges(i).is_empty()) {
            if weak_points_without(&facts.graph, position) > 0 {
                add(position, single);
            }
        }
    }
    for rule in document.custom_rules.iter().filter(|r| kept(r.id.as_str())) {
        let (from, to) = (Term::new(&rule.from_role), Term::new(&rule.to_role));
        let Some(minimum) = minimum(rule).filter(|_| !from.word.is_empty()) else { continue };
        match rule.kind {
            RuleKind::Count => {
                let counted = facts.counted(&from);
                if counted.len() == minimum {
                    counted.into_iter().for_each(|i| add(i, rule.id.as_str()));
                }
            }
            RuleKind::Connectivity if !to.word.is_empty() => {
                // Those that connect to exactly enough cannot lose any of them.
                let mut needed = HashSet::new();
                for player in facts.players(&from) {
                    let mut ends = facts.graph.neighbours(player);
                    ends.retain(|&n| facts.plays(n, &to));
                    if ends.len() == minimum {
                        needed.extend(ends);
                    }
                }
                needed.into_iter().for_each(|i| add(i, rule.id.as_str()));
            }
            _ => {}
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use nexmap_model::*;

    use super::*;
    use crate::{
        rules::make_rule,
        testing::{Design, role},
    };

    fn pair() -> Document {
        let mut document = Design::new()
            .device(DeviceType::Firewall, "f1", |_| {})
            .device(DeviceType::Firewall, "f2", |_| {})
            .device(DeviceType::Switch, "acc", role("access"))
            .device(DeviceType::Switch, "c1", role("core"))
            .device(DeviceType::Switch, "c2", role("core"))
            .links(&[("acc", "c1"), ("acc", "c2")])
            .0;
        for (id, rule) in [
            ("count", make_rule(RuleKind::Count, "firewall", "", 1)),
            ("wired", make_rule(RuleKind::Connectivity, "access", "core", 2)),
        ] {
            document.custom_rules.insert(CustomRule { id: id.into(), ..rule });
        }
        document
    }

    #[test]
    fn a_device_shows_what_it_breaks_and_what_it_holds_up() {
        let mut document = pair();
        document.enforced_rules = Some(vec!["wired".into()]);
        let core = device_stakes(&document, &"c1".into());
        assert!(core.breaks.is_empty());
        let shown: Vec<_> =
            core.holds_up.iter().map(|s| (s.rule.as_str(), s.detail.as_str(), s.enforced)).collect();
        assert_eq!(shown, [("wired", "1 to fix", true)]);

        document.links.remove("acc-c1");
        let access = device_stakes(&document, &"acc".into());
        assert_eq!(access.breaks[0].detail, "links to 1 “core”, not 2");
        assert!(access.holds_up.is_empty());
    }

    #[test]
    fn two_firewalls_are_missed_only_together() {
        let document = pair();
        let gone = |ids: &[&str]| -> HashSet<Id> { ids.iter().copied().map(Id::from).collect() };
        assert_eq!(delete_stakes(&document, &gone(&["f1"])), []);
        let both = delete_stakes(&document, &gone(&["f1", "f2"]));
        assert_eq!((both.len(), both[0].stake.detail.as_str(), both[0].together), (1, "1 short", true));
        // Cutting a link counts too.
        let link = delete_stakes(&document, &gone(&["acc-c1"]));
        assert_eq!((link[0].stake.rule.as_str(), link[0].together), ("wired", false));
        // An alone breaker is not "only together".
        assert!(!delete_stakes(&document, &gone(&["c1", "f1"]))[0].together);
    }

    #[test]
    fn the_marks_agree_with_taking_each_device_away() {
        // Small invented networks, different every time but the same on every run.
        let mut seed = 11u64;
        let mut below = move |n: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) % n
        };
        for case in 0..150 {
            let count = 3 + below(8);
            let mut design = Design::new();
            for i in 0..count {
                let part = ["core", "access", "core", ""][below(4) as usize];
                let kind =
                    [DeviceType::Switch, DeviceType::Router, DeviceType::Isp][below(3) as usize].clone();
                design = design.device(kind, &format!("d{i}"), role(part));
            }
            for _ in 0..below(count * 3) {
                let (a, b) = (below(count), below(count));
                design = design.link_with(&format!("d{a}"), &format!("d{b}"), |l| l.id = Id::new());
            }
            let mut document = design.0;
            document.invariants = BuiltIn::ALL.iter().map(|r| r.id().into()).collect();
            for (kind, minimum) in [(RuleKind::Count, 1 + below(3)), (RuleKind::Connectivity, 1 + below(2))] {
                document.custom_rules.insert(make_rule(kind, "access", "core", minimum as usize));
            }
            document.custom_rules.insert(make_rule(RuleKind::Connectivity, "core", "core", 1));
            let marks = supports(&document, &evaluate(&document));
            for id in document.devices.ids() {
                let slow = device_stakes(&document, id).holds_up.len();
                assert_eq!(marks.get(id).map_or(0, |s| s.rules), slow, "case {case}, {id}");
            }
        }
    }
}
