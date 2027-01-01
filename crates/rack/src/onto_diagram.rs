//! Putting racked gear on the network diagram, joined the way it is cabled.
//!
//! Only gear with no place on the diagram yet is added, and what is drawn already
//! does not move. Runs between two drawn devices are kept apart from the rest, so
//! a person can choose to leave them out.

use std::collections::{HashMap, HashSet, VecDeque};

use nexmap_engine::{
    fit::is_stack_link,
    topology::{Belongs, stacks_as_one},
};
use nexmap_model::{Device, DeviceType, Document, Id, Interface, Link, Point, PortRef};

use crate::{
    gear::{belongs_on_diagram, home_layer, is_parked, is_power_port, passes_through, plural},
    reconcile::take_along,
    trace::{TraceEnd, Via, Wiring, both_ends, compare_with_diagram, in_order, wired_through},
};

const GRID: f64 = 16.;
/// Space between what is drawn and what is added.
const BESIDE: f64 = 160.;
const COLUMN_GAP: f64 = 104.;
const ROW_GAP: f64 = 152.;
const GROUP_GAP: f64 = 128.;

/// Racked gear that belongs on the diagram and is not on it.
pub fn waiting(document: &Document) -> impl Iterator<Item = &Device> {
    document.devices.iter().filter(|d| is_parked(d) && belongs_on_diagram(d))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiagramPlan {
    /// Where each device goes.
    pub places: Vec<(Id, Point)>,
    /// The runs of that gear, port to port.
    pub links: Vec<Link>,
    /// Runs between devices that are both drawn already, and not joined there.
    pub between: Vec<Link>,
    /// Links that go along to where their cable is now.
    pub moves: Vec<Moved>,
}

/// A link that keeps one end, and has the other at another device from then on.
#[derive(Clone, Debug, PartialEq)]
pub struct Moved {
    pub link: Id,
    pub stays: PortRef,
    pub to: PortRef,
}

/// Plans the addition with a simple layout: the edge of the network on top and
/// one row down for each hop away from it.
pub fn plan(document: &Document) -> DiagramPlan {
    plan_with(document, arrange)
}

/// Like [`plan`], with another layout. It gets the devices and which of them are
/// joined, as indexes, and returns a top left corner for each device.
pub fn plan_with(
    document: &Document,
    layout: impl FnOnce(&[&Device], &[(usize, usize)]) -> Vec<Point>,
) -> DiagramPlan {
    plan_from(document, waiting(document).collect(), layout)
}

/// Plans to put these devices on the diagram, whatever they are. Each stays one device:
/// one that would be only in its rack belongs to both from then on.
pub fn plan_these(document: &Document, ids: &HashSet<Id>) -> DiagramPlan {
    let chosen = document.devices.iter().filter(|d| is_parked(d) && ids.contains(&d.id)).collect();
    let mut plan = plan_from(document, chosen, arrange);
    plan.moves.retain(|m| ids.contains(&m.to.device_id));
    DiagramPlan { between: Vec::new(), ..plan }
}

/// Plans the lines of one device that is on the diagram already, to others that are there too.
pub fn plan_lines(document: &Document, id: &Id) -> DiagramPlan {
    let mut plan = plan_from(document, Vec::new(), arrange);
    plan.between.retain(|link| link.touches(id));
    plan.moves.clear();
    plan
}

fn plan_from(
    document: &Document,
    waiting: Vec<&Device>,
    layout: impl FnOnce(&[&Device], &[(usize, usize)]) -> Vec<Point>,
) -> DiagramPlan {
    let index: HashMap<&Id, usize> = waiting.iter().enumerate().map(|(i, d)| (&d.id, i)).collect();
    let on_diagram =
        |id: &Id| document.devices.get(id.as_str()).filter(|d| index.contains_key(&d.id) || !is_parked(d));

    let (mut links, mut between) = (Vec::new(), Vec::new());
    let found = compare_with_diagram(document);
    let is_there = |at: &PortRef| on_diagram(&at.device_id).is_some();
    let along = found.elsewhere.iter().filter(|(_, run)| is_there(&run.a) && is_there(&run.b));
    let moves: Vec<Moved> =
        along.map(|(id, run)| Moved { link: id.clone(), stays: run.a.clone(), to: run.b.clone() }).collect();
    let gone_along: HashSet<_> = found.elsewhere.iter().map(|(_, run)| both_ends(run)).collect();
    for run in found.not_drawn {
        let (Some(a), Some(b)) = (on_diagram(&run.a.device_id), on_diagram(&run.b.device_id)) else {
            continue;
        };
        if a.id == b.id {
            continue;
        }
        let new = index.contains_key(&a.id) || index.contains_key(&b.id);
        let port = |device: &Device, at: &PortRef| device.interface(at.iface_id.as_str()).cloned();
        let (from, to) = (port(a, &run.a), port(b, &run.b));
        let speed = |p: &Option<nexmap_model::Interface>| p.as_ref().and_then(|p| p.speed.clone());
        (if new { &mut links } else { &mut between }).push(Link {
            source_iface_id: Some(run.a.iface_id),
            target_iface_id: Some(run.b.iface_id),
            bandwidth: speed(&from).filter(|s| Some(s) == speed(&to).as_ref()),
            source_interface: from.map(|p| p.name),
            target_interface: to.map(|p| p.name),
            ..Link::new(a.id.clone(), b.id.clone(), a.layer_id.clone())
        });
    }

    // A panel that is on the diagram too: the cables that lead no further than there.
    let pair = |a: &Id, b: &Id| if a <= b { (a.clone(), b.clone()) } else { (b.clone(), a.clone()) };
    let on_other_ports: HashSet<(Id, Id)> = found
        .not_cabled
        .iter()
        .filter_map(|(id, _)| document.links.get(id.as_str()))
        .map(|l| pair(&l.source_id, &l.target_id))
        .collect();
    for (from, to) in to_panels(document, &on_diagram) {
        let at = |(device, port): End| PortRef { device_id: device.id.clone(), iface_id: port.id.clone() };
        if on_other_ports.contains(&pair(&from.0.id, &to.0.id))
            || gone_along.contains(&in_order(at(from), at(to)))
            || wired_through(to.0, to.1)
                .is_some_and(|p| gone_along.contains(&in_order(at(from), at((to.0, p)))))
        {
            continue;
        }
        let new = index.contains_key(&from.0.id) || index.contains_key(&to.0.id);
        (if new { &mut links } else { &mut between }).push(Link {
            source_iface_id: Some(from.1.id.clone()),
            target_iface_id: Some(to.1.id.clone()),
            bandwidth: from.1.speed.clone(),
            source_interface: Some(from.1.name.clone()),
            target_interface: Some(to.1.name.clone()),
            ..Link::new(from.0.id.clone(), to.0.id.clone(), from.0.layer_id.clone())
        });
    }

    if waiting.is_empty() {
        return DiagramPlan { between, moves, ..DiagramPlan::default() };
    }
    let after: HashMap<&Id, &Moved> = moves.iter().map(|m| (&m.link, m)).collect();
    let ends = document.links.iter().chain(&links).map(|l| match after.get(&l.id) {
        Some(moved) => (l, &moved.stays.device_id, &moved.to.device_id),
        None => (l, &l.source_id, &l.target_id),
    });
    let joined: Vec<(usize, usize, bool)> = ends
        .filter_map(|(link, a, b)| Some((*index.get(a)?, *index.get(b)?, is_stack_link(document, link))))
        .filter(|(a, b, _)| a != b)
        .collect();
    // The switches of a stack stand side by side.
    let joined = stacks_as_one(waiting.len(), &joined);
    let mut points = layout(&waiting, &joined);
    points.resize(waiting.len(), Point::default());

    // Beside what is drawn, with the tops level.
    let drawn = document.devices.iter().filter(|d| !is_parked(d)).map(Device::bounds);
    let origin = drawn
        .reduce(|a, b| a.union(&b))
        .map_or(Point::default(), |r| Point { x: r.x + r.width + BESIDE, y: r.y });
    let least = |of: fn(&Point) -> f64| points.iter().map(of).fold(f64::INFINITY, f64::min);
    let (left, top) = (least(|p| p.x), least(|p| p.y));
    let snap = |v: f64| (v / GRID).round() * GRID;
    let places = waiting
        .iter()
        .zip(&points)
        .map(|(d, p)| (d.id.clone(), Point { x: snap(p.x - left + origin.x), y: snap(p.y - top + origin.y) }))
        .collect();
    DiagramPlan { places, links, between, moves }
}

type End<'a> = (&'a Device, &'a Interface);

/// The runs from a drawn device that end at a drawn panel, and that no line shows.
fn to_panels<'a>(
    document: &'a Document,
    on_diagram: &impl Fn(&Id) -> Option<&'a Device>,
) -> Vec<(End<'a>, End<'a>)> {
    let wiring = Wiring::new(document);
    let mut out = Vec::new();
    for end in document.rack_cables.iter().flat_map(|c| [&c.a_end, &c.b_end]) {
        let Some(device) = on_diagram(&end.device_id).filter(|d| !passes_through(&d.device_type)) else {
            continue;
        };
        let Some(port) = device.interface(end.iface_id.as_str()).filter(|p| !is_power_port(device, p)) else {
            continue;
        };
        let trace = wiring.trace(end);
        if trace.end == TraceEnd::Reached {
            continue;
        }
        let far = trace.hops.iter().skip(1).rev().filter(|h| matches!(h.via, Via::Cable(_))).find_map(|h| {
            let panel = on_diagram(&h.port.device_id).filter(|d| passes_through(&d.device_type))?;
            Some((panel, panel.interface(h.port.iface_id.as_str())?))
        });
        let Some(far) = far else { continue };
        let drawn = document.links.iter().any(|l| {
            let names = |own: &Id, port: &Interface, id: &Id, at: &Option<Id>| {
                // A panel has the same run in its port in the room and in the one behind it.
                let is_behind = |at: &Id| {
                    let own = on_diagram(id).filter(|d| passes_through(&d.device_type));
                    own.and_then(|d| wired_through(d, port)).is_some_and(|p| p.id == *at)
                };
                id == own && at.as_ref().is_none_or(|at| *at == port.id || is_behind(at))
            };
            names(&device.id, port, &l.source_id, &l.source_iface_id)
                && names(&far.0.id, far.1, &l.target_id, &l.target_iface_id)
                || names(&device.id, port, &l.target_id, &l.target_iface_id)
                    && names(&far.0.id, far.1, &l.source_id, &l.source_iface_id)
        });
        if !drawn {
            out.push(((device, port), far));
        }
    }
    out
}

