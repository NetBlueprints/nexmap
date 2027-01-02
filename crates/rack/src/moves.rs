//! What goes along when the end of a cable goes to another port of a switch: the VLANs of the port,
//! its note, and the power it gives. Whatever hangs on the cable was fine where it was, so the other
//! end keeps what it needs, and nothing that got lost on the way is forgotten.

use std::collections::BTreeSet;

use nexmap_engine::{
    LengthUnit,
    fit::{Connector, between::speed_words, connector, gbps},
};
use nexmap_model::{Device, DeviceType, Document, Id, Interface, PortRef};

use crate::{
    cabling::{ConnectError, Plug, check_ends, set_end},
    gear::{Side, has_word, passes_through},
    trace::Wiring,
};

/// The VLANs of a port: the one it is in, and those that go through it with their tags. That is a
/// computer behind a phone, or the networks of an access point.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Setting {
    pub untagged: Option<u16>,
    pub tagged: Vec<u16>,
}

impl Setting {
    pub fn of(port: &Interface) -> Self {
        let untagged = port.vlan.filter(|v| *v != 0);
        let tagged: BTreeSet<u16> =
            port.tagged_vlans.iter().copied().filter(|v| *v != 0 && Some(*v) != untagged).collect();
        Self { untagged, tagged: tagged.into_iter().collect() }
    }

    fn put(&self, port: &mut Interface) {
        (port.vlan, port.tagged_vlans) = (self.untagged, self.tagged.clone());
    }

    pub fn is_known(&self) -> bool {
        self.untagged.is_some() || !self.tagged.is_empty()
    }

    /// Whether a port that is set like this is right for what needs `need`. More tagged VLANs than
    /// it needs do no harm. `None` where the port does not say enough.
    pub fn serves(&self, need: &Self) -> Option<bool> {
        if !need.is_known() {
            return Some(true);
        }
        if !self.is_known() {
            return None;
        }
        let differs = matches!((self.untagged, need.untagged), (Some(a), Some(b)) if a != b);
        if differs || need.tagged.iter().any(|v| !self.tagged.contains(v)) {
            return Some(false);
        }
        (self.untagged.is_some() || need.untagged.is_none()).then_some(true)
    }

    /// "VLAN 10 Staff, with VLAN 20 Voice tagged"
    pub fn words(&self, document: &Document) -> String {
        let name = |v: &u16| match document.vlans.iter().find(|l| l.vlan_id == i64::from(*v)) {
            Some(vlan) if !is_plain(&vlan.name, *v) => {
                format!("{v} {}", crate::suggestions::short(&vlan.name))
            }
            _ => v.to_string(),
        };
        let tagged = || match self.tagged.as_slice() {
            [one] => format!("VLAN {}", name(one)),
            many if many.len() <= 4 => {
                let names: Vec<_> = many.iter().map(name).collect();
                let (last, rest) = names.split_last().expect("two or more");
                format!("VLANs {} and {last}", rest.join(", "))
            }
            many => {
                let first: Vec<_> = many[..3].iter().map(u16::to_string).collect();
                format!("VLANs {} and {} more", first.join(", "), many.len() - 3)
            }
        };
        match (&self.untagged, self.tagged.is_empty()) {
            (Some(v), true) => format!("VLAN {}", name(v)),
            (Some(v), false) => format!("VLAN {}, with {} tagged", name(v), tagged()),
            (None, false) => format!("{}, tagged", tagged()),
            (None, true) => "a VLAN that is not known".into(),
        }
    }

    /// For a button: "VLAN 20", or "the VLANs" where there are several.
    pub fn short_words(&self) -> String {
        match (self.untagged, self.tagged.as_slice()) {
            (Some(v), []) => format!("VLAN {v}"),
            _ => "the VLANs".into(),
        }
    }
}

/// Whether the name of a VLAN says no more than its number.
fn is_plain(name: &str, number: u16) -> bool {
    let digits = name.trim().to_ascii_lowercase();
    let digits = digits.trim_start_matches("vlan").trim_start_matches([' ', '-', '_', '0']);
    digits.is_empty() || digits == number.to_string()
}

