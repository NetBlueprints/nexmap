//! Rules that find nothing to check. Nothing breaks them, but calling them kept would
//! promise something that nobody looked at.

use nexmap_model::{CustomRule, Document, RuleKind};

use super::{BuiltIn, Facts, is_checkable, term::Term};
use crate::topology::{display_name, is_addressable};

/// A declared rule with nothing in the design to check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unmatched {
    /// A built-in rule's id or a custom rule's id.
    pub rule: String,
    /// "No device matches", in place of "Kept".
    pub word: &'static str,
    /// What is missing, as a sentence.
    pub why: String,
}

const NO_DEVICE: &str = "No device matches";
const NO_SUBNET: &str = "No subnets yet";

/// Every declared rule that finds nothing to check. None of them is among the broken ones.
pub fn unmatched(document: &Document) -> Vec<Unmatched> {
    if document.invariants.is_empty() && document.custom_rules.is_empty() {
        return Vec::new();
    }
    let facts = Facts::new(document);
    let declared = |rule: &BuiltIn| document.invariants.iter().any(|id| id == rule.id());
    let built_in = BuiltIn::ALL.into_iter().filter(declared);
    built_in
        .filter_map(|rule| facts.unmatched_built_in(rule))
        .chain(document.custom_rules.iter().filter_map(|rule| facts.unmatched(rule)))
        .collect()
}

/// Whether every declared rule had something to check and could be checked. Only then does
/// "nothing is broken" mean "everything is kept".
pub fn all_checked(document: &Document, unmatched: &[Unmatched]) -> bool {
    unmatched.is_empty()
        && document.custom_rules.iter().all(is_checkable)
        && document.invariants.iter().all(|id| BuiltIn::from_id(id).is_some())
}

impl Facts<'_> {
    pub(super) fn unmatched_built_in(&self, rule: BuiltIn) -> Option<Unmatched> {
        let mut devices = self.document.devices.iter();
        let (found, word, why) = match rule {
            BuiltIn::NoSinglePointOfFailure | BuiltIn::EveryDeviceNamed => {
                (devices.next().is_some(), NO_DEVICE, "This design has no devices yet.")
            }
            BuiltIn::EveryDeviceAddressed => (
                devices.any(|d| is_addressable(&d.device_type)),
                NO_DEVICE,
                "No device here can have a management address.",
            ),
            BuiltIn::EverySubnetHasGateway => {
                (!self.document.subnets.is_empty(), NO_SUBNET, "This design has no subnets yet.")
            }
        };
        (!found).then(|| Unmatched { rule: rule.id().into(), word, why: why.into() })
    }

    pub(super) fn unmatched(&self, rule: &CustomRule) -> Option<Unmatched> {
        if !is_checkable(rule) {
            return None;
        }
        let nobody = |role: &str| self.players(&Term::new(role)).is_empty().then(|| self.absence(role));
        let why = match rule.kind {
            // None at all is too few, so a count always has an answer.
            RuleKind::Count | RuleKind::Other(_) => None,
            RuleKind::Connectivity => nobody(&rule.from_role),
            RuleKind::Isolation => nobody(&rule.from_role).or_else(|| nobody(&rule.to_role)),
            RuleKind::Placement => nobody(&rule.from_role).or_else(|| {
                let mut players = self.players(&Term::new(&rule.from_role)).into_iter();
                let any = players.any(|i| is_addressable(&self.device(i).device_type));
                (!any).then(|| format!("No “{}” can have an address of its own.", rule.from_role.trim()))
            }),
            RuleKind::Naming => {
                self.counted(&Term::new(&rule.from_role)).is_empty().then(|| self.absence(&rule.from_role))
            }
        }?;
        Some(Unmatched { rule: rule.id.to_string(), word: NO_DEVICE, why })
    }

    /// Why no device goes by this word. Those that are of the type but have a role go by the
    /// role, which is easily missed.
    fn absence(&self, role: &str) -> String {
        let term = Term::new(role);
        let mut others = (0..self.roles.len()).filter(|&i| term.is_kind(self.device(i)));
        let Some(first) = others.next().map(|i| self.device(i)) else {
            return format!("This design has no “{}”.", role.trim());
        };
        let own = first.role.as_deref().unwrap_or_default().trim();
        let more = match others.count() {
            0 => String::new(),
            1 => ", and 1 more has a role too".into(),
            n => format!(", and {n} more have a role too"),
        };
        format!(
            "A device with a role goes by its role, and no longer by its type: {} is “{own}”{more}.",
            display_name(first)
        )
    }
}
