//! Problems in the cabling and airflow. All of them are advice: nothing here
//! stops an edit.

use std::collections::{HashMap, HashSet};

use nexmap_engine::fit::{self, cable::Family, connector};
use nexmap_model::{Airflow, Device, DeviceType, Id};

use crate::{
    Fleet,
    joining::{facts, legs_of, unsettled},
    trace::{Carries, Circuit, Wiring},
};

/// Something to look at, with the objects it is about.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub code: &'static str,
    pub message: String,
    pub objects: Vec<Id>,
}

/// The code of a cable between ports that no cable joins.
pub(crate) const MISFIT: &str = "rack-cable-misfit";
/// A cable between ports that take something in between, which is not there.
pub(crate) const BETWEEN: &str = "rack-cable-between";
/// The same, where somebody has said to leave it.
pub(crate) const AS_IS: &str = "rack-cable-as-is";
/// A cable that is longer than its kind reaches at its speed.
pub(crate) const TOO_LONG: &str = "rack-cable-reach";
/// A cable whose plugs fit two ports that do not speak to each other.
pub(crate) const CAUTION: &str = "rack-cable-caution";
/// A cable to something that needs another VLAN than its port is in.
pub(crate) const OTHER_VLAN: &str = "rack-other-vlan";
/// A cable to something that needs a VLAN, in a port that names none.
pub(crate) const NO_VLAN: &str = "rack-no-vlan";
/// A cable between two ports of the same standing that are set to different VLANs.
pub(crate) const VLANS: &str = "rack-vlan-mismatch";
/// A phone, an access point or the like on a port that gives no power.
pub(crate) const NO_POWER: &str = "rack-no-poe";
/// The same where nobody knows whether the port gives any, or enough.
pub(crate) const POWER_OPEN: &str = "rack-poe-not-known";
/// The same where the port gives less than is drawn.
pub(crate) const POWER_SHORT: &str = "rack-poe-too-little";
/// Notes: worth knowing, and no fault of the rack.
pub(crate) const NOTES: [&str; 6] = [BETWEEN, AS_IS, TOO_LONG, CAUTION, POWER_OPEN, POWER_SHORT];

