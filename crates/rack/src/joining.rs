//! Joining two ports with what goes in between: which ways there are for these two in this
//! design, and making the one that is chosen. What is chosen becomes a real thing: a module
//! in a port, a converter in the rack, or a cable that says what it is.

use std::collections::{BTreeMap, HashSet};

pub use nexmap_engine::fit::legs_of;
use nexmap_engine::{
    LengthUnit,
    fit::{
        self, Answer, Between, Case, Connector, Way, What,
        between::{ConverterPort, Rule, rule},
        cable::{FOOT, Facts, Family},
        connector,
    },
};
use nexmap_model::{
    CableKind, Device, DevicePart, DeviceType, Document, Id, Interface, Link, Mount, PartKind, PortRef,
    RackCable, TopologyRole,
};

use crate::{
    Fleet,
    cabling::{ConnectError, Lengths, connect, used_ports},
    gear::{Names, Side, home_layer},
    layout::face_size,
    parts::{self, is_management, own_side},
    placement::{Fixing, Slot, Space},
    power::{PowerCord, RackPower, leads},
    schedules::Scope,
};

/// The word for joining two ports without what belongs between them.
pub const AS_IS: &str = "as-is";

/// The colours new cables get by what they are, by [`colour_key`].
pub type Colours = BTreeMap<&'static str, String>;

/// Which colour of the settings a kind of cable has. The two kinds of glass are told apart
/// as they are in every cable tray.
pub fn colour_key(kind: Option<&CableKind>) -> &'static str {
    match kind {
        Some(CableKind::Om5) => "om5",
        Some(CableKind::Os2) => "os2",
        kind => Family::of(kind).key(),
    }
}

/// The usual colours: aqua, lime and yellow for glass, as TIA-598 has them for OM3 and OM4,
/// OM5 and OS2. The others are common, and no standard says so.
pub const USUAL_COLOURS: [(&str, &str, &str); 14] = [
    ("copper", "Copper", "#2563eb"),
    ("fibre", "Fibre, OM3 and OM4", "#06b6d4"),
    ("om5", "Fibre, OM5", "#84cc16"),
    ("os2", "Fibre, OS2", "#eab308"),
    ("dac", "DAC", "#52525b"),
    ("aoc", "AOC", "#ea580c"),
    ("breakout", "Breakout", "#0f766e"),
    ("stacking", "Stacking", "#9333ea"),
    ("power", "Power cord", "#262626"),
    ("console", "Console", "#7dd3fc"),
    ("coax", "Coax", "#92400e"),
    ("usb", "USB", "#a3a3a3"),
    ("phone", "Telephone", "#db2777"),
    ("unknown", "Not known", "#737373"),
];

/// The words for what has a colour of the settings: "Copper", or "Fibre, OS2".
pub fn colour_words(key: &str) -> &'static str {
    USUAL_COLOURS.iter().find(|(known, ..)| *known == key).map_or("Not known", |(_, words, _)| words)
}

pub fn usual_colours() -> Colours {
    USUAL_COLOURS.iter().map(|(key, _, colour)| (*key, (*colour).to_owned())).collect()
}

/// A port of a design with its device.
fn port_at<'a>(document: &'a Document, at: &PortRef) -> Option<(&'a Device, &'a Interface)> {
    let device = document.devices.get(at.device_id.as_str())?;
    Some((device, device.interface(at.iface_id.as_str())?))
}

/// What is known of a cable. `None` if a port of it is gone.
pub fn facts(document: &Document, cable: &RackCable) -> Option<Facts> {
    let (a, b) = (port_at(document, &cable.a_end)?, port_at(document, &cable.b_end)?);
    Some(Facts::new(a, b, cable.kind.as_ref(), cable.length_ft))
}

/// Whether a cable has the colour that NexMap gives its kind. Nobody has to have said so of the
/// cable itself, so paper that is taken to it does not say it either.
pub fn has_usual_colour(document: &Document, cable: &RackCable) -> bool {
    let key = colour_key(facts(document, cable).and_then(|f| f.kind).as_ref());
    USUAL_COLOURS.iter().any(|(known, _, hex)| *known == key && hex.eq_ignore_ascii_case(cable.color.trim()))
}

/// What a cable is in short, for drawing it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub family: Family,
    /// Which of the usual colours is its own: [`colour_key`].
    pub colour: &'static str,
    /// The feed of a power cord.
    pub feed: Option<crate::Feed>,
}

/// How many cables that were there became optical ones by their new length alone.
pub fn turned_optical(before: &Document, after: &Document) -> usize {
    let is = |document: &Document, cable: &RackCable| {
        facts(document, cable).is_some_and(|f| f.past_dac_m.is_some())
    };
    let pairs = after.rack_cables.iter().filter_map(|c| Some((before.rack_cables.get(c.id.as_str())?, c)));
    pairs.filter(|(was, now)| was != now && is(after, now) && !is(before, was)).count()
}

/// What every cable is. Worked out once for a drawing.
pub fn marks(document: &Document) -> std::collections::HashMap<Id, Mark> {
    let one = |cable: &RackCable| {
        let kind = match facts(document, cable) {
            Some(facts) => facts.kind,
            None => cable.kind.clone(),
        };
        let family = Family::of(kind.as_ref());
        let feed = if family == Family::Power { feed_of(document, cable) } else { None };
        Mark { family, colour: colour_key(kind.as_ref()), feed }
    };
    document.rack_cables.iter().map(|c| (c.id.clone(), one(c))).collect()
}

