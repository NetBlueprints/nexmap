//! The backs of the gear in the library: supplies, management, card slots and the rest, as
//! typical of the kind. A new unit gets them as parts. What is in a design already stays as
//! it is.

use std::collections::HashSet;

use nexmap_model::{Device, DeviceType, Face, PartKind, PowerFeed};

use crate::{
    catalogue::Gear,
    gear::Side,
    layouts::{self, CONSOLE, ReadyPart, SERIAL, SLOT, UPS_OUTLETS, built_in, mgmt, psu, usb},
    parts,
};

/// Gives a new unit its parts. Its ports stay the first ones, in their order: the ready-made
/// racks count them.
pub(crate) fn compose(gear: &Gear, device: &mut Device) {
    use DeviceType::*;
    // What hangs on a side rail has one face, and what is thin or passive has no back to
    // speak of.
    if gear.rail || gear.cable_manager || matches!(device.device_type, PatchPanel) {
        return;
    }
    let compute = matches!(device.device_type, Server | Nas | Storage | VideoRecorder);
    if compute {
        // The network goes in at the back, where the cards are.
        device.interfaces.iter_mut().for_each(|p| p.side = Some(Face::Rear));
    }
    if !device.interfaces.is_empty() {
        parts::adopt(device);
    }
    for part in back(gear) {
        let is_bay = part.is_slot();
        // One for which there is no room is left out: small units have few.
        let Ok(id) = layouts::place(device, &part, Side::Rear) else { continue };
        if is_bay && let Some(own) = device.parts.iter_mut().find(|p| p.id == id) {
            own.empty = Some(true);
        }
    }
    // The point of a second supply is a second feed.
    if parts::supplies_of(device).len() > 1 {
        device.power_feed = Some(PowerFeed::Both);
    }
}

/// Puts a new unit on the feeds that a ready-made rack has it on, with a supply for each.
pub(crate) fn on_feeds(device: &mut Device, feed: Option<PowerFeed>) {
    if feed == Some(PowerFeed::Both) {
        parts::set_feeds(device, &PowerFeed::Both);
    } else {
        one_supply(device);
        device.power_feed = feed;
    }
}

/// Cords gear the way it is built, between two feeds: what has two supplies is on both, and
/// the rest takes turns. `turn` counts those.
pub(crate) fn as_built(device: &Device, turn: &mut usize) -> PowerFeed {
    let supplies = device.parts.iter().filter(|p| p.kind == PartKind::Supply && !p.is_empty()).count();
    if supplies > 1 {
        return PowerFeed::Both;
    }
    *turn += 1;
    if *turn % 2 == 1 { PowerFeed::A } else { PowerFeed::B }
}

/// Leaves a unit one supply, and a blank over each of the others: it has one cord.
fn one_supply(device: &mut Device) {
    let spare = device.parts.iter_mut().filter(|p| p.kind == PartKind::Supply && !p.is_empty()).skip(1);
    let mut gone = HashSet::new();
    for part in spare {
        part.empty = Some(true);
        gone.insert(part.id.clone());
    }
    device.interfaces.retain(|p| p.part_id.as_ref().is_none_or(|id| !gone.contains(id)));
}

