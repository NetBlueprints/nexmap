//! Comparing two designs, and writing the differences as a change log.
//!
//! Only what a change log should say counts: places on the canvas, colours, line
//! styles and layers do not. A device that only moved is counted, not listed.
//!
//! Things are matched by id. When two files share no ids for a kind at all, because
//! one was rebuilt or imported again, they are matched by what a person would go by:
//! a device's name, a subnet's range, a link's two ends. That only happens where the
//! match is certain.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    fmt::{Display, Write as _},
};

use nexmap_engine::{
    LengthUnit,
    fit::{Module, cable},
    rules::{BuiltIn, rule_label},
};
use nexmap_model::*;

use crate::{
    colour::location_path,
    text::{clip, natural_cmp},
};

/// The kinds of thing compared, in the order they are listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DiffKind {
    Device,
    Link,
    Subnet,
    Vlan,
    Rack,
    Cable,
    Location,
    FloorPlan,
    Service,
    Person,
    Note,
    Rule,
}

impl DiffKind {
    pub const ALL: [Self; 12] = [
        Self::Device,
        Self::Link,
        Self::Subnet,
        Self::Vlan,
        Self::Rack,
        Self::Cable,
        Self::Location,
        Self::FloorPlan,
        Self::Service,
        Self::Person,
        Self::Note,
        Self::Rule,
    ];

    /// A heading for a list of these.
    pub fn heading(self) -> &'static str {
        match self {
            Self::Device => "Devices",
            Self::Link => "Links",
            Self::Subnet => "Subnets",
            Self::Vlan => "VLANs",
            Self::Rack => "Racks",
            Self::Cable => "Rack cables",
            Self::Location => "Locations",
            Self::FloorPlan => "Floor plans",
            Self::Service => "Services",
            Self::Person => "People",
            Self::Note => "Notes",
            Self::Rule => "Rules",
        }
    }

    fn noun(self) -> &'static str {
        match self {
            Self::Device => "device",
            Self::Link => "link",
            Self::Subnet => "subnet",
            Self::Vlan => "VLAN",
            Self::Rack => "rack",
            Self::Cable => "cable",
            Self::Location => "location",
            Self::FloorPlan => "floor plan",
            Self::Service => "service",
            Self::Person => "person",
            Self::Note => "note",
            Self::Rule => "rule",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Change {
    Removed,
    Added,
    Changed,
}

impl Change {
    pub fn label(self) -> &'static str {
        match self {
            Self::Removed => "Removed",
            Self::Added => "Added",
            Self::Changed => "Changed",
        }
    }
}

/// One field that differs. Values are plain text, cut to a readable length.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldChange {
    /// A stable name, such as `managementIp` or `port:Gi0/1:vlan`.
    pub field: String,
    pub label: String,
    pub before: String,
    pub after: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffEntry {
    pub kind: DiffKind,
    pub change: Change,
    /// In the newer design, unless it was removed.
    pub id: Id,
    pub name: String,
    pub fields: Vec<FieldChange>,
}

impl DiffEntry {
    /// The thing to select on the canvas, if it is there to select.
    pub fn on_canvas(&self) -> Option<&Id> {
        let drawn = matches!(self.kind, DiffKind::Device | DiffKind::Link | DiffKind::Note);
        (drawn && self.change != Change::Removed).then_some(&self.id)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub added: usize,
    pub removed: usize,
    pub changed: usize,
}

/// What a price is called among the fields.
const PRICE: &str = "priceUsd";

/// How two designs differ.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DesignDiff {
    /// By kind, then removed, added and changed, then by name.
    pub entries: Vec<DiffEntry>,
    /// Devices whose only difference is where they stand.
    pub moved: usize,
}

const MAX_VALUE: usize = 200;
const MAX_NOTES: usize = 120;

/// Compares an older design with a newer one.
pub fn compare(before: &Document, after: &Document) -> DesignDiff {
    compare_in(before, after, LengthUnit::default())
}

/// [`compare`], with the lengths of cables in this unit.
pub fn compare_in(before: &Document, after: &Document, unit: LengthUnit) -> DesignDiff {
    let mut old = Side { unit, ..Side::new(before) };
    let new = Side { unit, ..Side::new(after) };
    let mut diff = DesignDiff::default();

    // Places and racks first, so that devices in them compare by which one it is
    // and not by its name.
    let places = pair(&before.locations, &after.locations, |l, _| path_key(l), &old, &new);
    old.places = id_map(&places);
    let racks = pair(&before.racks, &after.racks, |r, _| key(&r.name), &old, &new);
    old.racks = id_map(&racks);
    let devices = pair(&before.devices, &after.devices, |d, _| key(&d.name), &old, &new);
    old.devices = id_map(&devices);
    let services = pair(&before.services, &after.services, |s, _| key(&s.name), &old, &new);
    old.services = id_map(&services);
    let people = pair(&before.people, &after.people, |p, _| key(&p.name), &old, &new);
    old.people = id_map(&people);
    let of_place =
        |p: &FloorPlan, side: &Side| path_key(side.doc.locations.get(p.location_id.as_ref()?.as_str())?);
    let plans = pair(&before.floor_plans, &after.floor_plans, of_place, &old, &new);
    old.plans = id_map(&plans);

    diff.add_all(
        DiffKind::Location,
        &places,
        (&old, &new),
        |l, _| or(&l.name, "(unnamed)"),
        compare_locations,
    );
    diff.add_all(DiffKind::FloorPlan, &plans, (&old, &new), |p, side| side.plan_title(p), compare_plans);
    diff.add_all(DiffKind::Rack, &racks, (&old, &new), |r, _| or(&r.name, "(unnamed rack)"), compare_racks);
    diff.add_all(DiffKind::Device, &devices, (&old, &new), |d, _| or(&d.name, "(unnamed)"), compare_devices);
    let changed: HashSet<&Id> = diff.entries.iter().map(|e| &e.id).collect();
    diff.moved = devices
        .pairs
        .iter()
        // Smaller differences are rounding left over from drags.
        .filter(|(b, a)| (b.x - a.x).abs() > 0.01 || (b.y - a.y).abs() > 0.01)
        .filter(|(_, a)| !changed.contains(&a.id))
        .count();

    let unnamed = "(unnamed)";
    diff.add_all(DiffKind::Service, &services, (&old, &new), |s, _| or(&s.name, unnamed), compare_services);
    diff.add_all(DiffKind::Person, &people, (&old, &new), |p, _| or(&p.name, unnamed), compare_people);
    let links = pair(&before.links, &after.links, |l, side| side.link_key(l), &old, &new);
    diff.add_all(DiffKind::Link, &links, (&old, &new), |l, side| side.link_title(l), compare_links);
    let subnets = pair(&before.subnets, &after.subnets, |s, _| key(&s.cidr), &old, &new);
    diff.add_all(DiffKind::Subnet, &subnets, (&old, &new), |s, _| subnet_title(s), compare_subnets);
    let vlans = pair(&before.vlans, &after.vlans, |v, _| Some(v.vlan_id.to_string()), &old, &new);
    diff.add_all(DiffKind::Vlan, &vlans, (&old, &new), |v, _| vlan_title(v), compare_vlans);
    let cables = pair(&before.rack_cables, &after.rack_cables, |c, side| Some(side.cable_key(c)), &old, &new);
    diff.add_all(DiffKind::Cable, &cables, (&old, &new), |c, side| side.cable_title(c), compare_cables);

    let mut notes = pair(&before.objects, &after.objects, |_, _| None, &old, &new);
    let is_note = |o: &CanvasObject| matches!(o.content, ObjectContent::Text { .. });
    notes.removed.retain(|o| is_note(o));
    notes.added.retain(|o| is_note(o));
    notes.pairs.retain(|(b, a)| is_note(b) && is_note(a));
    diff.add_all(
        DiffKind::Note,
        &notes,
        (&old, &new),
        |o, _| note_title(o),
        |f, b, a, _| {
            f.text("text", "Text", &note_text(b), &note_text(a));
        },
    );
    compare_rules(&mut diff, &old, &new);

    diff.entries.sort_by(|a, b| {
        (a.kind, a.change)
            .cmp(&(b.kind, b.change))
            .then_with(|| natural_cmp(&a.name, &b.name))
            .then_with(|| a.id.cmp(&b.id))
    });
    diff
}

// Matching.

struct Matched<'a, T> {
    pairs: Vec<(&'a T, &'a T)>,
    added: Vec<&'a T>,
    removed: Vec<&'a T>,
}

/// Pairs things by id, or by `key` when no id is shared at all. A key counts only
/// when one thing on each side has it.
fn pair<'a, T: Entity>(
    before: &'a Entities<T>,
    after: &'a Entities<T>,
    key: impl Fn(&T, &Side) -> Option<String>,
    old: &Side,
    new: &Side,
) -> Matched<'a, T> {
    let mut matched = Matched {
        pairs: before.iter().filter_map(|b| Some((b, after.get(b.id().as_str())?))).collect(),
        added: after.iter().filter(|a| !before.contains(a.id().as_str())).collect(),
        removed: before.iter().filter(|b| !after.contains(b.id().as_str())).collect(),
    };
    if matched.pairs.is_empty() {
        matched.pair_by_key(|b| key(b, old), |a| key(a, new));
    }
    matched
}