/// Gear whose ports are set to VLANs, for others to be plugged into.
fn is_set_up(device: &Device) -> bool {
    use DeviceType::*;
    matches!(device.device_type, Switch | Router | Firewall | SdwanEdge | CellularRouter | Modem)
}

/// Whether a port gives power over the cable, as far as the words with it say so.
pub(crate) fn gives_power(device: &Device, port: &Interface) -> Option<bool> {
    let says = |text: &str| {
        let lower = text.to_lowercase();
        let tokens = word_spans(&lower);
        let words: Vec<&str> = tokens.iter().map(|(_, _, w)| *w).collect();
        let poe_len = |i: usize| -> usize {
            match words.get(i..) {
                Some(["poe" | "upoe", ..]) => 1,
                Some(["power", "over", "ethernet", ..]) => 3,
                Some(["802", "3af" | "3at" | "3bt", ..]) => 2,
                Some(["802", "3", "af" | "at" | "bt", ..]) => 3,
                _ => 0,
            }
        };
        let mut any = false;
        let mut denied = false;
        for i in 0..words.len() {
            let len = poe_len(i);
            if len == 0 {
                continue;
            }
            any = true;
            denied |= i > 0 && ["no", "non", "without"].contains(&words[i - 1])
                || clause_denies(&lower, &tokens[i + len..], tokens[i + len - 1].1);
        }
        any.then_some(!denied)
    };
    let kind = port.kind.as_deref().unwrap_or_default().trim();
    if let Some(said) = says(kind) {
        return Some(said);
    }
    match connector(device, port) {
        Connector::Rj45 => {}
        Connector::Network { .. } | Connector::Unknown => return None,
        _ => return Some(false),
    }
    // Where some ports of a switch say it, one that is only called RJ45 has none, whatever its model
    // is called.
    let mut others = device.interfaces.iter().filter_map(|p| says(p.kind.as_deref()?));
    if !kind.is_empty() && others.any(|gives| gives) {
        return Some(false);
    }
    device.model.as_deref().and_then(says)
}

