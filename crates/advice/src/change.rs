//! The changes that can be proposed, and making them.

use std::collections::HashSet;

use nexmap_engine::{
    LengthUnit,
    fit::{connector, fits},
    rules::{BuiltIn, evaluate},
};
use nexmap_model::{Document, Id, Link, PortRef, PowerFeed};
use nexmap_plan::{
    address,
    resilience::{TwinPlan, add_twins},
};
use nexmap_rack::{
    Feed,
    cabling::{Plug, move_end, used_ports},
    gear::{feed_of_source, is_pdu, is_transfer_switch},
    parts::{set_feeds, supplies_of},
    power::{is_outlet, leads, planned_feeds},
    suggestions::add_strip,
};

/// One change to a design, made in one step.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// A link more. It carries what the link in `like` carries.
    Link { from: Id, to: Id, like: Id, ports: Option<(PortRef, PortRef)> },
    /// A second device beside one, joined to the same neighbours.
    Twin(TwinPlan),
    /// Gear with a spare supply gets a cord on either feed.
    Cords { rack: Id, feed: Feed, devices: Vec<Id> },
    /// A supply more, for a unit with an empty bay for it.
    Supply { rack: Id, feed: Feed, device: Id },
    /// A strip on the feed that has none, or is short of outlets, and the spare supplies of
    /// some gear on it.
    Strip { rack: Id, feed: Feed, devices: Vec<Id> },
}

impl Change {
    /// What undo calls it.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Link { .. } => "Add a second link",
            Self::Twin(_) => "Add a second device",
            Self::Cords { .. } => "Plug in the second supplies",
            Self::Supply { .. } => "Add a second supply",
            Self::Strip { .. } => "Add a power strip",
        }
    }

    /// The devices it is about, the one it is for first.
    pub fn devices(&self) -> Vec<Id> {
        match self {
            Self::Link { from, to, .. } => vec![from.clone(), to.clone()],
            Self::Twin(plan) => std::iter::once(&plan.device).chain(&plan.neighbours).cloned().collect(),
            Self::Supply { device, .. } => vec![device.clone()],
            Self::Cords { devices, .. } | Self::Strip { devices, .. } => devices.clone(),
        }
    }

    /// The rack it is made in, for a change to the power.
    pub fn rack(&self) -> Option<&Id> {
        match self {
            Self::Link { .. } | Self::Twin(_) => None,
            Self::Cords { rack, .. } | Self::Supply { rack, .. } | Self::Strip { rack, .. } => Some(rack),
        }
    }

    /// Makes it, and returns what it added. Does nothing when what it is about is gone.
    /// A cord that moves gets a length of `unit`.
    pub fn apply(&self, document: &mut Document, unit: LengthUnit) -> Vec<Id> {
        match self {
            Self::Link { from, to, like, ports } => {
                let there = |id: &Id| document.devices.contains(id.as_str());
                let Some(like) = document.links.get(like.as_str()).filter(|_| there(from) && there(to))
                else {
                    return Vec::new();
                };
                let mut link = Link::new(from.clone(), to.clone(), like.layer_id.clone());
                link.link_type = like.link_type.clone();
                link.bandwidth = like.bandwidth.clone();
                link.mode = like.mode.clone();
                link.vlan = like.vlan.clone();
                link.native_vlan = like.native_vlan.clone();
                link.arrow = like.arrow.clone();
                link.routing = like.routing.clone();
                if let Some((a, b)) = ports {
                    (link.source_iface_id, link.target_iface_id) =
                        (Some(a.iface_id.clone()), Some(b.iface_id.clone()));
                }
                let id = link.id.clone();
                document.links.insert(link);
                vec![id]
            }
            Self::Twin(plan) => {
                let rule = BuiltIn::EveryDeviceAddressed.id();
                // A rule that is kept stays kept.
                let asked = document.invariants.iter().any(|r| r == rule)
                    && evaluate(document).iter().all(|v| v.rule != rule);
                let added = add_twins(document, std::slice::from_ref(plan));
                if asked {
                    let only: HashSet<Id> = added.iter().cloned().collect();
                    address::plan_addresses(document, Some(&only)).apply(document);
                }
                added
            }
            Self::Cords { devices, .. } => {
                devices.iter().for_each(|id| spread(document, id, unit));
                Vec::new()
            }
            Self::Supply { device, .. } => {
                document.devices.update(device.as_str(), |d| set_feeds(d, &PowerFeed::Both));
                Vec::new()
            }
            Self::Strip { rack, feed, devices } => {
                let Some(strip) = add_strip(document, rack, *feed) else { return Vec::new() };
                devices.iter().for_each(|id| spread(document, id, unit));
                vec![strip]
            }
        }
    }
}

