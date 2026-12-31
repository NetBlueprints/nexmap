//! Changes to what runs where and who needs what, each on the document and each one step.

use std::collections::HashSet;

use nexmap_model::*;
use nexmap_rack::{gear::is_power_port, power::is_outlet};
use nexmap_services::{Group, How, Kind, apart, candidates, fills, find, new_service};

use super::design::{Key, purpose};
use crate::net::Net;

/// Something that NexMap filled in and nobody has said yet is right.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Offer {
    Port(Id),
    Need(Id),
    /// A field of the service, by its name in the file.
    Field(String),
}

/// How many of the same are joined at once, such as two name servers.
const TOGETHER: usize = 3;

/// Groups of which a service usually keeps something worth copying.
const KEEPS: [Group; 9] = [
    Group::Databases,
    Group::Files,
    Group::Storage,
    Group::Office,
    Group::Home,
    Group::Identity,
    Group::Development,
    Group::Messaging,
    Group::Security,
];

/// Whether services can be put on a thing.
pub fn can_carry(key: &Key) -> bool {
    matches!(key, Key::Device(_) | Key::Service(_) | Key::Internet | Key::Nowhere)
}

/// Adds a service: one of the catalogue with what NexMap knows of it as suggestions, or one's
/// own by its name. Returns its id.
pub fn add_service(document: &mut Document, kind: Result<&Kind, &str>, on: Option<&Target>) -> Id {
    let on = on.filter(|t| document.has(t)).cloned();
    let kind = match kind {
        Ok(kind) => kind,
        Err(name) => {
            let made = Service { runs_on: on.into_iter().collect(), ..Service::new(name.trim()) };
            let id = made.id.clone();
            document.services.insert(made);
            return id;
        }
    };
    let on = on.or_else(|| (kind.runs.first() == Some(&How::Cloud)).then(Target::internet));
    let made = new_service(kind, on);
    let id = made.id.clone();
    document.services.insert(made);
    let mut filled: Vec<Vec<Target>> = Vec::new();
    for need in &kind.needs {
        let found = candidates(document, &id, need);
        // Any of those that hold names or accounts will do, and that there are two is the point.
        let alike = |role: &&str| ["dns-server", "directory-server", "ntp-server"].contains(role);
        let most = if need.any_of.iter().any(alike) { TOGETHER } else { 1 };
        filled.push(found.into_iter().take(most).map(Target::service).collect());
    }
    let copies = document.services.iter().find(|s| {
        s.id != id && s.kind.as_deref().is_some_and(|k| fills(k, "backup-server") && k != kind.slug)
    });
    let copies = copies.map(|s| s.id.clone()).filter(|_| KEEPS.contains(&kind.group));
    document.services.update(id.as_str(), |service| {
        for (need, found) in service.needs.iter_mut().zip(filled) {
            need.any_of = found;
        }
        // What it only does better with, and is not here, is not worth a word.
        service.needs.retain(|need| !need.any_of.is_empty() || !need.is_optional());
        if let Some(copies) = copies {
            service.backup_to = vec![Target::service(copies)];
            service.suggested.push("backupTo".into());
        }
    });
    id
}

/// What is only suggested for a service, in the order it is shown.
pub fn offers(service: &Service) -> Vec<Offer> {
    let ports = service.ports.iter().filter(|p| p.suggested == Some(true)).map(|p| Offer::Port(p.id.clone()));
    let needs = service.needs.iter().filter(|n| n.suggested == Some(true)).map(|n| Offer::Need(n.id.clone()));
    let fields = service.suggested.iter().cloned().map(Offer::Field);
    ports.chain(needs).chain(fields).collect()
}

/// Says that something suggested is right.
pub fn accept(document: &mut Document, service: &Id, offer: &Offer) {
    document.services.update(service.as_str(), |s| match offer {
        Offer::Port(id) => s.ports.iter_mut().filter(|p| p.id == *id).for_each(|p| p.suggested = None),
        Offer::Need(id) => s.needs.iter_mut().filter(|n| n.id == *id).for_each(|n| n.suggested = None),
        Offer::Field(name) => s.suggested.retain(|f| f != name),
    });
}

