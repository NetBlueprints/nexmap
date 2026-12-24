use nexmap_model::DeviceType;

use super::*;
use crate::testing::{Design, port};

/// A switch port on a VLAN, linked to a camera's own port.
fn patched(vlan: Option<u16>, edit: impl FnOnce(&mut nexmap_model::Link)) -> Design {
    ends(vlan).link_with("SW1", "cam", |link| {
        link.source_iface_id = Some("Gi0/3".into());
        link.target_iface_id = Some("eth0".into());
        edit(link);
    })
}

fn ends(vlan: Option<u16>) -> Design {
    Design::new().device(DeviceType::Switch, "SW1", |d| d.interfaces = vec![port("Gi0/3", vlan)]).device(
        DeviceType::Camera,
        "cam",
        |d| d.interfaces = vec![port("eth0", None)],
    )
}

fn told(design: &Design) -> Vec<String> {
    port_vlans(&design.0, "cam").iter().map(ToString::to_string).collect()
}

#[test]
fn the_far_port_the_own_port_and_a_link_tag_all_count() {
    let mut design = patched(Some(10), |l| l.vlan = Some(" 30 ".into()));
    design.0.devices.update("cam", |d| d.interfaces[0].vlan = Some(20));
    assert_eq!(
        told(&design),
        ["SW1 Gi0/3 is on VLAN 10", "its port eth0 is on VLAN 20", "its link to SW1 is tagged VLAN 30"]
    );
}

#[test]
fn trunks_untagged_ports_and_lists_prove_nothing() {
    assert!(told(&patched(Some(10), |l| l.mode = Some(LinkMode::Trunk))).is_empty());
    assert!(told(&patched(None, |l| l.vlan = Some("10,20".into()))).is_empty());
    assert!(told(&patched(Some(0), |_| {})).is_empty());
    assert!(port_vlans(&patched(Some(10), |_| {}).0, "gone").is_empty());
}

#[test]
fn a_cable_counts_like_a_link_and_a_port_counts_once() {
    let cabled = ends(Some(10)).cable(("cam", "eth0"), ("SW1", "Gi0/3"));
    assert_eq!(told(&cabled), ["SW1 Gi0/3 is on VLAN 10"]);
    let both = patched(Some(10), |_| {}).cable(("SW1", "Gi0/3"), ("cam", "eth0"));
    assert_eq!(told(&both).len(), 1);
}

#[test]
fn only_whole_numbers_in_range_are_vlans() {
    assert_eq!(["1", " 4094 ", "020"].map(parse_vlan), [Some(1), Some(4094), Some(20)]);
    assert_eq!(["", "0", "4095", "+20", "10,20", "99999"].map(parse_vlan), [None; 6]);
}
