//! What a plan shows, read from the document.

use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

use nexmap_art::{Device as Art, Look};
use nexmap_engine::topology::display_name;
use nexmap_model::{Device, Document, Id, Running, Service, StartOrder, Target, TargetKind, far_words};
use nexmap_plan::{
    places::Located,
    sites::{Level, NO_PLACE, split_where},
};
use nexmap_rack::gear::{is_pdu, is_transfer_switch};
use nexmap_services::{Group, find};

use super::ask::Unsaid;
use crate::{
    lasts::{Lasts, SOMETIME},
    net::{Doubt, Kind, Net, NoPower, Root, Status, Upset},
    scene::look_of,
    what_if::what_if,
};

/// What a thing of the plan is in the document. The last three are in none.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Device(Id),
    Service(Id),
    Person(Id),
    /// The sockets in the wall.
    Mains,
    /// Everything outside.
    Internet,
    /// Where services are that nobody has given a place.
    Nowhere,
}

impl Key {
    /// How a service or a person refers to it.
    pub fn target(&self) -> Option<Target> {
        Some(match self {
            Self::Device(id) => Target::device(id.clone()),
            Self::Service(id) => Target::service(id.clone()),
            Self::Internet => Target::internet(),
            _ => return None,
        })
    }

    pub fn of(target: &Target) -> Option<Self> {
        Some(match target.kind {
            TargetKind::Device => Self::Device(target.id.clone()?),
            TargetKind::Service => Self::Service(target.id.clone()?),
            TargetKind::Internet => Self::Internet,
            TargetKind::Other(_) => return None,
        })
    }

    pub fn service(&self) -> Option<&Id> {
        if let Self::Service(id) = self { Some(id) } else { None }
    }

    pub fn device(&self) -> Option<&Id> {
        if let Self::Device(id) = self { Some(id) } else { None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Is {
    /// A machine of the design, as it is drawn there.
    Machine(Look),
    /// Something that others run on: a virtual machine, or a container engine.
    Host,
    Service,
    /// So many people who do one job.
    People(u32),
    /// A power supply, with the minutes it lasts by itself. The mains last no time.
    Power(Option<f32>),
    /// Gives power on, and has no place of its own on the plan.
    Strip(Look),
    /// The line from outside.
    Line,
}

/// Something needed, from any one of these.
#[derive(Clone, Debug)]
pub struct Need {
    pub id: Id,
    pub any: Vec<usize>,
    /// What it is for.
    pub what: Arc<str>,
    /// It goes on without.
    pub optional: bool,
    pub suggested: bool,
    /// Something is named here that is not in the design any more.
    pub gone: bool,
    /// Somebody's table names it, and nobody has said yet what that is.
    pub named: Option<Arc<str>>,
    pub least: u32,
}

impl Need {
    /// Nothing here does what it takes. A name of a table is asked about by itself.
    fn is_missing(&self) -> bool {
        !self.optional && !self.suggested && self.any.is_empty() && self.named.is_none()
    }
}

#[derive(Clone, Debug)]
pub struct Thing {
    pub key: Key,
    pub is: Is,
    pub name: Arc<str>,
    /// Its kind in the catalogue. Empty for what is none of those.
    pub slug: &'static str,
    /// The group it is drawn as when it has no symbol of its own.
    pub group: &'static str,
    pub on: Option<usize>,
    pub place: usize,
    pub address: Arc<str>,
    /// As it is shown beside the name: ":443".
    pub port: Arc<str>,
    pub needs: Vec<Need>,
    /// What a machine is plugged into or hangs on, with strips left out.
    pub feeds: Vec<usize>,
    /// The system of a machine that carries all the rest on it. It is shown with the machine,
    /// and has no line of its own.
    pub system: Option<usize>,
    /// The machine whose system it is.
    pub folded: Option<usize>,
    /// A picture of somebody's own, in place of the symbol.
    pub picture: Option<Id>,
    /// NexMap filled something in, and nobody has said yet that it is right.
    pub suggested: bool,
}

/// What is not written down yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Gap {
    /// "4 keep data that nothing backs up"
    pub words: String,
    pub which: Vec<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct Design {
    pub document: Option<Document>,
    pub net: Arc<Net>,
    pub places: Vec<Arc<str>>,
    /// Where each device stands: on a floor plan, or else where it was set.
    located: Located,
    pub things: Vec<Thing>,
    by_key: HashMap<Key, usize>,
    /// The node of each thing in the net, and the other way round.
    nodes: Vec<Option<usize>>,
    things_of: Vec<Option<usize>>,
    children: Vec<Vec<usize>>,
    users: Vec<Vec<usize>>,
    /// By thing, how long a UPS lasts in a power cut.
    lasts: HashMap<usize, Lasts>,
    /// What gives out in a power cut, because more hangs on it than it can carry.
    gives_out: HashSet<usize>,
}

/// What a kind is called, or what to call something that is of none.
pub fn kind_name(slug: &str) -> &'static str {
    find(slug).map_or("Something of your own", |k| k.name)
}

/// What a need is for, by the kind that fills it or is missing.
pub fn purpose(role: &str) -> &str {
    let Some(kind) = find(role) else { return role };
    match kind.slug {
        "redis" | "valkey" | "memcached" => return "Quick memory",
        "mqtt-broker" | "mosquitto" | "emqx" => return "Messages between devices",
        "mail-server" | "smtp-relay" => return "Mail",
        "ntp-server" | "chrony" => return "The time",
        _ => {}
    }
    match kind.group {
        Group::Databases => "Database",
        Group::Names => "Names",
        Group::Identity => "Accounts and sign-in",
        Group::Web => "Web address",
        Group::Storage | Group::Files => "Its files",
        Group::Backup => "Copies",
        Group::Monitoring => "Figures",
        _ => kind.name,
    }
}

/// What a need of a service is for, in somebody's own words where there are any.
pub fn purpose_of(need: &nexmap_model::Need, document: &Document) -> String {
    if let Some(name) = need.open_name() {
        return format!("“{name}”");
    }
    if let Some(words) = need.notes.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        return words.to_owned();
    }
    if let Some(role) = need.role.as_deref().filter(|r| !r.is_empty()) {
        return purpose(role).to_owned();
    }
    let first = need.any_of.first();
    let kind =
        first.and_then(Target::service_id).and_then(|id| document.services.get(id.as_str())?.kind.as_deref());
    match (kind, first.map(|t| &t.kind)) {
        (Some(kind), _) => purpose(kind).to_owned(),
        (_, Some(TargetKind::Internet)) => "The internet".to_owned(),
        (_, Some(TargetKind::Device)) => "The device".to_owned(),
        _ => String::new(),
    }
}

fn port_of(service: &Service) -> String {
    service.ports.iter().find_map(|p| p.port).map(|p| format!(":{p}")).unwrap_or_default()
}

fn address_of(device: &Device) -> String {
    let own = device.management_ip.as_deref().map(str::trim).filter(|ip| !ip.is_empty());
    let port = || device.interfaces.iter().find_map(|p| p.ip.as_deref()).filter(|ip| !ip.trim().is_empty());
    let text = own.or_else(port).unwrap_or_default();
    text.split('/').next().unwrap_or_default().to_owned()
}

/// The device of the diagram that is a service has the look of a cloud.
fn cloud() -> Look {
    Art::Cloud.into()
}

struct Making<'a> {
    document: &'a Document,
    out: Design,
}