impl<'a, T> Matched<'a, T> {
    fn pair_by_key(&mut self, old: impl Fn(&T) -> Option<String>, new: impl Fn(&T) -> Option<String>) {
        fn unique<'a, T>(
            items: &[&'a T],
            key: impl Fn(&T) -> Option<String>,
        ) -> HashMap<String, Option<&'a T>> {
            let mut found = HashMap::new();
            for item in items {
                if let Some(key) = key(item) {
                    found.entry(key).and_modify(|only| *only = None).or_insert(Some(*item));
                }
            }
            found
        }
        let after = unique(&self.added, new);
        let mut paired: HashSet<*const T> = HashSet::new();
        // Taken in file order so the result does not depend on hashing.
        let before = unique(&self.removed, &old);
        for b in &self.removed {
            let Some(key) = old(b) else { continue };
            if let (Some(Some(_)), Some(Some(a))) = (before.get(&key), after.get(&key)) {
                self.pairs.push((*b, *a));
                paired.extend([std::ptr::from_ref(*b), std::ptr::from_ref(*a)]);
            }
        }
        self.removed.retain(|b| !paired.contains(&std::ptr::from_ref(*b)));
        self.added.retain(|a| !paired.contains(&std::ptr::from_ref(*a)));
    }
}

fn id_map<T: Entity>(matched: &Matched<T>) -> Option<HashMap<Id, Id>> {
    Some(matched.pairs.iter().map(|(b, a)| (b.id().clone(), a.id().clone())).collect())
}

/// Text to match by, ignoring case. `None` when there is none.
fn key(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_lowercase())
}

fn path_key(l: &Location) -> Option<String> {
    // The kind keeps a site and a room of the same name apart.
    key(&l.name).map(|name| format!("{}\u{1}{name}", l.kind))
}

fn or(text: &str, fallback: &str) -> String {
    let text = text.trim();
    if text.is_empty() { fallback.to_owned() } else { text.to_owned() }
}

fn opt(text: &Option<String>) -> &str {
    text.as_deref().unwrap_or_default().trim()
}

/// One of the two designs. The older one carries maps from its ids to the newer
/// one's, so that what refers to a rack or device compares in one set of ids.
struct Side<'a> {
    doc: &'a Document,
    devices: Option<HashMap<Id, Id>>,
    racks: Option<HashMap<Id, Id>>,
    places: Option<HashMap<Id, Id>>,
    services: Option<HashMap<Id, Id>>,
    people: Option<HashMap<Id, Id>>,
    plans: Option<HashMap<Id, Id>>,
    /// Where things stand on floor plans.
    spots: HashMap<(&'a SpotKind, &'a Id), &'a Spot>,
    /// What each device outside a rack is plugged into.
    plugs: HashMap<&'a Id, Vec<&'a Plug>>,
    /// What the lengths of cables are shown in.
    unit: LengthUnit,
    /// Places in full, each worked out once: many things may be in one.
    paths: RefCell<HashMap<Id, String>>,
}

/// An id that went away gets a mark no real id has, so it equals nothing.
fn mapped(map: &Option<HashMap<Id, Id>>, id: &Id) -> String {
    match map {
        Some(map) => map.get(id).map_or_else(|| format!("\0{id}"), Id::to_string),
        None => id.to_string(),
    }
}

impl<'a> Side<'a> {
    fn new(doc: &'a Document) -> Self {
        let mut plugs: HashMap<&Id, Vec<&Plug>> = HashMap::new();
        for plug in doc.plugs.iter() {
            plugs.entry(&plug.device_id).or_default().push(plug);
        }
        Self {
            doc,
            devices: None,
            racks: None,
            places: None,
            services: None,
            people: None,
            plans: None,
            spots: doc
                .spots
                .iter()
                .rev() // The first of several is the one.
                .filter(|s| doc.is_standing(s))
                .map(|s| ((&s.what.kind, &s.what.id), s))
                .collect(),
            plugs,
            unit: LengthUnit::default(),
            paths: RefCell::default(),
        }
    }

    fn service(&self, id: &Id) -> Option<String> {
        self.doc.services.get(id.as_str()).map(|s| or(&s.name, "(unnamed)"))
    }

    fn pool(&self, id: &Id) -> Option<String> {
        let all = self.doc.devices.iter().flat_map(|d| &d.pools);
        all.into_iter().find(|p| p.id == *id).map(|p| or(&p.name, "(unnamed)"))
    }

    /// A VLAN or a subnet by its name.
    fn network(&self, id: &Id) -> Option<String> {
        let vlan = self.doc.vlans.get(id.as_str()).map(|v| or(&v.name, &format!("VLAN {}", v.vlan_id)));
        vlan.or_else(|| {
            let subnet = self.doc.subnets.get(id.as_str())?;
            Some(or(subnet.name.as_deref().unwrap_or_default(), &subnet.cidr))
        })
    }

    fn device_name(&self, id: &Id) -> String {
        match self.doc.devices.get(id.as_str()) {
            Some(d) => or(&d.name, "(unnamed)"),
            None => "(missing device)".into(),
        }
    }

    /// What something runs on or needs, as compared and as shown.
    fn targets<'t>(&self, targets: impl IntoIterator<Item = &'t Target>, between: &str) -> (String, String) {
        let (mut keys, mut names) = (Vec::new(), Vec::new());
        for target in targets {
            let id = target.id.as_ref();
            let (key, name) = match (&target.kind, id) {
                (TargetKind::Internet, _) => (String::new(), "the internet".to_owned()),
                (TargetKind::Device, Some(id)) => (mapped(&self.devices, id), self.device_name(id)),
                (TargetKind::Service, Some(id)) => {
                    let name = self.doc.services.get(id.as_str()).map(|s| or(&s.name, "(unnamed)"));
                    (mapped(&self.services, id), name.unwrap_or_else(|| "(missing service)".into()))
                }
                (kind, id) => (id.map_or_else(String::new, Id::to_string), kind.to_string()),
            };
            keys.push(format!("{}\u{1}{key}", target.kind));
            names.push(name);
        }
        (keys.join("\u{2}"), names.join(between))
    }

    fn needs(&self, needs: &[Need]) -> (String, String) {
        let (mut keys, mut names) = (Vec::new(), Vec::new());
        for need in needs {
            let (key, name) = self.targets(&need.any_of, " or ");
            let role = need.role.as_deref().unwrap_or("something");
            let open = need.open_name();
            let mut name = match open {
                Some(open) => format!("“{open}”, not known yet"),
                None if name.is_empty() => format!("{role}, not chosen yet"),
                None => name,
            };
            if need.at_least.is_some_and(|n| n > 1) {
                name = format!("{} of {name}", need.at_least.unwrap_or(1));
            }
            if need.is_optional() {
                name += " (can do without)";
            }
            keys.push(format!("{key}\u{3}{}\u{3}{:?}\u{3}{open:?}", need.is_optional(), need.at_least));
            names.push(name);
        }
        (keys.join("\u{4}"), names.join(", "))
    }

    fn names_of(&self, people: &[Id]) -> (String, String) {
        let name = |id: &Id| {
            let person = self.doc.people.get(id.as_str());
            person.map_or_else(|| "(missing person)".to_owned(), |p| or(&p.name, "(unnamed)"))
        };
        let keys: Vec<String> = people.iter().map(|id| mapped(&self.people, id)).collect();
        (keys.join("\u{1}"), people.iter().map(name).collect::<Vec<_>>().join(", "))
    }

    fn plugged(&self, device: &Id) -> (String, String) {
        let (mut keys, mut names) = (Vec::new(), Vec::new());
        for plug in self.plugs.get(device).into_iter().flatten() {
            let into = plug.into_id.as_ref();
            keys.push(into.map_or_else(String::new, |id| mapped(&self.devices, id)));
            names.push(into.map_or_else(|| "the wall".to_owned(), |id| self.device_name(id)));
        }
        (keys.join("\u{1}"), names.join(", "))
    }

    fn port_name(&self, device: &Id, port: &Id) -> Option<&str> {
        let name = self.doc.devices.get(device.as_str())?.interface(port.as_str())?.name.trim();
        (!name.is_empty()).then_some(name)
    }

    /// Both ends in a fixed order, so swapping source and target is no change.
    fn link_ends(&self, l: &Link) -> [(String, String); 2] {
        let end = |device: &Id, port: &Option<Id>, label: &Option<String>| {
            let named = || port.as_ref().and_then(|p| self.port_name(device, p)).unwrap_or_default();
            let label = opt(label);
            (mapped(&self.devices, device), if label.is_empty() { named() } else { label }.to_owned())
        };
        let mut ends = [
            end(&l.source_id, &l.source_iface_id, &l.source_interface),
            end(&l.target_id, &l.target_iface_id, &l.target_interface),
        ];
        ends.sort_unstable();
        ends
    }

    fn link_title(&self, l: &Link) -> String {
        format!("{} ↔ {}", self.device_name(&l.source_id), self.device_name(&l.target_id))
    }

    fn link_key(&self, l: &Link) -> Option<String> {
        let [(a, port_a), (b, port_b)] = self.link_ends(l);
        let known = !a.starts_with('\0') && !b.starts_with('\0');
        known.then(|| format!("{a}\u{1}{b}\u{1}{port_a}\u{1}{port_b}").to_lowercase())
    }

    fn cable_end(&self, end: &PortRef) -> String {
        let port = self.port_name(&end.device_id, &end.iface_id).unwrap_or(end.iface_id.as_str());
        format!("{}:{port}", self.device_name(&end.device_id))
    }

    fn cable_title(&self, c: &RackCable) -> String {
        format!("{} ↔ {}", self.cable_end(&c.a_end), self.cable_end(&c.b_end))
    }

    /// Ports go by name, so ports made again with new ids are still the same ones.
    fn cable_key(&self, c: &RackCable) -> String {
        let mut ends = [&c.a_end, &c.b_end].map(|end| {
            let port = self.port_name(&end.device_id, &end.iface_id).unwrap_or(end.iface_id.as_str());
            format!("{}\u{1}{}", mapped(&self.devices, &end.device_id), port.to_lowercase())
        });
        ends.sort_unstable();
        ends.join("\u{2}")
    }

    /// A place as compared and as shown: a location, or older free text.
    fn place(&self, id: &Option<Id>, text: &Option<String>) -> (String, String) {
        match id {
            Some(id) => {
                let mut paths = self.paths.borrow_mut();
                let path = paths.entry(id.clone()).or_insert_with(|| location_path(self.doc, id));
                (format!("\u{1}{}", mapped(&self.places, id)), or(path, "(missing location)"))
            }
            None => (opt(text).to_owned(), opt(text).to_owned()),
        }
    }

    fn plan_title(&self, plan: &FloorPlan) -> String {
        match &plan.location_id {
            Some(id) if self.doc.locations.contains(id.as_str()) => self.place(&Some(id.clone()), &None).1,
            _ => "(no floor)".into(),
        }
    }

    fn room_title(&self, outline: &RoomOutline) -> String {
        let room = outline.location_id.as_ref().and_then(|id| self.doc.locations.get(id.as_str()));
        room.map_or_else(|| "(no room)".into(), |l| or(&l.name, "(unnamed)"))
    }

    /// Where something stands: the plan and the room as compared, and as shown.
    fn standing(&self, kind: &SpotKind, id: &Id) -> Option<(&'a Spot, String, String)> {
        let spot = *self.spots.get(&(kind, id))?;
        let plan = self.doc.floor_plans.get(spot.floor_plan_id.as_str())?;
        let (mut key, mut shown) = (mapped(&self.plans, &plan.id), self.plan_title(plan));
        if let Some(room) = self.doc.outline_at(&plan.id, spot.at()) {
            key += &format!(
                "\u{1}{}",
                room.location_id.as_ref().map_or_else(String::new, |id| mapped(&self.places, id))
            );
            shown += &format!(", {}", self.room_title(room));
        }
        Some((spot, key, shown))
    }

    fn slot(&self, d: &Device) -> (String, String) {
        let Some(rack_id) = &d.rack_id else { return ("none".into(), "not racked".into()) };
        let rack = self.doc.racks.get(rack_id.as_str());
        let (span, side) = (d.ru_span.unwrap_or(1).max(1), d.side.as_ref().unwrap_or(&Face::Front));
        let bay = d.bay.as_ref().filter(|b| **b != Bay::Full);
        let rail = d.mount == Some(Mount::Rail);
        let mut shown = vec![rack.map_or_else(|| rack_id.to_string(), |r| or(&r.name, "(unnamed rack)"))];
        match d.ru {
            _ if rail => shown.push("0U rail".into()),
            Some(ru) if span > 1 => shown.push(format!("U{ru}–{}", ru.saturating_add(span - 1))),
            Some(ru) => shown.push(format!("U{ru}")),
            None => {}
        }
        shown.push(side.to_string());
        shown.extend(bay.map(|b| format!("{b} bay")));
        let key = format!("{}|{:?}|{span}|{side}|{bay:?}|{rail}", mapped(&self.racks, rack_id), d.ru);
        (key, shown.join(" · "))
    }
}