/// Gives cables the colour of their kind.
pub fn colour_by_kind(document: &mut Document, cables: &[Id], colours: &Colours) {
    for id in cables {
        let Some(cable) = document.rack_cables.get(id.as_str()) else { continue };
        let kind = facts(document, cable).and_then(|f| f.kind);
        if let Some(colour) = colours.get(colour_key(kind.as_ref())).cloned() {
            document.rack_cables.update(id.as_str(), |c| c.color = colour);
        }
    }
}

/// The feed a power cord is on: that of the strip or UPS it comes from. One from a transfer
/// switch is on no feed alone.
pub fn feed_of(document: &Document, cable: &RackCable) -> Option<crate::Feed> {
    let ends = [&cable.a_end, &cable.b_end].map(|end| port_at(document, end));
    let source = ends.into_iter().flatten().find(|(device, port)| {
        device.device_type == DeviceType::Ups
            && matches!(connector(device, port), Connector::Power(p) if p.flow != Some(fit::Flow::Inlet))
    });
    let source = source.filter(|(device, _)| !crate::gear::is_transfer_switch(device));
    source.map(|(device, _)| crate::gear::feed_of_source(device))
}

/// The answer for two ports of this design. Ways that reach far enough come first, and
/// other free ports that fit as they are are named.
pub fn ask(document: &Document, a: &PortRef, b: &PortRef, unit: LengthUnit) -> Answer {
    let Answer::Between(between) = fit::answer_ports(document, a, b) else {
        return fit::answer_ports(document, a, b);
    };
    let feet = Lengths::new(&Fleet::new(document), unit).between(a, b);
    let mut between = between.for_length(feet.map(|f| f * FOOT));
    if between.case.is_needed() {
        let used = used_ports(document);
        let at = between.ways.iter().position(|w| matches!(w.what, What::Converter { .. }));
        let at = at.unwrap_or(between.ways.len());
        for (end, (near, far)) in [(a, b), (b, a)].into_iter().enumerate() {
            if let Some(way) = other_port(document, end, near, far, &used) {
                between.ways.insert(at, way);
            }
        }
    }
    Answer::Between(between)
}

/// A free port on the device of `near` that a plain cable from `far` goes in.
fn other_port(
    document: &Document,
    end: usize,
    near: &PortRef,
    far: &PortRef,
    used: &HashSet<PortRef>,
) -> Option<Way> {
    let (device, own) = port_at(document, near)?;
    let (far_device, far_port) = port_at(document, far)?;
    let wanted = connector(far_device, far_port);
    let suits = |port: &&Interface| {
        let found = connector(device, port);
        // A port that says nothing clear is no promise, and one for running the device is
        // not free.
        let clear = match found {
            Connector::Unknown => false,
            Connector::Network { fast } => wanted == Connector::Rj45 && !fast,
            // The plug fits a console port too, and that would be no answer.
            Connector::Rj45 | Connector::Cage(_) | Connector::WideCage(_) | Connector::Fibre(_) => true,
            _ => false,
        };
        clear && rule(found, wanted) == Rule::Fits && !is_management(&port.name) && port.id != own.id
    };
    let at = |port: &Interface| PortRef { device_id: device.id.clone(), iface_id: port.id.clone() };
    let port = device.interfaces.iter().filter(suits).find(|p| !used.contains(&at(p)))?;
    let speed = fit::gbps(device, port).map(|g| format!(", {g}G")).unwrap_or_default();
    Some(Way {
        key: if end == 0 { "other-port" } else { "other-port-far" },
        title: format!("Use {} on {} instead", port.name, device.name),
        says: format!("It is free and fits as it is{speed}. Nothing goes in between."),
        what: What::Port { end, port: at(port) },
        reach_m: None,
    })
}

/// What joining made.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Joined {
    pub cables: Vec<Id>,
    /// The converter that was added.
    pub converter: Option<Id>,
    /// No place was free for it near the ports, so it waits outside the racks.
    pub homeless: bool,
}

/// Joins two ports the chosen way. `None` joins them with a cable alone, and marks it when
/// something belongs in between.
pub fn join(
    document: &mut Document,
    a: &PortRef,
    b: &PortRef,
    way: Option<&Way>,
    colour: &str,
    unit: LengthUnit,
) -> Result<Joined, ConnectError> {
    let mut next = document.clone();
    let done = join_in(&mut next, a, b, way, colour, unit)?;
    *document = next;
    Ok(done)
}

