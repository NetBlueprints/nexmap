//! Which VLAN the ports put a device on.
//!
//! An address says which VLAN a device believes it is on; the switch port it is
//! plugged into decides. Trunks carry many VLANs and prove nothing about one
//! device, and a port without a VLAN is unknown rather than wrong.

use std::{
    collections::{HashMap, HashSet},
    fmt,
};

use nexmap_model::{Device, Document, Id, LinkMode, PortRef, RackCable};

use crate::{graph::Graph, topology::display_name};

/// One piece of evidence for a device's VLAN.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortVlan {
    pub vlan: u16,
    pub on: VlanSource,
    /// Where, in words: "SW1 Gi0/3", "its link to SW1".
    pub place: String,
}

/// Where a VLAN number is written down.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum VlanSource {
    Port(PortRef),
    Link(Id),
}

impl fmt::Display for PortVlan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let verb = if matches!(self.on, VlanSource::Link(_)) { "is tagged" } else { "is on" };
        write!(f, "{} {verb} VLAN {}", self.place, self.vlan)
    }
}

/// Answers for many devices of one document.
pub struct PortVlans<'a, 'g> {
    graph: &'g Graph<'a>,
    cables: HashMap<&'a str, Vec<&'a RackCable>>,
}

/// Every VLAN the design's links and cables put a device on.
pub fn port_vlans(document: &Document, device: &str) -> Vec<PortVlan> {
    let graph = Graph::new(document);
    let device = graph.position(device);
    device.map(|device| PortVlans::new(document, &graph).of(device)).unwrap_or_default()
}

impl<'a, 'g> PortVlans<'a, 'g> {
    pub fn new(document: &'a Document, graph: &'g Graph<'a>) -> Self {
        let mut cables: HashMap<&str, Vec<&RackCable>> = HashMap::new();
        for cable in document.rack_cables.iter() {
            let (a, b) = (cable.a_end.device_id.as_str(), cable.b_end.device_id.as_str());
            if a != b {
                cables.entry(a).or_default().push(cable);
                cables.entry(b).or_default().push(cable);
            }
        }
        Self { graph, cables }
    }

    /// The evidence for the device at a position in the graph. A port seen
    /// through both a link and a cable counts once.
    pub fn of(&self, position: usize) -> Vec<PortVlan> {
        let device = self.graph.devices()[position];
        let mut found = Vec::new();
        let mut seen = HashSet::new();
        let mut port = |owner: &Device, iface: Option<&Id>| {
            let Some(port) = iface.and_then(|id| owner.interface(id.as_str())) else { return };
            let Some(vlan) = port.vlan.filter(|vlan| *vlan != 0) else { return };
            let on = PortRef { device_id: owner.id.clone(), iface_id: port.id.clone() };
            if seen.insert(on.clone()) {
                let owner = if owner.id == device.id { "its port" } else { display_name(owner) };
                let name = Some(port.name.trim()).filter(|name| !name.is_empty()).unwrap_or("port");
                found.push(PortVlan { vlan, on: VlanSource::Port(on), place: format!("{owner} {name}") });
            }
        };

        let mut tags = Vec::new();
        for edge in self.graph.edges(position) {
            let link = self.graph.links()[edge.link];
            if link.mode == Some(LinkMode::Trunk) {
                continue;
            }
            let peer = self.graph.devices()[edge.to];
            let (mine, theirs) = if link.source_id == device.id {
                (&link.source_iface_id, &link.target_iface_id)
            } else {
                (&link.target_iface_id, &link.source_iface_id)
            };
            port(peer, theirs.as_ref());
            port(device, mine.as_ref());
            if let Some(vlan) = link.vlan.as_deref().and_then(parse_vlan) {
                let place = format!("its link to {}", display_name(peer));
                tags.push(PortVlan { vlan, on: VlanSource::Link(link.id.clone()), place });
            }
        }
        for cable in self.cables.get(device.id.as_str()).into_iter().flatten() {
            let (mine, theirs) = if cable.a_end.device_id == device.id {
                (&cable.a_end, &cable.b_end)
            } else {
                (&cable.b_end, &cable.a_end)
            };
            if let Some(peer) = self.graph.position(theirs.device_id.as_str()) {
                port(self.graph.devices()[peer], Some(&theirs.iface_id));
            }
            port(device, Some(&mine.iface_id));
        }
        found.extend(tags);
        found
    }
}

/// A VLAN number from 1 to 4094, when that is all the text says.
pub fn parse_vlan(text: &str) -> Option<u16> {
    let text = text.trim();
    let sound = (1..=4).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
    text.parse().ok().filter(|vlan| sound && (1..=4094).contains(vlan))
}

#[cfg(test)]
mod tests;