impl Making<'_> {
    fn push(&mut self, thing: Thing, node: Option<usize>) -> usize {
        let at = self.out.things.len();
        self.out.by_key.insert(thing.key.clone(), at);
        self.out.things.push(thing);
        self.out.nodes.push(node);
        at
    }

    fn plain(key: Key, is: Is, name: &str, place: usize) -> Thing {
        Thing {
            key,
            is,
            name: name.into(),
            slug: "",
            group: "other",
            on: None,
            place,
            address: "".into(),
            port: "".into(),
            needs: Vec::new(),
            feeds: Vec::new(),
            system: None,
            folded: None,
            picture: None,
            suggested: false,
        }
    }

    fn place(&mut self, name: &str) -> usize {
        if let Some(at) = self.out.places.iter().position(|p| **p == *name) {
            return at;
        }
        self.out.places.push(name.into());
        self.out.places.len() - 1
    }

    fn service(&mut self, service: &Service, on: usize) -> usize {
        let slug = service.kind.as_deref().and_then(find).map_or("", |k| k.slug);
        let group = find(slug)
            .map(|k| k.group)
            .or_else(|| Group::find(service.group.as_deref()?))
            .unwrap_or(Group::Other)
            .slug();
        let place = self.out.things[on].place;
        let suggested = !service.suggested.is_empty()
            || service.needs.iter().any(|n| n.suggested == Some(true))
            || service.ports.iter().any(|p| p.suggested == Some(true));
        let name = match service.name.trim() {
            "" if !slug.is_empty() => kind_name(slug),
            "" => "Without a name",
            name => name,
        };
        let thing = Thing {
            slug,
            group,
            on: Some(on),
            address: service.address.as_deref().unwrap_or_default().trim().into(),
            port: port_of(service).into(),
            picture: service.picture_id.clone(),
            suggested,
            ..Self::plain(Key::Service(service.id.clone()), Is::Service, name, place)
        };
        let node = self.out.net.of_service(&service.id);
        self.push(thing, node)
    }

    /// Everything that runs on something, however deep.
    fn all_on(&mut self, running: &Running, on: usize, first: Vec<&Service>, seen: &mut HashSet<Id>) {
        let mut next: Vec<(usize, &Service)> = first.into_iter().rev().map(|s| (on, s)).collect();
        while let Some((on, service)) = next.pop() {
            if !seen.insert(service.id.clone()) {
                continue;
            }
            let made = self.service(service, on);
            let own = running.on_service(&service.id);
            if running.is_host(service) {
                self.out.things[made].is = Is::Host;
            }
            next.extend(own.iter().rev().map(|s| (made, *s)));
        }
    }

    /// What a node takes its power from in the end: a UPS or the wall.
    fn sources(&self, node: usize) -> Vec<usize> {
        let net = &self.out.net;
        let mut out = Vec::new();
        let mut seen = HashSet::from([node]);
        let mut next = vec![node];
        while let Some(at) = next.pop() {
            for lead in net.leads.iter().filter(|l| l.power && l.to == at) {
                match net.nodes.get(lead.from).map(|n| &n.kind) {
                    Some(Kind::Mains | Kind::Ups { .. }) => {
                        if !out.contains(&lead.from) {
                            out.push(lead.from);
                        }
                    }
                    Some(_) if seen.insert(lead.from) => next.push(lead.from),
                    _ => {}
                }
            }
        }
        out.sort_unstable();
        out
    }
}

