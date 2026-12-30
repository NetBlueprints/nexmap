//! Names for devices that have none, following the design's own naming rules.

use std::collections::HashSet;

use nexmap_engine::rules::standard_name;
use nexmap_model::{DeviceType, Document};

use crate::text::{names_in_use, next_free_name, type_label};

/// A name for a new device: the next one a naming rule makes, or else the kind of
/// device with a number when that is taken.
pub fn new_name(doc: &Document, kind: &DeviceType, role: Option<&str>) -> String {
    name_for(doc, kind, role, type_label(kind), &mut names_in_use(doc))
}

/// The name of a new device in this look.
pub fn new_name_in(doc: &Document, kind: &DeviceType, look: Option<&str>) -> String {
    let own = kind.label_in(look);
    let like = if own == kind.label() { type_label(kind) } else { own };
    name_for(doc, kind, None, like, &mut names_in_use(doc))
}

/// Like [`new_name`], counting on from `like` when no rule covers the device. The
/// name joins `taken`.
pub(crate) fn name_for(
    doc: &Document,
    kind: &DeviceType,
    role: Option<&str>,
    like: &str,
    taken: &mut HashSet<String>,
) -> String {
    match standard_name(doc, kind, role, taken) {
        Some(name) => {
            taken.insert(name.to_lowercase());
            name
        }
        None => next_free_name(like, taken),
    }
}

#[cfg(test)]
mod tests {
    use nexmap_engine::rules::make_rule;
    use nexmap_model::RuleKind;

    use super::*;
    use crate::testing::*;

    #[test]
    fn a_card_terminal_is_no_till() {
        let doc = design("pos:Till", "");
        assert_eq!(new_name_in(&doc, &DeviceType::PointOfSale, Some("card")), "Card terminal");
        assert_eq!(new_name_in(&doc, &DeviceType::PointOfSale, Some("tablet")), "Till 2");
        assert_eq!(new_name_in(&doc, &DeviceType::PointOfSale, None), "Till 2");
    }

    #[test]
    fn a_naming_rule_decides_what_a_new_device_is_called() {
        let mut doc = design("switch:SW-1 switch:sw-3 server:Server", "");
        assert_eq!(new_name(&doc, &DeviceType::Server, None), "Server 2");
        doc.custom_rules.insert(make_rule(RuleKind::Naming, "switch", "SW-*", 0));
        doc.custom_rules.insert(make_rule(RuleKind::Naming, "Switch", "SW-#", 0));
        doc.custom_rules.insert(make_rule(RuleKind::Naming, "core", "CORE-#", 0));
        assert_eq!(new_name(&doc, &DeviceType::Switch, None), "SW-2");
        doc.custom_rules.retain(|r| r.from_role != "Switch");
        assert_eq!(new_name(&doc, &DeviceType::Switch, Some(" Core ")), "CORE-1");
        // "SW-*" says nothing about the next name.
        assert_eq!(new_name(&doc, &DeviceType::Switch, None), "Switch");
    }
}
