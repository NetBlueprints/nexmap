//! Working out what a text changes in a design, and making the change.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    hash::Hash,
};

use nexmap_engine::topology::is_parked;
use nexmap_model::*;
use serde_json::{Map, Value};

use super::{
    Attributes, DeviceLine, LinkLine, Parsed, SubnetLine, VlanLine, find,
    write::{device_fields, handles, link_fields},
};
use crate::{
    diff::FieldChange,
    layout::{LayoutNode, layout_positions},
    text::plural,
};

/// One thing that stays, with new values.
#[derive(Clone, Debug, PartialEq)]
pub struct Update<T> {
    pub after: T,
    /// What differs, for the preview.
    pub changes: Vec<FieldChange>,
}

/// What goes with a removed device: things text cannot say or bring back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceLoss {
    pub id: Id,
    /// Its name, with the handle when that differs.
    pub name: String,
    pub ports: usize,
    /// Such as "MDF U12".
    pub rack: Option<String>,
    pub cables: usize,
    pub links: usize,
}

/// What a text changes. A preview; [`apply`] makes the change.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NexTextPlan {
    pub update_devices: Vec<Update<Device>>,
    pub add_devices: Vec<Device>,
    pub remove_devices: Vec<DeviceLoss>,
    pub update_links: Vec<Update<Link>>,
    pub add_links: Vec<Link>,
    /// Links that go on their own. Those of a removed device go with it.
    pub remove_links: Vec<Id>,
    pub update_subnets: Vec<Update<Subnet>>,
    pub add_subnets: Vec<Subnet>,
    pub remove_subnets: Vec<Subnet>,
    pub update_vlans: Vec<Update<Vlan>>,
    pub add_vlans: Vec<Vlan>,
    pub remove_vlans: Vec<Vlan>,
    /// What runs on the removed devices and goes with them, in words.
    pub running: Option<String>,
    /// Devices missing from the text that stay because they, or their layer, are locked.
    pub kept_devices: Vec<String>,
    /// Links that stay for the same reason, or because their device does.
    pub kept_links: usize,
    /// Every link that goes, alone or with a device.
    lost_links: usize,
}

