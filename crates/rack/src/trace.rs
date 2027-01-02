//! Following a cable run from port to port, through patch panels, and comparing
//! what is patched with what the network diagram says.

use std::collections::{HashMap, HashSet};

use nexmap_engine::{
    fit::{self, Connector, bare_connector, connector, fits_directly},
    topology::Belongs,
};
use nexmap_model::{Device, DeviceType, Document, Face, Id, Interface, Link, PortRef, RackCable};

use crate::{
    Fleet,
    cabling::ConnectError,
    gear::{Side, is_parked, is_power_port, passes_through},
};

/// The most ports a trace visits. Real runs use 2 to 6, so a longer one is a
/// damaged file and gets a partial answer that says so.
pub const MAX_HOPS: usize = 32;

/// By device id, then by port id.
type ByPort<'a, T> = HashMap<&'a str, HashMap<&'a str, T>>;

fn look_up<'m, T>(map: &'m ByPort<T>, port: &PortRef) -> Option<&'m T> {
    map.get(port.device_id.as_str())?.get(port.iface_id.as_str())
}

/// How a trace arrived at a port.
#[derive(Clone, Debug, PartialEq)]
pub enum Via {
    Start,
    Cable(Id),
    /// Through a panel, from one of its faces to the other.
    Panel,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hop {
    pub port: PortRef,
    pub via: Via,
}

/// Why a trace stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceEnd {
    /// It reached a port on something other than a panel.
    Reached,
    /// Nothing is plugged in there.
    Open,
    /// The port of a panel has nothing behind it, so nothing can go on from there.
    NotWired,
    /// The cabling comes back to a port already passed.
    Loop,
    /// The port has more than one cable, so there is no single way on.
    SeveralCables,
    TooLong,
}

impl TraceEnd {
    pub fn explain(self) -> &'static str {
        match self {
            Self::Reached => "The run is complete.",
            Self::Open => "The run stops here. Nothing is plugged in on the other side of the panel.",
            Self::NotWired => "The run stops at the panel. That port is not wired front to back.",
            Self::Loop => "The run loops back on itself.",
            Self::SeveralCables => "This port has more than one cable, so the run cannot be followed.",
            Self::TooLong => "The run is longer than NexMap follows.",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trace {
    /// Starts at the port asked for. Empty when that port no longer exists.
    pub hops: Vec<Hop>,
    pub end: TraceEnd,
}

impl Trace {
    /// The far port, once the run is complete.
    pub fn far_end(&self) -> Option<&PortRef> {
        (self.end == TraceEnd::Reached).then(|| self.hops.last().map(|h| &h.port)).flatten()
    }

    pub fn cables(&self) -> impl Iterator<Item = &Id> {
        self.hops.iter().filter_map(|h| if let Via::Cable(id) = &h.via { Some(id) } else { None })
    }
}

/// The port wired to `port` through the same panel. Both must name each other: a
/// half-made pair is ignored, not guessed at.
pub fn wired_through<'a>(device: &'a Device, port: &Interface) -> Option<&'a Interface> {
    let target = port.through_to.as_ref().filter(|t| **t != port.id)?;
    device.interface(target.as_str()).filter(|p| p.through_to.as_ref() == Some(&port.id))
}

/// Every cabled port, indexed so any number of runs can be traced quickly.
pub struct Wiring<'a> {
    document: &'a Document,
    /// Ports of the devices that have a cable.
    ports: ByPort<'a, (&'a Device, &'a Interface)>,
    cables: ByPort<'a, Vec<&'a RackCable>>,
}

impl<'a> Wiring<'a> {
    pub fn new(document: &'a Document) -> Self {
        Self::of(document, document.rack_cables.iter())
    }

    /// Only what the runs through one port need, for following those as the pointer moves.
    pub fn around(document: &'a Document, port: &PortRef) -> Self {
        let mut found: Vec<&RackCable> = Vec::new();
        let mut ports = vec![port.clone()];
        let mut next = 0;
        // Both ways from the port, each for as long as a run may be.
        while let Some(here) = ports.get(next).cloned().filter(|_| next < 4 * MAX_HOPS) {
            next += 1;
            let on: Vec<&RackCable> =
                document.rack_cables.iter().filter(|c| c.a_end == here || c.b_end == here).collect();
            let far = match on[..] {
                [cable] => Some(if cable.a_end == here { &cable.b_end } else { &cable.a_end }),
                // A run goes no farther there.
                _ => None,
            };
            let own = document.devices.get(here.device_id.as_str());
            let through = own.and_then(|d| d.interface(here.iface_id.as_str())?.through_to.clone());
            let through = through.map(|iface_id| PortRef { device_id: here.device_id.clone(), iface_id });
            for port in far.cloned().into_iter().chain(through) {
                if !ports.contains(&port) {
                    ports.push(port);
                }
            }
            for cable in on {
                if !found.iter().any(|c| c.id == cable.id) {
                    found.push(cable);
                }
            }
        }
        Self::of(document, found.into_iter())
    }

    fn of(document: &'a Document, all: impl Iterator<Item = &'a RackCable>) -> Self {
        let mut cables: ByPort<Vec<&RackCable>> = HashMap::new();
        let mut ports: ByPort<(&Device, &Interface)> = HashMap::new();
        for cable in all {
            // A cable from a port to itself is one cable on that port, not two.
            let ends = if cable.a_end == cable.b_end { 1 } else { 2 };
            for end in [&cable.a_end, &cable.b_end].into_iter().take(ends) {
                let id = end.device_id.as_str();
                cables.entry(id).or_default().entry(end.iface_id.as_str()).or_default().push(cable);
                if ports.contains_key(id) {
                    continue;
                }
                if let Some(device) = document.devices.get(id) {
                    let mut own = HashMap::with_capacity(device.interfaces.len());
                    for port in &device.interfaces {
                        own.entry(port.id.as_str()).or_insert((device, port));
                    }
                    ports.insert(id, own);
                }
            }
        }
        Self { document, ports, cables }
    }

    pub(crate) fn port(&self, at: &PortRef) -> Option<(&'a Device, &'a Interface)> {
        look_up(&self.ports, at).copied().or_else(|| {
            let device = self.document.devices.get(at.device_id.as_str())?;
            Some((device, device.interface(at.iface_id.as_str())?))
        })
    }

    pub fn cables_on(&self, port: &PortRef) -> &[&'a RackCable] {
        look_up(&self.cables, port).map_or(&[], Vec::as_slice)
    }

    fn partner(&self, device: &'a Device, port: &Interface) -> Option<PortRef> {
        let target = port.through_to.as_ref().filter(|t| **t != port.id)?;
        let at = PortRef { device_id: device.id.clone(), iface_id: target.clone() };
        let (_, partner) = self.port(&at)?;
        (partner.through_to.as_ref() == Some(&port.id)).then_some(at)
    }

    /// Follows the run that leaves `start` by cable.
    pub fn trace(&self, start: &PortRef) -> Trace {
        if self.port(start).is_none() {
            return Trace { hops: Vec::new(), end: TraceEnd::Open };
        }
        let mut hops = vec![Hop { port: start.clone(), via: Via::Start }];
        let mut here = start.clone();
        let end = loop {
            let cable = match self.cables_on(&here) {
                [] => break TraceEnd::Open,
                [cable] => *cable,
                _ => break TraceEnd::SeveralCables,
            };
            let far = if cable.a_end == here { &cable.b_end } else { &cable.a_end };
            // At most 32 hops, so looking back along them is quick.
            if hops.iter().any(|h| h.port == *far) {
                break TraceEnd::Loop;
            }
            if hops.len() >= MAX_HOPS {
                break TraceEnd::TooLong;
            }
            hops.push(Hop { port: far.clone(), via: Via::Cable(cable.id.clone()) });
            let Some((device, port)) = self.port(far) else { break TraceEnd::Open };
            // Stopping on arrival makes a run read the same from either end.
            if self.cables_on(far).len() > 1 {
                break TraceEnd::SeveralCables;
            }
            if !passes_through(&device.device_type) {
                break TraceEnd::Reached;
            }
            let Some(partner) = self.partner(device, port) else { break TraceEnd::NotWired };
            if hops.iter().any(|h| h.port == partner) {
                break TraceEnd::Loop;
            }
            if hops.len() >= MAX_HOPS {
                break TraceEnd::TooLong;
            }
            hops.push(Hop { port: partner.clone(), via: Via::Panel });
            here = partner;
        };
        Trace { hops, end }
    }

