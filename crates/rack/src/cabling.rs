//! Patch cables: which managers they run through, how long they need to be, the
//! path to draw for each, and connecting two ports.

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
};

use nexmap_engine::{
    LengthUnit,
    fit::{self, Answer, Case, Connector, Misfit, cable::Family, connector, fits, fits_directly},
};
use nexmap_model::{
    Device, DeviceType, Document, Id, Interface, PartKind, Point, PortRef, PowerFeed, Rack, RackCable,
};

use crate::{
    Fleet,
    faceplate::port_side,
    gear::{Feed, Side, is_cable_manager, is_pdu, is_power_port, is_transfer_switch, passes_through},
    joining::{facts, legs_of},
    layout::{CHANNEL_MM, Row, UNIT_MM},
    parts::supplies_of,
    placement::{Fixing, Slot, belongs_in_a_rack},
    power::{
        RackPower, is_battery, is_outlet, keep_feeds, leads, nearest_outlet, planned_feeds, share_feeds,
    },
    solid::Seat,
    trace::{Wiring, wired_through},
};

mod lengths;
mod ways;
pub use lengths::{
    Anew, Estimate, Lengths, estimate_anew, estimates, fill_lengths, measure_anew, stock_length,
    stock_lengths,
};
pub(crate) use ways::{End, Way, Ways};

/// A horizontal manager holds the cords of gear up to this many units away.
pub const MANAGER_REACH: i64 = 3;
/// About how many cords each unit of a horizontal manager holds.
pub const CORDS_PER_UNIT: usize = 24;
/// Gear with this many cords and no manager near gets a suggestion.
pub const DENSE_CORDS: usize = 12;

/// The colour a cable gets unless another is picked.
pub const DEFAULT_COLOUR: &str = "#2563eb";
/// The colours on offer for a cable, with their names.
pub const COLOURS: [(&str, &str); 9] = [
    ("#2563eb", "Blue"),
    ("#0284c7", "Sky"),
    ("#059669", "Green"),
    ("#eab308", "Yellow"),
    ("#ea580c", "Orange"),
    ("#dc2626", "Red"),
    ("#9333ea", "Purple"),
    ("#737373", "Grey"),
    ("#e5e5e5", "White"),
];

/// How full a cable manager is.
#[derive(Clone, Debug, PartialEq)]
pub struct ManagerFill {
    pub manager: Id,
    pub cords: usize,
    /// About how many it holds. `None` for a vertical manager, whose capacity
    /// depends on a width and depth nobody records.
    pub capacity: Option<usize>,
}

impl ManagerFill {
    pub fn is_over(&self) -> bool {
        self.capacity.is_some_and(|c| self.cords > c)
    }
}

/// Which cable managers each cord runs through.
///
/// A cord leaves its gear into the nearest horizontal manager, runs along the
/// vertical one, and leaves by the horizontal manager nearest its other end. One
/// that stays in a single horizontal manager never reaches the vertical one, and one between
/// two ports straight above each other goes through neither.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lanes {
    /// Managers by cable, from the A end. A cable without any is left out.
    pub routes: HashMap<Id, Vec<Id>>,
    /// Horizontal managers first, then by rack and unit.
    pub fill: Vec<ManagerFill>,
    /// Gear with many cords and no manager near, the most cords first.
    pub unmanaged: Vec<(Id, usize)>,
}

pub(crate) struct Managers<'a> {
    by_place: HashMap<(&'a str, Side), Vec<(Slot, &'a Device)>>,
}

impl<'a> Managers<'a> {
    pub(crate) fn new(fleet: &Fleet<'a>) -> Self {
        let mut by_place: HashMap<_, Vec<_>> = HashMap::new();
        for rack in fleet.racks() {
            for device in fleet.gear_in(rack.id.as_str()).iter().copied().filter(|d| is_cable_manager(d)) {
                let slot = Slot::of(device);
                by_place.entry((rack.id.as_str(), slot.side)).or_default().push((slot, device));
            }
        }
        // The lowest first, so it wins a tie.
        by_place.values_mut().for_each(|m| m.sort_by_key(|(s, _)| s.ru));
        Self { by_place }
    }

    /// The horizontal and vertical managers that hold a device's cords.
    pub(crate) fn beside(&self, device: &Device) -> [Option<&'a Device>; 2] {
        let slot = Slot::of(device);
        let place = device.rack_id.as_ref().and_then(|r| self.by_place.get(&(r.as_str(), slot.side)));
        let Some(managers) = place.filter(|_| slot.fixing == Fixing::Rack && !is_cable_manager(device))
        else {
            return [None, None];
        };
        let gap = |m: &Slot| (i64::from(m.ru) - slot.top()).max(i64::from(slot.ru) - m.top()).max(0);
        let shared = |m: &Slot| m.top().min(slot.top()) - i64::from(m.ru.max(slot.ru)) + 1;
        let on = |fixing| managers.iter().filter(move |(s, _)| s.fixing == fixing);
        let level = on(Fixing::Rack).filter(|(s, _)| gap(s) <= MANAGER_REACH).min_by_key(|(s, _)| gap(s));
        let upright = on(Fixing::Rail).filter(|(s, _)| shared(s) > 0).min_by_key(|(s, _)| -shared(s));
        [level.map(|(_, d)| *d), upright.map(|(_, d)| *d)]
    }
}

impl Lanes {
    pub fn new(fleet: &Fleet) -> Self {
        let mut ways = Ways::new(fleet);
        let mut routes = HashMap::new();
        let mut cords: HashMap<&Id, usize> = HashMap::new();
        let mut loose: HashMap<&Id, usize> = HashMap::new();
        for cable in fleet.document.rack_cables.iter() {
            let ends = [&cable.a_end, &cable.b_end];
            for device in ends.iter().filter_map(|end| fleet.device(&end.device_id)) {
                let holds = Slot::of(device).fixing == Fixing::Rack && !is_cable_manager(device);
                if holds && fleet.is_mounted(device) && ways.managers.beside(device) == [None, None] {
                    *loose.entry(&device.id).or_default() += 1;
                }
            }
            // One whose other end is nowhere still goes into the managers beside it.
            let via = match ends.map(|end| ways.end(end)) {
                [Some(a), Some(b)] => Way::between(&a, &b).managers(&a, &b),
                ends => {
                    ends.into_iter().flatten().fold([None; 4], |_, end| [end.level, end.upright, None, None])
                }
            };
            let mut via: Vec<&Device> = via.into_iter().flatten().collect();
            let mut seen = HashSet::new();
            via.retain(|manager| seen.insert(&manager.id));
            for manager in &via {
                *cords.entry(&manager.id).or_default() += 1;
            }
            if !via.is_empty() {
                routes.insert(cable.id.clone(), via.into_iter().map(|d| d.id.clone()).collect());
            }
        }

        let mut fill = Vec::new();
        for fixing in [Fixing::Rack, Fixing::Rail] {
            for rack in fleet.racks() {
                let gear = fleet.gear_in(rack.id.as_str()).iter();
                let mut here: Vec<(Slot, &Device)> =
                    gear.filter(|d| is_cable_manager(d)).map(|d| (Slot::of(d), *d)).collect();
                here.retain(|(s, _)| s.fixing == fixing);
                here.sort_by_key(|(s, _)| s.ru);
                fill.extend(here.into_iter().map(|(slot, device)| {
                    ManagerFill {
                        manager: device.id.clone(),
                        cords: cords.get(&device.id).copied().unwrap_or(0),
                        capacity: (fixing == Fixing::Rack)
                            .then(|| CORDS_PER_UNIT * slot.span.min(Rack::MAX_UNITS) as usize),
                    }
                }));
            }
        }
        let mut unmanaged: Vec<(Id, usize)> =
            loose.into_iter().filter(|(_, n)| *n >= DENSE_CORDS).map(|(id, n)| (id.clone(), n)).collect();
        unmanaged.sort_by(|a, b| {
            b.1.cmp(&a.1).then_with(|| fleet.name(&a.0).cmp(fleet.name(&b.0))).then(a.0.cmp(&b.0))
        });
        Self { routes, fill, unmanaged }
    }

