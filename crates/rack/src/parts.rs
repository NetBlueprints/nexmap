//! What a device is built of: blocks of ports, power supplies, cards and the rest. Where
//! each stands on the front or the back, and putting them in, moving them and taking them
//! out. A part and its ports go together.
//!
//! A device without parts is drawn the way such devices usually look. The first change
//! turns the ports it has into parts, in the places where they were drawn.

use std::collections::HashSet;

use nexmap_engine::fit::{Connector, Flow, bare_connector, connector};
use nexmap_model::{
    Device, DevicePart, Document, Face, Id, Interface, PartKind, Point, PortLayout, PortRef, PowerFeed, Rect,
    Redundancy,
};

use crate::{
    cabling::remove_dangling,
    faceplate::{Detail, MAX_PORTS, Socket, face, natural_size},
    gear::{Feed, Side, is_transfer_switch},
    layout::face_size,
    placement::{Fixing, Slot},
};

/// The most supplies a device has.
pub const MOST_SUPPLIES: usize = 8;
/// Parts of a side beyond this many are not set out one by one. No real unit comes close.
const MOST_PARTS: usize = 64;
/// Room over the ports of a part for its name.
pub(crate) const TAG_MM: f64 = 5.;
/// Bare metal round a part's ports.
pub(crate) const PAD_MM: f64 = 1.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PartError {
    #[error("There is no room for it on this side. Make the unit taller, or move something first.")]
    NoRoom,
    #[error("A device has at most {MAX_PORTS} ports.")]
    TooManyPorts,
    #[error("A device has at most {MOST_SUPPLIES} power supplies.")]
    TooManySupplies,
    #[error("That part is no longer there.")]
    Gone,
}

/// What a kind of part is called.
pub fn label(kind: &PartKind) -> &str {
    match kind {
        PartKind::Ports => "Ports",
        PartKind::Supply => "Power supply",
        PartKind::NetworkCard => "Network card",
        PartKind::StorageAdapter => "Storage adapter",
        PartKind::Management => "Management",
        PartKind::Console => "Console",
        PartKind::Usb => "USB",
        PartKind::Stacking => "Stacking",
        PartKind::Uplinks => "Uplink module",
        PartKind::LineCard => "Line card",
        PartKind::Fans => "Fan tray",
        PartKind::Other(word) => word,
    }
}

/// What a part is called on the device: its own name, or what it is.
pub fn title(part: &DevicePart) -> &str {
    part.name.as_deref().filter(|n| !n.trim().is_empty()).unwrap_or(label(&part.kind))
}

// ---- where parts stand ---------------------------------------------------

/// A part in its place, with its ports.
#[derive(Clone, Debug)]
pub struct Placed<'a> {
    pub part: &'a DevicePart,
    pub rect: Rect,
    pub ports: Vec<&'a Interface>,
}

/// Where the parts of one side stand, and the ports that belong to none of them.
#[derive(Clone, Debug, Default)]
pub struct Arranged<'a> {
    pub parts: Vec<Placed<'a>>,
    pub loose: Vec<&'a Interface>,
}

/// The part of a side that things can stand on: between the ears of a front.
pub fn ground(device: &Device, side: Side) -> Rect {
    let slot = Slot::of(device);
    let (width, height) = face_size(&slot);
    let ears = if side == Side::Front && slot.fixing == Fixing::Rack { 17. } else { 2. };
    let (left, right) = match slot.width {
        _ if ears < 3. => (ears, ears),
        crate::Width::Left => (ears, 2.),
        crate::Width::Right => (2., ears),
        crate::Width::Full => (ears, ears),
    };
    Rect { x: left, y: 2., width: (width - left - right).max(1.), height: (height - 4.).max(1.) }
}

fn side_of(part: &DevicePart) -> Side {
    Side::of(part.side.as_ref())
}

/// The size of a part on a face of this height, in millimetres.
fn size_with(part: &DevicePart, device: &Device, ports: &[&Interface], ground: Rect) -> (f64, f64) {
    let bare = |width: f64, height: f64| (width.min(ground.width), height.min(ground.height));
    if part.is_empty() || ports.is_empty() {
        return match part.kind {
            PartKind::Supply if part.hot_swap == Some(true) => bare(86., 40.4),
            PartKind::Supply => bare(44., 34.),
            PartKind::NetworkCard | PartKind::StorageAdapter => bare(120., 19.),
            PartKind::LineCard => bare(ground.width, 40.4),
            PartKind::Fans => bare(62., 40.4),
            PartKind::Uplinks => bare(80., 40.4),
            PartKind::Stacking => bare(70., 19.),
            _ => bare(34., 19.),
        };
    }
    let sockets: Vec<Socket> = ports.iter().map(|p| Socket::of(device, p)).collect();
    let rows = rows_of(part, &sockets);
    let (mut width, height) = natural_size(&sockets, rows);
    if sockets.len() / rows >= 20 && sockets.iter().all(|s| s.is_pluggable()) {
        // Cages of a long row are made in one piece, and stand closer.
        width *= 0.88;
    }
    let (width, height) = (width + 2. * PAD_MM, height + TAG_MM + 2. * PAD_MM);
    let (width, height) = match part.kind {
        PartKind::Supply if part.hot_swap == Some(true) => (f64::max(86., width + 30.), 40.4),
        PartKind::Supply => (width.max(34.), height),
        // The bracket of a card is as long as the slot, whatever is on it.
        PartKind::NetworkCard | PartKind::StorageAdapter => (f64::max(120., width + 14.), height.max(19.)),
        PartKind::LineCard => (width + 34., height.max(24.)),
        PartKind::Uplinks => (width + 14., height.max(19.)),
        PartKind::Stacking => (width + 6., height.max(19.)),
        // Short names need a little more than one port.
        _ => (width.max(26.), height),
    };
    bare(width, height)
}

