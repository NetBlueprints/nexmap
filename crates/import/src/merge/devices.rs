//! What a paste adds to or changes about devices, their ports and the VLANs.

use std::collections::{BTreeMap, HashMap, HashSet};

use nexmap_engine::{
    fit::{Module, said},
    iface, port_order,
};
use nexmap_model::{Device, DeviceType, Document, Face, Id, Interface, Vlan};

use super::{PastedDevice, host_of};
use crate::{
    cli::{Command, NAMELESS, facts::DeviceFacts, same_host},
    kinds::guess_type,
    preview::{
        Change, DeviceValue, Edit, Group, PortValues, describe_device, grid_in_row, grid_rows, new_device,
    },
    text::{same_text, starts_like},
};

// Comparing values. `None` means that nothing would change.

fn compare_ip(old: Option<&str>, new: &str) -> Option<Group> {
    let old = old.map(str::trim).filter(|t| !t.is_empty());
    match old {
        None => Some(Group::New),
        Some(old) if host_of(old) != host_of(new) => Some(Group::Conflict),
        Some(old) if !new.contains('/') || same_text(old, new) => None,
        Some(old) if old.contains('/') => Some(Group::Conflict),
        Some(_) => Some(Group::Changed),
    }
}

/// `vague` says whether an old value only says less than the new one.
fn compare_text(old: Option<&str>, new: &str, vague: impl Fn(&str) -> bool) -> Option<Group> {
    match old.map(str::trim).filter(|t| !t.is_empty()) {
        None => Some(Group::New),
        Some(old) if same_text(old, new) => None,
        Some(old) if vague(old) => Some(Group::Changed),
        Some(_) => Some(Group::Conflict),
    }
}

pub(super) const NEIGHBOUR_OUTPUT: &str = "neighbour output";

/// A pasted port, without what is not worth storing.
struct PastedPort {
    key: String,
    name: String,
    values: PortValues,
    source: Option<String>,
}

fn pasted_ports(facts: Option<&DeviceFacts>, management_ip: Option<&str>) -> Vec<PastedPort> {
    let management = management_ip.and_then(host_of);
    let mut ports = Vec::new();
    for port in facts.iter().flat_map(|f| &f.ports) {
        // The management address is on the device already, and twice would read as
        // two devices sharing it.
        let ip = port.ip.as_ref().filter(|ip| host_of(&ip.value) != management);
        // A VLAN interface or loopback is only worth a port for its address.
        if iface::is_virtual(&port.name) && ip.is_none() {
            continue;
        }
        let mut sources = Vec::new();
        let commands = [
            port.vlan.as_ref().map(|f| f.source),
            port.tagged.as_ref().map(|f| f.source),
            port.speed.as_ref().map(|f| f.source),
            port.ip.as_ref().map(|f| f.source),
            port.description.as_ref().map(|f| f.source),
            port.media.as_ref().map(|f| f.source),
        ];
        for command in commands.into_iter().flatten() {
            if !sources.contains(&command.typed()) {
                sources.push(command.typed());
            }
        }
        ports.push(PastedPort {
            key: port.key.clone(),
            name: port.name.clone(),
            values: PortValues {
                vlan: port.vlan.as_ref().map(|f| f.value),
                tagged: port.tagged.as_ref().map(|f| f.value.clone()),
                speed: port.speed.as_ref().map(|f| f.value.clone()),
                ip: ip.map(|f| f.value.clone()),
                notes: port.description.as_ref().map(|f| f.value.clone()),
                kind: port.media.as_ref().and_then(|f| f.value.kind.clone()),
                module: port.media.as_ref().and_then(|f| f.value.module).map(str::to_owned),
                side: None,
            },
            source: (!sources.is_empty()).then(|| sources.join(", ")),
        });
    }
    ports
}

/// The address to reach a device on: the one others report, its management port's,
/// or its only one.
fn management_ip(pasted: &PastedDevice) -> Option<(String, &'static str)> {
    if let Some(ip) = pasted.seen.as_ref().and_then(|d| d.management_ip.clone()) {
        return Some((ip, NEIGHBOUR_OUTPUT));
    }
    let with_ip: Vec<_> =
        pasted.facts.iter().flat_map(|f| &f.ports).filter_map(|p| Some((p, p.ip.as_ref()?))).collect();
    let best = with_ip.iter().find(|(p, _)| iface::is_management(&p.name));
    let (_, ip) = best.or(if with_ip.len() == 1 { with_ip.first() } else { None })?;
    Some((ip.value.clone(), ip.source.typed()))
}