    /// "cm-01 (U22) → cm-02 (U35)", or nothing when no manager holds the cord.
    pub fn describe(&self, fleet: &Fleet, cable: &Id) -> String {
        let via = self.routes.get(cable).into_iter().flatten().filter_map(|id| fleet.device(id));
        via.map(|d| format!("{} ({})", d.name, Slot::of(d).units())).collect::<Vec<_>>().join(" → ")
    }
}

/// Why two ports cannot be joined.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum ConnectError {
    #[error("A cable needs two different ports.")]
    SamePort,
    #[error("That port is no longer there.")]
    NoPort,
    #[error(
        "{device} port {port} already has a cable. Move that one to another port first, or pick another port."
    )]
    Taken { cable: Id, device: String, port: String },
    /// Both sides of a port of a panel are in use. It says what is in each.
    #[error(
        "{device} port {port} has a cable on both sides: to {front} in front, and to {back} at the back. \
         Remove one of them first, or pick another port."
    )]
    Full { device: String, port: String, front: String, back: String },
    /// The back of a panel port has the cable of another room. The front would take this one.
    #[error(
        "{device} port {port} has a cable at the back already, to {back}. Cables from the rooms go there, \
         so pick another port, or put this one in front."
    )]
    Behind { front: PortRef, device: String, port: String, back: String },
    /// The front of a panel port is in use, and there is no back to go to.
    #[error("{device} port {port} has its patch in front, and its back is not wired yet.")]
    NotWired { panel: Id, device: String, port: String },
    #[error("The two ports are of different kinds, and a panel only passes a cable straight through.")]
    Panel,
    /// The plugs do not go in both. It says what would.
    #[error(transparent)]
    Misfit(#[from] Misfit),
}

/// Checks that a cable can join two ports.
pub fn check_connect(document: &Document, a: &PortRef, b: &PortRef) -> Result<(), ConnectError> {
    check_ends(document, a, b, None)
}

/// Whether a cable comes from the rooms: it begins at something that is in no rack and belongs in none.
pub fn is_from_a_room(document: &Document, end: &PortRef) -> bool {
    document.devices.get(end.device_id.as_str()).is_some_and(|d| !belongs_in_a_rack(d))
}

/// The back of a panel port that was meant for a cable from a room. That is where the building's
/// cables end, whether the front has its patch yet or not.
fn behind(document: &Document, meant: &PortRef, far: &PortRef) -> Option<PortRef> {
    let panel = document.devices.get(meant.device_id.as_str())?;
    let port = panel.interface(meant.iface_id.as_str())?;
    if panel.device_type != DeviceType::PatchPanel
        || Side::of(port.side.as_ref()) == Side::Rear
        || !is_from_a_room(document, far)
    {
        return None;
    }
    let back = PortRef { device_id: panel.id.clone(), iface_id: wired_through(panel, port)?.id.clone() };
    fit::check_ports(document, &back, far).is_ok().then_some(back)
}

/// Where the two ends of a new cable go. A port of a panel has two sides: a cable from a room goes to
/// the back, and any other to the side that is meant. Where that has its cable, the other takes this one.
/// So nobody has to turn the rack round.
pub fn settle_ends(document: &Document, a: PortRef, b: PortRef) -> Result<[PortRef; 2], ConnectError> {
    let back = [behind(document, &a, &b), behind(document, &b, &a)];
    let mut ends = [a, b];
    for (end, back) in ends.iter_mut().zip(back) {
        *end = back.unwrap_or_else(|| end.clone());
    }
    // Each end may have to give way once.
    for _ in 0..2 {
        let Err(why) = check_connect(document, &ends[0], &ends[1]) else { break };
        let at = usize::from(!has_cable(&why, document, &ends[0]));
        ends[at] = other_side(document, &ends[at], &ends[1 - at], why, None)?;
    }
    check_connect(document, &ends[0], &ends[1])?;
    Ok(ends)
}

/// The same for one end of a cable that is moved. One that is in front stays in front, and one that is
/// taken from the back to the front of the same port is meant to be there.
pub fn settle_move(
    document: &Document,
    cable: &str,
    plug: Plug,
    to: PortRef,
) -> Result<PortRef, ConnectError> {
    let ends = document.rack_cables.get(cable).ok_or(ConnectError::NoPort)?;
    let (from, far) = plug.of(ends);
    let is_in_front = behind(document, from, far).is_some();
    let to = match behind(document, &to, far).filter(|back| !is_in_front && back != from) {
        Some(back) => back,
        None => to,
    };
    let Err(why) = check_move(document, cable, plug, &to) else { return Ok(to) };
    let to = other_side(document, &to, far, why, Some(cable))?;
    check_move(document, cable, plug, &to)?;
    Ok(to)
}

/// Whether the cable in the way is in this port.
fn has_cable(why: &ConnectError, document: &Document, at: &PortRef) -> bool {
    let ConnectError::Taken { cable, .. } = why else { return false };
    document.rack_cables.get(cable.as_str()).is_some_and(|c| c.a_end == *at || c.b_end == *at)
}

/// The other side of a panel port that is taken, or why there is none.
fn other_side(
    document: &Document,
    at: &PortRef,
    far: &PortRef,
    why: ConnectError,
    moving: Option<&str>,
) -> Result<PortRef, ConnectError> {
    let device = document.devices.get(at.device_id.as_str()).filter(|d| passes_through(&d.device_type));
    let own = device.and_then(|d| Some((d, d.interface(at.iface_id.as_str())?)));
    let Some((device, port)) = own.filter(|_| has_cable(&why, document, at)) else { return Err(why) };
    let is_front = Side::of(port.side.as_ref()) == Side::Front;
    let Some(partner) = wired_through(device, port) else {
        return Err(match is_front {
            true => ConnectError::NotWired {
                panel: device.id.clone(),
                device: device.name.clone(),
                port: port.name.clone(),
            },
            false => why,
        });
    };
    let there = PortRef { device_id: device.id.clone(), iface_id: partner.id.clone() };
    let goes_to = |end: &PortRef| {
        let mut others = document.rack_cables.iter().filter(|c| Some(c.id.as_str()) != moving);
        let cable = others.find(|c| c.a_end == *end || c.b_end == *end)?;
        let far = if cable.a_end == *end { &cable.b_end } else { &cable.a_end };
        let device = document.devices.get(far.device_id.as_str());
        let port = device.and_then(|d| d.interface(far.iface_id.as_str()));
        Some(match (device, port) {
            (Some(d), Some(p)) => format!("{} {}", d.name, p.name),
            _ => "a port that is gone".into(),
        })
    };
    let here = goes_to(at).unwrap_or_default();
    let (name, port) = (device.name.clone(), if is_front { port } else { partner }.name.clone());
    let Some(other) = goes_to(&there) else {
        let is_wrong_way = !is_front && device.device_type == DeviceType::PatchPanel;
        return match is_wrong_way && is_from_a_room(document, far) {
            true => Err(ConnectError::Behind { front: there, device: name, port, back: here }),
            false => Ok(there),
        };
    };
    let (front, back) = if is_front { (here, other) } else { (other, here) };
    Err(ConnectError::Full { device: name, port, front, back })
}

/// The port of a panel for a cable that comes from the room: at the back, behind a port that has
/// its patch in front already, or else behind the first that is free.
pub fn first_free_behind(
    panel: &Device,
    used: &HashSet<PortRef>,
    from: Option<Connector>,
) -> Option<PortRef> {
    if panel.device_type != DeviceType::PatchPanel {
        return None;
    }
    let at = |p: &Interface| PortRef { device_id: panel.id.clone(), iface_id: p.id.clone() };
    let takes = |p: &Interface| from.is_none_or(|from| fits(connector(panel, p), from));
    let pairs = panel.interfaces.iter().filter(|p| Side::of(p.side.as_ref()) == Side::Front);
    let pairs = pairs.filter_map(|front| Some((at(front), wired_through(panel, front)?)));
    let free: Vec<_> = pairs
        .map(|(front, rear)| (front, at(rear), rear))
        .filter(|(_, r, p)| !used.contains(r) && takes(p))
        .collect();
    let patched = free.iter().find(|(front, ..)| used.contains(front));
    patched.or(free.first()).map(|(_, rear, _)| rear.clone())
}