/// Compares a text with a design. An unedited text from [`super::serialise`] plans
/// nothing. Only values the text can carry are touched, and an empty design simply
/// gets everything.
pub fn plan(doc: &Document, parsed: &Parsed) -> NexTextPlan {
    let handles = handles(doc);
    let layer_locked = |id: &Id| doc.layers.get(id.as_str()).is_some_and(|l| l.locked);
    let first_layer = doc.layers.iter().find(|l| !l.locked && l.visible).or(doc.layers.at(0));
    let layer = first_layer.map(|l| l.id.clone()).unwrap_or_default();
    let mut plan = NexTextPlan::default();

    // Devices, by handle.
    let by_handle: HashMap<&str, &Device> =
        doc.devices.iter().filter_map(|d| Some((handles.get(&d.id)?.as_str(), d))).collect();
    let mut id_of: HashMap<&str, Id> = HashMap::new();
    let mut named: HashSet<&Id> = HashSet::new();
    for line in &parsed.devices {
        let handle = line.handle.as_str();
        let Some(current) = by_handle.get(handle) else {
            let mut device = Device::new(line.device_type.clone(), 0., 0., layer.clone());
            edit_device(&mut device, line, &mut Vec::new());
            id_of.insert(handle, device.id.clone());
            plan.add_devices.push(device);
            continue;
        };
        named.insert(&current.id);
        id_of.insert(handle, current.id.clone());
        // Only mentioned by a link, the text says nothing about the device itself.
        if !line.implied {
            let (mut after, mut changes) = ((*current).clone(), Vec::new());
            edit_device(&mut after, line, &mut changes);
            if !changes.is_empty() {
                plan.update_devices.push(Update { after, changes });
            }
        }
    }
    let (kept, removed): (Vec<&Device>, Vec<&Device>) = doc
        .devices
        .iter()
        .filter(|d| !named.contains(&d.id))
        .partition(|d| d.is_locked() || layer_locked(&d.layer_id));
    let label = |d: &Device| match (d.name.trim(), handles.get(&d.id)) {
        ("", _) => "(unnamed device)".to_owned(),
        (name, Some(handle)) if *handle != d.name => format!("{name} ({handle})"),
        (name, _) => name.to_owned(),
    };
    plan.kept_devices = kept.iter().map(|d| label(d)).collect();
    let kept: HashSet<&Id> = kept.iter().map(|d| &d.id).collect();
    let removed_ids: HashSet<&Id> = removed.iter().map(|d| &d.id).collect();

    // Links, by the devices they join.
    let ends =
        |l: &LinkLine| Some((id_of.get(l.source.as_str())?.clone(), id_of.get(l.target.as_str())?.clone()));
    let lines: Vec<(&LinkLine, (Id, Id))> = parsed.links.iter().filter_map(|l| Some((l, ends(l)?))).collect();
    let written = |id: &Id| doc.devices.contains(id.as_str());
    let mut pool =
        Pool::new(doc.links.iter().filter(|l| written(&l.source_id) && written(&l.target_id)), |l| {
            (l.source_id.clone(), l.target_id.clone())
        });
    let mut found: Vec<Option<&Link>> = vec![None; lines.len()];
    let same = |l: &Link, i: usize| edited(l, |l, changes| edit_link(l, lines[i].0, changes)).is_none();
    pool.claim(&mut found, |i| Some(lines[i].1.clone()), same);
    // Without a direction, "B - A" is the same cable as "A - B".
    let reversed = |i: usize| {
        let (line, (a, b)) = &lines[i];
        (line.arrow != Some(Arrow::End)).then(|| (b.clone(), a.clone()))
    };
    pool.claim(&mut found, reversed, same);
    for ((line, (source, target)), current) in lines.iter().zip(found) {
        match current {
            Some(current) => {
                plan.update_links.extend(edited(current, |l, changes| edit_link(l, line, changes)));
            }
            None => {
                let mut link = Link::new(source.clone(), target.clone(), layer.clone());
                // Said outright, because an absent arrow may be drawn as one.
                link.arrow = Some(Arrow::None);
                edit_link(&mut link, line, &mut Vec::new());
                plan.add_links.push(link);
            }
        }
    }
    let goes_with_device =
        |l: &Link| removed_ids.contains(&l.source_id) || removed_ids.contains(&l.target_id);
    for link in pool.rest().into_iter().filter(|l| !goes_with_device(l)) {
        if kept.contains(&link.source_id) || kept.contains(&link.target_id) || layer_locked(&link.layer_id) {
            plan.kept_links += 1;
        } else {
            plan.remove_links.push(link.id.clone());
        }
    }
    plan.lost_links = plan.remove_links.len() + doc.links.iter().filter(|l| goes_with_device(l)).count();
    plan.remove_devices = losses(doc, &removed, label);
    let gone: HashSet<Id> = removed.iter().map(|d| d.id.clone()).collect();
    plan.running = doc.goes_with(&gone, &HashSet::new()).words(doc);

    // Subnets by range and VLANs by number. Either may be there twice. A network without a
    // range is not in the text, and stays.
    let mut pool = Pool::new(doc.subnets.iter().filter(|s| !s.cidr.trim().is_empty()), |s| s.cidr.clone());
    let mut found = vec![None; parsed.subnets.len()];
    pool.claim(
        &mut found,
        |i| Some(parsed.subnets[i].cidr.clone()),
        |s, i| edited(s, |s, changes| edit_subnet(s, &parsed.subnets[i], changes)).is_none(),
    );
    for (line, current) in parsed.subnets.iter().zip(found) {
        match current {
            Some(s) => plan.update_subnets.extend(edited(s, |s, changes| edit_subnet(s, line, changes))),
            None => {
                let mut subnet = Subnet::new(line.cidr.clone());
                edit_subnet(&mut subnet, line, &mut Vec::new());
                plan.add_subnets.push(subnet);
            }
        }
    }
    plan.remove_subnets = pool.rest().into_iter().cloned().collect();

    let mut pool = Pool::new(doc.vlans.iter(), |v| v.vlan_id);
    let mut found = vec![None; parsed.vlans.len()];
    pool.claim(
        &mut found,
        |i| Some(parsed.vlans[i].vlan_id),
        |v, i| edited(v, |v, changes| edit_vlan(v, &parsed.vlans[i], changes)).is_none(),
    );
    for (line, current) in parsed.vlans.iter().zip(found) {
        match current {
            Some(v) => plan.update_vlans.extend(edited(v, |v, changes| edit_vlan(v, line, changes))),
            None => {
                let mut vlan = Vlan::new(line.vlan_id, format!("VLAN {}", line.vlan_id));
                edit_vlan(&mut vlan, line, &mut Vec::new());
                plan.add_vlans.push(vlan);
            }
        }
    }
    plan.remove_vlans = pool.rest().into_iter().cloned().collect();

    let staying = doc.devices.iter().filter(|d| !removed_ids.contains(&d.id) && !is_parked(d));
    place_beside(&mut plan.add_devices, &plan.add_links, staying);
    plan
}