fn join_in(
    document: &mut Document,
    a: &PortRef,
    b: &PortRef,
    way: Option<&Way>,
    colour: &str,
    unit: LengthUnit,
) -> Result<Joined, ConnectError> {
    let Some(way) = way else {
        let needed = matches!(fit::answer_ports(document, a, b), Answer::Between(b) if b.case.is_needed());
        let id = connect(document, a.clone(), b.clone(), colour, unit)?;
        if needed {
            document.rack_cables.update(id.as_str(), |c| c.as_is = Some(true));
        }
        return Ok(Joined { cables: vec![id], ..Joined::default() });
    };
    match &way.what {
        What::Port { end, port } => {
            let (a, b) = if *end == 0 { (port, b) } else { (a, port) };
            let id = connect(document, a.clone(), b.clone(), colour, unit)?;
            Ok(Joined { cables: vec![id], ..Joined::default() })
        }
        What::Cable { modules, .. } => {
            // Checked before the module goes in, so that a port in use is refused whole.
            crate::cabling::check_connect(document, a, b)?;
            put_modules(document, [a, b], modules.map(|m| m.map(|m| m.key)));
            let id = connect(document, a.clone(), b.clone(), colour, unit)?;
            say_kind(document, &id, way);
            Ok(Joined { cables: vec![id], ..Joined::default() })
        }
        What::Converter { ports, modules } => {
            crate::cabling::check_connect(document, a, b)?;
            put_modules(document, [a, b], modules.map(|m| m.map(|m| m.key)));
            let (converter, sockets, homeless) = add_converter(document, a, b, ports)?;
            let first = connect(document, a.clone(), sockets[0].clone(), colour, unit)?;
            let second = connect(document, sockets[1].clone(), b.clone(), colour, unit)?;
            Ok(Joined { cables: vec![first, second], converter: Some(converter), homeless })
        }
    }
}

fn put_modules(document: &mut Document, ends: [&PortRef; 2], modules: [Option<&str>; 2]) {
    for (end, module) in ends.into_iter().zip(modules) {
        let Some(module) = module else { continue };
        document.devices.update(end.device_id.as_str(), |d| {
            if let Some(port) = d.interfaces.iter_mut().find(|p| p.id == end.iface_id) {
                port.module = Some(module.to_owned());
            }
        });
    }
}

/// Records what a cable is where its ends do not tell, or where that settles a question.
fn say_kind(document: &mut Document, cable: &Id, way: &Way) {
    let What::Cable { kind: Some(kind), .. } = &way.what else { return };
    let Some(own) = document.rack_cables.get(cable.as_str()) else { return };
    let told = facts(document, own).and_then(|f| f.kind);
    let asks = matches!(
        fit::answer_ports(document, &own.a_end, &own.b_end),
        Answer::Between(b) if b.case.is_needed()
    );
    let kind = (told.as_ref() != Some(kind) || asks).then(|| kind.clone());
    document.rack_cables.update(cable.as_str(), |c| (c.kind, c.as_is) = (kind, None));
}

/// A converter: a small device with the two ports and a power supply of its own, on the
/// side rail near the gear, or on a free unit. With no room it waits outside the racks.
fn add_converter(
    document: &mut Document,
    a: &PortRef,
    b: &PortRef,
    ports: &[ConverterPort; 2],
) -> Result<(Id, [PortRef; 2], bool), ConnectError> {
    let layer = home_layer(document);
    let mut names = Names::of(document);
    let mut device = Device {
        name: names.claim("Media converter"),
        ru_span: Some(2),
        mount: Some(Mount::Rail),
        topology_role: Some(TopologyRole::PhysicalOnly),
        ..Device::new(DeviceType::MediaConverter, crate::gear::PARKED, crate::gear::PARKED, layer)
    };
    let mut sockets = Vec::new();
    for port in ports {
        let part = DevicePart { rows: Some(1), ..DevicePart::new(PartKind::Ports) };
        let port = Interface {
            kind: Some(port.kind.to_owned()),
            speed: Some(port.speed.to_owned()),
            part_id: Some(part.id.clone()),
            ..Interface::new(port.name)
        };
        sockets.push(PortRef { device_id: device.id.clone(), iface_id: port.id.clone() });
        device.interfaces.push(port);
        device.parts.push(part);
    }
    // Most of these run from a small adapter in an outlet.
    let supply = DevicePart { name: Some("Power".into()), ..DevicePart::new(PartKind::Supply) };
    device.interfaces.push(Interface {
        kind: Some("DC inlet".to_owned()),
        part_id: Some(supply.id.clone()),
        ..Interface::new("DC in")
    });
    device.parts.push(supply);

    // By the port in the middle of things: the one that is in a rack, the first of the two.
    let near = [a, b].into_iter().find_map(|end| {
        let (device, port) = port_at(document, end)?;
        let rack = device.rack_id.clone().filter(|r| document.racks.contains(r.as_str()))?;
        Some((rack, device.ru?, crate::faceplate::port_side(device, port)))
    });
    // Outside the racks it is where the first of the two is.
    if let Some((own, _)) = port_at(document, a) {
        device.location_id = own.location_id.clone();
        device.location = own.location.clone();
    }
    let mut homeless = true;
    if let Some((rack, ru, side)) = near
        && let Some(space) = Space::in_document(document, rack.as_str())
    {
        let on_rail = Slot { side, fixing: Fixing::Rail, ..Slot::new(ru, 2) };
        let hangs = crate::mounting::bracket(space.rack).is_none();
        let rail = [side, side.opposite()]
            .into_iter()
            .filter(|_| hangs)
            .find_map(|side| space.nearest_free_rail(&Slot { side, ..on_rail }, ru, None));
        let slot = rail.or_else(|| {
            let level = Slot { side, ..Slot::new(ru, 1) };
            Some(Slot { ru: space.nearest_free(&level, ru, None)?, ..level })
        });
        if let Some(slot) = slot {
            device.rack_id = Some(rack);
            device.ru = Some(slot.ru);
            device.ru_span = Some(slot.span);
            device.side = Some(slot.side.into());
            device.bay = Some(slot.width.into());
            device.mount = Some(if slot.fixing == Fixing::Rail { Mount::Rail } else { Mount::Rack });
            homeless = false;
        }
    }
    let (width, _) = face_size(&Slot::of(&device));
    // On the rail one stands over the other. On a unit they stand side by side.
    let upright = width < 100.;
    let mut at = 3.;
    for part in &mut device.parts {
        (part.x, part.y) = if upright { (Some(9.), Some(at)) } else { (Some(80. + at * 3.), Some(3.)) };
        at += if upright { 21. } else { 20. };
    }
    let id = device.id.clone();
    let Ok([first, second]) = <[PortRef; 2]>::try_from(sockets) else { return Err(ConnectError::NoPort) };
    document.devices.insert(device);
    Ok((id, [first, second], homeless))
}