// Field by field.

/// Collects the fields that differ. Blank and absent are the same thing.
#[derive(Default)]
struct Fields(Vec<FieldChange>);

impl Fields {
    fn push(&mut self, field: &str, label: &str, before: &str, after: &str) {
        self.0.push(FieldChange {
            field: field.into(),
            label: label.into(),
            before: clip(before, MAX_VALUE),
            after: clip(after, MAX_VALUE),
        });
    }

    fn text(&mut self, field: &str, label: &str, before: &str, after: &str) {
        let (before, after) = (before.trim(), after.trim());
        if before != after {
            self.push(field, label, before, after);
        }
    }

    fn opt(&mut self, field: &str, label: &str, before: &Option<String>, after: &Option<String>) {
        self.text(field, label, opt(before), opt(after));
    }

    fn notes(&mut self, before: &Option<String>, after: &Option<String>) {
        if opt(before) != opt(after) {
            self.push("notes", "Notes", &clip(opt(before), MAX_NOTES), &clip(opt(after), MAX_NOTES));
        }
    }

    /// Numbers, and words with a fixed set of values.
    fn value<T: Display + PartialEq>(
        &mut self,
        field: &str,
        label: &str,
        before: Option<T>,
        after: Option<T>,
    ) {
        if before != after {
            let show = |v: Option<T>| v.map(|v| v.to_string()).unwrap_or_default();
            self.push(field, label, &show(before), &show(after));
        }
    }

    /// Values compared by one thing and shown as another.
    fn shown(&mut self, field: &str, label: &str, before: (String, String), after: (String, String)) {
        if before.0 != after.0 {
            self.push(field, label, &before.1, &after.1);
        }
    }
}

type Sides<'s, 'a> = (&'s Side<'a>, &'s Side<'a>);

/// Where a thing stands on a floor plan. Unlike a place on the diagram that is a fact about
/// it, so a move within a room counts too.
fn compare_spots(f: &mut Fields, kind: &SpotKind, (b, a): (&Id, &Id), (old, new): Sides) {
    let (was, is) = (old.standing(kind, b), new.standing(kind, a));
    let (Some((from, was_at, before)), Some((to, is_at, after))) = (&was, &is) else {
        let shown =
            |s: &Option<(&Spot, String, String)>| s.as_ref().map_or_else(String::new, |s| s.2.clone());
        return f.text("spot", "On the floor plan", &shown(&was), &shown(&is));
    };
    if was_at != is_at {
        return f.push("spot", "On the floor plan", before, after);
    }
    let mut change = Vec::new();
    let away = (from.x - to.x).hypot(from.y - to.y);
    let plan = new.doc.floor_plans.get(to.floor_plan_id.as_str());
    let per_unit = plan.and_then(|p| p.metres_per_unit);
    // Less than that is rounding, or a hand that shook.
    let least = plan.map_or(0., |p| p.width.max(p.height) / 2000.);
    if away > least {
        change.push(match per_unit.map(|m| new.unit.text(LengthUnit::Metres.to_feet(away * m))) {
            Some(length) if !length.is_empty() => format!("moved {length}"),
            _ => "moved".into(),
        });
    }
    let turn = |s: &Spot| s.turn.unwrap_or(0.).rem_euclid(360.).round() % 360.;
    if turn(from) != turn(to) {
        change.push(format!("turned from {}\u{b0} to {}\u{b0}", turn(from), turn(to)));
    }
    if !change.is_empty() {
        f.push("spot", "On the floor plan", before, &format!("{after}, {}", change.join(", ")));
    }
}

fn compare_plans(f: &mut Fields, b: &FloorPlan, a: &FloorPlan, (old, new): Sides) {
    f.shown("floor", "Floor", old.place(&b.location_id, &None), new.place(&a.location_id, &None));
    let picture = |p: &FloorPlan| p.picture.as_ref().map(|p| p.picture_id.clone());
    match (picture(b), picture(a)) {
        (was, is) if was == is => {}
        (None, _) => f.push("picture", "Picture", "", "added"),
        (_, None) => f.push("picture", "Picture", "present", "removed"),
        _ => f.push("picture", "Picture", "present", "another one"),
    }
    let scale = |p: &FloorPlan, unit: LengthUnit| {
        let length = |n: f64| unit.text(LengthUnit::Metres.to_feet(n));
        p.metres_per_unit
            .map_or_else(String::new, |m| format!("{} by {}", length(p.width * m), length(p.height * m)))
    };
    if b.metres_per_unit != a.metres_per_unit {
        f.push("scale", "Scale", &scale(b, new.unit), &scale(a, new.unit));
    }
    f.value("north", "North", b.north, a.north);
    let drawn = |side: &Side, plan: &FloorPlan| {
        let own = side.doc.room_outlines.iter().filter(|o| o.floor_plan_id == plan.id);
        let mut names: Vec<(String, String)> = own
            .map(|o| {
                (
                    o.location_id.as_ref().map_or_else(String::new, |id| mapped(&side.places, id)),
                    side.room_title(o),
                )
            })
            .collect();
        names.sort_by(|a, b| a.0.cmp(&b.0));
        let keys: Vec<String> = names.iter().map(|n| n.0.clone()).collect();
        names.sort_by(|a, b| natural_cmp(&a.1, &b.1));
        (keys.join("\u{1}"), names.into_iter().map(|n| n.1).collect::<Vec<_>>().join(", "))
    };
    f.shown("rooms", "Rooms drawn", drawn(old, b), drawn(new, a));
    for o in new.doc.room_outlines.iter().filter(|o| o.floor_plan_id == a.id) {
        if old.doc.room_outlines.get(o.id.as_str()).is_some_and(|was| was.corners != o.corners) {
            let label = format!("Outline of {}", new.room_title(o));
            f.push(&format!("outline:{}", o.id), &label, "", "changed");
        }
    }
}