/// Checks the cabling. `circuits` are the complete runs, as
/// [`Wiring::circuits`] gives them.
pub(crate) fn check_cabling(fleet: &Fleet, wiring: &Wiring, circuits: &[Circuit]) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut found = |code, message: String, objects: Vec<Id>| out.push(Finding { code, message, objects });
    let passes = |id: &Id| fleet.device(id).is_some_and(passes_frames);
    // A phone in a room always hangs on one switch, and so do the forty beside it. That is no weak
    // point of the racks, but a ring that it closes is one.
    let outside = |id: &Id| {
        fleet.device(id).is_some_and(|d| !fleet.is_mounted(d) && !crate::placement::belongs_in_a_rack(d))
    };
    let graph = Graph::new(circuits, passes, |_| true);
    let racked = Graph::new(circuits, passes, |id| !outside(id));

    for &i in &graph.loops {
        let Circuit { a, b, cables, .. } = &circuits[i];
        let (from, to) = (fleet.name(&a.device_id), fleet.name(&b.device_id));
        let objects = cables.iter().cloned().chain([a.device_id.clone(), b.device_id.clone()]).collect();
        found(
            "rack-loop",
            format!(
                "The cable from {from} to {to} closes a loop. Without spanning tree it will flood the network."
            ),
            objects,
        );
    }
    let (cuts, bridges) = racked.weak_points();
    for id in cuts {
        let name = fleet.name(id);
        found(
            "rack-spof",
            format!("{name} is a single point of failure. Without it the cabled network splits."),
            vec![id.clone()],
        );
    }
    for (a, b) in bridges {
        let (from, to) = (fleet.name(a), fleet.name(b));
        found(
            "rack-bridge",
            format!(
                "One cable joins {from} and {to}. If it fails the network splits, so consider a second run."
            ),
            vec![a.clone(), b.clone()],
        );
    }

    let unfed = crate::poe::unfed(fleet.document);
    for group in crate::poe::groups(&unfed) {
        let code = match group[0].why {
            crate::poe::Why::None => NO_POWER,
            crate::poe::Why::TooLittle => POWER_SHORT,
            crate::poe::Why::NotKnown => POWER_OPEN,
        };
        let on = group[0].on.clone();
        let objects = group.iter().map(|own| own.device.clone()).chain([on]).collect();
        found(code, crate::poe::words(fleet.document, &group), objects);
    }

    let mut shared = HashSet::new();
    for cable in fleet.document.rack_cables.iter() {
        let ends = [&cable.a_end, &cable.b_end];
        for end in ends {
            let on_port = wiring.cables_on(end);
            // The legs of a breakout cable share the port of its large plug.
            let legs = wiring.port(end).map_or(1, |(d, p)| legs_of(connector(d, p)));
            let breaks_out = || {
                on_port.len() <= legs
                    && on_port
                        .iter()
                        .all(|c| facts(fleet.document, c).is_some_and(|f| f.family() == Family::Breakout))
            };
            if on_port.len() > 1 && !breaks_out() && shared.insert(end) {
                let port = wiring.port(end).map_or("a missing port", |(_, p)| p.name.as_str());
                let device = fleet.name(&end.device_id);
                let objects = on_port.iter().take(20).map(|c| c.id.clone()).collect();
                found(
                    "rack-port-shared",
                    format!("{device} port {port} has {} cables.", on_port.len()),
                    objects,
                );
            }
        }
        let own = vec![cable.id.clone()];
        let (Some(a), Some(b)) = (wiring.port(ends[0]), wiring.port(ends[1])) else {
            found("rack-cable-dangling", "A cable is plugged into a port that no longer exists.".into(), own);
            continue;
        };
        let name = |(device, port): (&Device, &nexmap_model::Interface)| {
            format!("{} port {}", device.name, port.name)
        };
        let (from, to) = (name(a), name(b));
        let differs = |x: &Option<String>, y: &Option<String>| match (x.as_deref(), y.as_deref()) {
            (Some(x), Some(y)) if !x.is_empty() && !y.is_empty() && !x.eq_ignore_ascii_case(y) => {
                Some((x.to_owned(), y.to_owned()))
            }
            _ => None,
        };
        if let Some((x, y)) = differs(&a.1.speed, &b.1.speed) {
            found(
                "rack-speed-mismatch",
                format!("{from} is {x} and {to} is {y}, so the link runs at the lower speed or not at all."),
                own.clone(),
            );
        }
        if let Err(misfit) = fit::check(a, b) {
            found(MISFIT, format!("The cable from {from} to {to} cannot be real. {misfit}"), own.clone());
        } else {
            // The usual case costs no more than the look at the two connectors.
            if fit::between::rule(connector(a.0, a.1), connector(b.0, b.1)) != fit::between::Rule::Fits
                && let Some(between) = unsettled(fleet.document, cable)
            {
                let why = between.why();
                if cable.as_is == Some(true) {
                    let words = format!("The cable from {from} to {to} is connected as it is. {why}");
                    found(AS_IS, words, own.clone());
                } else {
                    let ways =
                        between.ways.first().map_or(String::new(), |w| format!(" {}: {}", w.title, w.says));
                    found(
                        BETWEEN,
                        format!("The cable from {from} to {to} needs something in between. {why}{ways}"),
                        own.clone(),
                    );
                }
            }
            if let Some(caution) = fit::between::caution_of(a, b) {
                found(CAUTION, format!("The cable from {from} to {to}: {caution}"), own.clone());
            }
            if let Some(long) = facts(fleet.document, cable).and_then(|facts| facts.too_long(cable.length_ft))
            {
                found(
                    TOO_LONG,
                    format!("The cable from {from} to {to} is too long for its kind. {long}"),
                    own.clone(),
                );
            }
        }
        if let Some(odd) = crate::moves::odd(fleet.document, wiring, cable) {
            // What can be set right at a press is a suggestion of its own.
            found(if odd.plug.is_some() { OTHER_VLAN } else { VLANS }, odd.words, own.clone());
        } else if let Some(open) = crate::moves::unsaid(fleet.document, wiring, cable) {
            found(NO_VLAN, open.words, own.clone());
        }
        let mounted = [a.0, b.0].map(|d| fleet.is_mounted(d));
        for (device, mounted) in [a.0, b.0].into_iter().zip(mounted) {
            if !mounted && crate::placement::belongs_in_a_rack(device) {
                let objects = vec![cable.id.clone(), device.id.clone()];
                found(
                    "rack-endpoint-unmounted",
                    format!("{} has a cable but is not in a rack.", device.name),
                    objects,
                );
            }
        }
        if mounted == [true, true] && a.0.rack_id != b.0.rack_id && cable.length_ft.is_none() {
            found(
                "rack-crossrack-nolength",
                format!("The cable from {from} to {to} runs between racks and has no length."),
                own,
            );
        }
    }
    out
}