/// `moving` is a cable that is out of its ports, so it is not in its own way.
pub(crate) fn check_ends(
    document: &Document,
    a: &PortRef,
    b: &PortRef,
    moving: Option<&Id>,
) -> Result<(), ConnectError> {
    if a == b {
        return Err(ConnectError::SamePort);
    }
    fit::check_ports(document, a, b)?;
    for end in [a, b] {
        let device = document.devices.get(end.device_id.as_str()).ok_or(ConnectError::NoPort)?;
        let port = device.interface(end.iface_id.as_str()).ok_or(ConnectError::NoPort)?;
        let others = document.rack_cables.iter().filter(|c| Some(&c.id) != moving);
        let here: Vec<&RackCable> = others.filter(|c| c.a_end == *end || c.b_end == *end).collect();
        if let Some(cable) = here.first() {
            // The legs of a breakout cable share the port of its large plug.
            let legs = legs_of(connector(device, port));
            let far = if end == a { b } else { a };
            let breaks_out = legs > 1
                && matches!(
                    fit::answer_ports(document, end, far),
                    Answer::Between(b) if matches!(b.case, Case::WideCage | Case::FanOut)
                );
            let is_leg = |c: &RackCable| facts(document, c).is_some_and(|f| f.family() == Family::Breakout);
            if breaks_out && here.len() < legs && here.iter().all(|c| is_leg(c)) {
                continue;
            }
            let (device, port) = (device.name.clone(), port.name.clone());
            return Err(ConnectError::Taken { cable: cable.id.clone(), device, port });
        }
    }
    Ok(())
}

/// The end of a cable that is being moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plug {
    A,
    B,
}

impl Plug {
    /// This end's port, then the other's.
    pub fn of(self, cable: &RackCable) -> (&PortRef, &PortRef) {
        match self {
            Self::A => (&cable.a_end, &cable.b_end),
            Self::B => (&cable.b_end, &cable.a_end),
        }
    }

    pub(crate) fn end_mut(self, cable: &mut RackCable) -> &mut PortRef {
        match self {
            Self::A => &mut cable.a_end,
            Self::B => &mut cable.b_end,
        }
    }
}

/// Checks that one end of a cable can go to another port.
pub fn check_move(document: &Document, cable: &str, plug: Plug, to: &PortRef) -> Result<(), ConnectError> {
    let cable = document.rack_cables.get(cable).ok_or(ConnectError::NoPort)?;
    let (_, far) = plug.of(cable);
    // The far port may be gone, which is no reason to leave this end where it is.
    match check_ends(document, to, far, Some(&cable.id)) {
        Err(ConnectError::NoPort) if port_exists(document, to) => Ok(()),
        other => other,
    }
}

fn port_exists(document: &Document, at: &PortRef) -> bool {
    document.devices.get(at.device_id.as_str()).is_some_and(|d| d.interface(at.iface_id.as_str()).is_some())
}

/// Moves one end of a cable to another port. A length that was estimated is
/// estimated again; one that somebody measured is kept, and `false` says so.
pub fn move_end(
    document: &mut Document,
    cable: &str,
    plug: Plug,
    to: PortRef,
    unit: LengthUnit,
) -> Result<bool, ConnectError> {
    check_move(document, cable, plug, &to)?;
    Ok(set_end(document, cable, plug, to, unit))
}

/// The same for a port that is known to take it.
pub(crate) fn set_end(
    document: &mut Document,
    cable: &str,
    plug: Plug,
    to: PortRef,
    unit: LengthUnit,
) -> bool {
    let fleet = Fleet::new(document);
    let lengths = Lengths::new(&fleet, unit);
    let Some(old) = document.rack_cables.get(cable) else { return false };
    let (from, far) = plug.of(old);
    let estimated = old
        .length_ft
        .is_none_or(|feet| old.is_estimated().unwrap_or_else(|| lengths.is_estimate(feet, from, far)));
    let length = lengths.between(&to, far);
    document.rack_cables.update(cable, |c| {
        *plug.end_mut(c) = to;
        if estimated {
            c.estimate(length);
        }
    });
    estimated
}

/// Every port with a cable in it.
pub fn used_ports(document: &Document) -> HashSet<PortRef> {
    document.rack_cables.iter().flat_map(|c| [c.a_end.clone(), c.b_end.clone()]).collect()
}

/// The first port of a device without a cable that a cord from `from` fits, or that a new
/// network cable does: a power lead never lands in a network port. Those known to fit come
/// before those that say nothing about themselves.
///
/// Without a cable, gear that has nothing but power ports starts with one of those: a transfer
/// switch with its inputs, and a strip with its outlets.
pub fn first_free(device: &Device, used: &HashSet<PortRef>, from: Option<Connector>) -> Option<PortRef> {
    let port = |p: &Interface| PortRef { device_id: device.id.clone(), iface_id: p.id.clone() };
    if from.is_none() && device.interfaces.iter().all(|p| is_power_port(device, p)) {
        let inputs = is_transfer_switch(device);
        let mut ports: Vec<_> = device.interfaces.iter().collect();
        ports.sort_by_key(|p| is_outlet(device, p) == inputs);
        return ports.into_iter().map(port).find(|p| !used.contains(p));
    }
    let from = from.unwrap_or(Connector::Unknown);
    let clear = |p: &&Interface| connector(device, p) != Connector::Unknown;
    let takes = |c: Connector| fits(c, from) && (from.is_power() || !c.is_power());
    // One that a plain cable goes in comes before one that takes a module or a converter.
    let direct = |p: &&Interface| fits_directly(connector(device, p), from);
    // A port for running the device is for whoever picks it, unless there is no other.
    let ports = device.interfaces.iter().filter(|p| takes(connector(device, p)));
    let service = from.is_service() || ports.clone().all(|p| is_service(device, p));
    let ports = ports.filter(move |p| service || !is_service(device, p));
    let known = ports.clone().filter(clear);
    let (first, later) = (known.clone().filter(direct), known.filter(|p| !direct(p)));
    first.chain(ports.filter(|p| !clear(p))).chain(later).map(port).find(|p| !used.contains(p))
}

/// Whether a port is on a part for running the device and not for its traffic.
pub fn is_service(device: &Device, port: &Interface) -> bool {
    let part = port.part_id.as_ref().and_then(|id| device.part(id.as_str()));
    part.is_some_and(|p| {
        matches!(p.kind, PartKind::Management | PartKind::Console | PartKind::Usb | PartKind::Stacking)
    })
}

/// The pairs that carry on from a cable: port 1 to port 1 is followed by 2 to 2,
/// then 3 to 3, until either device runs out. A pair with a port in use is
/// skipped, so the two stay in step. The next supply of a unit goes on the other feed.
pub fn following(document: &Document, a: &PortRef, b: &PortRef) -> Vec<(PortRef, PortRef)> {
    if a.device_id == b.device_id {
        return Vec::new();
    }
    if let Some((cords, _)) = next_cords(document, a, b) {
        return cords;
    }
    if let Some((cords, _)) = next_cords(document, b, a) {
        return cords.into_iter().map(|(a, b)| (b, a)).collect();
    }
    let rest = |at: &PortRef| -> Vec<PortRef> {
        let Some(device) = document.devices.get(at.device_id.as_str()) else { return Vec::new() };
        let Some(from) = device.interfaces.iter().position(|p| p.id == at.iface_id) else {
            return Vec::new();
        };
        let power = is_power_port(device, &device.interfaces[from]);
        let side = port_side(device, &device.interfaces[from]);
        let service = is_service(device, &device.interfaces[from]);
        device.interfaces[from + 1..]
            .iter()
            .filter(|p| is_power_port(device, p) == power && is_service(device, p) == service)
            .filter(|p| port_side(device, p) == side)
            .map(|p| PortRef { device_id: device.id.clone(), iface_id: p.id.clone() })
            .collect()
    };
    let used = used_ports(document);
    let pairs = rest(a).into_iter().zip(rest(b));
    // Like the first pair: what goes in between those goes in between them all.
    let sort = |a: &PortRef, b: &PortRef| match fit::answer_ports(document, a, b) {
        Answer::Fits(_) => Some(None),
        Answer::Between(between) => Some(Some(between.case)),
        Answer::No(_) => None,
    };
    let first = sort(a, b);
    // After a module or a converter has gone in, the pair that began fits as it is.
    let fits = |a: &PortRef, b: &PortRef| {
        let own = sort(a, b);
        own.is_some() && (own == first || first == Some(None) || own == Some(None))
    };
    pairs.filter(|(a, b)| !used.contains(a) && !used.contains(b) && fits(a, b)).collect()
}