fn device_type(pasted: &PastedDevice, model: Option<&str>) -> DeviceType {
    let seen = pasted.seen.as_ref().map(|d| d.device_type.clone()).filter(|k| *k != DeviceType::Generic);
    match seen.unwrap_or_else(|| guess_type(&pasted.name, model.unwrap_or_default())) {
        // It has ports in VLANs, so whatever it is called, it switches.
        DeviceType::Generic
            if pasted.facts.as_ref().is_some_and(|f| {
                let switching = [Command::InterfaceStatus, Command::Vlans, Command::MacTable];
                f.commands.iter().any(|c| switching.contains(c))
            }) =>
        {
            DeviceType::Switch
        }
        kind => kind,
    }
}

fn sources(facts: &DeviceFacts) -> String {
    facts.commands.iter().map(|c| c.typed()).collect::<Vec<_>>().join(", ")
}

/// "10, 20, 30"
fn numbers(all: &[u16]) -> String {
    all.iter().map(u16::to_string).collect::<Vec<_>>().join(", ")
}

/// The name of a module that is recorded by its key.
fn module_name(text: &str) -> &str {
    Module::find(text).map_or(text, |m| m.name)
}

pub(crate) fn describe_values(values: &PortValues) -> String {
    let parts = [
        values.vlan.map(|v| format!("VLAN {v}")),
        values.tagged.as_deref().map(|all| format!("tagged {}", numbers(all))),
        values.speed.clone(),
        values.ip.clone(),
        values.kind.clone(),
        values.module.as_deref().map(|m| module_name(m).to_owned()),
        values.side.as_ref().map(|s| if *s == Face::Rear { "rear" } else { "front" }.to_owned()),
        values.notes.as_ref().map(|n| format!("“{n}”")),
    ];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// Where the ports and links of a pasted device end up.
pub(super) struct Landing {
    pub id: Id,
    pub name: String,
    /// The change that adds the device, when it is new.
    pub needs: Option<String>,
    pub ports: HashMap<String, (Id, String)>,
    /// Ports that exist, or will with the device, without help from a link.
    pub known: HashSet<String>,
    pub trunks: HashSet<String>,
}

fn trunks(pasted: &PastedDevice) -> HashSet<String> {
    let ports = pasted.facts.iter().flat_map(|f| &f.ports);
    ports.filter(|p| p.trunk).map(|p| p.key.clone()).collect()
}

pub(super) fn plan_new(pasted: &PastedDevice, changes: &mut Vec<Change>) -> Landing {
    let facts = pasted.facts.as_ref();
    let mut device = pasted.seen.clone().unwrap_or_else(|| new_device(DeviceType::Generic, String::new()));
    device.id = Id::new();
    device.name.clone_from(&pasted.name);
    if let Some((ip, _)) = management_ip(pasted) {
        device.management_ip.get_or_insert(ip);
    }
    if let Some(facts) = facts {
        device.vendor = device.vendor.or(facts.vendor.clone());
        device.model = facts.model.as_ref().map(|m| m.value.clone()).or(device.model);
        device.serial = facts.serial.as_ref().map(|s| s.value.clone());
    }
    if device.device_type == DeviceType::Generic {
        device.device_type = device_type(pasted, device.model.as_deref());
    }
    let mut places: HashMap<String, usize> = HashMap::new();
    for (i, port) in device.interfaces.iter_mut().enumerate() {
        port.id = Id::new();
        places.insert(iface::key(&port.name), i);
    }
    for port in pasted_ports(facts, device.management_ip.as_deref()) {
        let place = *places.entry(port.key).or_insert_with(|| {
            device.interfaces.push(Interface::new(port.name));
            device.interfaces.len() - 1
        });
        if let Some(have) = device.interfaces.get_mut(place) {
            port.values.replace(have);
        }
    }
    // The neighbours name a few ports, in any order, and what it says itself comes after them.
    let told: HashMap<&str, usize> =
        facts.iter().flat_map(|f| &f.ports).enumerate().map(|(i, p)| (p.key.as_str(), i)).collect();
    device.interfaces.sort_by_key(|p| told.get(iface::key(&p.name).as_str()).copied().unwrap_or(usize::MAX));
    let names: Vec<&str> = device.interfaces.iter().map(|p| p.name.as_str()).collect();
    let order = port_order::in_order(&names, 0);
    device.interfaces = order.into_iter().map(|i| device.interfaces[i].clone()).collect();
    let ports: HashMap<String, (Id, String)> =
        device.interfaces.iter().map(|p| (iface::key(&p.name), (p.id.clone(), p.name.clone()))).collect();
    let landing = Landing {
        id: device.id.clone(),
        name: device.name.clone(),
        needs: Some(format!("{}|new", pasted.key)),
        known: ports.keys().cloned().collect(),
        ports,
        trunks: trunks(pasted),
    };
    changes.push(Change {
        section: device.name.clone(),
        label: "New device".into(),
        to: describe_device(&device),
        source: facts.map(sources),
        ..Change::device(format!("{}|new", pasted.key), device)
    });
    landing
}

/// Collects what a paste changes about one device of the design.
struct Differences<'a> {
    pasted: &'a PastedDevice,
    device: &'a Device,
    changes: &'a mut Vec<Change>,
}