impl Design {
    pub fn new(document: &Document) -> Self {
        let net = Arc::new(Net::new(document));
        let running = Running::new(document);
        let mut m = Making {
            document,
            out: Self { net: net.clone(), located: Located::of(document), ..Self::default() },
        };
        // Things of the diagram that are services are shown as those.
        let twins: HashSet<&Id> = document
            .services
            .iter()
            .filter(|s| {
                let itself = s.runs_on.iter().any(|t| t.device_id() == s.device_id.as_ref());
                !s.runs_on.is_empty() && !itself
            })
            .filter_map(|s| s.device_id.as_ref())
            .collect();
        let shown = |d: &Device| {
            !twins.contains(&d.id) && (net.of(&d.id).is_some() || !running.on_device(&d.id).is_empty())
        };
        let split = split_where(document, Level::Room, shown);
        let named = split.places() > 0;
        for group in &split.groups {
            let name = if group.has_place() || named { group.name.as_str() } else { "" };
            m.place(if name == NO_PLACE { "Elsewhere" } else { name });
        }
        if m.out.places.is_empty() {
            m.out.places.push("".into());
        }
        let place = |id: &Id| split.of(id).unwrap_or(0);

        m.push(Making::plain(Key::Mains, Is::Power(None), "Wall sockets", 0), Some(0));
        // What a battery is there for is a power cut, so that is what it is asked about.
        let mut cut = Upset { broken: [0].into(), ..Upset::default() };
        let (_, loads, _) = net.course(&mut cut);
        let end = what_if(&net, &Upset { broken: [0].into(), ..Upset::default() });
        let ends: HashMap<usize, f32> = end.batteries.iter().copied().collect();
        let lasts_of = |ups: usize| match (net.minutes_of(ups, loads[ups])?, ends.get(&ups)) {
            // Longer or shorter than at first, as other batteries run out before it.
            (Lasts::For(_), Some(end)) if *end < SOMETIME => Some(Lasts::For(*end)),
            (lasts, _) => Some(lasts),
        };
        let mut machines = Vec::new();
        for device in document.devices.iter().filter(|d| shown(d)) {
            let node = net.of(&device.id);
            let is = match node.and_then(|n| net.nodes.get(n)).map(|n| &n.kind) {
                Some(Kind::Ups { .. }) => {
                    let lasts = node.and_then(lasts_of).and_then(Lasts::minutes);
                    Is::Power(Some(lasts.unwrap_or(f32::INFINITY)))
                }
                Some(Kind::Strip) => Is::Strip(look_of(device)),
                Some(Kind::Line) => Is::Line,
                _ => Is::Machine(look_of(device)),
            };
            let key = Key::Device(device.id.clone());
            let made = m.push(
                Thing {
                    address: address_of(device).into(),
                    ..Making::plain(key, is, display_name(device), place(&device.id))
                },
                node,
            );
            if let Some(lasts) = node.and_then(lasts_of) {
                m.out.lasts.insert(made, lasts);
            }
            if node.is_some_and(|n| end.tripped.contains(&n)) {
                m.out.gives_out.insert(made);
            }
            if matches!(is, Is::Machine(_)) || !running.on_device(&device.id).is_empty() {
                machines.push((made, device));
            }
        }
        let mut seen: HashSet<Id> = HashSet::new();
        for (made, device) in &machines {
            m.all_on(&running, *made, running.on_device(&device.id).to_vec(), &mut seen);
        }
        // What is on the internet, and what nobody has given a place, each has a machine of its own.
        let outside = |s: &&&Service| document.host_of(s).is_some();
        let away: Vec<&Service> = running.apart().iter().filter(outside).copied().collect();
        let needed = || {
            let services = document.services.iter().flat_map(|s| &s.needs);
            let needs = services.chain(document.people.iter().flat_map(|p| &p.needs));
            needs.flat_map(|n| &n.any_of).any(|t| t.kind == TargetKind::Internet)
        };
        if !away.is_empty() || needed() {
            let at = m.place("On the internet");
            let made = m.push(Making::plain(Key::Internet, Is::Machine(cloud()), "The internet", at), None);
            m.all_on(&running, made, away, &mut seen);
        }
        let mut lost: Vec<&Service> =
            running.apart().iter().filter(|s| document.host_of(s).is_none()).copied().collect();
        // Those that run on each other are reached from nowhere.
        let reached: HashSet<&Id> = lost.iter().map(|s| &s.id).collect();
        let below = |id: &Id, m: &Making| m.out.by_key.contains_key(&Key::Service(id.clone()));
        let circles: Vec<&Service> =
            document.services.iter().filter(|s| !below(&s.id, &m) && !reached.contains(&s.id)).collect();
        if !lost.is_empty() || !circles.is_empty() {
            let at = m.place("Without a machine");
            let made = m.push(
                Making::plain(Key::Nowhere, Is::Machine(Art::Generic.into()), "No machine yet", at),
                None,
            );
            m.all_on(&running, made, std::mem::take(&mut lost), &mut seen);
            for one in circles {
                m.all_on(&running, made, vec![one], &mut seen);
            }
        }
        for person in document.people.iter() {
            let count = person.size.unwrap_or(1).max(1);
            let name = if person.name.trim().is_empty() { "Without a name" } else { person.name.trim() };
            let node = net.people.iter().find(|p| p.id == person.id).map(|p| p.node);
            m.push(Making::plain(Key::Person(person.id.clone()), Is::People(count), name, 0), node);
        }
        m.join();
        m.out.finish(document)
    }
}