/// Changes a design to match a text, as one step. Returns what it did, or `None`,
/// changing nothing, when the text has errors: a line that could not be read would
/// otherwise count as deleted.
pub fn apply(doc: &mut Document, parsed: &Parsed) -> Option<NexTextPlan> {
    if parsed.has_errors() {
        return None;
    }
    let plan = plan(doc, parsed);
    doc.remove_devices(&plan.remove_devices.iter().map(|d| d.id.clone()).collect());
    let gone: HashSet<&Id> = plan.remove_links.iter().collect();
    doc.links.retain(|l| !gone.contains(&l.id));
    let gone: HashSet<&Id> = plan.remove_subnets.iter().map(|s| &s.id).collect();
    doc.subnets.retain(|s| !gone.contains(&s.id));
    let gone: HashSet<&Id> = plan.remove_vlans.iter().map(|v| &v.id).collect();
    doc.vlans.retain(|v| !gone.contains(&v.id));

    fn put<T: Entity>(into: &mut Entities<T>, updates: &[Update<T>], added: &[T]) {
        into.extend(updates.iter().map(|u| &u.after).chain(added).cloned());
    }
    put(&mut doc.devices, &plan.update_devices, &plan.add_devices);
    put(&mut doc.links, &plan.update_links, &plan.add_links);
    put(&mut doc.subnets, &plan.update_subnets, &plan.add_subnets);
    put(&mut doc.vlans, &plan.update_vlans, &plan.add_vlans);
    Some(plan)
}

impl NexTextPlan {
    pub fn updated(&self) -> usize {
        self.update_devices.len()
            + self.update_links.len()
            + self.update_subnets.len()
            + self.update_vlans.len()
    }

    pub fn added(&self) -> usize {
        self.add_devices.len() + self.add_links.len() + self.add_subnets.len() + self.add_vlans.len()
    }

    pub fn removed(&self) -> usize {
        self.remove_devices.len() + self.lost_links + self.remove_subnets.len() + self.remove_vlans.len()
    }

    /// True when the text already matches the design.
    pub fn is_empty(&self) -> bool {
        self.updated() + self.added() + self.removed() == 0
    }

    /// Such as "2 updated · 1 added · 1 locked and kept".
    pub fn summary(&self) -> String {
        let mut parts: Vec<String> =
            [(self.updated(), "updated"), (self.added(), "added"), (self.removed(), "removed")]
                .into_iter()
                .filter(|(n, _)| *n > 0)
                .map(|(n, what)| format!("{n} {what}"))
                .collect();
        if parts.is_empty() {
            parts.push("No changes".into());
        }
        if !self.kept_devices.is_empty() {
            parts.push(format!("{} locked and kept", self.kept_devices.len()));
        }
        parts.join(" · ")
    }

    /// What applying destroys, a line for each thing. Empty when there is nothing to
    /// confirm.
    pub fn describe_losses(&self) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        for d in &self.remove_devices {
            let count = |n: usize, one: &str| (n > 0).then(|| plural(n, one));
            let parts: Vec<String> = [
                count(d.ports, "port"),
                d.rack.as_ref().map(|r| format!("its place in {r}")),
                count(d.cables, "cable"),
                count(d.links, "link"),
            ]
            .into_iter()
            .flatten()
            .collect();
            lines.push(match parts.as_slice() {
                [] => format!("Removes {}", d.name),
                parts => format!("Removes {}, with {}", d.name, parts.join(", ")),
            });
        }
        lines.extend(self.running.clone());
        if !self.remove_links.is_empty() {
            lines.push(format!(
                "Removes {} between devices that stay",
                plural(self.remove_links.len(), "link")
            ));
        }
        lines.extend(self.remove_subnets.iter().map(|s| format!("Removes subnet {}", s.cidr)));
        lines.extend(self.remove_vlans.iter().map(|v| format!("Removes VLAN {}", v.vlan_id)));
        lines
    }

    /// What the text left out but a lock keeps.
    pub fn describe_kept(&self) -> Vec<String> {
        let mut lines: Vec<String> =
            self.kept_devices.iter().map(|name| format!("{name} is locked and stays")).collect();
        if lines.is_empty() && self.kept_links > 0 {
            let stays = if self.kept_links == 1 { "stays" } else { "stay" };
            lines.push(format!("{} on a locked layer {stays}", plural(self.kept_links, "link")));
        }
        lines
    }
}

// Editing one thing to match its line.

type Changes = Vec<FieldChange>;

/// The thing as edited, or `None` when that changes nothing.
fn edited<T: Clone>(current: &T, edit: impl FnOnce(&mut T, &mut Changes)) -> Option<Update<T>> {
    let (mut after, mut changes) = (current.clone(), Vec::new());
    edit(&mut after, &mut changes);
    (!changes.is_empty()).then_some(Update { after, changes })
}

fn note(changes: &mut Changes, field: &str, before: &str, after: &str) {
    changes.push(FieldChange {
        field: field.into(),
        label: field.into(),
        before: before.into(),
        after: after.into(),
    });
}

/// Sets a value the text always carries: one that is not there was deleted. Blank
/// and absent are the same.
fn set(field: &mut Option<String>, key: &str, attributes: &Attributes, changes: &mut Changes) {
    let (before, after) = (field.as_deref().unwrap_or(""), find(attributes, key).unwrap_or(""));
    if before != after {
        note(changes, key, before, after);
        *field = Some(after.to_owned()).filter(|v| !v.is_empty());
    }
}