impl Differences<'_> {
    /// Adds a change to this device, unless nothing would change. `change` needs
    /// only its key, label, values and edit.
    fn add(&mut self, group: Option<Group>, change: Change) {
        let Some(group) = group else { return };
        self.changes.push(Change {
            id: format!("{}|{}", self.pasted.key, change.id),
            group,
            on: group != Group::Conflict,
            section: self.name().to_owned(),
            from: change.from.filter(|_| group != Group::New),
            ..change
        });
    }

    fn name(&self) -> &str {
        if self.device.name.is_empty() { &self.pasted.name } else { &self.device.name }
    }

    fn field(
        &mut self,
        group: Option<Group>,
        label: &str,
        from: Option<&str>,
        to: &str,
        source: Option<String>,
        value: DeviceValue,
    ) {
        let edit = Edit::SetDevice { id: self.device.id.clone(), value };
        self.add(group, difference(label, label, from, to, source, edit));
    }
}

/// A change for [`Differences::add`] to finish.
fn difference(
    key: &str,
    label: &str,
    from: Option<&str>,
    to: &str,
    source: Option<String>,
    edit: Edit,
) -> Change {
    Change {
        from: from.map(ToOwned::to_owned),
        source,
        ..Change::new(key.to_owned(), Group::New, "", label, to.to_owned(), edit)
    }
}