/// Byte spans `(start, end, word)` of alphanumeric runs in `text`.
fn word_spans(text: &str) -> Vec<(usize, usize, &str)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices() {
        match (start, c.is_alphanumeric()) {
            (None, true) => start = Some(i),
            (Some(s), false) => {
                out.push((s, i, &text[s..i]));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push((s, text.len(), &text[s..]));
    }
    out
}

/// Whether the rest of the same PoE clause clearly denies PoE ("off", "0W", "not supported",
/// "PoE: no, copper"), while leaving denials of other features ("PoE+, no LLDP", "no 10G") alone.
fn clause_denies(lower: &str, rest: &[(usize, usize, &str)], mut prev_end: usize) -> bool {
    for (k, &(start, end, word)) in rest.iter().enumerate() {
        let gap = &lower[prev_end..start];
        if gap.contains([',', ';', '/']) {
            break;
        }
        prev_end = end;
        if matches!(
            word,
            "off"
                | "none"
                | "disabled"
                | "disable"
                | "false"
                | "inactive"
                | "unavailable"
                | "unsupported"
                | "absent"
                | "less"
        ) {
            return true;
        }
        if word == "n"
            && let Some(&(ns, _, "a")) = rest.get(k + 1)
            && lower[end..ns].trim() == "/"
        {
            return true;
        }
        if word == "not" {
            let next = rest.get(k + 1).filter(|(ns, ..)| !lower[end..*ns].contains([',', ';', '/']));
            if next.is_none_or(|(_, _, w)| {
                matches!(
                    *w,
                    "supported"
                        | "available"
                        | "enabled"
                        | "active"
                        | "present"
                        | "capable"
                        | "included"
                        | "provided"
                        | "offered"
                        | "powered"
                        | "poe"
                )
            }) {
                return true;
            }
        }
        if word == "0w"
            || word == "0"
                && rest.get(k + 1).is_none_or(|(_, _, w)| matches!(*w, "w" | "watt" | "watts" | "0w"))
        {
            return true;
        }
        if word == "no" {
            let same_clause_next =
                rest.get(k + 1).filter(|(ns, ..)| !lower[end..*ns].contains([',', ';', '/', '(', ')']));
            if same_clause_next
                .is_none_or(|(_, _, w)| matches!(*w, "poe" | "power" | "longer" | "support" | "output"))
            {
                return true;
            }
        }
    }
    false
}

/// Whether a thing usually lives on the power of its network cable: by what it is, or where only a
/// note tells, by the word people use for it.
pub(crate) fn lives_on_the_cable(document: &Document, thing: Option<&Device>, note: Option<&str>) -> bool {
    use DeviceType::*;
    let Some(device) = thing else {
        let words = ["ap", "wap", "cam", "camera", "cctv", "phone", "voip", "intercom"];
        return note.is_some_and(|note| words.iter().any(|word| has_word(note, word)));
    };
    let kind = &device.device_type;
    let is_in_cord = |at: &PortRef| {
        let port = (at.device_id == device.id).then(|| device.interface(at.iface_id.as_str())).flatten();
        port.is_some_and(|port| connector(device, port).is_power())
    };
    matches!(kind, AccessPoint | Camera | IpPhone | DoorController | Intercom | Doorbell)
        && !document.rack_cables.iter().any(|c| is_in_cord(&c.a_end) || is_in_cord(&c.b_end))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    /// Nothing to say about it.
    Same,
    Lost,
    NotKnown,
}

/// Where the note of the old port is now.
#[derive(Clone, Debug, PartialEq)]
pub enum NoteWent {
    None,
    Along(String),
    /// The new port has one of its own, so each is where it was.
    Stayed {
        own: String,
        there: String,
    },
}

/// What became of one end of a cable that went to another port.
#[derive(Clone, Debug, PartialEq)]
pub struct Went {
    pub cable: Id,
    pub plug: Plug,
    pub from: PortRef,
    pub to: PortRef,
    /// What hangs on the cable, as people here call it: "Phone 3".
    pub thing: String,
    pub needs: Setting,
    /// How the new port is set.
    pub gives: Setting,
    pub note: NoteWent,
    pub power: Power,
    /// How fast it was, and is now, where that is less.
    pub slower: Option<(String, String)>,
    speed_not_known: bool,
    /// Whether the length was estimated, and so was estimated again.
    pub estimated: bool,
}

impl Went {
    /// Whether it lost its VLAN on the way, so that somebody has to say what is meant.
    pub fn is_question(&self) -> bool {
        self.gives.serves(&self.needs) == Some(false)
    }

    /// "Phone 3 is in VLAN 20 Voice. SW-FRONT port Gi1/0/3 is in VLAN 10 Staff."
    pub fn words(&self, document: &Document) -> String {
        let lacks = if !self.needs.tagged.is_empty() && self.gives.tagged.is_empty() {
            ", with none tagged"
        } else {
            ""
        };
        format!(
            "{} is in {}. {} is in {}{lacks}.",
            self.thing,
            self.needs.words(document),
            port_words(document, &self.to),
            self.gives.words(document),
        )
    }

    /// What a warning says besides the VLAN.
    pub fn warnings(&self) -> Vec<String> {
        let power = (self.power == Power::Lost).then(|| {
            format!(
                "The new port gives no power (PoE). If {} gets its power from there, it goes off.",
                self.thing
            )
        });
        let slower = self.slower.as_ref();
        let slower = slower.map(|(was, now)| format!("The new port is slower: {now} instead of {was}."));
        power.into_iter().chain(slower).collect()
    }

    /// What the new port does not say, for "Not known: …". Empty where there is nothing.
    pub fn not_known(&self) -> String {
        let vlan = self.gives.serves(&self.needs).is_none().then_some("its VLAN");
        let speed = self.speed_not_known.then_some("its speed");
        let power = (self.power == Power::NotKnown).then_some("whether it gives power (PoE)");
        let all: Vec<&str> = [vlan, speed, power].into_iter().flatten().collect();
        match all.split_last() {
            None => String::new(),
            Some((last, [])) => (*last).into(),
            Some((last, rest)) => format!("{}, and {last}", rest.join(", ")),
        }
    }

    /// What taking the VLANs along writes over: "VLAN 10 Staff and the note "Till 1"".
    pub fn replaces(&self, document: &Document) -> String {
        let vlans = self.gives.words(document);
        match &self.note {
            NoteWent::Stayed { there, .. } => format!("{vlans} and the note \"{there}\""),
            _ => vlans,
        }
    }

    /// Sets the new port as the old one was, with the note.
    pub fn bring(&self, document: &mut Document) {
        if let NoteWent::Stayed { own, .. } = &self.note {
            change(document, &self.from, |p| drop(p.notes.take_if(|n| n.trim() == own)));
            change(document, &self.to, |p| p.notes = Some(own.clone()));
        }
        take_along(document, &self.cable, self.plug);
    }
}

/// "SW-FRONT port Gi1/0/3"
fn port_words(document: &Document, at: &PortRef) -> String {
    match port_at(document, at) {
        Some((device, port)) => format!("{} port {}", device.name, port.name),
        None => "A port that is gone".into(),
    }
}

fn port_at<'a>(document: &'a Document, at: &PortRef) -> Option<(&'a Device, &'a Interface)> {
    let device = document.devices.get(at.device_id.as_str())?;
    Some((device, device.interface(at.iface_id.as_str())?))
}