impl Making<'_> {
    /// Fills in what refers to other things, now that all of them are there.
    fn join(&mut self) {
        let net = self.out.net.clone();
        let mut things_of = vec![None; net.nodes.len()];
        for (thing, node) in self.out.nodes.iter().enumerate() {
            if let Some(slot) = node.and_then(|n| things_of.get_mut(n)) {
                *slot = Some(thing);
            }
        }
        self.out.things_of = things_of;
        let document = self.document;
        let needs = |of: &[nexmap_model::Need], out: &Design| -> Vec<Need> {
            of.iter()
                .map(|need| {
                    let known: Vec<Option<usize>> = need
                        .any_of
                        .iter()
                        .map(|t| {
                            // A device that is drawn as the service it is.
                            let twin = t.device_id().and_then(|id| out.twin(document, id));
                            twin.or_else(|| out.by_key.get(&Key::of(t)?).copied())
                        })
                        .collect();
                    Need {
                        id: need.id.clone(),
                        gone: known.iter().any(Option::is_none) || need.is_gone(),
                        named: need.open_name().map(Into::into),
                        any: known.into_iter().flatten().collect(),
                        what: purpose_of(need, document).into(),
                        optional: need.is_optional(),
                        suggested: need.suggested == Some(true),
                        least: need.at_least.unwrap_or(1).max(1),
                    }
                })
                .collect()
        };
        let mut found: Vec<(usize, Vec<Need>)> = Vec::new();
        for (at, thing) in self.out.things.iter().enumerate() {
            let own = match &thing.key {
                Key::Service(id) => document.services.get(id.as_str()).map(|s| s.needs.as_slice()),
                Key::Person(id) => document.people.get(id.as_str()).map(|p| p.needs.as_slice()),
                _ => None,
            };
            if let Some(own) = own.filter(|n| !n.is_empty()) {
                found.push((at, needs(own, &self.out)));
            }
        }
        for (at, needs) in found {
            self.out.things[at].needs = needs;
        }
        let lines: Vec<usize> =
            (0..self.out.things.len()).filter(|i| self.out.things[*i].is == Is::Line).collect();
        for at in 0..self.out.things.len() {
            let mut feeds = Vec::new();
            match (&self.out.things[at].key, self.out.nodes[at]) {
                (Key::Internet, _) => feeds.extend(&lines),
                (Key::Device(_), Some(node)) => {
                    let of = |n: usize| self.out.things_of.get(n).copied().flatten();
                    feeds.extend(self.sources(node).into_iter().filter_map(of));
                    let joined = net.leads.iter().filter(|l| !l.power).filter_map(|l| {
                        let other = if l.from == node {
                            l.to
                        } else if l.to == node {
                            l.from
                        } else {
                            return None;
                        };
                        of(other).filter(|i| lines.contains(i))
                    });
                    for line in joined {
                        if !feeds.contains(&line) {
                            feeds.push(line);
                        }
                    }
                }
                _ => {}
            }
            feeds.retain(|f| *f != at);
            self.out.things[at].feeds = feeds;
        }
    }
}

impl Design {
    fn twin(&self, document: &Document, device: &Id) -> Option<usize> {
        if self.by_key.contains_key(&Key::Device(device.clone())) {
            return None;
        }
        let own = document.services.iter().find(|s| s.device_id.as_ref() == Some(device))?;
        self.by_key.get(&Key::Service(own.id.clone())).copied()
    }

    fn finish(mut self, document: &Document) -> Self {
        let count = self.things.len();
        // The system of a machine is shown with it when all the rest runs on that.
        let mut direct = vec![Vec::new(); count];
        for (i, thing) in self.things.iter().enumerate() {
            if let Some(on) = thing.on {
                direct[on].push(i);
            }
        }
        for at in 0..count {
            if let (Is::Machine(_), [only]) = (self.things[at].is, direct[at].as_slice())
                && nexmap_model::SYSTEMS.contains(&self.things[*only].slug)
                && !self.things[*only].suggested
            {
                self.things[at].system = Some(*only);
                self.things[at].slug = self.things[*only].slug;
                self.things[at].group = self.things[*only].group;
                self.things[*only].folded = Some(at);
            }
        }
        self.children = direct;
        let mut users = vec![Vec::new(); count];
        for (i, thing) in self.things.iter().enumerate() {
            for need in thing.needs.iter().flat_map(|n| &n.any) {
                if !users[*need].contains(&i) {
                    users[*need].push(i);
                }
            }
        }
        self.users = users;
        self.document = Some(document.clone());
        self
    }

    /// The place that a device stands in: that on a floor plan first, then its own or that of its rack.
    pub fn stands_in(&self, device: &Id) -> Option<&Id> {
        self.located.at(device)
    }