/// Sets a value the text does not normally carry, only when it is given.
fn set_if_given(field: &mut Option<String>, key: &str, attributes: &Attributes, changes: &mut Changes) {
    if find(attributes, key).is_some() {
        set(field, key, attributes, changes);
    }
}

/// Details the app has no field for go in `extra`, beside what is already there.
fn set_extra(other: &mut Other, known: &[&str], attributes: &Attributes, changes: &mut Changes) {
    for (key, value) in attributes.iter().filter(|(k, _)| !known.contains(&k.as_str())) {
        let extra = other.entry("extra").or_insert_with(|| Value::Object(Map::new()));
        // Something else under that name came from a newer version. Leave it.
        let Value::Object(extra) = extra else { return };
        let before = extra.get(key).map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned));
        if before.as_deref() != Some(value) {
            note(changes, key, before.as_deref().unwrap_or(""), value);
            extra.insert(key.clone(), Value::String(value.clone()));
        }
    }
}

fn edit_device(d: &mut Device, line: &DeviceLine, changes: &mut Changes) {
    let a = &line.attributes;
    // A type this version has no word for is written as a node. Reading that back
    // is not an edit.
    let unspoken = matches!(d.device_type, DeviceType::Other(_)) && line.device_type == DeviceType::Generic;
    if d.device_type != line.device_type && !unspoken {
        note(changes, "type", d.device_type.as_str(), line.device_type.as_str());
        d.set_type(line.device_type.clone());
    }
    // Like the rest of what the text always carries: a look that is gone was removed.
    let look = find(a, "look").unwrap_or("");
    let before = d.look_word().unwrap_or("").to_owned();
    d.set_look(look);
    let after = d.look_word().unwrap_or("");
    if before != after {
        note(changes, "look", &before, after);
    }
    let name = find(a, "name").unwrap_or(&line.handle);
    if d.name != name {
        note(changes, "name", &d.name, name);
        d.name = name.to_owned();
    }
    set(&mut d.vendor, "vendor", a, changes);
    set(&mut d.model, "model", a, changes);
    set(&mut d.role, "role", a, changes);
    set(&mut d.management_ip, "ip", a, changes);
    set(&mut d.location, "location", a, changes);
    set(&mut d.notes, "notes", a, changes);
    set_if_given(&mut d.fill, "fill", a, changes);
    let known: Vec<&str> = device_fields(d).iter().map(|(k, _)| *k).chain(["name", "fill"]).collect();
    set_extra(&mut d.other, &known, a, changes);
}

fn edit_link(l: &mut Link, line: &LinkLine, changes: &mut Changes) {
    let a = &line.attributes;
    let current = l.arrow.clone().filter(|arrow| *arrow != Arrow::None);
    // An arrow the text has no sign for was written as a dash, so a dash keeps it.
    let unspoken = matches!(current, Some(Arrow::Other(_))) && line.arrow.is_none();
    if current != line.arrow && !unspoken {
        let after = line.arrow.clone().unwrap_or(Arrow::None);
        note(changes, "arrow", l.arrow.as_ref().map_or("none", Arrow::as_str), after.as_str());
        l.arrow = Some(after);
    }
    let mode = find(a, "mode").unwrap_or("");
    let before = l.mode.as_ref().map_or("", LinkMode::as_str);
    let unspoken = matches!(l.mode, Some(LinkMode::Other(_))) && mode.is_empty();
    if before != mode && !unspoken {
        note(changes, "mode", before, mode);
        l.mode = (!mode.is_empty()).then(|| LinkMode::from(mode));
    }
    set(&mut l.vlan, "vlan", a, changes);
    set(&mut l.bandwidth, "bandwidth", a, changes);
    set(&mut l.link_type, "type", a, changes);
    set(&mut l.native_vlan, "native", a, changes);
    set(&mut l.lacp, "lacp", a, changes);
    set(&mut l.circuit_id, "circuit", a, changes);
    set_if_given(&mut l.name, "name", a, changes);
    let known: Vec<&str> = link_fields(l).iter().map(|(k, _)| *k).chain(["name"]).collect();
    set_extra(&mut l.other, &known, a, changes);
}

fn edit_subnet(s: &mut Subnet, line: &SubnetLine, changes: &mut Changes) {
    let a = &line.attributes;
    set(&mut s.name, "name", a, changes);
    set(&mut s.gateway, "gateway", a, changes);
    set(&mut s.zone, "zone", a, changes);
    let vlan = find(a, "vlan").and_then(|v| v.trim().parse().ok());
    if s.vlan_id != vlan {
        let show = |v: Option<i64>| v.map(|v| v.to_string()).unwrap_or_default();
        note(changes, "vlan", &show(s.vlan_id), &show(vlan));
        s.vlan_id = vlan;
    }
}

