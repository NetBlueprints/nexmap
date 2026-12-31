//! The network as numbered devices and links, for anything that walks it.

use std::collections::HashMap;

use nexmap_model::{Device, Document, Link};

use crate::topology::{carries_network, is_tunnel};

/// One end of a link, seen from the device it leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge {
    /// Position of the device at the other end.
    pub to: usize,
    /// Position of the link in [`Graph::links`].
    pub link: usize,
    /// It is a VPN: it goes over the lines at both ends, and is no way of its own.
    pub tunnel: bool,
}

/// Devices and links by position, which is their order in the document.
///
/// Links from a device to itself, or to a device that is gone, are not edges, and neither are those
/// that no network goes over, such as a console.
pub struct Graph<'a> {
    devices: Vec<&'a Device>,
    links: Vec<&'a Link>,
    index: HashMap<&'a str, usize>,
    edges: Vec<Vec<Edge>>,
}

impl<'a> Graph<'a> {
    pub fn new(document: &'a Document) -> Self {
        let devices: Vec<_> = document.devices.iter().collect();
        let links: Vec<_> = document.links.iter().collect();
        let index: HashMap<_, _> = devices.iter().enumerate().map(|(i, d)| (d.id.as_str(), i)).collect();
        let mut edges = vec![Vec::new(); devices.len()];
        for (link, l) in links.iter().enumerate() {
            let ends = (index.get(l.source_id.as_str()), index.get(l.target_id.as_str()));
            if let (Some(&a), Some(&b)) = ends
                && a != b
                && carries_network(l)
            {
                let tunnel = is_tunnel(l);
                edges[a].push(Edge { to: b, link, tunnel });
                edges[b].push(Edge { to: a, link, tunnel });
            }
        }
        Self { devices, links, index, edges }
    }

    pub fn devices(&self) -> &[&'a Device] {
        &self.devices
    }

    pub fn links(&self) -> &[&'a Link] {
        &self.links
    }

    pub fn position(&self, id: &str) -> Option<usize> {
        self.index.get(id).copied()
    }

    /// Every edge of a device. Parallel links appear once each.
    pub fn edges(&self, device: usize) -> &[Edge] {
        &self.edges[device]
    }

    pub(crate) fn all_edges(&self) -> &[Vec<Edge>] {
        &self.edges
    }

    /// The devices next to one, each once, in document order.
    pub fn neighbours(&self, device: usize) -> Vec<usize> {
        let mut to: Vec<_> = self.edges[device].iter().map(|e| e.to).collect();
        to.sort_unstable();
        to.dedup();
        to
    }

    /// A number for each device; two devices share it when a path joins them.
    pub fn components(&self) -> Vec<usize> {
        let mut component = vec![usize::MAX; self.devices.len()];
        let mut stack = Vec::new();
        let mut count = 0;
        for start in 0..component.len() {
            if component[start] != usize::MAX {
                continue;
            }
            component[start] = count;
            stack.push(start);
            while let Some(device) = stack.pop() {
                for edge in &self.edges[device] {
                    if component[edge.to] == usize::MAX {
                        component[edge.to] = count;
                        stack.push(edge.to);
                    }
                }
            }
            count += 1;
        }
        component
    }
}
