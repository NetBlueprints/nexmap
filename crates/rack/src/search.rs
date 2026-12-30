//! Finding gear in the racks, and what a cable goes to from there.

use nexmap_model::{Device, Document};

use crate::Fleet;

/// Devices that match a text by name, model, owner, tag, serial number, address, port or
/// VLAN, in the order you would walk past them: rack by rack, from the top down. Then those
/// in no rack, by name.
pub fn find<'a>(document: &'a Document, text: &str) -> Vec<&'a Device> {
    let wanted = text.trim().to_lowercase();
    if wanted.is_empty() {
        return Vec::new();
    }
    let fleet = Fleet::new(document);
    let mut out = Vec::new();
    for rack in fleet.racks() {
        let mut here: Vec<&Device> =
            fleet.gear_in(rack.id.as_str()).iter().copied().filter(|d| matches(d, &wanted)).collect();
        here.sort_by_key(|d| std::cmp::Reverse(d.ru));
        out.extend(here);
    }
    let mut outside: Vec<&Device> =
        document.devices.iter().filter(|d| !fleet.is_mounted(d) && matches(d, &wanted)).collect();
    outside.sort_by(|a, b| a.name.cmp(&b.name));
    out.extend(outside);
    out
}

fn matches(device: &Device, wanted: &str) -> bool {
    let has = |text: &str| text.to_lowercase().contains(wanted);
    let fields = [
        &device.vendor,
        &device.model,
        &device.role,
        &device.owner,
        &device.asset_tag,
        &device.serial,
        &device.location,
        &device.management_ip,
        &device.notes,
    ];
    has(&device.name)
        || has(device.device_type.as_str())
        || device.known_look().is_some_and(|look| has(look.label))
        || device.status.as_ref().is_some_and(|s| has(s.as_str()))
        || fields.into_iter().flatten().any(|f| has(f))
        || device.interfaces.iter().any(|p| {
            has(&p.name) || p.vlan.is_some_and(|v| has(&format!("vlan {v}")) || has(&format!("vlan{v}")))
        })
}

#[cfg(test)]
mod tests {
    use nexmap_model::DeviceType::*;

    use super::*;
    use crate::testing::*;

    #[test]
    fn matches_come_rack_by_rack_from_the_top() {
        let mut vlan = with_ports(racked("c", Router, 9, 1), 1);
        vlan.interfaces[0].vlan = Some(120);
        let owned = Device { owner: Some("Field Team".into()), ..racked("a", Switch, 1, 1) };
        let doc =
            document([rack("r1", 42)], [owned, racked("b", Switch, 5, 1), vlan, device("off", Switch)], []);
        let names = |text: &str| -> Vec<&str> { find(&doc, text).iter().map(|d| d.name.as_str()).collect() };
        assert_eq!(names("SWITCH"), ["b", "a", "off"]);
        assert_eq!(names("field"), ["a"]);
        assert_eq!((names("vlan 120"), names("VLAN120"), names("120")), (vec!["c"], vec!["c"], vec!["c"]));
        assert!(names("  ").is_empty());
    }
}