fn edit_vlan(v: &mut Vlan, line: &VlanLine, changes: &mut Changes) {
    let a = &line.attributes;
    // A VLAN always has a name, so one whose name was deleted gets a plain one.
    let given = find(a, "name").filter(|n| !n.is_empty()).map(str::to_owned);
    let name = given
        .unwrap_or_else(|| if v.name.is_empty() { String::new() } else { format!("VLAN {}", v.vlan_id) });
    if v.name != name {
        note(changes, "name", &v.name, &name);
        v.name = name;
    }
    set(&mut v.zone, "zone", a, changes);
    set_if_given(&mut v.color, "color", a, changes);
}

/// Things that lines can lay claim to, by key.
///
/// Several may share a key, so place alone does not say which is which. A line first
/// claims one it already describes exactly; only edited lines take what is left, in
/// order. Deleting the first of two parallel links then removes the first, instead
/// of turning it into the second.
struct Pool<'a, K, T> {
    by_key: HashMap<K, VecDeque<(usize, &'a T)>>,
}

impl<'a, K: Hash + Eq, T> Pool<'a, K, T> {
    fn new(items: impl Iterator<Item = &'a T>, key: impl Fn(&T) -> K) -> Self {
        let mut by_key: HashMap<K, VecDeque<(usize, &T)>> = HashMap::new();
        for (i, item) in items.enumerate() {
            by_key.entry(key(item)).or_default().push_back((i, item));
        }
        Self { by_key }
    }

    fn claim(
        &mut self,
        found: &mut [Option<&'a T>],
        key: impl Fn(usize) -> Option<K>,
        same: impl Fn(&T, usize) -> bool,
    ) {
        for exact in [true, false] {
            for (line, found) in found.iter_mut().enumerate().filter(|(_, f)| f.is_none()) {
                let Some(items) = key(line).and_then(|k| self.by_key.get_mut(&k)) else { continue };
                let at = if exact { items.iter().position(|(_, t)| same(t, line)) } else { Some(0) };
                *found = at.and_then(|at| items.remove(at)).map(|(_, t)| t);
            }
        }
    }

    /// What no line claimed, in document order.
    fn rest(self) -> Vec<&'a T> {
        let mut rest: Vec<(usize, &T)> = self.by_key.into_values().flatten().collect();
        rest.sort_unstable_by_key(|(i, _)| *i);
        rest.into_iter().map(|(_, t)| t).collect()
    }
}

fn losses(doc: &Document, removed: &[&Device], label: impl Fn(&Device) -> String) -> Vec<DeviceLoss> {
    let mut cables: HashMap<&Id, usize> = HashMap::new();
    let mut links: HashMap<&Id, usize> = HashMap::new();
    fn count<'a>(into: &mut HashMap<&'a Id, usize>, a: &'a Id, b: &'a Id) {
        *into.entry(a).or_insert(0) += 1;
        if a != b {
            *into.entry(b).or_insert(0) += 1;
        }
    }
    doc.rack_cables.iter().for_each(|c| count(&mut cables, &c.a_end.device_id, &c.b_end.device_id));
    doc.links.iter().for_each(|l| count(&mut links, &l.source_id, &l.target_id));
    removed
        .iter()
        .map(|d| DeviceLoss {
            id: d.id.clone(),
            name: label(d),
            ports: d.count_ports(|_| false).1,
            rack: d.rack_id.as_ref().map(|id| {
                let rack = doc.racks.get(id.as_str()).map(|r| r.name.trim()).filter(|n| !n.is_empty());
                let unit = d.ru.map(|ru| format!(" U{ru}")).unwrap_or_default();
                format!("{}{unit}", rack.unwrap_or("its rack"))
            }),
            cables: cables.get(&d.id).copied().unwrap_or(0),
            links: links.get(&d.id).copied().unwrap_or(0),
        })
        .collect()
}