pub(super) fn plan_existing(
    pasted: &PastedDevice,
    device: &Device,
    is_cabled: bool,
    changes: &mut Vec<Change>,
) -> Landing {
    let facts = pasted.facts.as_ref();
    let seen = pasted.seen.as_ref();
    let said = facts.map_or_else(|| NEIGHBOUR_OUTPUT.to_owned(), sources);
    let mut out = Differences { pasted, device, changes };

    // A host known only by its address has no name of its own to offer.
    let is_address =
        seen.and_then(|d| d.management_ip.as_deref()).is_some_and(|ip| host_of(ip) == host_of(&pasted.name));
    if pasted.name != NAMELESS && !same_host(&pasted.name, &device.name) && !is_address {
        let group =
            compare_text(Some(&device.name), &pasted.name, |old| same_text(old, device.device_type.label()));
        let value = DeviceValue::Name(pasted.name.clone());
        out.field(group, "Name", Some(&device.name), &pasted.name, Some(said.clone()), value);
    }

    let model = facts
        .and_then(|f| f.model.as_ref())
        .map(|m| (m.value.as_str(), m.source.typed()))
        .or_else(|| Some((seen?.model.as_deref()?, NEIGHBOUR_OUTPUT)));
    let kind = device_type(pasted, model.map(|(m, _)| m));
    if device.device_type == DeviceType::Generic && kind != DeviceType::Generic {
        let (from, to) = (device.device_type.label(), kind.label().to_owned());
        out.field(Some(Group::Changed), "Type", Some(from), &to, None, DeviceValue::Type(kind));
    }
    if let Some(vendor) = facts.and_then(|f| f.vendor.as_deref()).or(seen.and_then(|d| d.vendor.as_deref())) {
        let old = device.vendor.as_deref();
        // "Cisco Systems" and "Cisco" are one maker.
        let same = old.is_some_and(|old| old.to_lowercase().contains(&vendor.to_lowercase()));
        let group = compare_text(old, vendor, |_| false).filter(|_| !same);
        out.field(group, "Vendor", old, vendor, Some(said.clone()), DeviceValue::Vendor(vendor.to_owned()));
    }
    if let Some((model, source)) = model {
        let old = device.model.as_deref();
        let group = compare_text(old, model, |old| starts_like(model, old));
        out.field(group, "Model", old, model, Some(source.into()), DeviceValue::Model(model.to_owned()));
    }
    if let Some(serial) = facts.and_then(|f| f.serial.as_ref()) {
        let old = device.serial.as_deref();
        let group = compare_text(old, &serial.value, |_| false);
        let value = DeviceValue::Serial(serial.value.clone());
        out.field(group, "Serial", old, &serial.value, Some(serial.source.typed().into()), value);
    }

    // Which address counts as "management" is the person's call. A pasted one fills
    // a blank or adds a prefix; only a neighbour's own report is worth a conflict.
    let management = management_ip(pasted);
    if let Some((ip, source)) = &management {
        let old = device.management_ip.as_deref();
        let has_old = old.and_then(host_of).is_some_and(|old| {
            let mut own = facts.iter().flat_map(|f| &f.ports).filter_map(|p| p.ip.as_ref());
            own.any(|ip| host_of(&ip.value).as_ref() == Some(&old))
        });
        let reported = seen.is_some_and(|d| d.management_ip.is_some());
        let group = compare_ip(old, ip).filter(|g| *g != Group::Conflict || (reported && !has_old));
        out.field(
            group,
            "Management IP",
            old,
            ip,
            Some((*source).into()),
            DeviceValue::ManagementIp(ip.clone()),
        );
    }

    // Front ports win: the rear twin on a patch panel has the same name.
    let mut have: HashMap<String, &Interface> = HashMap::new();
    for port in &device.interfaces {
        let key = iface::key(&port.name);
        let is_rear = |p: &Interface| p.side == Some(Face::Rear);
        if !key.is_empty() && have.get(&key).is_none_or(|old| is_rear(old) && !is_rear(port)) {
            have.insert(key, port);
        }
    }
    let mut ports: HashMap<String, (Id, String)> =
        have.iter().map(|(key, port)| (key.clone(), (port.id.clone(), port.name.clone()))).collect();
    let known = ports.keys().cloned().collect();
    let address = device.management_ip.as_deref().or(management.as_ref().map(|(ip, _)| ip.as_str()));
    let mut added: Vec<String> = Vec::new();
    for port in pasted_ports(facts, address) {
        let key = format!("port|{}", port.key);
        let Some(old) = have.get(&port.key) else {
            let mut new = Interface::new(port.name.clone());
            let about = describe_values(&port.values);
            port.values.replace(&mut new);
            ports.insert(port.key, (new.id.clone(), new.name.clone()));
            added.push(new.name.clone());
            let to = if about.is_empty() { "New port".to_owned() } else { about };
            let edit = Edit::AddPort { device: device.id.clone(), port: Box::new(new) };
            out.add(Some(Group::New), difference(&key, &port.name, None, &to, port.source, edit));
            continue;
        };
        plan_port(&mut out, &key, old, port);
    }
    // Up to 0.8.0 a paste could put them in the wrong holes. A cable knows its port and stays in
    // it, but it is drawn somewhere else then, so nobody is taken by surprise.
    let front = device.interfaces.iter().filter(|p| p.side != Some(Face::Rear)).map(|p| p.name.as_str());
    let front: Vec<&str> = front.collect();
    let all: Vec<&str> = front.iter().copied().chain(added.iter().map(String::as_str)).collect();
    let now: Vec<&str> = port_order::in_order(&all, front.len()).into_iter().map(|i| all[i]).collect();
    if !pasted_ports(facts, address).is_empty() && port_order::is_mixed_up(&now) {
        let sorted = port_order::in_order(&now, 0).into_iter().map(|i| now[i]);
        let first =
            |names: &mut dyn Iterator<Item = &str>| names.take(4).collect::<Vec<_>>().join(", ") + ", …";
        let (from, to) = (first(&mut now.iter().copied()), first(&mut sorted.into_iter()));
        let edit = Edit::OrderPorts { device: device.id.clone() };
        let about = "Every cable and link stays in its port. The picture of the device changes, and lengths that NexMap estimated are estimated anew.";
        let change = Change {
            about: Some(about.into()),
            ..difference("order", "Order of the ports", Some(&from), &to, None, edit)
        };
        let is_safe = !is_cabled && !added.is_empty();
        out.add(Some(if is_safe { Group::Changed } else { Group::Conflict }), change);
    }
    let name = if device.name.is_empty() { &pasted.name } else { &device.name };
    Landing { id: device.id.clone(), name: name.clone(), needs: None, ports, known, trunks: trunks(pasted) }
}