/// Puts the supplies of a unit on both feeds, half on each. A cord that is recorded in a strip
/// is moved to a free outlet of the other feed, if it is one of those that go over.
fn spread(document: &mut Document, id: &Id, unit: LengthUnit) {
    let Some(device) = document.devices.get(id.as_str()) else { return };
    let recorded = leads(document);
    let parts = supplies_of(device).into_iter().map(|s| s.part.id.clone());
    let supplies: Vec<(Id, Feed)> = parts.zip(planned_feeds(device, &recorded)).collect();
    if supplies.is_empty() {
        document.devices.update(id.as_str(), |d| d.power_feed = Some(PowerFeed::Both));
        return;
    }
    // Where the cords go today: what is recorded counts before what is planned.
    let on: Vec<(Feed, bool)> = supplies
        .iter()
        .map(|(part, feed)| {
            let lead = device.ports_of(part).find_map(|p| recorded.get(&device.id, &p.id));
            let lead = lead.filter(|(source, _)| !is_transfer_switch(source));
            (lead.map_or(*feed, |(source, _)| feed_of_source(source)), lead.is_some())
        })
        .collect();
    let crowded =
        if on.iter().filter(|(f, _)| *f == Feed::A).count() * 2 > on.len() { Feed::A } else { Feed::B };
    let mut going = on.iter().filter(|(f, _)| *f == crowded).count().saturating_sub(on.len().div_ceil(2));
    let mut meant: Vec<Feed> = on.iter().map(|(f, _)| *f).collect();
    // Cords that nobody has recorded go first: nothing has to be moved for them.
    for led in [false, true] {
        for i in (0..on.len()).rev() {
            if going > 0 && on[i] == (crowded, led) {
                meant[i] = crowded.other();
                going -= 1;
            }
        }
    }
    let moving: Vec<Id> =
        (0..on.len()).filter(|&i| on[i].1 && on[i].0 != meant[i]).map(|i| supplies[i].0.clone()).collect();
    document.devices.update(id.as_str(), |d| {
        set_feeds(d, &PowerFeed::Both);
        // By themselves they take turns. Only where that is not what is meant do they say so.
        if supplies_of(d).iter().zip(&meant).any(|(s, feed)| s.feed != *feed) {
            for ((part, _), feed) in supplies.iter().zip(&meant) {
                for own in d.parts.iter_mut().filter(|p| p.id == *part) {
                    own.feed = Some((*feed).into());
                }
            }
        }
    });
    for part in moving {
        move_cord(document, id, &part, crowded.other(), unit);
    }
}

/// Moves the recorded cord of a supply to a free outlet on a feed in the same rack.
fn move_cord(document: &mut Document, device: &Id, part: &Id, feed: Feed, unit: LengthUnit) -> Option<()> {
    let own = document.devices.get(device.as_str())?;
    let inlets: Vec<&Id> = own.ports_of(part).map(|p| &p.id).collect();
    let is_inlet = |end: &PortRef| end.device_id == *device && inlets.contains(&&end.iface_id);
    let cable = document.rack_cables.iter().find(|c| is_inlet(&c.a_end) || is_inlet(&c.b_end))?;
    let (inlet, plug) =
        if is_inlet(&cable.a_end) { (&cable.a_end, Plug::B) } else { (&cable.b_end, Plug::A) };
    let takes = connector(own, own.interface(inlet.iface_id.as_str())?);
    let used = used_ports(document);
    let outlet = document
        .devices
        .iter()
        .filter(|d| is_pdu(d) && !is_transfer_switch(d))
        .filter(|d| d.rack_id == own.rack_id && feed_of_source(d) == feed)
        .flat_map(|d| d.interfaces.iter().map(move |p| (d, p)))
        .filter(|(d, p)| is_outlet(d, p) && fits(connector(d, p), takes))
        .map(|(d, p)| PortRef { device_id: d.id.clone(), iface_id: p.id.clone() })
        .find(|at| !used.contains(at))?;
    let cable = cable.id.clone();
    move_end(document, cable.as_str(), plug, outlet, unit).ok().map(drop)
}