/// What a cable that is there needs in between, if it needs something and nobody has said
/// that it is right as it is.
pub fn unsettled(document: &Document, cable: &RackCable) -> Option<Between> {
    let (a, b) = (port_at(document, &cable.a_end)?, port_at(document, &cable.b_end)?);
    match fit::answer(a, b) {
        Answer::Between(between) if !between.is_settled(cable.kind.as_ref()) => Some(between),
        _ => None,
    }
}

/// Puts what is missing between the ports of a cable that is there. The cable keeps its
/// label, and its colour and length where it stays the same cable.
pub fn settle(
    document: &mut Document,
    cable: &Id,
    way: &Way,
    unit: LengthUnit,
) -> Result<Joined, ConnectError> {
    let old = document.rack_cables.get(cable.as_str()).cloned().ok_or(ConnectError::NoPort)?;
    let mut next = document.clone();
    let done = match &way.what {
        What::Cable { modules, .. } => {
            put_modules(&mut next, [&old.a_end, &old.b_end], modules.map(|m| m.map(|m| m.key)));
            next.rack_cables.update(cable.as_str(), |c| c.as_is = None);
            say_kind(&mut next, cable, way);
            Joined { cables: vec![cable.clone()], ..Joined::default() }
        }
        What::Port { .. } | What::Converter { .. } => {
            next.rack_cables.remove(cable.as_str());
            let made = join_in(&mut next, &old.a_end, &old.b_end, Some(way), &old.color, unit)?;
            if let Some(first) = made.cables.first() {
                next.rack_cables.update(first.as_str(), |c| c.label = old.label.clone());
            }
            made
        }
    };
    *document = next;
    Ok(done)
}

/// [`settle`] for many cables of one case, with one answer for all. A cable for which there
/// is no such way, for example because no other port is free, takes the first one that is
/// made of modules or a cable. Returns how many were put right.
pub fn settle_all(
    document: &mut Document,
    cables: &[Id],
    key: &str,
    unit: LengthUnit,
) -> Result<usize, ConnectError> {
    let mut done = 0;
    for id in cables {
        let Some(cable) = document.rack_cables.get(id.as_str()) else { continue };
        if unsettled(document, cable).is_none() {
            continue;
        }
        if key == AS_IS {
            document.rack_cables.update(id.as_str(), |c| c.as_is = Some(true));
            done += 1;
            continue;
        }
        let (a, b) = (cable.a_end.clone(), cable.b_end.clone());
        let Answer::Between(between) = ask(document, &a, &b, unit) else { continue };
        if let Some(way) = pick(&between, key) {
            settle(document, id, way, unit)?;
            done += 1;
        }
    }
    Ok(done)
}

/// The way with a key, or the first that works for any pair of the case.
pub fn pick<'a>(between: &'a Between, key: &str) -> Option<&'a Way> {
    let anywhere = |w: &&Way| !matches!(w.what, What::Port { .. });
    between.way(key).or_else(|| between.ways.iter().find(anywhere)).or(between.ways.first())
}

/// Joins many pairs with one answer for all that need one. The key is that of a [`Way`] or
/// [`AS_IS`]; `None` leaves pairs that need nothing in between as they are, and puts the
/// first way in for the rest. All of them, or none.
pub fn join_all(
    document: &mut Document,
    pairs: &[(PortRef, PortRef)],
    key: Option<&str>,
    colour: &str,
    unit: LengthUnit,
) -> Result<Joined, ConnectError> {
    let mut next = document.clone();
    let mut out = Joined::default();
    for (a, b) in pairs {
        let way = match ask(&next, a, b, unit) {
            Answer::Between(between) => match key {
                Some(AS_IS) => None,
                Some(key) => pick(&between, key).cloned(),
                None => pick(&between, "").filter(|_| between.case.is_needed()).cloned(),
            },
            _ => None,
        };
        let done = join_in(&mut next, a, b, way.as_ref(), colour, unit)?;
        out.cables.extend(done.cables);
        out.homeless |= done.homeless;
        out.converter = done.converter.or(out.converter);
    }
    *document = next;
    Ok(out)
}

