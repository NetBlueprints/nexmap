//! What a device is joined to, as far as the design knows: the cables that are drawn in the racks,
//! followed through patch panels, and the lines of the diagram.

use std::cell::LazyCell;

use nexmap_model::{Device, Document, Id, Interface, Link, PortRef, SpotThing};
use nexmap_rack::{
    gear::{is_power_port, passes_through},
    trace::{TraceEnd, Via, Wiring},
};

use crate::placing;

/// How it is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum How {
    /// Cables all the way.
    Cable,
    /// A cable that leads no further than to this, such as to a panel that is not wired through.
    Halfway,
    /// A line of the diagram that is said to be Wi-Fi, where nobody looks for a cable.
    Air,
    /// A line of the diagram. No cable is known.
    Line,
    /// Seen in the network, and not drawn by anybody.
    Seen,
    Power,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Joined {
    pub how: How,
    /// The port of the device itself.
    pub own: Option<String>,
    pub far: Id,
    /// The far device and its port, such as "Switch 1 port 7".
    pub to: String,
    /// The panels on the way, with their ports. A line of the diagram has the one it is drawn to,
    /// where cables lead on from that.
    pub over: Vec<String>,
    /// The cable is at this end, and the line of the diagram goes on from the last panel to the far
    /// device. Otherwise such a line is at this end.
    pub from_panel: bool,
    /// Whether somebody said which port it is at, there or here.
    pub port: bool,
}

/// A device and a port of it, as one says it.
fn at(device: &str, port: Option<&str>) -> String {
    match port.map(str::trim).filter(|p| !p.is_empty()) {
        None => device.to_owned(),
        Some(port) if port.chars().all(|c| c.is_ascii_digit()) => format!("{device} port {port}"),
        Some(port) => format!("{device}, {port}"),
    }
}

fn is_wireless(link: &Link) -> bool {
    let said = link.link_type.as_deref().unwrap_or_default().to_lowercase();
    ["wi-fi", "wifi", "wireless", "wlan", "802.11"].iter().any(|w| said.contains(w))
}

/// A line that somebody drew, and that stands for a cable.
fn is_drawn(link: &Link) -> bool {
    link.inferred != Some(true) && !is_wireless(link)
}

/// The port of a patch panel that a line is drawn to.
fn panel_port(doc: &Document, device: &Id, iface: &Option<Id>) -> Option<PortRef> {
    let is_panel = doc.devices.get(device.as_str()).is_some_and(|d| passes_through(&d.device_type));
    let iface_id = iface.clone().filter(|_| is_panel)?;
    Some(PortRef { device_id: device.clone(), iface_id })
}