    /// The whole run through a port, both ways: what is behind a port of a panel, and what
    /// leaves it by cable. Says why it is not complete, if it is not, and that is the same
    /// whichever of its ports is asked.
    pub fn whole(&self, port: &PortRef) -> (Option<Trace>, Trace, Option<TraceEnd>) {
        let onward = self.trace(port);
        let panel = self.port(port).filter(|(d, _)| passes_through(&d.device_type));
        let behind = panel.and_then(|(d, p)| self.partner(d, p)).map(|at| self.trace(&at));
        let ends = [Some(onward.end), behind.as_ref().map(|t| t.end)];
        let ends = ends.into_iter().flatten().chain(
            // The far end may be fine, and nothing comes of it here.
            (panel.is_some() && behind.is_none()).then_some(TraceEnd::NotWired),
        );
        let broken = ends.into_iter().find(|end| *end != TraceEnd::Reached);
        (behind, onward, broken)
    }

    /// Where a line of the diagram that ends at a port of a panel goes on to: along the cable in
    /// that port, or along the one behind it. A run that is complete comes first. `None` where
    /// no cable goes on from there, and for a port of anything else.
    pub fn beyond(&self, port: &PortRef) -> Option<Trace> {
        let (device, iface) = self.port(port).filter(|(d, _)| passes_through(&d.device_type))?;
        let behind = self.partner(device, iface).map(|partner| self.trace(&partner));
        let ways = [Some(self.trace(port)), behind].into_iter().flatten().filter(|t| t.hops.len() > 1);
        ways.min_by_key(|t| t.far_end().is_none())
    }

    /// The device and the port at the far end of such a line, once the run is complete.
    pub fn leads_on(&self, port: &PortRef) -> Option<(&'a Device, &'a Interface)> {
        self.port(self.beyond(port)?.far_end()?)
    }

    /// Every complete run between two devices, once each, in the order their
    /// cables appear in the file.
    pub fn circuits(&self) -> Vec<Circuit> {
        let mut found = HashSet::new();
        let mut out = Vec::new();
        for start in self.document.rack_cables.iter().flat_map(|c| [&c.a_end, &c.b_end]) {
            // A panel is a waypoint, so a run is only followed from its ends.
            let is_end = self.port(start).is_some_and(|(d, _)| !passes_through(&d.device_type));
            if !is_end || found.contains(start) {
                continue;
            }
            let trace = self.trace(start);
            let Some(far) = trace.far_end().cloned() else { continue };
            found.insert(start.clone());
            found.insert(far.clone());
            let carries = self.carries(start, &far);
            let cables = trace.cables().cloned().collect();
            out.push(Circuit { a: start.clone(), b: far, cables, hops: trace.hops.len(), carries });
        }
        out
    }

    fn carries(&self, a: &PortRef, b: &PortRef) -> Carries {
        let ends = [self.port(a), self.port(b)];
        let plug = |(d, i): &(&Device, &Interface)| match bare_connector(d, i) {
            Connector::Stack(_) => Some(Carries::Stack),
            Connector::Console(_) | Connector::Usb => Some(Carries::Console),
            _ => None,
        };
        match ends.iter().flatten().any(|(d, i)| is_power_port(d, i)) {
            true => Carries::Power,
            false => ends.iter().flatten().find_map(plug).unwrap_or(Carries::Frames),
        }
    }

    /// The lines a diagram can have that end in this port, which is `a` of each: the run to the
    /// device at the far end, or as far as a panel that is on the diagram where there is none. Where
    /// links end at a panel already, in `joined`, it is as far as there. A port of a panel can have
    /// one on either side.
    pub(crate) fn lines_at(&self, port: &PortRef, joined: &HashSet<PortRef>) -> Vec<Circuit> {
        let Some((device, own)) = self.port(port) else { return Vec::new() };
        let is_panel = passes_through(&device.device_type);
        let behind = self.partner(device, own).filter(|_| is_panel).map(|at| self.trace(&at));
        let line = |trace: Trace| {
            let stop = trace.hops.iter().skip(1).position(|hop| joined.contains(&hop.port));
            let last = match trace.end {
                _ if !is_panel && stop.is_some() => stop? + 1,
                TraceEnd::Reached => trace.hops.len() - 1,
                _ if is_panel => return None,
                _ => trace.hops.iter().enumerate().skip(1).rev().find_map(|(i, hop)| {
                    let (panel, _) = self.port(&hop.port).filter(|_| matches!(hop.via, Via::Cable(_)))?;
                    (passes_through(&panel.device_type) && !is_parked(panel)).then_some(i)
                })?,
            };
            let b = trace.hops[last].port.clone();
            let hops = trace.hops[..=last].to_vec();
            let cables = Trace { hops, end: trace.end }.cables().cloned().collect();
            let carries = self.carries(port, &b);
            let is_line = carries.is_network() && b.device_id != port.device_id;
            is_line.then(|| Circuit { a: port.clone(), b, cables, hops: last + 1, carries })
        };
        [Some(self.trace(port)), behind].into_iter().flatten().filter_map(line).collect()
    }

    fn is_outlet(&self, port: &PortRef) -> bool {
        self.port(port).is_some_and(|(d, _)| d.device_type.is_wall_outlet())
    }

    /// The runs that end at a wall outlet with nothing plugged in, which is how most outlets
    /// are. `b` is the outlet, `a` a device or a panel port that is not patched yet.
    pub fn unplugged(&self) -> Vec<Circuit> {
        let mut out: Vec<Circuit> = Vec::new();
        for at in self.document.rack_cables.iter().flat_map(|c| [&c.a_end, &c.b_end]) {
            let is_free = |(device, port): (&'a Device, &'a Interface)| {
                wired_through(device, port).is_some_and(|p| {
                    let room = PortRef { device_id: device.id.clone(), iface_id: p.id.clone() };
                    self.cables_on(&room).is_empty()
                })
            };
            if !self.is_outlet(at) || !self.port(at).is_some_and(is_free) {
                continue;
            }
            let trace = self.trace(at);
            let Some(last) = trace.hops.last() else { continue };
            // Anything else is a fault in the wiring.
            let is_whole =
                trace.end == TraceEnd::Reached || trace.end == TraceEnd::Open && last.via == Via::Panel;
            let cables: Vec<Id> = trace.cables().cloned().collect();
            // A cable from outlet to outlet is come across from both.
            if is_whole && !out.iter().any(|run| run.cables.first() == cables.last()) {
                let (a, hops) = (last.port.clone(), trace.hops.len());
                out.push(Circuit { a, b: at.clone(), cables, hops, carries: Carries::Frames });
            }
        }
        out
    }

    /// The ports of wall outlets and panels where the run of a device ends with nothing behind it that
    /// anybody has written down. Only devices that `counts` says are asked about.
    pub fn open_ends(&self, counts: impl Fn(&Device) -> bool) -> Vec<PortRef> {
        let mut out: Vec<PortRef> = Vec::new();
        for device in self.document.devices.iter().filter(|d| !passes_through(&d.device_type) && counts(d)) {
            for port in &device.interfaces {
                let at = PortRef { device_id: device.id.clone(), iface_id: port.id.clone() };
                if self.cables_on(&at).is_empty() {
                    continue;
                }
                let trace = self.trace(&at);
                let Some(last) = trace.hops.last().map(|h| &h.port) else { continue };
                let is_open = matches!(trace.end, TraceEnd::Open | TraceEnd::NotWired);
                let is_passed = self.port(last).is_some_and(|(d, _)| passes_through(&d.device_type));
                if is_open && is_passed && !out.contains(last) {
                    out.push(last.clone());
                }
            }
        }
        out
    }