/// The cases among some pairs of ports that somebody has to answer for, with how many
/// pairs each has and what can be done, as for the first of them.
pub fn questions(
    document: &Document,
    pairs: &[(PortRef, PortRef)],
    unit: LengthUnit,
) -> Vec<(Between, usize)> {
    let mut out: Vec<(Between, usize)> = Vec::new();
    for (a, b) in pairs {
        let Answer::Between(found) = fit::answer_ports(document, a, b) else { continue };
        if !found.case.is_needed() || remembered(document, found.case).is_some() {
            continue;
        }
        match out.iter_mut().find(|(b, _)| b.case == found.case) {
            Some((_, count)) => *count += 1,
            None => {
                if let Answer::Between(between) = ask(document, a, b, unit) {
                    out.push((between, 1));
                }
            }
        }
    }
    out
}

/// What the design says to do in a case without asking.
pub fn remembered(document: &Document, case: Case) -> Option<&str> {
    document.join_choices.get(case.key()).map(String::as_str)
}

/// What an answer that is remembered does, in words.
pub fn choice_words(key: &str) -> &'static str {
    match key {
        AS_IS => "Connect as it is",
        "copper-10g" => "Copper module, 10G",
        "copper-1g" => "Copper module, 1G",
        "converter" => "Converter",
        "dac" => "Direct-attach cable (DAC)",
        "aoc" => "Active optical cable (AOC)",
        "optics-multi" => "Multimode fibre and modules",
        "optics-single" => "Single-mode fibre and modules",
        "breakout" => "Breakout cable, 1 to 4",
        "adapter" => "QSFP to SFP adapter",
        "fan-out" => "Fan-out cord",
        "lead" => "Coax lead with both plugs",
        "other-port" | "other-port-far" => "Another port that fits",
        _ => "What a newer version chose",
    }
}

// ---- on the diagram ------------------------------------------------------

/// The ports a link names, where both are there.
pub fn link_ports(document: &Document, link: &Link) -> Option<(PortRef, PortRef)> {
    let end = |device: &Id, port: &Option<Id>, name: &Option<String>| {
        let own = document.devices.get(device.as_str())?;
        let known = port.as_ref().and_then(|p| own.interface(p.as_str()));
        let typed = || {
            let name = name.as_deref().map(str::trim).filter(|n| !n.is_empty())?;
            own.interfaces.iter().find(|p| p.name.trim().eq_ignore_ascii_case(name))
        };
        Some(PortRef { device_id: device.clone(), iface_id: known.or_else(typed)?.id.clone() })
    };
    Some((
        end(&link.source_id, &link.source_iface_id, &link.source_interface)?,
        end(&link.target_id, &link.target_iface_id, &link.target_interface)?,
    ))
}

/// The answer for the two ports a link names. `None` if it does not name both.
pub fn ask_link(document: &Document, link: &Link) -> Option<Answer> {
    let (a, b) = link_ports(document, link)?;
    Some(match fit::answer_ports(document, &a, &b) {
        Answer::Between(mut between) => {
            // On the diagram a port is free when no other link names it.
            let used: HashSet<PortRef> = document
                .links
                .iter()
                .filter(|l| l.id != link.id)
                .filter_map(|l| link_ports(document, l))
                .flat_map(|(a, b)| [a, b])
                .chain(used_ports(document))
                .collect();
            if between.case.is_needed() {
                let at = between.ways.iter().position(|w| matches!(w.what, What::Converter { .. }));
                let at = at.unwrap_or(between.ways.len());
                for (end, (near, far)) in [(&a, &b), (&b, &a)].into_iter().enumerate() {
                    if let Some(way) = other_port(document, end, near, far, &used) {
                        between.ways.insert(at, way);
                    }
                }
            }
            Answer::Between(between)
        }
        other => other,
    })
}

/// The links that are new or changed since `before` and take something in between.
fn links_to_ask<'a>(before: &'a Document, after: &'a Document) -> impl Iterator<Item = (&'a Link, Between)> {
    after.links.iter().filter_map(|link| {
        let same = before.links.get(link.id.as_str()) == Some(link)
            && before.devices.get(link.source_id.as_str()) == after.devices.get(link.source_id.as_str())
            && before.devices.get(link.target_id.as_str()) == after.devices.get(link.target_id.as_str());
        let between = fit::link_between(after, link).filter(|b| !same && b.case.is_needed())?;
        // What was so already is a finding, and no question for whoever adds other things.
        let known = before.links.get(link.id.as_str()).and_then(|old| fit::link_between(before, old));
        known.is_none().then_some((link, between))
    })
}

