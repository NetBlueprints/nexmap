//! The kinds of things in a design, for whoever wants some of them left out of a file.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use nexmap_model::{Device, DeviceType, Document, Id};

use crate::gear::kind_label;

/// Kinds by what they are called, see [`kind_of`]. Empty when nothing is left out.
pub type Kinds = BTreeSet<String>;

/// What a device is, in the words that the choice of kinds goes by.
pub fn kind_of(device: &Device) -> &str {
    match &device.device_type {
        DeviceType::Other(own) if !own.trim().is_empty() => own.trim(),
        _ => kind_label(device),
    }
}

/// The kind that people ask to leave out most, as it shows what is watched and what is not.
pub fn cameras() -> &'static str {
    DeviceType::Camera.label()
}

/// The kinds among these devices with how many there are, cameras first and then the most frequent.
pub fn among<'a>(devices: impl IntoIterator<Item = &'a Device>) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for device in devices {
        *counts.entry(kind_of(device)).or_default() += 1;
    }
    let mut all: Vec<_> = counts.into_iter().map(|(kind, n)| (kind.to_owned(), n)).collect();
    all.sort_by_key(|(kind, n)| (kind != cameras(), std::cmp::Reverse(*n)));
    all
}

/// The devices of these kinds.
pub fn of(document: &Document, kinds: &Kinds) -> HashSet<Id> {
    let gone = |d: &&Device| !kinds.is_empty() && kinds.contains(kind_of(d));
    document.devices.iter().filter(gone).map(|d| d.id.clone()).collect()
}

/// The design without devices of these kinds, and without their links, cables, places on floors
/// and what runs on them. `None` when there are none, so nothing has to be copied.
pub fn without(document: &Document, kinds: &Kinds) -> Option<Document> {
    let gone = of(document, kinds);
    (!gone.is_empty()).then(|| {
        let mut out = document.clone();
        out.remove_devices(&gone);
        out
    })
}

#[cfg(test)]
mod tests {
    use nexmap_model::{DeviceType::*, FloorPlan, Point, PowerFeed, Spot, SpotThing, to_json};

    use super::*;
    use crate::testing::*;

    #[test]
    fn what_is_left_out_takes_its_cables_and_places_with_it() {
        let gear = [
            racked("s1", Switch, 1, 1),
            with_ports(device("c1", Camera), 1),
            device("c2", Camera),
            strip("p", PowerFeed::A, 4, 12),
            device("x1", Server),
            device("x2", Server),
            device("x3", Server),
        ];
        let mut doc = document([rack("r1", 12)], gear, [cable("k", ("c1", "c1-0"), ("s1", "s1-0"))]);
        doc.links.insert(link("l", "c1", "s1"));
        let plan = FloorPlan::new(None, 9., 9.);
        doc.spots.insert(Spot::new(plan.id.clone(), SpotThing::device("c2".into()), Point { x: 1., y: 1. }));
        doc.floor_plans.insert(plan);

        let all = among(doc.devices.iter());
        let all: Vec<_> = all.iter().map(|(kind, n)| (kind.as_str(), *n)).collect();
        assert_eq!(all, [("Camera", 2), ("Server", 3), ("Power strip", 1), ("Switch", 1)]);
        assert!(
            without(&doc, &Kinds::new()).is_none() && without(&doc, &["Printer".into()].into()).is_none()
        );
        let out = without(&doc, &[cameras().to_owned()].into()).unwrap();
        assert_eq!(out.devices.len(), 5);
        assert!(out.links.is_empty() && out.rack_cables.is_empty() && out.spots.is_empty());
        // Whole ones, as an id that was drawn at random can have these letters in it.
        let text = to_json(&out).unwrap();
        assert!(!text.contains("\"c1\"") && !text.contains("\"c1-0\""));
    }
}
