//! Joining several devices at once: into one network, to one hub, or to the
//! internet. Which devices are the hub or the way out is never guessed.

use std::collections::{HashMap, HashSet};

use nexmap_model::{Device, DeviceType, Document, Id, Link, Rect};

use crate::naming::new_name;

/// Which device should be in the middle, or face the internet, is not clear.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum WiringError {
    #[error("Select two or more devices to join.")]
    TooFew,
    #[error("Select up to {MOST_WOVEN} devices at a time.")]
    TooMany,
    #[error(
        "None of these can be the hub. Select one switch, router, firewall, load balancer or wireless controller with them."
    )]
    NoHub,
    #[error("More than one of these could be the hub. Select only one, and the devices to join to it.")]
    SeveralHubs,
    #[error("These are joined already.")]
    Joined,
    #[error("There is no router or firewall to connect to the internet. Add one, or select it.")]
    NoEdge,
    #[error("More than one router or firewall could face the internet. Select the one that does.")]
    SeveralEdges,
    #[error("The way out is connected to the internet already.")]
    Online,
}

/// Comparing every pair past this many would hold up the drawing.
pub const MOST_WOVEN: usize = 1500;

fn chosen<'a>(doc: &'a Document, ids: &HashSet<Id>) -> Vec<&'a Device> {
    doc.devices.iter().filter(|d| ids.contains(&d.id)).collect()
}

fn joined(doc: &Document) -> HashSet<(&Id, &Id)> {
    doc.links.iter().map(|l| ordered(&l.source_id, &l.target_id)).collect()
}

fn ordered<'a>(a: &'a Id, b: &'a Id) -> (&'a Id, &'a Id) {
    if a < b { (a, b) } else { (b, a) }
}

/// The fewest and shortest links that make the chosen devices one network. Links
/// already between them count.
pub fn plan_fabric(doc: &Document, ids: &HashSet<Id>) -> Result<Vec<(Id, Id)>, WiringError> {
    let mut devices = chosen(doc, ids);
    match devices.len() {
        0 | 1 => return Err(WiringError::TooFew),
        n if n > MOST_WOVEN => return Err(WiringError::TooMany),
        _ => {}
    }
    // In order of id, so that a tie always goes the same way.
    devices.sort_by(|a, b| a.id.cmp(&b.id));
    let joined = joined(doc);
    let middles: Vec<_> = devices.iter().map(|d| d.bounds().center()).collect();
    // Grows a tree from the first device, always by the nearest one outside it.
    let mut best = vec![(f64::INFINITY, 0); devices.len()];
    let mut inside = vec![false; devices.len()];
    let mut links = Vec::new();
    let mut at = 0;
    for _ in 1..devices.len() {
        inside[at] = true;
        let mut next = (f64::INFINITY, at);
        for i in (0..devices.len()).filter(|&i| !inside[i]) {
            let far = if joined.contains(&ordered(&devices[at].id, &devices[i].id)) {
                -1.
            } else {
                (middles[i].x - middles[at].x).hypot(middles[i].y - middles[at].y)
            };
            if far < best[i].0 {
                best[i] = (far, at);
            }
            if best[i].0 < next.0 {
                next = (best[i].0, i);
            }
        }
        at = next.1;
        if next.0 >= 0. {
            links.push((devices[best[at].1].id.clone(), devices[at].id.clone()));
        }
    }
    if links.is_empty() { Err(WiringError::Joined) } else { Ok(links) }
}

fn can_be_hub(kind: &DeviceType) -> bool {
    use DeviceType::*;
    matches!(
        kind,
        Switch
            | Router
            | Firewall
            | LoadBalancer
            | WirelessController
            | SdwanEdge
            | CellularRouter
            | IotGateway
            | Olt
            | Dslam
    )
}

/// A link from the one hub among the chosen devices to each of the others.
pub fn plan_star(doc: &Document, ids: &HashSet<Id>) -> Result<Vec<(Id, Id)>, WiringError> {
    let devices = chosen(doc, ids);
    if devices.len() < 2 {
        return Err(WiringError::TooFew);
    }
    let mut hubs = devices.iter().filter(|d| can_be_hub(&d.device_type));
    let hub = hubs.next().ok_or(WiringError::NoHub)?;
    if hubs.next().is_some() {
        return Err(WiringError::SeveralHubs);
    }
    let joined = joined(doc);
    let links: Vec<(Id, Id)> = devices
        .iter()
        .filter(|d| d.id != hub.id && !joined.contains(&ordered(&hub.id, &d.id)))
        .map(|d| (hub.id.clone(), d.id.clone()))
        .collect();
    if links.is_empty() { Err(WiringError::Joined) } else { Ok(links) }
}

/// Adds links that look like `pattern`.
pub fn add_links(doc: &mut Document, ends: &[(Id, Id)], pattern: &Link) {
    for (from, to) in ends {
        doc.links.insert(Link {
            id: Id::new(),
            source_id: from.clone(),
            target_id: to.clone(),
            ..pattern.clone()
        });
    }
}

/// How to connect a design to the internet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Uplink {
    /// The device that faces the internet.
    pub edge: Id,
    /// The internet already drawn, or `None` to add it.
    pub internet: Option<Id>,
}