/// Leaves something suggested out.
pub fn decline(document: &mut Document, service: &Id, offer: &Offer) {
    document.services.update(service.as_str(), |s| match offer {
        Offer::Port(id) => s.ports.retain(|p| p.id != *id),
        Offer::Need(id) => s.needs.retain(|n| n.id != *id),
        Offer::Field(name) => {
            s.suggested.retain(|f| f != name);
            match name.as_str() {
                "backupTo" => s.backup_to.clear(),
                "kind" => s.kind = None,
                "address" => s.address = None,
                "dataOn" => s.data_on.clear(),
                "data" => s.data = None,
                _ => {}
            }
        }
    });
}

/// Says that everything suggested for a service is right.
pub fn accept_all(document: &mut Document, service: &Id) {
    document.services.update(service.as_str(), |s| {
        s.ports.iter_mut().for_each(|p| p.suggested = None);
        s.needs.iter_mut().for_each(|n| n.suggested = None);
        s.suggested.clear();
    });
}

/// Puts services on something else, in front of one that is there or at the end. What runs
/// on them comes along. Returns why not, when it cannot be.
pub fn move_to(
    document: &mut Document,
    services: &HashSet<Id>,
    on: Option<&Target>,
    before: Option<&Id>,
) -> Result<(), &'static str> {
    // One that runs in another that moves goes with it.
    let within = |id: &Id| {
        let running = Running::new(document);
        running.way_down(id).into_iter().any(|t| t.service_id().is_some_and(|on| services.contains(on)))
    };
    let moving: Vec<Id> =
        document.services.ids().filter(|id| services.contains(*id) && !within(id)).cloned().collect();
    if let Some(on) = on {
        if !document.has(on) {
            return Err("That is not in the design any more.");
        }
        if moving.iter().any(|id| !document.can_run_on(id, on)) {
            return Err("It cannot run on itself, or on something that runs on it.");
        }
    }
    for id in &moving {
        let now = document.services.get(id.as_str()).and_then(|s| document.host_of(s)).cloned();
        document.services.update(id.as_str(), |s| match (on, &now) {
            // Where it could move to besides stays as it is.
            (Some(on), Some(now)) => {
                s.runs_on.retain(|t| t == now || t != on);
                s.runs_on.iter_mut().filter(|t| *t == now).for_each(|t| *t = on.clone());
            }
            (Some(on), None) => s.runs_on = vec![on.clone()],
            (None, _) => s.runs_on.clear(),
        });
    }
    let Some(on) = on else { return Ok(()) };
    let beside: Vec<Id> = {
        let running = Running::new(document);
        let all = match on.kind {
            TargetKind::Device => on.id.as_ref().map(|id| running.on_device(id)),
            TargetKind::Service => on.id.as_ref().map(|id| running.on_service(id)),
            _ => Some(running.apart()),
        };
        all.unwrap_or(&[]).iter().map(|s| s.id.clone()).collect()
    };
    let mut order: Vec<Id> = beside.into_iter().filter(|id| !moving.contains(id)).collect();
    let at = before.and_then(|b| order.iter().position(|id| id == b)).unwrap_or(order.len());
    order.splice(at..at, moving);
    for (n, id) in order.iter().enumerate() {
        let n = Some(n as f64);
        if document.services.get(id.as_str()).is_some_and(|s| s.order != n) {
            document.services.update(id.as_str(), |s| s.order = n);
        }
    }
    Ok(())
}

/// What became of a join.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Joined {
    /// The need that says so.
    Needs(Key, Id),
    /// It is plugged in there now.
    Plugged,
    /// A cable joins the two, on the diagram as well.
    Linked,
}