fn compare_devices(f: &mut Fields, b: &Device, a: &Device, (old, new): Sides) {
    f.text("name", "Name", &b.name, &a.name);
    f.value("type", "Type", Some(&b.device_type), Some(&a.device_type));
    // The usual look is stored as nothing, so it is compared and shown by its name.
    let look = |d: &Device| {
        let shown = |label: &str| (d.look_word().unwrap_or_default().to_owned(), label.to_owned());
        match d.shown_look() {
            _ if d.look_word().is_some() && d.known_look().is_none() => shown("One from a newer version"),
            Some(look) => shown(look.label),
            None => shown(""),
        }
    };
    if b.device_type == a.device_type {
        f.shown("look", "Look", look(b), look(a));
    }
    f.opt("vendor", "Vendor", &b.vendor, &a.vendor);
    f.opt("model", "Model", &b.model, &a.model);
    f.opt("role", "Role", &b.role, &a.role);
    let (was, is) = (old.place(&b.location_id, &b.location), new.place(&a.location_id, &a.location));
    f.shown("location", "Location", was, is);
    f.opt("managementIp", "Management IP", &b.management_ip, &a.management_ip);
    f.opt("hostname", "Name in the network", &b.hostname, &a.hostname);
    f.opt("system", "System", &b.system, &a.system);
    f.text("hardware", "Inside it", &inside_of(b), &inside_of(a));
    f.text("pools", "Storage", &pools_of(b), &pools_of(a));
    f.text("wifi", "Wi-Fi", &wifi_of(b), &wifi_of(a));
    // Absent means active, and feed A, by the format's own rules.
    let status = |d: &Device| d.status.clone().unwrap_or(Lifecycle::Active);
    f.value("status", "Status", Some(status(b)), Some(status(a)));
    f.opt("serial", "Serial", &b.serial, &a.serial);
    f.opt("assetTag", "Asset tag", &b.asset_tag, &a.asset_tag);
    f.opt("owner", "Owner", &b.owner, &a.owner);
    f.opt("warrantyExpiry", "Warranty expiry", &b.warranty_expiry, &a.warranty_expiry);
    f.notes(&b.notes, &a.notes);
    f.shown("placement", "Rack position", old.slot(b), new.slot(a));
    compare_spots(f, &SpotKind::Device, (&b.id, &a.id), (old, new));
    f.value("watts", "Power draw (W)", b.watts, a.watts);
    let feed = |d: &Device| d.power_feed.clone().unwrap_or(PowerFeed::A);
    f.value("powerFeed", "Power feed", Some(feed(b)), Some(feed(a)));
    f.value("weightKg", "Weight (kg)", b.weight_kg, a.weight_kg);
    f.value("depthMm", "Depth (mm)", b.depth_mm, a.depth_mm);
    f.value(PRICE, "Price (USD)", b.price_usd, a.price_usd);
    f.value("airflow", "Airflow", b.airflow.as_ref(), a.airflow.as_ref());
    f.value("topologyRole", "Topology role", b.topology_role.as_ref(), a.topology_role.as_ref());
    f.value("ratedAmps", "Rated amps", b.rated_amps, a.rated_amps);
    f.value("ratedVolts", "Rated volts", b.rated_volts, a.rated_volts);
    f.value("ratedPhases", "Rated phases", b.rated_phases, a.rated_phases);
    f.value("ratedWatts", "Rated watts", b.rated_watts, a.rated_watts);
    f.value("batteryWh", "Battery (Wh)", b.battery_wh, a.battery_wh);
    f.value("redundancy", "Spare supplies", b.redundancy.as_ref(), a.redundancy.as_ref());
    f.shown("plugs", "Plugged into", old.plugged(&b.id), new.plugged(&a.id));
    compare_parts(f, &b.parts, &a.parts);
    compare_ports(f, &b.interfaces, &a.interfaces);
}

fn joined<T>(all: &[T], one: impl Fn(&T) -> String) -> String {
    all.iter().map(one).collect::<Vec<_>>().join("; ")
}

fn inside_of(device: &Device) -> String {
    joined(&device.hardware, Hardware::words)
}

fn pools_of(device: &Device) -> String {
    let words = |p: &Pool| {
        let more =
            [p.layout.as_deref(), p.size.as_deref()].into_iter().flatten().filter(|t| !t.trim().is_empty());
        std::iter::once(p.name.as_str()).chain(more).collect::<Vec<_>>().join(", ")
    };
    joined(&device.pools, words)
}

fn wifi_of(device: &Device) -> String {
    joined(&device.wifi, |w| match w.vlan {
        Some(vlan) => format!("{} on VLAN {vlan}", w.name),
        None => w.name.clone(),
    })
}

/// What a network may reach, in words. `None` when nobody has said.
fn reach_of(all: &Option<Vec<MayReach>>, side: &Side) -> Option<String> {
    let all = all.as_ref()?;
    if all.is_empty() {
        return Some("nothing".into());
    }
    let one = |own: &MayReach| {
        let name = match &own.kind {
            ReachKind::Internet => "the internet".to_owned(),
            _ => own
                .to_id
                .as_ref()
                .and_then(|id| side.network(id))
                .unwrap_or_else(|| "something that is gone".into()),
        };
        match own.only.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            Some(only) => format!("{name} ({only})"),
            None => name,
        }
    };
    Some(all.iter().map(one).collect::<Vec<_>>().join(", "))
}

fn compare_services(f: &mut Fields, b: &Service, a: &Service, (old, new): Sides) {
    f.text("name", "Name", &b.name, &a.name);
    f.opt("kind", "Kind", &b.kind, &a.kind);
    let place = |s: &Service, side: &Side| match s.open_place() {
        Some(open) => (open.to_owned(), format!("“{open}”, not known yet")),
        None => side.targets(&s.runs_on, ", then "),
    };
    f.shown("runsOn", "Runs on", place(b, old), place(a, new));
    f.shown("needs", "Needs", old.needs(&b.needs), new.needs(&a.needs));
    f.text("ports", "Ports", &ports_of(b), &ports_of(a));
    f.opt("address", "Address", &b.address, &a.address);
    f.opt("publicName", "Name for people", &b.public_name, &a.public_name);
    f.value("reach", "Reached from", b.reach.as_ref(), a.reach.as_ref());
    let through =
        |s: &Service, side: &Side| s.through_id.iter().filter_map(|id| side.service(id)).collect::<String>();
    f.text("through", "Reached through", &through(b, old), &through(a, new));
    let pool = |s: &Service, side: &Side| s.pool_id.iter().filter_map(|id| side.pool(id)).collect::<String>();
    f.text("pool", "Is on", &pool(b, old), &pool(a, new));
    f.opt("size", "Size", &b.size, &a.size);
    f.opt("network", "Network", &b.network, &a.network);
    f.shown("keepers", "Looked after by", old.names_of(&b.keepers), new.names_of(&a.keepers));
    f.opt("data", "Data", &b.data, &a.data);
    f.shown("dataOn", "Data is on", old.targets(&b.data_on, ", "), new.targets(&a.data_on, ", "));
    f.opt("backup", "Backup", &b.backup, &a.backup);
    f.shown("backupTo", "Backed up to", old.targets(&b.backup_to, ", "), new.targets(&a.backup_to, ", "));
    f.opt("start", "How to start it", &b.start, &a.start);
    f.value("startOrder", "Start again", b.start_order.as_ref(), a.start_order.as_ref());
    f.opt("priority", "Priority", &b.priority, &a.priority);
    f.opt("version", "Version", &b.version, &a.version);
    f.opt("image", "Image", &b.image, &a.image);
    f.opt("project", "Compose project", &b.project, &a.project);
    f.opt("container", "Container", &b.container, &a.container);
    let status = |s: &Service| s.status.clone().unwrap_or(Lifecycle::Active);
    f.value("status", "Status", Some(status(b)), Some(status(a)));
    f.notes(&b.notes, &a.notes);
}

/// "80, 443/udp, 8000–8010"
fn ports_of(service: &Service) -> String {
    let one = |p: &ServicePort| {
        let mut text = p.port.map_or_else(|| "?".to_owned(), |n| n.to_string());
        if let Some(to) = p.to {
            text += &format!("–{to}");
        }
        if let Some(protocol) = p.protocol.as_ref().filter(|p| **p != Protocol::Tcp) {
            text += &format!("/{protocol}");
        }
        text
    };
    service.ports.iter().map(one).collect::<Vec<_>>().join(", ")
}

fn compare_people(f: &mut Fields, b: &Person, a: &Person, (old, new): Sides) {
    f.text("name", "Name", &b.name, &a.name);
    f.value("kind", "Kind", Some(&b.kind), Some(&a.kind));
    f.value("size", "How many", b.size, a.size);
    f.opt("role", "Role", &b.role, &a.role);
    f.opt("contact", "Contact", &b.contact, &a.contact);
    let at = |side: &Side, devices: &[Id]| {
        let targets: Vec<Target> = devices.iter().cloned().map(Target::device).collect();
        side.targets(&targets, ", ")
    };
    f.shown("devices", "Works at", at(old, &b.devices), at(new, &a.devices));
    f.shown("teams", "Teams", old.names_of(&b.teams), new.names_of(&a.teams));
    f.shown("needs", "Uses", old.needs(&b.needs), new.needs(&a.needs));
    f.notes(&b.notes, &a.notes);
}

