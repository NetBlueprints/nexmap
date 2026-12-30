//! The declared rules as a report, checked once so that every format agrees.
//! Always checked against the whole design, also for a drawing of a part of it.

use nexmap_engine::{
    rules::{self, BuiltIn, Offender},
    topology::{expects_logical_links, is_parked},
};
use nexmap_model::{Document, Id};

use crate::{
    bare::without_addresses,
    diagram::{DiagramOptions, Scope},
    layers, names,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Met,
    Broken,
    /// Nothing in the design to check, with the words for it.
    Unmatched(&'static str),
    /// Half written, or from a newer version.
    NotChecked,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Met => "Met",
            Self::Broken => "Broken",
            Self::Unmatched(word) => word,
            Self::NotChecked => "Not checked",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub label: String,
    /// "built-in", or the kind of rule.
    pub kind: String,
    pub status: Status,
    pub offenders: Vec<Offender>,
    /// "1 present, 1 short", for a rule broken by what is missing, or why a rule
    /// matches nothing or is not checked.
    pub detail: String,
}

const UNKNOWN: &str = "This rule is unfinished or comes from a newer NexMap.";

/// Every declared rule: built-in ones first, then the author's, in order.
pub fn report(document: &Document) -> Vec<Entry> {
    let violations = rules::evaluate(document);
    let unmatched = rules::unmatched(document);
    let entry = |id: &str, label: String, kind: &str, minimum: usize| {
        let mut entry = Entry {
            label,
            kind: kind.into(),
            status: Status::Met,
            offenders: Vec::new(),
            detail: String::new(),
        };
        if let Some(violation) = violations.iter().find(|v| v.rule == id) {
            entry.status = Status::Broken;
            entry.offenders = rules::explain(document, violation);
            if let Some(short) = violation.shortfall {
                entry.detail = format!("{} present, {short} short", minimum.saturating_sub(short));
            }
        } else if let Some(nothing) = unmatched.iter().find(|u| u.rule == id) {
            entry.status = Status::Unmatched(nothing.word);
            entry.detail = nothing.why.clone();
        }
        entry
    };
    let unchecked = |label: String, kind: &str| Entry {
        label,
        kind: kind.into(),
        status: Status::NotChecked,
        offenders: Vec::new(),
        detail: UNKNOWN.into(),
    };
    let declared = |id: &str| document.invariants.iter().any(|i| i == id);
    let mut out: Vec<Entry> = BuiltIn::ALL
        .into_iter()
        .filter(|r| declared(r.id()))
        .map(|r| entry(r.id(), r.label().into(), "built-in", 0))
        .collect();
    let unknown = document.invariants.iter().filter(|id| BuiltIn::from_id(id).is_none());
    out.extend(unknown.map(|id| unchecked(names::short(id, 120), "built-in")));
    out.extend(document.custom_rules.iter().map(|rule| {
        let label = names::short(&rules::rule_label(rule), 300);
        if rules::is_checkable(rule) {
            entry(rule.id.as_str(), label, rule.kind.as_str(), rule.min.max(0.) as usize)
        } else {
            unchecked(label, rule.kind.as_str())
        }
    }));
    out
}

/// The rules that a drawing tells of. Of a part of a design only those about that part, as any other
/// says something of what is not included.
pub fn told(document: &Document, options: &DiagramOptions) -> Vec<Entry> {
    let mut out = report(document);
    let hidden = layers::devices(document);
    if options.scope != Scope::Whole || !hidden.is_empty() {
        let has = |id: &Id| match &options.scope {
            Scope::Whole => !hidden.contains(id),
            Scope::Only(ids) => ids.contains(id) && !hidden.contains(id),
        };
        let network = |d: &&nexmap_model::Device| !is_parked(d) && expects_logical_links(d);
        let all = document.devices.iter().filter(network).all(|d| has(&d.id));
        // As they are in the report: ours first, then the author's.
        let ours = out.len() - document.custom_rules.len();
        let own = |rule| rules::subjects(document, rule);
        let is_in = |all: Vec<Id>| !all.is_empty() && all.iter().all(has);
        let mut keep: Vec<bool> = vec![all; ours];
        keep.extend(document.custom_rules.iter().map(|rule| is_in(own(rule))));
        let mut keep = keep.into_iter();
        out.retain(|_| keep.next().unwrap_or_default());
    }
    if !options.addresses {
        for entry in &mut out {
            let texts = entry.offenders.iter_mut().flat_map(|o| [&mut o.name, &mut o.reason]);
            for text in texts.chain([&mut entry.label, &mut entry.detail]) {
                *text = without_addresses(text).into_owned();
            }
        }
    }
    out
}

/// Says which rules of the design a drawing does not tell of, when `told` of them are.
pub(crate) fn left_out(document: &Document, told: usize, names: bool) -> Option<String> {
    let left = (document.invariants.len() + document.custom_rules.len()).saturating_sub(told);
    let rules = names::plural_as(left, "rule", "rules");
    let are = if left == 1 { "is" } else { "are" };
    (left > 0).then(|| match names {
        true => format!("{rules} about other things {are} left out."),
        false => format!("{rules} {are} left out, as rules name things."),
    })
}

/// "3 of 5 rules met", or "3 of 5 rules met, 1 with nothing to check"
pub fn verdict(entries: &[Entry]) -> String {
    let met = entries.iter().filter(|e| e.status == Status::Met).count();
    let idle = entries.iter().filter(|e| matches!(e.status, Status::Unmatched(_))).count();
    let rest = if idle > 0 { format!(", {idle} with nothing to check") } else { String::new() };
    format!("{met} of {} met{rest}", names::plural(entries.len(), "rule"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_declared_rule_is_reported_and_unknown_ones_are_never_met() {
        let mut design = crate::testing::office();
        design.invariants.push("from-the-future".into());
        let report = report(&design);
        assert_eq!(report.len(), 6);
        assert_eq!(report[0].status, Status::Broken);
        assert!(report[0].offenders.iter().any(|o| o.name == "wh-sw"));
        assert_eq!((report[1].status, report[2].status), (Status::Met, Status::NotChecked));
        assert_eq!(report[4].label, nexmap_engine::rules::rule_label(design.custom_rules.at(1).unwrap()));
        assert!(verdict(&report).ends_with("of 6 rules met"));
    }

    #[test]
    fn a_rule_that_matches_nothing_is_not_met() {
        let mut design = Document::new("Office");
        design.custom_rules.insert(rules::make_rule(nexmap_model::RuleKind::Naming, "server", "SRV-#", 0));
        design.invariants.push(BuiltIn::EverySubnetHasGateway.id().into());
        let report = report(&design);
        let told: Vec<_> = report.iter().map(|e| (e.status.label(), e.detail.as_str())).collect();
        assert_eq!(
            told,
            [
                ("No subnets yet", "This design has no subnets yet."),
                ("No device matches", "This design has no “server”."),
            ]
        );
        assert_eq!(verdict(&report), "0 of 2 rules met, 2 with nothing to check");
    }

    #[test]
    fn a_shortfall_is_put_in_numbers() {
        let mut design = crate::testing::office();
        design.custom_rules.update("r2", |r| r.min = 3.);
        let entry = &report(&design)[3];
        assert_eq!((entry.status, entry.detail.as_str()), (Status::Broken, "2 present, 1 short"));
    }
}