fn needs_of(document: &Document, owner: &Key) -> Option<Vec<Need>> {
    match owner {
        Key::Service(id) => document.services.get(id.as_str()).map(|s| s.needs.clone()),
        Key::Person(id) => document.people.get(id.as_str()).map(|p| p.needs.clone()),
        _ => None,
    }
}

fn set_needs(document: &mut Document, owner: &Key, needs: Vec<Need>) {
    match owner {
        Key::Service(id) => drop(document.services.update(id.as_str(), |s| s.needs = needs)),
        Key::Person(id) => drop(document.people.update(id.as_str(), |p| p.needs = needs)),
        _ => {}
    }
}

fn is_power(document: &Document, id: &Id) -> bool {
    document
        .devices
        .get(id.as_str())
        .is_some_and(|d| d.device_type == DeviceType::Ups || nexmap_rack::gear::is_pdu(d))
}

/// Says that one thing needs another: `from` a service or people, and `to` whatever they
/// cannot do without. A machine is plugged in instead.
pub fn join(document: &mut Document, from: &Key, to: &Key) -> Result<Joined, &'static str> {
    if from == to {
        return Err("It cannot need itself.");
    }
    match (from, to) {
        (Key::Device(device), Key::Device(into)) if is_power(document, into) => {
            plug(document, device, Some(into))?;
            return Ok(Joined::Plugged);
        }
        (Key::Device(device), Key::Mains) => {
            plug(document, device, None)?;
            return Ok(Joined::Plugged);
        }
        // The other way round is what was meant.
        (Key::Device(_) | Key::Internet | Key::Mains, Key::Service(_) | Key::Person(_))
        | (Key::Service(_), Key::Person(_)) => return join(document, to, from),
        (Key::Device(a), Key::Device(b)) if is_power(document, a) => {
            plug(document, b, Some(a))?;
            return Ok(Joined::Plugged);
        }
        (Key::Device(a), Key::Device(b)) => {
            link(document, a, b)?;
            return Ok(Joined::Linked);
        }
        (Key::Mains, Key::Device(device)) => {
            plug(document, device, None)?;
            return Ok(Joined::Plugged);
        }
        (Key::Device(_), _) => return Err("Join a machine to its power, or to another machine."),
        _ => {}
    }
    let Some(target) = to.target() else { return Err("Nothing can need that.") };
    let Some(mut needs) = needs_of(document, from) else { return Err("Nothing is needed there.") };
    if !document.has(&target) {
        return Err("That is not in the design any more.");
    }
    if needs.iter().any(|n| n.any_of.contains(&target)) {
        return Err("It is joined to that already.");
    }
    let kind = target.service_id().and_then(|id| document.services.get(id.as_str())?.kind.clone());
    // It may be just what is missing.
    let name = target.service_id().and_then(|id| Some(document.services.get(id.as_str())?.name.as_str()));
    let device = target.device_id().and_then(|id| Some(document.devices.get(id.as_str())?.name.as_str()));
    let is_called = |n: &Need| name.or(device).is_some_and(|name| n.is_called(name));
    let named = needs.iter().position(is_called);
    let open = named.or_else(|| {
        needs.iter().position(|n| {
            n.any_of.is_empty()
                && n.role.as_deref().zip(kind.as_deref()).is_some_and(|(role, kind)| meets(kind, role))
        })
    });
    let id = match open.map(|at| &mut needs[at]) {
        Some(need) => {
            need.any_of.push(target);
            need.is_filled_again();
            (need.suggested, need.named) = (None, None);
            need.id.clone()
        }
        None => {
            let need = Need { role: kind, ..Need::new([target]) };
            let id = need.id.clone();
            needs.push(need);
            id
        }
    };
    set_needs(document, from, needs);
    Ok(Joined::Needs(from.clone(), id))
}