/// The parts of a back. Supplies come last, and so stand at the right.
fn back(gear: &Gear) -> Vec<ReadyPart> {
    use DeviceType::*;
    let mut out = Vec::new();
    let supplies = |out: &mut Vec<ReadyPart>, count: usize| match count {
        0 => {}
        1 => out.push(built_in("C14 inlet")),
        // The large ones take more than a C14 may carry.
        n if gear.watts > 2000. => out.extend((0..n).map(|_| psu("C20 inlet", 0.))),
        n => out.extend((0..n).map(|_| psu("C14 inlet", 0.))),
    };
    match gear.device_type {
        Server if gear.look == Some("blade") => {
            out.extend([mgmt("Mgmt 1"), mgmt("Mgmt 2"), SLOT, SLOT]);
            supplies(&mut out, if gear.span > 6 { 6 } else { 4 });
        }
        Server if gear.watts < 100. => {
            out.extend([mgmt("Mgmt"), usb(2)]);
            supplies(&mut out, 1);
        }
        Server => {
            out.extend([mgmt("Mgmt"), usb(2), SLOT]);
            out.extend((1..gear.span.min(3)).map(|_| SLOT));
            supplies(
                &mut out,
                if gear.watts > 4000. {
                    6
                } else if gear.watts > 1800. {
                    4
                } else {
                    2
                },
            );
        }
        Storage | Nas => {
            out.push(mgmt("Mgmt"));
            if *gear.device_type == Nas {
                out.push(usb(2));
            }
            supplies(&mut out, if gear.watts > 100. { 2 } else { 1 });
        }
        // Batteries and shelves of supplies have no outlets that anybody cords gear to.
        Ups if gear.output_watts.is_some() => {
            out.push(built_in(if gear.span > 1 { "C20 inlet" } else { "C14 inlet" }));
            out.extend([UPS_OUTLETS, mgmt("Network"), usb(1), SERIAL]);
        }
        // One input for each feed.
        Ups if gear.look == Some("transfer") => {
            out.extend([built_in("C14 inlet"), built_in("C14 inlet")]);
        }
        Ups if gear.ports > 0 => supplies(&mut out, 1),
        Ups => {}
        Switch | Router | Firewall | LoadBalancer | WirelessController | SdwanEdge | WebFirewall
        | IntrusionDetection | AccessControl | OpticalMux | Olt | Dslam | PhoneSystem => {
            // The smallest are set up over their own ports.
            if gear.watts >= 40. {
                out.extend([mgmt("Mgmt"), CONSOLE]);
            }
            let count = match gear.watts {
                w if w <= 0. => 0,
                w if w > 3000. => 6,
                w if w > 1000. => 4,
                w if w >= 100. => 2,
                _ => 1,
            };
            supplies(&mut out, count);
        }
        _ if gear.watts > 0. => supplies(&mut out, if gear.watts >= 150. { 2 } else { 1 }),
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use nexmap_engine::{
        fit::{Connector, bare_connector},
        topology::Belongs,
    };

    use super::*;
    use crate::{
        catalogue::{GEAR, gear},
        faceplate::{Detail, face},
        parts::{arrange, supplies_of},
    };

    fn new(key: &str) -> Device {
        gear(key).unwrap().device("new", "layer".into())
    }

    #[test]
    fn a_new_server_has_supplies_a_slot_and_a_management_port_at_the_back() {
        let server = new("server-1u");
        let kinds: Vec<&PartKind> = server.parts.iter().map(|p| &p.kind).collect();
        assert_eq!(supplies_of(&server).len(), 2);
        for want in [PartKind::Management, PartKind::Usb, PartKind::NetworkCard] {
            assert!(kinds.contains(&&want), "{want:?} in {kinds:?}");
        }
        assert!(server.parts.iter().all(|p| p.side == Some(Face::Rear)), "all at the back: {kinds:?}");
        assert_eq!(server.interfaces[0].name, "nic0", "its own ports come first");
    }

    #[test]
    fn every_unit_keeps_its_ports_in_order_and_all_of_its_parts_have_a_place() {
        for gear in &GEAR {
            let device = gear.device("new", "layer".into());
            assert!(device.interfaces.len() >= gear.ports, "{}", gear.key);
            for (i, port) in device.interfaces.iter().take(gear.ports).enumerate() {
                assert_eq!(port.name, gear.port_name(i), "{}", gear.key);
            }
            for side in [Side::Front, Side::Rear].into_iter().filter(|_| !device.parts.is_empty()) {
                let set = arrange(&device, side);
                assert!(set.loose.is_empty(), "{} has loose ports on the {side}", gear.key);
                let drawn = face(&device, side, Detail::Full);
                let own = device.interfaces.iter().filter(|p| Side::of(p.side.as_ref()) == side).count();
                assert_eq!(drawn.ports.len(), own, "{} on the {side}", gear.key);
            }
            // Every inlet is at the back, and nothing passive has one.
            let inlets = device
                .interfaces
                .iter()
                .filter(|p| matches!(bare_connector(&device, p), Connector::Power(p) if p.flow != Some(nexmap_engine::fit::Flow::Outlet)));
            assert_eq!(inlets.clone().count(), supplies_of(&device).len(), "{}", gear.key);
            assert!(inlets.clone().all(|p| p.side == Some(Face::Rear)));
            if gear.watts > 0. {
                assert!(inlets.count() > 0, "{} draws power and has no inlet", gear.key);
            }
        }
    }

    #[test]
    fn a_new_unit_belongs_where_it_did_without_a_back() {
        for gear in &GEAR {
            let mut racked = gear.device("new", "layer".into());
            racked.rack_id = Some("r".into());
            let mut plain = racked.clone();
            plain.parts.clear();
            plain.interfaces.truncate(gear.ports);
            assert_eq!(Belongs::of(&racked), Belongs::of(&plain), "{}", gear.key);
        }
    }
}