impl DiagramPlan {
    /// Whether the diagram has everything it should.
    pub fn is_empty(&self) -> bool {
        self.places.is_empty() && self.links.is_empty() && self.between.is_empty() && self.moves.is_empty()
    }

    /// Makes the change. Returns how many devices and links the diagram has gained.
    pub fn apply(&self, document: &mut Document) -> (usize, usize) {
        let layer = home_layer(document);
        let mut count = 0;
        for (id, place) in &self.places {
            let found = document.devices.update(id.as_str(), |d| {
                (d.x, d.y) = (place.x, place.y);
                if !belongs_on_diagram(d) {
                    d.topology_role = Some(Belongs::Both.role());
                }
            });
            count += usize::from(found.is_some());
        }
        for Moved { link, stays, to } in &self.moves {
            take_along(document, link, stays, to);
        }
        let before = document.links.len();
        let links = self.links.iter().chain(&self.between);
        document.links.extend(links.map(|l| Link { layer_id: layer.clone(), ..l.clone() }));
        (count, document.links.len() - before)
    }

    /// What was added, by what [`Self::apply`] returned.
    pub fn summary(&self, (added, joined): (usize, usize)) -> String {
        let (devices, links) = (plural(added, "device"), plural(joined, "connection"));
        let moved = plural(self.moves.len(), "connection");
        match (added, joined) {
            (0, 0) if !self.moves.is_empty() => format!("Moved {moved} to where the cable goes."),
            (_, 0) if !self.moves.is_empty() => format!("Added {devices} and moved {moved}."),
            (0, _) if !self.moves.is_empty() => format!("Added {links} and moved {}.", self.moves.len()),
            _ if !self.moves.is_empty() => {
                format!("Added {devices} and {links}, and moved {}.", self.moves.len())
            }
            (0, 0) => "Everything in your racks that belongs on the diagram is on it.".into(),
            (_, 0) => format!("Added {devices}."),
            (0, _) => format!("Added {links}."),
            _ => format!("Added {devices} and {links}."),
        }
    }
}

