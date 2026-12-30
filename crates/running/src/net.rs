//! What hangs on what, and what stops when something fails, read from the design: its gear
//! and how that is plugged in and cabled, its services and what they need, and its people.
//!
//! What the design does not say is never taken for a fault. A service whose place nobody
//! has given goes on, and a need that cannot be met even while everything works says more
//! about the design than about the network: it is listed in [`Net::unclear`].

use std::collections::{HashMap, HashSet};

use nexmap_art::Look;
use nexmap_model::{DeviceType, Document, Id};
use nexmap_rack::gear::{is_pdu, needs_power_cord};

use crate::services::look_of_kind;

mod busy;
mod read;

/// Something that runs, as it is drawn.
#[derive(Clone, Debug)]
pub struct Service {
    pub id: Id,
    pub name: String,
    pub look: Look,
    pub node: usize,
    /// It is there for others to run on, and does not count as a service.
    pub host: bool,
    /// The machine it is on in the end, when that is known.
    pub machine: Option<usize>,
}

/// Somebody who would notice, as they are drawn.
#[derive(Clone, Debug)]
pub struct Person {
    pub id: Id,
    pub name: String,
    pub node: usize,
    /// How many they are.
    pub size: u32,
    /// The device they are at.
    pub at: Option<usize>,
    /// What they do. It follows the name at once, as " is on the phone" or ": on the phone".
    pub content: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Mains,
    /// The line from the street.
    Line,
    /// Gives power on, and has none of its own.
    Strip,
    Ups {
        /// What its battery holds.
        watt_hours: f32,
    },
    Gear {
        watts: f32,
        /// Runs on by itself, as a laptop does, or has no plug at all.
        own_battery: bool,
    },
    /// By its place in [`Net::services`].
    Service(usize),
    /// By its place in [`Net::people`].
    Person(usize),
}

/// What a card terminal is counted as. Files keep it as a till, which it stands beside.
pub fn card_terminal() -> DeviceType {
    DeviceType::Other("card terminal".into())
}

/// What a device is, as somebody says it who counts what there is.
pub fn sort_of(device: &nexmap_model::Device) -> DeviceType {
    let is_card = device.device_type == DeviceType::PointOfSale && device.look.as_deref() == Some("card");
    if is_card { card_terminal() } else { device.device_type.clone() }
}

#[derive(Clone, Debug)]
pub struct Node {
    pub name: String,
    pub kind: Kind,
    /// Its device in the document, and what that is.
    pub device: Option<Id>,
    pub sort: Option<DeviceType>,
}

/// A cord or a cable between two nodes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Lead {
    pub from: usize,
    pub to: usize,
    pub power: bool,
    /// Can be pulled out. The air cannot.
    pub cable: bool,
    /// The cable or link in the document.
    pub id: Option<Id>,
    /// The supply that a cord goes to, or the plug, for a device with several.
    pub supply: Option<Id>,
}

/// Something that a service or a person needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Goal {
    Device(usize),
    Service(usize),
    Outside,
    /// There, and nobody has drawn how it is reached. It has to work, and no more is known.
    Apart(usize),
}

#[derive(Clone, Debug)]
struct Want {
    any: Vec<Goal>,
    least: usize,
    /// It goes on without.
    optional: bool,
}

/// Where something is for the network.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Root {
    Device(usize),
    /// On the internet.
    Outside,
    /// Nobody has said. It is taken to be reached.
    Unknown,
    /// Everything it was on has stopped.
    Gone,
}

/// Everything, and what it hangs on.
#[derive(Clone, Debug, Default)]
pub struct Net {
    pub nodes: Vec<Node>,
    pub leads: Vec<Lead>,
    /// Gear that the racks say has no power now, as it found no outlet.
    pub dark: Vec<usize>,
    /// How things are before anything happens. What is dark is off, with all that needs it, and it
    /// is never said to stop: it has.
    pub rest: State,
    pub services: Vec<Service>,
    pub people: Vec<Person>,
    /// Who needs something that they do not reach even now, as far as the design says, by
    /// their node and the need.
    pub unclear: Vec<(usize, Id)>,
    by_device: HashMap<Id, usize>,
    by_service: HashMap<Id, usize>,
    /// By node: what it runs on, or the devices somebody is at. The first that works counts.
    hosts: Vec<Vec<usize>>,
    /// It can also run on the internet.
    outside: Vec<bool>,
    wants: Vec<Vec<Want>>,
    /// How many of its supplies each node needs.
    supplies: Vec<usize>,
    /// The service that a device of the diagram is.
    twin: HashMap<usize, usize>,
    lines: Vec<usize>,
    /// Services and people, each after what it runs on.
    order: Vec<usize>,
    /// Power leads by the node they feed.
    feeds: Vec<Vec<usize>>,
    /// By node, the nodes to look at again when it stops.
    leaning: Vec<Vec<usize>>,
}