/// The next supply of a unit that no outlet is left for, and the feed that has none, after a cord
/// was put in one of the others.
pub fn left_without(document: &Document, a: &PortRef, b: &PortRef) -> Option<(PortRef, Feed)> {
    let (_, without) = next_cords(document, a, b).or_else(|| next_cords(document, b, a))?;
    without
}

type Cords = (Vec<(PortRef, PortRef)>, Option<(PortRef, Feed)>);

/// Where the other supplies of a unit go after one is in an outlet: each on the feed it is planned
/// on, see [`planned_feeds`], as two on one feed go dark together. Where that has no outlet in
/// this rack, or only outlets that are planned for other gear, nothing is offered for it, and the
/// first of them is told. `None` where this is no such cord.
fn next_cords(document: &Document, supply: &PortRef, outlet: &PortRef) -> Option<Cords> {
    let unit = document.devices.get(supply.device_id.as_str())?;
    let source = document.devices.get(outlet.device_id.as_str())?;
    if source.device_type != DeviceType::Ups
        || !is_outlet(source, source.interface(outlet.iface_id.as_str())?)
    {
        return None;
    }
    let supplies = supplies_of(unit);
    let inlets: Vec<&Interface> = supplies.iter().filter_map(|s| unit.ports_of(&s.part.id).next()).collect();
    let first = inlets.iter().position(|p| p.id == supply.iface_id)?;
    // As it is once this cord is drawn.
    let drawn;
    let with = if document.rack_cables.iter().any(|c| c.a_end == *supply || c.b_end == *supply) {
        document
    } else {
        let mut own = document.clone();
        own.rack_cables.insert(RackCable::new(supply.clone(), outlet.clone(), DEFAULT_COLOUR));
        keep_feeds(document, &mut own);
        drawn = own;
        &drawn
    };
    let leads = leads(with);
    let here = leads.feeds_on(&source.id);
    let feeds = if unit.power_feed == Some(PowerFeed::Both) {
        planned_feeds(with.devices.get(unit.id.as_str())?, &leads)
    } else if here == [true; 2] {
        return None;
    } else {
        // It is set to one feed, and a second cord is best on the other all the same.
        let on = if here == [false, true] { Feed::B } else { Feed::A };
        let own = |i: usize| (i == first).then_some(on);
        share_feeds(&(0..supplies.len()).map(own).collect::<Vec<_>>())
    };
    let on_feed = |feed: Feed| {
        let only = Feed::BOTH.map(|f| f == feed);
        if here == only {
            return vec![source];
        }
        let own = document.devices.iter().filter(|d| d.rack_id.is_some() && d.rack_id == unit.rack_id);
        own.filter(|d| d.id != unit.id && !is_transfer_switch(d) && (is_pdu(d) || is_battery(d)))
            .filter(|d| leads.feeds_on(&d.id) == only)
            .collect()
    };
    let sources = Feed::BOTH.map(on_feed);
    // With no strip in the rack a transfer switch is all there is.
    if here == [true; 2] && sources.iter().all(Vec::is_empty) {
        return None;
    }
    // Where the plan has them comes first, so that the details and the lists name the same outlet.
    let fleet = Fleet::new(with);
    let rack = unit.rack_id.as_ref().and_then(|id| document.racks.get(id.as_str()));
    let plan = rack.map(|rack| RackPower::with_leads(rack, fleet.gear_in(rack.id.as_str()), &leads));
    let mut used = used_ports(document);
    used.insert(outlet.clone());
    // Where the plan has the cords of other gear is for those.
    let plugs = plan
        .iter()
        .flat_map(|p| p.cords.iter().chain(p.into_switches()))
        .filter(|c| c.device != unit.id)
        .filter_map(|c| c.plug.as_ref());
    let meant: HashSet<PortRef> =
        plugs.map(|p| PortRef { device_id: p.strip.clone(), iface_id: p.port.clone() }).collect();
    let (mut out, mut without) = (Vec::new(), None);
    // Those after it, and then those before.
    for i in (first + 1..inlets.len()).chain(0..first) {
        let inlet = inlets[i];
        let from = PortRef { device_id: unit.id.clone(), iface_id: inlet.id.clone() };
        if used.contains(&from) {
            continue;
        }
        let takes = connector(unit, inlet);
        let sources = &sources[feeds[i] as usize];
        let own = plan.as_ref().and_then(|plan| plan.cord_in(&unit.id, &supplies[i].part.id));
        let planned = own.and_then(|cord| {
            let plug = plan.as_ref()?.outlet_for(cord)?;
            let source = sources.iter().find(|s| s.id == plug.strip)?;
            let port = connector(source, source.interface(plug.port.as_str())?);
            let at = PortRef { device_id: plug.strip.clone(), iface_id: plug.port.clone() };
            (!used.contains(&at) && fits(port, takes)).then_some(at)
        });
        // A UPS is where a strip is plugged in, and comes after the strips.
        let free = |used: &HashSet<PortRef>| {
            let (strips, batteries): (Vec<&Device>, Vec<&Device>) = sources.iter().partition(|s| is_pdu(s));
            [strips, batteries].iter().find_map(|on| nearest_outlet(on, unit, used, takes))
        };
        // The lists say that no outlet is free for it.
        let is_full = own.is_some_and(|c| plan.as_ref().is_some_and(|p| p.finds_no_outlet(c)));
        let Some(to) = planned.or_else(|| if is_full { None } else { free(&(&used | &meant)) }) else {
            if !sources.is_empty() && without.is_none() {
                without = Some((from, feeds[i]));
            }
            continue;
        };
        used.insert(to.clone());
        out.push((from, to));
    }
    Some((out, without))
}

/// Joins several pairs of ports in one colour. All of them, or none. Returns the
/// new cables' ids.
pub fn connect_all(
    document: &mut Document,
    pairs: &[(PortRef, PortRef)],
    colour: &str,
    unit: LengthUnit,
) -> Result<Vec<Id>, ConnectError> {
    let mut next = document.clone();
    let ids = pairs
        .iter()
        .map(|(a, b)| connect(&mut next, a.clone(), b.clone(), colour, unit))
        .collect::<Result<Vec<_>, _>>()?;
    *document = next;
    Ok(ids)
}

/// Joins two ports with a cable, with its length estimated. Returns its id.
pub fn connect(
    document: &mut Document,
    a: PortRef,
    b: PortRef,
    colour: &str,
    unit: LengthUnit,
) -> Result<Id, ConnectError> {
    check_connect(document, &a, &b)?;
    let length = Lengths::new(&Fleet::new(document), unit).between(&a, &b);
    let mut cable = RackCable::new(a, b, colour);
    cable.estimate(length);
    let id = cable.id.clone();
    document.rack_cables.insert(cable);
    Ok(id)
}

/// Removes cables whose port or device is gone, for example after a device's
/// ports were changed. Returns how many went.
pub fn remove_dangling(document: &mut Document) -> usize {
    let wiring = Wiring::new(document);
    let gone: HashSet<Id> = document
        .rack_cables
        .iter()
        .filter(|c| wiring.port(&c.a_end).is_none() || wiring.port(&c.b_end).is_none())
        .map(|c| c.id.clone())
        .collect();
    document.rack_cables.retain(|c| !gone.contains(&c.id));
    gone.len()
}

/// The line to draw for a cable, in the millimetres of [`Row`]. Each point is a
/// corner; round them to taste.
#[derive(Clone, Debug, PartialEq)]
pub struct CablePath {
    pub cable: Id,
    pub points: Vec<Point>,
    /// The side of the rack each end is on. An end on the other side from the
    /// viewer is behind the gear.
    pub sides: [Side; 2],
    /// The sockets at its ends.
    pub seats: [Seat; 2],
    /// Leaves its rack and runs overhead.
    pub overhead: bool,
    /// For a cable to another area: which of its points is where it leaves the one. The
    /// next is where it enters the other. What lies between is nobody's drawing.
    pub gap: Option<usize>,
    /// How many points at each end lie between its port and the side channel.
    reach: [usize; 2],
    /// Where the channel is that each end uses, as seen from the side of that end, and as
    /// seen from the other side.
    lanes: [Option<(f64, f64)>; 2],
}