fn change(document: &mut Document, at: &PortRef, change: impl FnOnce(&mut Interface)) {
    document.devices.update(at.device_id.as_str(), |d| {
        d.interfaces.iter_mut().find(|p| p.id == at.iface_id).map(change);
    });
}

fn note_of(document: &Document, at: &PortRef) -> Option<String> {
    let note = port_at(document, at)?.1.notes.as_deref()?.trim();
    (!note.is_empty()).then(|| note.to_owned())
}

/// The device at the far end of a cable, through a panel where there is one.
fn thing_at<'a>(document: &'a Document, wiring: &Wiring, far: &PortRef) -> Option<&'a Device> {
    let device = document.devices.get(far.device_id.as_str())?;
    if !passes_through(&device.device_type) {
        return Some(device);
    }
    let behind = wiring.whole(far).0?;
    document.devices.get(behind.far_end()?.device_id.as_str())
}

/// What to call that which hangs on a port of a switch: the device, or else the note of the port.
/// Anywhere else it is the port at the other end.
fn called(document: &Document, near: &PortRef, far: &PortRef) -> String {
    let is_switch = document.devices.get(near.device_id.as_str()).is_some_and(is_set_up);
    let thing = thing_at(document, &Wiring::around(document, far), far).filter(|_| is_switch);
    match (thing, note_of(document, near).filter(|_| is_switch)) {
        (Some(device), _) => device.name.clone(),
        (None, Some(note)) => first_line(&note),
        (None, None) => port_words(document, far),
    }
}

/// What the cable in a port goes to, by the name people here have for it.
pub fn thing_on(document: &Document, at: &PortRef) -> Option<String> {
    let (cable, plug) = in_port(document, at)?;
    Some(called(document, at, plug.of(document.rack_cables.get(cable.as_str())?).1))
}

fn first_line(note: &str) -> String {
    crate::suggestions::short(note.lines().next().unwrap_or_default())
}

/// Puts ends of cables in other ports, all of them at once, so that two can change places and three
/// can go round. Nothing changes unless all can. The note of a port goes with the cable, and the
/// other end remembers the VLANs where the new port does not have them.
pub fn move_all(
    document: &mut Document,
    moves: &[(Id, Plug, PortRef)],
    unit: LengthUnit,
) -> Result<Vec<Went>, ConnectError> {
    // Out come all of them, and in goes one after the other.
    let mut bare = document.clone();
    for (id, ..) in moves {
        bare.rack_cables.remove(id.as_str()).ok_or(ConnectError::NoPort)?;
    }
    for (id, plug, to) in moves {
        let mut cable = document.rack_cables.get(id.as_str()).ok_or(ConnectError::NoPort)?.clone();
        let far = plug.of(&cable).1.clone();
        match check_ends(&bare, to, &far, None) {
            // The far port may be gone, which is no reason to leave this end where it is.
            Err(ConnectError::NoPort) if port_at(&bare, to).is_some() => {}
            other => other?,
        }
        *plug.end_mut(&mut cable) = to.clone();
        bare.rack_cables.insert(cable);
    }

    let mut all = Vec::new();
    for (id, plug, to) in moves {
        let cable = document.rack_cables.get(id.as_str()).ok_or(ConnectError::NoPort)?;
        let (from, far) = plug.of(cable);
        all.push(look_ahead(document, id, *plug, [from, far, to]));
    }
    carry_notes(document, &mut all);
    for went in &mut all {
        went.estimated = set_end(document, went.cable.as_str(), went.plug, went.to.clone(), unit);
        if went.gives.serves(&went.needs) != Some(true) {
            let cable = document.rack_cables.get(went.cable.as_str());
            let far = cable.map(|c| went.plug.of(c).1.clone());
            far.into_iter().for_each(|far| change(document, &far, |p| went.needs.put(p)));
        }
    }
    Ok(all)
}