/// Whether what comes in at one port goes out at the others. A server with two network
/// cards, a router or a firewall does not do that, so it cannot be part of a loop.
fn passes_frames(device: &Device) -> bool {
    matches!(device.device_type, DeviceType::Switch | DeviceType::AccessPoint | DeviceType::Other(_))
}

/// Checks a document's cabling.
pub fn cabling_findings(document: &nexmap_model::Document) -> Vec<Finding> {
    let wiring = Wiring::new(document);
    check_cabling(&Fleet::new(document), &wiring, &wiring.circuits())
}

/// Devices joined by data runs. Runs between the same two devices are one edge,
/// since a bundle is not a loop. Panels are not devices here: a run through one
/// joins the gear at its ends.
struct Graph<'a> {
    ids: Vec<&'a Id>,
    /// Neighbours, each with the number of runs to it.
    near: Vec<Vec<(usize, usize)>>,
    /// The runs that close a ring.
    loops: Vec<usize>,
}

impl<'a> Graph<'a> {
    fn new(circuits: &'a [Circuit], passes: impl Fn(&Id) -> bool, counts: impl Fn(&Id) -> bool) -> Self {
        let mut index: HashMap<&Id, usize> = HashMap::new();
        let mut ids: Vec<&Id> = Vec::new();
        let mut edges: HashMap<(usize, usize), usize> = HashMap::new();
        let mut order = Vec::new();
        let mut stacks = Vec::new();
        for (i, circuit) in circuits.iter().enumerate() {
            if !circuit.carries.is_network() || ![&circuit.a, &circuit.b].iter().all(|e| counts(&e.device_id))
            {
                continue;
            }
            let [a, b] = [&circuit.a.device_id, &circuit.b.device_id].map(|id| {
                *index.entry(id).or_insert_with(|| {
                    ids.push(id);
                    ids.len() - 1
                })
            });
            if a == b {
                continue;
            }
            let edge = (a.min(b), a.max(b));
            if circuit.carries == Carries::Stack {
                stacks.push(edge);
            }
            let count = edges.entry(edge).or_default();
            if *count == 0 {
                order.push((edge, i));
            }
            *count += 1;
        }
        let mut near = vec![Vec::new(); ids.len()];
        let mut parent: Vec<usize> = (0..ids.len()).collect();
        fn root(parent: &mut [usize], mut at: usize) -> usize {
            while parent[at] != at {
                parent[at] = parent[parent[at]];
                at = parent[at];
            }
            at
        }
        // A stack is one switch, so its cables close no ring, and two cables from it to one
        // other switch are a bundle.
        for (a, b) in stacks {
            let (a, b) = (root(&mut parent, a), root(&mut parent, b));
            parent[a] = b;
        }
        let switch: Vec<usize> = (0..ids.len()).map(|i| root(&mut parent, i)).collect();
        let mut joined = HashSet::new();
        let mut loops = Vec::new();
        for ((a, b), i) in order {
            let runs = edges[&(a, b)];
            near[a].push((b, runs));
            near[b].push((a, runs));
            // A ring needs gear all the way round that hands on whatever it hears.
            if !passes(ids[a]) || !passes(ids[b]) {
                continue;
            }
            let pair = (switch[a].min(switch[b]), switch[a].max(switch[b]));
            if pair.0 == pair.1 || !joined.insert(pair) {
                continue;
            }
            let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
            if ra == rb { loops.push(i) } else { parent[ra] = rb }
        }
        Self { ids, near, loops }
    }