/// What has to be answered for the links and patch cables that a change of the whole design
/// brings, such as an import: each case once, with how many it is about.
pub fn link_questions(before: &Document, after: &Document) -> Vec<(Between, usize)> {
    let mut out: Vec<(Between, usize)> = Vec::new();
    for (link, found) in links_to_ask(before, after) {
        if remembered(after, found.case).is_some() {
            continue;
        }
        match out.iter_mut().find(|(b, _)| b.case == found.case) {
            Some((_, count)) => *count += 1,
            None => {
                if let Some(Answer::Between(between)) = ask_link(after, link) {
                    out.push((between, 1));
                }
            }
        }
    }
    let new = after.rack_cables.iter().filter(|c| !before.rack_cables.contains(c.id.as_str()));
    for cable in new.filter(|c| c.as_is != Some(true)) {
        let Some(found) = unsettled(after, cable) else { continue };
        if remembered(after, found.case).is_some() {
            continue;
        }
        match out.iter_mut().find(|(b, _)| b.case == found.case) {
            Some((_, count)) => *count += 1,
            None => {
                if let Answer::Between(between) =
                    ask(after, &cable.a_end, &cable.b_end, LengthUnit::default())
                {
                    out.push((between, 1));
                }
            }
        }
    }
    // Another port would have to be found for each of them, so it is no answer for many.
    for (between, _) in out.iter_mut().filter(|(_, count)| *count > 1) {
        between.ways.retain(|w| !matches!(w.what, What::Port { .. }));
    }
    out
}

/// Settles those links, each case with its answer: the key of a [`Way`] or [`AS_IS`]. One
/// that the design remembers goes by that. Returns how many were settled.
pub fn settle_new_links(before: &Document, document: &mut Document, answers: &[(Case, String)]) -> usize {
    let asked: Vec<(Id, Case)> =
        links_to_ask(before, document).map(|(link, b)| (link.id.clone(), b.case)).collect();
    let mut done = 0;
    for (id, case) in asked {
        let given = answers.iter().find(|(c, _)| *c == case).map(|(_, key)| key.clone());
        let Some(key) = given.or_else(|| remembered(document, case).map(str::to_owned)) else { continue };
        if key == AS_IS {
            done += usize::from(settle_link(document, &id, None).is_some());
            continue;
        }
        let Some(link) = document.links.get(id.as_str()) else { continue };
        let Some(Answer::Between(between)) = ask_link(document, link) else { continue };
        if let Some(way) = pick(&between, &key) {
            done += usize::from(settle_link(document, &id, Some(way)).is_some());
        }
    }
    done
}

/// [`settle_new_links`] for the patch cables. The cables in `plain` have no colour of their
/// own, and get that of their kind once it is settled.
pub fn settle_new_cables(
    before: &Document,
    document: &mut Document,
    answers: &[(Case, String)],
    plain: &[Id],
    colours: &Colours,
    unit: LengthUnit,
) -> usize {
    let new = document.rack_cables.iter().filter(|c| !before.rack_cables.contains(c.id.as_str()));
    let asked: Vec<(Id, Case)> = new
        .filter(|c| c.as_is != Some(true))
        .filter_map(|c| Some((c.id.clone(), unsettled(document, c)?.case)))
        .collect();
    let mut plain: HashSet<Id> = plain.iter().cloned().collect();
    let mut done = 0;
    for (id, case) in asked {
        let given = answers.iter().find(|(c, _)| *c == case).map(|(_, key)| key.clone());
        let Some(key) = given.or_else(|| remembered(document, case).map(str::to_owned)) else { continue };
        if key == AS_IS {
            document.rack_cables.update(id.as_str(), |c| c.as_is = Some(true));
            done += 1;
            continue;
        }
        let Some(cable) = document.rack_cables.get(id.as_str()) else { continue };
        // A module that went in for the cable before may have settled this one too.
        if unsettled(document, cable).is_none() {
            continue;
        }
        let (a, b) = (cable.a_end.clone(), cable.b_end.clone());
        let Answer::Between(between) = ask(document, &a, &b, unit) else { continue };
        // A port that has no room any more leaves the cable as it came, for the checks to name.
        let made = pick(&between, &key).and_then(|way| settle(document, &id, way, unit).ok());
        if let Some(made) = made {
            if plain.contains(&id) {
                plain.extend(made.cables);
            }
            done += 1;
        }
    }
    let plain: Vec<Id> = plain.into_iter().collect();
    colour_by_kind(document, &plain, colours);
    done
}