    /// Whether the run a cable is part of has a wall outlet in it.
    pub fn has_outlet(&self, cable: &RackCable) -> bool {
        [&cable.a_end, &cable.b_end]
            .into_iter()
            .any(|end| self.trace(end).hops.iter().any(|h| self.is_outlet(&h.port)))
    }
}

/// Follows one run. Build a [`Wiring`] to follow many.
pub fn trace(document: &Document, start: &PortRef) -> Trace {
    Wiring::new(document).trace(start)
}

/// A complete run from one device to another. Panels are part of the way.
#[derive(Clone, Debug, PartialEq)]
pub struct Circuit {
    pub a: PortRef,
    pub b: PortRef,
    /// In the order they are passed.
    pub cables: Vec<Id>,
    /// Ports passed, both ends included. 2 is a direct cable.
    pub hops: usize,
    pub carries: Carries,
}

/// What runs over a cable, as far as the network goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carries {
    Frames,
    /// It makes one switch of two.
    Stack,
    Power,
    /// A console or USB: for a person or a keyboard, and no network.
    Console,
}

impl Carries {
    /// Whether a network diagram shows it.
    pub fn is_network(self) -> bool {
        matches!(self, Self::Frames | Self::Stack)
    }
}

/// Why a link in the diagram has no cabling behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    /// Neither device has a cable.
    NoCable,
    /// There are cables, but none joins the two.
    Incomplete,
}

/// The network diagram compared with the cabling. Only links between racked gear are
/// compared, and those to a camera or a PC with a cable of its own: nothing else has cabling
/// to disagree with.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comparison {
    /// Links with the run that carries them.
    pub cabled: Vec<(Id, Circuit)>,
    /// Links drawn on other ports than the cable between the same two devices is in, with its run.
    pub moved: Vec<(Id, Circuit)>,
    /// Links whose cable goes to another device than the diagram says, with the line it is now: `a` is
    /// the end that is still right. The other device may be waiting to be put on the diagram.
    pub elsewhere: Vec<(Id, Circuit)>,
    /// Links without a cable whose port is in use for another link, with that one.
    pub left_over: Vec<(Id, Id)>,
    pub not_cabled: Vec<(Id, Missing)>,
    /// Runs the diagram does not show.
    pub not_drawn: Vec<Circuit>,
    /// Power runs. A network diagram does not show power, so they are not missing
    /// from it.
    pub power: Vec<Circuit>,
    /// Links with an end that is not in a rack, and no cable that could be theirs.
    pub not_racked: usize,
    /// Runs to a wall outlet with nothing plugged in.
    pub unplugged: Vec<Circuit>,
    /// Cables that are part of no complete run, nor of one to such an outlet.
    pub loose_cables: usize,
}

impl Comparison {
    pub fn matches(&self) -> bool {
        self.moved.is_empty()
            && self.not_cabled.is_empty()
            && self.not_drawn.is_empty()
            && self.elsewhere.is_empty()
            && self.left_over.is_empty()
    }

    /// "2 links name other ports or devices than the cables in the racks." For whoever reads a link
    /// on paper, where no suggestion stands beside it.
    pub fn unsettled_words(&self) -> Option<String> {
        match self.moved.len() + self.elsewhere.len() + self.left_over.len() {
            0 => None,
            1 => Some("One link names another port or device than the cable in the racks.".into()),
            n => Some(format!("{n} links name other ports or devices than the cables in the racks.")),
        }
    }
}

/// Reserve runs for links naming both ports first, then for those naming one.
/// Only links with neither port named can take any remaining run of the pair.
pub(crate) fn compare(fleet: &Fleet, circuits: Vec<Circuit>) -> Comparison {
    let document = fleet.document;
    let mut out = Comparison::default();
    let pair = |a: &Id, b: &Id| if a <= b { (a.clone(), b.clone()) } else { (b.clone(), a.clone()) };
    let mut by_port: HashMap<&PortRef, usize> = HashMap::new();
    let mut by_pair: HashMap<(Id, Id), std::collections::VecDeque<usize>> = HashMap::new();
    let eligible = |circuit: &Circuit| {
        // A power cord is no answer to a link of the network, such as that of a UPS with an
        // address. For gear that is only in the rack, a link can mean nothing else.
        let only_in_rack =
            |at: &PortRef| fleet.device(&at.device_id).is_some_and(|d| Belongs::of(d) == Belongs::Rack);
        circuit.carries.is_network() || only_in_rack(&circuit.a) || only_in_rack(&circuit.b)
    };
    for (i, circuit) in circuits.iter().enumerate() {
        by_port.insert(&circuit.a, i);
        by_port.insert(&circuit.b, i);
        if eligible(circuit) {
            by_pair.entry(pair(&circuit.a.device_id, &circuit.b.device_id)).or_default().push_back(i);
        }
    }
    let touched: HashSet<&Id> =
        document.rack_cables.iter().flat_map(|c| [&c.a_end.device_id, &c.b_end.device_id]).collect();

    let mounted = |id: &Id| fleet.device(id).is_some_and(|d| fleet.is_mounted(d));
    let racked = |l: &Link| mounted(&l.source_id) && mounted(&l.target_id);
    let has_run = |l: &Link| by_pair.contains_key(&pair(&l.source_id, &l.target_id));
    let is_panel = |id: &Id| fleet.device(id).is_some_and(|d| passes_through(&d.device_type));
    let to_panel = |l: &Link| is_panel(&l.source_id) || is_panel(&l.target_id);
    let links: Vec<_> = document.links.iter().filter(|l| racked(l) || has_run(l) || to_panel(l)).collect();
    out.not_racked = document.links.len() - links.len();

    let mut used = vec![false; circuits.len()];
    let mut matched: Vec<Option<usize>> = vec![None; links.len()];
    let exact = |link: &Link| {
        let end = |device: &Id, port: &Option<Id>| {
            Some(PortRef { device_id: device.clone(), iface_id: port.clone()? })
        };
        Some((end(&link.source_id, &link.source_iface_id)?, end(&link.target_id, &link.target_iface_id)?))
    };
    for (slot, link) in matched.iter_mut().zip(&links) {
        let Some((source, target)) = exact(link) else { continue };
        let run = by_port.get(&source).copied().filter(|i| by_port.get(&target) == Some(i) && !used[*i]);
        if let Some(i) = run {
            used[i] = true;
            *slot = run;
        }
    }
    for (slot, link) in matched.iter_mut().zip(&links) {
        let (device, port, far) = match (&link.source_iface_id, &link.target_iface_id) {
            (Some(port), None) => (&link.source_id, port, &link.target_id),
            (None, Some(port)) => (&link.target_id, port, &link.source_id),
            _ => continue,
        };
        let at = PortRef { device_id: device.clone(), iface_id: port.clone() };
        let Some(&i) = by_port.get(&at) else { continue };
        let run = &circuits[i];
        let other = if run.a == at { &run.b } else { &run.a };
        if !used[i] && other.device_id == *far && eligible(run) {
            used[i] = true;
            *slot = Some(i);
        }
    }
    // A cable that left one port of a link and is still in the other is that link's, and waits for it.
    let mut claimed: HashSet<usize> = HashSet::new();
    for (_, link) in matched.iter().zip(&links).filter(|(slot, _)| slot.is_none()) {
        let Some((source, target)) = exact(link) else { continue };
        let pair = pair(&link.source_id, &link.target_id);
        let own = [source, target].into_iter().filter_map(|at| by_port.get(&at).copied()).find(|i| {
            let run = (&circuits[*i].a.device_id, &circuits[*i].b.device_id);
            !used[*i]
                && !claimed.contains(i)
                && (pair == (run.0.clone(), run.1.clone()) || pair == (run.1.clone(), run.0.clone()))
        });
        claimed.extend(own);
    }
    for (slot, link) in matched.iter_mut().zip(&links) {
        if link.source_iface_id.is_some() || link.target_iface_id.is_some() {
            continue;
        }
        let Some(waiting) = by_pair.get_mut(&pair(&link.source_id, &link.target_id)) else { continue };
        while let Some(i) = waiting.pop_front() {
            if !used[i] && !claimed.contains(&i) {
                used[i] = true;
                *slot = Some(i);
                break;
            }
        }
    }
    let wiring = Wiring::new(document);
    // A line that ends at a panel has the part of the run up to there.
    let as_far = |link: &Link| {
        let (a, b) = exact(link).filter(|_| to_panel(link))?;
        // From the gear, since a panel leads on to both sides.
        let (a, b) = if is_panel(&a.device_id) { (b, a) } else { (a, b) };
        let trace = wiring.trace(&a);
        let hops = trace.hops.iter().position(|h| h.port == b).filter(|at| *at > 0)? + 1;
        let cables = Trace { hops: trace.hops[..hops].to_vec(), end: trace.end }.cables().cloned().collect();
        Some(Circuit { a, b, cables, hops, carries: Carries::Frames })
    };
    let unused = circuits.iter().zip(&used).filter(|(c, used)| !**used && c.carries.is_network());
    let left: HashSet<_> = unused.map(|(c, _)| pair(&c.a.device_id, &c.b.device_id)).collect();
    let is_left = |l: &Link| left.contains(&pair(&l.source_id, &l.target_id));
    let mut in_parts: HashSet<Id> = HashSet::new();
    for (slot, link) in matched.iter().zip(&links) {
        if slot.is_none()
            && let Some(part) = as_far(link)
        {
            in_parts.extend(part.cables.iter().cloned());
            out.cabled.push((link.id.clone(), part));
            continue;
        }
        match slot {
            Some(i) => out.cabled.push((link.id.clone(), circuits[*i].clone())),
            // Outside the racks nobody has to say how something is cabled.
            None if !racked(link) && !is_left(link) => out.not_racked += 1,
            None if touched.contains(&link.source_id) || touched.contains(&link.target_id) => {
                out.not_cabled.push((link.id.clone(), Missing::Incomplete));
            }
            None => out.not_cabled.push((link.id.clone(), Missing::NoCable)),
        }
    }
    out.unplugged = wiring.unplugged();
    let in_a_run: HashSet<&Id> = circuits.iter().chain(&out.unplugged).flat_map(|c| &c.cables).collect();
    out.loose_cables = document.rack_cables.iter().filter(|c| !in_a_run.contains(&c.id)).count();
    for (circuit, used) in circuits.into_iter().zip(used) {
        // Drawn from panel to panel, all of the run is on the diagram too.
        if !used && !circuit.cables.iter().all(|c| in_parts.contains(c)) {
            (if circuit.carries.is_network() { &mut out.not_drawn } else { &mut out.power }).push(circuit);
        }
    }
    out.find_moved(document);
    out.find_elsewhere(fleet, &wiring);
    out
}