    /// Devices whose loss splits the network, and pairs joined by the only cable
    /// between two parts of it. A lone uplink to a leaf is normal and left out.
    fn weak_points(&self) -> (Vec<&'a Id>, Vec<(&'a Id, &'a Id)>) {
        const NEW: usize = usize::MAX;
        let count = self.ids.len();
        let (mut found_at, mut low) = (vec![NEW; count], vec![0; count]);
        let mut cut = vec![false; count];
        let mut bridges = Vec::new();
        let mut clock = 0;
        for start in 0..count {
            if found_at[start] != NEW {
                continue;
            }
            (found_at[start], low[start]) = (clock, clock);
            clock += 1;
            let mut branches = 0;
            // Node, the node it was reached from, and its next neighbour to try.
            let mut stack = vec![(start, NEW, 0)];
            while let Some((node, from, next)) = stack.last_mut() {
                let (node, from) = (*node, *from);
                if let Some(&(to, _)) = self.near[node].get(*next) {
                    *next += 1;
                    if found_at[to] == NEW {
                        (found_at[to], low[to]) = (clock, clock);
                        clock += 1;
                        branches += usize::from(node == start);
                        stack.push((to, node, 0));
                    } else if to != from {
                        low[node] = low[node].min(found_at[to]);
                    }
                    continue;
                }
                stack.pop();
                if from == NEW {
                    continue;
                }
                low[from] = low[from].min(low[node]);
                cut[from] |= from != start && low[node] >= found_at[from];
                let single = || self.near[from].iter().any(|(n, runs)| *n == node && *runs == 1);
                if low[node] > found_at[from]
                    && self.near[node].len() > 1
                    && self.near[from].len() > 1
                    && single()
                {
                    bridges.push((self.ids[from], self.ids[node]));
                }
            }
            cut[start] |= branches > 1;
        }
        let cuts = (0..count).filter(|i| cut[*i]).map(|i| self.ids[i]).collect();
        (cuts, bridges)
    }
}

/// Units that blow the other way from the rest of their rack, and whether the
/// rack blows from front to rear. On a tie, front to rear is right.
pub fn against_the_airflow<'a>(gear: &[&'a Device]) -> (Vec<&'a Device>, bool) {
    let blows = |way: Airflow| {
        gear.iter().copied().filter(move |d| d.airflow.as_ref().unwrap_or(&Airflow::FrontToRear) == &way)
    };
    let forward: Vec<&Device> =
        blows(Airflow::FrontToRear).filter(|d| crate::gear::is_full_depth(&d.device_type)).collect();
    let backward: Vec<&Device> = blows(Airflow::RearToFront).collect();
    let front_to_rear = forward.len() >= backward.len();
    let odd = if front_to_rear { backward } else { forward };
    (if odd.len() == gear.len() { Vec::new() } else { odd }, front_to_rear)
}

#[cfg(test)]
mod tests {
    use nexmap_model::{DeviceType::*, Interface, RackCable};

    use super::*;
    use crate::testing::*;