/// A cable between two machines, or from the line to a machine.
fn link(document: &mut Document, a: &Id, b: &Id) -> Result<(), &'static str> {
    if document
        .links
        .iter()
        .any(|l| (l.source_id == *a && l.target_id == *b) || (l.source_id == *b && l.target_id == *a))
    {
        return Err("A cable joins them already.");
    }
    let layer = [a, b].iter().find_map(|id| document.devices.get(id.as_str()).map(|d| d.layer_id.clone()));
    let Some(layer) = layer else { return Err("That is not in the design any more.") };
    document.links.insert(Link { arrow: Some(Arrow::None), ..Link::new(a.clone(), b.clone(), layer) });
    Ok(())
}

/// Takes out what the last change has answered: names that are known by now, and a No to a kind of
/// need that is there after all, in whatever way it came.
pub fn settle(document: &mut Document) {
    document.settle_names();
    let kinds = |t: &Target| document.services.get(t.service_id()?.as_str())?.kind.as_deref();
    let is_there = |s: &Service, word: &str| {
        s.needs.iter().filter(|n| n.suggested != Some(true)).any(|n| {
            n.role.as_deref().is_some_and(|role| role == word || meets(role, word))
                || n.any_of.iter().filter_map(kinds).any(|kind| meets(kind, word))
        })
    };
    let asked = document.services.iter().filter(|s| !s.not_needed.is_empty());
    let left: Vec<(Id, Vec<String>)> = asked
        .map(|s| (s.id.clone(), s.not_needed.iter().filter(|w| !is_there(s, w)).cloned().collect()))
        .collect();
    for (id, words) in left {
        if document.services.get(id.as_str()).is_some_and(|s| s.not_needed != words) {
            document.services.update(id.as_str(), |s| s.not_needed = words);
        }
    }
}

/// Whether a kind does what a role asks for.
fn meets(kind: &str, role: &str) -> bool {
    fills(kind, role) || (find(kind).is_some() && find(role).is_some() && purpose(kind) == purpose(role))
}

/// How much a thing is like a name in somebody's table: the less, the more. Nothing is taken for
/// it by that alone, it only comes higher in the list to choose from.
pub fn likeness(thing: &str, kind: &str, name: &str) -> u8 {
    let [thing, kind, name] = [thing, kind, name].map(|t| t.trim().to_lowercase());
    let words = |t: &str| -> Vec<String> {
        t.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2).map(str::to_owned).collect()
    };
    let is_in = |a: &str, b: &str| a.len() > 2 && b.contains(a);
    let most = if name.chars().count() > 5 { 2 } else { 1 };
    match () {
        () if thing == name => 0,
        () if apart(&thing, &name) <= most => 1,
        () if is_in(&thing, &name) || is_in(&name, &thing) => 2,
        () if kind == name || is_in(&name, &kind) => 3,
        () if words(&name).iter().any(|w| words(&thing).contains(w) || words(&kind).contains(w)) => 4,
        () => 5,
    }
}

/// The things that "DC1/DC2" names, where each part is the name of one thing here.
pub fn parts_of(document: &Document, name: &str) -> Vec<Target> {
    let parts: Vec<&str> = name.split(['/', '&', '+']).flat_map(|p| p.split(" or ")).map(str::trim).collect();
    let find = |part: &&str| {
        let is = |own: &str| own.trim().to_lowercase() == part.to_lowercase();
        let mut all = document.services.iter().filter(|s| is(&s.name)).map(|s| Target::service(s.id.clone()));
        let mut devices =
            document.devices.iter().filter(|d| is(&d.name)).map(|d| Target::device(d.id.clone()));
        let first = all.next();
        let none = first.is_none();
        first
            .or_else(|| devices.next())
            .filter(|_| all.next().is_none() && (!none || devices.next().is_none()))
    };
    let found: Vec<Target> = parts.iter().filter_map(find).collect();
    if parts.len() > 1 && found.len() == parts.len() { found } else { Vec::new() }
}

