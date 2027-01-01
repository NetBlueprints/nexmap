//! Puts other gear in the place of a device that is there: a switch with PoE for one without,
//! say. Everything that is about the place stays, with the cables, the links and what is
//! written down for their ports, and only what the gear itself is changes.

use std::collections::{HashMap, HashSet};

use nexmap_engine::fit::{Connector, bare_connector};
use nexmap_model::{Device, DeviceType, Document, Id, Interface, PartKind};

use crate::{
    catalogue::{GEAR, Gear},
    gear::plural,
    parts,
    placement::{Fixing, PlaceError, Slot, place},
};

/// What a change of gear does, and what it cannot keep.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Replaced {
    /// Ports in use that go on under another name: what they were called, and are now.
    pub renamed: Vec<(String, String)>,
    /// Cables that have no port to go to, by their label or their ends. They are taken out.
    pub cables: Vec<String>,
    /// Ports of links without a like on the new gear. The links stay, and name no port there.
    pub links: Vec<String>,
    /// Ports that had a VLAN, an address or a note, and have no like either.
    pub words: Vec<String>,
}

impl Replaced {
    /// Whether everything that was there has a place.
    pub fn is_whole(&self) -> bool {
        self.cables.is_empty() && self.links.is_empty() && self.words.is_empty()
    }

    fn lost(&self) -> usize {
        self.cables.len() + self.links.len() + self.words.len()
    }

    /// What does not fit, a sentence for each kind of it.
    pub fn what_is_lost(&self) -> Vec<String> {
        let some = |all: &[String]| match all.len() {
            0..=6 => all.join(", "),
            n => format!("{} and {} more", all[..5].join(", "), n - 5),
        };
        let one = |all: &[String]| all.len() == 1;
        let mut out = Vec::new();
        if !self.cables.is_empty() {
            let (has, goes) = if one(&self.cables) { ("has", "is") } else { ("have", "are") };
            out.push(format!(
                "{} {has} no port that fits and {goes} taken out: {}.",
                plural(self.cables.len(), "cable"),
                some(&self.cables)
            ));
        }
        if !self.links.is_empty() {
            let keeps = if one(&self.links) { "link stays and names" } else { "links stay and name" };
            out.push(format!("{} {keeps} no port here any more: {}.", self.links.len(), some(&self.links)));
        }
        if !self.words.is_empty() {
            let (port, goes) = if one(&self.words) {
                ("Port", "has no like, and its")
            } else {
                ("Ports", "have no like, and their")
            };
            out.push(format!("{port} {} {goes} VLAN, address or note goes.", some(&self.words)));
        }
        out
    }
}

/// What can go in the place of a device: gear of its kind, and for a switch those that give power
/// over the cable first where `powers`.
pub fn choices(device: &Device, powers: bool) -> Vec<&'static Gear> {
    let same = |gear: &&Gear| {
        *gear.device_type == device.device_type
            && gear.rail == (Slot::of(device).fixing == Fixing::Rail)
            && gear.cable_manager == crate::gear::is_cable_manager(device)
    };
    let mut all: Vec<_> = GEAR.iter().filter(same).collect();
    all.sort_by_key(|gear| powers && !gives_poe(gear));
    all
}

/// Whether the ports of this gear say that they give power.
pub fn gives_poe(gear: &Gear) -> bool {
    let made = gear.device("", Id::from(""));
    *gear.device_type == DeviceType::Switch
        && made.interfaces.iter().any(|p| crate::moves::gives_power(&made, p) == Some(true))
}

