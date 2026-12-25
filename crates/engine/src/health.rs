//! How well a design copes with failures.
//!
//! The report is linear in devices and links. Path redundancy between two
//! devices costs more, so it is a separate question.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use nexmap_model::{DeviceType, Document, Id, LinkMode};

use crate::{
    graph::{Edge, Graph},
    issue::{Code, Issue},
    topology::display_name,
};

#[derive(Clone, Debug, PartialEq)]
pub struct HealthReport {
    pub issues: Vec<Issue>,
    /// Topology soundness, 0 to 100.
    pub score: u8,
    /// Devices whose loss would split the network.
    pub single_points: Vec<Id>,
    /// Links whose loss alone would split the network.
    pub critical_links: Vec<Id>,
    /// Links that disagree with others in their port-channel.
    pub conflicting_links: Vec<Id>,
    /// Separate pieces of the network, not counting unlinked devices.
    pub segments: usize,
    /// Some links were guessed from a scan, so read the rest with care.
    pub scan_derived: bool,
}

/// Scores the design and lists the risks that lower the score.
pub fn analyze_health(document: &Document) -> HealthReport {
    let graph = Graph::new(document);
    let devices = graph.devices();
    let cuts = find_cuts(graph.all_edges(), 0..devices.len());

    let mut issues = Vec::new();
    let mut single_points = Vec::new();
    for (device, _) in devices.iter().zip(&cuts.splits).filter(|(_, splits)| **splits) {
        single_points.push(device.id.clone());
        let message =
            format!("{} is a single point of failure. Losing it splits the network.", display_name(device));
        issues.push(Issue::new(Code::SinglePointOfFailure, message, [&device.id]));
    }

    let components = graph.components();
    let segments = (0..devices.len())
        .filter(|&i| !graph.edges(i).is_empty())
        .map(|i| components[i])
        .collect::<HashSet<_>>();
    let segments = segments.len();
    if segments > 1 {
        let message = format!("The network is in {segments} separate pieces with no path between them.");
        issues.push(Issue::new(Code::Fragmented, message, []));
    }

    let conflicts = conflicting_bundles(document);
    let score = 100usize
        .saturating_sub(single_points.len().saturating_mul(8))
        .saturating_sub(conflicts.len().saturating_mul(5))
        .saturating_sub(if segments > 1 { 10 } else { 0 });
    let conflicting_links = conflicts.iter().flat_map(|issue| issue.objects.clone()).collect();
    issues.extend(conflicts);

    let guessed: Vec<_> = document.links.iter().filter(|l| l.inferred == Some(true)).map(|l| &l.id).collect();
    let scan_derived = !guessed.is_empty();
    if scan_derived {
        let message = "Some links were guessed from a scan, not confirmed by cabling. Failures and redundancy may look different in reality.";
        issues.push(Issue::new(Code::ScanDerived, message, guessed));
    }

    HealthReport {
        issues,
        score: score as u8,
        single_points,
        critical_links: cuts.bridges.iter().map(|&link| graph.links()[link].id.clone()).collect(),
        conflicting_links,
        segments,
        scan_derived,
    }
}

/// Links of one port-channel must agree on VLANs and mode, or the bundle does
/// not come up. Links side by side without one may well differ on purpose.
fn conflicting_bundles(document: &Document) -> Vec<Issue> {
    let mut bundles: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for link in document.links.iter() {
        let Some(name) = link.lacp.as_deref().map(str::trim).filter(|name| !name.is_empty()) else {
            continue;
        };
        if link.source_id == link.target_id {
            continue;
        }
        let (a, b) = (&link.source_id, &link.target_id);
        bundles.entry((a.min(b), a.max(b), name.to_lowercase())).or_default().push(link);
    }
    let mut issues = Vec::new();
    for links in bundles.into_values().filter(|links| links.len() > 1) {
        let vlans: HashSet<String> = links
            .iter()
            .filter_map(|l| l.vlan.as_deref())
            .map(|v| v.split_whitespace().collect::<String>())
            .filter(|v| !v.is_empty())
            .collect();
        let modes: HashSet<&LinkMode> = links.iter().filter_map(|l| l.mode.as_ref()).collect();
        let subject = match (vlans.len() > 1, modes.len() > 1) {
            (true, _) => "which VLANs they carry",
            (_, true) => "access or trunk mode",
            _ => continue,
        };
        let name = links[0].lacp.as_deref().unwrap_or_default().trim();
        let message = format!("The links in port-channel {name} disagree on {subject}.");
        issues.push(Issue::new(Code::ConflictingParallelLinks, message, links.iter().map(|l| &l.id)));
    }
    issues
}