    /// Where a thing is, if it is there.
    pub fn at(&self, key: &Key) -> Option<usize> {
        self.by_key.get(key).copied()
    }

    pub fn get(&self, thing: usize) -> Option<&Thing> {
        self.things.get(thing)
    }

    pub fn node(&self, thing: usize) -> Option<usize> {
        self.nodes.get(thing).copied().flatten()
    }

    /// Whether something is off before anything happens, because no outlet is left for it or for
    /// what it runs on.
    pub fn is_off(&self, thing: usize) -> bool {
        match self.node(thing) {
            Some(node) => !self.net.rest.up.get(node).copied().unwrap_or(true),
            // A machine that stands for many of the same.
            None => {
                let on = self.children(thing);
                !on.is_empty() && on.iter().all(|i| self.is_off(*i))
            }
        }
    }

    /// How long a UPS lasts in a power cut. `None` where nothing draws on it.
    pub fn lasts(&self, thing: usize) -> Option<Lasts> {
        self.lasts.get(&thing).copied()
    }

    /// What a UPS does in a power cut, in a few words, and what is missing to say more.
    pub fn battery_words(&self, thing: usize) -> (String, Option<String>) {
        let node = self.node(thing);
        if self.gives_out.contains(&thing) {
            return ("Gives out in a power cut".into(), Some("More hangs on it than it can carry.".into()));
        }
        match self.lasts(thing) {
            None if node.is_some_and(|n| self.net.feeds_any(n)) => {
                ("Nothing draws on it in a power cut".into(), None)
            }
            None => ("Nothing is plugged into it".into(), None),
            Some(lasts @ Lasts::For(_)) => (format!("Lasts {}", lasts.short()), None),
            Some(lasts) => {
                let words = match lasts {
                    Lasts::AtMost(_) => format!("Lasts {}", lasts.short()),
                    _ => "How long it lasts is not known".into(),
                };
                let mut why = lasts.missing().unwrap_or_default().to_owned();
                if let Some(names) = self.without_watts_words(thing) {
                    let battery = match lasts {
                        Lasts::Unknown { battery: true } => "What its battery holds is not written down. ",
                        _ => "",
                    };
                    why = format!("{battery}{names} no watts written down.");
                }
                (words, Some(why))
            }
        }
    }

    /// "srv-01, srv-02 and 3 more have", for what hangs on a supply and has no watts written down.
    fn without_watts_words(&self, thing: usize) -> Option<String> {
        let open = self.without_watts(thing);
        let names: Vec<&str> = open.iter().map(|i| &*self.things[*i].name).collect();
        Some(match names.as_slice() {
            [] => return None,
            [one] => format!("{one} has"),
            [a, b] => format!("{a} and {b} have"),
            [a, b, c] => format!("{a}, {b} and {c} have"),
            [a, b, more @ ..] => format!("{a}, {b} and {} more have", more.len()),
        })
    }

    /// What hangs on a supply, also over strips, and has no watts written down.
    pub fn without_watts(&self, thing: usize) -> Vec<usize> {
        let Some(node) = self.node(thing) else { return Vec::new() };
        let (mut out, mut seen, mut next) = (Vec::new(), HashSet::from([node]), vec![node]);
        while let Some(at) = next.pop() {
            for lead in self.net.leads.iter().filter(|l| l.power && l.from == at) {
                if !seen.insert(lead.to) {
                    continue;
                }
                // What is only planned draws nothing yet, and neither does what would be behind it.
                if self.net.status[lead.to] == Status::Planned {
                    continue;
                }
                next.push(lead.to);
                if matches!(self.net.nodes[lead.to].kind, Kind::Gear { watts: None, .. }) {
                    out.extend(self.thing_of(lead.to));
                }
            }
        }
        out.sort_unstable();
        out
    }

    /// Whether it is only planned. What is in use does not count on it.
    pub fn is_planned(&self, thing: usize) -> bool {
        self.node(thing).is_some_and(|n| self.net.status[n] == Status::Planned)
    }

    /// What to say where all of it is only planned, or some of it, and is not counted.
    pub fn planned_words(&self) -> Option<String> {
        self.net.planned.words()
    }

    /// The same, and how much is out of use, for a list that would say nothing of it otherwise.
    pub fn uncounted_words(&self) -> Option<String> {
        let out = match self.net.out {
            0 => None,
            1 => Some("One device out of use is not counted.".to_owned()),
            n => Some(format!("{n} devices out of use are not counted.")),
        };
        let all: Vec<String> = self.planned_words().into_iter().chain(out).collect();
        (!all.is_empty()).then(|| all.join(" "))
    }

    /// What every number about it takes for granted, to be said once beside a list of them.
    pub fn granted_words(&self) -> Option<String> {
        let all = self.net.granted().words(&self.net);
        (!all.is_empty()).then(|| all.join(" "))
    }

    /// Whether any link or cable goes to it, joined to the rest or not.
    fn has_cable(&self, node: usize) -> bool {
        let (Some(document), Some(own)) = (&self.document, &self.net.nodes[node].device) else {
            return false;
        };
        document.links.iter().any(|l| l.source_id == *own || l.target_id == *own)
            || document.rack_cables.iter().any(|c| c.a_end.device_id == *own || c.b_end.device_id == *own)
    }