/// What a move is about to do, read before anything changes.
fn look_ahead(document: &Document, cable: &Id, plug: Plug, [from, far, to]: [&PortRef; 3]) -> Went {
    let mut went = Went {
        cable: cable.clone(),
        plug,
        from: from.clone(),
        to: to.clone(),
        thing: String::new(),
        needs: Setting::default(),
        gives: Setting::default(),
        note: NoteWent::None,
        power: Power::Same,
        slower: None,
        speed_not_known: false,
        estimated: false,
    };
    let (old, new) = (port_at(document, from), port_at(document, to));
    // Only a port of a switch says what others get there. An outlet in a panel is no such thing.
    let (Some((old_gear, old)), Some((new_gear, new))) = (old, new) else { return went };
    if !is_set_up(old_gear) || !is_set_up(new_gear) || from == to {
        return went;
    }
    let note = note_of(document, from);
    let thing = thing_at(document, &Wiring::around(document, far), far);
    went.thing = called(document, from, far);
    went.needs = needs_of(document, from, far);
    went.gives = Setting::of(new);
    if let Some(own) = note {
        went.note = NoteWent::Along(own);
    }

    let is_fed = |thing| lives_on_the_cable(document, thing, note_of(document, from).as_deref());
    went.power = match (gives_power(old_gear, old), gives_power(new_gear, new)) {
        (Some(false), _) | (_, Some(true)) => Power::Same,
        // Nobody has said what hangs there, and it did get power.
        (Some(true), Some(false)) if thing.is_none() || is_fed(thing) => Power::Lost,
        (None, Some(false)) if is_fed(thing) => Power::Lost,
        (_, None) if is_fed(thing) => Power::NotKnown,
        _ => Power::Same,
    };
    // A thing that is no faster itself loses nothing.
    let own = port_at(document, far).and_then(|(device, port)| gbps(device, port));
    match (gbps(old_gear, old), gbps(new_gear, new)) {
        (Some(was), Some(now)) if now < own.map_or(was, |own| was.min(own)) => {
            went.slower = Some((speed_words(was), speed_words(now)));
        }
        (Some(_), None) => went.speed_not_known = true,
        _ => {}
    }
    went
}

/// Moves the notes with their cables. One whose new port keeps a note of its own stays, which can
/// be in the way of the next.
fn carry_notes(document: &mut Document, all: &mut [Went]) {
    for went in all.iter() {
        if matches!(went.note, NoteWent::Along(_)) {
            change(document, &went.from, |p| p.notes = None);
        }
    }
    loop {
        let blocked = all.iter().enumerate().find_map(|(i, went)| match &went.note {
            NoteWent::Along(own) => Some((i, own.clone(), note_of(document, &went.to)?)),
            _ => None,
        });
        let Some((i, own, there)) = blocked else { break };
        let went = &mut all[i];
        change(document, &went.from, |p| p.notes = Some(own.clone()));
        went.note = NoteWent::Stayed { own, there };
    }
    for went in all.iter() {
        if let NoteWent::Along(own) = &went.note {
            change(document, &went.to, |p| p.notes = Some(own.clone()));
        }
    }
}