fn arrange(devices: &[&Device], joined: &[(usize, usize)]) -> Vec<Point> {
    let mut near: Vec<Vec<usize>> = vec![Vec::new(); devices.len()];
    let mut seen = HashSet::new();
    for &(a, b) in joined {
        if seen.insert((a.min(b), a.max(b))) {
            near[a].push(b);
            near[b].push(a);
        }
    }
    let size = |i: usize| {
        let ok = |v: f64, or: f64| if v.is_finite() { v.clamp(1., 2000.) } else { or };
        (ok(devices[i].width, 56.), ok(devices[i].height, 40.))
    };
    let mut out = vec![Point::default(); devices.len()];
    let page = ((devices.len() as f64).sqrt().ceil() * 200.).max(900.);
    let (mut x, mut y, mut tallest) = (0., 0., 0f64);
    let mut done = vec![false; devices.len()];
    for start in 0..devices.len() {
        if done[start] {
            continue;
        }
        let group = reach(start, &near, &mut done);
        let rows = rows_of(devices, &group, &near);
        let widths: Vec<f64> = rows
            .iter()
            .map(|r| r.iter().map(|&i| size(i).0 + COLUMN_GAP).sum::<f64>() - COLUMN_GAP)
            .collect();
        let width = widths.iter().copied().fold(0., f64::max);
        if x > 0. && x + width > page {
            (x, y, tallest) = (0., y + tallest + GROUP_GAP, 0.);
        }
        let mut down = 0.;
        for (row, own) in rows.iter().zip(widths) {
            let mut across = (width - own) / 2.;
            for &i in row {
                out[i] = Point { x: x + across, y: y + down };
                across += size(i).0 + COLUMN_GAP;
            }
            down += row.iter().map(|&i| size(i).1).fold(0., f64::max) + ROW_GAP;
        }
        tallest = tallest.max(down - ROW_GAP);
        x += width + GROUP_GAP;
    }
    out
}