/// Parts by their ids. Where one stands is how the drawing looks, and not told.
fn compare_parts(f: &mut Fields, before: &[DevicePart], after: &[DevicePart]) {
    // The same drawing stands in both, and a design has many of them.
    if before == after {
        return;
    }
    let named = |p: &DevicePart| match p.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        Some(name) => name.to_owned(),
        None => p.kind.as_str().replace('-', " "),
    };
    let what = |p: &DevicePart| {
        let mut words = vec![p.kind.as_str().replace('-', " ")];
        words.extend(p.is_empty().then(|| "empty".to_owned()));
        words.extend(p.watts.map(|w| format!("{w} W")));
        words.extend(p.feed.as_ref().map(|feed| format!("feed {feed}")));
        words.join(", ")
    };
    let old: HashMap<&Id, &DevicePart> = before.iter().map(|p| (&p.id, p)).collect();
    let new: HashSet<&Id> = after.iter().map(|p| &p.id).collect();
    for part in after {
        let label = format!("Part {}", named(part));
        let was = old.get(&part.id).map(|p| what(p)).unwrap_or_default();
        f.text(&format!("part:{}", part.id), &label, &was, &what(part));
    }
    for part in before.iter().filter(|p| !new.contains(&p.id)) {
        f.text(&format!("part:{}", part.id), &format!("Part {}", named(part)), &what(part), "");
    }
}

fn compare_ports(f: &mut Fields, before: &[Interface], after: &[Interface]) {
    if before == after {
        return;
    }
    let old: HashMap<&Id, &Interface> = before.iter().map(|p| (&p.id, p)).collect();
    let new: HashMap<&Id, &Interface> = after.iter().map(|p| (&p.id, p)).collect();
    let mut ports = Matched {
        pairs: before.iter().filter_map(|b| Some((b, *new.get(&b.id)?))).collect(),
        added: after.iter().filter(|a| !old.contains_key(&a.id)).collect(),
        removed: before.iter().filter(|b| !new.contains_key(&b.id)).collect(),
    };
    // A port's id means nothing to a person, so names always fill in.
    ports.pair_by_key(|p| key(&p.name), |p| key(&p.name));

    let mut rows: Vec<(String, FieldChange)> = Vec::new();
    let mut add = |port: &Interface, change: FieldChange| {
        let name = or(&port.name, "(unnamed)");
        let (field, label) = match change.field.as_str() {
            "" => (format!("port:{name}"), format!("Port {name}")),
            field => (format!("port:{name}:{field}"), format!("Port {name} · {}", change.label)),
        };
        rows.push((name, FieldChange { field, label, ..change }));
    };
    let whole = |before: &str, after: &str| FieldChange {
        field: String::new(),
        label: String::new(),
        before: before.into(),
        after: after.into(),
    };
    ports.added.iter().for_each(|p| add(p, whole("", "added")));
    ports.removed.iter().for_each(|p| add(p, whole("present", "removed")));
    for (b, a) in ports.pairs {
        let mut f = Fields::default();
        if key(&b.name) != key(&a.name) {
            f.text("name", "Name", &b.name, &a.name);
        }
        f.opt("kind", "Type", &b.kind, &a.kind);
        f.opt("speed", "Speed", &b.speed, &a.speed);
        f.opt("module", "Module", &module(b), &module(a));
        f.value("vlan", "VLAN", b.vlan, a.vlan);
        let tags = |p: &Interface| p.tagged_vlans.iter().map(u16::to_string).collect::<Vec<_>>().join(", ");
        f.text("taggedVlans", "Tagged VLANs", &tags(b), &tags(a));
        f.opt("ip", "IP", &b.ip, &a.ip);
        f.notes(&b.notes, &a.notes);
        f.0.into_iter().for_each(|change| add(a, change));
    }
    rows.sort_by(|a, b| natural_cmp(&a.0, &b.0).then_with(|| a.1.field.cmp(&b.1.field)));
    f.0.extend(rows.into_iter().map(|(_, change)| change));
}

/// A module by its name, or in the words it was typed in.
fn module(port: &Interface) -> Option<String> {
    let text = port.module.as_deref()?.trim();
    Some(Module::find(text).map_or(text, |m| m.name).to_owned())
}

fn compare_links(f: &mut Fields, b: &Link, a: &Link, (old, new): Sides) {
    let (was, is) = (old.link_ends(b), new.link_ends(a));
    let ends = |e: &[(String, String); 2]| format!("{}\u{1}{}", e[0].0, e[1].0);
    f.shown("endpoints", "Endpoints", (ends(&was), old.link_title(b)), (ends(&is), new.link_title(a)));
    let ports = |e: &[(String, String); 2]| match (e[0].1.as_str(), e[1].1.as_str()) {
        ("", "") => String::new(),
        (x, y) => format!("{} ↔ {}", or(x, "?"), or(y, "?")),
    };
    f.text("ports", "Ports", &ports(&was), &ports(&is));
    f.opt("bandwidth", "Bandwidth", &b.bandwidth, &a.bandwidth);
    f.opt("linkType", "Link type", &b.link_type, &a.link_type);
    f.value("mode", "Mode", b.mode.as_ref(), a.mode.as_ref());
    f.opt("vlan", "VLAN", &b.vlan, &a.vlan);
    f.opt("nativeVlan", "Native VLAN", &b.native_vlan, &a.native_vlan);
    f.opt("lacp", "LACP", &b.lacp, &a.lacp);
    f.opt("circuitId", "Circuit ID", &b.circuit_id, &a.circuit_id);
    let feeds = |l: &Link| l.poe.map(|p| if p { "yes" } else { "no" });
    f.value("poe", "Power over the cable", feeds(b), feeds(a));
    f.opt("speedDown", "Speed down", &b.speed_down, &a.speed_down);
    f.opt("speedUp", "Speed up", &b.speed_up, &a.speed_up);
    f.opt("name", "Name", &b.name, &a.name);
}

fn compare_subnets(f: &mut Fields, b: &Subnet, a: &Subnet, (old, new): Sides) {
    f.opt("name", "Name", &b.name, &a.name);
    f.text("cidr", "Range", &b.cidr, &a.cidr);
    f.opt("gateway", "Gateway", &b.gateway, &a.gateway);
    f.value("vlanId", "VLAN", b.vlan_id, a.vlan_id);
    f.opt("zone", "Zone", &b.zone, &a.zone);
    f.opt("mayReach", "May reach", &reach_of(&b.may_reach, old), &reach_of(&a.may_reach, new));
    f.notes(&b.notes, &a.notes);
}

fn compare_vlans(f: &mut Fields, b: &Vlan, a: &Vlan, (old, new): Sides) {
    f.value("vlanId", "VLAN ID", Some(b.vlan_id), Some(a.vlan_id));
    f.text("name", "Name", &b.name, &a.name);
    f.opt("zone", "Zone", &b.zone, &a.zone);
    f.opt("mayReach", "May reach", &reach_of(&b.may_reach, old), &reach_of(&a.may_reach, new));
    f.notes(&b.notes, &a.notes);
}

fn compare_racks(f: &mut Fields, b: &Rack, a: &Rack, (old, new): Sides) {
    f.text("name", "Name", &b.name, &a.name);
    f.value("ruHeight", "Height (U)", Some(b.ru_height), Some(a.ru_height));
    f.value("depthMm", "Depth (mm)", b.depth_mm, a.depth_mm);
    f.value("floorMm", "Above the floor (mm)", b.floor_mm, a.floor_mm);
    f.value("maxWatts", "Max power (W)", b.max_watts, a.max_watts);
    f.value("maxWeightKg", "Max weight (kg)", b.max_weight_kg, a.max_weight_kg);
    f.opt("presetId", "Preset", &b.preset_id, &a.preset_id);
    f.value("postType", "Post type", b.post_type.as_ref(), a.post_type.as_ref());
    f.value("widthIn", "Width (in)", b.width_in, a.width_in);
    f.shown("site", "Location", old.place(&b.location_id, &b.site), new.place(&a.location_id, &a.site));
    compare_spots(f, &SpotKind::Rack, (&b.id, &a.id), (old, new));
    f.notes(&b.notes, &a.notes);
}

fn compare_cables(f: &mut Fields, b: &RackCable, a: &RackCable, (old, new): Sides) {
    let ends = |side: &Side, c: &RackCable| (side.cable_key(c), side.cable_title(c));
    f.shown("endpoints", "Endpoints", ends(old, b), ends(new, a));
    f.opt("label", "Label", &b.label, &a.label);
    let length = |feet: Option<f64>| feet.map(|feet| new.unit.text(feet));
    f.opt("lengthFt", "Length", &length(b.length_ft), &length(a.length_ft));
    f.text("color", "Colour", &b.color.to_lowercase(), &a.color.to_lowercase());
    let kind = |c: &RackCable| c.kind.as_ref().map(|k| cable::name(k).to_owned());
    f.opt("kind", "Kind", &kind(b), &kind(a));
    f.value("status", "Status", b.status.as_ref(), a.status.as_ref());
    f.value("asIs", "Left as it is", b.as_is, a.as_is);
    f.notes(&b.notes, &a.notes);
}

fn compare_locations(f: &mut Fields, b: &Location, a: &Location, (old, new): Sides) {
    f.text("name", "Name", &b.name, &a.name);
    f.value("kind", "Kind", Some(&b.kind), Some(&a.kind));
    f.opt("code", "Code", &b.code, &a.code);
    f.shown("parent", "Inside", old.place(&b.parent_id, &None), new.place(&a.parent_id, &None));
    f.opt("color", "Colour", &b.color, &a.color);
    f.notes(&b.notes, &a.notes);
}