impl Comparison {
    /// A link without a cable and a run without a link, between the same two devices, are one line that
    /// says two things about its ports. Those that have one port in common go first.
    fn find_moved(&mut self, document: &Document) {
        if self.not_cabled.is_empty() || self.not_drawn.is_empty() {
            return;
        }
        let pair = |a: &Id, b: &Id| if a <= b { (a.clone(), b.clone()) } else { (b.clone(), a.clone()) };
        let mut waiting: HashMap<(Id, Id), Vec<usize>> = HashMap::new();
        // One that is drawn in part goes on from the outlet, and is no line of its own.
        let in_parts: HashSet<&Id> = self.cabled.iter().flat_map(|(_, run)| &run.cables).collect();
        let whole = self
            .not_drawn
            .iter()
            .enumerate()
            .filter(|(_, run)| !run.cables.iter().any(|c| in_parts.contains(c)));
        for (i, run) in whole {
            waiting.entry(pair(&run.a.device_id, &run.b.device_id)).or_default().push(i);
        }
        let mut found: HashMap<Id, usize> = HashMap::new();
        for wants_shared in [true, false] {
            for (id, _) in &self.not_cabled {
                let Some(link) = document.links.get(id.as_str()).filter(|_| !found.contains_key(id)) else {
                    continue;
                };
                let Some(runs) = waiting.get_mut(&pair(&link.source_id, &link.target_id)) else { continue };
                let is_end = |at: &PortRef| {
                    let is = |device: &Id, port: &Option<Id>| {
                        *device == at.device_id && port.as_ref() == Some(&at.iface_id)
                    };
                    is(&link.source_id, &link.source_iface_id) || is(&link.target_id, &link.target_iface_id)
                };
                let shares = |i: &usize| is_end(&self.not_drawn[*i].a) || is_end(&self.not_drawn[*i].b);
                if let Some(at) = runs.iter().position(|i| !wants_shared || shares(i)) {
                    found.insert(id.clone(), runs.remove(at));
                }
            }
        }
        let taken: HashSet<usize> = found.values().copied().collect();
        for (id, _) in &self.not_cabled {
            self.moved.extend(found.get(id).map(|i| (id.clone(), self.not_drawn[*i].clone())));
        }
        self.not_cabled.retain(|(id, _)| !found.contains_key(id));
        let mut i = 0;
        self.not_drawn.retain(|_| (!taken.contains(&i), i += 1).0);
    }
}

/// The two ends of a line, whichever way round it is read.
pub(crate) fn both_ends(run: &Circuit) -> (PortRef, PortRef) {
    in_order(run.a.clone(), run.b.clone())
}

pub(crate) fn in_order(a: PortRef, b: PortRef) -> (PortRef, PortRef) {
    let is_first = (&a.device_id, &a.iface_id) <= (&b.device_id, &b.iface_id);
    if is_first { (a, b) } else { (b, a) }
}

/// Whether a link stands for a cable: one over the air does not, nor one that is only a guess.
pub(crate) fn is_a_cable(link: &Link) -> bool {
    let said = link.link_type.as_deref().unwrap_or_default().to_lowercase();
    link.inferred != Some(true)
        && !["wi-fi", "wifi", "wireless", "wlan", "802.11"].iter().any(|w| said.contains(w))
}