/// Everything joined to `start`, in the order it was given.
fn reach(start: usize, near: &[Vec<usize>], done: &mut [bool]) -> Vec<usize> {
    let mut group = vec![start];
    done[start] = true;
    let mut next = 0;
    while let Some(&at) = group.get(next) {
        next += 1;
        for &n in &near[at] {
            if !std::mem::replace(&mut done[n], true) {
                group.push(n);
            }
        }
    }
    group.sort_unstable();
    group
}

/// Rows from the edge of the network down, ordered so links cross little.
fn rows_of(devices: &[&Device], group: &[usize], near: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let rank = |i: usize| match devices[i].device_type {
        DeviceType::Isp | DeviceType::InternetGateway => 0,
        DeviceType::Modem | DeviceType::Ont | DeviceType::SatelliteTerminal => 1,
        DeviceType::Firewall => 2,
        DeviceType::Router | DeviceType::SdwanEdge | DeviceType::CellularRouter => 3,
        _ => 4,
    };
    let best = group.iter().map(|&i| rank(i)).min().unwrap_or(4);
    let top: Vec<usize> = if best < 4 {
        group.iter().copied().filter(|&i| rank(i) == best).collect()
    } else {
        // The first of the best connected.
        group.iter().copied().min_by_key(|&i| std::cmp::Reverse(near[i].len())).into_iter().collect()
    };
    let mut depth: HashMap<usize, usize> = top.iter().map(|&i| (i, 0)).collect();
    let mut queue: VecDeque<usize> = top.into();
    let mut rows: Vec<Vec<usize>> = Vec::new();
    while let Some(i) = queue.pop_front() {
        let d = depth[&i];
        if rows.len() <= d {
            rows.push(Vec::new());
        }
        rows[d].push(i);
        for &n in &near[i] {
            depth.entry(n).or_insert_with(|| {
                queue.push_back(n);
                d + 1
            });
        }
    }
    for sweep in 0..4 {
        for k in 1..rows.len() {
            let (row, beside) =
                if sweep % 2 == 0 { (k, k - 1) } else { (rows.len() - 1 - k, rows.len() - k) };
            let count = rows[beside].len() as f64;
            let at: HashMap<usize, f64> =
                rows[beside].iter().enumerate().map(|(p, &i)| (i, (p as f64 + 0.5) / count)).collect();
            let own = rows[row].len() as f64;
            let mut weighed: Vec<(f64, usize)> = rows[row]
                .iter()
                .enumerate()
                .map(|(p, &i)| {
                    let seen: Vec<f64> = near[i].iter().filter_map(|n| at.get(n).copied()).collect();
                    let mean = seen.iter().sum::<f64>() / seen.len().max(1) as f64;
                    (if seen.is_empty() { (p as f64 + 0.5) / own } else { mean }, i)
                })
                .collect();
            weighed.sort_by(|a, b| a.0.total_cmp(&b.0));
            rows[row] = weighed.into_iter().map(|(_, i)| i).collect();
        }
    }
    // A row of dozens of servers reads better as a block.
    let most = ((group.len() as f64).sqrt() * 2.).ceil().max(12.) as usize;
    rows.iter().flat_map(|r| r.chunks(most)).map(<[usize]>::to_vec).collect()
}