/// Rows the ports of a part stand in.
pub(crate) fn rows_of(part: &DevicePart, sockets: &[Socket]) -> usize {
    let usual = match sockets.len() {
        n if n > 8 => 2,
        // Uplinks stand two high, as on most switches.
        n if n > 1 && matches!(part.kind, PartKind::Ports) && sockets.iter().all(|s| s.is_pluggable()) => 2,
        _ => 1,
    };
    part.rows.map_or(usual, usize::from).clamp(1, sockets.len().max(1))
}

fn overlaps(a: &Rect, b: &Rect) -> bool {
    const E: f64 = 1e-6;
    a.x + E < b.x + b.width && b.x + E < a.x + a.width && a.y + E < b.y + b.height && b.y + E < a.y + a.height
}

/// The free place nearest to the one asked for, clear of what is there.
fn free_place(ground: Rect, taken: &[Rect], (width, height): (f64, f64), near: Point) -> Option<Rect> {
    const E: f64 = 1e-6;
    if width > ground.width + E || height > ground.height + E {
        return None;
    }
    let (right, bottom) = (ground.x + ground.width - width, ground.y + ground.height - height);
    let held = |p: Point| Point {
        x: p.x.clamp(ground.x, right.max(ground.x)),
        y: p.y.clamp(ground.y, bottom.max(ground.y)),
    };
    let near = if near.x.is_finite() && near.y.is_finite() { held(near) } else { held(Point::default()) };
    // The nearest free place touches an edge of something, or is the one asked for.
    let edges = |low: fn(&Rect) -> f64, long: fn(&Rect) -> f64, own: f64| -> Vec<f64> {
        taken.iter().flat_map(|r| [low(r) + long(r), low(r) - own]).collect()
    };
    let mut xs = edges(|r| r.x, |r| r.width, width);
    let mut ys = edges(|r| r.y, |r| r.height, height);
    xs.extend([near.x, ground.x, right]);
    ys.extend([near.y, ground.y, bottom]);
    xs.retain(|x| *x >= ground.x - E && *x <= right + E);
    ys.retain(|y| *y >= ground.y - E && *y <= bottom + E);
    let mut best: Option<(f64, Rect)> = None;
    for &x in &xs {
        for &y in &ys {
            let far = (x - near.x).hypot(y - near.y);
            if best.as_ref().is_some_and(|(least, _)| far >= *least) {
                continue;
            }
            let rect = Rect { x, y, width, height };
            if !taken.iter().any(|t| overlaps(t, &rect)) {
                best = Some((far, rect));
            }
        }
    }
    best.map(|(_, rect)| rect)
}

/// Where a part goes that has no place: supplies at the right of a back, the rest from the
/// left, and on a front to the right of the name.
fn usual_place(kind: &PartKind, side: Side, ground: Rect) -> Point {
    match (kind, side) {
        (PartKind::Supply | PartKind::Uplinks, _) => Point { x: ground.x + ground.width, y: ground.y },
        (_, Side::Rear) => Point { x: ground.x, y: ground.y },
        (_, Side::Front) => Point { x: ground.x + (ground.width * 0.2).min(74.), y: ground.y },
    }
}

/// Sets out the parts of a side. Whatever a file says, no two lie on each other and none
/// hangs over the edge. Ports of a part that has no room are loose.
pub fn arrange(device: &Device, side: Side) -> Arranged<'_> {
    let ground = ground(device, side);
    let mut out = Arranged::default();
    let mut taken: Vec<Rect> = Vec::new();
    let mut housed: HashSet<&Id> = HashSet::new();
    for part in device.parts.iter().filter(|p| side_of(p) == side).take(MOST_PARTS) {
        let own = device.interfaces.iter().filter(|p| p.part_id.as_ref() == Some(&part.id));
        let ports: Vec<&Interface> = own.take(MAX_PORTS).collect();
        let size = size_with(part, device, &ports, ground);
        let near = match (part.x, part.y) {
            (Some(x), Some(y)) => Point { x, y },
            _ => usual_place(&part.kind, side, ground),
        };
        if let Some(rect) = free_place(ground, &taken, size, near) {
            taken.push(rect);
            housed.insert(&part.id);
            out.parts.push(Placed { part, rect, ports });
        }
    }
    // A port follows its part, wherever its own side points.
    out.loose = device
        .interfaces
        .iter()
        .filter(|port| match port.part_id.as_ref().and_then(|id| device.part(id.as_str())) {
            Some(part) => side_of(part) == side && !housed.contains(&part.id),
            None => Side::of(port.side.as_ref()) == side,
        })
        .take(MAX_PORTS)
        .collect();
    out
}

