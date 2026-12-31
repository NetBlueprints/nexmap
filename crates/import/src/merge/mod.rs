//! Command output merged into the open design, instead of a second copy of
//! every device.

pub(crate) mod devices;
mod links;

use std::collections::{HashMap, HashSet};

use nexmap_engine::{
    iface,
    ip::{canonical_ip, strip_prefix},
};
use nexmap_model::{Device, DeviceType, Document, Id, Interface, Link};

use crate::{
    ImportError,
    cli::{
        Command, NAMELESS,
        facts::{self, DeviceFacts},
        neighbours::{self, MAC_REMARK},
        same_host, short_name,
    },
    preview::{Plan, new_device},
    text::Notes,
};
use devices::{Landing, lay_out, plan_existing, plan_new, plan_vlans};
use links::{plan_links, plan_trunks};

/// One device that command output talks about.
#[derive(Clone, Debug)]
pub struct PastedDevice {
    /// Identifies it in [`Output::choose`].
    pub key: String,
    /// [`NAMELESS`] when the paste has no prompt or hostname.
    pub name: String,
    /// What it said about itself; `None` for one that others only mention.
    facts: Option<DeviceFacts>,
    /// The device as others see it. Its id is what `links` refer to.
    seen: Option<Device>,
}

/// Where a pasted device goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// It is added.
    New,
    /// It is this device of the design.
    Existing(Id),
    /// It is left out, and its links with it.
    LeaveOut,
}

/// How a pasted device was found in the design.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchedBy {
    Name,
    Serial,
    Address,
    /// The output has no name, so it is taken to be the selected device.
    Selection,
    /// The person chose.
    Choice,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub target: Target,
    pub by: Option<MatchedBy>,
    /// Devices it could be. More than one, or one that several pasted devices
    /// could be, means the person has to say.
    pub candidates: Vec<Id>,
}

impl Match {
    fn new_device() -> Self {
        Self { target: Target::New, by: None, candidates: Vec::new() }
    }

    fn unclear(candidates: Vec<Id>) -> Self {
        Self { target: Target::LeaveOut, by: None, candidates }
    }

    /// Whether the person has to say which device this is.
    pub fn is_unclear(&self) -> bool {
        self.target == Target::LeaveOut && self.by.is_none()
    }
}

/// Command output that has been read. Change the choices, then call
/// [`Preview::refresh`](crate::Preview::refresh).
#[derive(Clone, Debug)]
pub struct Output {
    devices: Vec<PastedDevice>,
    links: Vec<Link>,
    commands: Vec<Command>,
    notes: Notes,
    left_out: Notes,
    skipped: usize,
    choices: HashMap<String, Target>,
    /// The device selected on the canvas. Output without a name is most likely
    /// from the device the person is looking at.
    pub selected: Option<Id>,
}

/// The commands whose output is near the start of `text`.
pub(crate) fn detect(text: &str) -> Vec<Command> {
    let facts = facts::read(crate::text::clip(text, 1_000_000));
    let mut commands = neighbours::detect(&facts.rest);
    commands.extend(facts.commands());
    commands
}