impl Comparison {
    /// What is left may name a port that has a cable to another device by now. It is the link of that
    /// cable, unless the cable has one.
    fn find_elsewhere(&mut self, fleet: &Fleet, wiring: &Wiring) {
        let with_cable = || self.cabled.iter().chain(&self.moved);
        let has_cable: HashSet<&Id> = with_cable().map(|(id, _)| id).collect();
        let mut drawn: HashMap<(PortRef, PortRef), Id> =
            with_cable().map(|(id, run)| (both_ends(run), id.clone())).collect();
        let in_parts: HashSet<Id> = with_cable().flat_map(|(_, run)| run.cables.clone()).collect();
        let (mut open, mut elsewhere, mut left_over) = (Vec::new(), Vec::new(), Vec::new());
        let left = fleet
            .document
            .links
            .iter()
            .filter(|l| !has_cable.contains(&l.id) && l.source_id != l.target_id && is_a_cable(l));
        let joined = joined_panels(fleet.document);
        for link in left {
            let (mut lines, mut others, mut taken) = (Vec::new(), Vec::new(), None);
            for (own, port, far) in [
                (&link.source_id, &link.source_iface_id, &link.target_id),
                (&link.target_id, &link.target_iface_id, &link.source_id),
            ] {
                let (Some(device), Some(far)) = (fleet.device(own), fleet.device(far)) else { continue };
                let is_panel = passes_through(&device.device_type);
                let at = match port {
                    Some(port) => Some(port.clone()),
                    // Without a port it is clear only where there is one for it.
                    None if is_panel => None,
                    None => only_port(device),
                };
                let Some(iface_id) = at else { continue };
                let all = wiring.lines_at(&PortRef { device_id: own.clone(), iface_id }, &joined);
                // A panel has a switch on one side and a computer on the other. Where one of the two
                // has its link, this one is for the other.
                let one_has = is_panel && all.iter().any(|line| drawn.contains_key(&both_ends(line)));
                for line in all {
                    let other = fleet.device(&line.b.device_id);
                    let same = other.is_some_and(|d| fleet.is_mounted(d) == fleet.is_mounted(far));
                    match drawn.get(&both_ends(&line)) {
                        Some(by) if same || !is_panel => taken = taken.or(Some(by.clone())),
                        Some(_) => {}
                        None if line.cables.iter().all(|c| in_parts.contains(c)) => {}
                        None if same || !is_panel || one_has => {
                            lines.push((!same, device.interfaces.len(), line))
                        }
                        None => others.push((true, device.interfaces.len(), line)),
                    }
                }
            }
            // Its other end is in use for another link, so the cable in this one is the one it has.
            if lines.is_empty() && taken.is_some() {
                lines = others;
            }
            // The gear at the end of a line keeps it: what moves about is the other end, at the switch.
            lines.sort_by_key(|(other, ports, _)| (*other, *ports));
            let lines: Vec<Circuit> = lines.into_iter().map(|(.., line)| line).collect();
            open.push((link.id.clone(), lines, taken));
        }
        let runs: Vec<Vec<_>> =
            open.iter().map(|(_, lines, _)| lines.iter().map(both_ends).collect()).collect();
        let chosen = one_for_each(&runs);
        for ((id, ..), (at, runs)) in open.iter().zip(chosen.iter().zip(&runs)) {
            if let Some(at) = at {
                drawn.insert(runs[*at].clone(), id.clone());
            }
        }
        for (((id, mut lines, taken), at), runs) in open.into_iter().zip(chosen).zip(runs) {
            match (at, taken.or_else(|| drawn.get(runs.first()?).cloned())) {
                (Some(at), _) => elsewhere.push((id, lines.swap_remove(at))),
                (None, Some(by)) => left_over.push((id, by)),
                (None, None) => {}
            }
        }
        if elsewhere.is_empty() && left_over.is_empty() {
            return;
        }
        let gone: HashSet<&Id> =
            elsewhere.iter().map(|(id, _)| id).chain(left_over.iter().map(|(id, _)| id)).collect();
        let before = self.not_cabled.len();
        self.not_cabled.retain(|(id, _)| !gone.contains(id));
        self.not_racked = self.not_racked.saturating_sub(gone.len() - (before - self.not_cabled.len()));
        // All of a run is on the diagram too where one link goes to the outlet and one on from there.
        let has_link: HashSet<&Id> =
            in_parts.iter().chain(elsewhere.iter().flat_map(|(_, run)| &run.cables)).collect();
        self.not_drawn.retain(|run| !run.cables.iter().all(|c| has_link.contains(c)));
        (self.elsewhere, self.left_over) = (elsewhere, left_over);
    }
}

/// Which of its ways each one takes, the first it can, so that no two take the same and as many as
/// possible have one.
pub(crate) fn one_for_each<T: Eq + std::hash::Hash>(ways: &[Vec<T>]) -> Vec<Option<usize>> {
    fn find<'a, T: Eq + std::hash::Hash>(
        own: usize,
        ways: &'a [Vec<T>],
        seen: &mut HashSet<&'a T>,
        taken: &mut HashMap<&'a T, usize>,
        out: &mut [Option<usize>],
    ) -> bool {
        for (at, way) in ways[own].iter().enumerate() {
            if !seen.insert(way) {
                continue;
            }
            let by = taken.get(way).copied();
            if by.is_none_or(|by| find(by, ways, seen, taken, out)) {
                taken.insert(way, own);
                out[own] = Some(at);
                return true;
            }
        }
        false
    }
    let (mut taken, mut out) = (HashMap::new(), vec![None; ways.len()]);
    for own in 0..ways.len() {
        find(own, ways, &mut HashSet::new(), &mut taken, &mut out);
    }
    out
}

/// The ports of panels and outlets on the diagram that links end at.
pub(crate) fn joined_panels(document: &Document) -> HashSet<PortRef> {
    let ends = document.links.iter().flat_map(|l| {
        [(&l.source_id, l.source_iface_id.as_ref()), (&l.target_id, l.target_iface_id.as_ref())]
    });
    let is_panel = |id: &Id| {
        document.devices.get(id.as_str()).is_some_and(|d| passes_through(&d.device_type) && !is_parked(d))
    };
    ends.filter(|(id, _)| is_panel(id))
        .filter_map(|(id, port)| Some(PortRef { device_id: id.clone(), iface_id: port?.clone() }))
        .collect()
}

/// The one port for the network that a device has.
fn only_port(device: &Device) -> Option<Id> {
    let mut all = device.interfaces.iter().filter(|p| {
        let plug = bare_connector(device, p);
        !is_power_port(device, p) && !plug.is_service()
    });
    let first = all.next()?;
    all.next().is_none().then(|| first.id.clone())
}

/// What to say on paper where the links and the cables disagree. Nothing to compare costs nothing.
pub fn unsettled_links(document: &Document) -> Option<String> {
    let has_both = !document.links.is_empty() && !document.rack_cables.is_empty();
    has_both.then(|| compare_with_diagram(document).unsettled_words())?
}

/// Compares the network diagram with the cabling.
pub fn compare_with_diagram(document: &Document) -> Comparison {
    compare(&Fleet::new(document), Wiring::new(document).circuits())
}

/// Wires a panel's front ports to its rear ones: to the free rear ports in order,
/// then to new ones named after the front with an `r`. Pairs already made are
/// kept, so doing it again changes nothing. Returns how many pairs it made.
pub fn wire_panel(panel: &mut Device) -> usize {
    wire_ports(panel, |_| true)
}

/// The same for some of its ports.
fn wire_ports(panel: &mut Device, which: impl Fn(&Interface) -> bool) -> usize {
    let through: HashMap<&Id, Option<&Id>> =
        panel.interfaces.iter().map(|p| (&p.id, p.through_to.as_ref().filter(|t| **t != p.id))).collect();
    let is_wired = |p: &&Interface| {
        through
            .get(&p.id)
            .copied()
            .flatten()
            .is_some_and(|t| through.get(t).copied().flatten() == Some(&p.id))
    };
    let wired: HashSet<Id> = panel.interfaces.iter().filter(is_wired).map(|p| p.id.clone()).collect();
    let free = |side: Side| {
        let ports = panel.interfaces.iter().enumerate();
        let ports =
            ports.filter(|(_, p)| Side::of(p.side.as_ref()) == side && !wired.contains(&p.id) && which(p));
        ports.map(|(i, _)| i).collect::<Vec<usize>>()
    };
    let (fronts, mut rears) = (free(Side::Front), free(Side::Rear));
    for &front in &fronts {
        let front_id = panel.interfaces[front].id.clone();
        // One panel can hold copper and fibre, and neither turns into the other.
        let takes = |port: usize| connector(panel, &panel.interfaces[port]);
        let rear = rears.iter().position(|rear| fits_directly(takes(front), takes(*rear)));
        let rear_id = match rear.map(|at| rears.remove(at)) {
            Some(rear) => {
                panel.interfaces[rear].through_to = Some(front_id);
                panel.interfaces[rear].id.clone()
            }
            None => {
                let name = format!("{}r", panel.interfaces[front].name);
                let kind = panel.interfaces[front].kind.clone();
                let rear = Interface {
                    side: Some(Face::Rear),
                    through_to: Some(front_id),
                    kind,
                    ..Interface::new(name)
                };
                let id = rear.id.clone();
                panel.interfaces.push(rear);
                id
            }
        };
        panel.interfaces[front].through_to = Some(rear_id);
    }
    fronts.len()
}