    /// What is not written down, and where to do that.
    pub(super) fn unsaid(&self, doubt: Doubt, thing: usize) -> Unsaid {
        let name = |n: usize| self.net.nodes.get(n).map_or("", |n| n.name.trim());
        let (words, at) = match doubt {
            Doubt::Cable(n) if !self.has_cable(n) => (format!("No cable is drawn to {}.", name(n)), n),
            Doubt::Cable(n) if self.net.is_apart(n) => {
                (format!("{} is not joined to the rest of the design.", name(n)), n)
            }
            Doubt::Cable(n) => (format!("How {} reaches the internet is not drawn.", name(n)), n),
            Doubt::Other(n) => (format!("Something that {} hangs on is not written down.", name(n)), n),
            Doubt::Place(n) => (format!("Nobody has said where {} runs.", name(n)), n),
            Doubt::Drawn(a, b) => {
                (format!("{} and {} are drawn as joined, but not cabled in the racks.", name(a), name(b)), a)
            }
            Doubt::Load(n) => {
                let open = self.thing_of(n).and_then(|t| self.without_watts_words(t));
                let why = match open {
                    Some(names) => format!(", as {names} no watts written down"),
                    None => String::new(),
                };
                (format!("What hangs on {} may be too much for it{why}.", name(n)), n)
            }
        };
        Unsaid { words, doubt, at: self.thing_of(at), which: vec![thing] }
    }

    /// Whether it is itself without power, and not what runs on something without. What is only
    /// planned needs none yet, and what is out of use needs none any more.
    pub fn is_dark(&self, thing: usize) -> bool {
        self.node(thing).is_some_and(|n| self.is_dark_node(n))
    }

    fn is_dark_node(&self, node: usize) -> bool {
        self.net.status[node] == Status::InUse && self.net.dark.contains(&node)
    }

    /// Where it begins that a thing is off.
    fn off_from(&self, thing: usize) -> Option<usize> {
        let mut at = self.node(thing);
        for _ in 0..self.net.nodes.len() {
            let Some(next) = at.and_then(|n| self.net.rest.because[n]) else { break };
            at = Some(next);
        }
        at
    }

    /// Why a thing is off before anything happens, as a sentence about it.
    pub fn off_words(&self, thing: usize) -> Option<String> {
        if !self.is_off(thing) {
            return None;
        }
        if self.node(thing).is_some_and(|n| self.net.status[n] == Status::Out) {
            return Some("It is out of use.".into());
        }
        if self.node(thing).is_some_and(|n| self.net.dark.contains(&n)) {
            let why = self.node(thing).and_then(|n| self.no_power_words(n, false));
            return Some(format!("It has no power{}.", why.unwrap_or_default()));
        }
        let at = self.off_from(thing);
        let on = at.filter(|n| Some(*n) != self.node(thing)).and_then(|n| {
            let state = match self.net.status[n] {
                Status::Out => "is out of use",
                Status::Planned => "is only planned",
                Status::InUse => "has no power",
            };
            Some(format!("It is off, because {} {state}.", self.net.nodes.get(n)?.name))
        });
        Some(on.unwrap_or_else(|| "It is off, because what it needs is not there.".into()))
    }

    /// What has no power before anything happens. `None` when all of it has.
    pub fn without_power(&self) -> Option<String> {
        // Those with the same reason in one sentence.
        let mut all: Vec<(Option<&NoPower>, Vec<usize>)> = Vec::new();
        for thing in (0..self.things.len()).filter(|i| self.is_dark(*i)) {
            let why = self.node(thing).and_then(|n| self.net.no_power.get(&n));
            match all.iter_mut().find(|a| a.0 == why) {
                Some(own) => own.1.push(thing),
                None => all.push((why, vec![thing])),
            }
        }
        if all.is_empty() {
            return None;
        }
        let said = all.iter().map(|(_, own)| {
            let name = |i: usize| &self.things[own[i]].name;
            let who = match own.len() {
                1 => format!("{} has", name(0)),
                2 => format!("{} and {} have", name(0), name(1)),
                n => format!("{}, {} and {} more have", name(0), name(1), n - 2),
            };
            let why = self.node(own[0]).and_then(|n| self.no_power_words(n, own.len() > 1));
            format!("{who} no power{}.", why.unwrap_or_default())
        });
        let said = said.collect::<Vec<_>>().join(" ");
        // Only those that are off because of these, and not for another reason.
        let by_these = |i: usize| self.off_from(i).is_some_and(|n| self.is_dark_node(n));
        let off = |i: &usize| {
            self.things[*i].is == Is::Service && self.is_off(*i) && !self.is_planned(*i) && by_these(*i)
        };
        let services = match (0..self.things.len()).filter(off).count() {
            0 => String::new(),
            1 => " One service does not run because of that.".into(),
            n => format!(" {n} services do not run because of that."),
        };
        Some(format!("{said}{services}"))
    }