/// All that a device is joined to: cables first, then what only the diagram says, and power last.
pub fn joined(doc: &Document, device: &Device) -> Vec<Joined> {
    let name = |id: &Id| placing::name(doc, &SpotThing::device(id.clone()));
    let own = |port: &Interface| Some(port.name.trim().to_owned()).filter(|n| !n.is_empty());
    let named = |port: &PortRef| {
        let port_name = doc
            .devices
            .get(port.device_id.as_str())
            .and_then(|d| d.interface(port.iface_id.as_str()))
            .map(|p| p.name.as_str());
        at(&name(&port.device_id), port_name)
    };
    let mut out: Vec<Joined> = Vec::new();
    // The far port of each cable that is known to its end, by the own port.
    let mut known: Vec<(Id, PortRef)> = Vec::new();
    let has = doc.rack_cables.iter().any(|c| [&c.a_end, &c.b_end].iter().any(|e| e.device_id == device.id));
    // Many a device has no cable and no line to a panel, and needs none of this.
    let wiring = LazyCell::new(|| Wiring::new(doc));
    if has {
        for port in &device.interfaces {
            let start = PortRef { device_id: device.id.clone(), iface_id: port.id.clone() };
            let trace = wiring.trace(&start);
            let [_, .., last] = trace.hops.as_slice() else { continue };
            // On the way are those that a cable came to and the run went on from.
            let over = trace.hops[1..trace.hops.len() - 1]
                .iter()
                .filter(|h| matches!(h.via, Via::Cable(_)))
                .map(|h| named(&h.port))
                .collect();
            let how = match trace.end {
                _ if is_power_port(device, port) => How::Power,
                TraceEnd::Reached => How::Cable,
                _ => How::Halfway,
            };
            known.push((port.id.clone(), last.port.clone()));
            let far = last.port.device_id.clone();
            out.push(Joined {
                how,
                own: own(port),
                far,
                to: named(&last.port),
                over,
                from_panel: false,
                port: true,
            });
        }
    }
    for link in doc.links.iter() {
        let Some(far) = link.far_end(&device.id).filter(|id| doc.devices.contains(id.as_str())) else {
            continue;
        };
        let source = link.source_id == device.id;
        let pick = |a: &Option<Id>, b: &Option<Id>| if source { a.clone() } else { b.clone() };
        let (own_id, far_id) = (
            pick(&link.source_iface_id, &link.target_iface_id),
            pick(&link.target_iface_id, &link.source_iface_id),
        );
        let how = match () {
            () if link.inferred == Some(true) => How::Seen,
            () if is_wireless(link) => How::Air,
            () => How::Line,
        };
        // A line to a port of a panel goes on along the cable from there. The first piece is still
        // only drawn, so it is a line all the same.
        let panel = panel_port(doc, far, &far_id).filter(|_| how == How::Line);
        let beyond = panel.and_then(|panel| {
            let (to, port) = wiring.leads_on(&panel).filter(|(to, _)| to.id != device.id)?;
            Some((panel, PortRef { device_id: to.id.clone(), iface_id: port.id.clone() }))
        });
        let (far, far_id) = match &beyond {
            Some((_, end)) => (&end.device_id, Some(end.iface_id.clone())),
            None => (far, far_id),
        };
        // What a cable says already is not said twice.
        let said = known
            .iter()
            .any(|(port, to)| to.device_id == *far && own_id.as_ref().is_none_or(|own| own == port));
        if said {
            continue;
        }
        let words = |id: Option<Id>, of: &Id, written: &Option<String>| {
            let port =
                id.and_then(|id| Some(doc.devices.get(of.as_str())?.interface(id.as_str())?.name.clone()));
            port.or_else(|| written.clone()).filter(|n| !n.trim().is_empty())
        };
        let (own_word, far_word) = if source {
            (&link.source_interface, &link.target_interface)
        } else {
            (&link.target_interface, &link.source_interface)
        };
        let far_port = words(far_id, far, if beyond.is_some() { &None } else { far_word });
        let own = words(own_id, &device.id, own_word);
        let port = far_port.is_some() || own.is_some();
        let to = at(&name(far), far_port.as_deref());
        let over = beyond.iter().map(|(panel, _)| named(panel)).collect();
        out.push(Joined { how, own, far: far.clone(), to, over, from_panel: false, port });
    }
    // The same way from its other end: a cable of this device leads to a panel, and a line of the
    // diagram goes on from there.
    if has {
        let mut led: Vec<Joined> = Vec::new();
        for link in doc.links.iter().filter(|l| is_drawn(l)) {
            let (a, b) = (
                (&link.source_id, &link.source_iface_id, &link.source_interface),
                (&link.target_id, &link.target_iface_id, &link.target_interface),
            );
            for ((far, far_iface, far_word), (panel, panel_iface, _)) in [(a, b), (b, a)] {
                let Some(panel) = panel_port(doc, panel, panel_iface) else { continue };
                let Some((to, port)) = wiring.leads_on(&panel) else { continue };
                let Some(other) = doc.devices.get(far.as_str()) else { continue };
                if to.id != device.id || *far == device.id {
                    continue;
                }
                // Cables all the way say it already.
                let said = |(own, end): &(Id, PortRef)| {
                    *own == port.id
                        && end.device_id == *far
                        && far_iface.as_ref().is_none_or(|iface| *iface == end.iface_id)
                };
                if known.iter().any(said) {
                    continue;
                }
                let far_port = far_iface.as_ref().and_then(|id| other.interface(id.as_str()));
                let far_port = far_port.map(|p| p.name.as_str()).or(far_word.as_deref());
                let row = Joined {
                    how: How::Line,
                    own: own(port),
                    far: far.clone(),
                    to: at(&name(far), far_port),
                    over: vec![named(&panel)],
                    from_panel: true,
                    port: true,
                };
                if !led.contains(&row) {
                    led.push(row);
                }
            }
        }
        // That a cable ends at the panel is only half of it then.
        out.retain(|one| one.how != How::Halfway || !led.iter().any(|row| row.own == one.own));
        out.extend(led);
    }
    out.sort_by_key(|j| j.how);
    out
}