/// The two moves that let a cable change places with the one in its way.
pub fn swap(
    document: &Document,
    cable: &str,
    plug: Plug,
    to: &PortRef,
) -> Result<Vec<(Id, Plug, PortRef)>, ConnectError> {
    let own = document.rack_cables.get(cable).ok_or(ConnectError::NoPort)?;
    let (other, end) = in_port(document, to).filter(|(id, _)| *id != own.id).ok_or(ConnectError::NoPort)?;
    let moves = vec![(own.id.clone(), plug, to.clone()), (other, end, plug.of(own).0.clone())];
    move_all(&mut document.clone(), &moves, LengthUnit::default())?;
    Ok(moves)
}

/// The cable in a port, and which of its ends that is.
pub fn in_port(document: &Document, at: &PortRef) -> Option<(Id, Plug)> {
    let cable = document.rack_cables.iter().find(|c| c.a_end == *at || c.b_end == *at)?;
    Some((cable.id.clone(), if cable.a_end == *at { Plug::A } else { Plug::B }))
}

/// A free port that an end of a cable can go to.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub port: PortRef,
    pub name: String,
    pub gives: Setting,
    /// Whether it has the VLANs that are needed. `None` where it does not say.
    pub fits: Option<bool>,
}

/// Every free port of the same device for an end of a cable, those with its VLANs first and then the
/// nearest.
pub fn places(document: &Document, cable: &str, plug: Plug) -> Vec<Place> {
    let Some(own) = document.rack_cables.get(cable) else { return Vec::new() };
    let (from, far) = plug.of(own);
    let Some((device, port)) = port_at(document, from) else { return Vec::new() };
    let needs = if is_set_up(device) { needs_of(document, from, far) } else { Setting::default() };
    let side = |p: &Interface| Side::of(p.side.as_ref());
    let used = crate::cabling::used_ports(document);
    let mut found = Vec::new();
    let here = device.interfaces.iter().position(|p| p.id == port.id).unwrap_or(0);
    for (i, p) in device.interfaces.iter().enumerate() {
        let at = PortRef { device_id: device.id.clone(), iface_id: p.id.clone() };
        if used.contains(&at)
            || side(p) != side(port)
            || check_ends(document, &at, far, Some(&own.id)).is_err()
        {
            continue;
        }
        let gives = Setting::of(p);
        let fits = gives.serves(&needs);
        let rank = match fits {
            Some(true) => 0,
            None => 1,
            Some(false) => 2,
        };
        found.push(((rank, i.abs_diff(here)), Place { port: at, name: p.name.clone(), gives, fits }));
    }
    found.sort_by_key(|(order, _)| *order);
    found.into_iter().map(|(_, place)| place).collect()
}

/// What hangs on a port of a switch needs: what the other end says. If that names no tagged VLANs
/// and the port has some, nobody knows that they are not needed.
fn needs_of(document: &Document, port: &PortRef, far: &PortRef) -> Setting {
    let of = |at| port_at(document, at).map(|(_, p)| Setting::of(p)).unwrap_or_default();
    let (gave, said) = (of(port), of(far));
    if said.tagged.is_empty() && gave.serves(&said) == Some(true) { gave } else { said }
}

/// A cable whose other end needs VLANs that its port of the switch does not have.
#[derive(Clone, Debug, PartialEq)]
pub struct Odd {
    pub cable: Id,
    /// The end at the switch, which can be set right. `None` between two switches, or two of
    /// anything else: nobody can tell which of them is right.
    pub plug: Option<Plug>,
    pub words: String,
}