fn plan_port(out: &mut Differences<'_>, key: &str, old: &Interface, new: PastedPort) {
    for (group, change) in port_changes(&out.device.id, key, old, &new.values, new.source.as_ref()) {
        out.add(Some(group), change);
    }
}

/// What new values change about a port. Blanks are filled in one change; each value that
/// differs is a change of its own.
pub(crate) fn port_changes(
    device: &Id,
    key: &str,
    old: &Interface,
    values: &PortValues,
    source: Option<&String>,
) -> Vec<(Group, Change)> {
    let mut out = Vec::new();
    let source = source.cloned();
    let blank = PortValues::default;
    let mut fill = blank();
    let mut weigh = |group: Option<Group>, field: &str, from: Option<&str>, to: &str, values: PortValues| {
        if group == Some(Group::New) {
            fill = std::mem::take(&mut fill).or(values);
            return;
        }
        let Some(group) = group else { return };
        let edit = Edit::SetPort { device: device.clone(), port: old.id.clone(), values };
        let label = format!("{} {field}", old.name);
        out.push((group, difference(&format!("{key}|{field}"), &label, from, to, source.clone(), edit)));
    };
    if let Some(vlan) = values.vlan {
        let (have, vlan_text) = (old.vlan.map(|v| v.to_string()), vlan.to_string());
        let group = compare_text(have.as_deref(), &vlan_text, |_| false);
        weigh(group, "VLAN", have.as_deref(), &vlan_text, PortValues { vlan: Some(vlan), ..blank() });
    }
    if let Some(tagged) = &values.tagged {
        let have = (!old.tagged_vlans.is_empty()).then(|| numbers(&old.tagged_vlans));
        let group = compare_text(have.as_deref(), &numbers(tagged), |_| false);
        let set = PortValues { tagged: Some(tagged.clone()), ..blank() };
        weigh(group, "tagged VLANs", have.as_deref(), &numbers(tagged), set);
    }
    if let Some(speed) = &values.speed {
        let have = old.speed.as_deref();
        let plain = have.map(|s| iface::normalize_speed(s).unwrap_or_else(|| s.to_owned()));
        let group = compare_text(plain.as_deref(), speed, |_| false);
        weigh(group, "speed", have, speed, PortValues { speed: Some(speed.clone()), ..blank() });
    }
    if let Some(ip) = &values.ip {
        let have = old.ip.as_deref();
        weigh(compare_ip(have, ip), "IP", have, ip, PortValues { ip: Some(ip.clone()), ..blank() });
    }
    if let Some(notes) = &values.notes {
        let have = old.notes.as_deref();
        // A description that was cut short says less than the one already there.
        let says_less = have.is_some_and(|have| starts_like(have.trim(), notes));
        let group = compare_text(have, notes, |have| starts_like(notes, have)).filter(|_| !says_less);
        weigh(group, "notes", have, notes, PortValues { notes: Some(notes.clone()), ..blank() });
    }
    if let Some(kind) = &values.kind {
        let have = old.kind.as_deref();
        // "SFP" is said of every size, and one connector has several names.
        let same = have.is_some_and(|have| said(have).is_some_and(|s| s.kind.as_ref() == Some(kind)));
        let vague = |have: &str| have.eq_ignore_ascii_case("SFP") && kind.starts_with("SFP");
        let group = compare_text(have, kind, vague).filter(|_| !same);
        weigh(group, "connector", have, kind, PortValues { kind: Some(kind.clone()), ..blank() });
    }
    if let Some(module) = &values.module {
        let have = old.module.as_deref().map(module_name);
        let name = module_name(module);
        let group = compare_text(have, name, |_| false);
        weigh(group, "module", have, name, PortValues { module: Some(module.clone()), ..blank() });
    }
    if let Some(side) = &values.side {
        let word = |side: &Face| if *side == Face::Rear { "rear" } else { "front" };
        // A port without a side is on the front.
        let have = old.side.as_ref().map_or("front", word);
        let group = compare_text(Some(have), word(side), |_| old.side.is_none());
        weigh(group, "side", Some(have), word(side), PortValues { side: Some(side.clone()), ..blank() });
    }
    if fill != blank() {
        let to = describe_values(&fill);
        let edit = Edit::SetPort { device: device.clone(), port: old.id.clone(), values: fill };
        out.push((Group::New, difference(key, &old.name, None, &to, source, edit)));
    }
    out
}