#[cfg(test)]
mod tests {
    use nexmap_model::{DeviceType::*, RackCable};

    use super::*;
    use crate::{gear::PARKED, testing::*};

    fn parked(id: &str, device_type: DeviceType, ru: i32) -> Device {
        let mut d = with_ports(racked(id, device_type, ru, 1), 3);
        (d.x, d.y) = (PARKED, PARKED);
        d.interfaces.iter_mut().for_each(|p| p.speed = Some("10G".into()));
        d
    }
    fn doc(cables: Vec<RackCable>) -> Document {
        let gear = [
            parked("fw", Firewall, 10),
            parked("sw", Switch, 9),
            parked("pp", PatchPanel, 8),
            parked("ups", Ups, 1),
        ];
        document([rack("r1", 42)], gear, cables)
    }
    fn place(doc: &Document, id: &str) -> (f64, f64) {
        let d = doc.devices.get(id).unwrap();
        (d.x, d.y)
    }

    #[test]
    fn one_device_gets_the_lines_that_only_its_cables_show() {
        let mut doc = doc(vec![
            cable("1", ("fw", "fw-0"), ("sw", "sw-1")),
            cable("2", ("ups", "ups-0"), ("sw", "sw-2")),
        ]);
        assert!(plan_lines(&doc, &"sw".into()).is_empty(), "nothing is on it yet");
        plan(&doc).apply(&mut doc);
        doc.links = Default::default();
        let lines = plan_lines(&doc, &"fw".into());
        assert_eq!(lines.apply(&mut doc), (0, 1));
        assert!(doc.links.at(0).unwrap().touches(&"fw".into()));
        assert!(plan_lines(&doc, &"fw".into()).is_empty(), "it is drawn now");
    }

    #[test]
    fn one_device_is_put_on_the_diagram_and_stays_one_device() {
        let mut doc = doc(vec![cable("1", ("fw", "fw-0"), ("sw", "sw-1"))]);
        let count = doc.devices.len();
        let plan = plan_these(&doc, &HashSet::from(["ups".into(), "fw".into()]));
        assert_eq!((plan.places.len(), plan.links.len()), (2, 0), "the switch is not on it yet");
        plan.apply(&mut doc);
        assert_eq!(doc.devices.len(), count);
        assert_ne!(place(&doc, "ups").0, PARKED);
        assert_eq!(Belongs::of(doc.devices.get("ups").unwrap()), Belongs::Both);
        assert_eq!(doc.devices.get("fw").unwrap().topology_role, None, "nothing that needs no saying");
        assert_eq!(doc.devices.get("ups").unwrap().rack_id, Some("r1".into()));
        let then = plan_these(&doc, &HashSet::from(["sw".into()]));
        assert_eq!((then.places.len(), then.links.len()), (1, 1), "joined as it is cabled");
    }

    #[test]
    fn a_panel_on_the_diagram_is_joined_as_far_as_its_cables_go() {
        let mut doc = doc(vec![cable("1", ("sw", "sw-0"), ("pp", "pp-0"))]);
        plan(&doc).apply(&mut doc);
        assert!(doc.links.is_empty(), "the panel is in the rack only");
        let plan = plan_these(&doc, &HashSet::from(["pp".into()]));
        assert_eq!((plan.places.len(), plan.links.len()), (1, 1));
        plan.apply(&mut doc);
        let link = doc.links.iter().next().unwrap();
        assert_eq!(link.target_iface_id.as_ref().map(|p| p.as_str()), Some("pp-0"));
        assert!(compare_with_diagram(&doc).matches(), "the cable is there for it");
        assert!(super::plan(&doc).is_empty(), "and it is not offered again");
    }