/// The side a port is on: that of its part.
pub fn own_side(device: &Device, port: &Interface) -> Side {
    if device.parts.is_empty() {
        return Side::of(port.side.as_ref());
    }
    let part = port.part_id.as_ref().and_then(|id| device.part(id.as_str()));
    part.map_or(Side::of(port.side.as_ref()), side_of)
}

// ---- making parts --------------------------------------------------------

/// A part to make.
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub kind: PartKind,
    pub name: String,
    pub count: usize,
    /// What the ports take, such as `RJ45`. Empty leaves it open.
    pub connector: String,
    pub speed: String,
    /// How the ports are called: `{n}` stands for the number.
    pub pattern: String,
    pub first: usize,
    pub rows: Option<u8>,
    pub watts: Option<f64>,
    pub hot_swap: bool,
}

impl Default for Spec {
    fn default() -> Self {
        Self {
            kind: PartKind::Ports,
            name: String::new(),
            count: 1,
            connector: String::new(),
            speed: String::new(),
            pattern: "Port {n}".into(),
            first: 1,
            rows: None,
            watts: None,
            hot_swap: false,
        }
    }
}

/// The name of a port by its pattern. A pattern without `{n}` gets the number at its end,
/// if there is more than one port.
pub fn port_name(pattern: &str, number: usize, of: usize) -> String {
    if pattern.contains("{n}") {
        pattern.replace("{n}", &number.to_string())
    } else if of > 1 {
        format!("{pattern}{number}")
    } else {
        pattern.to_owned()
    }
}