/// The one of these that keeps the most of what is there, and is the smallest that does.
pub fn nearest(document: &Document, device: &Id, all: &[&'static Gear]) -> Option<&'static Gear> {
    let tried = all.iter().filter_map(|gear| {
        let done = replace(&mut document.clone(), device, gear).ok()?;
        Some((done.lost(), gear.ports, *gear))
    });
    tried.min_by_key(|(lost, ports, _)| (*lost, *ports)).map(|(.., gear)| gear)
}

/// Whether what is plugged into the one goes into the other just as well.
fn is_like(old: Connector, new: Connector) -> bool {
    use Connector::*;
    match (old, new) {
        (Unknown, _) => !matches!(new, Power(_)),
        (Rj45 | Network { fast: false }, Rj45 | Network { fast: false }) => true,
        (Network { fast: true }, Network { .. } | Cage(_)) => true,
        (Cage(a), Cage(b)) => a.fc == b.fc && a.size.is_none_or(|a| b.size.is_none_or(|b| b >= a)),
        (Cage(_), Network { fast: true }) => true,
        (WideCage(a), WideCage(b)) => a.is_none_or(|a| b.is_none_or(|b| b >= a)),
        (Power(a), Power(b)) => a.flow == b.flow && (a.size == b.size || a.size.is_none()),
        (a, b) => a == b,
    }
}

fn says_something(port: &Interface) -> bool {
    let has = |text: &Option<String>| text.as_deref().is_some_and(|t| !t.trim().is_empty());
    port.vlan.is_some() || !port.tagged_vlans.is_empty() || has(&port.ip) || has(&port.notes)
}

/// Takes `gear` for the device `id`. Its name, its place, its status and what hangs on its ports stay.
/// The make, the model and the numbers of the one that goes do not: they are not true any more.
///
/// Changes nothing when it does not go in where the old one is.
pub fn replace(document: &mut Document, id: &Id, gear: &Gear) -> Result<Replaced, PlaceError> {
    let old = document.devices.get(id.as_str()).ok_or(PlaceError::NoDevice)?.clone();
    let fresh = gear.device(old.name.clone(), old.layer_id.clone());
    let mut out = Replaced::default();

    // Which of the new ports each old one becomes.
    let holes: Vec<Connector> = fresh.interfaces.iter().map(|p| bare_connector(&fresh, p)).collect();
    let on = |port: &Interface| {
        document
            .rack_cables
            .iter()
            .any(|c| [&c.a_end, &c.b_end].iter().any(|e| e.device_id == *id && e.iface_id == port.id))
    };
    let linked = |port: &Interface| {
        document.links.iter().any(|l| {
            l.source_id == *id && l.source_iface_id.as_ref() == Some(&port.id)
                || l.target_id == *id && l.target_iface_id.as_ref() == Some(&port.id)
        })
    };
    let outlets: HashSet<&Id> = document
        .plugs
        .iter()
        .filter(|p| p.into_id.as_ref() == Some(id))
        .filter_map(|p| p.outlet_id.as_ref())
        .collect();
    let is_kept = |p: &Interface| on(p) || linked(p) || outlets.contains(&p.id) || says_something(p);
    let mut becomes: HashMap<usize, usize> = HashMap::new();
    let mut taken: HashSet<usize> = HashSet::new();
    let like = |old_port: &Interface, n: usize| is_like(bare_connector(&old, old_port), holes[n]);
    for (o, port) in old.interfaces.iter().enumerate() {
        let same = |p: &Interface| p.name.trim().eq_ignore_ascii_case(port.name.trim());
        let found = (0..holes.len()).find(|n| !taken.contains(n) && same(&fresh.interfaces[*n]));
        if let Some(n) = found.filter(|n| like(port, *n)) {
            taken.insert(n);
            becomes.insert(o, n);
        }
    }
    let first = taken.len();
    for (o, port) in old.interfaces.iter().enumerate() {
        if becomes.contains_key(&o) || !is_kept(port) {
            continue;
        }
        let side = crate::parts::own_side(&old, port);
        let fits = |n: &usize| {
            !taken.contains(n) && like(port, *n) && parts::own_side(&fresh, &fresh.interfaces[*n]) == side
        };
        // At the same place in the row where no name was the same, and otherwise the next that is free.
        let at_its_place = Some(o).filter(|n| first == 0 && *n < holes.len() && fits(n));
        let any = || (0..holes.len()).find(|n| !taken.contains(n) && like(port, *n));
        if let Some(n) = at_its_place.or_else(|| (0..holes.len()).find(fits)).or_else(any) {
            taken.insert(n);
            becomes.insert(o, n);
            out.renamed.push((port.name.clone(), fresh.interfaces[n].name.clone()));
        }
    }

    // What has nowhere to go.
    let gone: Vec<&Interface> =
        old.interfaces.iter().enumerate().filter(|(o, _)| !becomes.contains_key(o)).map(|(_, p)| p).collect();
    for cable in document.rack_cables.iter() {
        let ends = [&cable.a_end, &cable.b_end];
        let own =
            ends.iter().find(|e| e.device_id == *id).and_then(|e| gone.iter().find(|p| p.id == e.iface_id));
        if let Some(port) = own {
            let far = ends
                .iter()
                .find(|e| e.device_id != *id)
                .and_then(|e| document.devices.get(e.device_id.as_str()));
            let label = cable.label.as_deref().map(str::trim).filter(|l| !l.is_empty());
            out.cables.push(match (label, far) {
                (Some(label), _) => label.to_owned(),
                (None, Some(far)) => format!("{} to {}", port.name, far.name),
                (None, None) => port.name.clone(),
            });
        }
    }
    for port in &gone {
        if linked(port) {
            out.links.push(port.name.clone());
        }
        if says_something(port) {
            out.words.push(port.name.clone());
        }
    }

    // The new gear, with all that was said of the place.
    let supplies = |d: &Device| -> Vec<Id> {
        d.parts.iter().filter(|p| p.kind == PartKind::Supply && !p.is_empty()).map(|p| p.id.clone()).collect()
    };
    let (had, has) = (supplies(&old), supplies(&fresh));
    let mut next = Device {
        look: fresh.look.clone(),
        vendor: None,
        model: None,
        serial: None,
        asset_tag: None,
        warranty_expiry: None,
        price_usd: None,
        ru_span: fresh.ru_span.or(old.ru_span),
        watts: fresh.watts,
        weight_kg: fresh.weight_kg,
        depth_mm: fresh.depth_mm,
        rated_watts: fresh.rated_watts,
        rated_amps: None,
        battery_wh: None,
        rack_accessory: fresh.rack_accessory.clone(),
        parts: fresh.parts.clone(),
        redundancy: fresh.redundancy.clone(),
        interfaces: fresh.interfaces.clone(),
        ..old.clone()
    };
    if has.len() != had.len() {
        next.power_feed = if has.len() > 1 { fresh.power_feed.clone() } else { old.power_feed.clone() };
    }
    let mut ids: HashMap<Id, Id> = HashMap::new();
    for (o, n) in &becomes {
        let (before, port) = (&old.interfaces[*o], &mut next.interfaces[*n]);
        ids.insert(std::mem::replace(&mut port.id, before.id.clone()), before.id.clone());
        (port.vlan, port.tagged_vlans) = (before.vlan, before.tagged_vlans.clone());
        (port.ip, port.notes) = (before.ip.clone(), before.notes.clone());
        port.module = before.module.clone();
        port.other = before.other.clone();
    }
    for port in &mut next.interfaces {
        if let Some(to) = port.through_to.as_ref().and_then(|to| ids.get(to)) {
            port.through_to = Some(to.clone());
        }
    }

    // It goes in where the old one is, or not at all.
    let mut after = document.clone();
    let (slot, names) = (Slot::of(&next), becomes);
    let all_gone: HashSet<Id> = gone.iter().map(|p| p.id.clone()).collect();
    parts::remove_ports(&mut after, id, &all_gone);
    after.devices.insert(next.clone());
    if let Some(rack) =
        old.rack_id.as_ref().filter(|r| old.ru.is_some() && document.racks.contains(r.as_str()))
    {
        place(&mut after, id.as_str(), rack.as_str(), &slot)?;
    }
    let named: HashMap<&Id, &str> =
        names.iter().map(|(o, n)| (&old.interfaces[*o].id, next.interfaces[*n].name.as_str())).collect();
    for link in document.links.iter().filter(|l| l.touches(id)) {
        after.links.update(link.id.as_str(), |l| {
            if l.source_id == *id
                && let Some(name) = l.source_iface_id.as_ref().and_then(|i| named.get(i))
            {
                l.source_interface = Some((*name).to_owned());
            }
            if l.target_id == *id
                && let Some(name) = l.target_iface_id.as_ref().and_then(|i| named.get(i))
            {
                l.target_interface = Some((*name).to_owned());
            }
        });
    }
    for plug in document.plugs.iter() {
        after.plugs.update(plug.id.as_str(), |p| {
            if p.device_id == *id {
                let at = p.supply_id.take().and_then(|s| had.iter().position(|h| *h == s));
                p.supply_id = at.and_then(|at| has.get(at)).cloned();
            }
            if p.into_id.as_ref() == Some(id) {
                p.outlet_id.take_if(|o| all_gone.contains(o));
            }
        });
    }
    *document = after;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use DeviceType::*;
    use nexmap_model::{Lifecycle, Plug, RackCable};

    use super::*;
    use crate::{catalogue::gear, poe, testing::*};

    /// A switch of the library with phones on its first ports and a server on an uplink.
    fn office(key: &str, phones: usize) -> Document {
        let made = gear(key).unwrap().device("SW-1", "l".into());
        let mut switch = Device {
            id: "sw".into(),
            rack_id: Some("r1".into()),
            ru: Some(5),
            vendor: Some("Example".into()),
            model: Some("Old 24".into()),
            status: Some(Lifecycle::Planned),
            notes: Some("Front door key needed".into()),
            ..made
        };
        for (i, port) in switch.interfaces.iter_mut().enumerate() {
            port.id = format!("sw-{i}").into();
        }
        switch.interfaces[0].vlan = Some(20);
        switch.interfaces[1].notes = Some("Reception".into());
        let gear: Vec<Device> =
            (0..phones).map(|i| with_ports(device(&format!("p{i}"), IpPhone), 1)).collect();
        let cables: Vec<RackCable> = (0..phones)
            .map(|i| {
                cable(&format!("c{i}"), ("sw", &format!("sw-{i}")), (&format!("p{i}"), &format!("p{i}-0")))
            })
            .collect();
        let mut d = document([rack("r1", 12)], std::iter::once(switch).chain(gear), cables);
        d.links.insert(nexmap_model::Link {
            source_iface_id: Some("sw-0".into()),
            source_interface: Some("Gi1/0/1".into()),
            ..link("l0", "sw", "p0")
        });
        d
    }

    #[test]
    fn another_switch_keeps_all_that_is_about_the_place() {
        let before = office("sw-24", 8);
        assert!(!poe::unfed(&before).is_empty());
        let mut d = before.clone();
        let all = choices(&before.devices.get("sw").unwrap().clone(), true);
        assert!(gives_poe(all[0]) && !gives_poe(all.last().unwrap()));
        let giving: Vec<_> = all.iter().filter(|g| gives_poe(g)).copied().collect();
        let gear = nearest(&d, &"sw".into(), &giving).unwrap();
        assert_eq!(gear.key, "sw-24-up");
        let done = replace(&mut d, &"sw".into(), gear).unwrap();
        assert!(done.is_whole() && done.renamed.is_empty(), "{done:?}");
        assert!(poe::unfed(&d).is_empty());
        let (old, new) = (before.devices.get("sw").unwrap(), d.devices.get("sw").unwrap());
        assert_eq!((&new.name, new.ru, &new.rack_id), (&old.name, old.ru, &old.rack_id));
        assert_eq!((&new.status, &new.notes), (&old.status, &old.notes));
        // Of the one that went, and not of this one.
        assert_eq!((&new.vendor, &new.model), (&None, &None));
        assert_eq!(new.interfaces[0].vlan, Some(20));
        assert_eq!(new.interfaces[1].notes.as_deref(), Some("Reception"));
        assert_eq!((&d.rack_cables, &d.links), (&before.rack_cables, &before.links));
        assert_eq!(new.watts, Some(110.));
    }

    #[test]
    fn what_does_not_fit_is_named_and_only_that_goes() {
        let mut d = office("sw-24", 12);
        let small = gear("sw-8").unwrap();
        let done = replace(&mut d, &"sw".into(), small).unwrap();
        let (fit, all) = (small.ports, 12);
        assert_eq!((done.cables.len(), d.rack_cables.len()), (all - fit, fit), "{done:?}");
        assert!(!done.is_whole());
        let words = done.what_is_lost().join(" ");
        assert!(words.contains("no port that fits") && words.contains("p11"), "{words}");
    }

    #[test]
    fn ports_of_another_name_go_on_in_their_order() {
        let mut d = office("sw-24", 3);
        d.devices.update("sw", |s| {
            s.interfaces.iter_mut().enumerate().for_each(|(i, p)| p.name = (i + 1).to_string())
        });
        let done = replace(&mut d, &"sw".into(), gear("sw-24-up").unwrap()).unwrap();
        assert!(done.is_whole());
        assert_eq!(done.renamed[2], ("3".to_owned(), "Gi1/0/3".to_owned()));
        assert_eq!(d.links.get("l0").unwrap().source_interface.as_deref(), Some("Gi1/0/1"));
        assert_eq!(d.devices.get("sw").unwrap().interface("sw-2").unwrap().name, "Gi1/0/3");
    }

    #[test]
    fn where_it_does_not_go_in_nothing_changes() {
        let mut d = office("sw-24", 2);
        d.devices.insert(racked("top", Server, 6, 1));
        let tall = GEAR.iter().find(|g| *g.device_type == Switch && g.span > 1).unwrap();
        let before = d.clone();
        assert!(replace(&mut d, &"sw".into(), tall).is_err());
        assert_eq!(d, before);
    }

    /// Whatever goes in the place of whatever, no cable hangs in the air and none is lost in silence.
    #[test]
    fn nothing_is_lost_without_a_word() {
        let mut dice = Dice(20_270_102);
        let all: Vec<&Gear> = GEAR.iter().filter(|g| !g.rail && g.ports > 0).collect();
        let mut done = 0;
        for _ in 0..400 {
            let (a, b) = (all[dice.below(all.len())], all[dice.below(all.len())]);
            let mut d = office("sw-24", 0);
            let mut own = Device { id: "x".into(), ..a.device("X", "l".into()) };
            (own.rack_id, own.ru) = (Some("r1".into()), Some(7));
            let far = with_ports(device("far", Server), own.interfaces.len());
            for (i, port) in own.interfaces.iter().enumerate().filter(|_| dice.one_in(2)) {
                let ends = (("x", port.id.as_str()), ("far", format!("far-{i}")));
                d.rack_cables.insert(cable(&format!("x{i}"), ends.0, (ends.1.0, &ends.1.1)));
            }
            d.devices.extend([own, far]);
            d.plugs.insert(Plug::new("x".into(), None));
            let before = d.clone();
            let Ok(what) = replace(&mut d, &"x".into(), b) else {
                assert_eq!(d, before);
                continue;
            };
            done += 1;
            assert_eq!(
                d.rack_cables.len() + what.cables.len(),
                before.rack_cables.len(),
                "{} {}",
                a.key,
                b.key
            );
            let new = d.devices.get("x").unwrap();
            let ids: HashSet<_> = new.interfaces.iter().map(|p| &p.id).collect();
            assert_eq!(ids.len(), new.interfaces.len());
            let on = |c: &RackCable| {
                [&c.a_end, &c.b_end].iter().all(|e| e.device_id.as_str() != "x" || ids.contains(&e.iface_id))
            };
            assert!(d.rack_cables.iter().all(on));
            assert_eq!(new.interfaces.len(), b.ports.max(new.interfaces.len()));
        }
        assert!(done > 200, "{done}");
    }
}