    #[test]
    fn network_gear_is_added_and_joined_as_it_is_cabled() {
        let mut doc = doc(vec![cable("1", ("fw", "fw-0"), ("sw", "sw-1"))]);
        assert_eq!(waiting(&doc).map(|d| d.name.as_str()).collect::<Vec<_>>(), ["fw", "sw"]);
        let plan = plan(&doc);
        let came = plan.apply(&mut doc);
        assert_eq!((came, doc.links.len()), ((2, 1), 1));
        assert_eq!(plan.summary(came), "Added 2 devices and 1 connection.");
        let l = doc.links.at(0).unwrap();
        assert_eq!(
            (l.source_interface.as_deref(), l.target_interface.as_deref()),
            (Some("fw-0"), Some("sw-1"))
        );
        assert_eq!(l.bandwidth.as_deref(), Some("10G"));
        assert!(place(&doc, "fw").1 < place(&doc, "sw").1, "the firewall is on top");
        assert_eq!(place(&doc, "ups").0, PARKED);
        assert_eq!(doc.devices.get("fw").unwrap().rack_id, Some("r1".into()));
        assert!(compare_with_diagram(&doc).matches());
        assert_eq!(super::plan(&doc), DiagramPlan::default());
    }

    #[test]
    fn a_run_through_a_panel_joins_the_gear_at_its_ends() {
        let mut doc =
            doc(vec![cable("1", ("fw", "fw-0"), ("pp", "pp-0")), cable("2", ("sw", "sw-1"), ("pp", "rear"))]);
        doc.devices.update("pp", |d| {
            d.interfaces[0].through_to = Some("rear".into());
            d.interfaces.push(nexmap_model::Interface { through_to: Some("pp-0".into()), ..port("rear") });
        });
        let plan = plan(&doc);
        assert_eq!((plan.links[0].source_id.as_str(), plan.links[0].target_id.as_str()), ("fw", "sw"));
    }

    #[test]
    fn what_is_drawn_stays_put_and_new_gear_goes_beside_it() {
        let mut doc = doc(vec![]);
        doc.devices.insert(Device { x: 400., y: 300., ..device("drawn", Router) });
        plan(&doc).apply(&mut doc);
        assert_eq!(place(&doc, "drawn"), (400., 300.));
        assert!(place(&doc, "fw").0 >= 400. + 56. + BESIDE - GRID);
        // Two drawn devices cabled together are kept apart, so they can be left out.
        doc.rack_cables.insert(cable("1", ("fw", "fw-0"), ("sw", "sw-1")));
        let plan = plan(&doc);
        assert_eq!((plan.places.len(), plan.links.len(), plan.between.len()), (0, 0, 1));
        assert_eq!(plan.summary(plan.apply(&mut doc)), "Added 1 connection.");
        assert!(super::plan(&doc).is_empty() && doc.links.len() == 1);
    }

    #[test]
    fn no_two_devices_land_on_each_other() {
        let mut dice = Dice(3);
        let gear: Vec<Device> =
            (0..200).map(|i| parked(&format!("d{i}"), [Switch, Server, Router][i % 3].clone(), 1)).collect();
        let mut doc = document([rack("r1", 42)], gear, []);
        for i in 0..150 {
            let (a, b) = (format!("d{}", dice.below(200)), format!("d{}", dice.below(200)));
            let ends = ((a.as_str(), format!("{a}-0")), (b.as_str(), format!("{b}-1")));
            doc.rack_cables.insert(cable(&i.to_string(), (ends.0.0, &ends.0.1), (ends.1.0, &ends.1.1)));
        }
        plan(&doc).apply(&mut doc);
        let all: Vec<_> = doc.devices.iter().map(Device::bounds).collect();
        for (i, a) in all.iter().enumerate() {
            assert!(all[..i].iter().all(|b| !a.intersects(b)), "{a:?}");
        }
    }
}