/// Finds the one device that should face the internet: the only firewall, or without
/// one the only router. With `only`, it is looked for among those.
pub fn plan_uplink(doc: &Document, only: Option<&HashSet<Id>>) -> Result<Uplink, WiringError> {
    let of = |kind: DeviceType| {
        doc.devices
            .iter()
            .filter(|d| only.is_none_or(|ids| ids.contains(&d.id)) && d.device_type == kind)
            .collect::<Vec<_>>()
    };
    let (firewalls, routers) = (of(DeviceType::Firewall), of(DeviceType::Router));
    let edge = match (&firewalls[..], &routers[..]) {
        ([one], _) | ([], [one]) => *one,
        ([], []) => return Err(WiringError::NoEdge),
        _ => return Err(WiringError::SeveralEdges),
    };
    // The provider's modem is its hand-off on the premises, so it counts as the way out.
    let outside: HashMap<&Id, usize> = doc
        .devices
        .iter()
        .filter(|d| {
            matches!(
                d.device_type,
                DeviceType::Isp | DeviceType::Modem | DeviceType::Ont | DeviceType::SatelliteTerminal
            )
        })
        .enumerate()
        .map(|(i, d)| (&d.id, i))
        .collect();
    if doc.links.iter().filter_map(|l| l.far_end(&edge.id)).any(|far| outside.contains_key(far)) {
        return Err(WiringError::Online);
    }
    let internet = outside.iter().min_by_key(|(_, i)| **i).map(|(id, _)| (*id).clone());
    Ok(Uplink { edge: edge.id.clone(), internet })
}

/// Connects the design, adding the internet above its edge when none is drawn.
/// Returns the internet's id.
pub fn add_uplink(doc: &mut Document, plan: &Uplink, pattern: &Link) -> Option<Id> {
    let edge = doc.devices.get(plan.edge.as_str())?;
    let internet = match &plan.internet {
        Some(id) => id.clone(),
        None => {
            let mut internet = Device::new(DeviceType::Isp, edge.x, edge.y, pattern.layer_id.clone());
            let boxes: Vec<Rect> = doc.devices.iter().map(Device::bounds).collect();
            let step = internet.width + 60.;
            let clear = |x: f64| {
                let around = Rect {
                    x: x - 16.,
                    y: edge.y - 176.,
                    width: internet.width + 32.,
                    height: internet.height + 32.,
                };
                !boxes.iter().any(|b| b.intersects(&around))
            };
            let across = (0..40).flat_map(|n| [f64::from(n), -f64::from(n)]).map(|n| edge.x + n * step);
            internet.x = across.into_iter().find(|x| clear(*x)).unwrap_or(edge.x);
            internet.y = edge.y - 160.;
            internet.name = new_name(doc, &DeviceType::Isp, None);
            let id = internet.id.clone();
            doc.devices.insert(internet);
            id
        }
    };
    add_links(doc, &[(internet.clone(), plan.edge.clone())], pattern);
    Some(internet)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::*;

    fn at(doc: &mut Document, places: &[(&str, f64, f64)]) {
        for (id, x, y) in places {
            doc.devices.update(id, |d| (d.x, d.y) = (*x, *y));
        }
    }

    fn told(links: Result<Vec<(Id, Id)>, WiringError>) -> Vec<String> {
        links.unwrap().iter().map(|(a, b)| format!("{a}-{b}")).collect()
    }

    #[test]
    fn a_fabric_takes_the_fewest_and_shortest_links() {
        let mut doc = design("server:A server:B server:C server:D server:X", "");
        at(&mut doc, &[("A", 0., 0.), ("B", 300., 0.), ("C", 100., 0.), ("D", 100., 90.)]);
        let all = ids("A B C D");
        assert_eq!(told(plan_fabric(&doc, &all)), ["A-C", "C-D", "C-B"]);
        // What is joined already is not joined again.
        join(&mut doc, "B", "A");
        assert_eq!(told(plan_fabric(&doc, &all)), ["A-C", "C-D"]);
        let links = plan_fabric(&doc, &all).unwrap();
        let pattern = Link::new("".into(), "".into(), layer(&doc));
        add_links(&mut doc, &links, &pattern);
        assert_eq!(plan_fabric(&doc, &all), Err(WiringError::Joined));
        assert_eq!(plan_fabric(&doc, &ids("A")), Err(WiringError::TooFew));
    }

    #[test]
    fn a_star_needs_exactly_one_hub() {
        let doc = design("switch:SW server:A server:B router:R", "A-SW");
        assert_eq!(told(plan_star(&doc, &ids("SW A B"))), ["SW-B"]);
        assert_eq!(plan_star(&doc, &ids("A B")), Err(WiringError::NoHub));
        assert_eq!(plan_star(&doc, &ids("SW R A")), Err(WiringError::SeveralHubs));
    }

    #[test]
    fn the_only_firewall_faces_the_internet() {
        let mut doc = design("router:R1 router:R2 firewall:FW", "");
        let pattern = Link::new("".into(), "".into(), layer(&doc));
        let plan = plan_uplink(&doc, None).unwrap();
        assert_eq!((plan.edge.as_str(), &plan.internet), ("FW", &None));
        let internet = add_uplink(&mut doc, &plan, &pattern).unwrap();
        let (isp, edge) = (doc.devices.get(internet.as_str()).unwrap(), doc.devices.get("FW").unwrap());
        assert!(isp.y < edge.y && doc.links.iter().any(|l| l.touches(&internet)));
        assert_eq!(plan_uplink(&doc, None), Err(WiringError::Online));
        // The internet that is drawn is used again.
        assert_eq!(plan_uplink(&doc, Some(&ids("R1"))).unwrap().internet, Some(internet));
        assert_eq!(plan_uplink(&doc, Some(&ids("R1 R2"))), Err(WiringError::SeveralEdges));
        assert_eq!(plan_uplink(&design("switch:A", ""), None), Err(WiringError::NoEdge));
    }
}