pub(crate) fn read(text: &str) -> Result<Output, ImportError> {
    let facts = facts::read(text);
    let mut commands = neighbours::detect(&facts.rest);
    let has_neighbours = !commands.is_empty();
    commands.extend(facts.commands());
    if commands.is_empty() {
        return Err(ImportError::NoCommandOutput);
    }
    let mut notes = facts.notes;
    let (mut left_out, mut skipped) = (Notes::default(), 0);
    let mut links = Vec::new();
    let mut seen = Vec::new();
    if has_neighbours {
        let local = match facts.devices.as_slice() {
            [only] => only.display_name(),
            _ => NAMELESS,
        };
        let found = neighbours::read(&facts.rest, local);
        for note in found.notes.into_lines() {
            notes.add(note);
        }
        (left_out, skipped) = (found.left_out, found.skipped);
        links = found.links;
        seen = found.devices;
    } else if facts.devices.iter().any(|d| d.name.is_empty()) {
        notes.add(
            "The output does not say which device it came from. Choose it, or paste with the prompt line, such as \"core-sw1#show vlan brief\".",
        );
    }

    let mut devices: Vec<PastedDevice> = facts
        .devices
        .into_iter()
        .enumerate()
        .map(|(i, facts)| PastedDevice {
            key: format!("said|{i}|{}", facts.display_name().to_lowercase()),
            name: facts.display_name().to_owned(),
            facts: Some(facts),
            seen: None,
        })
        .collect();
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, device) in devices.iter().enumerate() {
        by_name.entry(short_name(&device.name).to_lowercase()).or_default().push(i);
    }
    for device in seen {
        let same = by_name.get(&short_name(&device.name).to_lowercase());
        let same =
            same.into_iter().flatten().copied().find(|&i| {
                devices.get(i).is_some_and(|d| d.seen.is_none() && same_host(&d.name, &device.name))
            });
        match same.and_then(|i| devices.get_mut(i)) {
            Some(speaker) => speaker.seen = Some(device),
            None => devices.push(PastedDevice {
                key: format!("seen|{}", device.name.to_lowercase()),
                name: device.name.clone(),
                facts: None,
                seen: Some(device),
            }),
        }
    }
    place_by_mac(&mut devices, &mut links);
    if devices.is_empty() {
        notes.add("No devices were found in that text.");
    }
    Ok(Output { devices, links, commands, notes, left_out, skipped, choices: HashMap::new(), selected: None })
}

/// An ARP table says which host has a hardware address, and a switch's MAC table
/// says which port heard it. Together they move a host from "seen on Vlan10" to
/// the port it hangs off, when that port heard nothing else. The link is still a
/// guess: an unmanaged switch may sit between them.
fn place_by_mac(devices: &mut [PastedDevice], links: &mut [Link]) {
    let mut heard: HashMap<&str, Vec<(usize, &str)>> = HashMap::new();
    for (i, device) in devices.iter().enumerate() {
        for port in device.facts.iter().flat_map(|f| &f.ports) {
            if let Some(mac) = &port.mac
                && port.mac_count == 1
                && !port.trunk
                && !port.member
                && !iface::is_virtual(&port.name)
            {
                heard.entry(mac).or_default().push((i, &port.name));
            }
        }
    }
    if heard.is_empty() {
        return;
    }
    let mut guessed: HashMap<&Id, usize> = HashMap::new();
    for (i, link) in links.iter().enumerate().filter(|(_, l)| l.inferred == Some(true)) {
        guessed.entry(&link.source_id).or_insert(i);
        guessed.entry(&link.target_id).or_insert(i);
    }
    let mut moves = Vec::new();
    for host in devices.iter().filter(|d| d.facts.is_none()) {
        let Some(seen) = &host.seen else { continue };
        let notes = seen.notes.as_deref().unwrap_or_default().lines();
        let macs = notes.filter_map(|line| line.strip_prefix(MAC_REMARK)?.get(..17));
        let homes: Vec<_> = macs.flat_map(|mac| heard.get(mac).into_iter().flatten()).collect();
        if let ([(switch, port)], Some(&link)) = (homes.as_slice(), guessed.get(&seen.id)) {
            moves.push((link, *switch, (*port).to_owned(), seen.id.clone()));
        }
    }
    for (link, switch, port, host) in moves {
        let (Some(link), Some(switch)) = (links.get_mut(link), devices.get_mut(switch)) else { continue };
        // The switch may not have been in any neighbour table yet.
        let seen = switch.seen.get_or_insert_with(|| new_device(DeviceType::Generic, switch.name.clone()));
        let key = iface::key(&port);
        let port = match seen.interfaces.iter().find(|p| iface::key(&p.name) == key) {
            Some(port) => port.clone(),
            None => {
                let port = Interface::new(port);
                seen.interfaces.push(port.clone());
                port
            }
        };
        *link = Link {
            source_iface_id: Some(port.id),
            source_interface: Some(port.name),
            inferred: Some(true),
            ..Link::new(seen.id.clone(), host, Id::from(""))
        };
    }
}