fn compare_rules(diff: &mut DesignDiff, old: &Side, new: &Side) {
    let (before, after) = (old.doc, new.doc);
    fn enforced(doc: &Document) -> HashSet<&str> {
        doc.enforced_rules.iter().flatten().map(String::as_str).collect()
    }
    let (was, is) = (enforced(before), enforced(after));
    let yes_no = |on: bool| if on { "yes" } else { "no" };
    let compare_enforced = |f: &mut Fields, b: &str, a: &str| {
        f.text("enforced", "Enforced", yes_no(was.contains(b)), yes_no(is.contains(a)));
    };

    let built_in = |id: &str| BuiltIn::from_id(id).map_or_else(|| id.to_owned(), |r| r.label().to_owned());
    let mut seen = HashSet::new();
    for id in before.invariants.iter().chain(&after.invariants).filter(|id| seen.insert(id.as_str())) {
        let mut f = Fields::default();
        let change = match (before.invariants.contains(id), after.invariants.contains(id)) {
            (true, false) => Change::Removed,
            (false, _) => Change::Added,
            (true, true) => {
                compare_enforced(&mut f, id, id);
                Change::Changed
            }
        };
        diff.add(DiffKind::Rule, change, &id.as_str().into(), built_in(id), f);
    }

    let mut rules = Matched {
        pairs: Vec::new(),
        added: after.custom_rules.iter().collect(),
        removed: before.custom_rules.iter().collect(),
    };
    rules.added.retain(|r| !before.custom_rules.contains(r.id.as_str()));
    rules.removed.retain(|r| match after.custom_rules.get(r.id.as_str()) {
        Some(a) => {
            rules.pairs.push((*r, a));
            false
        }
        None => true,
    });
    // A rule's id means nothing to a person either; what it says does.
    let says = |r: &CustomRule| {
        let parts = [r.kind.as_str(), &r.from_role, &r.to_role, opt(&r.subnet), opt(&r.pattern)];
        Some(parts.map(|p| p.trim().to_lowercase()).join("\u{1}"))
    };
    rules.pair_by_key(says, says);
    diff.add_all(
        DiffKind::Rule,
        &rules,
        (old, new),
        |r, _| rule_label(r),
        |f, b, a, _| {
            f.value("kind", "Kind", Some(&b.kind), Some(&a.kind));
            f.text("fromRole", "Applies to", &b.from_role, &a.from_role);
            f.text("toRole", "Target", &b.to_role, &a.to_role);
            f.value("min", "Minimum", Some(b.min), Some(a.min));
            f.opt("subnet", "Subnet", &b.subnet, &a.subnet);
            f.opt("pattern", "Name pattern", &b.pattern, &a.pattern);
            compare_enforced(f, b.id.as_str(), a.id.as_str());
        },
    );
}

fn subnet_title(s: &Subnet) -> String {
    match opt(&s.name) {
        "" => or(&s.cidr, "(no range)"),
        name => format!("{name} ({})", s.cidr.trim()),
    }
}

fn vlan_title(v: &Vlan) -> String {
    format!("VLAN {} {}", v.vlan_id, v.name.trim()).trim_end().to_owned()
}

fn note_text(o: &CanvasObject) -> String {
    let ObjectContent::Text { blocks, .. } = &o.content else { return String::new() };
    let line = |spans: &Vec<Span>| spans.iter().map(|s| s.text.as_str()).collect::<String>();
    let text: Vec<String> = blocks
        .iter()
        .map(|b| match b {
            Block::Heading { spans, .. }
            | Block::Subheading { spans, .. }
            | Block::Paragraph { spans, .. } => line(spans),
            Block::Bullets { items, .. } | Block::Numbers { items, .. } => {
                items.iter().map(line).collect::<Vec<_>>().join("\n")
            }
            Block::Code { text } => text.clone(),
        })
        .collect();
    text.join("\n").trim().to_owned()
}

fn note_title(o: &CanvasObject) -> String {
    let text = note_text(o);
    let first = text.lines().map(str::trim).find(|l| !l.is_empty());
    first.map_or_else(|| "(empty note)".into(), |l| clip(l, 40))
}

// The result.

impl DesignDiff {
    fn add(&mut self, kind: DiffKind, change: Change, id: &Id, name: String, fields: Fields) {
        if change != Change::Changed || !fields.0.is_empty() {
            let name = clip(&name, MAX_VALUE);
            self.entries.push(DiffEntry { kind, change, id: id.clone(), name, fields: fields.0 });
        }
    }

    fn add_all<T: Entity>(
        &mut self,
        kind: DiffKind,
        matched: &Matched<T>,
        (old, new): Sides,
        title: impl Fn(&T, &Side) -> String,
        compare: impl Fn(&mut Fields, &T, &T, Sides),
    ) {
        for b in &matched.removed {
            self.add(kind, Change::Removed, b.id(), title(b, old), Fields::default());
        }
        for a in &matched.added {
            self.add(kind, Change::Added, a.id(), title(a, new), Fields::default());
        }
        for (b, a) in &matched.pairs {
            let mut fields = Fields::default();
            compare(&mut fields, b, a, (old, new));
            if !fields.0.is_empty() {
                self.add(kind, Change::Changed, a.id(), title(a, new), fields);
            }
        }
    }

    pub fn is_identical(&self) -> bool {
        self.entries.is_empty() && self.moved == 0
    }

    /// Whether it says what something costs.
    pub fn tells_prices(&self) -> bool {
        self.entries.iter().any(|e| e.fields.iter().any(|f| f.field == PRICE))
    }

    /// The same without what things cost. A thing whose price alone has changed is not in it.
    pub fn without_prices(&self) -> Self {
        let mut out = self.clone();
        out.entries.retain_mut(|e| {
            e.fields.retain(|f| f.field != PRICE);
            e.change != Change::Changed || !e.fields.is_empty()
        });
        out
    }

    pub fn counts(&self, kind: DiffKind) -> Counts {
        let count = |change| self.entries.iter().filter(|e| e.kind == kind && e.change == change).count();
        Counts {
            added: count(Change::Added),
            removed: count(Change::Removed),
            changed: count(Change::Changed),
        }
    }

    /// Such as "3 devices added, 1 removed · 2 links added · 1 device moved".
    pub fn summary(&self) -> String {
        let noun = |kind: DiffKind, n: usize| format!("{n} {}{}", kind.noun(), if n == 1 { "" } else { "s" });
        let mut groups = Vec::new();
        for kind in DiffKind::ALL {
            let c = self.counts(kind);
            let mut parts = Vec::new();
            for (n, what) in [(c.added, "added"), (c.removed, "removed"), (c.changed, "changed")] {
                match n {
                    0 => {}
                    // The first part carries the noun.
                    _ if parts.is_empty() => parts.push(format!("{} {what}", noun(kind, n))),
                    _ => parts.push(format!("{n} {what}")),
                }
            }
            if !parts.is_empty() {
                groups.push(parts.join(", "));
            }
        }
        if self.moved > 0 {
            groups.push(format!("{} moved", noun(DiffKind::Device, self.moved)));
        }
        if groups.is_empty() { "No differences. The two designs match.".into() } else { groups.join(" · ") }
    }

    /// A change log to paste into a ticket. `names` says which two designs these are.
    pub fn to_markdown(&self, names: Option<(&str, &str)>) -> String {
        let mut out = String::from("# Design changes\n\n");
        // Writing to a String cannot fail.
        if let Some((before, after)) = names {
            let _ = writeln!(out, "Comparing **{}** → **{}**\n", escape(before), escape(after));
        }
        let _ = writeln!(out, "{}", self.summary());
        let mut heading = None;
        for e in &self.entries {
            if heading.map(|(kind, _)| kind) != Some(e.kind) {
                let _ = write!(out, "\n## {}\n", e.kind.heading());
            }
            if heading != Some((e.kind, e.change)) {
                let _ = write!(out, "\n### {}\n\n", e.change.label());
            }
            heading = Some((e.kind, e.change));
            let _ = writeln!(out, "- **{}**", escape(&e.name));
            for f in &e.fields {
                let (label, before, after) = (escape(&f.label), code(&f.before), code(&f.after));
                let _ = writeln!(out, "  - {label}: {before} → {after}");
            }
        }
        out
    }

    /// One row per changed field, or one row for a thing added or removed.
    pub fn to_csv(&self) -> String {
        let mut rows = vec!["kind,change,name,field,before,after".to_owned()];
        for e in &self.entries {
            let start = [e.kind.noun(), &e.change.label().to_lowercase(), &e.name].map(csv_cell).join(",");
            if e.fields.is_empty() {
                rows.push(format!("{start},,,"));
            }
            for f in &e.fields {
                rows.push(format!(
                    "{start},{}",
                    [&f.label, &f.before, &f.after].map(|v| csv_cell(v)).join(",")
                ));
            }
        }
        rows.join("\r\n")
    }
}

/// Keeps a device named "*core*" from restyling the ticket.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|' | '#' => out.extend(['\\', c]),
            '\n' | '\r' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn code(text: &str) -> String {
    if text.is_empty() {
        return "_(none)_".into();
    }
    format!("`{}`", text.replace('`', "'").replace("\r\n", " ").replace(['\n', '\r'], " "))
}