/// What is wrong at the moment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Upset {
    pub broken: HashSet<usize>,
    pub pulled: HashSet<usize>,
    /// Batteries that have run out.
    pub empty: HashSet<usize>,
}

impl Upset {
    pub fn is_calm(&self) -> bool {
        self.broken.is_empty() && self.pulled.is_empty()
    }
}

/// Which nodes work, after how many steps each of the others stopped, and what it missed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub up: Vec<bool>,
    pub step: Vec<usize>,
    /// The nearest thing that each one that stopped had to have.
    pub because: Vec<Option<usize>>,
}

impl State {
    /// Everything works. How a design is before anything happens is [`Net::rest`].
    fn rest(nodes: usize) -> Self {
        Self { up: vec![true; nodes], step: vec![0; nodes], because: vec![None; nodes] }
    }

    fn on(&self, node: usize) -> bool {
        self.up.get(node).copied().unwrap_or(false)
    }
}

/// What is joined to what over the network at one moment, and where everything is.
struct Reach {
    group: Vec<u32>,
    /// The groups with a line to the outside.
    outside: HashSet<u32>,
    root: Vec<Root>,
}

impl Reach {
    fn joined(&self, a: Root, b: Root) -> bool {
        let group = |n: usize| self.group.get(n).copied().unwrap_or(u32::MAX);
        match (a, b) {
            (Root::Unknown | Root::Gone, _) | (_, Root::Unknown | Root::Gone) => true,
            (Root::Outside, Root::Outside) => true,
            (Root::Device(a), Root::Device(b)) => a == b || group(a) == group(b),
            (Root::Device(n), Root::Outside) | (Root::Outside, Root::Device(n)) => {
                self.outside.contains(&group(n))
            }
        }
    }
}

/// Joins the groups of two things, and halves the way to the first of each.
fn first_of(group: &mut [u32], mut at: usize) -> usize {
    while let Some(up) = group.get(at).copied()
        && up as usize != at
    {
        let above = group.get(up as usize).copied().unwrap_or(up);
        group[at] = above;
        at = above as usize;
    }
    at
}

/// What a small tower UPS and one in a rack hold, to a volt-ampere of their size.
const WATT_HOURS: f32 = 84.;

/// Whether a kind of device has no plug: it has a battery, or it is no box at all.
fn has_no_plug(kind: &DeviceType) -> bool {
    use DeviceType::*;
    matches!(
        kind,
        Laptop
            | Mobile
            | Wearable
            | Vm
            | Container
            | Cloud
            | Vpc
            | CloudSubnet
            | InternetGateway
            | NatGateway
            | RouteTable
            | SecurityGroup
            | VpnGateway
            | Kubernetes
            | ManagedDb
            | ObjectStorage
            | WebApp
            | ApiGateway
            | Serverless
            | Queue
            | MessageBroker
            | Cache
            | Cdn
            | Dns
            | Identity
            | SecretStore
            | Monitoring
            | MailServer
            | Repository
    )
}