/// Lays new devices out together, to the right of what stays.
fn place_beside<'a>(added: &mut [Device], links: &[Link], staying: impl Iterator<Item = &'a Device>) {
    const GAP: f64 = 96.;
    const GRID: f64 = 16.;
    let index: HashMap<&Id, usize> = added.iter().enumerate().map(|(i, d)| (&d.id, i)).collect();
    let between: Vec<(usize, usize)> =
        links.iter().filter_map(|l| Some((*index.get(&l.source_id)?, *index.get(&l.target_id)?))).collect();
    let nodes: Vec<LayoutNode> = added.iter().map(LayoutNode::from).collect();
    let places = layout_positions(&nodes, &between);
    let left = places.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let top = places.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let there = staying.map(Device::bounds).reduce(|a, b| a.union(&b));
    let (dx, dy) = there.map_or((0., 0.), |there| {
        let right = there.x + there.width + GAP;
        (((right - left) / GRID).ceil() * GRID, ((there.y - top) / GRID).round() * GRID)
    });
    for (device, place) in added.iter_mut().zip(places) {
        device.x = place.x + dx;
        device.y = place.y + dy;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        nextext::{parse, serialise},
        testing::*,
    };

    /// A router and a switch joined twice, and a firewall, with things text cannot say.
    fn branch() -> Document {
        let mut doc = Document::new("Branch");
        let mut rack = Rack::new("MDF", 42);
        rack.id = "rk".into();
        doc.racks.insert(rack);
        add_with(&mut doc, DeviceType::Router, "R1", |d| {
            d.vendor = Some("Acme".into());
            d.notes = Some("edge".into());
            d.fill = Some("#fff".into());
            d.x = 100.;
            d.rack_id = Some("rk".into());
            d.ru = Some(12);
            d.interfaces = vec![port("if1", |_| {}), port("if2", |_| {})];
        });
        add(&mut doc, DeviceType::Switch, "SW1");
        add(&mut doc, DeviceType::Firewall, "FW");
        join_with(&mut doc, "R1", "SW1", |l| {
            l.id = "l1".into();
            l.vlan = Some("10".into());
            l.mode = Some(LinkMode::Trunk);
            l.source_iface_id = Some("if1".into());
        });
        join_with(&mut doc, "R1", "SW1", |l| {
            l.id = "l2".into();
            l.vlan = Some("20".into());
        });
        join_with(&mut doc, "SW1", "FW", |l| {
            l.id = "l3".into();
            l.arrow = Some(Arrow::End);
        });
        let end = |device: &str| PortRef { device_id: device.into(), iface_id: "if1".into() };
        doc.rack_cables.insert(RackCable::new(end("R1"), end("SW1"), "#000"));
        doc.subnets.insert(Subnet {
            id: "s".into(),
            gateway: Some("10.0.0.1".into()),
            notes: Some("keep".into()),
            ..Subnet::new("10.0.0.0/24")
        });
        doc.vlans.insert(Vlan { id: "v".into(), color: Some("#0f0".into()), ..Vlan::new(10, "Users") });
        doc
    }

    /// Plans the design's own text after replacing one thing in it.
    fn edit(doc: &Document, from: &str, to: &str) -> NexTextPlan {
        let text = serialise(doc);
        assert!(text.contains(from), "{from} in\n{text}");
        let parsed = parse(&text.replace(from, to));
        assert!(!parsed.has_errors(), "{:?}", parsed.problems);
        plan(doc, &parsed)
    }

    /// Plans the design's own text without the lines containing a word.
    fn without(doc: &Document, word: &str) -> NexTextPlan {
        let text = serialise(doc);
        plan(doc, &parse(&text.lines().filter(|l| !l.contains(word)).collect::<Vec<_>>().join("\n")))
    }

    fn changes<T>(updates: &[Update<T>]) -> Vec<String> {
        let show = |c: &FieldChange| format!("{}: {} -> {}", c.field, c.before, c.after);
        updates.iter().flat_map(|u| u.changes.iter().map(show)).collect()
    }

    #[test]
    fn every_type_and_look_survives_as_text() {
        let mut doc = Document::new("Looks");
        for kind in DeviceType::ALL {
            add(&mut doc, kind.clone(), &format!("{kind} usual"));
            for look in kind.looks() {
                let name = format!("{kind} {}", look.key);
                add_with(&mut doc, kind.clone(), &name, |d| d.look = Some(look.key.into()));
            }
        }
        add_with(&mut doc, DeviceType::Camera, "later", |d| d.look = Some("holographic".into()));
        let parsed = parse(&serialise(&doc));
        assert_eq!(parsed.problems.len(), 1, "only the look nobody here knows: {:?}", parsed.problems);
        assert_eq!(plan(&doc, &parsed), NexTextPlan::default());
        // Read afresh, everything looks the same.
        let fresh = plan(&Document::new("New"), &parsed);
        for device in &fresh.add_devices {
            let old = doc.devices.iter().find(|d| d.name == device.name).unwrap();
            assert_eq!((&device.device_type, device.look_word()), (&old.device_type, old.look_word()));
        }
    }

    #[test]
    fn a_look_is_changed_and_taken_away_in_text() {
        let mut doc = branch();
        doc.devices.update("SW1", |d| d.look = Some("stack".into()));
        let changed = edit(&doc, "look=stack", "look=48-port");
        assert_eq!(changed.update_devices[0].after.look.as_deref(), Some("rack-48"));
        assert_eq!(edit(&doc, " look=stack", "").update_devices[0].after.look, None);
    }

    #[test]
    fn a_tablet_is_no_smartphone_and_what_is_said_of_its_look_counts() {
        let parsed = parse("tablet T\nsmartphone P\ntablet S look=handheld-scanner\n");
        let made = plan(&Document::new("New"), &parsed).add_devices;
        let looks: Vec<_> = made.iter().map(|d| d.shown_look().unwrap().key).collect();
        assert_eq!((looks[0], looks[1]), ("tablet", "phone"), "{looks:?}");
        assert_ne!(looks[2], "tablet");
    }

    #[test]
    fn unedited_text_changes_nothing() {
        let mut doc = branch();
        let before = doc.clone();
        let p = apply(&mut doc, &parse(&serialise(&before))).unwrap();
        assert!(p.is_empty(), "{p:?}");
        assert_eq!((p.summary().as_str(), p.describe_losses()), ("No changes", vec![]));
        assert_eq!(doc, before);
    }

    #[test]
    fn only_what_changed_is_patched() {
        let doc = branch();
        let p = edit(&doc, "vendor=Acme notes=edge", "vendor=Birch site=HQ fill=#000");
        assert_eq!(
            changes(&p.update_devices),
            ["vendor: Acme -> Birch", "notes: edge -> ", "fill: #fff -> #000", "site:  -> HQ",]
        );
        let after = &p.update_devices[0].after;
        assert_eq!((after.x, after.ru, after.interfaces.len()), (100., Some(12), 2));
        assert_eq!(after.other["extra"]["site"], "HQ");
        let p = edit(&doc, "router R1", "firewall R1 name=\"Edge 1\"");
        assert_eq!(changes(&p.update_devices), ["type: router -> firewall", "name: R1 -> Edge 1"]);
        assert_eq!((p.added(), p.removed()), (0, 0));
        let p = edit(&doc, "gateway=10.0.0.1", "gateway=10.0.0.254 vlan=10");
        assert_eq!(changes(&p.update_subnets), ["gateway: 10.0.0.1 -> 10.0.0.254", "vlan:  -> 10"]);
        assert_eq!(p.update_subnets[0].after.notes.as_deref(), Some("keep"));
        assert_eq!(changes(&edit(&doc, " name=Users", "").update_vlans), ["name: Users -> VLAN 10"]);
    }

    #[test]
    fn parallel_links_keep_their_own_identity() {
        let doc = branch();
        let p = edit(&doc, "vlan=20", "vlan=21");
        assert_eq!((p.update_links[0].after.id.as_str(), p.update_links.len()), ("l2", 1));
        assert_eq!(without(&doc, "vlan=10").remove_links, [Id::from("l1")]);
        assert_eq!(without(&doc, "vlan=20").remove_links, [Id::from("l2")]);
    }

    #[test]
    fn a_link_without_a_direction_reads_both_ways() {
        let doc = branch();
        assert!(edit(&doc, "R1 - SW1 vlan=20", "SW1 - R1 vlan=20").is_empty());
        let turned = edit(&doc, "SW1 -> FW", "FW -> SW1");
        assert_eq!((turned.remove_links.len(), turned.add_links.len()), (1, 1));
        assert!(edit(&doc, "SW1 -> FW", "FW <- SW1").is_empty());
        assert_eq!(changes(&edit(&doc, "SW1 -> FW", "SW1 - FW").update_links), ["arrow: end -> none"]);
    }

    #[test]
    fn removals_say_what_goes_with_them() {
        let mut doc = branch();
        let p = without(&doc, "R1");
        assert_eq!(p.describe_losses(), ["Removes R1, with 2 ports, its place in MDF U12, 1 cable, 2 links"]);
        assert_eq!((p.summary().as_str(), p.remove_links.len()), ("3 removed", 0));
        let text = serialise(&doc).replace("subnet 10.0.0.0/24", "subnet 10.9.0.0/24");
        let p = apply(&mut doc, &parse(&text.replace("vlan 10 name=Users", ""))).unwrap();
        assert_eq!(p.describe_losses(), ["Removes subnet 10.0.0.0/24", "Removes VLAN 10"]);
        assert_eq!((doc.subnets.at(0).unwrap().cidr.as_str(), doc.vlans.len()), ("10.9.0.0/24", 0));
    }

    #[test]
    fn a_device_a_link_still_mentions_is_not_removed() {
        let doc = branch();
        let p = edit(&doc, "router R1 vendor=Acme notes=edge\n", "");
        assert!(p.is_empty(), "nor turned into a plain node: {p:?}");
    }

    #[test]
    fn text_with_errors_is_not_applied() {
        let mut doc = branch();
        let before = doc.clone();
        assert_eq!(apply(&mut doc, &parse("router \"R1")), None);
        assert_eq!(doc, before);
    }

    #[test]
    fn locked_things_stay() {
        let mut doc = branch();
        doc.devices.update("FW", |d| d.locked = Some(true));
        let p = without(&doc, "FW");
        assert!(p.is_empty());
        assert_eq!((p.kept_links, p.describe_kept()), (1, vec!["FW is locked and stays".to_owned()]));
        assert_eq!(p.summary(), "No changes · 1 locked and kept");
        assert_eq!(edit(&doc, "firewall FW", "firewall FW vendor=X").updated(), 1, "but can be edited");

        let mut layer = Layer::new("Locked", 1.);
        layer.locked = true;
        doc.links.update("l2", |l| l.layer_id = layer.id.clone());
        doc.layers.insert(layer);
        assert_eq!(without(&doc, "vlan=20").describe_kept(), ["1 link on a locked layer stays"]);
    }

    #[test]
    fn new_devices_stand_beside_the_design() {
        let mut doc = branch();
        let text = format!("{}\nserver N1\nserver N2\nN1 - N2\nN1 - SW1", serialise(&doc));
        let p = apply(&mut doc, &parse(&text)).unwrap();
        assert_eq!(p.summary(), "4 added");
        let [a, b] = p.add_devices.as_slice() else { panic!("two devices") };
        assert!(a.x >= 156. && b.x >= 156. && (a.x, a.y) != (b.x, b.y));
        assert_eq!(p.add_links[1].target_id.as_str(), "SW1");
        assert_eq!(p.add_links[0].arrow, Some(Arrow::None));
    }

    #[test]
    fn an_empty_design_gets_everything() {
        let mut doc = Document::new("New");
        apply(&mut doc, &parse("isp I\nrouter R\nswitch S\nI - R\nR - S\nvlan 10\nsubnet 10.0.0.0/24"));
        assert_eq!(
            (doc.devices.len(), doc.links.len(), doc.vlans.at(0).unwrap().name.as_str()),
            (3, 2, "VLAN 10")
        );
        let y = |i: usize| doc.devices.at(i).unwrap().y;
        assert!(y(0) < y(1) && y(1) < y(2), "laid out top down");
        assert!(plan(&doc, &parse(&serialise(&doc))).is_empty());
    }

    #[test]
    fn values_without_words_are_left_alone() {
        let mut doc = design("switch:A switch:B", "A-B A-ghost");
        doc.devices.update("A", |d| d.device_type = "quantum-switch".into());
        doc.links.update("A-B", |l| {
            l.arrow = Some("start".into());
            l.mode = Some("routed".into());
            l.vlan = Some("10".into());
        });
        assert_eq!(changes(&edit(&doc, "vlan=10", "vlan=11").update_links), ["vlan: 10 -> 11"]);
        let set = edit(&doc, "A - B vlan=10", "A -> B vlan=10 mode=trunk");
        assert_eq!(changes(&set.update_links), ["arrow: start -> end", "mode: routed -> trunk"]);
    }

    #[test]
    fn any_design_round_trips() {
        const WORDS: &[&str] = &[
            "", "a", "web", "web", "web~2", "A B", "#1", "x\"y", "o'b", "c:\\d", "l1\nl2", "\t", "->", "-",
            "subnet", "vlan", "router", "k=v", "vendor=x", "ü核", " pad ", "10", "~", "a\rb",
        ];
        for seed in 1..=500 {
            let mut r = Random(seed);
            let mut doc = Document::new("Random");
            let on = layer(&doc);
            let some = |r: &mut Random| r.chance(0.5).then(|| (*r.pick(WORDS)).to_owned());
            for i in 0..1 + r.below(6) {
                let kind = *r.pick(&["router", "switch", "generic", "isp", "made-up"]);
                let mut d = Device::new(kind.into(), 0., 0., on.clone());
                d.id = format!("d{i}").into();
                d.name = (*r.pick(WORDS)).into();
                d.vendor = some(&mut r);
                d.management_ip = some(&mut r);
                d.notes = some(&mut r);
                d.fill = some(&mut r);
                d.locked = Some(r.chance(0.2));
                doc.devices.insert(d);
            }
            for _ in 0..r.below(8) {
                let [a, b] = [0; 2].map(|_| format!("d{}", r.below(7)));
                let mut l = Link::new(a.into(), b.into(), on.clone());
                l.arrow =
                    [None, Some(Arrow::None), Some(Arrow::End), Some(Arrow::Both), Some("start".into())]
                        [r.below(5)]
                    .clone();
                l.mode =
                    [None, Some(LinkMode::Trunk), Some("".into()), Some("routed".into())][r.below(4)].clone();
                l.vlan = some(&mut r);
                l.name = some(&mut r);
                doc.links.insert(l);
            }
            for _ in 0..r.below(4) {
                let mut s = Subnet::new(*r.pick(&["10.0.0.0/24", "10.0.0.0/24", "bad cidr", "", "#"]));
                s.name = some(&mut r);
                s.vlan_id = r.chance(0.5).then(|| r.below(9) as i64 - 3);
                doc.subnets.insert(s);
                doc.vlans
                    .insert(Vlan { zone: some(&mut r), ..Vlan::new(r.below(3) as i64 - 1, *r.pick(WORDS)) });
            }
            let text = serialise(&doc);
            let parsed = parse(&text);
            assert!(!parsed.has_errors(), "seed {seed}\n{text}\n{:?}", parsed.problems);
            let p = plan(&doc, &parsed);
            assert!(p.is_empty() && p.kept_devices.is_empty(), "seed {seed}\n{text}\n{p:#?}");
        }
    }
}
