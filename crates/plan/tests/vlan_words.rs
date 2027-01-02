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

#[test]
fn change_only_the_vlans_and_report_the_rest_on_the_same_link() {
    for (text, wanted, unclear) in [
        ("20 to Gi1/1/20", "30 to Gi1/1/20", true),
        ("20 (10.0.20.0/24)", "30 (10.0.20.0/24)", true),
        ("20, circuit ID 20; 20 ports", "30, circuit ID 20; 20 ports", true),
        ("20 m, 20 Mbps, 20 W, 20 devices", "20 m, 20 Mbps, 20 W, 20 devices", true),
        ("rack 2/20\n  VLANs 20; native 20", "rack 2/20\n  VLANs 30; native 30", true),
        ("vid 20; tagged 20\r\nuntagged 20, trunk 20", "vid 30; tagged 30\r\nuntagged 30, trunk 30", false),
        ("20-22, circuit 20", "21-22, 30, circuit 20", true),
        ("rack 20 and 20", "rack 20 and 20", true),
        ("VLAN ID 20, circuit ID 20", "VLAN ID 30, circuit ID 20", true),
    ] {
        let mut d = Document::new("Site");
        let layer = d.layers.at(0).unwrap().id.clone();
        d.links.insert(Link { vlan: Some(text.into()), ..Link::new("a".into(), "b".into(), layer) });
        let found = still_on(&d, 20);
        assert_eq!(found.can_go_along(), text != wanted, "{text}");
        assert_eq!(found.unclear, usize::from(unclear), "{text}");
        take_along(&mut d, 20, 30);
        assert_eq!(d.links.at(0).unwrap().vlan.as_deref(), Some(wanted), "{text}");
        assert_eq!(still_on(&d, 20).unclear, usize::from(unclear), "{text}");
    }
}

#[test]
#[ignore = "Renumbering the start of a word-ranged VLAN beside prose turns it into a backwards range and loses the rest"]
fn word_range_with_prose_does_not_become_backwards() {
    let mut bad = Vec::new();
    for (text, wanted) in [
        ("tagged 20 to 25", "tagged 21-25, 30"),
        ("VLANs 20 to 25, voice", "VLANs 21-25, 30, voice"),
        ("20 to 25 (voice)", "21-25, 30 (voice)"),
        ("VLAN 20 - 25, data", "VLAN 21-25, 30, data"),
    ] {
        let mut d = Document::new("Site");
        let layer = d.layers.at(0).unwrap().id.clone();
        d.links.insert(Link { vlan: Some(text.into()), ..Link::new("a".into(), "b".into(), layer) });
        take_along(&mut d, 20, 30);
        let now = d.links.at(0).unwrap().vlan.as_deref().unwrap();
        let parsed = nexmap_plan::colour::parse_vlan_list(now, &Default::default());
        if parsed != [21, 22, 23, 24, 25, 30].into_iter().collect() {
            bad.push(format!("{text:?} -> {now:?} (parsed {parsed:?}, wanted {wanted:?})"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
#[ignore = "Speeds after 'and' or numbers before singular units like GbE or rack change as VLANs"]
fn non_vlan_numbers_beside_and_or_singular_units_stay() {
    let mut bad = Vec::new();
    for (text, wanted) in [
        ("VLAN 10 and 20 Mbps", "VLAN 10 and 20 Mbps"),
        ("VLAN 10 and 20 W", "VLAN 10 and 20 W"),
        ("VLAN 10 and 20 ports", "VLAN 10 and 20 ports"),
        ("20 GbE, VLAN 10", "20 GbE, VLAN 10"),
        ("VLAN 10, 20 GbE", "VLAN 10, 20 GbE"),
        ("20 GigE, VLAN 10", "20 GigE, VLAN 10"),
        ("20 rack 2, VLAN 10", "20 rack 2, VLAN 10"),
        ("20 switch, VLAN 10", "20 switch, VLAN 10"),
        ("20 circuit, VLAN 10", "20 circuit, VLAN 10"),
        ("20 bay, VLAN 10", "20 bay, VLAN 10"),
    ] {
        let mut d = Document::new("Site");
        let layer = d.layers.at(0).unwrap().id.clone();
        d.links.insert(Link { vlan: Some(text.into()), ..Link::new("a".into(), "b".into(), layer) });
        take_along(&mut d, 20, 30);
        let now = d.links.at(0).unwrap().vlan.as_deref().unwrap();
        if now != wanted {
            bad.push(format!("{text:?} -> {now:?}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
#[ignore = "A defined VLAN inside a range of 16 or more stays behind without being named"]
fn known_vlan_in_wider_range_is_named() {
    let mut d = Document::new("Site");
    let layer = d.layers.at(0).unwrap().id.clone();
    d.vlans.insert(Vlan::new(20, "Voice"));
    d.links.insert(Link { vlan: Some("20-40".into()), ..Link::new("a".into(), "b".into(), layer) });
    let view = nexmap_plan::colour::colour_view(&d, nexmap_plan::colour::ColourBy::Vlan, None);
    assert!(view.groups.iter().any(|g| g.key == "vlan:20" && g.links == 1));
    let found = still_on(&d, 20);
    assert!(found.links > 0 || found.unclear > 0, "20-40 stayed behind without being named: {found:?}");
}