/// How many front ports of a panel are not wired to a rear one.
pub fn unwired(panel: &Device) -> usize {
    let fronts = panel.interfaces.iter().filter(|p| Side::of(p.side.as_ref()) == Side::Front);
    fronts.filter(|p| wired_through(panel, p).is_none()).count()
}

/// Whether every front port of a panel is wired to a rear one.
pub fn is_fully_wired(panel: &Device) -> bool {
    unwired(panel) == 0
}

/// After an edit, whatever it was: a patch panel is wired straight through from the start, so new
/// ports of one get their other side. The rear of a port that was renamed or taken away goes with
/// it. A panel that was there without wiring stays as it is, and so does a pair undone by hand.
pub fn keep_backs(before: &Document, after: &mut Document) {
    let mut changed = Vec::new();
    for now in after.devices.iter().filter(|d| d.device_type == DeviceType::PatchPanel) {
        let was = before.devices.get(now.id.as_str());
        if was.is_some_and(|was| was.interfaces == now.interfaces) {
            continue;
        }
        let old: &[Interface] = was.map_or(&[], |d| &d.interfaces);
        let mut panel = now.clone();
        for front in old {
            let Some(rear) = was.and_then(|d| wired_through(d, front)) else { continue };
            if Side::of(front.side.as_ref()) != Side::Front || rear.name != format!("{}r", front.name) {
                continue;
            }
            match now.interface(front.id.as_str()) {
                Some(front) => {
                    let own = |p: &&mut Interface| p.id == rear.id && p.name == rear.name;
                    if let Some(rear) = panel.interfaces.iter_mut().find(own) {
                        rear.name = format!("{}r", front.name);
                    }
                }
                None => {
                    let end = PortRef { device_id: now.id.clone(), iface_id: rear.id.clone() };
                    if !after.rack_cables.iter().any(|c| c.a_end == end || c.b_end == end) {
                        panel.interfaces.retain(|p| {
                            p.id != rear.id || p.through_to.as_ref().is_some_and(|to| *to != front.id)
                        });
                    }
                }
            }
        }
        let known: HashSet<&Id> = old.iter().map(|p| &p.id).collect();
        let is_new = |p: &&Interface| !known.contains(&p.id);
        let wired = |d: &Device| d.interfaces.iter().any(|p| p.through_to.is_some());
        // A copy is like the first, with the pairs that it has.
        let goes_through = if old.is_empty() { !wired(now) } else { was.is_some_and(wired) };
        if goes_through {
            wire_ports(&mut panel, |p| is_new(&p));
        }
        if panel != *now {
            changed.push(panel);
        }
    }
    for panel in changed {
        after.devices.update(panel.id.clone().as_str(), |d| *d = panel);
    }
}