pub fn odd(document: &Document, wiring: &Wiring, cable: &nexmap_model::RackCable) -> Option<Odd> {
    let ends = [&cable.a_end, &cable.b_end];
    let [a, b] = ends.map(|end| wiring.port(end));
    let (a, b) = (a?, b?);
    let (x, y) = (Setting::of(a.1), Setting::of(b.1));
    if !x.is_known() || !y.is_known() {
        return None;
    }
    let own = |plug, words| Some(Odd { cable: cable.id.clone(), plug, words });
    let (near, far, plug, needs, gives) = match (is_set_up(a.0), is_set_up(b.0)) {
        (true, false) => (ends[0], ends[1], Plug::A, y, x),
        (false, true) => (ends[1], ends[0], Plug::B, x, y),
        (both, _) => {
            let differs = matches!((x.untagged, y.untagged), (Some(a), Some(b)) if a != b);
            let tagged = both && !x.tagged.is_empty() && !y.tagged.is_empty() && x.tagged != y.tagged;
            let (from, to) = (port_words(document, ends[0]), port_words(document, ends[1]));
            let (x, y) = (x.words(document), y.words(document));
            let what = if differs { "untagged traffic changes VLAN" } else { "some of them stop there" };
            return (differs || tagged)
                .then(|| own(None, format!("{from} is on {x} and {to} is on {y}, so {what}.")))
                .flatten();
        }
    };
    if gives.serves(&needs) != Some(false) {
        return None;
    }
    let thing = match thing_at(document, wiring, far) {
        Some(device) => device.name.clone(),
        None => format!("What is at {}", port_words(document, far)),
    };
    let note = with_note(document, near);
    let (needs, gives) = (needs.words(document), gives.words(document));
    own(Some(plug), format!("{thing} needs {needs}. {}{note} is in {gives}.", port_words(document, near)))
}

/// ", with the note "Till 1","
fn with_note(document: &Document, port: &PortRef) -> String {
    note_of(document, port)
        .map_or(String::new(), |note| format!(", with the note \"{}\",", first_line(&note)))
}

/// A cable whose other end needs a VLAN, in a port of a switch that names none while others of the
/// same switch do. Where none of them does, nobody writes that down here.
pub fn unsaid(document: &Document, wiring: &Wiring, cable: &nexmap_model::RackCable) -> Option<Odd> {
    let ends = [&cable.a_end, &cable.b_end];
    let [a, b] = ends.map(|end| wiring.port(end));
    let (a, b) = (a?, b?);
    let (near, far, plug) = match (is_set_up(a.0), is_set_up(b.0)) {
        (true, false) => (a, b, Plug::A),
        (false, true) => (b, a, Plug::B),
        _ => return None,
    };
    let (needs, gives) = (Setting::of(far.1), Setting::of(near.1));
    if !needs.is_known() || gives.is_known() || !near.0.interfaces.iter().any(|p| Setting::of(p).is_known()) {
        return None;
    }
    let (near_end, far_end) = plug.of(cable);
    let thing = match thing_at(document, wiring, far_end) {
        Some(device) => device.name.clone(),
        None => format!("What is at {}", port_words(document, far_end)),
    };
    let (port, note) = (port_words(document, near_end), with_note(document, near_end));
    let words = format!("{thing} needs {}. {port}{note} names no VLAN.", needs.words(document));
    Some(Odd { cable: cable.id.clone(), plug: Some(plug), words })
}

/// Every cable whose two ends are set to VLANs that do not go together.
pub fn odds(document: &Document) -> Vec<Odd> {
    let wiring = Wiring::new(document);
    document.rack_cables.iter().filter_map(|c| odd(document, &wiring, c)).collect()
}

/// Every cable of which one end can be set to the VLANs that the other needs.
pub fn open(document: &Document) -> Vec<Odd> {
    let wiring = Wiring::new(document);
    let one = |c| odd(document, &wiring, c).or_else(|| unsaid(document, &wiring, c));
    document.rack_cables.iter().filter_map(one).collect()
}

/// Sets this end's port as the other end needs it.
pub fn take_along(document: &mut Document, cable: &Id, plug: Plug) -> bool {
    copy_setting(document, cable, plug, true)
}

/// The other way round: what hangs on the cable is in the VLANs of its new port from now on.
pub fn accept(document: &mut Document, cable: &Id, plug: Plug) -> bool {
    copy_setting(document, cable, plug, false)
}

fn copy_setting(document: &mut Document, cable: &Id, plug: Plug, to_this_end: bool) -> bool {
    let Some(own) = document.rack_cables.get(cable.as_str()) else { return false };
    let (near, far) = plug.of(own);
    let (from, to) = if to_this_end { (far, near) } else { (near, far) };
    let (Some((_, port)), to) = (port_at(document, from), to.clone()) else { return false };
    let setting = Setting::of(port);
    let is_new = port_at(document, &to).is_some_and(|(_, p)| Setting::of(p) != setting);
    if is_new {
        change(document, &to, |p| setting.put(p));
    }
    is_new
}

#[cfg(test)]
mod tests;