// Matching.

/// The bare address in one spelling, or the text as it is.
pub(crate) fn host_of(ip: &str) -> Option<String> {
    let ip = ip.trim();
    (!ip.is_empty()).then(|| canonical_ip(ip).unwrap_or_else(|| strip_prefix(ip).to_lowercase()))
}

#[derive(Default)]
struct DesignIndex<'a> {
    name: HashMap<String, Vec<&'a Device>>,
    short_name: HashMap<String, Vec<&'a Device>>,
    serial: HashMap<String, Vec<&'a Device>>,
    address: HashMap<String, Vec<&'a Device>>,
}

impl<'a> DesignIndex<'a> {
    fn new(document: &'a Document) -> Self {
        let mut index = Self::default();
        for device in document.devices.iter() {
            let name = device.name.trim().to_lowercase();
            if !name.is_empty() {
                index.short_name.entry(short_name(&name).to_owned()).or_default().push(device);
                index.name.entry(name).or_default().push(device);
            }
            if let Some(serial) = device.serial.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                index.serial.entry(serial.to_lowercase()).or_default().push(device);
            }
            let ports = device.interfaces.iter().filter_map(|p| p.ip.as_deref());
            let addresses: HashSet<String> =
                device.management_ip.as_deref().into_iter().chain(ports).filter_map(host_of).collect();
            for address in addresses {
                index.address.entry(address).or_default().push(device);
            }
        }
        index
    }

    fn find(&self, pasted: &PastedDevice) -> Match {
        let found = |devices: &[&Device], by: MatchedBy| match devices {
            [] => None,
            [one] => Some(Match {
                target: Target::Existing(one.id.clone()),
                by: Some(by),
                candidates: vec![one.id.clone()],
            }),
            many => Some(Match::unclear(many.iter().map(|d| d.id.clone()).collect())),
        };
        fn get<'b, 'a>(map: &'b HashMap<String, Vec<&'a Device>>, key: &str) -> &'b [&'a Device] {
            map.get(key).map_or(&[], Vec::as_slice)
        }
        let name = pasted.name.trim().to_lowercase();
        if pasted.name != NAMELESS {
            let near: Vec<&Device> = get(&self.short_name, short_name(&name))
                .iter()
                .copied()
                .filter(|d| same_host(&d.name, &name))
                .collect();
            let named =
                found(get(&self.name, &name), MatchedBy::Name).or_else(|| found(&near, MatchedBy::Name));
            if let Some(named) = named {
                return named;
            }
        }
        // Only a clear answer counts from here: a shared address is a clue, not an
        // identity.
        let serial = pasted.facts.as_ref().and_then(|f| f.serial.as_ref()).map(|s| s.value.to_lowercase());
        let address = pasted.seen.as_ref().and_then(|d| host_of(d.management_ip.as_deref()?));
        let clues = [(serial, &self.serial, MatchedBy::Serial), (address, &self.address, MatchedBy::Address)];
        clues
            .into_iter()
            .filter_map(|(key, map, by)| found(get(map, &key?), by))
            .find(|m| !m.is_unclear())
            .unwrap_or_else(Match::new_device)
    }
}

impl Output {
    pub fn devices(&self) -> &[PastedDevice] {
        &self.devices
    }

    /// The commands whose output was recognised.
    pub fn commands(&self) -> &[Command] {
        &self.commands
    }

    /// Says which device of the design a pasted one is. Two pasted devices cannot
    /// be the same one, so the latest choice wins.
    pub fn choose(&mut self, key: &str, target: Target) {
        if matches!(target, Target::Existing(_)) {
            for (other, chosen) in &mut self.choices {
                if other != key && *chosen == target {
                    *chosen = Target::LeaveOut;
                }
            }
        }
        self.choices.insert(key.to_owned(), target);
    }