/// Wires one port of a panel to another, or to nothing. Whatever either was wired
/// to before is let go. Refuses ports that are not there or do not fit.
pub fn wire_pair(panel: &mut Device, port: &Id, to: Option<&Id>) -> Result<(), ConnectError> {
    let there = |id: &Id| panel.interface(id.as_str()).ok_or(ConnectError::NoPort);
    let from = there(port)?;
    if to == Some(port) {
        return Err(ConnectError::SamePort);
    }
    if let Some(to) = to {
        let to = there(to)?;
        fit::check((panel, from), (panel, to))?;
        // A panel only hands on. Nothing goes in between its two sides.
        if !fits_directly(connector(panel, from), connector(panel, to)) {
            return Err(ConnectError::Panel);
        }
    }
    for p in &mut panel.interfaces {
        let points_at = |id: Option<&Id>| id.is_some() && p.through_to.as_ref() == id;
        if p.id == *port {
            p.through_to = to.cloned();
        } else if Some(&p.id) == to {
            p.through_to = Some(port.clone());
        } else if points_at(Some(port)) || points_at(to) {
            p.through_to = None;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use nexmap_model::{DeviceType::*, Link};

    use super::*;
    use crate::testing::*;

    fn end(id: &str, device_type: nexmap_model::DeviceType) -> Device {
        with_ports(racked(id, device_type, 1, 1), 2)
    }
    fn path(trace: &Trace) -> Vec<String> {
        trace.hops.iter().map(|h| h.port.iface_id.to_string()).collect()
    }
    fn run(
        devices: impl IntoIterator<Item = Device>,
        cables: impl IntoIterator<Item = RackCable>,
        start: (&str, &str),
    ) -> Trace {
        let (design, start) = (document([], devices, cables), at(start.0, start.1));
        let whole = trace(&design, &start);
        assert_eq!(Wiring::around(&design, &start).trace(&start), whole);
        whole
    }

    #[test]
    fn a_run_goes_through_panels_to_the_port_at_the_far_end() {
        let cables = [
            cable("1", ("sw", "sw-0"), ("a", "af1")),
            cable("2", ("a", "ar1"), ("b", "bf1")),
            cable("3", ("b", "br1"), ("srv", "srv-0")),
        ];
        let t = run(
            [end("sw", Switch), panel("a", 1), panel("b", 1), end("srv", Server)],
            cables,
            ("sw", "sw-0"),
        );
        assert_eq!(path(&t), ["sw-0", "af1", "ar1", "bf1", "br1", "srv-0"]);
        assert_eq!(t.far_end(), Some(&at("srv", "srv-0")));
        assert_eq!(t.cables().count(), 3);
        assert_eq!((&t.hops[1].via, &t.hops[2].via), (&Via::Cable("1".into()), &Via::Panel));
    }

    #[test]
    fn a_line_that_is_drawn_to_a_panel_is_followed_through_it() {
        let far = |cables: Vec<RackCable>, port: &str| {
            let doc = document([], [end("sw", Switch), panel("a", 2), end("ap", AccessPoint)], cables);
            let wiring = Wiring::new(&doc);
            wiring.leads_on(&at("a", port)).map(|(d, p)| format!("{} {}", d.id, p.id))
        };
        let patched = || vec![cable("1", ("sw", "sw-1"), ("a", "af1"))];
        for port in ["af1", "ar1"] {
            assert_eq!(far(patched(), port).as_deref(), Some("sw sw-1"), "{port}");
        }
        assert_eq!(far(patched(), "af2"), None, "no cable goes on from there");
        let doc = document([], [end("sw", Switch), end("ap", AccessPoint)], []);
        assert_eq!(Wiring::new(&doc).beyond(&at("sw", "sw-0")), None, "a switch is an end");
    }

    #[test]
    fn a_run_never_goes_through_a_switch() {
        let cables = [cable("1", ("a", "a-0"), ("sw", "sw-0")), cable("2", ("sw", "sw-1"), ("b", "b-0"))];
        let mut sw = end("sw", Switch);
        sw.interfaces[0].through_to = Some("sw-1".into());
        sw.interfaces[1].through_to = Some("sw-0".into());
        let t = run([end("a", Server), sw, end("b", Server)], cables, ("a", "a-0"));
        assert_eq!((path(&t), t.end), (vec!["a-0".into(), "sw-0".into()], TraceEnd::Reached));
    }

    #[test]
    fn a_run_stops_where_a_pass_through_is_missing_or_one_sided() {
        let wired = |through: Option<&str>, back: Option<&str>| {
            let mut p = device("pp", PatchPanel);
            p.interfaces = vec![
                Interface { through_to: through.map(Into::into), ..port("f") },
                Interface { through_to: back.map(Into::into), ..port("r") },
            ];
            p
        };
        for panel in [
            wired(None, None),
            wired(Some("r"), None),
            wired(None, Some("f")),
            wired(Some("f"), None),
            wired(Some("ghost"), Some("f")),
            wired(Some("sw-0"), None),
        ] {
            let cables = [cable("1", ("sw", "sw-0"), ("pp", "f")), cable("2", ("pp", "r"), ("srv", "srv-0"))];
            let t = run([end("sw", Switch), panel, end("srv", Server)], cables, ("sw", "sw-0"));
            assert_eq!((path(&t), t.end), (vec!["sw-0".into(), "f".into()], TraceEnd::NotWired));
        }
    }

    #[test]
    fn two_cables_on_a_port_are_reported_and_neither_is_picked() {
        let cables = [
            cable("1", ("sw", "sw-0"), ("pp", "ppf1")),
            cable("2", ("pp", "ppr1"), ("a", "a-0")),
            cable("3", ("pp", "ppr1"), ("b", "b-0")),
        ];
        let t = run(
            [end("sw", Switch), panel("pp", 1), end("a", Server), end("b", Server)],
            cables,
            ("sw", "sw-0"),
        );
        assert_eq!((path(&t).len(), t.end), (3, TraceEnd::SeveralCables));
    }

    #[test]
    fn rings_and_self_cables_end_as_loops() {
        let ring = [cable("1", ("a", "ar1"), ("b", "bf1")), cable("2", ("b", "br1"), ("a", "af1"))];
        assert_eq!(run([panel("a", 1), panel("b", 1)], ring, ("a", "af1")).end, TraceEnd::Loop);
        assert_eq!(
            run([panel("a", 1)], [cable("1", ("a", "ar1"), ("a", "af1"))], ("a", "af1")).end,
            TraceEnd::Loop
        );
        let own = [cable("1", ("s", "s-0"), ("s", "s-0"))];
        assert_eq!(run([end("s", Switch)], own, ("s", "s-0")).end, TraceEnd::Loop);
    }

    #[test]
    fn a_chain_that_is_too_long_is_cut_off_at_the_limit() {
        let panels: Vec<_> = (0..MAX_HOPS).map(|i| panel(&format!("p{i}-"), 1)).collect();
        let cables: Vec<_> = (0..MAX_HOPS - 1)
            .map(|i| {
                let (a, b) = (format!("p{i}-"), format!("p{}-", i + 1));
                cable(&i.to_string(), (&a, &format!("{a}r1")), (&b, &format!("{b}f1")))
            })
            .collect();
        let t = run(panels, cables, ("p0-", "p0-r1"));
        assert_eq!((t.hops.len(), t.end), (MAX_HOPS, TraceEnd::TooLong));
    }

    #[test]
    fn a_missing_port_or_device_traces_nowhere() {
        assert!(run([], [], ("ghost", "x")).hops.is_empty());
        assert!(run([end("s", Switch)], [], ("s", "ghost")).hops.is_empty());
        let t = run([end("s", Switch)], [cable("1", ("s", "s-0"), ("ghost", "x"))], ("s", "s-0"));
        assert_eq!((path(&t), t.end), (vec!["s-0".into(), "x".into()], TraceEnd::Open));
    }

    #[test]
    fn any_cabling_at_all_ends_within_the_limit_and_visits_no_port_twice() {
        for seed in 1..=150 {
            let mut dice = Dice(seed);
            let devices: Vec<Device> = (0..2 + dice.below(5))
                .map(|i| {
                    if dice.one_in(2) {
                        return end(&format!("d{i}"), Switch);
                    }
                    let mut p = panel(&format!("p{i}"), 1 + dice.below(2));
                    if dice.one_in(3) {
                        let own = p.interfaces[0].id.clone();
                        p.interfaces[0].through_to = Some(if dice.one_in(2) { own } else { "ghost".into() });
                    }
                    p
                })
                .collect();
            let ports: Vec<PortRef> = devices
                .iter()
                .flat_map(|d| d.interfaces.iter().map(|i| at(d.id.as_str(), i.id.as_str())))
                .collect();
            let cables: Vec<RackCable> = (0..dice.below(ports.len()))
                .map(|i| {
                    let (a, b) = (&ports[dice.below(ports.len())], &ports[dice.below(ports.len())]);
                    RackCable { id: i.to_string().into(), ..RackCable::new(a.clone(), b.clone(), "#000") }
                })
                .collect();
            let doc = document([], devices, cables);
            let wiring = Wiring::new(&doc);
            for start in &ports {
                let t = wiring.trace(start);
                assert!((1..=MAX_HOPS).contains(&t.hops.len()));
                let visited: HashSet<_> = t.hops.iter().map(|h| &h.port).collect();
                assert_eq!(visited.len(), t.hops.len());
                let from_an_end = wiring.port(start).is_some_and(|(d, _)| !passes_through(&d.device_type));
                if let Some(far) = t.far_end().filter(|_| from_an_end) {
                    let mut back = path(&wiring.trace(far));
                    back.reverse();
                    assert_eq!(back, path(&t));
                }
            }
            wiring.circuits();
        }
    }

    fn compared(links: Vec<Link>, cables: Vec<RackCable>) -> Comparison {
        let mut pp = panel("pp", 1);
        (pp.rack_id, pp.ru) = (Some("r1".into()), Some(5));
        let mut doc = document(
            [rack("r1", 42)],
            [
                end("sw", Switch),
                end("srv", Server),
                pp,
                with_ports(device("off", Server), 2),
                end("ups", Ups),
            ],
            cables,
        );
        doc.links.extend(links);
        compare_with_diagram(&doc)
    }
    fn named(link: Link, a: Option<&str>, b: Option<&str>) -> Link {
        Link { source_iface_id: a.map(Into::into), target_iface_id: b.map(Into::into), ..link }
    }

    #[test]
    fn a_link_is_matched_to_the_run_that_carries_it_in_either_direction() {
        let through =
            vec![cable("1", ("sw", "sw-0"), ("pp", "ppf1")), cable("2", ("pp", "ppr1"), ("srv", "srv-0"))];
        let c = compared(vec![link("l", "srv", "sw")], through.clone());
        assert!(c.matches());
        assert_eq!((c.cabled[0].1.hops, c.cabled[0].1.cables.len()), (4, 2));
        let c = compared(vec![], through[..1].to_vec());
        assert_eq!((c.loose_cables, c.not_drawn.len()), (1, 0));
    }

    #[test]
    fn one_run_carries_one_link_and_a_named_port_must_match() {
        let two =
            vec![cable("1", ("sw", "sw-0"), ("srv", "srv-0")), cable("2", ("sw", "sw-1"), ("srv", "srv-1"))];
        assert_eq!(compared(vec![link("l", "sw", "srv")], two.clone()).not_drawn.len(), 1);
        assert!(compared(vec![link("a", "sw", "srv"), link("b", "sw", "srv")], two.clone()).matches());
        // The unnamed link comes first, but must not take the run the other names.
        let links =
            vec![link("any", "sw", "srv"), named(link("n", "sw", "srv"), Some("sw-0"), Some("srv-0"))];
        assert!(compared(links, two.clone()).matches());
        let wrong =
            compared(vec![named(link("n", "sw", "srv"), Some("sw-0"), Some("srv-0"))], two[1..].to_vec());
        assert_eq!((wrong.moved.len(), wrong.not_cabled.len(), wrong.not_drawn.len()), (1, 0, 0));
        assert!(
            compared(vec![named(link("h", "sw", "srv"), Some("sw-0"), None)], two[..1].to_vec()).matches()
        );
    }

    #[test]
    fn a_camera_that_is_cabled_and_drawn_agrees_too() {
        let cables = vec![cable("1", ("sw", "sw-0"), ("off", "off-0"))];
        for link in [link("l", "sw", "off"), named(link("l", "sw", "off"), Some("sw-0"), Some("off-0"))] {
            let c = compared(vec![link], cables.clone());
            assert!(c.matches());
            assert_eq!((c.cabled.len(), c.not_racked), (1, 0));
        }
        let other = named(link("l", "sw", "off"), Some("sw-1"), Some("off-0"));
        let c = compared(vec![other], cables.clone());
        assert_eq!((c.moved.len(), c.not_cabled.len(), c.not_drawn.len(), c.not_racked), (1, 0, 0, 0));
        // One cable says nothing about a second line to it.
        let c = compared(vec![link("l", "sw", "off"), link("m", "sw", "off")], cables);
        assert!(c.matches());
        assert_eq!((c.cabled.len(), c.not_racked), (1, 1));
    }

    #[test]
    fn a_camera_behind_a_panel_agrees_however_its_link_is_drawn() {
        let through =
            vec![cable("1", ("sw", "sw-0"), ("pp", "ppf1")), cable("2", ("pp", "ppr1"), ("off", "off-0"))];
        // To the switch, with its ports and without.
        for link in [link("l", "off", "sw"), named(link("l", "off", "sw"), Some("off-0"), Some("sw-0"))] {
            let c = compared(vec![link], through.clone());
            assert!(c.matches());
            assert_eq!((c.cabled[0].1.cables.len(), c.cabled.len(), c.not_racked), (2, 1, 0));
        }
        // As far as the panel, which leaves the way on to the switch to be drawn.
        let to_panel = named(link("l", "off", "pp"), Some("off-0"), Some("ppr1"));
        let c = compared(vec![to_panel.clone()], through.clone());
        assert_eq!((c.cabled.len(), c.not_cabled.len(), c.not_drawn.len(), c.not_racked), (1, 0, 1, 0));
        // From panel to panel all of it is there.
        let on = named(link("m", "pp", "sw"), Some("ppf1"), Some("sw-0"));
        let c = compared(vec![to_panel, on], through.clone());
        assert!(c.matches());
        assert_eq!((c.cabled.len(), c.not_racked), (2, 0));
        // Without its ports nobody knows which one of the panel is meant.
        assert_eq!(compared(vec![link("l", "off", "pp")], through).not_racked, 1);
    }

    #[test]
    fn two_cables_to_a_camera_stay_two() {
        let two =
            vec![cable("1", ("sw", "sw-0"), ("off", "off-0")), cable("2", ("sw", "sw-1"), ("off", "off-1"))];
        let c = compared(vec![link("a", "sw", "off")], two.clone());
        assert_eq!((c.cabled.len(), c.not_drawn.len()), (1, 1), "the second is missing");
        let own = |id: &str, port: &str| {
            named(link(id, "sw", "off"), Some(&format!("sw-{port}")), Some(&format!("off-{port}")))
        };
        for links in
            [vec![link("a", "sw", "off"), link("b", "sw", "off")], vec![own("a", "1"), own("b", "0")]]
        {
            let c = compared(links, two.clone());
            assert!(c.matches());
            let cables: HashSet<_> = c.cabled.iter().map(|(_, run)| &run.cables).collect();
            assert_eq!((c.cabled.len(), cables.len(), c.not_racked), (2, 2, 0));
        }
    }

    #[test]
    fn power_runs_and_links_outside_a_rack_are_not_discrepancies() {
        let c = compared(vec![link("l", "sw", "off")], vec![cable("1", ("ups", "ups-0"), ("srv", "srv-0"))]);
        assert!(c.matches());
        assert_eq!((c.power.len(), c.not_racked), (1, 1));
        assert_eq!(
            compared(vec![link("l", "sw", "srv")], vec![]).not_cabled,
            [("l".into(), Missing::NoCable)]
        );
    }

    #[test]
    fn wiring_a_panel_makes_the_missing_rear_ports_once() {
        let mut p = with_ports(device("pp", PatchPanel), 2);
        assert_eq!(wire_panel(&mut p), 2);
        assert_eq!(
            p.interfaces.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
            ["pp-0", "pp-1", "pp-0r", "pp-1r"]
        );
        let before = p.clone();
        assert_eq!(wire_panel(&mut p), 0);
        assert_eq!(p, before);

        let rear = |id| Interface { side: Some(Face::Rear), ..port(id) };
        let mut odd = device("pp", PatchPanel);
        odd.interfaces = vec![port("f1"), port("f2"), rear("r1")];
        assert_eq!(wire_panel(&mut odd), 2);
        assert_eq!(odd.interfaces[0].through_to, Some("r1".into()));
        assert_eq!((odd.interfaces.len(), odd.interfaces[3].name.as_str()), (4, "f2r"));
        assert_eq!(wire_panel(&mut panel("x", 24)), 0);
    }

    #[test]
    fn wiring_one_pair_lets_go_of_the_old_ones() {
        let mut p = panel("x", 3);
        assert!(is_fully_wired(&p));
        wire_pair(&mut p, &"xf1".into(), Some(&"xr2".into())).unwrap();
        let partner = |p: &Device, id: &str| wired_through(p, p.interface(id).unwrap()).map(|q| q.id.clone());
        assert_eq!(partner(&p, "xf1"), Some("xr2".into()));
        assert_eq!((partner(&p, "xf2"), partner(&p, "xr1")), (None, None));
        assert_eq!(partner(&p, "xf3"), Some("xr3".into()));
        assert!(!is_fully_wired(&p));
        wire_pair(&mut p, &"xf1".into(), None).unwrap();
        assert_eq!(partner(&p, "xr2"), None);
        assert!(wire_pair(&mut p, &"xf1".into(), Some(&"xf1".into())).is_err());
        assert!(wire_pair(&mut p, &"gone".into(), None).is_err());
        p.interfaces[0].kind = Some("RJ45".into());
        p.interfaces[1].kind = Some("LC".into());
        let (front, rear) = (p.interfaces[0].id.clone(), p.interfaces[1].id.clone());
        assert!(matches!(wire_pair(&mut p, &front, Some(&rear)), Err(ConnectError::Panel)));
    }

    #[test]
    fn a_new_panel_is_wired_and_one_that_was_there_is_left_alone() {
        let plain = with_ports(device("old", PatchPanel), 3);
        let before = document([], [plain], []);
        let mut after = before.clone();
        after.devices.insert(with_ports(device("new", PatchPanel), 3));
        after.devices.insert(with_ports(device("switch", Switch), 3));
        after.devices.update("old", |d| d.name = "Renamed".into());
        keep_backs(&before, &mut after);
        let open = |d: &Document, id: &str| unwired(d.devices.get(id).unwrap());
        assert_eq!((open(&after, "new"), open(&after, "old")), (0, 3));
        assert_eq!(after.devices.get("switch").unwrap().interfaces.len(), 3);
        assert_eq!(after.devices.get("new").unwrap().count_ports(|_| true), (3, 3));

        // A pair undone by hand stays so, a new port gets its back, and what is behind a port is
        // called like it and goes with it.
        let before = after;
        let mut after = before.clone();
        after.devices.update("new", |d| {
            wire_pair(d, &"new-0".into(), None).unwrap();
            d.interfaces[1].name = "B".into();
            d.interfaces.remove(2);
            d.interfaces.push(port("more"));
        });
        keep_backs(&before, &mut after);
        let now = after.devices.get("new").unwrap();
        let names: Vec<&str> = now.interfaces.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["new-0", "B", "new-0r", "Br", "more", "morer"]);
        assert_eq!(unwired(now), 1);
        // A copy has the pairs of the first.
        let mut copied = after.clone();
        copied.devices.insert(Device { id: "copy".into(), ..now.clone() });
        keep_backs(&after, &mut copied);
        assert_eq!(copied.devices.get("copy").unwrap().interfaces, now.interfaces);
        assert_eq!(unwired(copied.devices.get("old").unwrap()), 3);
    }

    #[test]
    fn a_run_is_called_the_same_from_both_of_its_ends() {
        // A phone, a panel and a switch, and only the front of the panel has its cable.
        let mut open = with_ports(device("pp", PatchPanel), 1);
        let gear = [with_ports(device("sw", Switch), 1), open.clone()];
        let cables = [cable("c", ("sw", "sw-0"), ("pp", "pp-0"))];
        let told = |d: &Document| ["sw", "pp"].map(|id| Wiring::new(d).whole(&at(id, &format!("{id}-0"))).2);
        let doc = document([], gear.clone(), cables.clone());
        assert_eq!(told(&doc), [Some(TraceEnd::NotWired); 2]);
        wire_panel(&mut open);
        let doc = document([], [gear[0].clone(), open], cables);
        assert_eq!(told(&doc), [Some(TraceEnd::Open); 2]);
    }
}
