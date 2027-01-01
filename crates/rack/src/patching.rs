//! Turning the links of the network diagram into patch cables.
//!
//! A link counts as patched only when a cable joins its two devices on the ports
//! it names. Each cable serves one link. A named port that another cable holds is
//! reported, never patched around.

use std::collections::{HashMap, HashSet, VecDeque};

use nexmap_engine::{
    LengthUnit,
    fit::{self, Connector, Misfit, connector, fits, fits_directly},
};
use nexmap_model::{Device, Document, Id, Interface, Link, PortRef, RackCable};

use crate::{
    Fleet,
    cabling::{DEFAULT_COLOUR, Lengths, is_service},
    gear::{is_power_port, plural},
    trace::compare_with_diagram,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub link: Id,
    pub a: PortRef,
    pub b: PortRef,
    /// "P-001", counting on from the highest number in use.
    pub label: String,
    pub length_ft: Option<f64>,
}

/// A port that a link names and another cable already holds.
#[derive(Clone, Debug, PartialEq)]
pub struct PortConflict {
    pub link: Id,
    pub port: PortRef,
    pub device_name: String,
    pub port_name: String,
    /// The label of the cable in the way, if it has one.
    pub held_by: Option<String>,
}

impl std::fmt::Display for PortConflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} port {} is already used by ", self.device_name, self.port_name)?;
        match &self.held_by {
            Some(label) => write!(f, "cable {label}."),
            None => f.write_str("another cable."),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PatchPlan {
    pub patches: Vec<Patch>,
    /// Links that have their cable.
    pub already_patched: usize,
    /// Links with an end that is not in a rack.
    pub not_racked: usize,
    /// Devices that ran out of ports, with the links they could not take.
    pub out_of_ports: Vec<(Id, usize)>,
    pub conflicts: Vec<PortConflict>,
    /// Links that name two ports no cable joins, and why.
    pub misfits: Vec<(Id, Misfit)>,
}

/// A link between racked devices and the ports it insists on.
struct Want<'a> {
    link: &'a Link,
    devices: [&'a Device; 2],
    ports: [Option<PortRef>; 2],
}

impl Want<'_> {
    /// Whether a cable joins the two on the named ports. An end that names none
    /// takes any.
    fn is_met_by(&self, cable: &RackCable) -> bool {
        let fits = |ends: [&PortRef; 2]| {
            (0..2).all(|i| {
                ends[i].device_id == self.devices[i].id && self.ports[i].as_ref().is_none_or(|p| p == ends[i])
            })
        };
        fits([&cable.a_end, &cable.b_end]) || fits([&cable.b_end, &cable.a_end])
    }

    fn pair(&self) -> (&Id, &Id) {
        let [a, b] = self.devices.map(|d| &d.id);
        (a.min(b), a.max(b))
    }
}