    /// ", because no outlet is left for it in its rack", for what has no power.
    fn no_power_words(&self, node: usize, are_several: bool) -> Option<String> {
        let (them, their) = if are_several { ("them", "their") } else { ("it", "its") };
        Some(match self.net.no_power.get(&node)? {
            NoPower::Full(None) => format!(", because no outlet is left for {them} in {their} rack"),
            NoPower::Full(Some(feed)) => {
                format!(", because no outlet on feed {feed} is left for {them} in {their} rack")
            }
            NoPower::NoStrip(feed) => {
                format!(", because no power strip in {their} rack is on feed {feed}")
            }
            NoPower::NoPoe(switch) => {
                let name = self.net.nodes[*switch].name.trim();
                format!(", because {name} gives {them} none over the cable (PoE)")
            }
            NoPower::Absent(strips) => {
                let name = |n: &usize| self.net.nodes[*n].name.trim();
                let is_planned = |n: &usize| self.net.status[*n] == Status::Planned;
                let state = match strips.iter().filter(|n| is_planned(n)).count() {
                    0 => "out of use",
                    n if n == strips.len() => "only planned",
                    _ => "not in use",
                };
                match strips.as_slice() {
                    [one] => format!(", because {} is {state}", name(one)),
                    [a, b] => format!(", because {} and {} are {state}", name(a), name(b)),
                    more => format!(", because {} {} are {state}", more.len(), self.sources_words(more)),
                }
            }
        })
    }