impl CablePath {
    /// Goes from the front of its gear to the back of other gear.
    pub fn is_crossed(&self) -> bool {
        self.sides[0] != self.sides[1]
    }

    /// What can be seen of it from one side, or nothing when both ends are on the other. The
    /// port of an end over there is behind the gear, so the cable stops in the channel, where
    /// it goes through. Walking round the rack swaps left and right, so the channel is on the
    /// other side there.
    pub fn seen_from(&self, side: Side) -> Option<Cow<'_, Self>> {
        if !self.sides.contains(&side) {
            return None;
        }
        if !self.is_crossed() {
            return Some(Cow::Borrowed(self));
        }
        let [from, end] = [0, 1].map(|i| if self.sides[i] == side { 0 } else { self.reach[i] });
        let points = self.points.get(from..self.points.len().saturating_sub(end)).unwrap_or_default();
        let round = |p: &Point| {
            let mut lanes = (0..2).filter(|i| self.sides[*i] != side).filter_map(|i| self.lanes[i]);
            lanes.find(|(own, _)| p.x == *own).map_or(*p, |(_, other)| Point { x: other, ..*p })
        };
        let gap = self.gap.and_then(|gap| gap.checked_sub(from));
        Some(Cow::Owned(Self { points: points.iter().map(round).collect(), gap, ..self.clone() }))
    }
}

/// Cables side by side in a channel before they start to share a line.
const LANES: usize = 16;
/// Height of the first overhead run above the tallest rack.
const TRAY_MM: f64 = 60.;

/// Keeps cables that turn at the same height apart.
fn stagger(index: usize) -> f64 {
    (index % 7) as f64 - 3.
}

/// Works out the path of every cable with both ends in a rack: out of the port,
/// along the manager or the gap under the unit, down a side channel, and back in
/// at the other end. A run to another rack goes overhead.
pub fn cable_paths(fleet: &Fleet, row: &Row) -> Vec<CablePath> {
    let mut ways = Ways::new(fleet);
    let mut lanes: HashMap<(usize, bool), usize> = HashMap::new();
    let mut overhead = 0usize;
    let mut out = Vec::new();

    for (index, cable) in fleet.document.rack_cables.iter().enumerate() {
        let [Some(mut a), Some(mut b)] = [&cable.a_end, &cable.b_end].map(|at| ways.end(at)) else {
            continue;
        };
        let way = Way::between(&a, &b);
        let Some(cabinets) = row.cabinets.get(a.rack).zip(row.cabinets.get(b.rack)) else { continue };
        // From the cabinet to the row, and beside those that leave there too.
        for (end, cabinet) in [(&mut a, cabinets.0), (&mut b, cabinets.1)] {
            let apart = if end.level.is_some() { 3. } else { 0.6 };
            end.port = Point { x: cabinet.rect.x + end.port.x, y: cabinet.rect.y + end.port.y };
            end.exit += cabinet.rect.y + stagger(index) * apart;
        }

        let areas = [a.rack, b.rack].map(|rack| row.area_of(rack));
        let hidden = [a.rack, b.rack].map(|rack| row.cabinets.get(rack).is_some_and(|c| c.hidden));
        let between = areas[0] != areas[1];
        if hidden == [true; 2] && !between {
            continue;
        }

        let mut gap = None;
        let mut points = vec![a.port];
        // A lane in a side channel. The outermost are used first.
        let mut lane = |end: &End, left: bool| {
            let count = lanes.entry((end.rack, left)).or_default();
            let offset = 8. + (*count % LANES) as f64 * (CHANNEL_MM - 16.) / LANES as f64;
            *count += 1;
            let cabinet = &row.cabinets[end.rack].rect;
            if left { cabinet.x + offset } else { cabinet.x + cabinet.width - offset }
        };
        let same_rack = a.rack == b.rack;
        let mut channels = [None, None];
        let turned = |end: &End, x: f64| {
            let cabinet = &row.cabinets[end.rack].rect;
            Some((x, 2. * cabinet.x + cabinet.width - x))
        };
        if way == Way::Straight {
            let up = (a.port.y - b.port.y).abs();
            let y = (a.port.y + b.port.y) / 2. + stagger(index) * (up / 12.).min(3.);
            points.extend([Point { y, ..a.port }, Point { y, ..b.port }]);
        } else if way == Way::Level {
            // In a manager, if one of them is beside one.
            let from_a = a.level.is_some() || b.level.is_none() && !a.on_rail();
            let y = if from_a { a.exit } else { b.leaves() };
            points.extend([Point { y, ..a.port }, Point { y, ..b.port }]);
        } else {
            let shared = (same_rack && a.side == b.side).then_some(&b);
            let xa = lane(&a, a.goes_left(shared));
            channels[0] = turned(&a, xa);
            let mut go = |end: &End, x: f64, out: bool| {
                let y = end.leaves();
                let corners = [Point { x: end.port.x, y }, Point { x, y }];
                if out { points.extend(corners) } else { points.extend([corners[1], corners[0]]) }
            };
            go(&a, xa, true);
            if same_rack {
                go(&b, xa, false);
            } else {
                let tray = -TRAY_MM - (overhead % LANES) as f64 * 6.;
                overhead += 1;
                if hidden[0] {
                    points.clear();
                } else {
                    points.push(Point { x: xa, y: tray });
                }
                if let [Some(from), Some(to)] = areas.map(|a| Some(row.areas.get(a?)?.rect))
                    && between
                {
                    // Out of the side that faces the other area, and in at the side facing back.
                    let (out, back) =
                        if from.x < to.x { (from.x + from.width, to.x) } else { (from.x, to.x + to.width) };
                    points.dedup();
                    gap = Some(points.len());
                    points.extend([Point { x: out, y: tray }, Point { x: back, y: tray }]);
                }
                if !hidden[1] {
                    let xb = lane(&b, b.goes_left(None));
                    channels[1] = turned(&b, xb);
                    let y = b.leaves();
                    points.extend([Point { x: xb, y: tray }, Point { x: xb, y }, Point { x: b.port.x, y }]);
                }
            }
        }
        if !hidden[1] {
            points.push(b.port);
        }
        points.dedup();
        out.push(CablePath {
            cable: cable.id.clone(),
            points,
            sides: [a.side, b.side],
            seats: [a.seat, b.seat],
            overhead: !same_rack,
            gap,
            lanes: channels,
            // Rail gear has no way to go along its own front.
            reach: [0, 1].map(|i| match (hidden[i], [&a, &b][i].on_rail()) {
                (true, _) => 0,
                (_, true) => 1,
                _ => 2,
            }),
        });
    }
    out
}

/// Height the overhead runs need above the row.
pub fn overhead_height() -> f64 {
    TRAY_MM + LANES as f64 * 6. + UNIT_MM / 2.
}

#[cfg(test)]
mod tests {
    use nexmap_model::{DeviceType::*, Mount, RackAccessory};

    use nexmap_engine::LengthUnit::Feet;

    use super::*;
    use crate::{
        faceplate::{Detail, Socket, face},
        layout::slot_rect,
        testing::*,
    };

    fn gear(id: &str, ru: i32) -> Device {
        with_ports(racked(id, Switch, ru, 1), 48)
    }
    fn manager(id: &str, ru: i32) -> Device {
        Device { rack_accessory: Some(RackAccessory::CableManager), ..racked(id, Generic, ru, 1) }
    }
    fn upright(id: &str) -> Device {
        Device { mount: Some(Mount::Rail), ru_span: Some(42), ..manager(id, 1) }
    }
    fn cords(a: &str, b: &str, count: usize) -> Vec<RackCable> {
        (0..count)
            .map(|i| cable(&format!("{a}{b}{i}"), (a, &format!("{a}-{i}")), (b, &format!("{b}-{i}"))))
            .collect()
    }
    fn lanes(gear: Vec<Device>, cables: Vec<RackCable>) -> (Document, Lanes) {
        let doc = document([rack("r1", 42), rack("r2", 42)], gear, cables);
        let lanes = Lanes::new(&Fleet::new(&doc));
        (doc, lanes)
    }
    fn route((doc, lanes): &(Document, Lanes), cable: &str) -> String {
        lanes.describe(&Fleet::new(doc), &cable.into())
    }