/// Works out a cable for every link between racked devices that has none.
pub fn plan_patches(document: &Document, unit: LengthUnit) -> PatchPlan {
    let fleet = Fleet::new(document);
    let lengths = Lengths::new(&fleet, unit);
    let mut plan = PatchPlan::default();

    // Who holds each port: a cable that is there, or an earlier one in the plan.
    let mut held: HashMap<PortRef, Option<String>> = HashMap::new();
    let mut open: HashMap<(&Id, &Id), VecDeque<&RackCable>> = HashMap::new();
    let mut highest = 0u64;
    for cable in document.rack_cables.iter() {
        held.insert(cable.a_end.clone(), cable.label.clone());
        held.insert(cable.b_end.clone(), cable.label.clone());
        let (a, b) = (&cable.a_end.device_id, &cable.b_end.device_id);
        open.entry((a.min(b), a.max(b))).or_default().push_back(cable);
        let number = cable.label.as_deref().and_then(|l| l.strip_prefix("P-")).and_then(|n| n.parse().ok());
        highest = highest.max(number.unwrap_or(0));
    }

    let moved: HashSet<Id> = compare_with_diagram(document).moved.into_iter().map(|(link, _)| link).collect();
    let mut wants = Vec::new();
    for link in document.links.iter().filter(|l| l.source_id != l.target_id) {
        // It has its cable, in other ports.
        if moved.contains(&link.id) {
            plan.already_patched += 1;
            continue;
        }
        let racked = |id: &Id| fleet.device(id).filter(|d| fleet.is_mounted(d));
        let (Some(a), Some(b)) = (racked(&link.source_id), racked(&link.target_id)) else {
            plan.not_racked += 1;
            continue;
        };
        // A stale port id names nothing.
        let named = |device: &Device, port: &Option<Id>| {
            let port = device.interface(port.as_ref()?.as_str())?;
            Some(PortRef { device_id: device.id.clone(), iface_id: port.id.clone() })
        };
        let ports = [named(a, &link.source_iface_id), named(b, &link.target_iface_id)];
        wants.push(Want { link, devices: [a, b], ports });
    }

    // Links that name the most ports claim their cable first, so one that would
    // take any cable cannot take the one they need.
    let mut patched = vec![false; wants.len()];
    for named in [2, 1, 0] {
        for (want, patched) in wants.iter().zip(&mut patched) {
            if want.ports.iter().flatten().count() != named {
                continue;
            }
            let Some(cables) = open.get_mut(&want.pair()) else { continue };
            if let Some(i) = cables.iter().position(|c| want.is_met_by(c)) {
                cables.remove(i);
                *patched = true;
                plan.already_patched += 1;
            }
        }
    }
    let todo: Vec<&Want> = wants.iter().zip(&patched).filter(|(_, p)| !**p).map(|(w, _)| w).collect();

    let reserved: HashSet<&PortRef> = todo.iter().flat_map(|w| w.ports.iter().flatten()).collect();
    // Ports only ever fill up, so each device's search carries on where it was.
    let mut next: HashMap<&Id, usize> = HashMap::new();
    let mut short: HashMap<&Id, usize> = HashMap::new();
    let mut short_order = Vec::new();
    for want in todo {
        let taken: Vec<usize> =
            (0..2).filter(|i| want.ports[*i].as_ref().is_some_and(|p| held.contains_key(p))).collect();
        if !taken.is_empty() {
            for i in taken {
                let Some(port) = &want.ports[i] else { continue };
                let device = want.devices[i];
                plan.conflicts.push(PortConflict {
                    link: want.link.id.clone(),
                    port: port.clone(),
                    device_name: device.name.clone(),
                    port_name: device
                        .interface(port.iface_id.as_str())
                        .map_or_else(String::new, |p| p.name.clone()),
                    held_by: held.get(port).cloned().flatten().filter(|l| !l.is_empty()),
                });
            }
            continue;
        }
        if let [Some(a), Some(b)] = &want.ports
            && let Err(misfit) = fit::check_ports(document, a, b)
        {
            plan.misfits.push((want.link.id.clone(), misfit));
            continue;
        }
        let takes = |at: &PortRef| {
            let device = want.devices.iter().find(|d| d.id == at.device_id);
            device.and_then(|d| Some(connector(d, d.interface(at.iface_id.as_str())?)))
        };
        // The first free port that a cable from `far` goes in.
        let mut pick = |i: usize, far: Option<Connector>| -> Option<PortRef> {
            if let Some(port) = &want.ports[i] {
                return Some(port.clone());
            }
            let device = want.devices[i];
            let from = next.entry(&device.id).or_default();
            let at = |port: &Interface| PortRef { device_id: device.id.clone(), iface_id: port.id.clone() };
            // A management port is for whoever picks it, unless there is no other.
            let is_data = |p: &Interface| !is_power_port(device, p) && !is_service(device, p);
            let any = !device.interfaces.iter().any(is_data);
            let is_free = |port: &Interface| {
                let at = at(port);
                (is_data(port) || any && !is_power_port(device, port))
                    && !held.contains_key(&at)
                    && !reserved.contains(&at)
            };
            while device.interfaces.get(*from).is_some_and(|port| !is_free(port)) {
                *from += 1;
            }
            let left = device.interfaces.get(*from..)?;
            let find = |fits: fn(Connector, Connector) -> bool| {
                let fitting = |port: &&Interface| {
                    far.is_none_or(|far| fits(connector(device, port), far)) && is_free(port)
                };
                left.iter().find(fitting).map(at)
            };
            // One that needs nothing in between, if there is one.
            find(fits_directly).or_else(|| find(fits))
        };
        let far = want.ports[1].as_ref().and_then(takes);
        let mut found = [pick(0, far), None];
        found[1] = pick(1, found[0].as_ref().and_then(takes));
        if let ([Some(_), None], None) = (&found, &want.ports[0]) {
            // The first free port here suits none there. Another may.
            if let Some(back) = pick(1, None) {
                found = [pick(0, takes(&back)), Some(back)];
            }
        }
        let (a, b) = match found {
            [Some(a), Some(b)] => (a, b),
            found => {
                for (device, port) in want.devices.iter().zip(&found) {
                    if port.is_none() {
                        let count = short.entry(&device.id).or_default();
                        if *count == 0 {
                            short_order.push(&device.id);
                        }
                        *count += 1;
                    }
                }
                continue;
            }
        };
        highest = highest.saturating_add(1);
        let label = format!("P-{highest:03}");
        held.insert(a.clone(), Some(label.clone()));
        held.insert(b.clone(), Some(label.clone()));
        let length_ft = lengths.between(&a, &b);
        plan.patches.push(Patch { link: want.link.id.clone(), a, b, label, length_ft });
    }
    plan.out_of_ports = short_order.into_iter().map(|id| (id.clone(), short[id])).collect();
    plan
}