    /// What gives power, in the plural and by its kinds.
    fn sources_words(&self, all: &[usize]) -> &'static str {
        let document = self.document.as_ref();
        let of = |n: &usize| document?.devices.get(self.net.nodes[*n].device.as_ref()?.as_str());
        let has = |is: fn(&Device) -> bool| all.iter().filter_map(of).any(is);
        match (has(is_transfer_switch), has(|d| !is_pdu(d))) {
            (false, false) => "power strips",
            (true, false) => "transfer switches and power strips",
            (false, true) => "UPS units and power strips",
            (true, true) => "UPS units, transfer switches and power strips",
        }
    }

    pub fn thing_of(&self, node: usize) -> Option<usize> {
        self.things_of.get(node).copied().flatten()
    }

    /// What runs straight on a thing. What runs on the system of a machine is on the machine.
    pub fn children(&self, thing: usize) -> &[usize] {
        let own = self.things.get(thing).and_then(|t| t.system).unwrap_or(thing);
        self.children.get(own).map_or(&[], Vec::as_slice)
    }

    /// What it runs on, from the nearest to the machine.
    pub fn above(&self, thing: usize) -> Vec<usize> {
        let mut path: Vec<usize> = Vec::new();
        let mut at = self.things.get(thing).and_then(|t| t.on);
        while let Some(next) = at.filter(|n| !path.contains(n)) {
            if self.things[next].folded.is_none() {
                path.push(next);
            }
            at = self.things[next].on;
        }
        path
    }

    pub fn machine(&self, thing: usize) -> usize {
        self.above(thing).last().copied().unwrap_or(thing)
    }

    /// The machine that it runs on as things are. What may run on several is drawn on the first of
    /// them, which can be one that is only planned. The thing itself where it is on none of ours.
    pub fn runs_on(&self, thing: usize) -> usize {
        let drawn = self.machine(thing);
        if !self.is_planned(drawn) || self.is_planned(thing) {
            return drawn;
        }
        let places = self.node(thing).and_then(|n| self.net.rest.places.get(n));
        let now = places.into_iter().flatten().find_map(|place| match place {
            Root::Device(node) => self.thing_of(*node),
            Root::Outside => self.at(&Key::Internet),
            Root::Unknown | Root::Somewhere => None,
        });
        now.unwrap_or(thing)
    }

    /// Who needs a thing. Those that need one of several count too.
    pub fn users(&self, thing: usize) -> &[usize] {
        self.users.get(thing).map_or(&[], Vec::as_slice)
    }

    /// The address people reach it at: its own, or that of what it runs on.
    pub fn address(&self, thing: usize) -> Arc<str> {
        let own = std::iter::once(thing).chain(self.above(thing));
        own.map(|i| self.things[i].address.clone()).find(|a| !a.is_empty()).unwrap_or_default()
    }

    /// What it needs and what needs it, step by step, without asking what would stop.
    pub fn both_ways(&self, thing: usize) -> (HashSet<usize>, HashSet<usize>) {
        let walk = |out: &dyn Fn(usize) -> Vec<usize>| {
            let mut seen = HashSet::new();
            let mut next = out(thing);
            while let Some(at) = next.pop() {
                if at != thing && seen.insert(at) {
                    next.extend(out(at));
                }
            }
            seen
        };
        let down = walk(&|i| {
            let t = &self.things[i];
            t.needs.iter().flat_map(|n| n.any.iter().copied()).chain(t.on).chain(t.feeds.clone()).collect()
        });
        let up = walk(&|i| self.users(i).iter().chain(&self.children[i]).copied().collect());
        (down, up)
    }

    pub fn count(&self, want: impl Fn(&Is) -> bool) -> usize {
        self.things.iter().filter(|t| t.folded.is_none() && want(&t.is)).count()
    }

    /// People in the design, all teams together.
    pub fn heads(&self) -> u32 {
        self.things.iter().map(|t| if let Is::People(n) = t.is { n } else { 0 }).fold(0, u32::saturating_add)
    }

    /// Whether anything runs here at all.
    pub fn is_bare(&self) -> bool {
        !self.things.iter().any(|t| matches!(t.key, Key::Service(_) | Key::Person(_)))
    }

    /// What decides where things are drawn. Two designs with the same are laid out alike.
    pub fn outline(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.places.len().hash(&mut hasher);
        for thing in &self.things {
            std::mem::discriminant(&thing.is).hash(&mut hasher);
            (thing.on, thing.place, thing.system, thing.folded).hash(&mut hasher);
            (&thing.feeds, thing.group).hash(&mut hasher);
            for need in &thing.needs {
                need.any.hash(&mut hasher);
            }
        }
        hasher.finish()
    }

    fn written(&self, thing: &Thing) -> Option<&Service> {
        self.document.as_ref()?.services.get(thing.key.service()?.as_str())
    }

    /// When somebody wants it started again, if they have said so.
    pub fn start_order(&self, thing: usize) -> Option<StartOrder> {
        self.written(self.things.get(thing)?)?.start_order.clone()
    }

    /// Whether nothing is written down about what a service needs.
    pub(super) fn says_nothing(&self, thing: usize) -> bool {
        let own = &self.things[thing];
        own.needs.is_empty() && self.written(own).is_some_and(|s| s.data_on.is_empty())
    }

    /// What is not written down yet, worst first.
    pub fn gaps(&self) -> Vec<Gap> {
        let blank = |text: &Option<String>| text.as_deref().is_none_or(|t| t.trim().is_empty());
        let keeps = |s: &Service| !blank(&s.data) || !s.data_on.is_empty();
        let which = |want: &dyn Fn(&Thing, &Service) -> bool| -> Vec<usize> {
            let services = self.things.iter().enumerate().filter(|(_, t)| t.is == Is::Service);
            services.filter(|(_, t)| self.written(t).is_some_and(|s| want(t, s))).map(|(i, _)| i).collect()
        };
        let nowhere = self.at(&Key::Nowhere);
        let far = self.document.iter().flat_map(Document::far_missing).map(|(host, ids)| Gap {
            words: far_words(&host, ids.len()),
            which: ids.iter().filter_map(|id| self.at(&Key::Service(id.clone()))).collect(),
        });
        let far: Vec<Gap> = far.collect();
        let is_far = |i: &usize| far.iter().any(|g| g.which.contains(i));
        let all: [(&str, &str, Vec<usize>); 5] = [
            (
                "have no machine",
                "One has no machine",
                which(&|t, s| nowhere.is_some() && t.on == nowhere && s.open_place().is_none()),
            ),
            (
                "need something that is not here",
                "One needs something that is not here",
                which(&|t, _| t.needs.iter().any(Need::is_missing)),
            ),
            (
                "keep data that nothing backs up",
                "One keeps data that nothing backs up",
                which(&|_, s| keeps(s) && blank(&s.backup) && s.backup_to.is_empty()),
            ),
            (
                "have nobody who looks after them",
                "One has nobody who looks after it",
                which(&|_, s| s.keepers.is_empty()),
            ),
            (
                "do not say how to start them again",
                "One does not say how to start it again",
                which(&|_, s| keeps(s) && blank(&s.start)),
            ),
        ];
        let word = |(many, one, which): (&str, &str, Vec<usize>)| Gap {
            words: if which.len() == 1 { one.to_owned() } else { format!("{} {many}", which.len()) },
            which,
        };
        let mut all: Vec<Gap> = all.into_iter().map(word).collect();
        // Said once, by the machine that is missing.
        all[1].which.retain(|i| !is_far(i));
        let is_gone = |t: &Thing| t.needs.iter().any(|n| !n.optional && !n.suggested && n.any.is_empty());
        let people = self.things.iter().enumerate().filter(|(_, t)| matches!(t.is, Is::People(_)));
        all[1].which.extend(people.filter(|(_, t)| is_gone(t)).map(|(i, _)| i));
        if all[1].which.len() == 1 {
            all[1].words = "One needs something that is not here".into();
        } else {
            all[1].words = format!("{} need something that is not here", all[1].which.len());
        }
        all.retain(|g| !g.which.is_empty());
        far.into_iter().chain(all).collect()
    }

    /// Why all that is said of what stops is too low: something that is known to be needed is
    /// not in the design. `None` when nothing is known to be missing.
    pub fn missing(&self) -> Option<String> {
        let far = self.document.iter().flat_map(Document::far_missing);
        let mut said: Vec<String> = far.map(|(host, ids)| far_words(&host, ids.len())).collect();
        said.extend(self.document.as_ref().and_then(Document::open_words));
        if !said.is_empty() {
            return Some(said.join(" "));
        }
        let open = |t: &&Thing| t.needs.iter().any(Need::is_missing);
        let services = self.things.iter().filter(|t| t.is == Is::Service).filter(open).count();
        let people = self.things.iter().filter(|t| matches!(t.is, Is::People(_))).filter(open);
        let people: Vec<&str> = people.map(|t| &*t.name).collect();
        let what = match (services, people.as_slice()) {
            (0, []) => return None,
            (1, []) => "1 service needs".into(),
            (n, []) => format!("{n} services need"),
            (0, [one]) => format!("{one} needs"),
            (0, all) => format!("{} people or teams need", all.len()),
            (1, [one]) => format!("1 service and {one} need"),
            (n, [one]) => format!("{n} services and {one} need"),
            (n, all) => {
                let services = if n == 1 { "1 service".to_owned() } else { format!("{n} services") };
                format!("{services} and {} people or teams need", all.len())
            }
        };
        Some(format!("{what} something that is not in this design."))
    }
}