/// Does on the diagram what [`settle`] does in the racks. A converter stands between the
/// two devices, with a link to each. `None` marks the link as right as it is.
pub fn settle_link(document: &mut Document, link: &Id, way: Option<&Way>) -> Option<Joined> {
    let old = document.links.get(link.as_str())?.clone();
    let (a, b) = link_ports(document, &old)?;
    let Some(way) = way else {
        document.links.update(link.as_str(), |l| l.as_is = Some(true));
        return Some(Joined::default());
    };
    match &way.what {
        What::Cable { modules, .. } => {
            put_modules(document, [&a, &b], modules.map(|m| m.map(|m| m.key)));
            // For a cable whose plugs are the answer there is nothing to put in a port.
            let asks =
                matches!(fit::answer_ports(document, &a, &b), Answer::Between(b) if b.case.is_needed());
            document.links.update(link.as_str(), |l| l.as_is = asks.then_some(true));
            Some(Joined::default())
        }
        What::Port { end, port } => {
            let name = port_at(document, port)?.1.name.clone();
            document.links.update(link.as_str(), |l| {
                l.as_is = None;
                if *end == 0 {
                    (l.source_iface_id, l.source_interface) = (Some(port.iface_id.clone()), Some(name));
                } else {
                    (l.target_iface_id, l.target_interface) = (Some(port.iface_id.clone()), Some(name));
                }
            });
            Some(Joined::default())
        }
        What::Converter { ports, modules } => {
            put_modules(document, [&a, &b], modules.map(|m| m.map(|m| m.key)));
            let middle = {
                let centre = |id: &Id| document.devices.get(id.as_str()).map(|d| d.bounds().center());
                let (a, b) = (centre(&old.source_id)?, centre(&old.target_id)?);
                nexmap_model::Point { x: (a.x + b.x) / 2., y: (a.y + b.y) / 2. }
            };
            let (converter, sockets, homeless) = add_converter(document, &a, &b, ports).ok()?;
            document.devices.update(converter.as_str(), |d| {
                // In a rack or not, it is on the diagram, and that goes without saying.
                d.topology_role = None;
                d.layer_id = old.layer_id.clone();
                (d.x, d.y) = (middle.x - d.width / 2., middle.y - d.height / 2.);
            });
            let name = |document: &Document, at: &PortRef| port_at(document, at).map(|(_, p)| p.name.clone());
            let (near, far) = (name(document, &sockets[0]), name(document, &sockets[1]));
            let second = Link {
                id: Id::new(),
                source_id: converter.clone(),
                source_iface_id: Some(sockets[1].iface_id.clone()),
                source_interface: far,
                waypoints: None,
                ..old.clone()
            };
            document.links.update(link.as_str(), |l| {
                l.target_id = converter.clone();
                l.target_iface_id = Some(sockets[0].iface_id.clone());
                l.target_interface = near;
                (l.waypoints, l.as_is) = (None, None);
            });
            document.links.insert(second);
            Some(Joined { cables: Vec::new(), converter: Some(converter), homeless })
        }
    }
}

/// The side a port of a device faces, for a sentence such as "on the back".
pub fn side_words(device: &Device, port: &Interface) -> &'static str {
    if own_side(device, port) == Side::Rear { "on the back" } else { "on the front" }
}

/// What goes into the parts list for the modules and cables between ports: each with how
/// many there are. `covers` says whether a device belongs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SmallParts {
    pub modules: BTreeMap<String, usize>,
    /// By kind, and by length where one is known, in feet as files have it.
    pub cables: Vec<CableStock>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CableStock {
    /// "Power cord, C14 to C13".
    pub name: String,
    pub family: Family,
    pub length_ft: Option<f64>,
    pub count: usize,
    /// How many of them have their length from an estimate of NexMap.
    pub estimated: usize,
    /// A power cord that the plan counts on and nobody has drawn.
    pub planned: bool,
}

impl CableStock {
    /// "3 m", "about 3 m" when that is an estimate, or "3 m, 2 estimated".
    pub fn length_words(&self, unit: LengthUnit) -> Option<String> {
        let length = unit.text(self.length_ft?);
        Some(match self.estimated {
            0 => length,
            n if n == self.count => format!("about {length}"),
            n => format!("{length}, {n} estimated"),
        })
    }

    /// "Power cord, C14 to C13, planned, not drawn yet"
    pub fn words(&self) -> String {
        if self.planned { format!("{}, planned, not drawn yet", self.name) } else { self.name.clone() }
    }
}

/// Counts modules and cables. The legs of one breakout cable are one cable.
pub fn small_parts(document: &Document, covers: impl Fn(&Device) -> bool) -> SmallParts {
    let mut out = SmallParts::default();
    for device in document.devices.iter().filter(|d| covers(d)) {
        for module in device.interfaces.iter().filter_map(|p| p.module.as_deref()) {
            let name = fit::Module::find(module).map_or(module.trim(), |m| m.name);
            if !name.is_empty() {
                *out.modules.entry(name.to_owned()).or_default() += 1;
            }
        }
    }
    let mut legs: HashSet<&PortRef> = HashSet::new();
    let mut stock = Stock::new();
    for cable in document.rack_cables.iter() {
        let there = [&cable.a_end, &cable.b_end]
            .iter()
            .any(|end| document.devices.get(end.device_id.as_str()).is_some_and(&covers));
        let Some(facts) = facts(document, cable).filter(|_| there) else { continue };
        if facts.family() == Family::Breakout
            && let Some(trunk) = trunk(document, cable)
            && !legs.insert(trunk)
        {
            continue;
        }
        let length = cable.length_ft.filter(|l| l.is_finite() && *l > 0.).map(f64::to_bits);
        let (count, estimated) = stock.entry((facts.family(), name_in_list(&facts), length)).or_default();
        *count += 1;
        *estimated += usize::from(length.is_some() && cable.is_estimated() == Some(true));
    }
    out.cables = in_lines(stock, false);
    out
}

/// What a list of parts calls a cable. A cord is "Power cord, C14 to C13", or says that its plugs are
/// not known.
pub(crate) fn name_in_list(facts: &Facts) -> String {
    let words = facts.words_in_list();
    let is_untold = facts.family() == Family::Power && words == fit::cable::name(&CableKind::Power);
    if is_untold { format!("{words}, plugs not known") } else { words }
}

/// How many there are of each, and how many have an estimated length.
type Stock = BTreeMap<(Family, String, Option<u64>), (usize, usize)>;

