//! Walks over the drawn network, shared by the path check and the stress test.

use std::collections::VecDeque;

use nexmap_engine::graph::{Edge, Graph};
use nexmap_engine::topology::expects_logical_links;
use nexmap_model::{Device, DeviceType};

/// Each device's neighbours once, however many links join them, with the first of
/// those links. A VPN is only taken where nothing else joins the two.
pub(crate) fn neighbours(graph: &Graph) -> Vec<Vec<Edge>> {
    let mut seen_by = vec![(usize::MAX, 0); graph.devices().len()];
    (0..graph.devices().len())
        .map(|from| {
            let mut out: Vec<Edge> = Vec::new();
            for edge in graph.edges(from) {
                let seen = &mut seen_by[edge.to];
                if seen.0 != from {
                    *seen = (from, out.len());
                    out.push(*edge);
                } else if out[seen.1].tunnel && !edge.tunnel {
                    out[seen.1] = *edge;
                }
            }
            out
        })
        .collect()
}

/// How far each device is from the nearest source, and how it was reached.
pub(crate) struct Tree {
    pub hops: Vec<Option<usize>>,
    /// The edge back towards the source.
    pub back: Vec<Option<Edge>>,
}

/// Breadth-first walk. Every device can be arrived at, but only sources and those
/// `passes` accepts are walked through.
pub(crate) fn walk<'g>(
    devices: usize,
    edges: impl Fn(usize) -> &'g [Edge],
    sources: impl IntoIterator<Item = usize>,
    passes: impl Fn(usize) -> bool,
) -> Tree {
    let mut tree = Tree { hops: vec![None; devices], back: vec![None; devices] };
    let mut queue = VecDeque::new();
    for s in sources {
        if tree.hops[s].is_none() {
            tree.hops[s] = Some(0);
            queue.push_back(s);
        }
    }
    while let Some(at) = queue.pop_front() {
        let hops = tree.hops[at].unwrap_or(0);
        if hops > 0 && !passes(at) {
            continue;
        }
        for edge in edges(at) {
            if tree.hops[edge.to].is_none() {
                tree.hops[edge.to] = Some(hops + 1);
                tree.back[edge.to] = Some(Edge { to: at, ..*edge });
                queue.push_back(edge.to);
            }
        }
    }
    tree
}

/// How many paths between two devices share no link: the number of cuts it takes
/// to part them. Only devices `usable` accepts count as being on a path.
pub(crate) fn disjoint_paths(graph: &Graph, from: usize, to: usize, usable: impl Fn(usize) -> bool) -> usize {
    if from == to {
        return 0;
    }
    // Unit flow per link: which end it leaves from, if it carries any. Pushing back
    // along a used link cancels it, which is what makes the count exact.
    let mut flow_from: Vec<Option<usize>> = vec![None; graph.links().len()];
    let mut paths = 0;
    loop {
        let mut back: Vec<Option<Edge>> = vec![None; graph.devices().len()];
        let mut queue = VecDeque::from([from]);
        'search: while let Some(at) = queue.pop_front() {
            for edge in graph.edges(at) {
                if edge.to == from
                    || back[edge.to].is_some()
                    || flow_from[edge.link] == Some(at)
                    || !(edge.to == to || usable(edge.to))
                {
                    continue;
                }
                back[edge.to] = Some(Edge { to: at, ..*edge });
                if edge.to == to {
                    break 'search;
                }
                queue.push_back(edge.to);
            }
        }
        if back[to].is_none() {
            return paths;
        }
        let mut at = to;
        while let Some(edge) = back[at] {
            flow_from[edge.link] = match flow_from[edge.link] {
                None => Some(edge.to),
                Some(_) => None,
            };
            at = edge.to;
        }
        paths += 1;
    }
}

/// How clearly a type marks the edge of the network. 0 means it does not.
fn egress_rank(device_type: &DeviceType) -> u8 {
    match device_type {
        DeviceType::Isp => 7,
        DeviceType::Cloud => 6,
        // The modem is the hand-off to the provider: the edge when none is drawn.
        DeviceType::Modem | DeviceType::Ont | DeviceType::SatelliteTerminal | DeviceType::InternetGateway => {
            5
        }
        DeviceType::NatGateway => 4,
        DeviceType::VpnGateway => 3,
        DeviceType::Router | DeviceType::SdwanEdge | DeviceType::CellularRouter => 2,
        // A load balancer is the way in to an application drawn on its own.
        DeviceType::Firewall | DeviceType::LoadBalancer => 1,
        _ => 0,
    }
}

/// Where the design meets the outside world, best first, and whether it draws that: the
/// exits that single points of failure go by. A design that draws none is measured from the
/// best-connected devices of each part.
pub(crate) fn exits(devices: &[&Device], neighbours: &[Vec<Edge>]) -> (Vec<usize>, bool) {
    let mut exits = nexmap_engine::health::exits(devices, neighbours);
    let drawn = !exits.is_empty();
    if !drawn {
        let mut seen = vec![false; devices.len()];
        for start in (0..devices.len()).filter(|&i| !neighbours[i].is_empty()) {
            let (mut part, mut stack) = (Vec::new(), vec![start]);
            while let Some(at) = stack.pop() {
                if !std::mem::replace(&mut seen[at], true) {
                    part.push(at);
                    stack.extend(neighbours[at].iter().map(|e| e.to).filter(|&to| !seen[to]));
                }
            }
            let most = part.iter().map(|&i| neighbours[i].len()).max().unwrap_or(0);
            exits.extend(part.into_iter().filter(|&i| neighbours[i].len() == most));
        }
    }
    exits.sort_by(|&a, &b| {
        egress_rank(&devices[b].device_type)
            .cmp(&egress_rank(&devices[a].device_type))
            .then_with(|| devices[a].id.cmp(&devices[b].id))
    });
    (exits, drawn)
}

/// Whether traffic can pass through a device. A patch panel is passive but does
/// pass it on when someone draws a link through one.
pub(crate) fn carries_traffic(device: &Device) -> bool {
    device.device_type == DeviceType::PatchPanel || expects_logical_links(device)
}