fn some(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn face_of(side: Side) -> Option<Face> {
    // Front is what an absent side means.
    (side == Side::Rear).then_some(Face::Rear)
}

fn new_port(part: &DevicePart, name: String, connector: &str, speed: &str) -> Interface {
    Interface {
        kind: some(connector),
        speed: some(speed),
        side: part.side.clone(),
        part_id: Some(part.id.clone()),
        ..Interface::new(name)
    }
}

/// The supplies that are in a device.
fn supplies(device: &Device) -> usize {
    device.parts.iter().filter(|p| p.kind == PartKind::Supply && !p.is_empty()).count()
}

/// Puts a new part in a device, at a place or where there is room. Returns its id.
pub fn add(device: &mut Device, spec: &Spec, side: Side, at: Option<Point>) -> Result<Id, PartError> {
    adopt(device);
    if device.interfaces.len() + spec.count > MAX_PORTS {
        return Err(PartError::TooManyPorts);
    }
    if spec.kind == PartKind::Supply && supplies(device) >= MOST_SUPPLIES {
        return Err(PartError::TooManySupplies);
    }
    let mut part = DevicePart {
        name: some(&spec.name),
        side: face_of(side),
        rows: spec.rows,
        pattern: some(&spec.pattern).filter(|_| spec.count > 0),
        watts: spec.watts,
        hot_swap: spec.hot_swap.then_some(true),
        ..DevicePart::new(spec.kind.clone())
    };
    let ports: Vec<Interface> = (0..spec.count)
        .map(|i| {
            let name = port_name(&spec.pattern, spec.first + i, spec.count);
            new_port(&part, name, &spec.connector, &spec.speed)
        })
        .collect();
    let mut next = device.clone();
    next.interfaces.extend(ports);
    settle(&next, &mut part, side, at)?;
    let id = part.id.clone();
    next.parts.push(part);
    *device = next;
    Ok(id)
}

/// Adds a part as a person does: a second supply goes on the other feed.
pub fn add_one(device: &mut Device, spec: &Spec, side: Side, at: Option<Point>) -> Result<Id, PartError> {
    let id = add(device, spec, side, at)?;
    on_the_other_feed(device, &id);
    Ok(id)
}

/// Finds a place for a part that is not among the device's own yet, or is in the hand.
fn settle(device: &Device, part: &mut DevicePart, side: Side, at: Option<Point>) -> Result<(), PartError> {
    let ground = ground(device, side);
    let ports: Vec<&Interface> = device.ports_of(&part.id).collect();
    let size = size_with(part, device, &ports, ground);
    let others = Device {
        parts: device.parts.iter().filter(|p| p.id != part.id).cloned().collect(),
        ..device.clone()
    };
    let taken: Vec<Rect> = arrange(&others, side).parts.iter().map(|p| p.rect).collect();
    let near = at.unwrap_or_else(|| usual_place(&part.kind, side, ground));
    let rect = free_place(ground, &taken, size, near).ok_or(PartError::NoRoom)?;
    let round = |mm: f64| (mm * 10.).round() / 10.;
    (part.x, part.y, part.side) = (Some(round(rect.x)), Some(round(rect.y)), face_of(side));
    Ok(())
}

/// Moves a part to the free place nearest to a point, on either side.
pub fn move_to(device: &mut Device, part: &Id, side: Side, at: Point) -> Result<(), PartError> {
    let mut moved = device.part(part.as_str()).cloned().ok_or(PartError::Gone)?;
    settle(device, &mut moved, side, Some(at))?;
    let face = moved.side.clone();
    for port in device.interfaces.iter_mut().filter(|p| p.part_id.as_ref() == Some(part)) {
        port.side = face.clone();
    }
    if let Some(own) = device.parts.iter_mut().find(|p| p.id == *part) {
        *own = moved;
    }
    Ok(())
}

/// The next number that ports of a pattern can start from without repeating a name.
pub fn next_number(device: &Device, pattern: &str) -> usize {
    let Some((head, tail)) = pattern.split_once("{n}") else { return 1 };
    let used = device
        .interfaces
        .iter()
        .filter_map(|p| p.name.trim().strip_prefix(head)?.strip_suffix(tail)?.parse::<usize>().ok());
    used.max().map_or(1, |n| n.saturating_add(1))
}

/// Puts the same part in once more, with names that carry on.
pub fn duplicate(device: &mut Device, part: &Id) -> Result<Id, PartError> {
    let from = device.part(part.as_str()).cloned().ok_or(PartError::Gone)?;
    let ports: Vec<Interface> = device.ports_of(part).cloned().collect();
    if device.interfaces.len() + ports.len() > MAX_PORTS {
        return Err(PartError::TooManyPorts);
    }
    if from.kind == PartKind::Supply && !from.is_empty() && supplies(device) >= MOST_SUPPLIES {
        return Err(PartError::TooManySupplies);
    }
    let mut next = device.clone();
    let mut copy = DevicePart { id: Id::new(), ..from.clone() };
    let mut called = crate::gear::Names::among(device.parts.iter().filter_map(|p| p.name.clone()));
    copy.name = from.name.as_deref().map(|n| called.copy_of(n));
    // The point of another supply is another feed.
    copy.feed = from.feed.as_ref().map(|f| if *f == PowerFeed::B { PowerFeed::A } else { PowerFeed::B });
    let mut names = crate::gear::Names::among(device.interfaces.iter().map(|p| p.name.clone()));
    let first = from.pattern.as_deref().filter(|p| p.contains("{n}")).map(|p| next_number(device, p));
    for (i, port) in ports.iter().enumerate() {
        let name = match (&from.pattern, first) {
            (Some(pattern), Some(first)) => port_name(pattern, first + i, ports.len()),
            _ => names.copy_of(&port.name),
        };
        next.interfaces.push(Interface {
            id: Id::new(),
            name,
            part_id: Some(copy.id.clone()),
            through_to: None,
            ip: None,
            notes: None,
            ..port.clone()
        });
    }
    let near = Point { x: from.x.unwrap_or(0.), y: from.y.unwrap_or(0.) };
    settle(&next, &mut copy, side_of(&from), Some(near))?;
    let id = copy.id.clone();
    next.parts.push(copy);
    on_the_other_feed(&mut next, &id);
    *device = next;
    Ok(id)
}

/// Names the ports of a part in a row again.
pub fn renumber(device: &mut Device, part: &Id, pattern: &str, first: usize) {
    let count = device.ports_of(part).count();
    let mine = device.interfaces.iter_mut().filter(|p| p.part_id.as_ref() == Some(part));
    for (i, port) in mine.enumerate() {
        port.name = port_name(pattern.trim(), first.saturating_add(i), count);
    }
    if let Some(part) = device.parts.iter_mut().find(|p| p.id == *part) {
        part.pattern = some(pattern);
    }
}

/// Makes a part have so many ports. New ones carry on like the last. Returns the ports at
/// the end that would go, and changes nothing if one of them is among `keep`.
pub fn set_count(device: &mut Device, part: &Id, count: usize) -> Result<Vec<Id>, PartError> {
    let own = device.part(part.as_str()).cloned().ok_or(PartError::Gone)?;
    let ports: Vec<Interface> = device.ports_of(part).cloned().collect();
    if count <= ports.len() {
        return Ok(ports[count..].iter().map(|p| p.id.clone()).collect());
    }
    let more = count - ports.len();
    if device.interfaces.len() + more > MAX_PORTS {
        return Err(PartError::TooManyPorts);
    }
    let pattern = own.pattern.clone().unwrap_or_else(|| "Port {n}".into());
    let first = next_number(device, &pattern);
    let like = ports.last();
    let new = (0..more).map(|i| {
        let name = port_name(&pattern, first + i, count.max(2));
        let mut port = new_port(&own, name, "", "");
        if let Some(like) = like {
            (port.kind, port.speed) = (like.kind.clone(), like.speed.clone());
        }
        port
    });
    let at = like
        .and_then(|l| device.interfaces.iter().position(|p| p.id == l.id))
        .map_or(device.interfaces.len(), |i| i + 1);
    let mut next = device.clone();
    next.interfaces.splice(at..at, new);
    regrown(&mut next, part)?;
    *device = next;
    Ok(Vec::new())
}

/// Finds a place again for a part whose size has changed.
fn regrown(device: &mut Device, part: &Id) -> Result<(), PartError> {
    let own = device.part(part.as_str()).cloned().ok_or(PartError::Gone)?;
    let at = Point { x: own.x.unwrap_or(0.), y: own.y.unwrap_or(0.) };
    let mut moved = own.clone();
    settle(device, &mut moved, side_of(&own), Some(at))?;
    if let Some(own) = device.parts.iter_mut().find(|p| p.id == *part) {
        *own = moved;
    }
    Ok(())
}

/// Changes what the ports of a part take and how they stand, all alike. `None` leaves a
/// thing as it is.
pub fn change(
    device: &mut Device,
    part: &Id,
    connector: Option<&str>,
    speed: Option<&str>,
    rows: Option<Option<u8>>,
) -> Result<(), PartError> {
    let mut next = device.clone();
    for port in next.interfaces.iter_mut().filter(|p| p.part_id.as_ref() == Some(part)) {
        if let Some(connector) = connector {
            port.kind = some(connector);
            port.module = None;
        }
        if let Some(speed) = speed {
            port.speed = some(speed);
        }
    }
    let own = next.parts.iter_mut().find(|p| p.id == *part).ok_or(PartError::Gone)?;
    if let Some(rows) = rows {
        own.rows = rows;
    }
    regrown(&mut next, part)?;
    *device = next;
    Ok(())
}

/// Puts a port in another part, before the port that is `before` in it, or in another
/// place in its own.
pub fn move_port(device: &mut Device, port: &Id, to: &Id, before: usize) -> Result<(), PartError> {
    let mut next = device.clone();
    let side = next.part(to.as_str()).ok_or(PartError::Gone)?.side.clone();
    let at = next.interfaces.iter().position(|p| p.id == *port).ok_or(PartError::Gone)?;
    let from = next.interfaces[at].part_id.clone();
    let mut moved = next.interfaces.remove(at);
    (moved.part_id, moved.side) = (Some(to.clone()), side);
    let there: Vec<usize> = next
        .interfaces
        .iter()
        .enumerate()
        .filter(|(_, p)| p.part_id.as_ref() == Some(to))
        .map(|(i, _)| i)
        .collect();
    let place = there.get(before).copied().or(there.last().map(|i| i + 1)).unwrap_or(next.interfaces.len());
    next.interfaces.insert(place, moved);
    drop_if_bare(&mut next, from.as_ref());
    regrown(&mut next, to)?;
    *device = next;
    Ok(())
}

/// Gives a port a place of its own. Returns the part made for it.
pub fn set_apart(device: &mut Device, port: &Id, side: Side, at: Point) -> Result<Id, PartError> {
    let mut next = device.clone();
    let mut part = DevicePart::new(PartKind::Ports);
    let own = next.interfaces.iter_mut().find(|p| p.id == *port).ok_or(PartError::Gone)?;
    let from = own.part_id.replace(part.id.clone());
    own.side = face_of(side);
    part.name = some(&own.name);
    drop_if_bare(&mut next, from.as_ref());
    settle(&next, &mut part, side, Some(at))?;
    let id = part.id.clone();
    next.parts.push(part);
    *device = next;
    Ok(id)
}

/// A block of ports whose last one has left is nothing any more.
fn drop_if_bare(device: &mut Device, part: Option<&Id>) {
    let Some(part) = part else { return };
    if device.ports_of(part).next().is_none() {
        device.parts.retain(|p| p.id != *part || p.kind != PartKind::Ports);
    }
}

/// Takes ports away, with what is plugged into them. Links stay and keep the ports' names.
/// Returns how many cables went.
pub fn remove_ports(document: &mut Document, device: &Id, gone: &HashSet<Id>) -> usize {
    if gone.is_empty() {
        return 0;
    }
    document.devices.update(device.as_str(), |d| {
        d.interfaces.retain(|p| !gone.contains(&p.id));
        for port in &mut d.interfaces {
            port.through_to.take_if(|to| gone.contains(to));
        }
    });
    let on = |id: &Option<Id>| id.as_ref().is_some_and(|id| gone.contains(id));
    let used: Vec<Id> = document
        .links
        .iter()
        .filter(|l| {
            l.source_id == *device && on(&l.source_iface_id)
                || l.target_id == *device && on(&l.target_iface_id)
        })
        .map(|l| l.id.clone())
        .collect();
    for link in used {
        document.links.update(link.as_str(), |l| {
            if l.source_id == *device {
                l.source_iface_id.take_if(|id| gone.contains(id));
            }
            if l.target_id == *device {
                l.target_iface_id.take_if(|id| gone.contains(id));
            }
        });
    }
    if cables_on(document, device, gone) > 0 { remove_dangling(document) } else { 0 }
}

/// How many cables are plugged into some ports of a device.
pub fn cables_on(document: &Document, device: &Id, ports: &HashSet<Id>) -> usize {
    let on = |end: &PortRef| end.device_id == *device && ports.contains(&end.iface_id);
    document.rack_cables.iter().filter(|c| on(&c.a_end) || on(&c.b_end)).count()
}

/// Takes a part away with its ports, or leaves a blank in its place. Returns how many
/// cables went with it.
pub fn remove(document: &mut Document, device: &Id, part: &Id, blank: bool) -> usize {
    let ports = |d: &Device| d.ports_of(part).map(|p| p.id.clone()).collect::<HashSet<_>>();
    let gone = document.devices.get(device.as_str()).map(ports).unwrap_or_default();
    let cables = remove_ports(document, device, &gone);
    document.devices.update(device.as_str(), |d| match blank {
        true => d.parts.iter_mut().filter(|p| p.id == *part).for_each(|p| p.empty = Some(true)),
        false => d.parts.retain(|p| p.id != *part),
    });
    cables
}

/// Whether a kind of part leaves a bay behind when it is taken out.
pub fn has_bay(kind: &PartKind) -> bool {
    use PartKind::*;
    matches!(kind, Supply | NetworkCard | StorageAdapter | Uplinks | LineCard | Fans | Stacking)
}

/// Puts a part in the bay that an empty one leaves.
pub fn fill_bay(device: &mut Device, bay: &Id, spec: &Spec) -> Result<Id, PartError> {
    let empty = device.part(bay.as_str()).cloned().ok_or(PartError::Gone)?;
    let mut next = device.clone();
    next.parts.retain(|p| p.id != *bay);
    let at = empty.x.zip(empty.y).map(|(x, y)| Point { x, y });
    let id = add_one(&mut next, spec, side_of(&empty), at)?;
    *device = next;
    Ok(id)
}

// ---- from what is there --------------------------------------------------

/// Turns the ports of a device into parts, where they are drawn now. Ports that go together
/// stay together. Does nothing to a device that has parts and no loose ports.
pub fn adopt(device: &mut Device) {
    let known: HashSet<Id> = device.parts.iter().map(|p| p.id.clone()).collect();
    let is_loose = |p: &Interface| p.part_id.as_ref().is_none_or(|id| !known.contains(id));
    if !device.interfaces.iter().any(is_loose) {
        return;
    }
    let mut parts: Vec<DevicePart> = Vec::new();
    let mut homes: Vec<(Id, usize)> = Vec::new();
    for side in [Side::Front, Side::Rear] {
        let drawn = face(device, side, Detail::Full);
        let mut last = None;
        let mut rects: Vec<Rect> = Vec::new();
        let place = |part: Option<&mut DevicePart>, rects: &mut Vec<Rect>| {
            let whole = rects.iter().copied().reduce(|a, b| a.union(&b));
            if let (Some(part), Some(whole)) = (part, whole) {
                part.x = Some(((whole.x - PAD_MM) * 10.).round().max(0.) / 10.);
                part.y = Some(((whole.y - PAD_MM - TAG_MM) * 10.).round().max(0.) / 10.);
                let mut rows: Vec<i64> = rects.iter().map(|r| r.y.round() as i64).collect();
                rows.sort_unstable();
                rows.dedup();
                part.rows = u8::try_from(rows.len()).ok().filter(|_| rects.len() > 1);
            }
            rects.clear();
        };
        for port in device.interfaces.iter().filter(|p| is_loose(p) && Side::of(p.side.as_ref()) == side) {
            let socket = Socket::of(device, port);
            let kind = kind_of(device, port);
            let head = split_name(&port.name).0.to_owned();
            let like = (kind.clone(), socket, port.kind.clone(), port.speed.clone(), head);
            // Each supply is a part of its own.
            if last.as_ref() != Some(&like) || kind == PartKind::Supply {
                place(parts.last_mut(), &mut rects);
                parts.push(DevicePart { side: face_of(side), ..DevicePart::new(kind) });
                last = Some(like);
            }
            homes.push((port.id.clone(), parts.len() - 1));
            if let Some(at) = drawn.ports.iter().find(|p| p.id == port.id) {
                rects.push(at.rect);
            }
        }
        place(parts.last_mut(), &mut rects);
    }
    for (port, part) in homes {
        if let Some(port) = device
            .interfaces
            .iter_mut()
            .find(|p| p.id == port && p.part_id.as_ref().is_none_or(|id| !known.contains(id)))
        {
            port.part_id = Some(parts[part].id.clone());
        }
    }
    // A name over the ports and metal round them take a little more room than the bare ports
    // had. Those on the left make way.
    for side in [Side::Front, Side::Rear] {
        let ground = ground(device, side);
        let mut row: Vec<usize> = (0..parts.len()).filter(|i| side_of(&parts[*i]) == side).collect();
        row.sort_by(|a, b| parts[*b].x.unwrap_or(0.).total_cmp(&parts[*a].x.unwrap_or(0.)));
        let mut done: Vec<Rect> = Vec::new();
        for i in row {
            let ports: Vec<&Interface> = device.ports_of(&parts[i].id).collect();
            let (width, height) = size_with(&parts[i], device, &ports, ground);
            let (Some(x), Some(y)) = (parts[i].x, parts[i].y) else { continue };
            let y = y.clamp(ground.y, (ground.y + ground.height - height).max(ground.y));
            let level = |r: &&Rect| r.y < y + height && y < r.y + r.height;
            let right = done.iter().filter(level).map(|r| r.x).fold(ground.x + ground.width, f64::min);
            let x = x.min(right - width).max(ground.x);
            parts[i].x = Some((x * 10.).floor().max(0.) / 10.);
            done.push(Rect { x, y, width, height });
        }
    }
    for mut part in parts {
        let ports: Vec<&Interface> = device.ports_of(&part.id).collect();
        let (head, first) = ports.first().map_or(("", None), |p| split_name(&p.name));
        let counts = |first: usize| {
            ports.iter().enumerate().all(|(i, p)| split_name(&p.name).1 == Some(first.saturating_add(i)))
        };
        part.pattern = first.filter(|f| counts(*f)).map(|_| format!("{head}{{n}}"));
        if part.kind != PartKind::Ports || ports.len() == 1 {
            part.name = ports.first().filter(|_| ports.len() == 1).and_then(|p| some(&p.name));
        }
        device.parts.push(part);
    }
}

/// The kind of part a port that belongs to none is most likely on.
fn kind_of(device: &Device, port: &Interface) -> PartKind {
    match bare_connector(device, port) {
        Connector::Power(p) if p.flow == Some(Flow::Inlet) => PartKind::Supply,
        Connector::Console(_) => PartKind::Console,
        Connector::Usb => PartKind::Usb,
        Connector::Stack(_) => PartKind::Stacking,
        _ if is_management(&port.name) => PartKind::Management,
        _ => PartKind::Ports,
    }
}

/// Whether a port is named like one for running a device, such as iDRAC.
pub fn is_management(name: &str) -> bool {
    let name = name.to_lowercase();
    ["mgmt", "management", "idrac", "ilo", "xcc", "ipmi", "bmc", "oob"].iter().any(|w| name.contains(w))
}

/// "Gi1/0/12" as "Gi1/0/" and 12.
fn split_name(name: &str) -> (&str, Option<usize>) {
    let digits = name.chars().rev().take_while(char::is_ascii_digit).count();
    let (head, tail) = name.split_at(name.len() - digits);
    (head, tail.parse().ok())
}

// ---- layouts -------------------------------------------------------------

/// What giving a layout to a device did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Given {
    pub devices: usize,
    /// Ports the layout does not have, which stay because something is plugged into them.
    pub kept: usize,
}