fn in_lines(stock: Stock, planned: bool) -> Vec<CableStock> {
    type Of = (Family, String, Option<u64>);
    let line = |((family, name, length), (count, estimated)): (Of, (usize, usize))| CableStock {
        name,
        family,
        length_ft: length.map(f64::from_bits),
        count,
        estimated,
        planned,
    };
    stock.into_iter().map(line).collect()
}

/// A power cord that the plan counts on and nobody has drawn.
pub(crate) struct PlannedCord<'a> {
    pub device: &'a Device,
    /// Where it goes in, for a device that says what it is built of.
    pub inlet: Option<Id>,
    /// "Power cord, C14 to C13"
    pub name: String,
    pub length_ft: Option<f64>,
}

/// The power cords that gear in racks with strips needs and nobody has drawn: each as it would be
/// with its estimated length, so that it stays the same line once it is drawn. One for which no
/// outlet is free is needed too.
pub fn planned_cords(document: &Document, scope: Scope, unit: LengthUnit) -> Vec<CableStock> {
    let mut stock = Stock::new();
    for cord in each_planned_cord(document, scope, unit) {
        let (count, estimated) =
            stock.entry((Family::Power, cord.name, cord.length_ft.map(f64::to_bits))).or_default();
        *count += 1;
        *estimated += usize::from(cord.length_ft.is_some());
    }
    in_lines(stock, true)
}

pub(crate) fn each_planned_cord<'a>(
    document: &'a Document,
    scope: Scope,
    unit: LengthUnit,
) -> Vec<PlannedCord<'a>> {
    let (fleet, leads) = (Fleet::new(document), leads(document));
    let lengths = Lengths::new(&fleet, unit);
    let mut out = Vec::new();
    for rack in scope.racks(&fleet) {
        let power = RackPower::with_leads(rack, fleet.gear_in(rack.id.as_str()), &leads);
        if power.strips_and_switches().next().is_none() {
            continue;
        }
        // As in the list of cords: with only a transfer switch, nothing says where the others go.
        let is_told = |c: &&PowerCord| c.plug.is_some() || !power.strips.is_empty();
        for cord in power.cords.iter().chain(power.into_switches()).filter(|c| !c.drawn).filter(is_told) {
            let Some(device) = document.devices.get(cord.device.as_str()) else { continue };
            let inlet = cord.supply.as_ref().and_then(|supply| device.ports_of(supply).next());
            let ends = power.outlet_for(cord).and_then(|plug| {
                let from = PortRef { device_id: device.id.clone(), iface_id: inlet?.id.clone() };
                Some((from, PortRef { device_id: plug.strip.clone(), iface_id: plug.port.clone() }))
            });
            let length_ft = ends.as_ref().and_then(|(a, b)| lengths.between(a, b));
            let as_drawn = ends.and_then(|(a, b)| facts(document, &RackCable::new(a, b, "")));
            let name = as_drawn.filter(|f| f.family() == Family::Power).map(|f| name_in_list(&f));
            let name = name.unwrap_or_else(|| {
                let why = match power.has_strip(cord.feed) {
                    true => "no free outlet".to_owned(),
                    false => format!("no strip on feed {}", cord.feed),
                };
                format!("{}, plug and length not known: {why}", fit::cable::name(&CableKind::Power))
            });
            out.push(PlannedCord { device, inlet: inlet.map(|p| p.id.clone()), name, length_ft });
        }
    }
    out
}

/// Whether power goes in at a port, and not out.
pub(crate) fn is_inlet(document: &Document, at: &PortRef) -> bool {
    let is = |(device, port)| matches!(connector(device, port), Connector::Power(p) if p.flow == Some(fit::Flow::Inlet));
    port_at(document, at).is_some_and(is)
}

/// The end of a breakout cable that has the one large plug.
pub fn trunk<'a>(document: &Document, cable: &'a RackCable) -> Option<&'a PortRef> {
    [&cable.a_end, &cable.b_end]
        .into_iter()
        .find(|end| port_at(document, end).is_some_and(|(device, port)| legs_of(connector(device, port)) > 1))
}

/// The modules a person can choose for a port: key and name.
pub fn modules_for(device: &Device, port: &Interface) -> Vec<(&'static str, &'static str)> {
    fit::Module::for_port(device, port).into_iter().map(|m| (m.key, m.name)).collect()
}

/// Puts a module in a port or takes it out. Returns whether a cable in it now needs
/// something else.
pub fn set_module(document: &mut Document, at: &PortRef, module: Option<&str>) -> bool {
    document.devices.update(at.device_id.as_str(), |d| {
        if let Some(port) = d.interfaces.iter_mut().find(|p| p.id == at.iface_id) {
            port.module = module.map(str::to_owned);
        }
    });
    let on = |c: &&RackCable| c.a_end == *at || c.b_end == *at;
    document.rack_cables.iter().filter(on).any(|c| {
        c.as_is != Some(true)
            && (unsettled(document, c).is_some() || fit::check_ports(document, &c.a_end, &c.b_end).is_err())
    })
}

/// The part of a device a port is on, in words: "PSU 1", or nothing for a plain block.
pub fn part_words<'a>(device: &'a Device, port: &Interface) -> Option<&'a str> {
    let part = device.part(port.part_id.as_ref()?.as_str())?;
    (part.kind != PartKind::Ports).then(|| parts::title(part))
}

#[cfg(test)]
mod tests;