/// A device others depend on to reach the way out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SinglePoint {
    pub device: Id,
    /// How many other devices lose the network with it.
    pub isolates: usize,
}

/// Devices whose failure cuts others off from every way out of the network,
/// worst first. This is stricter about direction than [`analyze_health`]: a
/// device beyond the edge is not cut off by losing the edge.
pub fn single_points(document: &Document) -> Vec<SinglePoint> {
    single_points_in(&Graph::new(document))
}

pub(crate) fn single_points_in(graph: &Graph) -> Vec<SinglePoint> {
    let isolates = cut_off_by_each(graph, graph.all_edges().to_vec());
    let mut points: Vec<_> = graph
        .devices()
        .iter()
        .zip(isolates)
        .filter(|(_, isolates)| *isolates > 0)
        .map(|(device, isolates)| SinglePoint { device: device.id.clone(), isolates })
        .collect();
    points.sort_by(|a, b| b.isolates.cmp(&a.isolates).then_with(|| a.device.cmp(&b.device)));
    points
}

/// How many single points of failure there would be with one device gone.
pub(crate) fn weak_points_without(graph: &Graph, gone: usize) -> usize {
    let mut edges = graph.all_edges().to_vec();
    if let Some(own) = edges.get_mut(gone) {
        for edge in std::mem::take(own) {
            edges[edge.to].retain(|e| e.to != gone);
        }
    }
    cut_off_by_each(graph, edges).into_iter().filter(|n| *n > 0).count()
}

/// How many devices each device cuts off from every exit when it fails.
fn cut_off_by_each(graph: &Graph, mut edges: Vec<Vec<Edge>>) -> Vec<usize> {
    let exits = exits(graph, &edges);
    let root = graph.devices().len();
    if exits.is_empty() {
        return vec![0; root];
    }
    // Joining every exit to one extra root turns "cut off from all exits" into
    // the ordinary cut-vertex question.
    edges.push(Vec::with_capacity(exits.len()));
    for (i, exit) in exits.into_iter().enumerate() {
        let link = graph.links().len() + i;
        edges[root].push(Edge { to: exit, link });
        edges[exit].push(Edge { to: root, link });
    }
    let mut isolates = find_cuts(&edges, [root]).isolates;
    isolates.truncate(root);
    isolates
}

/// Where the network ends: devices that lead outside, or without any, the
/// best-connected ones.
fn exits(graph: &Graph, edges: &[Vec<Edge>]) -> Vec<usize> {
    let linked: Vec<usize> = (0..graph.devices().len()).filter(|&i| !edges[i].is_empty()).collect();
    let leads_out: Vec<usize> =
        linked.iter().copied().filter(|&i| is_exit(&graph.devices()[i].device_type)).collect();
    if !leads_out.is_empty() {
        return leads_out;
    }
    let degree = |i: &usize| edges[*i].iter().map(|e| e.to).collect::<HashSet<_>>().len();
    let degrees: Vec<usize> = linked.iter().map(degree).collect();
    let most = degrees.iter().copied().max().unwrap_or(0);
    linked.into_iter().zip(degrees).filter(|(_, degree)| *degree == most).map(|(i, _)| i).collect()
}

fn is_exit(kind: &DeviceType) -> bool {
    use DeviceType::*;
    matches!(
        kind,
        Isp | Modem
            | Ont
            | SatelliteTerminal
            | InternetGateway
            | NatGateway
            | VpnGateway
            | Router
            | SdwanEdge
            | CellularRouter
            | Firewall
            | LoadBalancer
    )
}

struct Cuts {
    /// Whether losing the device splits its piece of the network.
    splits: Vec<bool>,
    /// Devices cut off from the search's starting point by losing this one.
    isolates: Vec<usize>,
    /// Links whose loss alone splits the network, in document order.
    bridges: Vec<usize>,
}