/// Gives devices the ports and parts of a layout. A port of the same name stays the same
/// one, with its cable, its address and its notes. A port with a cable or a link that the
/// layout does not have stays too, and is counted: nothing is unplugged.
pub fn give(document: &mut Document, devices: &[Id], layout: &PortLayout) -> Given {
    let mut out = Given::default();
    let mut used: HashSet<PortRef> = crate::cabling::used_ports(document);
    for link in document.links.iter() {
        for (device, port) in
            [(&link.source_id, &link.source_iface_id), (&link.target_id, &link.target_iface_id)]
        {
            if let Some(port) = port {
                used.insert(PortRef { device_id: device.clone(), iface_id: port.clone() });
            }
        }
    }
    for id in devices {
        let done = document.devices.update(id.as_str(), |device| dress(device, layout, &used));
        if let Some(kept) = done {
            out.devices += 1;
            out.kept += kept;
        }
    }
    out
}

/// Gives one device a layout, but for ports in `used`, which stay. Returns how many of those
/// the layout does not have.
pub fn dress(device: &mut Device, layout: &PortLayout, used: &HashSet<PortRef>) -> usize {
    let own = device.id.clone();
    let mut old = std::mem::take(&mut device.interfaces);
    let mut new = Vec::with_capacity(layout.interfaces.len());
    for port in &layout.interfaces {
        let same = old.iter().position(|p| p.name.trim().eq_ignore_ascii_case(port.name.trim()));
        let before = same.map(|i| old.remove(i));
        let mut port = Interface { id: Id::new(), through_to: None, ..port.clone() };
        if let Some(before) = before {
            port.id = before.id;
            port.through_to = before.through_to;
            (port.vlan, port.ip, port.notes) = (before.vlan, before.ip, before.notes);
            port.module = before.module.or(port.module);
            port.other = before.other;
        }
        new.push(port);
    }
    // The ends of a port that runs through a panel are named by their place.
    let ids: Vec<Id> = new.iter().map(|p| p.id.clone()).collect();
    for (i, port) in layout.interfaces.iter().enumerate() {
        let to = port.through_to.as_ref().and_then(|t| layout.interfaces.iter().position(|p| p.id == *t));
        if let Some(to) = to.filter(|_| new[i].through_to.is_none()) {
            new[i].through_to = Some(ids[to].clone());
        }
    }
    old.retain(|p| used.contains(&PortRef { device_id: own.clone(), iface_id: p.id.clone() }));
    let kept = old.len();
    for port in &mut old {
        port.part_id = None;
    }
    new.extend(old);
    device.interfaces = new;
    device.parts = layout.parts.clone();
    device.redundancy = layout.redundancy.clone();
    if kept > 0 {
        adopt(device);
    }
    if supplies(device) > 1 && device.power_feed.is_none() {
        device.power_feed = Some(PowerFeed::Both);
    }
    kept
}