impl Net {
    /// Reads a design.
    pub fn new(document: &Document) -> Self {
        let mut net = Self::default();
        net.nodes.push(Node { name: "The mains".into(), kind: Kind::Mains, device: None, sort: None });
        // Some draw the internet as a cloud, and nothing else.
        let has_line = document.devices.iter().any(|d| d.device_type == DeviceType::Isp);
        for device in document.devices.iter() {
            let kind = match device.device_type {
                DeviceType::Isp => Kind::Line,
                DeviceType::Cloud if !has_line => Kind::Line,
                DeviceType::PatchPanel => continue,
                _ if is_pdu(device) => Kind::Strip,
                // Panels, shelves and drawers have nothing that could stop.
                _ if device.rack_id.is_some()
                    && device.device_type != DeviceType::Ups
                    && !needs_power_cord(device) =>
                {
                    continue;
                }
                DeviceType::Ups => {
                    let rated = device.rated_watts.unwrap_or(700.) as f32;
                    let held = device.battery_wh.filter(|wh| *wh > 0.).map(|wh| wh as f32);
                    Kind::Ups { watt_hours: held.unwrap_or(WATT_HOURS * (rated / 700.).max(0.2)) }
                }
                _ => Kind::Gear {
                    watts: device.watts.unwrap_or(0.).clamp(0., 1e6) as f32,
                    own_battery: has_no_plug(&device.device_type),
                },
            };
            net.by_device.insert(device.id.clone(), net.nodes.len());
            if kind == Kind::Line {
                net.lines.push(net.nodes.len());
            }
            net.nodes.push(Node {
                name: device.name.clone(),
                kind,
                device: Some(device.id.clone()),
                sort: Some(sort_of(device)),
            });
        }
        let running = nexmap_model::Running::new(document);
        for service in document.services.iter() {
            let node = net.nodes.len();
            net.by_service.insert(service.id.clone(), node);
            net.nodes.push(Node {
                name: service.name.clone(),
                kind: Kind::Service(net.services.len()),
                device: None,
                sort: None,
            });
            net.services.push(Service {
                id: service.id.clone(),
                name: service.name.clone(),
                look: look_of_kind(service.kind.as_deref(), service.group.as_deref()),
                node,
                host: running.is_host(service),
                machine: None,
            });
        }
        for person in document.people.iter() {
            let node = net.nodes.len();
            net.nodes.push(Node {
                name: person.name.clone(),
                kind: Kind::Person(net.people.len()),
                device: None,
                sort: None,
            });
            net.people.push(Person {
                id: person.id.clone(),
                name: person.name.clone(),
                node,
                size: person.size.unwrap_or(1).max(1),
                at: None,
                content: String::new(),
            });
        }
        net.supplies = vec![1; net.nodes.len()];
        let wires = net.data(document);
        net.power(document, &wires);
        for lead in wires {
            net.lead(lead);
        }
        // Whatever was said twice is there once.
        let mut seen = HashSet::new();
        net.leads.retain(|lead| seen.insert(lead.clone()));
        net.without_circles();
        net.running(document);
        net.lean();
        net.settle(document);
        net.rest = net.solve(&Upset::default());
        net.busy(document);
        net
    }

    /// The node of a device.
    pub fn of(&self, device: &Id) -> Option<usize> {
        self.by_device.get(device).copied()
    }

    pub fn of_service(&self, service: &Id) -> Option<usize> {
        self.by_service.get(service).copied()
    }