    #[test]
    fn the_nearest_manager_on_the_same_side_holds_a_cord() {
        let beside = |device: Device, managers: Vec<Device>| {
            let doc = document([rack("r1", 42)], managers.into_iter().chain([device.clone()]), []);
            let fleet = Fleet::new(&doc);
            let [level, _] = Managers::new(&fleet).beside(doc.devices.get(device.id.as_str()).unwrap());
            level.map(|d| d.id.to_string())
        };
        let both = || vec![manager("high", 13), manager("low", 9)];
        assert_eq!(beside(gear("s", 11), both()), Some("low".into()), "the lower one wins a tie");
        assert_eq!(beside(gear("s", 20), both()), None, "too far away");
        let rear = Device { side: Some(nexmap_model::Face::Rear), ..gear("s", 10) };
        assert_eq!(beside(rear, both()), None);
        assert_eq!(beside(Device { mount: Some(Mount::Rail), ..gear("s", 10) }, both()), None);
    }

    #[test]
    fn a_cord_is_counted_once_in_each_manager_it_passes() {
        let units = vec![
            manager("cm-01", 22),
            manager("cm-02", 35),
            gear("patch", 23),
            gear("sw", 21),
            gear("core", 36),
        ];
        let all = lanes(units.clone(), [cords("patch", "sw", 1), cords("patch", "core", 1)].concat());
        assert_eq!(route(&all, "patchsw0"), "cm-01 (U22)");
        assert_eq!(route(&all, "patchcore0"), "cm-01 (U22) → cm-02 (U35)");
        let fill: Vec<_> = all.1.fill.iter().map(|f| (f.cords, f.capacity)).collect();
        assert_eq!(fill, [(2, Some(24)), (1, Some(24))]);

        let tall = [vec![upright("vm")], units].concat();
        let all = lanes(tall, [cords("patch", "sw", 1), cords("patch", "core", 1)].concat());
        assert_eq!(route(&all, "patchsw0"), "cm-01 (U22)", "it never leaves the one manager");
        assert_eq!(route(&all, "patchcore0"), "cm-01 (U22) → vm (U1–U42) → cm-02 (U35)");
        assert_eq!(all.1.fill[2].capacity, None);
    }

    #[test]
    fn only_a_cord_that_goes_through_a_manager_names_it() {
        // Port 0 of the switch is right above that of the panel, and port 20 is not.
        let units = || vec![manager("cm", 20), gear("sw", 22), gear("patch", 21)];
        let aside = cable("aside", ("sw", "sw-1"), ("patch", "patch-20"));
        let all = lanes(units(), [cords("sw", "patch", 1), vec![aside]].concat());
        assert_eq!((route(&all, "swpatch0"), route(&all, "aside")), (String::new(), "cm (U20)".into()));
        assert_eq!(all.1.fill[0].cords, 1);
        assert!(all.1.unmanaged.is_empty());

        // Two units next to each other, each with a manager of its own on its far side.
        let between = |low: i32| {
            let units = vec![manager("a", 20), gear("sw", 21), gear("patch", low), manager("b", low + 1)];
            route(&lanes(units, cords("sw", "patch", 1)), "swpatch0")
        };
        assert_eq!(between(22), "");
        assert_eq!(between(23), "a (U20) → b (U24)", "a unit apart it goes round");

        // What is plugged in at the rear does not come through to a manager at the front.
        let mut panel = gear("patch", 21);
        panel.interfaces[0].side = Some(nexmap_model::Face::Rear);
        panel.ru = Some(31);
        let units = vec![manager("cm", 20), gear("sw", 22), manager("far", 30), panel];
        let all = lanes(units, cords("sw", "patch", 1));
        assert_eq!(route(&all, "swpatch0"), "cm (U20)", "only its other end does");
    }

    #[test]
    fn dense_gear_with_no_manager_is_pointed_out() {
        let (_, l) = lanes(vec![gear("tor", 10), gear("agg", 30)], cords("tor", "agg", 12));
        assert_eq!(l.unmanaged, [("agg".into(), 12), ("tor".into(), 12)]);
        assert!(
            lanes(vec![gear("tor", 10), gear("agg", 30)], cords("tor", "agg", 11)).1.unmanaged.is_empty()
        );
        assert!(
            lanes(vec![upright("vm"), gear("tor", 10), gear("agg", 30)], cords("tor", "agg", 12))
                .1
                .unmanaged
                .is_empty()
        );
    }

    #[test]
    fn a_port_takes_one_cable() {
        let mut doc = document([rack("r1", 42)], [gear("a", 1), gear("b", 2)], []);
        connect(&mut doc, at("a", "a-0"), at("b", "b-0"), DEFAULT_COLOUR, Feet).unwrap();
        assert_eq!(
            connect(&mut doc, at("a", "a-1"), at("a", "a-1"), "#000", Feet),
            Err(ConnectError::SamePort)
        );
        assert_eq!(connect(&mut doc, at("a", "zz"), at("b", "b-1"), "#000", Feet), Err(ConnectError::NoPort));
        let taken = connect(&mut doc, at("b", "b-1"), at("a", "a-0"), "#000", Feet).unwrap_err();
        assert_eq!(
            taken.to_string(),
            "a port a-0 already has a cable. Move that one to another port first, or pick another port."
        );
        doc.devices.update("a", |d| d.interfaces.clear());
        assert_eq!((remove_dangling(&mut doc), doc.rack_cables.len()), (1, 0));
    }

    #[test]
    fn paths_run_from_port_to_port_in_straight_lines() {
        let far = Device { rack_id: Some("r2".into()), ..gear("far", 30) };
        let pdu = strip("pdu", nexmap_model::PowerFeed::A, 24, 42);
        let cables = [
            cords("a", "b", 20),
            vec![
                cable("over", ("a", "a-30"), ("far", "far-0")),
                cable("own", ("a", "a-31"), ("a", "a-32")),
                cable("power", ("pdu", "pdu-o1"), ("b", "b-40")),
                cable("lost", ("a", "a-33"), ("ghost", "x")),
            ],
        ];
        let doc = document(
            [rack("r1", 42), rack("r2", 12)],
            [gear("a", 10), manager("cm-1", 11), gear("b", 30), far, pdu, upright("vm")],
            cables.concat(),
        );
        let fleet = Fleet::new(&doc);
        let row = Row::new(&fleet);
        let paths = cable_paths(&fleet, &row);
        assert_eq!(paths.len(), 23);
        for path in &paths {
            assert!(path.points.len() >= 2 && path.points.len() <= 10, "{path:?}");
            for pair in path.points.windows(2) {
                assert!(pair[0].x == pair[1].x || pair[0].y == pair[1].y, "{path:?}");
            }
            let top = path.points.iter().map(|p| p.y).fold(f64::MAX, f64::min);
            assert_eq!(path.overhead, top < 0.);
            assert!(top > -overhead_height());
        }
        let first = &paths[0];
        let a = doc.devices.get("a").unwrap();
        let rect = slot_rect(fleet.racks()[0], &Slot::of(a));
        let centre = face(a, Side::Front, Detail::Full).ports[0].centre();
        assert_eq!(first.points[0], Point { x: rect.x + centre.x, y: rect.y + centre.y });
        let sockets = |p: &CablePath| p.seats.map(|s| s.socket);
        assert_eq!(sockets(first), [Socket::Copper; 2]);
        let power = paths.iter().find(|p| p.cable == "power".into()).unwrap();
        assert_eq!(sockets(power)[0], Socket::C13, "each end has a plug for its own socket");
        let lane = |i: usize| paths[i].points[2].x;
        assert_ne!(lane(0), lane(1), "cables side by side do not share a line");
    }