    fn switch(id: &str) -> Device {
        with_ports(racked(id, Switch, 1, 1), 4)
    }
    fn codes(devices: Vec<Device>, cables: Vec<RackCable>) -> Vec<&'static str> {
        cabling_findings(&document([rack("r1", 42), rack("r2", 42)], devices, cables))
            .iter()
            .map(|f| f.code)
            .collect()
    }
    /// Joins switches named by one letter, each run on ports of its own.
    fn net(runs: &[&str]) -> Vec<&'static str> {
        let mut used: HashMap<&str, usize> = HashMap::new();
        let mut names = HashSet::new();
        let cables = runs
            .iter()
            .enumerate()
            .map(|(i, run)| {
                let mut end = |name| {
                    names.insert(name);
                    let n = used.entry(name).or_default();
                    *n += 1;
                    format!("{name}-{}", *n - 1)
                };
                let ((a, b), (pa, pb)) = (run.split_at(1), (end(&run[..1]), end(&run[1..])));
                cable(&i.to_string(), (a, &pa), (b, &pb))
            })
            .collect();
        codes(names.into_iter().map(switch).collect(), cables)
    }
    fn count(codes: &[&str], code: &str) -> usize {
        codes.iter().filter(|c| **c == code).count()
    }

    #[test]
    fn a_ring_is_a_loop_and_a_chain_or_a_bundle_is_not() {
        assert_eq!(count(&net(&["ab", "bc", "ca"]), "rack-loop"), 1);
        assert_eq!(count(&net(&["ab", "bc"]), "rack-loop"), 0);
        assert_eq!(net(&["ab", "ab"]), Vec::<&str>::new());
    }

    #[test]
    fn a_stack_is_one_switch_and_a_console_is_no_network() {
        // Three units in a ring, of which the first two are joined by these ports.
        let ring = |kind: &str| {
            let mut units: Vec<Device> = ["a", "b", "c"].map(switch).into();
            for unit in &mut units[..2] {
                unit.interfaces[0].kind = Some(kind.into());
            }
            let port = |unit: &str, n: usize| (unit.to_owned(), format!("{unit}-{n}"));
            let cables = [("a", 0, "b", 0), ("b", 1, "c", 0), ("c", 1, "a", 1)];
            let cables = cables.iter().enumerate().map(|(i, (a, n, b, m))| {
                let (a, b) = (port(a, *n), port(b, *m));
                cable(&i.to_string(), (&a.0, &a.1), (&b.0, &b.1))
            });
            count(&codes(units, cables.collect()), "rack-loop")
        };
        assert_eq!((ring("RJ45"), ring("StackWise-480"), ring("Console RJ45")), (1, 0, 0));
    }

    #[test]
    fn a_server_joined_to_two_switches_is_not_a_loop() {
        let server = with_ports(racked("s", Server, 5, 1), 2);
        let cables = vec![
            cable("1", ("a", "a-0"), ("b", "b-0")),
            cable("2", ("s", "s-0"), ("a", "a-1")),
            cable("3", ("s", "s-1"), ("b", "b-1")),
        ];
        assert_eq!(codes(vec![switch("a"), switch("b"), server], cables), Vec::<&str>::new());
    }

    #[test]
    fn the_middle_of_a_chain_is_a_weak_point_but_its_uplinks_are_not() {
        assert_eq!(net(&["ab", "bc"]), ["rack-spof"]);
        let two_rings = net(&["ab", "bc", "ca", "de", "ef", "fd", "cd"]);
        assert_eq!(["rack-loop", "rack-spof", "rack-bridge"].map(|c| count(&two_rings, c)), [2, 2, 1]);
        let doubled = net(&["ab", "bc", "ca", "de", "ef", "fd", "cd", "cd"]);
        assert_eq!(count(&doubled, "rack-bridge"), 0, "a second cable is the fix");
    }

    #[test]
    fn gear_joined_through_one_panel_is_not_a_loop_or_a_weak_point() {
        let mut pp = panel("pp", 2);
        (pp.rack_id, pp.ru) = (Some("r1".into()), Some(9));
        let cables = vec![
            cable("1", ("a", "a-0"), ("pp", "ppf1")),
            cable("2", ("pp", "ppr1"), ("b", "b-0")),
            cable("3", ("a", "a-1"), ("b", "b-1")),
            cable("4", ("c", "c-0"), ("pp", "ppf2")),
            cable("5", ("pp", "ppr2"), ("d", "d-0")),
        ];
        assert_eq!(
            codes(vec![pp, switch("a"), switch("b"), switch("c"), switch("d")], cables),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn each_cable_is_checked_at_both_ends() {
        let with = |port: Interface| {
            let mut d = switch("b");
            d.interfaces[0] = Interface { id: "b-0".into(), ..port };
            d
        };
        let base =
            Interface { speed: Some("1G".into()), kind: Some("rj45".into()), vlan: Some(10), ..port("x") };
        let check = |far: Interface| {
            let mut a = switch("a");
            a.interfaces[0] = Interface { id: "a-0".into(), ..base.clone() };
            codes(vec![a, with(far)], vec![cable("1", ("a", "a-0"), ("b", "b-0"))])
        };
        assert_eq!(check(Interface { kind: Some("RJ45".into()), ..base.clone() }), Vec::<&str>::new());
        assert_eq!(check(Interface { speed: Some("10G".into()), ..base.clone() }), ["rack-speed-mismatch"]);
        assert_eq!(check(Interface { kind: Some("sfp+".into()), ..base.clone() }), [BETWEEN]);
        assert_eq!(check(Interface { vlan: Some(20), ..base.clone() }), ["rack-vlan-mismatch"]);
        assert_eq!(check(Interface { kind: Some("C13".into()), ..base.clone() }), [MISFIT]);
    }

    #[test]
    fn loose_ends_are_reported() {
        let far = Device { rack_id: Some("r2".into()), ..switch("b") };
        let long = RackCable { length_ft: None, ..cable("1", ("a", "a-0"), ("b", "b-0")) };
        assert_eq!(codes(vec![switch("a"), far], vec![long]), ["rack-crossrack-nolength"]);
        let off = with_ports(device("b", Switch), 1);
        assert_eq!(
            codes(vec![switch("a"), off], vec![cable("1", ("a", "a-0"), ("b", "b-0"))]),
            ["rack-endpoint-unmounted"]
        );
        // A phone in a room is where it belongs, and two of them on one switch are no weak point.
        let phone = |id| with_ports(device(id, nexmap_model::DeviceType::IpPhone), 1);
        let feeds = |mut d: Device| {
            d.interfaces.iter_mut().for_each(|p| p.kind = Some("RJ45 PoE".into()));
            d
        };
        let cords = vec![cable("1", ("a", "a-0"), ("b", "b-0")), cable("2", ("a", "a-1"), ("c", "c-0"))];
        assert_eq!(codes(vec![feeds(switch("a")), phone("b"), phone("c")], cords), Vec::<&str>::new());
        assert_eq!(
            codes(vec![switch("a")], vec![cable("1", ("a", "a-0"), ("b", "b-0"))]),
            ["rack-cable-dangling"]
        );
        let shared = vec![cable("1", ("a", "a-0"), ("b", "b-0")), cable("2", ("a", "a-0"), ("b", "b-1"))];
        assert_eq!(codes(vec![switch("a"), switch("b")], shared), ["rack-port-shared"]);
    }

    #[test]
    fn the_odd_ones_out_fight_the_airflow() {
        let blowing = |id: &str, airflow| Device { airflow, ..switch(id) };
        let odd = |gear: &[Device]| -> Vec<String> {
            against_the_airflow(&gear.iter().collect::<Vec<_>>()).0.iter().map(|d| d.name.clone()).collect()
        };
        let back = |id| blowing(id, Some(Airflow::RearToFront));
        assert!(odd(&[switch("a"), switch("b")]).is_empty());
        assert!(odd(&[back("a"), back("b")]).is_empty());
        assert_eq!(odd(&[switch("a"), back("b")]), ["b"]);
        assert_eq!(odd(&[switch("a"), back("b"), back("c")]), ["a"]);
        assert!(odd(&[switch("a"), blowing("b", Some(Airflow::Side))]).is_empty());
    }
}