    /// The first node of that name. Names may be there more than once.
    pub fn named(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.name == name)
    }

    /// Whether a node counts as a service. What others run on is a host, as everywhere.
    pub fn counts_as_service(&self, node: usize) -> bool {
        matches!(self.nodes.get(node).map(|n| &n.kind), Some(Kind::Service(i)) if !self.services[*i].host)
    }

    /// Whether anything is plugged into a node.
    pub fn feeds_any(&self, node: usize) -> bool {
        self.leads.iter().any(|l| l.power && l.from == node)
    }

    /// How many services are on a machine, however deep.
    pub fn runs_on(&self, machine: usize) -> usize {
        self.services.iter().filter(|s| s.machine == Some(machine)).count()
    }

    /// Notes who has to be looked at again when something stops.
    fn lean(&mut self) {
        let count = self.nodes.len();
        self.feeds = vec![Vec::new(); count];
        self.leaning = vec![Vec::new(); count];
        for (i, lead) in self.leads.iter().enumerate().filter(|(_, l)| l.power) {
            self.feeds[lead.to].push(i);
            self.leaning[lead.from].push(lead.to);
        }
        for own in 0..count {
            for host in &self.hosts[own] {
                self.leaning[*host].push(own);
            }
            for goal in self.wants[own].iter().flat_map(|w| &w.any) {
                if let Goal::Device(n) | Goal::Service(n) | Goal::Apart(n) = goal {
                    self.leaning[*n].push(own);
                }
            }
        }
        for (device, own) in &self.twin {
            self.leaning[*own].push(*device);
        }
    }

    /// What is joined at one moment.
    /// Devices that people use and that work, and have lost their way to the internet.
    pub fn offline(&self, state: &State, upset: &Upset) -> Vec<usize> {
        let now = self.reach(state, upset);
        let before = self.reach(&self.rest, &Upset::default());
        let is_used = |n: &Node| {
            use DeviceType::*;
            n.sort.as_ref().is_some_and(|k| {
                matches!(
                    k,
                    PointOfSale
                        | EndUser
                        | Laptop
                        | Mobile
                        | Printer
                        | Camera
                        | Tv
                        | GameConsole
                        | IpPhone
                        | SmartSpeaker
                        | Iot
                        | VideoRecorder
                        | Server
                        | Nas
                ) || *k == card_terminal()
            })
        };
        let lost = |i: &usize| {
            let own = Root::Device(*i);
            state.on(*i) && before.joined(own, Root::Outside) && !now.joined(own, Root::Outside)
        };
        self.nodes.iter().enumerate().filter(|(_, n)| is_used(n)).map(|(i, _)| i).filter(lost).collect()
    }

    fn reach(&self, state: &State, upset: &Upset) -> Reach {
        let mut group: Vec<u32> = (0..self.nodes.len() as u32).collect();
        for (i, lead) in self.leads.iter().enumerate().filter(|(_, l)| !l.power) {
            if state.on(lead.from) && state.on(lead.to) && !upset.pulled.contains(&i) {
                let (a, b) = (first_of(&mut group, lead.from), first_of(&mut group, lead.to));
                group[a.max(b)] = a.min(b) as u32;
            }
        }
        for at in 0..group.len() {
            group[at] = first_of(&mut group, at) as u32;
        }
        let outside = self.lines.iter().filter(|l| state.on(**l)).map(|l| group[*l]).collect();
        let mut reach = Reach { group, outside, root: Vec::new() };
        self.place(state, &mut reach);
        reach
    }

    /// Finds where everything is at one moment. Whether that has changed.
    fn place(&self, state: &State, reach: &mut Reach) -> bool {
        let mut root: Vec<Root> = (0..self.nodes.len()).map(Root::Device).collect();
        for own in &self.order {
            let hosts = &self.hosts[*own];
            root[*own] = match hosts.iter().find(|h| state.on(**h)) {
                Some(host) => root[*host],
                None if self.outside[*own] => Root::Outside,
                None if hosts.is_empty() => Root::Unknown,
                None => Root::Gone,
            };
        }
        let changed = root != reach.root;
        reach.root = root;
        changed
    }

    fn is_met(&self, own: usize, goal: Goal, state: &State, reach: &Reach) -> bool {
        let root = |n: usize| reach.root.get(n).copied().unwrap_or(Root::Unknown);
        match goal {
            Goal::Apart(n) => state.on(n),
            Goal::Device(n) => state.on(n) && reach.joined(root(own), Root::Device(n)),
            // With its machine gone, the service goes first, and is what is missed.
            Goal::Service(n) => state.on(n) && reach.joined(root(own), root(n)),
            Goal::Outside => !self.lines.is_empty() && reach.joined(root(own), Root::Outside),
        }
    }

    /// Whether a node still works, and if not, what it missed.
    fn stands(&self, node: usize, state: &State, upset: &Upset, reach: &Reach) -> Result<(), Option<usize>> {
        if upset.broken.contains(&node) || self.dark.contains(&node) {
            return Err(None);
        }
        let powered = || {
            let live = |i: &&usize| !upset.pulled.contains(i) && state.on(self.leads[**i].from);
            let feeds = &self.feeds[node];
            if feeds.iter().filter(live).count() >= self.supplies[node] {
                return Ok(());
            }
            Err(feeds.iter().find(|i| !live(i)).map(|i| self.leads[*i].from))
        };
        match &self.nodes[node].kind {
            Kind::Mains | Kind::Line => Ok(()),
            Kind::Strip => powered(),
            Kind::Ups { .. } if !upset.empty.contains(&node) => Ok(()),
            Kind::Ups { .. } => powered(),
            Kind::Gear { own_battery, .. } => match self.twin.get(&node) {
                Some(own) if state.on(*own) => Ok(()),
                Some(own) => Err(Some(*own)),
                None if *own_battery => Ok(()),
                None => powered(),
            },
            Kind::Service(_) | Kind::Person(_) => {
                let hosts = &self.hosts[node];
                if !hosts.is_empty() && !self.outside[node] && !hosts.iter().any(|h| state.on(*h)) {
                    return Err(hosts.first().copied());
                }
                for want in self.wants[node].iter().filter(|w| !w.optional) {
                    self.has(node, want, state, reach)?;
                }
                Ok(())
            }
        }
    }

    fn has(&self, node: usize, want: &Want, state: &State, reach: &Reach) -> Result<(), Option<usize>> {
        let met = |goal: &&Goal| self.is_met(node, **goal, state, reach);
        if want.any.iter().filter(met).count() >= want.least {
            return Ok(());
        }
        Err(want.any.iter().find(|g| !met(g)).and_then(|goal| match goal {
            Goal::Device(n) | Goal::Service(n) | Goal::Apart(n) => Some(*n),
            Goal::Outside => self.lines.first().copied(),
        }))
    }

    /// Lets trouble run its course, a step at a time, so that the order things stop in is
    /// the order they really would.
    pub fn solve(&self, upset: &Upset) -> State {
        let n = self.nodes.len();
        let mut state = State::rest(n);
        let mut reach = self.reach(&state, upset);
        let mut look: Vec<usize> = (0..n).collect();
        // Nothing comes back within one run, so there are at most as many steps as nodes.
        for step in 1..=n + 1 {
            let mut failing: Vec<(usize, Option<usize>)> = Vec::new();
            for node in look.drain(..).filter(|i| state.up[*i]) {
                if let Err(because) = self.stands(node, &state, upset, &reach) {
                    failing.push((node, because));
                }
            }
            if failing.is_empty() {
                break;
            }
            let mut joins = false;
            for (node, because) in &failing {
                state.up[*node] = false;
                state.step[*node] = step;
                state.because[*node] = *because;
                joins |= !matches!(self.nodes[*node].kind, Kind::Service(_) | Kind::Person(_));
            }
            let moved = if joins {
                reach = self.reach(&state, upset);
                true
            } else {
                self.place(&state, &mut reach)
            };
            look.extend(failing.iter().flat_map(|(node, _)| &self.leaning[*node]));
            if moved {
                look.extend(&self.order);
            }
            look.sort_unstable();
            look.dedup();
        }
        state
    }

    /// What goes on, but without something that it does better with, or with none to spare
    /// of what it had two of.
    pub fn reduced(&self, upset: &Upset, state: &State) -> Vec<usize> {
        let reach = self.reach(state, upset);
        let is_less = |node: &usize| {
            self.wants[*node].iter().any(|want| {
                let met = want.any.iter().filter(|g| self.is_met(*node, **g, state, &reach)).count();
                met < want.any.len() && met <= want.least
            })
        };
        let up = (0..self.nodes.len()).filter(|n| state.up[*n]);
        let supplies = |node: &usize| {
            let live = |i: &&usize| !upset.pulled.contains(i) && state.on(self.leads[**i].from);
            let feeds = &self.feeds[*node];
            let now = feeds.iter().filter(live).count();
            matches!(self.nodes[*node].kind, Kind::Gear { .. })
                && feeds.len() > self.supplies[*node]
                && now < feeds.len()
                && now <= self.supplies[*node]
        };
        up.filter(|n| is_less(n) || supplies(n)).collect()
    }

    /// The order in which things come back: what gives, before what takes.
    pub fn depth(&self) -> Vec<usize> {
        let n = self.nodes.len();
        let mut depth = vec![0usize; n];
        // Cords go in no circle, so each is passed once, after those before it.
        let mut left: Vec<usize> = self.feeds.iter().map(Vec::len).collect();
        let mut next: Vec<usize> = (0..n).filter(|i| left[*i] == 0).collect();
        let mut takes: Vec<Vec<usize>> = vec![Vec::new(); n];
        for lead in self.leads.iter().filter(|l| l.power) {
            takes[lead.from].push(lead.to);
        }
        while let Some(at) = next.pop() {
            for to in &takes[at] {
                depth[*to] = depth[*to].max(depth[at] + 1);
                left[*to] -= 1;
                if left[*to] == 0 {
                    next.push(*to);
                }
            }
        }
        let most = depth.iter().copied().max().unwrap_or(0);
        for service in &self.services {
            // A machine with work to do takes longer to start than the network it is on.
            if let Some(machine) = service.machine {
                depth[machine] = most + 1;
            }
        }
        let after = self.after();
        let last = after.iter().copied().max().unwrap_or(0);
        for (i, node) in self.nodes.iter().enumerate() {
            match node.kind {
                Kind::Service(_) => depth[i] = most + 2 + after[i],
                Kind::Person(_) => depth[i] = most + 3 + last,
                _ => {}
            }
        }
        for (device, own) in &self.twin {
            depth[*device] = depth[*own];
        }
        depth
    }

    fn is_service(&self, node: usize) -> bool {
        matches!(self.nodes[node].kind, Kind::Service(_))
    }

    /// The services that have to be there before this one: what it needs, whether or not
    /// anybody has drawn how that is reached, and what it runs in.
    pub fn before(&self, node: usize) -> Vec<usize> {
        let wants = self.wants[node].iter().filter(|w| !w.optional).flat_map(|w| &w.any);
        let needed = wants.filter_map(|g| match g {
            Goal::Service(n) | Goal::Apart(n) if self.is_service(*n) => Some(*n),
            _ => None,
        });
        needed.chain(self.hosts[node].iter().copied().filter(|h| self.is_service(*h))).collect()
    }

    /// Services that need each other, all round, so that none of them can be the first.
    pub fn circles(&self) -> Vec<Vec<usize>> {
        let n = self.nodes.len();
        let before: Vec<Vec<usize>> =
            (0..n).map(|i| if self.is_service(i) { self.before(i) } else { Vec::new() }).collect();
        let mut needed_by = vec![Vec::new(); n];
        for (i, all) in before.iter().enumerate() {
            all.iter().for_each(|to| needed_by[*to].push(i));
        }
        // Each as it is done with, and then back from the last one.
        let (mut done, mut seen) = (Vec::with_capacity(n), vec![false; n]);
        for start in 0..n {
            let mut way = if seen[start] { Vec::new() } else { vec![(start, 0)] };
            seen[start] = true;
            while let Some((at, next)) = way.last_mut() {
                match before[*at].get(*next) {
                    Some(to) => {
                        *next += 1;
                        if !std::mem::replace(&mut seen[*to], true) {
                            way.push((*to, 0));
                        }
                    }
                    None => {
                        done.push(*at);
                        way.pop();
                    }
                }
            }
        }
        let mut out = Vec::new();
        for start in done.into_iter().rev() {
            let (mut own, mut next) = (Vec::new(), vec![start]);
            while let Some(at) = next.pop() {
                if std::mem::replace(&mut seen[at], false) {
                    own.push(at);
                    next.extend(&needed_by[at]);
                }
            }
            if own.len() > 1 {
                own.sort_unstable();
                out.push(own);
            }
        }
        out.sort();
        out
    }

    /// How many services have to be there before each, one after the other. Two that need
    /// each other start together.
    fn after(&self) -> Vec<usize> {
        let n = self.nodes.len();
        let is_service = |i: usize| self.is_service(i);
        let before = |i: usize| self.before(i);
        let mut depth = vec![0usize; n];
        // 0 is not seen, 1 is on the way, 2 is done.
        let mut seen = vec![0u8; n];
        for start in (0..n).filter(|i| is_service(*i)) {
            if seen[start] != 0 {
                continue;
            }
            seen[start] = 1;
            let mut way = vec![(start, before(start))];
            while let Some((at, left)) = way.last_mut() {
                let at = *at;
                match left.pop() {
                    Some(to) if seen[to] == 0 => {
                        seen[to] = 1;
                        way.push((to, before(to)));
                    }
                    Some(to) if seen[to] == 2 => depth[at] = depth[at].max(depth[to] + 1),
                    Some(_) => {}
                    None => {
                        seen[at] = 2;
                        way.pop();
                        if let Some((above, _)) = way.last() {
                            depth[*above] = depth[*above].max(depth[at] + 1);
                        }
                    }
                }
            }
        }
        depth
    }

    /// The watts that each node gives on or uses, in a state. What has several supplies
    /// takes the same from each that works.
    pub fn loads(&self, upset: &Upset, state: &State) -> Vec<f32> {
        let n = self.nodes.len();
        let own = |i: usize| match self.nodes[i].kind {
            Kind::Gear { watts, .. } if state.up[i] => watts,
            _ => 0.,
        };
        let mut watts: Vec<f32> = (0..n).map(own).collect();
        let mut left = vec![0usize; n];
        for lead in self.leads.iter().filter(|l| l.power) {
            left[lead.from] += 1;
        }
        let mut next: Vec<usize> = (0..n).filter(|i| left[*i] == 0).collect();
        while let Some(at) = next.pop() {
            let live = |i: &&usize| !upset.pulled.contains(i) && state.on(self.leads[**i].from);
            let count = self.feeds[at].iter().filter(live).count();
            for i in &self.feeds[at] {
                let from = self.leads[*i].from;
                if live(&i) && state.up[at] {
                    watts[from] += watts[at] / count as f32;
                }
                left[from] -= 1;
                if left[from] == 0 {
                    next.push(from);
                }
            }
        }
        watts
    }

    /// The watts that hang on a node.
    pub fn load(&self, node: usize, upset: &Upset) -> f32 {
        self.loads(upset, &self.solve(upset)).get(node).copied().unwrap_or(0.)
    }

    /// How long a UPS lasts with what is on it, in minutes. `None` without anything to carry.
    pub fn minutes(&self, ups: usize, upset: &Upset) -> Option<f32> {
        self.minutes_of(ups, self.load(ups, upset))
    }

    /// How long a UPS lasts with a load.
    pub fn minutes_of(&self, ups: usize, load: f32) -> Option<f32> {
        let Some(Node { kind: Kind::Ups { watt_hours }, .. }) = self.nodes.get(ups) else { return None };
        (load > 0.).then(|| watt_hours / load * 60.)
    }

    /// Every UPS that lives on its battery.
    pub fn on_battery(&self, upset: &Upset, state: &State) -> Vec<usize> {
        let fed = |ups: usize| {
            self.feeds[ups].iter().any(|i| !upset.pulled.contains(i) && state.on(self.leads[*i].from))
        };
        (0..self.nodes.len())
            .filter(|i| matches!(self.nodes[*i].kind, Kind::Ups { .. }) && state.on(*i) && !fed(*i))
            .collect()
    }

    /// The same with something plugged in elsewhere, to see what that would change.
    pub fn moved(&self, device: usize, to: usize) -> Self {
        let mut net = self.clone();
        net.dark.retain(|n| *n != device);
        let is_cord = |l: &Lead| l.power && l.to == device;
        let now: Vec<usize> = (0..net.leads.len()).filter(|i| is_cord(&net.leads[*i])).collect();
        if device == to || now.iter().any(|i| net.leads[*i].from == to) {
            return net;
        }
        let in_wall = now.iter().copied().find(|i| net.leads[*i].from == 0);
        // As it is written down: of several cords only the one in the wall moves, and where
        // there is none it gets another.
        if now.len() == 1 || now.iter().any(|i| net.leads[*i].id.is_some()) {
            net.leads.retain(|l| !is_cord(l));
            net.cord(to, device, None, None);
        } else if let Some(wall) = in_wall {
            net.leads[wall].from = to;
        } else {
            net.cord(to, device, None, Some("tried".into()));
        }
        net.without_circles();
        net.lean();
        net.rest = net.solve(&Upset::default());
        net
    }
}