    /// A switch with its ports in front, and a server with a card at the back of its left half.
    fn front_to_back(bay: Option<nexmap_model::Bay>) -> (Document, CablePath) {
        let mut server = gear("srv", 11);
        server.bay = bay;
        server.interfaces[0].side = Some(nexmap_model::Face::Rear);
        let doc = document(
            [rack("r1", 24)],
            [gear("sw", 23), server],
            vec![cable("one", ("sw", "sw-3"), ("srv", "srv-0"))],
        );
        let fleet = Fleet::new(&doc);
        let path = cable_paths(&fleet, &Row::new(&fleet)).remove(0);
        (doc, path)
    }

    #[test]
    fn a_cable_from_front_to_back_stops_where_it_goes_through() {
        let (doc, path) = front_to_back(None);
        assert!(path.is_crossed());
        let fleet = Fleet::new(&doc);
        let face = |id: &str| slot_rect(fleet.racks()[0], &Slot::of(doc.devices.get(id).unwrap()));
        for (view, own, far) in [(Side::Front, "sw", "srv"), (Side::Rear, "srv", "sw")] {
            let seen = path.seen_from(view).unwrap();
            assert!(seen.points.iter().any(|p| face(own).contains(*p)), "{view:?} shows its own port");
            assert!(!seen.points.iter().any(|p| face(far).contains(*p)), "{view:?} plugs nothing in {far}");
        }
        // It is in one channel of the rack, which is on the other hand from behind.
        let width = crate::layout::cabinet_size(fleet.racks()[0]).0;
        let [front, rear] = [Side::Front, Side::Rear].map(|view| path.seen_from(view).unwrap().into_owned());
        let through = [front.points.last().unwrap(), rear.points.first().unwrap()];
        assert!((through[0].x + through[1].x - width).abs() < 0.01, "{through:?}");
    }

    #[test]
    fn a_port_at_the_back_of_half_a_unit_is_on_the_other_half() {
        let (doc, path) = front_to_back(Some(nexmap_model::Bay::Left));
        let rack = doc.racks.get("r1").unwrap();
        let middle = crate::layout::cabinet_size(rack).0 / 2.;
        assert!(path.points.last().unwrap().x > middle);
    }

    fn two() -> Document {
        let first = [cable("1", ("a", "a-0"), ("b", "b-0"))];
        document([rack("r1", 42)], [gear("a", 10), gear("b", 12), gear("c", 30)], first)
    }

    #[test]
    fn an_end_moves_to_a_free_port_and_the_other_stays() {
        let mut doc = two();
        let old = Lengths::new(&Fleet::new(&doc), Feet).between(&at("a", "a-0"), &at("b", "b-0"));
        doc.rack_cables.update("1", |c| c.length_ft = old);
        assert_eq!(move_end(&mut doc, "1", Plug::B, at("c", "c-4"), Feet), Ok(true));
        let moved = doc.rack_cables.get("1").unwrap().clone();
        assert_eq!((&moved.a_end, &moved.b_end), (&at("a", "a-0"), &at("c", "c-4")));
        assert!(moved.length_ft > old, "an estimate is made again");
        // Back where it came from is no move at all, and never in its own way.
        assert_eq!(check_move(&doc, "1", Plug::B, &at("c", "c-4")), Ok(()));
    }

    #[test]
    fn a_measured_length_stays_and_a_port_in_use_is_refused() {
        let mut doc = two();
        doc.rack_cables.insert(cable("2", ("c", "c-0"), ("b", "b-1")));
        doc.rack_cables.update("1", |c| c.length_ft = Some(17.));
        let taken = move_end(&mut doc, "1", Plug::A, at("c", "c-0"), Feet);
        assert!(matches!(taken, Err(ConnectError::Taken { .. })));
        assert_eq!(move_end(&mut doc, "1", Plug::A, at("b", "b-0"), Feet), Err(ConnectError::SamePort));
        assert_eq!(move_end(&mut doc, "1", Plug::A, at("c", "nope"), Feet), Err(ConnectError::NoPort));
        assert_eq!(move_end(&mut doc, "1", Plug::A, at("c", "c-1"), Feet), Ok(false));
        assert_eq!(doc.rack_cables.get("1").unwrap().length_ft, Some(17.));
        // A cable whose far device has gone can still be moved.
        doc.rack_cables.insert(cable("3", ("a", "a-9"), ("ghost", "x")));
        assert!(move_end(&mut doc, "3", Plug::A, at("c", "c-9"), Feet).is_ok());
    }

    /// Two supplies on one strip go dark together, so it is not offered there.
    #[test]
    fn with_one_strip_no_second_power_cord_is_offered() {
        use nexmap_model::PowerFeed;
        let gear = crate::catalogue::gear("server-1u").unwrap();
        let mut doc = document([rack("r1", 12)], [strip("pa", PowerFeed::A, 8, 12)], []);
        let unit = crate::placement::mount_new(&mut doc, gear, "r1", &gear.slot(3, 1)).unwrap();
        let server = doc.devices.get(unit.as_str()).unwrap();
        let first = server.ports_of(&supplies_of(server)[0].part.id).next().unwrap();
        let (from, to) = (at(unit.as_str(), first.id.as_str()), at("pa", "pa-1"));
        let to = PortRef { iface_id: doc.devices.get("pa").unwrap().interfaces[0].id.clone(), ..to };
        assert_eq!(following(&doc, &from, &to), []);
        assert_eq!(following(&doc, &to, &from), []);
        doc.devices.insert(strip("pb", PowerFeed::B, 8, 11));
        let next = following(&doc, &from, &to);
        assert_eq!((next.len(), next[0].1.device_id.as_str()), (1, "pb"));
    }

    /// Draws the first input of a transfer switch where the plan has it. The other one was offered
    /// the first outlet of its strip then, at the far end of the rack.
    #[test]
    fn a_half_drawn_transfer_switch_is_offered_the_outlet_that_the_lists_name() {
        use crate::schedules::{Scope, power_cord_rows};
        use nexmap_model::PowerFeed;
        let add = |doc: &mut Document, key: &str, ru: i32| {
            let gear = crate::catalogue::gear(key).unwrap();
            crate::placement::mount_new(doc, gear, "r1", &gear.slot(ru, gear.span)).ok()
        };
        let (mut looked, mut stays) = (0, 0);
        for seed in 0..400 {
            let mut dice = Dice(seed);
            // The first one is as it was found: the switch at U3 beside outlet 24 of 24.
            let (ru, outlets) =
                if seed == 0 { (3, 24) } else { (1 + dice.below(40) as i32, 4 + dice.below(30)) };
            let strips = [strip("pa", PowerFeed::A, outlets, 42), strip("pb", PowerFeed::B, outlets, 42)];
            let mut doc = document([rack("r1", 42)], strips, []);
            let Some(switch) = add(&mut doc, "transfer", ru) else { continue };
            for _ in 0..if seed == 0 { 0 } else { dice.below(12) } {
                add(&mut doc, ["server-1u", "server-2u", "sw-24"][dice.below(3)], 1 + dice.below(40) as i32);
            }
            let planned = |doc: &Document| {
                let fleet = Fleet::new(doc);
                let rack = doc.racks.get("r1").unwrap();
                RackPower::with_leads(rack, fleet.gear_in("r1"), &leads(doc))
            };
            let inlet = |doc: &Document, supply: &Id| {
                let port = doc.devices.get(switch.as_str()).unwrap().ports_of(supply).next().unwrap();
                PortRef { device_id: switch.clone(), iface_id: port.id.clone() }
            };
            let whole = planned(&doc);
            let into = whole.into_switches();
            // Either input first.
            let first = &into[dice.below(2)];
            let other = into.iter().find(|c| c.supply != first.supply).unwrap();
            let (Some(plug), Some(meant)) = (&first.plug, &other.plug) else { continue };
            let from = inlet(&doc, first.supply.as_ref().unwrap());
            let to = PortRef { device_id: plug.strip.clone(), iface_id: plug.port.clone() };
            connect(&mut doc, from.clone(), to.clone(), DEFAULT_COLOUR, Feet).unwrap();
            let next = following(&doc, &from, &to);
            let now = planned(&doc);
            let own = now.cord_in(&switch, other.supply.as_ref().unwrap()).unwrap();
            assert!(own.plug.is_none() && !own.drawn, "until it is drawn nothing comes in there");
            // Gear that was planned in the switch may have the outlet now.
            let Some(outlet) = now.outlet_for(own) else {
                assert_eq!(next, [], "seed {seed}");
                continue;
            };
            stays += usize::from(outlet == meant);
            let is_there = PortRef { device_id: outlet.strip.clone(), iface_id: outlet.port.clone() };
            assert_eq!(next, [(inlet(&doc, other.supply.as_ref().unwrap()), is_there)], "seed {seed}");
            let name = &doc.devices.get(switch.as_str()).unwrap().name;
            let rows = power_cord_rows(&doc, Scope::All);
            let row = rows.iter().find(|r| r.device == *name && r.cord == "not plugged in").unwrap();
            assert_eq!((&row.strip, &row.outlet), (&outlet.strip.to_string(), &outlet.outlet), "seed {seed}");
            assert!(seed > 0 || meant.outlet == "C13-23" && outlet == meant, "{meant:?} {outlet:?}");
            looked += 1;
        }
        assert!(looked > 200 && stays * 10 > looked * 9, "{stays} of {looked}");
    }