// ---- supplies ------------------------------------------------------------

/// A power supply that is in a device, and the feed its cord goes to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Supply<'a> {
    pub part: &'a DevicePart,
    pub feed: Feed,
}

/// The supplies of a device, from its parts. Empty for a device that does not say what it
/// is built of. One that names no feed follows the device: the first on A and the next on B
/// when it is on both.
pub fn supplies_of(device: &Device) -> Vec<Supply<'_>> {
    let there = device.parts.iter().filter(|p| p.kind == PartKind::Supply && !p.is_empty());
    there
        .take(MOST_SUPPLIES)
        .enumerate()
        .map(|(i, part)| {
            let feed = match (&part.feed, &device.power_feed) {
                (Some(PowerFeed::A), _) => Feed::A,
                (Some(PowerFeed::B), _) => Feed::B,
                (_, Some(PowerFeed::Both)) => Feed::BOTH[i % 2],
                (_, Some(PowerFeed::B)) => Feed::B,
                _ => Feed::A,
            };
            Supply { part, feed }
        })
        .collect()
}

/// Puts a device on one feed or on both. Its supplies follow it again. A device on both takes
/// a cord from each, so one with a single supply gets a second like it, where there is room.
pub fn set_feeds(device: &mut Device, feed: &PowerFeed) {
    device.power_feed = Some(feed.clone());
    device.parts.iter_mut().for_each(|p| p.feed = None);
    let only = match supplies_of(device).as_slice() {
        [one] if *feed == PowerFeed::Both => one.part.clone(),
        _ => return,
    };
    let inlet = device.ports_of(&only.id).next().and_then(|p| p.kind.clone());
    let pattern = "PSU {n}";
    let first = next_number(device, pattern);
    let spec = Spec {
        kind: PartKind::Supply,
        name: pattern.replace("{n}", &first.to_string()),
        count: 1,
        connector: inlet.unwrap_or_else(|| "C14 inlet".into()),
        speed: String::new(),
        pattern: pattern.into(),
        first,
        rows: None,
        watts: only.watts,
        hot_swap: only.hot_swap == Some(true),
    };
    let bay = device.parts.iter().find(|p| p.kind == PartKind::Supply && p.is_empty()).map(|p| p.id.clone());
    let side = side_of(&only);
    // With no room it has one cord, as it says itself.
    let _ = match bay {
        Some(bay) => fill_bay(device, &bay, &spec),
        None => add(device, &spec, side, None),
    };
}