/// Tarjan's low-link search. Keeps its own stack: a long daisy chain would
/// overflow the real one.
fn find_cuts(edges: &[Vec<Edge>], starts: impl IntoIterator<Item = usize>) -> Cuts {
    struct Visit {
        device: usize,
        /// The link it was reached by; `usize::MAX` at a start.
        via: usize,
        next: usize,
        size: usize,
        children: usize,
    }
    const UNSEEN: usize = usize::MAX;

    let mut found = vec![UNSEEN; edges.len()];
    let mut low = vec![UNSEEN; edges.len()];
    let mut cuts =
        Cuts { splits: vec![false; edges.len()], isolates: vec![0; edges.len()], bridges: Vec::new() };
    let mut time = 0;
    let mut stack: Vec<Visit> = Vec::new();
    for start in starts {
        if found[start] != UNSEEN {
            continue;
        }
        let mut enter = |stack: &mut Vec<Visit>, found: &mut [usize], low: &mut [usize], device, via| {
            found[device] = time;
            low[device] = time;
            time += 1;
            stack.push(Visit { device, via, next: 0, size: 1, children: 0 });
        };
        enter(&mut stack, &mut found, &mut low, start, usize::MAX);
        while let Some(visit) = stack.last_mut() {
            let device = visit.device;
            if let Some(edge) = edges[device].get(visit.next) {
                visit.next += 1;
                if edge.link == visit.via {
                    continue;
                }
                if found[edge.to] == UNSEEN {
                    visit.children += 1;
                    enter(&mut stack, &mut found, &mut low, edge.to, edge.link);
                } else {
                    low[device] = low[device].min(found[edge.to]);
                }
                continue;
            }
            let Some(done) = stack.pop() else { break };
            let Some(parent) = stack.last_mut() else {
                cuts.splits[device] = done.children > 1;
                break;
            };
            parent.size += done.size;
            low[parent.device] = low[parent.device].min(low[device]);
            if low[device] > found[parent.device] {
                cuts.bridges.push(done.via);
            }
            if parent.via != usize::MAX && low[device] >= found[parent.device] {
                cuts.splits[parent.device] = true;
                cuts.isolates[parent.device] += done.size;
            }
        }
    }
    cuts.bridges.sort_unstable();
    cuts
}

/// "If one cable fails, can these two still talk?"
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PathRedundancy {
    /// Paths that share no link. 0 when there is no path at all.
    pub paths: usize,
    /// With exactly one path, the links whose loss alone separates the two, in
    /// order from the first device.
    pub critical_links: Vec<Id>,
}

/// Counts independent paths between two devices. Too slow to run on every edit
/// of a very large design; ask it when the person does.
pub fn path_redundancy(document: &Document, from: &str, to: &str) -> PathRedundancy {
    let graph = Graph::new(document);
    let (Some(from), Some(to)) = (graph.position(from), graph.position(to)) else {
        return PathRedundancy::default();
    };
    if from == to {
        return PathRedundancy::default();
    }
    // Each link carries one path. `flow` holds the device it is leaving, so a
    // later path may cancel it by crossing the other way.
    let mut flow: HashMap<usize, usize> = HashMap::new();
    let mut paths = 0;
    let mut first_path = Vec::new();
    while let Some(path) =
        shortest_path(&graph, from, to, |device, edge| flow.get(&edge.link) != Some(&device))
    {
        for &(device, link) in &path {
            match flow.get(&link) {
                Some(_) => flow.remove(&link),
                None => flow.insert(link, device),
            };
        }
        if paths == 0 {
            first_path = path;
        }
        paths += 1;
    }
    let mut critical_links = Vec::new();
    if paths == 1 {
        // A link separates the pair exactly when it is on this path and a bridge.
        let bridges = find_cuts(graph.all_edges(), [from]).bridges;
        critical_links = first_path
            .iter()
            .filter(|(_, link)| bridges.binary_search(link).is_ok())
            .map(|&(_, link)| graph.links()[link].id.clone())
            .collect();
    }
    PathRedundancy { paths, critical_links }
}

/// The shortest way over allowed edges, as each device left and the link taken.
fn shortest_path(
    graph: &Graph,
    from: usize,
    to: usize,
    allowed: impl Fn(usize, &Edge) -> bool,
) -> Option<Vec<(usize, usize)>> {
    let mut reached_by: Vec<Option<(usize, usize)>> = vec![None; graph.devices().len()];
    let mut queue = VecDeque::from([from]);
    while let Some(device) = queue.pop_front() {
        for edge in graph.edges(device).iter().filter(|edge| allowed(device, edge)) {
            if edge.to == from || reached_by[edge.to].is_some() {
                continue;
            }
            reached_by[edge.to] = Some((device, edge.link));
            if edge.to == to {
                let mut path = Vec::new();
                let mut at = to;
                while let Some(step) = reached_by[at] {
                    path.push(step);
                    at = step.0;
                }
                path.reverse();
                return Some(path);
            }
            queue.push_back(edge.to);
        }
    }
    None
}

#[cfg(test)]
mod tests;