/// Adds another that will do as well to a need, such as a second name server.
pub fn or(document: &mut Document, owner: &Key, need: &Id, to: &Key) -> Result<(), &'static str> {
    let Some(target) = to.target().filter(|t| document.has(t)) else { return Err("Nothing can need that.") };
    if owner == to {
        return Err("It cannot need itself.");
    }
    let Some(mut needs) = needs_of(document, owner) else { return Err("Nothing is needed there.") };
    let Some(one) = needs.iter_mut().find(|n| n.id == *need) else { return Err("That need is gone.") };
    if one.any_of.contains(&target) {
        return Err("It is joined to that already.");
    }
    if one.any_of.is_empty() {
        one.is_filled_again();
    }
    one.any_of.push(target);
    set_needs(document, owner, needs);
    Ok(())
}

/// Changes one need, or takes it away.
pub fn change_need(document: &mut Document, owner: &Key, need: &Id, change: impl FnOnce(&mut Need) -> bool) {
    let Some(mut needs) = needs_of(document, owner) else { return };
    let mut change = Some(change);
    needs.retain_mut(|n| if n.id == *need { change.take().is_none_or(|change| change(n)) } else { true });
    set_needs(document, owner, needs);
}

/// Takes what fills a need away. The need goes with the last of them.
pub fn part(document: &mut Document, owner: &Key, need: &Id, from: &Key) {
    let Some(target) = from.target() else { return };
    change_need(document, owner, need, |n| {
        n.any_of.retain(|t| *t != target);
        !n.any_of.is_empty()
    });
}

/// The outlets of a strip or a UPS that are written down, with what is in each.
pub fn outlets(document: &Document, source: &Id) -> Vec<(Id, String, Option<Id>)> {
    let Some(own) = document.devices.get(source.as_str()) else { return Vec::new() };
    let taken = |port: &Id| {
        let in_it = document.plugs.iter().find(|p| p.outlet_id.as_ref() == Some(port));
        in_it.map(|p| p.device_id.clone())
    };
    let known = own.interfaces.iter().filter(|p| is_power_port(own, p) && is_outlet(own, p));
    known.map(|p| (p.id.clone(), p.name.clone(), taken(&p.id))).collect()
}

/// Says which outlet a machine is in, once it is known what it is plugged into.
pub fn plug_outlet(document: &mut Document, device: &Id, outlet: &Id) -> Result<(), &'static str> {
    let own = document.plugs.iter().find(|p| {
        let into = p.into_id.as_ref().and_then(|id| document.devices.get(id.as_str()));
        p.device_id == *device && into.is_some_and(|d| d.interface(outlet.as_str()).is_some())
    });
    let Some(id) = own.map(|p| p.id.clone()) else { return Err("It is not plugged in there any more.") };
    if document.plugs.iter().any(|p| p.id != id && p.outlet_id.as_ref() == Some(outlet)) {
        return Err("Something else is in that outlet.");
    }
    document.plugs.update(id.as_str(), |p| p.outlet_id = Some(outlet.clone()));
    Ok(())
}

/// Whether something can be plugged in there. Round in a circle there is no power.
fn can_plug(document: &Document, device: &Id, into: Option<&Id>) -> Result<(), &'static str> {
    if !document.devices.contains(device.as_str()) {
        return Err("That is not in the design any more.");
    }
    let mut next: Vec<&Id> = into.into_iter().collect();
    let mut seen = HashSet::new();
    while let Some(at) = next.pop() {
        if at == device {
            return Err("It would be plugged into itself.");
        }
        if seen.insert(at) {
            next.extend(
                document.plugs.iter().filter(|p| p.device_id == *at).filter_map(|p| p.into_id.as_ref()),
            );
        }
    }
    Ok(())
}

