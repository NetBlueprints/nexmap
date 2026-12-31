//! Finding gear and cables in the racks, and what a cable goes to from there.

use std::collections::{HashMap, HashSet};

use nexmap_model::{Device, Document, Id, RackCable};

use crate::Fleet;

/// What a text is found in: a device, or a port of it by its note or its cable.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub device: Id,
    /// The cable to look at, where it is that and not the whole device.
    pub cable: Option<Id>,
}

/// What matches a text: devices by name, model, owner, tag, serial number, address, port or VLAN, then
/// their ports by the note, and the cables in them by label and note. In the order you would walk past
/// them: rack by rack, from the top down. Then what is in no rack, by name.
pub fn find(document: &Document, text: &str) -> Vec<Found> {
    let wanted = text.trim().to_lowercase();
    if wanted.is_empty() {
        return Vec::new();
    }
    let fleet = Fleet::new(document);
    let mut all: Vec<&Device> = Vec::new();
    for rack in fleet.racks() {
        let mut here = fleet.gear_in(rack.id.as_str()).to_vec();
        here.sort_by_key(|d| std::cmp::Reverse(d.ru));
        all.extend(here);
    }
    let mut outside: Vec<&Device> = document.devices.iter().filter(|d| !fleet.is_mounted(d)).collect();
    outside.sort_by(|a, b| a.name.cmp(&b.name));
    all.extend(outside);

    let mut in_port: HashMap<(&str, &str), &RackCable> = HashMap::new();
    for cable in document.rack_cables.iter() {
        for end in [&cable.a_end, &cable.b_end] {
            in_port.insert((end.device_id.as_str(), end.iface_id.as_str()), cable);
        }
    }
    let has = |text: &Option<String>| text.as_deref().is_some_and(|t| t.to_lowercase().contains(&wanted));
    let (mut out, mut seen) = (Vec::new(), HashSet::new());
    for device in all {
        let found = |cable: Option<&RackCable>| Found {
            device: device.id.clone(),
            cable: cable.map(|c| c.id.clone()),
        };
        let itself = matches(device, &wanted);
        if itself {
            out.push(found(None));
        }
        for port in &device.interfaces {
            let cable = in_port.get(&(device.id.as_str(), port.id.as_str())).copied();
            let noted = has(&port.notes);
            match cable {
                // A cable is met at both of its ends, and is one thing.
                Some(cable) if noted || has(&cable.label) || has(&cable.notes) => {
                    if seen.insert(&cable.id) {
                        out.push(found(Some(cable)));
                    }
                }
                None if noted && !itself && out.last().is_none_or(|f: &Found| f.device != device.id) => {
                    out.push(found(None));
                }
                _ => {}
            }
        }
    }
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
        let names =
            |text: &str| -> Vec<String> { find(&doc, text).iter().map(|f| f.device.to_string()).collect() };
        assert_eq!(names("SWITCH"), ["b", "a", "off"]);
        assert_eq!(names("field"), ["a"]);
        assert_eq!(
            (names("vlan 120"), names("VLAN120"), names("120")),
            (vec!["c".into()], vec!["c".into()], vec!["c".into()])
        );
        assert!(names("  ").is_empty());
    }

    #[test]
    fn the_till_is_found_by_the_note_of_its_port() {
        let mut switch = with_ports(racked("sw", Switch, 21, 1), 3);
        for (i, note) in ["Till 1", "Till 2", "Till 3, not plugged in"].iter().enumerate() {
            switch.interfaces[i].notes = Some((*note).into());
        }
        let desk = with_ports(device("pc", EndUser), 2);
        let mut cables =
            [cable("c1", ("pc", "pc-0"), ("sw", "sw-0")), cable("c2", ("pc", "pc-1"), ("sw", "sw-1"))];
        (cables[0].label, cables[1].notes) = (Some("P-06".into()), Some("Behind the ceiling".into()));
        let doc = document([rack("r1", 42)], [switch, desk], cables);
        let found = |text: &str| -> Vec<(String, Option<String>)> {
            find(&doc, text)
                .iter()
                .map(|f| (f.device.to_string(), f.cable.as_ref().map(Id::to_string)))
                .collect()
        };
        assert_eq!(found("till 2"), [("sw".into(), Some("c2".into()))]);
        assert_eq!(found("till").len(), 2, "each cable, and the port beside them is on the same switch");
        assert_eq!(found("till 3"), [("sw".into(), None)]);
        assert_eq!(found("p-06"), [("sw".into(), Some("c1".into()))], "once, from the rack");
        assert_eq!(found("ceiling"), [("sw".into(), Some("c2".into()))]);
    }
}