/// Puts a supply that was just added on the other feed, when it is the second: that is the
/// point of it. The first stays on the feed it is on.
fn on_the_other_feed(device: &mut Device, new: &Id) {
    let feed = match supplies_of(device).as_slice() {
        [a, b] if a.feed == b.feed && (a.part.id == *new || b.part.id == *new) => a.feed,
        _ => return,
    };
    device.power_feed = Some(PowerFeed::Both);
    let meant = |id: &Id| if id == new { feed.other() } else { feed };
    if supplies_of(device).iter().any(|s| s.feed != meant(&s.part.id)) {
        // Left to themselves they would change places.
        for part in device.parts.iter_mut().filter(|p| p.kind == PartKind::Supply && !p.is_empty()) {
            part.feed = Some(meant(&part.id).into());
        }
    }
}

/// How many ports there are for cables. The inlet of a supply belongs to the supply.
pub fn port_count(parts: &[DevicePart], ports: &[Interface]) -> usize {
    let supplies: HashSet<&Id> = parts.iter().filter(|p| p.kind == PartKind::Supply).map(|p| &p.id).collect();
    let fronts: HashSet<&Id> =
        ports.iter().filter(|p| Side::of(p.side.as_ref()) == Side::Front).map(|p| &p.id).collect();
    // The back of a panel port is no port of its own.
    let is_back = |p: &Interface| {
        Side::of(p.side.as_ref()) == Side::Rear && p.through_to.as_ref().is_some_and(|to| fronts.contains(to))
    };
    let counts = |p: &&Interface| p.part_id.as_ref().is_none_or(|id| !supplies.contains(id)) && !is_back(p);
    ports.iter().filter(counts).count()
}