/// The ways to leave out so that nothing leads back to itself. `ways` are, for each node,
/// the number of each way out of it and where that goes.
fn back_ways(ways: &[Vec<(usize, usize)>]) -> HashSet<usize> {
    let mut gone = HashSet::new();
    let mut seen = vec![0u8; ways.len()];
    for start in 0..ways.len() {
        if seen[start] != 0 {
            continue;
        }
        seen[start] = 1;
        let mut path = vec![(start, 0usize)];
        while let Some((at, next)) = path.last_mut() {
            let Some((way, to)) = ways[*at].get(*next).copied() else {
                seen[*at] = 2;
                path.pop();
                continue;
            };
            *next += 1;
            match seen[to] {
                0 => {
                    seen[to] = 1;
                    path.push((to, 0));
                }
                1 => {
                    gone.insert(way);
                }
                _ => {}
            }
        }
    }
    gone
}

#[cfg(test)]
mod tests {
    use nexmap_model::{Device, Link, Need, Person as Somebody, PersonKind, Plug, Service as Made, Target};

    use super::*;

    /// Numbers that look like chance, and are the same each time.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, sides: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % sides.max(1) as u64) as usize
        }
    }

    fn jumble(dice: &mut Dice) -> Document {
        let mut doc = Document::new("Jumble");
        let layer = doc.layers.at(0).unwrap().id.clone();
        let kinds = [
            DeviceType::Server,
            DeviceType::Switch,
            DeviceType::Ups,
            DeviceType::Ups,
            DeviceType::Isp,
            DeviceType::AccessPoint,
            DeviceType::Laptop,
            DeviceType::Vm,
        ];
        for _ in 0..16 {
            let mut device = Device::new(kinds[dice.roll(kinds.len())].clone(), 0., 0., layer.clone());
            device.watts = Some(50.);
            if dice.roll(2) == 0 {
                device.look = Some("strip".into());
            }
            doc.devices.insert(device);
        }
        let ids: Vec<Id> = doc.devices.ids().cloned().collect();
        for _ in 0..14 {
            let (a, b) = (ids[dice.roll(16)].clone(), ids[dice.roll(16)].clone());
            doc.links.insert(Link::new(a.clone(), b, layer.clone()));
            doc.plugs.insert(Plug::new(a, Some(ids[dice.roll(16)].clone())));
        }
        let mut all: Vec<Target> = ids.iter().cloned().map(Target::device).collect();
        let services: Vec<Made> = (0..20).map(|n| Made::new(format!("S{n}"))).collect();
        all.extend(services.iter().map(|s| Target::service(s.id.clone())));
        all.push(Target::internet());
        let some = |dice: &mut Dice, most: usize| -> Vec<Target> {
            (0..dice.roll(most + 1)).map(|_| all[dice.roll(all.len())].clone()).collect()
        };
        let needs = |dice: &mut Dice| -> Vec<Need> {
            let mut out: Vec<Need> = (0..dice.roll(3)).map(|_| Need::new(some(dice, 3))).collect();
            out.iter_mut().for_each(|n| n.at_least = Some(1 + dice.roll(2) as u32));
            out
        };
        for service in services {
            let made = Made { runs_on: some(dice, 2), needs: needs(dice), ..service };
            doc.services.insert(made);
        }
        for _ in 0..4 {
            let devices = vec![ids[dice.roll(16)].clone()];
            doc.people.insert(Somebody {
                devices,
                needs: needs(dice),
                ..Somebody::new("P", PersonKind::Person)
            });
        }
        doc
    }

    /// Looks at everything again after each step, which is slow and plain.
    fn solve_plainly(net: &Net, upset: &Upset) -> State {
        let mut state = State::rest(net.nodes.len());
        for step in 1.. {
            let reach = net.reach(&state, upset);
            let failing: Vec<_> = (0..net.nodes.len())
                .filter(|n| state.up[*n])
                .filter_map(|n| Some((n, net.stands(n, &state, upset, &reach).err()?)))
                .collect();
            if failing.is_empty() {
                break;
            }
            for (node, because) in failing {
                (state.up[node], state.step[node], state.because[node]) = (false, step, because);
            }
        }
        state
    }

    #[test]
    fn looking_only_where_something_changed_misses_nothing() {
        let mut dice = Dice(0x2545_f491_4f6c_dd1d);
        for round in 0..400 {
            let net = Net::new(&jumble(&mut dice));
            let rest = net.solve(&Upset::default());
            assert!(rest.up.iter().all(|up| *up), "round {round}: something is down at rest");
            for _ in 0..6 {
                let mut upset = Upset::default();
                for _ in 0..=dice.roll(3) {
                    upset.broken.insert(dice.roll(net.nodes.len()));
                    upset.pulled.insert(dice.roll(net.leads.len()));
                    upset.empty.insert(dice.roll(net.nodes.len()));
                }
                assert_eq!(net.solve(&upset), solve_plainly(&net, &upset), "round {round}");
            }
            let outcome = crate::what_if::what_if(&net, &Upset { broken: [0].into(), ..Upset::default() });
            assert_eq!(outcome.fates.len(), net.nodes.len());
        }
    }
}