/// A quoted cell where needed, which a spreadsheet shows as text.
fn csv_cell(text: &str) -> String {
    let text = guard_cell(text);
    if text.contains(['"', ',', '\n', '\r', ';', '\t']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::*;

    fn labels(e: &DiffEntry) -> Vec<&str> {
        e.fields.iter().map(|f| f.label.as_str()).collect()
    }

    fn values(f: &FieldChange) -> (&str, &str) {
        (&f.before, &f.after)
    }

    fn listed(d: &DesignDiff) -> Vec<String> {
        d.entries.iter().map(|e| format!("{:?} {:?} {}", e.kind, e.change, e.name)).collect()
    }

    fn edited(doc: &Document, edit: impl FnOnce(&mut Document)) -> DesignDiff {
        let mut after = doc.clone();
        edit(&mut after);
        compare(doc, &after)
    }

    #[test]
    fn a_change_log_can_go_without_prices() {
        let doc = crate::templates::build("small-office").unwrap();
        let ids: Vec<Id> = doc.devices.ids().take(2).cloned().collect();
        let diff = edited(&doc, |d| {
            d.devices.update(ids[0].as_str(), |x| x.price_usd = Some(1234.));
            d.devices.update(ids[1].as_str(), |x| (x.price_usd, x.name) = (Some(5678.), "Renamed".into()));
        });
        assert!(diff.tells_prices());
        let told = diff.to_markdown(None);
        assert!(told.contains("1234") && told.contains("5678"), "{told}");
        let bare = diff.without_prices();
        assert!(!bare.tells_prices());
        assert_eq!(only(&bare).name, "Renamed");
        let told = bare.to_markdown(None);
        assert!(!told.contains("1234") && !told.contains("5678") && !told.contains("Price"), "{told}");
        assert!(!edited(&doc, |d| d.project.name = "Else".into()).tells_prices());
    }

    fn only(d: &DesignDiff) -> &DiffEntry {
        assert_eq!(d.entries.len(), 1, "{:?}", listed(d));
        &d.entries[0]
    }

    /// The same design with every device id replaced.
    fn rebuilt(doc: &Document) -> Document {
        let mut out = Document::new("Rebuilt");
        let new = |id: &Id| Id::from(format!("new-{id}"));
        for d in doc.devices.iter() {
            out.devices.insert(Device { id: new(&d.id), rack_id: d.rack_id.as_ref().map(new), ..d.clone() });
        }
        for l in doc.links.iter() {
            out.links.insert(Link {
                id: new(&l.id),
                source_id: new(&l.target_id),
                target_id: new(&l.source_id),
                source_interface: l.target_interface.clone(),
                target_interface: l.source_interface.clone(),
                ..l.clone()
            });
        }
        doc.racks.iter().for_each(|r| drop(out.racks.insert(Rack { id: new(&r.id), ..r.clone() })));
        doc.subnets.iter().for_each(|s| drop(out.subnets.insert(Subnet { id: new(&s.id), ..s.clone() })));
        doc.vlans.iter().for_each(|v| drop(out.vlans.insert(Vlan { id: new(&v.id), ..v.clone() })));
        out
    }

    #[test]
    fn the_same_design_has_no_differences() {
        let doc = design("switch:A switch:B", "A-B");
        let d = compare(&doc, &doc);
        assert!(d.is_identical());
        assert_eq!(d.summary(), "No differences. The two designs match.");
    }

    #[test]
    fn fields_are_listed_with_labels_and_blank_is_absent() {
        let doc = design("switch:A", "");
        let d = edited(&doc, |doc| {
            doc.devices.update("A", |d| {
                d.model = Some("X1".into());
                d.management_ip = Some("192.0.2.1".into());
                d.vendor = Some("  ".into());
                d.status = Some(Lifecycle::Active);
                d.power_feed = Some(PowerFeed::A);
                d.watts = Some(90.);
                d.x = 500.;
                d.fill = Some("#fff".into());
            });
        });
        let e = only(&d);
        assert_eq!(labels(e), ["Model", "Management IP", "Power draw (W)"]);
        assert_eq!((values(&e.fields[2]), e.on_canvas()), (("", "90"), Some(&"A".into())));
        assert_eq!(d.moved, 0, "listed, so not counted as moved too");
    }

    #[test]
    fn moving_and_restyling_are_not_changes() {
        let doc = design("switch:A switch:B", "A-B");
        let d = edited(&doc, |doc| {
            doc.devices.update("A", |d| d.x = 90.);
            doc.links.update("A-B", |l| {
                l.color = Some("#f00".into());
                l.waypoints = Some(vec![Point::default()]);
            });
        });
        assert_eq!((d.entries.len(), d.moved, d.summary().as_str()), (0, 1, "1 device moved"));
    }

    #[test]
    fn long_values_are_cut() {
        let doc = design("switch:A", "");
        let d = edited(&doc, |doc| {
            doc.devices.update("A", |d| {
                d.notes = Some("x".repeat(500));
                d.owner = Some("y".repeat(500));
            });
        });
        let lengths: Vec<_> = only(&d).fields.iter().map(|f| f.after.chars().count()).collect();
        assert_eq!(lengths, [200, 120]);
    }

    #[test]
    fn ports_compare_by_name_when_their_ids_are_new() {
        let mut doc = design("switch:A", "");
        doc.devices.update("A", |d| {
            d.interfaces = vec![port("Gi0/10", |_| {}), port("Gi0/2", |p| p.vlan = Some(10))];
        });
        let d = edited(&doc, |doc| {
            doc.devices.update("A", |d| {
                d.interfaces = vec![
                    port("GI0/2", |p| {
                        p.id = "new".into();
                        p.vlan = Some(20);
                    }),
                    port("Gi0/3", |_| {}),
                ];
            });
        });
        let e = only(&d);
        assert_eq!(labels(e), ["Port GI0/2 · VLAN", "Port Gi0/3", "Port Gi0/10"]);
        assert_eq!(
            e.fields.iter().map(values).collect::<Vec<_>>(),
            [("10", "20"), ("", "added"), ("present", "removed")]
        );
    }

    fn racked() -> Document {
        let mut doc = design("switch:A", "");
        let mut rack = Rack::new("Rack A", 42);
        rack.id = "ra".into();
        doc.racks.insert(rack);
        doc
    }

    #[test]
    fn rack_places_read_the_way_people_say_them() {
        let doc = racked();
        let d = edited(&doc, |doc| {
            doc.devices.update("A", |d| {
                d.rack_id = Some("ra".into());
                (d.ru, d.ru_span, d.side) = (Some(12), Some(2), Some(Face::Rear));
                d.bay = Some(Bay::Left);
            });
        });
        assert_eq!(values(&only(&d).fields[0]), ("not racked", "Rack A · U12–13 · rear · left bay"));
    }

    #[test]
    fn what_happens_on_a_floor_plan_is_told_in_words() {
        let mut doc = racked();
        for (id, kind) in [("f", LocationKind::Floor), ("k", LocationKind::Room), ("h", LocationKind::Room)] {
            let name =
                [("f", "Floor 1"), ("k", "Kitchen"), ("h", "Hall")].iter().find(|n| n.0 == id).unwrap().1;
            doc.locations.insert(Location { id: id.into(), ..Location::new(name, kind) });
        }
        let plan = FloorPlan {
            id: "p".into(),
            metres_per_unit: Some(0.1),
            ..FloorPlan::new(Some("f".into()), 200., 100.)
        };
        doc.floor_plans.insert(plan);
        for (id, left) in [("k", 0.), ("h", 100.)] {
            let corners = [(0., 0.), (90., 0.), (90., 90.), (0., 90.)].map(|(x, y)| Point { x: x + left, y });
            doc.room_outlines.insert(RoomOutline {
                id: id.into(),
                ..RoomOutline::new("p".into(), Some(id.into()), corners.into())
            });
        }
        let on = |what: SpotThing, x: f64| Spot {
            id: "s".into(),
            ..Spot::new("p".into(), what, Point { x, y: 50. })
        };
        let camera = || SpotThing::device("A".into());
        let told = |d: &DesignDiff| {
            let f = &only(d).fields[0];
            (f.label.clone(), f.before.clone(), f.after.clone())
        };
        let line = |b: &str, a: &str| ("On the floor plan".to_owned(), b.to_owned(), a.to_owned());
        let placed = edited(&doc, |doc| drop(doc.spots.insert(on(camera(), 20.))));
        assert_eq!(told(&placed), line("", "Floor 1, Kitchen"));
        doc.spots.insert(on(camera(), 20.));
        let away = edited(&doc, |doc| drop(doc.spots.insert(on(camera(), 120.))));
        assert_eq!(told(&away), line("Floor 1, Kitchen", "Floor 1, Hall"));
        let nudged = edited(&doc, |doc| {
            doc.spots.update("s", |s| (s.x, s.turn) = (45., Some(-90.)));
        });
        assert_eq!(
            told(&nudged),
            line("Floor 1, Kitchen", "Floor 1, Kitchen, moved 2.5 m, turned from 0\u{b0} to 270\u{b0}")
        );
        let shaken = edited(&doc, |doc| {
            doc.spots.update("s", |s| (s.x, s.turn) = (20.05, Some(360.)));
        });
        assert!(shaken.is_identical());
        // In a rack it stands where the rack does.
        let racked = edited(&doc, |doc| {
            doc.devices.update("A", |d| d.rack_id = Some("ra".into()));
            doc.spots.insert(Spot { id: "r".into(), ..on(SpotThing::rack("ra".into()), 120.) });
        });
        assert_eq!(listed(&racked), ["Device Changed A", "Rack Changed Rack A"]);
        assert_eq!(values(&racked.entries[1].fields[0]), ("", "Floor 1, Hall"));

        let drawn = edited(&doc, |doc| {
            doc.floor_plans.update("p", |p| {
                p.metres_per_unit = Some(0.2);
                p.picture = Some(PlanPicture::new("x".into()));
            });
            doc.room_outlines.remove("h");
            doc.room_outlines.update("k", |o| o.corners[0].x = 5.);
        });
        assert_eq!(listed(&drawn), ["FloorPlan Changed Floor 1"]);
        assert_eq!(labels(&drawn.entries[0]), ["Picture", "Scale", "Rooms drawn", "Outline of Kitchen"]);
        assert_eq!(values(&drawn.entries[0].fields[1]), ("20 m by 10 m", "40 m by 20 m"));
        assert_eq!(values(&drawn.entries[0].fields[2]), ("Hall, Kitchen", "Kitchen"));
    }

    #[test]
    fn renaming_a_rack_or_place_does_not_change_what_is_in_it() {
        let mut doc = racked();
        let mut site = Location::new("Leeds", LocationKind::Site);
        site.id = "s".into();
        doc.locations.insert(site);
        doc.devices.update("A", |d| {
            d.rack_id = Some("ra".into());
            d.location_id = Some("s".into());
        });
        let d = edited(&doc, |doc| {
            doc.racks.update("ra", |r| r.name = "Rack Z".into());
            doc.locations.update("s", |l| l.name = "York".into());
        });
        assert_eq!(listed(&d), ["Rack Changed Rack Z", "Location Changed York"]);
        let gone = edited(&doc, |doc| drop(doc.locations.remove("s")));
        assert_eq!(listed(&gone), ["Device Changed A", "Location Removed Leeds"]);
        assert_eq!(values(&gone.entries[0].fields[0]), ("Leeds", "(missing location)"));
    }

    #[test]
    fn a_link_drawn_the_other_way_round_is_the_same_link() {
        let mut doc = design("switch:A switch:B switch:C", "");
        join_with(&mut doc, "A", "B", |l| {
            l.id = "l".into();
            l.source_interface = Some("Gi1".into());
            l.target_interface = Some("Gi2".into());
        });
        let swapped = edited(&doc, |doc| {
            doc.links.update("l", |l| {
                std::mem::swap(&mut l.source_id, &mut l.target_id);
                std::mem::swap(&mut l.source_interface, &mut l.target_interface);
            });
        });
        assert!(swapped.is_identical());
        let moved = edited(&doc, |doc| {
            doc.links.update("l", |l| {
                l.target_id = "C".into();
                l.bandwidth = Some("10G".into());
            });
        });
        assert_eq!(only(&moved).name, "A ↔ C");
        assert_eq!(labels(only(&moved)), ["Endpoints", "Bandwidth"]);
        assert_eq!(values(&only(&moved).fields[0]), ("A ↔ B", "A ↔ C"));
    }

    #[test]
    fn cables_notes_subnets_and_vlans_are_compared() {
        let mut doc = design("switch:A switch:B", "");
        for d in ["A", "B"] {
            doc.devices.update(d, |d| d.interfaces = vec![port("p1", |_| {})]);
        }
        let end = |d: &str| PortRef { device_id: d.into(), iface_id: "p1".into() };
        let mut cable = RackCable::new(end("A"), end("B"), "#00F");
        cable.id = "c".into();
        doc.rack_cables.insert(cable);
        let mut note = CanvasObject::text(0., 0., "Hello", layer(&doc));
        note.id = "n".into();
        doc.objects.insert(note);
        doc.subnets.insert(Subnet {
            id: "s".into(),
            name: Some("Users".into()),
            ..Subnet::new("10.0.0.0/24")
        });
        doc.vlans.insert(Vlan { id: "v".into(), ..Vlan::new(10, "Users") });
        let d = edited(&doc, |doc| {
            doc.rack_cables.update("c", |c| {
                std::mem::swap(&mut c.a_end, &mut c.b_end);
                c.color = "#00f".into();
                c.length_ft = Some(6.);
            });
            doc.objects.update("n", |o| {
                o.x = 40.;
                o.content = CanvasObject::text(0., 0., "Hello there", "l".into()).content;
            });
            doc.subnets.update("s", |s| s.vlan_id = Some(10));
            doc.vlans.update("v", |v| v.name = "Staff".into());
        });
        assert_eq!(
            listed(&d),
            [
                "Subnet Changed Users (10.0.0.0/24)",
                "Vlan Changed VLAN 10 Staff",
                "Cable Changed B:p1 ↔ A:p1",
                "Note Changed Hello there",
            ]
        );
        assert_eq!(labels(&d.entries[2]), ["Length"]);
    }

    #[test]
    fn a_rebuilt_file_is_matched_by_names_and_ranges() {
        let mut doc = racked();
        add(&mut doc, DeviceType::Switch, "B");
        doc.devices.update("A", |d| d.rack_id = Some("ra".into()));
        join_with(&mut doc, "A", "B", |l| l.source_interface = Some("Gi1".into()));
        doc.subnets.insert(Subnet::new("10.0.0.0/24"));
        doc.vlans.insert(Vlan::new(10, "Users"));
        assert!(compare(&doc, &rebuilt(&doc)).is_identical());

        // Two devices called the same cannot be told apart, so none is guessed at.
        doc.devices.update("B", |d| d.name = "a".into());
        let d = compare(&doc, &rebuilt(&doc));
        assert_eq!(d.counts(DiffKind::Device), Counts { added: 2, removed: 2, changed: 0 });

        // With some ids in common, names are not used at all.
        let mut partly = rebuilt(&doc);
        partly.devices.insert(doc.devices.get("A").unwrap().clone());
        assert_eq!(compare(&doc, &partly).counts(DiffKind::Device).removed, 1);
    }

    #[test]
    fn rules_match_by_what_they_say_and_enforcement_counts() {
        let mut doc = Document::new("Rules");
        doc.invariants = vec!["no-single-point-of-failure".into(), "every-device-named".into()];
        let rule = |id: &str, min: f64| CustomRule {
            id: id.into(),
            ..CustomRule::new(RuleKind::Connectivity, "access", "core", min)
        };
        doc.custom_rules.insert(rule("r", 1.));
        let d = edited(&doc, |doc| {
            doc.invariants = vec!["no-single-point-of-failure".into()];
            doc.enforced_rules = Some(vec!["no-single-point-of-failure".into()]);
            doc.custom_rules = [rule("again", 2.)].into_iter().collect();
        });
        assert_eq!(d.counts(DiffKind::Rule), Counts { added: 0, removed: 1, changed: 2 });
        let fields: Vec<_> = d.entries.iter().flat_map(labels).collect();
        assert!(fields.contains(&"Enforced") && fields.contains(&"Minimum"), "{fields:?}");
    }

    #[test]
    fn the_summary_counts_in_words() {
        let doc = design("switch:A switch:B switch:C10 switch:C2", "");
        let d = edited(&doc, |doc| {
            doc.devices.remove("A");
            for n in ["N10", "N2", "N1"] {
                add(doc, DeviceType::Switch, n);
            }
            doc.devices.update("C10", |d| d.model = Some("x".into()));
            doc.devices.update("C2", |d| d.model = Some("x".into()));
            doc.devices.update("B", |d| d.y = 9.);
            doc.vlans.insert(Vlan::new(5, ""));
        });
        assert_eq!(d.summary(), "3 devices added, 1 removed, 2 changed · 1 VLAN added · 1 device moved");
        assert_eq!(
            listed(&d),
            [
                "Device Removed A",
                "Device Added N1",
                "Device Added N2",
                "Device Added N10",
                "Device Changed C2",
                "Device Changed C10",
                "Vlan Added VLAN 5",
            ]
        );
    }

    #[test]
    fn the_markdown_log_cannot_be_restyled_by_a_name() {
        let doc = design("switch:core switch:gone", "");
        let d = edited(&doc, |doc| {
            doc.devices.update("core", |d| d.model = Some("B`2".into()));
            doc.devices.remove("gone");
            add(doc, DeviceType::Switch, "*bold* <b>");
        });
        let text = d.to_markdown(Some(("v1.nexmap", "v2.nexmap")));
        for line in [
            "# Design changes",
            "Comparing **v1.nexmap** → **v2.nexmap**",
            "## Devices",
            "### Removed",
            "- **gone**",
            "- **\\*bold\\* \\<b\\>**",
            "  - Model: _(none)_ → `B'2`",
        ] {
            assert!(text.lines().any(|l| l == line), "{line} in\n{text}");
        }
        assert_eq!(text.matches("## Devices").count(), 1);
    }

    #[test]
    fn many_places_inside_each_other_are_compared_quickly() {
        let mut doc = Document::new("deep");
        for n in 0..20_000 {
            doc.locations.insert(Location {
                id: format!("p{n}").as_str().into(),
                parent_id: Some(format!("p{}", n + 1).as_str().into()),
                ..Location::new(format!("R{n}"), LocationKind::Room)
            });
        }
        let began = std::time::Instant::now();
        let moved = edited(&doc, |doc| {
            doc.locations.update("p0", |l| l.parent_id = Some("p9".into()));
        });
        let fields = &moved.entries[0].fields[0];
        assert!(fields.before.starts_with("…/R32/") && fields.before.ends_with("/R1"), "{}", fields.before);
        assert!(began.elapsed().as_secs() < 5, "{:?}", began.elapsed());
    }

    #[test]
    fn csv_cells_are_quoted_and_cannot_run_as_formulas() {
        let doc = design("switch:core", "");
        let d = edited(&doc, |doc| {
            doc.devices.update("core", |d| d.notes = Some("say \"hi\", ok".into()));
            add(doc, DeviceType::Switch, "=cmd()");
            add(doc, DeviceType::Switch, "x;=cmd()");
        });
        assert_eq!(
            d.to_csv(),
            "kind,change,name,field,before,after\r\n\
             device,added,'=cmd(),,,\r\n\
             device,added,\"x;'=cmd()\",,,\r\n\
             device,changed,core,Notes,,\"say \"\"hi\"\", ok\""
        );
    }
}