/// Closes the gaps left by devices that are already in the design, keeping the
/// rows: devices that spoke, their neighbours, then ARP hosts.
pub(super) fn lay_out(changes: &mut [Change]) {
    let mut added: Vec<&mut Device> = changes
        .iter_mut()
        .flat_map(|c| &mut c.edits)
        .filter_map(|e| if let Edit::AddDevice(device) = e { Some(&mut **device) } else { None })
        .collect();
    let mut rows: Vec<f64> = added.iter().map(|d| d.y).collect();
    rows.sort_by(f64::total_cmp);
    rows.dedup();
    let mut top = 0;
    let mut moved = Vec::new();
    for y in rows {
        let row: Vec<usize> = (0..added.len()).filter(|&i| added[i].y == y).collect();
        moved.extend(row.iter().enumerate().map(|(place, &i)| (i, grid_in_row(top, place))));
        top += grid_rows(row.len());
    }
    for (i, (x, y)) in moved {
        (added[i].x, added[i].y) = (x, y);
    }
}

/// Names that only repeat the number: "VLAN0010", "Vlan 10", or nothing.
fn is_plain_vlan_name(name: &str, number: i64) -> bool {
    let name = name.trim().to_lowercase();
    if name.is_empty() {
        return true;
    }
    let digits = name.strip_prefix("vlan").map(|rest| rest.trim_start_matches([' ', '-', '_']));
    digits.is_some_and(|d| d.parse() == Ok(number))
}

pub(super) fn plan_vlans(used: &[&PastedDevice], document: &Document, changes: &mut Vec<Change>) {
    let mut named: BTreeMap<i64, (&str, &str)> = BTreeMap::new();
    for device in used {
        for (number, name) in device.facts.iter().flat_map(|f| &f.vlans) {
            let number = i64::from(*number);
            let better = named.get(&number).is_none_or(|(have, _)| {
                is_plain_vlan_name(have, number) && !is_plain_vlan_name(name, number)
            });
            if better {
                named.insert(number, (name, &device.name));
            }
        }
    }
    let existing: HashMap<i64, &Vlan> = document.vlans.iter().map(|v| (v.vlan_id, v)).collect();
    for (number, (name, device)) in named {
        let plain = is_plain_vlan_name(name, number);
        let id = format!("vlan|{number}");
        let change = match existing.get(&number) {
            None => {
                let vlan = Vlan::new(number, if plain { format!("VLAN {number}") } else { name.to_owned() });
                let to = vlan.name.clone();
                Change::new(id, Group::New, "VLANs", format!("VLAN {number}"), to, Edit::AddVlan(vlan))
            }
            Some(_) if plain => continue,
            Some(have) => {
                let Some(group) = compare_text(Some(&have.name), name, |old| is_plain_vlan_name(old, number))
                    // A blank name is only a placeholder too.
                    .map(|g| if g == Group::New { Group::Changed } else { g })
                else {
                    continue;
                };
                let edit = Edit::RenameVlan { id: have.id.clone(), name: name.to_owned() };
                Change {
                    from: Some(have.name.clone()),
                    ..Change::new(id, group, "VLANs", format!("VLAN {number} name"), name.to_owned(), edit)
                }
            }
        };
        changes.push(Change { source: Some(device.to_owned()), ..change });
    }
}