impl PatchPlan {
    /// Adds the planned cables. Returns how many.
    pub fn apply(&self, document: &mut Document) -> usize {
        let before = document.rack_cables.len();
        document.rack_cables.extend(self.patches.iter().map(|p| RackCable {
            label: Some(p.label.clone()),
            length_ft: p.length_ft,
            estimated_ft: p.length_ft,
            ..RackCable::new(p.a.clone(), p.b.clone(), DEFAULT_COLOUR)
        }));
        document.rack_cables.len() - before
    }

    /// "Patched 3 links. 1 link names a port that is in use." and so on, where `patched` is
    /// how many cables were made.
    pub fn summary(&self, patched: usize) -> String {
        let mut out = match patched {
            0 if self.already_patched > 0 => "Every link that can be patched already is.".to_owned(),
            0 => "There is nothing to patch.".to_owned(),
            n => format!("Patched {}.", plural(n, "link")),
        };
        let conflicts: HashSet<&Id> = self.conflicts.iter().map(|c| &c.link).collect();
        if !conflicts.is_empty() {
            let name = if conflicts.len() == 1 { "names" } else { "name" };
            out += &format!(" {} {name} a port that is in use.", plural(conflicts.len(), "link"));
        }
        if !self.misfits.is_empty() {
            let name = if self.misfits.len() == 1 { "names" } else { "name" };
            out += &format!(" {} {name} ports that do not fit.", plural(self.misfits.len(), "link"));
        }
        if !self.out_of_ports.is_empty() {
            out += &format!(" {} ran out of ports.", plural(self.out_of_ports.len(), "device"));
        }
        if self.not_racked > 0 {
            let goes = if self.not_racked == 1 { "goes" } else { "go" };
            out += &format!(" {} {goes} to gear that is not in a rack.", plural(self.not_racked, "link"));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use nexmap_model::DeviceType::*;

    use nexmap_engine::LengthUnit::Feet;

    use super::*;
    use crate::testing::*;

    fn unit(id: &str, ru: i32, ports: usize) -> Device {
        with_ports(racked(id, Switch, ru, 1), ports)
    }
    fn named(link: Link, a: Option<&str>, b: Option<&str>) -> Link {
        Link { source_iface_id: a.map(Into::into), target_iface_id: b.map(Into::into), ..link }
    }
    fn labelled(cable: RackCable, label: &str) -> RackCable {
        RackCable { label: Some(label.into()), ..cable }
    }
    fn setup(devices: Vec<Device>, links: Vec<Link>, cables: Vec<RackCable>) -> Document {
        let mut doc = document([rack("r1", 42)], devices, cables);
        doc.links.extend(links);
        doc
    }
    fn pair(links: Vec<Link>, cables: Vec<RackCable>) -> PatchPlan {
        plan_patches(&setup(vec![unit("a", 1, 4), unit("b", 2, 4)], links, cables), Feet)
    }
    fn ports(plan: &PatchPlan) -> Vec<String> {
        plan.patches.iter().map(|p| format!("{} {} {}", p.a.iface_id, p.b.iface_id, p.label)).collect()
    }

    #[test]
    fn a_cable_is_planned_only_between_ports_it_fits() {
        let mut srv = unit("srv", 5, 3);
        srv.interfaces[0].name = "PSU-A".into();
        srv.interfaces[1].kind = Some("RJ45".into());
        srv.interfaces[2].kind = Some("SFP+".into());
        let mut far = unit("far", 7, 3);
        for (port, kind) in far.interfaces.iter_mut().zip(["RJ45", "LC", "LC"]) {
            port.kind = Some(kind.into());
        }
        let named = |id: &str, a: Option<&str>, b: Option<&str>| Link {
            source_iface_id: a.map(Into::into),
            target_iface_id: b.map(Into::into),
            ..link(id, "srv", "far")
        };
        let doc = setup(
            vec![srv, far],
            vec![
                named("bad", Some("srv-0"), Some("far-2")),
                named("fibre", None, Some("far-1")),
                named("any", None, None),
            ],
            vec![],
        );
        let plan = plan_patches(&doc, Feet);
        let ends = |link: &str| {
            let patch = plan.patches.iter().find(|p| p.link == link.into()).unwrap();
            (patch.a.iface_id.to_string(), patch.b.iface_id.to_string())
        };
        assert_eq!(ends("any"), ("srv-1".into(), "far-0".into()));
        assert_eq!(ends("fibre"), ("srv-2".into(), "far-1".into()));
        assert_eq!(plan.misfits.iter().map(|(link, _)| link.as_str()).collect::<Vec<_>>(), ["bad"]);
        assert!(plan.summary(0).contains("1 link names ports that do not fit."), "{}", plan.summary(0));
        let mut patched = doc.clone();
        plan.apply(&mut patched);
        assert!(crate::checks::cabling_findings(&patched).iter().all(|f| f.code != crate::checks::MISFIT));
    }

    #[test]
    fn each_link_gets_free_ports_a_number_and_a_length() {
        let plan = plan_patches(
            &setup(
                vec![unit("core", 20, 4), unit("acc", 10, 4)],
                vec![link("1", "core", "acc"), link("2", "core", "acc")],
                vec![],
            ),
            Feet,
        );
        assert_eq!(ports(&plan), ["core-0 acc-0 P-001", "core-1 acc-1 P-002"]);
        assert_eq!(plan.patches[0].length_ft, Some(5.));
    }

    #[test]
    fn a_named_port_is_used_and_kept_clear_of_the_rest() {
        let links = vec![link("1", "a", "b"), named(link("2", "a", "b"), Some("a-0"), Some("b-3"))];
        assert_eq!(ports(&pair(links, vec![])), ["a-1 b-0 P-001", "a-0 b-3 P-002"]);
        let stale = vec![named(link("1", "a", "b"), Some("gone"), None)];
        assert_eq!(ports(&pair(stale, vec![])), ["a-0 b-0 P-001"]);
    }

    #[test]
    fn links_already_cabled_are_counted_and_numbers_carry_on() {
        let there = || vec![labelled(cable("c", ("a", "a-0"), ("b", "b-0")), "P-007")];
        let plan = pair(vec![link("1", "a", "b"), link("2", "b", "a")], there());
        assert_eq!((plan.already_patched, ports(&plan)), (1, vec!["b-1 a-1 P-008".into()]));
        assert!(pair(vec![link("1", "a", "b")], there()).patches.is_empty());
        let huge = vec![labelled(cable("c", ("a", "a-0"), ("b", "b-0")), "P-18446744073709551615")];
        pair(vec![link("1", "a", "b"), link("2", "a", "b")], huge);
    }

    #[test]
    fn a_link_whose_cable_is_in_other_ports_gets_no_second_one() {
        let link = named(link("1", "a", "b"), Some("a-1"), Some("b-1"));
        let plan = pair(vec![link], vec![cable("c", ("a", "a-0"), ("b", "b-0"))]);
        assert_eq!((plan.already_patched, ports(&plan)), (1, vec![]), "its ports are settled instead");
    }

    #[test]
    fn a_cable_serves_a_link_in_either_direction_or_by_its_one_named_end() {
        let cables = vec![cable("1", ("b", "b-2"), ("a", "a-2")), cable("2", ("a", "a-3"), ("b", "b-0"))];
        let links = vec![
            named(link("1", "a", "b"), Some("a-2"), Some("b-2")),
            named(link("2", "b", "a"), None, Some("a-3")),
        ];
        let plan = pair(links, cables);
        assert_eq!((plan.already_patched, plan.patches.len(), plan.conflicts.len()), (2, 0, 0));
    }

    #[test]
    fn a_link_that_takes_any_cable_cannot_take_the_one_another_names() {
        let links = vec![link("1", "a", "b"), named(link("2", "a", "b"), Some("a-1"), Some("b-1"))];
        let plan = pair(links, vec![labelled(cable("c", ("a", "a-1"), ("b", "b-1")), "P-001")]);
        assert_eq!((plan.already_patched, plan.conflicts.len()), (1, 0));
        assert_eq!(ports(&plan), ["a-0 b-0 P-002"]);
    }

    #[test]
    fn a_named_port_in_use_is_reported_and_not_patched_around() {
        let devices = vec![unit("a", 1, 4), unit("b", 2, 4), unit("c", 3, 4)];
        let elsewhere = labelled(cable("x", ("a", "a-1"), ("c", "c-0")), "P-004");
        let l = named(link("1", "a", "b"), Some("a-1"), Some("b-1"));
        let plan = plan_patches(&setup(devices, vec![l], vec![elsewhere]), Feet);
        assert!(plan.patches.is_empty());
        assert_eq!(plan.conflicts[0].to_string(), "a port a-1 is already used by cable P-004.");

        let twice = vec![
            named(link("1", "a", "b"), Some("a-0"), None),
            named(link("2", "a", "b"), Some("a-0"), None),
        ];
        let plan = pair(twice, vec![]);
        assert_eq!((plan.patches.len(), plan.conflicts[0].held_by.as_deref()), (1, Some("P-001")));
        assert_eq!(plan.summary(1), "Patched 1 link. 1 link names a port that is in use.");
    }

    #[test]
    fn patching_twice_adds_nothing_the_second_time() {
        let mut doc = setup(
            vec![unit("a", 1, 4), unit("b", 2, 4)],
            vec![
                link("1", "a", "b"),
                named(link("2", "a", "b"), Some("a-2"), Some("b-2")),
                named(link("3", "b", "a"), Some("b-3"), None),
                link("4", "a", "b"),
            ],
            vec![],
        );
        assert_eq!(plan_patches(&doc, Feet).apply(&mut doc), 4);
        let again = plan_patches(&doc, Feet);
        assert_eq!((again.patches.len(), again.already_patched, again.conflicts.len()), (0, 4, 0));
    }

    #[test]
    fn links_outside_a_rack_stay_logical_and_full_devices_are_named() {
        let devices = vec![unit("a", 1, 1), unit("b", 2, 4), unit("c", 3, 4), device("cloud", Cloud)];
        let links = vec![
            link("1", "a", "b"),
            link("2", "a", "c"),
            link("3", "a", "cloud"),
            link("4", "a", "a"),
            link("5", "a", "ghost"),
        ];
        let plan = plan_patches(&setup(devices, links, vec![]), Feet);
        assert_eq!((plan.patches.len(), plan.not_racked), (1, 2));
        assert_eq!(plan.out_of_ports, [("a".into(), 1)]);
    }
}
