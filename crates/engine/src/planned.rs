//! A design for a new site, in which nothing is in use yet.

use nexmap_model::{Device, Document, Id, Lifecycle};

use crate::health::{is_at_provider, is_outside};

/// Gear of one's own. Blanks and shelves have no say, nor has what runs at a provider.
fn counts(device: &Device) -> bool {
    let kind = &device.device_type;
    device.rack_accessory.is_none() && !is_at_provider(kind) && !is_outside(kind)
}

/// Whether all gear is planned, or out of use. Lifelines goes by the same rule.
pub fn is_all_planned(document: &Document) -> bool {
    let mut is_any = false;
    document.devices.iter().filter(|d| counts(d)).all(|d| {
        is_any |= d.status == Some(Lifecycle::Planned);
        matches!(d.status, Some(Lifecycle::Planned | Lifecycle::Decommissioned))
    }) && is_any
}

/// Whether something that was there is now the first in use, while the rest is still planned. What
/// is known then is no longer about the finished job.
pub fn is_first_in_use(before: &Document, after: &Document) -> bool {
    let used = |d: &Device| !matches!(d.status, Some(Lifecycle::Planned | Lifecycle::Decommissioned));
    let was_there = |d: &Device| before.devices.contains(d.id.as_str());
    after.devices.iter().any(|d| counts(d) && used(d) && was_there(d))
        && after.devices.iter().any(|d| counts(d) && d.status == Some(Lifecycle::Planned))
        && is_all_planned(before)
}

/// What is added to such a design is planned too, unless it says otherwise. As the only one in use
/// it would make every answer about the rest another one. Returns how many that were.
pub fn stay_planned(before: &Document, after: &mut Document) -> usize {
    let is_new = |d: &&Device| d.status.is_none() && counts(d) && !before.devices.contains(d.id.as_str());
    let new: Vec<Id> = after.devices.iter().filter(is_new).map(|d| d.id.clone()).collect();
    if new.is_empty() || !is_all_planned(before) {
        return 0;
    }
    for id in &new {
        after.devices.update(id.as_str(), |d| d.status = Some(Lifecycle::Planned));
    }
    new.len()
}

#[cfg(test)]
mod tests {
    use nexmap_model::DeviceType;

    use super::*;

    fn with(document: &Document, id: &str, kind: DeviceType, status: Option<Lifecycle>) -> Document {
        let mut next = document.clone();
        let device = Device::new(kind, 0., 0., "l".into());
        next.devices.insert(Device { id: id.into(), status, ..device });
        next
    }

    #[test]
    fn what_is_added_to_a_planned_design_is_planned() {
        let status = |d: &Document, id: &str| d.devices.get(id).unwrap().status.clone();
        let planned = Some(Lifecycle::Planned);
        let empty = Document::new("New site");
        let first = with(&empty, "sw", DeviceType::Switch, None);
        // The first one says nothing about a plan, and an empty design is none.
        let mut next = first.clone();
        assert_eq!((stay_planned(&empty, &mut next), status(&next, "sw")), (0, None));

        // The line of the provider is never ours, and does not stand in the way.
        let site =
            with(&with(&empty, "sw", DeviceType::Switch, planned.clone()), "isp", DeviceType::Isp, None);
        let mut next = with(&site, "ap", DeviceType::AccessPoint, None);
        assert_eq!((stay_planned(&site, &mut next), status(&next, "ap")), (1, planned.clone()));
        // What says what it is stays so, and so does all that was there.
        let mut next = with(&site, "ap", DeviceType::AccessPoint, Some(Lifecycle::Active));
        assert_eq!((stay_planned(&site, &mut next), status(&next, "ap")), (0, Some(Lifecycle::Active)));
        assert_eq!(status(&next, "isp"), None);

        let used = with(&site, "sw", DeviceType::Switch, Some(Lifecycle::Active));
        assert!(!is_first_in_use(&site, &used), "nothing else is planned");
        let larger = with(&site, "ap", DeviceType::AccessPoint, planned.clone());
        let used = with(&larger, "sw", DeviceType::Switch, Some(Lifecycle::Active));
        assert!(is_first_in_use(&larger, &used) && !is_first_in_use(&used, &used));
        assert!(!is_first_in_use(&site, &with(&site, "ap", DeviceType::AccessPoint, None)), "it is new");

        let mixed = with(&site, "pc", DeviceType::EndUser, None);
        let mut next = with(&mixed, "ap", DeviceType::AccessPoint, None);
        assert_eq!((stay_planned(&mixed, &mut next), status(&next, "ap")), (0, None));
    }
}
