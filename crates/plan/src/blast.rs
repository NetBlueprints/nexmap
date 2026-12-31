//! Stress test: what loses its way out when chosen devices fail.
//!
//! This is reachability over the drawn graph, not routing. A device is isolated
//! when it could reach an exit before the failure and can reach none after it.
//! Measuring against every exit is what lets redundant uplinks read as resilient.
//! What stands at a provider runs on whatever fails here, so losing the exits does not isolate it.

use std::collections::{HashMap, HashSet};

use nexmap_engine::{
    graph::{Edge, Graph},
    health::{OVER_A_VPN, is_at_provider, more_at_a_provider, own_ways, undrawn_lines},
    topology::{display_name, is_tunnel},
};
use nexmap_model::{Document, Id};

use crate::{
    graph::{self, Tree},
    text::plural,
};

/// What "still connected" means.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Target {
    /// Any way out of the network. Where the internet is drawn, only that counts.
    #[default]
    AnyExit,
    /// One device, such as a provider or a server.
    Device(Id),
}

/// What a failure does to the rest of the network.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Blast {
    pub failed: HashSet<Id>,
    /// Devices that lost every path to a destination because of the failure.
    pub isolated: HashSet<Id>,
    /// Devices that had no path even before it, so they are not counted as lost.
    pub already_cut_off: HashSet<Id>,
    /// Devices that still have a path, and what runs on at a provider without one.
    pub survived: HashSet<Id>,
    /// Those of the survivors that stand at a provider and lost every path. They are told apart
    /// and not counted.
    pub theirs: HashSet<Id>,
    /// Links with a failed or isolated end.
    pub dead_links: HashSet<Id>,
    /// Links that carry traffic only now that it has to go another way.
    pub rerouted: HashSet<Id>,
    /// What reachability was measured against, best first.
    pub destinations: Vec<Id>,
    /// True when the destination was chosen, false for any exit.
    pub chosen: bool,
    /// The ways out of which the line is not drawn, where others count on them now.
    pub undrawn: Vec<Id>,
    /// One end of a VPN that is counted on has no way out by itself any more.
    pub over_a_vpn: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Idle,
    Safe,
    Danger,
}

/// A stress-test result in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub tone: Tone,
    pub sentence: String,
    /// Such as "1 failed, 3 newly cut off". Empty when there is nothing to count.
    pub counts: String,
    /// Such as "Any exit: ISP-1, ISP-2".
    pub destination: String,
}

struct Wire {
    id: Id,
    /// It is a VPN.
    tunnel: bool,
    source: Option<usize>,
    target: Option<usize>,
}

/// The parts of a stress test that do not depend on what failed. Keep one per
/// document revision so each click or hover only walks the graph.
pub struct StressTest {
    ids: Vec<Id>,
    positions: HashMap<Id, usize>,
    wires: Vec<Wire>,
    neighbours: Vec<Vec<Edge>>,
    exits: Vec<usize>,
    /// Those of the exits that have a way of their own beside a line. Nobody has one over a VPN.
    own_ways: Vec<usize>,
    /// The drawing has a way out, and a VPN.
    has_vpn: bool,
    /// For a design that draws no way out: which part each device is in, and how many are
    /// in it. What is left of a part goes on as long as it is the larger piece.
    parts: Option<(Vec<usize>, Vec<usize>)>,
    /// Gear that is only in a rack and has no link. It is not on the diagram, so the diagram
    /// has nothing to say about it.
    only_racked: HashSet<Id>,
    /// What stands at a provider.
    theirs: Vec<bool>,
}

