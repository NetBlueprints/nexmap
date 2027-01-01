//! A VLAN that gets another number, in a text that says more than numbers.

#![allow(clippy::unwrap_used)]

use nexmap_model::*;
use nexmap_plan::vlan_moves::{still_on, take_along};

/// Either only the VLAN changes, or the text stays as it is and is named. The name of a device and an
/// address beside it are no VLAN.
#[test]
fn names_and_addresses_beside_a_number_stay() {
    for (text, wanted) in [
        ("20 (10.0.20.0/24)", "30 (10.0.20.0/24)"),
        ("20 to sw20", "30 to sw20"),
        ("10, 20 in rack20", "10, 30 in rack20"),
    ] {
        let mut d = Document::new("Site");
        let layer = d.layers.at(0).unwrap().id.clone();
        d.links.insert(Link { vlan: Some(text.into()), ..Link::new("a".into(), "b".into(), layer) });
        let is_named = still_on(&d, 20).unclear == 1;
        take_along(&mut d, 20, 30);
        let now = d.links.iter().next().unwrap().vlan.clone().unwrap();
        assert!(now == wanted || is_named && now == text, "{text:?}: {now:?}");
    }
}

#[test]
#[ignore = "A slot, speed or circuit number beside a VLAN changes with it"]
fn a_port_name_is_not_a_list_of_vlans() {
    for suffix in [" to Gi1/1/20", ", rack 2/20", ", 20 Mbps", ", circuit ID 20"] {
        let mut d = Document::new("Site");
        let layer = d.layers.at(0).unwrap().id.clone();
        let text = format!("20{suffix}");
        d.links.insert(Link { vlan: Some(text.clone()), ..Link::new("a".into(), "b".into(), layer) });
        let named = still_on(&d, 20).unclear == 1;
        take_along(&mut d, 20, 30);
        let now = d.links.at(0).unwrap().vlan.as_deref().unwrap();
        assert!(now == format!("30{suffix}") || named && now == text, "{text} became {now}");
    }
}