/// How many of its supplies a device needs to run.
pub fn supplies_needed(device: &Device) -> usize {
    let supplies = supplies_of(device);
    let count = supplies.len();
    match &device.redundancy {
        Some(Redundancy::None) => count,
        Some(Redundancy::OneSpare) => count.saturating_sub(1).max(1),
        Some(Redundancy::Double) => count.div_ceil(2),
        // Not said, so as many as it takes for what it draws, where both are known.
        _ => {
            let draws = crate::gear::figure(device.watts);
            let mut watts: Vec<f64> = supplies.iter().map(|s| crate::gear::figure(s.part.watts)).collect();
            if draws <= 0. || watts.contains(&0.) {
                return 1.min(count);
            }
            watts.sort_by(f64::total_cmp);
            let mut have = 0.;
            for (i, one) in watts.iter().enumerate() {
                have += one;
                if have >= draws {
                    return i + 1;
                }
            }
            count
        }
    }
}

/// "Any one of 2 is enough", "needs 2 of 3".
pub fn redundancy_words(device: &Device) -> String {
    let (count, needed) = (supplies_of(device).len(), supplies_needed(device));
    match count {
        0 => "No power supply".into(),
        // It has one on each feed, however many are drawn on it.
        1 if is_transfer_switch(device) => "Runs on either of its two inputs".into(),
        1 => "One supply, so no spare".into(),
        _ if needed == count => format!("Needs all {count} supplies"),
        _ if needed == 1 => format!("Runs on any one of {count} supplies"),
        _ => format!("Runs on {needed} of {count} supplies"),
    }
}

/// The ports a module can go in, for lists: whether a port takes one at all.
pub fn takes_module(device: &Device, port: &Interface) -> bool {
    matches!(bare_connector(device, port), Connector::Cage(_) | Connector::WideCage(_))
        || port.module.is_some() && connector(device, port) != bare_connector(device, port)
}

#[cfg(test)]
mod tests;