impl StressTest {
    pub fn new(doc: &Document) -> Self {
        let graph = Graph::new(doc);
        let neighbours = graph::neighbours(&graph);
        let (exits, drawn) = graph::exits(graph.devices(), &neighbours);
        let own_ways = own_ways(graph.devices(), &neighbours);
        let has_vpn = drawn && neighbours.iter().flatten().any(|e| e.tunnel);
        let parts = (!drawn).then(|| {
            let parts = graph.components();
            let mut sizes = vec![0; parts.len()];
            parts.iter().for_each(|&part| sizes[part] += 1);
            (parts, sizes)
        });
        let ids: Vec<Id> = doc.devices.ids().cloned().collect();
        let alone = |d: &&&nexmap_model::Device| !doc.links.iter().any(|l| l.touches(&d.id));
        let only_racked =
            graph.devices().iter().filter(|d| d.is_parked()).filter(alone).map(|d| d.id.clone()).collect();
        Self {
            only_racked,
            positions: ids.iter().cloned().enumerate().map(|(i, id)| (id, i)).collect(),
            ids,
            wires: graph
                .links()
                .iter()
                .map(|l| Wire {
                    id: l.id.clone(),
                    tunnel: is_tunnel(l),
                    source: graph.position(l.source_id.as_str()),
                    target: graph.position(l.target_id.as_str()),
                })
                .collect(),
            neighbours,
            exits,
            own_ways,
            has_vpn,
            parts,
            theirs: graph.devices().iter().map(|d| is_at_provider(&d.device_type)).collect(),
        }
    }

    /// The devices that count as a way out.
    pub fn exits(&self) -> impl Iterator<Item = &Id> {
        self.exits.iter().map(|&i| &self.ids[i])
    }