    /// With no plan to go by it is the nearest one that fits, not the first in the list.
    #[test]
    fn a_power_cord_is_offered_the_nearest_outlet_that_it_fits() {
        use nexmap_model::PowerFeed;
        let mut pdu = strip("pa", PowerFeed::A, 24, 42);
        for (i, port) in pdu.interfaces.iter_mut().enumerate() {
            let size = if i == 22 { "C19" } else { "C13" };
            (port.name, port.kind) =
                (format!("{size}-{}", i + 1), Some(format!("{size} outlet").as_str().into()));
        }
        let unit = racked("s", Server, 3, 1);
        let inlet = Interface { kind: Some("C14 inlet".into()), ..Interface::new("PSU 1") };
        let takes = connector(&unit, &inlet);
        let near = |used: &[&str]| {
            let used = used.iter().map(|p| at("pa", p)).collect();
            nearest_outlet(&[&pdu], &unit, &used, takes).unwrap().iface_id.to_string()
        };
        assert_eq!(near(&[]), "pa-o24", "the large one is nearer, and for what needs it");
        assert_eq!(near(&["pa-o24"]), "pa-o22");
    }

    #[test]
    fn a_run_carries_on_in_step_past_ports_in_use() {
        let mut doc = two();
        doc.rack_cables.insert(cable("2", ("c", "c-0"), ("b", "b-1")));
        let next = following(&doc, &at("a", "a-0"), &at("b", "b-0"));
        assert_eq!(next[0], (at("a", "a-2"), at("b", "b-2")));
        assert_eq!(next.len(), 46);
        assert!(following(&doc, &at("a", "a-47"), &at("b", "b-0")).is_empty());
        assert!(following(&doc, &at("a", "a-0"), &at("a", "a-1")).is_empty());
        assert_eq!(connect_all(&mut doc, &next, "#dc2626", Feet).map(|ids| ids.len()), Ok(46));
        let again = doc.clone();
        assert!(connect_all(&mut doc, &next[..1], "#dc2626", Feet).is_err());
        assert!(doc == again, "all of them, or none");
    }

    #[test]
    fn plugging_into_a_device_takes_its_first_free_port_of_the_same_kind() {
        let mut doc = two();
        doc.devices.update("a", |d| {
            (0..).zip(&mut d.interfaces).for_each(|(i, p)| p.name = format!("Gi1/0/{i}"));
        });
        let used = used_ports(&doc);
        let free = |doc: &Document, from| first_free(doc.devices.get("a").unwrap(), &used, from);
        let outlet = Some(connector(&device("ups", nexmap_model::DeviceType::Ups), &port("C13-1")));
        assert_eq!(free(&doc, None), Some(at("a", "a-1")));
        assert_eq!(free(&doc, outlet), None);
        doc.devices.update("a", |d| d.interfaces[7].name = "PSU-A".into());
        assert_eq!(free(&doc, outlet), Some(at("a", "a-7")));
        assert_eq!(free(&doc, None), Some(at("a", "a-1")));
    }

    #[test]
    fn a_cable_for_a_panel_port_goes_to_the_side_that_is_free() {
        let room = |id: &str| with_ports(device(id, DeviceType::IpPhone), 1);
        let mut pp = with_ports(racked("pp", DeviceType::PatchPanel, 5, 1), 3);
        crate::trace::wire_panel(&mut pp);
        let gear = [with_ports(racked("sw", Switch, 3, 1), 3), pp, room("phone"), room("other")];
        let patch = cable("patch", ("sw", "sw-0"), ("pp", "pp-1"));
        let mut doc = document([rack("r1", 10)], gear, [patch]);
        let pp = doc.devices.get("pp").unwrap().clone();
        let behind = |i: usize| at("pp", pp.interfaces[3 + i].id.as_str());
        let phone = at("phone", "phone-0");
        // From either end, and whether its front has a patch or not.
        let settled = settle_ends(&doc, phone.clone(), at("pp", "pp-1")).unwrap();
        assert_eq!(settled, [phone.clone(), behind(1)]);
        let settled = settle_ends(&doc, at("pp", "pp-1"), phone.clone()).unwrap();
        assert_eq!(settled, [behind(1), phone.clone()]);
        assert_eq!(settle_ends(&doc, phone.clone(), at("pp", "pp-0")).unwrap()[1], behind(0));
        // Between two things in racks it is the side that was meant.
        for meant in [at("pp", "pp-0"), behind(0)] {
            assert_eq!(settle_ends(&doc, at("sw", "sw-1"), meant.clone()).unwrap()[1], meant);
        }
        // Without a port that is pressed, it is behind the one with its patch.
        assert_eq!(first_free_behind(&pp, &used_ports(&doc), None), Some(behind(1)));

        doc.rack_cables.insert(cable("room", ("phone", "phone-0"), ("pp", behind(1).iface_id.as_str())));
        assert_eq!(first_free_behind(&pp, &used_ports(&doc), None), Some(behind(0)));
        let other = at("other", "other-0");
        for meant in [at("pp", "pp-1"), behind(1)] {
            let why = settle_ends(&doc, other.clone(), meant).unwrap_err().to_string();
            assert_eq!(
                why,
                "pp port pp-1 has a cable on both sides: to sw sw-0 in front, and to phone phone-0 at the back. \
                 Remove one of them first, or pick another port."
            );
        }
        // Where only the back is taken it says so, and the front is there for whoever wants it.
        doc.rack_cables.remove("patch");
        let why = settle_ends(&doc, at("pp", "pp-1"), other.clone()).unwrap_err();
        assert!(matches!(&why, ConnectError::Behind { front, .. } if *front == at("pp", "pp-1")), "{why}");
        doc.rack_cables.insert(cable("patch", ("sw", "sw-0"), ("pp", "pp-1")));
        // A cable from a room goes behind another port too, but to the front of its own on purpose.
        // From then on it stays in front.
        assert_eq!(settle_move(&doc, "room", Plug::B, at("pp", "pp-0")), Ok(behind(0)));
        doc.rack_cables.update("room", |c| c.b_end = behind(0));
        assert_eq!(settle_move(&doc, "room", Plug::B, at("pp", "pp-0")), Ok(at("pp", "pp-0")));
        doc.rack_cables.update("room", |c| c.b_end = at("pp", "pp-0"));
        assert_eq!(settle_move(&doc, "room", Plug::B, at("pp", "pp-2")), Ok(at("pp", "pp-2")));
        doc.rack_cables.update("room", |c| c.b_end = behind(1));
        // The end of a cable that moves is not in its own way, and gives way too.
        assert_eq!(settle_move(&doc, "patch", Plug::B, at("pp", "pp-0")), Ok(at("pp", "pp-0")));
        assert_eq!(settle_move(&doc, "patch", Plug::B, behind(1)), Ok(at("pp", "pp-1")));
        // A panel that is not wired says so, and gear that is no panel says what it always did.
        doc.devices.update("pp", |d| d.interfaces.iter_mut().for_each(|p| p.through_to = None));
        let why = settle_ends(&doc, other.clone(), at("pp", "pp-1")).unwrap_err();
        assert!(matches!(why, ConnectError::NotWired { .. }), "{why}");
        let why = settle_ends(&doc, other, at("sw", "sw-0")).unwrap_err();
        assert!(matches!(why, ConnectError::Taken { .. }), "{why}");
    }
}