/// What each cord of a machine is in, in their order: as it is written down, or as the racks and
/// the plan take it while nothing is. `None` is the wall.
pub fn cords(document: &Document, net: &Net, device: &Id) -> Vec<Option<Id>> {
    let written = document.plugs.iter().filter(|p| p.device_id == *device);
    let written: Vec<Option<Id>> = written.map(|p| p.into_id.clone()).collect();
    if !written.is_empty() {
        return written;
    }
    let node = net.of(device);
    // Power that comes over a cable of the network needs no cord.
    let taken = net.leads.iter().filter(|l| l.power && l.id.is_none() && Some(l.to) == node);
    taken.map(|l| net.nodes.get(l.from).and_then(|n| n.device.clone())).collect()
}

/// Writes down the cords of a machine as they are taken to be, so that one of them can be changed
/// and the others stay.
fn write_down(document: &mut Document, device: &Id) {
    if document.plugs.iter().any(|p| p.device_id == *device) {
        return;
    }
    for into in cords(document, &Net::new(document), device) {
        document.plugs.insert(Plug::new(device.clone(), into));
    }
}

fn plugs_of(document: &Document, device: &Id) -> Vec<Id> {
    document.plugs.iter().filter(|p| p.device_id == *device).map(|p| p.id.clone()).collect()
}

/// Plugs a machine into a strip or a UPS, or into the wall. Of one with several cords it is the
/// one in the wall that moves, and the others stay where they are.
pub fn plug(document: &mut Document, device: &Id, into: Option<&Id>) -> Result<(), &'static str> {
    can_plug(document, device, into)?;
    let is_written = document.plugs.iter().any(|p| p.device_id == *device);
    // In a rack, the strips there would be taken for what it is in, unless something is said.
    let racked = document.devices.get(device.as_str()).is_some_and(|d| d.rack_id.is_some());
    let now = if is_written || racked { cords(document, &Net::new(document), device) } else { Vec::new() };
    if now.len() > 1 {
        if now.iter().any(|to| to.as_ref() == into) {
            return Err("One of its cords is in there already.");
        }
        let cord = now.iter().position(Option::is_none);
        let cord = cord.ok_or("It has several cords. Choose in its panel which one to move.")?;
        return plug_cord(document, device, cord, into);
    }
    if is_written && now.first().is_some_and(|to| to.as_ref() == into) {
        return Err("It is plugged in there already.");
    }
    document.plugs.retain(|p| p.device_id != *device);
    if into.is_some() || racked {
        document.plugs.insert(Plug::new(device.clone(), into.cloned()));
    }
    Ok(())
}

/// Plugs one cord of a machine in elsewhere, by its place in [`cords`].
pub fn plug_cord(
    document: &mut Document,
    device: &Id,
    cord: usize,
    into: Option<&Id>,
) -> Result<(), &'static str> {
    can_plug(document, device, into)?;
    write_down(document, device);
    let id = plugs_of(document, device).get(cord).cloned().ok_or("That cord is gone.")?;
    let same = document.plugs.get(id.as_str()).is_some_and(|p| p.into_id.as_ref() == into);
    if same {
        return Err("It is plugged in there already.");
    }
    document.plugs.update(id.as_str(), |p| (p.into_id, p.outlet_id) = (into.cloned(), None));
    Ok(())
}

/// Gives a machine another cord, and leaves those it has.
pub fn add_cord(document: &mut Document, device: &Id, into: Option<&Id>) -> Result<(), &'static str> {
    can_plug(document, device, into)?;
    write_down(document, device);
    document.plugs.insert(Plug::new(device.clone(), into.cloned()));
    Ok(())
}

/// Takes a cord away, by its place in [`cords`].
pub fn remove_cord(document: &mut Document, device: &Id, cord: usize) {
    write_down(document, device);
    if let Some(id) = plugs_of(document, device).get(cord) {
        document.plugs.remove(id.as_str());
    }
}

/// Adds a person or a team.
pub fn add_people(document: &mut Document, name: &str, kind: PersonKind) -> Id {
    let made = Person::new(name.trim(), kind);
    let id = made.id.clone();
    document.people.insert(made);
    id
}