    /// Fails `failed` and measures the result. Ids that are not in the design are
    /// ignored, and a target that is gone falls back to any exit.
    pub fn fail<'a>(&self, failed: impl IntoIterator<Item = &'a Id>, target: &Target) -> Blast {
        self.lose(failed, &self.neighbours, target)
    }

    /// The same with these links gone as well.
    pub fn without<'a>(
        &self,
        failed: impl IntoIterator<Item = &'a Id>,
        links: &HashSet<Id>,
        target: &Target,
    ) -> Blast {
        if links.is_empty() {
            return self.fail(failed, target);
        }
        let mut blast = self.lose(failed, &self.left_without(links), target);
        let cut = self.wires.iter().filter(|w| links.contains(&w.id)).map(|w| &w.id);
        blast.dead_links.extend(cut.cloned());
        blast.rerouted.retain(|id| !links.contains(id));
        blast
    }

    /// The same with these links gone and every device up: a cable that is cut, or all of a
    /// port channel.
    pub fn cut(&self, links: &HashSet<Id>, target: &Target) -> Blast {
        self.without([], links, target)
    }

    fn left_without(&self, links: &HashSet<Id>) -> Vec<Vec<Edge>> {
        // Two devices stay joined by whatever link is left between them.
        let mut left: HashMap<(usize, usize), Option<usize>> = HashMap::new();
        let pair = |w: &Wire| w.source.zip(w.target).map(|(a, b)| (a.min(b), a.max(b)));
        for wire in self.wires.iter().filter(|w| links.contains(&w.id)) {
            left.extend(pair(wire).map(|pair| (pair, None)));
        }
        for (i, wire) in self.wires.iter().enumerate().filter(|(_, w)| !links.contains(&w.id)) {
            if let Some(found) = pair(wire).and_then(|pair| left.get_mut(&pair)) {
                // As in [`graph::neighbours`], a VPN is the last to be taken.
                if found.is_none_or(|old| self.wires[old].tunnel && !wire.tunnel) {
                    *found = Some(i);
                }
            }
        }
        let mut neighbours = self.neighbours.clone();
        for &(a, b) in left.keys() {
            for (from, to) in [(a, b), (b, a)] {
                neighbours[from].retain_mut(|edge| {
                    let other = (edge.to == to).then(|| left[&(a, b)]);
                    if let Some(link) = other.flatten() {
                        (edge.link, edge.tunnel) = (link, self.wires[link].tunnel);
                    }
                    other != Some(None)
                });
            }
        }
        neighbours
    }

    /// What is lost when these devices are down and what is left is joined like this.
    fn lose<'a>(
        &self,
        failed: impl IntoIterator<Item = &'a Id>,
        joined: &[Vec<Edge>],
        target: &Target,
    ) -> Blast {
        let chosen = match target {
            Target::AnyExit => None,
            Target::Device(id) => self.positions.get(id).copied(),
        };
        let destinations = chosen.map_or_else(|| self.exits.clone(), |i| vec![i]);
        let mut down = vec![false; self.ids.len()];
        for id in failed {
            if let Some(&i) = self.positions.get(id) {
                down[i] = true;
            }
        }

        let before =
            self.walk_out(&self.neighbours, &destinations, &vec![false; down.len()], chosen.is_none());
        let left = match &self.parts {
            Some((parts, sizes)) if chosen.is_none() => self.larger_pieces(joined, parts, sizes, &down),
            _ => destinations.clone(),
        };
        let after = self.walk_out(joined, &left, &down, chosen.is_none());
        // Asked for the way to one device, it is about what is at a provider too.
        let counts = |i: usize| chosen.is_some() || !self.theirs[i];
        let lost = |i: usize| !down[i] && before.hops[i].is_some() && after.hops[i].is_none();
        let isolated = |i: usize| lost(i) && counts(i);
        let dead = |i: usize| down[i] || isolated(i);

        let mut blast = Blast {
            destinations: destinations.iter().map(|&i| self.ids[i].clone()).collect(),
            chosen: chosen.is_some(),
            undrawn: self.counted_on(joined, &down, chosen.is_none()),
            over_a_vpn: self.has_vpn && self.leans_on_a_vpn(joined, &down),
            ..Blast::default()
        };
        for (i, id) in self.ids.iter().enumerate() {
            let set = if down[i] {
                &mut blast.failed
            } else if before.hops[i].is_none() {
                if self.only_racked.contains(id) {
                    continue;
                }
                &mut blast.already_cut_off
            } else if isolated(i) {
                &mut blast.isolated
            } else {
                if lost(i) {
                    blast.theirs.insert(id.clone());
                }
                &mut blast.survived
            };
            set.insert(id.clone());
        }
        for wire in &self.wires {
            let ends = [wire.source, wire.target];
            if ends.into_iter().flatten().any(dead) {
                blast.dead_links.insert(wire.id.clone());
            } else if carries(&after, wire) && !carries(&before, wire) {
                blast.rerouted.insert(wire.id.clone());
            }
        }
        for link in self.detours(&before, &after) {
            blast.rerouted.insert(self.wires[link].id.clone());
        }
        blast
    }

    fn walk(
        &self,
        joined: &[Vec<Edge>],
        from: impl IntoIterator<Item = usize>,
        passes: impl Fn(usize) -> bool,
    ) -> Tree {
        graph::walk(self.ids.len(), |i| &joined[i], from, passes)
    }

    /// Where to measure from when there is no way out to measure to: the largest piece left
    /// of each part, if it is half of what is still up. One device on its own is no network. Single points of failure are
    /// defined the same way, in `nexmap_engine::health`.
    fn larger_pieces(
        &self,
        joined: &[Vec<Edge>],
        parts: &[usize],
        sizes: &[usize],
        down: &[bool],
    ) -> Vec<usize> {
        let ours = |piece: &[usize]| piece.iter().filter(|i| !self.theirs[**i]).count();
        let mut largest: Vec<Vec<usize>> = vec![Vec::new(); sizes.len()];
        let mut seen = down.to_vec();
        for start in 0..self.ids.len() {
            let mut piece = Vec::new();
            let mut stack = vec![start];
            while let Some(at) = stack.pop() {
                if !std::mem::replace(&mut seen[at], true) {
                    piece.push(at);
                    stack.extend(joined[at].iter().map(|e| e.to).filter(|&to| !seen[to]));
                }
            }
            let best = &mut largest[parts[start]];
            if ours(&piece) > ours(best) {
                *best = piece;
            }
        }
        let mut hub = vec![false; self.ids.len()];
        self.exits.iter().for_each(|&i| hub[i] = true);
        let mut from = Vec::new();
        let mut standing = vec![0; sizes.len()];
        (0..self.ids.len()).filter(|&i| !down[i] && !self.theirs[i]).for_each(|i| standing[parts[i]] += 1);
        for ((piece, &size), up) in largest.iter().zip(sizes).zip(standing) {
            // Whoever is still up. No half of them left together is no network any more.
            let own = ours(piece);
            if size < 2 || (own < 2 && size > 2 && piece.len() < size) || own * 2 < up {
                continue;
            }
            let hubs = piece.iter().copied().filter(|&i| hub[i]);
            let before = from.len();
            from.extend(hubs);
            if from.len() == before {
                let most = piece.iter().map(|&i| self.neighbours[i].len()).max();
                from.extend(piece.iter().copied().filter(|&i| Some(self.neighbours[i].len()) == most));
            }
        }
        from
    }

    /// The way out for each device that is not down. With `any`, whoever has a way of its own is no
    /// way out over a VPN.
    fn walk_out(&self, joined: &[Vec<Edge>], to: &[usize], down: &[bool], any: bool) -> Tree {
        if !any || !self.has_vpn || self.own_ways.is_empty() {
            return self.walk_without(joined, to, down);
        }
        let (own, lines): (Vec<usize>, Vec<usize>) = to.iter().partition(|i| self.own_ways.contains(i));
        let mut out = self.walk_without(joined, &lines, down);
        let near = self.walk_without(&self.by_themselves(joined), &own, down);
        let is_shorter = |a: Option<usize>, b: Option<usize>| a.is_some() && (b.is_none() || a < b);
        for i in 0..out.hops.len() {
            if is_shorter(near.hops[i], out.hops[i]) {
                (out.hops[i], out.back[i]) = (near.hops[i], near.back[i]);
            }
        }
        out
    }

    /// What is joined without the VPNs.
    fn by_themselves(&self, joined: &[Vec<Edge>]) -> Vec<Vec<Edge>> {
        joined.iter().map(|own| own.iter().filter(|e| !e.tunnel).copied().collect()).collect()
    }

    /// The ways out of which nobody has drawn the line and that others get out by now, after they
    /// had one that is drawn.
    fn counted_on(&self, joined: &[Vec<Edge>], down: &[bool], any: bool) -> Vec<Id> {
        if !any
            || self.own_ways.is_empty()
            || !down.contains(&true) && std::ptr::eq(joined, &*self.neighbours)
        {
            return Vec::new();
        }
        let lines: Vec<usize> = self.exits.iter().copied().filter(|i| !self.own_ways.contains(i)).collect();
        let line = self.walk_without(joined, &lines, down);
        let near = self.by_themselves(joined);
        let is_needed = |way: &&usize| {
            let own = self.walk_without(&near, &[**way], down);
            (0..own.hops.len()).any(|i| i != **way && own.hops[i].is_some() && line.hops[i].is_none())
        };
        self.own_ways.iter().filter(is_needed).map(|i| self.ids[*i].clone()).collect()
    }

    /// Whether a VPN is still counted on of which one end had a way out by itself and has none now.
    fn leans_on_a_vpn(&self, joined: &[Vec<Edge>], down: &[bool]) -> bool {
        let up = vec![false; down.len()];
        let had = self.walk_without(&self.by_themselves(&self.neighbours), &self.exits, &up);
        let has = self.walk_without(&self.by_themselves(joined), &self.exits, down);
        let lost = |i: usize| had.hops[i].is_some() && has.hops[i].is_none();
        let mut ends = joined.iter().enumerate().flat_map(|(i, own)| own.iter().map(move |e| (i, e)));
        ends.any(|(i, e)| e.tunnel && !down[i] && !down[e.to] && lost(i))
    }

    fn walk_without(&self, joined: &[Vec<Edge>], destinations: &[usize], down: &[bool]) -> Tree {
        let mut tree = self.walk(joined, destinations.iter().copied().filter(|&i| !down[i]), |i| !down[i]);
        // A failed device can be arrived at but never passed, so it only needs erasing.
        for (hops, _) in tree.hops.iter_mut().zip(down).filter(|(_, down)| **down) {
            *hops = None;
        }
        tree
    }

    /// The whole new path of every survivor whose way out got longer, so the detour
    /// shows from end to end and not as one lone hop.
    fn detours(&self, before: &Tree, after: &Tree) -> Vec<usize> {
        let mut links = Vec::new();
        let mut traced = vec![false; self.ids.len()];
        for start in 0..self.ids.len() {
            if after.hops[start] <= before.hops[start] || before.hops[start].is_none() {
                continue;
            }
            let mut at = start;
            // Paths merge as they near the exit; stopping there keeps this linear.
            while !std::mem::replace(&mut traced[at], true) {
                let Some(edge) = after.back[at] else { break };
                links.push(edge.link);
                at = edge.to;
            }
        }
        links
    }
}

