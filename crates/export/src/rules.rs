//! The declared rules as a report, checked once so that every format agrees.
//! Always about the whole design: a rule says nothing about a part of it.

use nexmap_engine::rules::{self, BuiltIn, Offender};
use nexmap_model::Document;

use crate::names;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Met,
    Broken,
    /// Half written, or from a newer version.
    NotChecked,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Met => "Met",
            Self::Broken => "Broken",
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
    /// is not checked.
    pub detail: String,
}

const UNKNOWN: &str = "This rule is unfinished or comes from a newer NexMap.";

/// Every declared rule: built-in ones first, then the author's, in order.
pub fn report(document: &Document) -> Vec<Entry> {
    let violations = rules::evaluate(document);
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

/// "3 of 5 rules met"
pub fn verdict(entries: &[Entry]) -> String {
    let met = entries.iter().filter(|e| e.status == Status::Met).count();
    format!("{met} of {} met", names::plural(entries.len(), "rule"))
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
    fn a_shortfall_is_put_in_numbers() {
        let mut design = crate::testing::office();
        design.custom_rules.update("r2", |r| r.min = 3.);
        let entry = &report(&design)[3];
        assert_eq!((entry.status, entry.detail.as_str()), (Status::Broken, "2 present, 1 short"));
    }
}