    /// Which device of the design each pasted one is, in the order of
    /// [`devices`](Self::devices).
    pub fn matches(&self, document: &Document) -> Vec<Match> {
        let index = DesignIndex::new(document);
        let mut matches: Vec<Match> = self.devices.iter().map(|d| index.find(d)).collect();

        // `sw1.site-a.example` and `sw1.site-b.example` both look like the design's
        // "sw1". They are two devices, and folding both in would mix them up. Ask.
        let mut claims: HashMap<Id, Vec<usize>> = HashMap::new();
        for (i, found) in matches.iter().enumerate() {
            if let Target::Existing(id) = &found.target {
                claims.entry(id.clone()).or_default().push(i);
            }
        }
        for (id, claimants) in claims.into_iter().filter(|(_, c)| c.len() > 1) {
            for i in claimants {
                matches[i] = Match::unclear(vec![id.clone()]);
            }
        }

        let nameless: Vec<usize> = (0..self.devices.len())
            .filter(|&i| self.devices[i].name == NAMELESS && self.devices[i].facts.is_some())
            .collect();
        if let (Some(id), [only]) = (&self.selected, nameless.as_slice())
            && matches[*only].target == Target::New
            && document.devices.contains(id.as_str())
        {
            matches[*only] = Match {
                target: Target::Existing(id.clone()),
                by: Some(MatchedBy::Selection),
                candidates: vec![id.clone()],
            };
        }

        for (device, found) in self.devices.iter().zip(&mut matches) {
            if let Some(target) = self.choices.get(&device.key) {
                found.target = target.clone();
                found.by = Some(MatchedBy::Choice);
            } else if self.choices.values().any(|t| matches!(t, Target::Existing(_)) && *t == found.target) {
                found.target = Target::LeaveOut;
            }
        }
        matches
    }

    pub(crate) fn plan(&self, document: &Document) -> Plan {
        let (notes, left_out) = (self.notes.clone(), self.left_out.clone());
        let mut plan = Plan { notes, left_out, skipped: self.skipped, ..Plan::default() };
        let matches = self.matches(document);
        let mut landings: HashMap<&Id, Landing> = HashMap::new();
        let mut taken: HashSet<&Id> = HashSet::new();
        let mut used = Vec::new();
        let mut said = Vec::new();
        for (pasted, found) in self.devices.iter().zip(&matches) {
            let landing = match &found.target {
                Target::LeaveOut => {
                    if found.is_unclear() {
                        plan.left_out.add(format!(
                            "\"{}\" could be more than one device, so it is left out until you choose.",
                            pasted.name
                        ));
                    }
                    continue;
                }
                Target::Existing(id) => match document.devices.get(id.as_str()) {
                    // One pasted device per device of the design, whatever was chosen.
                    Some(_) if !taken.insert(id) => continue,
                    Some(existing) => {
                        let ends = document.rack_cables.iter().flat_map(|c| [&c.a_end, &c.b_end]);
                        let is_cabled = ends.into_iter().any(|end| end.device_id == *id);
                        plan_existing(pasted, existing, is_cabled, &mut plan.changes)
                    }
                    None => plan_new(pasted, &mut plan.changes),
                },
                Target::New => plan_new(pasted, &mut plan.changes),
            };
            used.push(pasted);
            if let Some(facts) = pasted.facts.as_ref().filter(|_| !landing.trunks.is_empty()) {
                said.push((landing.id.clone(), landing.name.clone(), facts));
            }
            if let Some(seen) = &pasted.seen {
                landings.insert(&seen.id, landing);
            }
        }
        lay_out(&mut plan.changes);
        plan_vlans(&used, document, &mut plan.changes);
        plan_links(&self.links, &mut landings, document, &mut plan.changes);
        plan_trunks(&said, document, &mut plan);
        plan
    }
}