/// Whether a link lies on some shortest path to a destination.
fn carries(tree: &Tree, wire: &Wire) -> bool {
    let hops = |end: Option<usize>| end.and_then(|i| tree.hops[i]);
    match (hops(wire.source), hops(wire.target)) {
        (Some(a), Some(b)) => a.abs_diff(b) == 1,
        _ => false,
    }
}

/// One-off stress test. Use [`StressTest`] when asking about the same design again.
pub fn stress_test<'a>(doc: &Document, failed: impl IntoIterator<Item = &'a Id>, target: &Target) -> Blast {
    StressTest::new(doc).fail(failed, target)
}

impl Blast {
    /// The result in one sentence, with the counts behind it.
    pub fn verdict(&self, doc: &Document) -> Verdict {
        let names: Vec<&str> = self
            .destinations
            .iter()
            .filter_map(|id| doc.devices.get(id.as_str()))
            .map(display_name)
            .collect();
        let first = names.first().copied();
        let place = if self.chosen { first.unwrap_or("the destination") } else { "the network" };
        let destination = match (self.chosen, names.as_slice()) {
            (true, _) => place.to_owned(),
            (false, []) => "Nothing yet. Draw a link first".to_owned(),
            (false, names) => {
                let more = names.len().saturating_sub(3);
                let more = if more > 0 { format!(" and {more} more") } else { String::new() };
                format!("Any exit: {}{more}", names[..names.len().min(3)].join(", "))
            }
        };
        let (lost, already) = (self.isolated.len(), self.already_cut_off.len());
        if self.failed.is_empty() {
            let counts = match already {
                0 => String::new(),
                n => format!("{} already cut off from {place}", plural(n, "device")),
            };
            let sentence = "Click any device to fail it and see what loses its connection.".to_owned();
            return Verdict { tone: Tone::Idle, sentence, counts, destination };
        }

        let mut counts = format!("{} failed, {lost} newly cut off", self.failed.len());
        if already > 0 {
            counts.push_str(&format!(", {already} already cut off"));
        }
        let theirs = more_at_a_provider(self.theirs.len());
        let (tone, sentence) = if self.destinations.is_empty() {
            (Tone::Idle, "There is no network to measure yet. Link some devices first.".to_owned())
        } else if self.destinations.iter().all(|id| self.failed.contains(id)) {
            let (what, whose) = if self.chosen { (place, "path to it") } else { ("Every exit", "way out") };
            (Tone::Danger, format!("{what} is down: {} lost their {whose}.{theirs}", plural(lost, "device")))
        } else if lost > 0 {
            (Tone::Danger, format!("{} isolated: no path to {place}.{theirs}", plural(lost, "device")))
        } else if !self.theirs.is_empty() {
            let theirs = self.theirs.len();
            let said = format!("No device of yours lost its path to {place}. {theirs} at a provider did.");
            (Tone::Idle, said)
        } else {
            (Tone::Safe, format!("Holding: nothing lost its path to {place}."))
        };
        let sentence = match self.rerouted.len() {
            0 => sentence,
            n => format!("{sentence} Traffic now uses {}.", plural(n, "backup link")),
        };
        let name = |id: &Id| doc.devices.get(id.as_str()).map(display_name);
        let undrawn: Vec<&str> = self.undrawn.iter().filter_map(name).collect();
        let granted = undrawn_lines(&undrawn).into_iter().chain(self.over_a_vpn.then(|| OVER_A_VPN.into()));
        let sentence = granted.fold(sentence, |said, more| format!("{said} {more}"));
        Verdict { tone, sentence, counts, destination }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::*;

    fn fail(doc: &Document, failed: &str) -> Blast {
        stress_test(doc, &ids(failed), &Target::AnyExit)
    }

    fn fail_to(doc: &Document, failed: &str, to: &str) -> Blast {
        stress_test(doc, &ids(failed), &Target::Device(to.into()))
    }

    fn chain() -> Document {
        design("isp:ISP router:R1 switch:SW1 end-user:PC", "ISP-R1 R1-SW1 SW1-PC")
    }

    #[test]
    fn everything_behind_a_failed_device_is_isolated() {
        let blast = fail(&chain(), "R1");
        assert_eq!(blast.isolated, ids("SW1 PC"));
        assert_eq!(blast.survived, ids("ISP"));
        assert_eq!(blast.dead_links.len(), 3);
    }

    #[test]
    fn a_hub_with_no_edge_device_stands_in_as_the_core() {
        let doc = design("switch:HUB end-user:A end-user:B end-user:C", "HUB-A HUB-B HUB-C");
        assert_eq!(fail(&doc, "HUB").isolated, ids("A B C"));
        // Two equal cores: losing one is not an outage.
        let pair = design("switch:X switch:Y server:A server:B", "X-A X-B Y-A Y-B");
        assert!(fail(&pair, "X").isolated.is_empty());
    }

    #[test]
    fn redundant_uplinks_survive_losing_one_but_not_both() {
        let doc = design("isp:I1 isp:I2 switch:CORE server:SRV", "I1-CORE I2-CORE CORE-SRV");
        let one = fail(&doc, "I1");
        assert!(one.isolated.is_empty());
        assert!(one.rerouted.is_empty(), "both uplinks were already in use");
        assert_eq!(fail(&doc, "I1 I2").isolated, ids("CORE SRV"));
    }

    #[test]
    fn the_whole_detour_lights_up() {
        let doc = design("router:R switch:A server:C switch:X switch:Y", "R-A A-C R-X X-Y Y-C");
        let blast = fail(&doc, "A");
        assert!(blast.isolated.is_empty());
        assert_eq!(blast.rerouted, ids("R-X X-Y Y-C"));
        assert_eq!(
            blast.verdict(&doc).sentence,
            "Holding: nothing lost its path to the network. Traffic now uses 3 backup links."
        );
    }

    #[test]
    fn devices_already_cut_off_are_counted_apart() {
        let doc = design("isp:ISP switch:SW server:S server:LONE", "ISP-SW S-SW");
        let blast = fail(&doc, "SW");
        assert_eq!(blast.isolated, ids("S"));
        assert_eq!(blast.already_cut_off, ids("LONE"));
        assert_eq!(blast.verdict(&doc).counts, "1 failed, 1 newly cut off, 1 already cut off");
    }

    #[test]
    fn gear_that_is_only_in_a_rack_is_not_cut_off() {
        let mut doc = design("isp:ISP switch:SW server:S ups:UPS switch:SW2", "ISP-SW S-SW SW2-SW");
        for id in ["UPS", "SW2"] {
            doc.devices.update(id, |d| (d.x, d.y) = (-9999., -9999.));
        }
        let blast = fail(&doc, "SW");
        assert_eq!((blast.already_cut_off.len(), blast.isolated.clone()), (0, ids("S SW2")));
        assert_eq!(blast.verdict(&doc).counts, "1 failed, 2 newly cut off");
    }

    #[test]
    fn a_firewall_behind_a_dead_provider_is_not_an_exit() {
        let doc = chain();
        let blast = fail(&doc, "ISP");
        assert_eq!(blast.destinations, [Id::from("ISP")]);
        let verdict = blast.verdict(&doc);
        assert_eq!(verdict.sentence, "Every exit is down: 3 devices lost their way out.");
        assert_eq!((verdict.tone, verdict.destination.as_str()), (Tone::Danger, "Any exit: ISP"));
    }

    #[test]
    fn a_modem_beside_a_drawn_provider_is_not_an_exit() {
        let doc = design("isp:ISP modem:ONT modem:DSL firewall:FW", "ISP-ONT ONT-FW DSL-FW");
        let blast = fail(&doc, "");
        assert_eq!(blast.destinations, [Id::from("ISP")]);
    }

    /// A satellite terminal has a way of its own, unless the line comes through it. Whoever counts on
    /// it is told that nobody has drawn that line.
    #[test]
    fn a_dish_beside_the_line_is_a_second_way_out() {
        let two = "isp:ISP router:R1 satellite-terminal:DISH switch:SW end-user:PC";
        let doc = design(two, "ISP-R1 R1-DISH R1-SW SW-PC");
        let holds = fail(&doc, "ISP");
        assert!(holds.isolated.is_empty());
        assert_eq!(
            holds.verdict(&doc).sentence,
            "Holding: nothing lost its path to the network. The line behind DISH is not drawn. NexMap takes it that it works."
        );
        // Where the line itself still leads out, nothing hangs on that.
        assert!(!fail(&doc, "SW").verdict(&doc).sentence.contains("not drawn"));
        // A media converter only passes the line on, and a switch is a network of its own.
        let through = "isp:ISP media-converter:BOX satellite-terminal:DISH router:R1";
        assert_eq!(fail(&design(through, "ISP-BOX BOX-DISH DISH-R1"), "ISP").isolated, ids("BOX DISH R1"));
        let behind = "isp:ISP switch:BOX satellite-terminal:DISH router:R1";
        assert!(fail(&design(behind, "ISP-BOX BOX-DISH DISH-R1"), "ISP").isolated.is_empty());
    }

    #[test]
    fn a_part_with_no_internet_keeps_its_router_as_the_exit() {
        let doc = design("isp:ISP router:R1 router:R2 nas:NAS", "ISP-R1 R2-NAS");
        assert_eq!(fail(&doc, "R2").isolated, ids("NAS"));
    }

    #[test]
    fn the_chosen_destination_changes_the_answer() {
        let doc = chain();
        let router = fail_to(&doc, "ISP", "R1");
        assert!(router.isolated.is_empty());
        assert_eq!(router.verdict(&doc).sentence, "Holding: nothing lost its path to R1.");
        let isp = fail_to(&doc, "R1", "ISP");
        assert_eq!(isp.verdict(&doc).sentence, "2 devices isolated: no path to ISP.");
        let itself = fail_to(&doc, "ISP", "ISP");
        assert_eq!(itself.verdict(&doc).sentence, "ISP is down: 3 devices lost their path to it.");
        assert_eq!(fail_to(&doc, "ISP", "gone"), fail(&doc, "ISP"));
    }

    /// It runs on there. Asked who still reaches it, it is about both ends all the same.
    #[test]
    fn what_stands_at_a_provider_is_not_isolated() {
        let doc = design("isp:ISP firewall:FW switch:SW managed-db:DB", "ISP-FW FW-SW FW-DB");
        let blast = fail(&doc, "FW");
        assert_eq!((blast.isolated, blast.survived), (ids("SW"), ids("ISP DB")));
        assert_eq!(fail_to(&doc, "FW", "SW").isolated, ids("ISP DB"));
    }

    /// Whoever sees only a number would take the rest for safe.
    #[test]
    fn what_a_provider_has_is_named_when_it_loses_its_path() {
        let doc = design(
            "isp:ISP firewall:FW switch:SW server:SRV managed-db:DB serverless:FN",
            "ISP-FW FW-SW SW-SRV FW-DB DB-FN",
        );
        let said = |failed: &str, target: Option<&str>| match target {
            Some(to) => fail_to(&doc, failed, to).verdict(&doc).sentence,
            None => fail(&doc, failed).verdict(&doc).sentence,
        };
        assert_eq!(
            said("FW", None),
            "2 devices isolated: no path to the network. 2 more at a provider are not counted."
        );
        assert_eq!(said("DB", None), "No device of yours lost its path to the network. 1 at a provider did.");
        assert_eq!(
            said("ISP", None),
            "Every exit is down: 3 devices lost their way out. 2 more at a provider are not counted."
        );
        assert_eq!(said("SW", None), "1 device isolated: no path to the network.");
        // Asked for the way to one device, they are counted with the others.
        assert_eq!(said("FW", Some("ISP")), "4 devices isolated: no path to ISP.");
        let points = nexmap_engine::health::single_points(&doc);
        assert_eq!((points[0].isolates, points[0].theirs), (2, 2));
        let report = nexmap_engine::analyze_health(&doc);
        assert_eq!(
            report.issues[0].message,
            "FW is a single point of failure. Losing it cuts off 2 devices. 2 more at a provider are not counted."
        );
    }

    #[test]
    fn nothing_failed_is_idle_and_an_empty_design_is_not_a_success() {
        let doc = chain();
        assert_eq!(fail(&doc, "").verdict(&doc).tone, Tone::Idle);
        assert_eq!(fail(&doc, "ghost").verdict(&doc).tone, Tone::Idle);
        let unlinked = design("switch:A switch:B", "");
        assert_eq!(fail(&unlinked, "A").verdict(&unlinked).tone, Tone::Idle);
    }

    #[test]
    fn agrees_with_a_plain_search_on_random_designs() {
        let mut random = Random(9);
        let types = ["switch", "switch", "server", "router", "firewall", "isp", "modem"];
        for case in 0..200 {
            let mut doc = Document::new("Random");
            let n = 2 + random.below(14);
            for i in 0..n {
                add(&mut doc, (*random.pick(&types)).into(), &format!("d{i}"));
            }
            for l in 0..random.below(n * 2) {
                let (a, b) = (random.below(n), random.below(n));
                join_with(&mut doc, &format!("d{a}"), &format!("d{b}"), |k| k.id = format!("l{l}").into());
            }
            let failed: HashSet<Id> =
                (0..1 + random.below(2)).map(|_| format!("d{}", random.below(n)).into()).collect();
            let blast = stress_test(&doc, &failed, &Target::AnyExit);
            let reach = |down: &HashSet<Id>| {
                let mut seen: HashSet<Id> =
                    blast.destinations.iter().filter(|d| !down.contains(*d)).cloned().collect();
                loop {
                    let more: Vec<Id> = doc
                        .links
                        .iter()
                        .flat_map(|l| [(&l.source_id, &l.target_id), (&l.target_id, &l.source_id)])
                        .filter(|(a, b)| seen.contains(*a) && !seen.contains(*b) && !down.contains(*b))
                        .map(|(_, b)| b.clone())
                        .collect();
                    if more.is_empty() {
                        return seen;
                    }
                    seen.extend(more);
                }
            };
            let (before, after) = (reach(&HashSet::new()), reach(&failed));
            let lost: HashSet<Id> =
                before.difference(&after).filter(|id| !failed.contains(*id)).cloned().collect();
            assert_eq!(blast.isolated, lost, "case {case}");
            assert_eq!(blast.survived, after, "case {case}");
        }
    }
}
