//! What hangs on what, and what stops when something fails, read from the design: its gear
//! and how that is plugged in and cabled, its services and what they need, and its people.
//!
//! What the design does not say is never taken for a fault, and never for certain either: see
//! [`World`]. A need that is met by nothing that is drawn, even while everything works, is listed
//! in [`Net::unclear`].

use std::collections::{BTreeSet, HashMap, HashSet};

use nexmap_art::Look;
use nexmap_engine::{health::is_at_provider, topology::carries_power};
use nexmap_model::{Device, DeviceType, Document, Id, Lifecycle};
use nexmap_rack::{
    gear::{Feed, is_pdu, needs_power_cord},
    power::strip_rating,
};

use crate::{lasts::Lasts, services::look_of_kind};

mod busy;
mod reach;
mod read;
mod solve;

pub(crate) use read::in_outlets;

pub(crate) use reach::Fallen;
pub use reach::Granted;
use solve::Calm;
pub use solve::{Doubt, Load, Root, State, World};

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
        /// What its battery holds, where that is written down.
        watt_hours: Option<f32>,
    },
    Gear {
        /// What it draws, where that is written down.
        watts: Option<f32>,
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
}

/// Whether something is there yet, or still.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    InUse,
    Planned,
    /// Out of use for good. It neither runs nor helps.
    Out,
}

impl From<Option<&Lifecycle>> for Status {
    fn from(status: Option<&Lifecycle>) -> Self {
        match status {
            Some(Lifecycle::Planned) => Self::Planned,
            Some(Lifecycle::Decommissioned) => Self::Out,
            _ => Self::InUse,
        }
    }
}

/// How much of a design is only planned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Planned {
    #[default]
    None,
    /// So many devices, beside others that are in use. Nothing in use counts on them.
    Some(usize),
    /// All that is ours. Then everything is answered as it will be, and counts as there.
    All,
}

/// Something in a rack that nothing could happen to, such as a shelf or a drawer, or a patch panel.
fn cannot_stop(device: &Device) -> bool {
    device.device_type == DeviceType::PatchPanel
        || device.device_type.is_wall_outlet()
        || device.rack_id.is_some()
            && device.device_type != DeviceType::Ups
            && !is_pdu(device)
            && !needs_power_cord(device)
}

/// What to say beside the numbers of Health where a design is planned in part. Health looks at all
/// that is drawn, whether it is there yet or not.
pub fn planned_in_health(document: &Document) -> Option<String> {
    let is_ours =
        |d: &&Device| d.device_type != DeviceType::Isp && !is_at_provider(&d.device_type) && !cannot_stop(d);
    let of = |status| {
        document.devices.iter().filter(is_ours).filter(move |d| Status::from(d.status.as_ref()) == status)
    };
    // Where nothing is in use yet, Lifelines counts all of it as well.
    of(Status::InUse).next()?;
    let linked: HashSet<&Id> = document
        .links
        .iter()
        .filter(|l| !carries_power(l))
        .flat_map(|l| [&l.source_id, &l.target_id])
        // By its cord it hangs on a UPS, which counts it too.
        .chain(
            document
                .plugs
                .iter()
                .filter(|p| p.into_id.is_some())
                .flat_map(|p| std::iter::once(&p.device_id).chain(p.into_id.as_ref())),
        )
        .chain(document.rack_cables.iter().flat_map(|c| [&c.a_end.device_id, &c.b_end.device_id]))
        .collect();
    match of(Status::Planned).filter(|d| linked.contains(&d.id)).count() {
        0 => None,
        1 => {
            Some("One planned device counts here as well. Lifelines leaves it out until it is in use.".into())
        }
        n => Some(format!(
            "{n} planned devices count here as well. Lifelines leaves them out until they are in use."
        )),
    }
}

/// Why something in a rack has no power, though a strip there gives some.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum NoPower {
    /// These would give it, and are only planned or out of use.
    Absent(Vec<usize>),
    /// Every outlet that is there for it is taken: on one feed, where the other has some left.
    Full(Option<Feed>),
    /// No strip that is in use gives this feed.
    NoStrip(Feed),
    /// It lives on the power of its network cable, and this, where that goes, gives none.
    NoPoe(usize),
}

impl Planned {
    /// What to say of it, once.
    pub fn words(self) -> Option<String> {
        match self {
            Self::None => None,
            Self::Some(1) => Some("One planned device is not counted.".into()),
            Self::Some(n) => Some(format!("{n} planned devices are not counted.")),
            Self::All => Some(
                "No device here is in use yet. This is how it will be once all that is planned is built."
                    .into(),
            ),
        }
    }
}

#[derive(Clone, Debug)]
struct Want {
    any: Vec<Goal>,
    least: usize,
    /// It goes on without.
    optional: bool,
}

/// Everything, and what it hangs on.
#[derive(Clone, Debug, Default)]
pub struct Net {
    pub nodes: Vec<Node>,
    pub leads: Vec<Lead>,
    /// Gear that the racks say has no power now, as it found no outlet.
    pub dark: Vec<usize>,
    /// Why each of them has none, as far as that can be said.
    pub(crate) no_power: HashMap<usize, NoPower>,
    /// Whether a rack has gear that needs power, and nothing that it could come from.
    pub has_open_racks: bool,
    /// How things are before anything happens. What is dark is off, with all that needs it, and it
    /// is never said to stop: it has.
    pub rest: State,
    pub services: Vec<Service>,
    pub people: Vec<Person>,
    /// Who needs something that they do not reach even now, as far as the design says, by
    /// their node and the need.
    pub unclear: Vec<(usize, Id)>,
    /// By node.
    pub status: Vec<Status>,
    has_planned: bool,
    /// How much of the design is only planned.
    pub planned: Planned,
    /// How many devices are out of use, and are not counted either.
    pub out: usize,
    by_device: HashMap<Id, usize>,
    by_service: HashMap<Id, usize>,
    /// By node: what it runs on, or the devices somebody is at. Any that works will do.
    hosts: Vec<Vec<usize>>,
    /// It can also run on the internet, which is so far down among its hosts.
    outside: Vec<Option<usize>>,
    /// Every place that a service can be at, the usual one first.
    first: Vec<Vec<Root>>,
    /// What people open a service through.
    through: Vec<Option<usize>>,
    wants: Vec<Vec<Want>>,
    /// How many of its supplies each node needs.
    supplies: Vec<usize>,
    /// The service that a device of the diagram is.
    twin: HashMap<usize, usize>,
    lines: Vec<usize>,
    /// The ways out of the network, as Health has them.
    exits: Vec<usize>,
    /// Those that have a way to the internet of their own beside the line, and nobody has drawn it.
    own_ways: Vec<usize>,
    /// The leads that are a VPN.
    tunnels: HashSet<usize>,
    /// Services and people, each after what it runs on.
    order: Vec<usize>,
    /// Power leads by the node they feed.
    feeds: Vec<Vec<usize>>,
    /// The same leads by the node that gives the power.
    gives: Vec<Vec<usize>>,
    /// By node, the leads that join it to others over the network.
    wires: Vec<Vec<usize>>,
    /// Devices in use that are counted as those of the design.
    ours: Vec<usize>,
    /// What gives power to anything.
    givers: Vec<usize>,
    /// What needs something, or has more than one supply.
    spare: Vec<usize>,
    /// By node, the nodes to look at again when it stops.
    leaning: Vec<Vec<usize>>,
    /// Links that are drawn while the racks have both ends cabled to something else, and the
    /// leads that these are.
    only_drawn: HashSet<Id>,
    doubtful: HashSet<usize>,
    /// For a cable in the racks, the links of the diagram that it is.
    drawn_as: HashMap<Id, Vec<Id>>,
    /// The watts that a UPS or a strip can carry, where that is written down.
    rated: Vec<(usize, f32)>,
    /// How everything is before anything happens, in each world.
    calm: Vec<Calm>,
    is_settled: bool,
    /// Something is not written down that an answer could hang on.
    pub(crate) is_open: bool,
}

/// What is wrong at the moment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Upset {
    pub broken: HashSet<usize>,
    pub pulled: HashSet<usize>,
    /// Batteries that have run out.
    pub empty: HashSet<usize>,
    /// What gave out because too much was on it.
    pub tripped: HashSet<usize>,
    /// The internet itself is gone, and not only a line to it.
    pub no_internet: bool,
    pub world: World,
}

impl Upset {
    pub fn is_calm(&self) -> bool {
        self.broken.is_empty() && self.pulled.is_empty()
    }
}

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
        net.status.push(Status::InUse);
        // Some draw the internet as a cloud, and nothing else.
        let has_line = document.devices.iter().any(|d| d.device_type == DeviceType::Isp);
        for device in document.devices.iter() {
            let kind = match device.device_type {
                DeviceType::Isp => Kind::Line,
                DeviceType::Cloud if !has_line => Kind::Line,
                _ if is_pdu(device) => Kind::Strip,
                _ if cannot_stop(device) => continue,
                DeviceType::Ups => {
                    let held = device.battery_wh.filter(|wh| *wh > 0.);
                    Kind::Ups { watt_hours: held.map(|wh| wh.min(1e9) as f32) }
                }
                _ => Kind::Gear {
                    watts: device.watts.map(|w| w.clamp(0., 1e6) as f32),
                    own_battery: has_no_plug(&device.device_type),
                },
            };
            let rated = match kind {
                Kind::Strip => strip_rating(device),
                Kind::Ups { .. } => device.rated_watts.filter(|w| *w > 0.),
                _ => None,
            };
            net.rated.extend(rated.map(|w| (net.nodes.len(), w as f32)));
            net.status.push(device.status.as_ref().into());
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
            net.status.push(service.status.as_ref().into());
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
            net.status.push(Status::InUse);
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
        net.settle_planned();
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
        net.find_doubtful();
        net.find_exits(document);
        net.find_own_ways(document);
        net.running(document);
        net.lean();
        net.settle();
        net.find_open();
        net.find_unclear(document);
        net.busy(document);
        net
    }

    /// The one place that says which devices count as there. What is planned keeps nothing going
    /// that is in use. Where nothing of ours is in use yet, the whole design is a plan, and all of it
    /// counts. The provider and its line are none of ours, and without any device it goes by the
    /// services.
    fn settle_planned(&mut self) {
        let is_ours = |n: &usize| {
            let node = &self.nodes[*n];
            node.device.is_some()
                && node.kind != Kind::Line
                && !node.sort.as_ref().is_some_and(is_at_provider)
        };
        let count = |all: &[usize], status| all.iter().filter(|n| self.status[**n] == status).count();
        let mut own: Vec<usize> = (0..self.nodes.len()).filter(is_ours).collect();
        let planned = count(&own, Status::Planned);
        let out = count(&own, Status::Out);
        if own.is_empty() {
            own = self.services.iter().map(|s| s.node).collect();
        }
        if count(&own, Status::Planned) > 0 && count(&own, Status::InUse) == 0 {
            self.planned = Planned::All;
            self.status.iter_mut().filter(|s| **s == Status::Planned).for_each(|s| *s = Status::InUse);
        } else if planned > 0 {
            self.planned = Planned::Some(planned);
        }
        self.out = out;
        self.has_planned = self.status.contains(&Status::Planned);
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
        self.gives = vec![Vec::new(); count];
        self.leaning = vec![Vec::new(); count];
        self.wires = vec![Vec::new(); count];
        for (i, lead) in self.leads.iter().enumerate().filter(|(_, l)| !l.power) {
            self.wires[lead.from].push(i);
            self.wires[lead.to].push(i);
        }
        for (i, lead) in self.leads.iter().enumerate().filter(|(_, l)| l.power) {
            self.feeds[lead.to].push(i);
            self.gives[lead.from].push(i);
            self.leaning[lead.from].push(lead.to);
        }
        for own in 0..count {
            for host in &self.hosts[own] {
                self.leaning[*host].push(own);
            }
            for goal in self.wants[own].iter().flat_map(|w| &w.any) {
                if let Goal::Device(n) | Goal::Service(n) = goal {
                    self.leaning[*n].push(own);
                    if let Some(door) = self.through[*n] {
                        self.leaning[door].push(own);
                    }
                }
            }
        }
        for (device, own) in &self.twin {
            self.leaning[*own].push(*device);
        }
        self.ours = (0..count).filter(|n| self.is_ours(*n)).collect();
        self.givers = (0..count).filter(|n| !self.gives[*n].is_empty()).collect();
        let is_spare = |n: &usize| !self.wants[*n].is_empty() || self.feeds[*n].len() > 1;
        self.spare = (0..count).filter(is_spare).collect();
    }

    /// The order in which things come back: power, the lines, the network from the line on, the
    /// machines, the services and the people, and none of them before what it needs. Those with
    /// the same number come back together.
    pub fn depth(&self) -> Vec<usize> {
        self.depth_among(|_| true)
    }

    /// The same where only some have stopped. A service that goes on is there already, so nothing waits
    /// for it, and a circle that leads through it is none.
    pub fn depth_among(&self, stopped: impl Fn(usize) -> bool) -> Vec<usize> {
        let n = self.nodes.len();
        let turns = self.turns();
        // Those that need each other start together: the first of them waits for what any of them needs,
        // and stands for all.
        let mut lead: Vec<usize> = (0..n).collect();
        for own in self.circles_among(&stopped) {
            own.iter().for_each(|node| lead[*node] = own[0]);
        }
        let mut waits: Vec<Vec<usize>> = vec![Vec::new(); n];
        for own in 0..n {
            let all = self.before(own).into_iter().filter(|to| !self.is_service(*to) || stopped(*to));
            waits[lead[own]].extend(all.map(|to| lead[to]).filter(|to| *to != lead[own]));
        }
        for all in &mut waits {
            all.sort_unstable();
            all.dedup();
        }
        let mut left: Vec<usize> = waits.iter().map(Vec::len).collect();
        let mut opens: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (own, all) in waits.iter().enumerate() {
            all.iter().for_each(|to| opens[*to].push(own));
        }
        let mut next: BTreeSet<((u8, usize), usize)> =
            (0..n).filter(|i| left[*i] == 0 && lead[*i] == *i).map(|i| (turns[i], i)).collect();
        let mut depth = vec![0usize; n];
        // Each turn begins behind all that came before its first.
        let mut begins: HashMap<(u8, usize), usize> = HashMap::new();
        let mut level = 0;
        while let Some((turn, at)) = next.pop_first() {
            let begin = *begins.entry(turn).or_insert(level);
            depth[at] = waits[at].iter().map(|to| depth[*to] + 1).fold(begin, usize::max);
            level = level.max(depth[at] + 1);
            for own in &opens[at] {
                left[*own] -= 1;
                if left[*own] == 0 {
                    next.insert((turns[*own], *own));
                }
            }
        }
        // What is left goes round in a way that nobody can start.
        (0..n).filter(|i| left[*i] > 0).for_each(|i| depth[i] = level);
        (0..n).map(|i| depth[lead[i]]).collect()
    }

    /// Where each node comes, as long as nothing it needs says otherwise.
    fn turns(&self) -> Vec<(u8, usize)> {
        let n = self.nodes.len();
        // How far everything is from a line, or from what the most is joined to where none is drawn.
        let mut beside: Vec<Vec<usize>> = vec![Vec::new(); n];
        for lead in self.leads.iter().filter(|l| !l.power) {
            beside[lead.from].push(lead.to);
            beside[lead.to].push(lead.from);
        }
        let mut far = vec![usize::MAX; n];
        let mut from: Vec<usize> = self.lines.clone();
        if from.is_empty() {
            from.extend((1..n).max_by_key(|i| (beside[*i].len(), usize::MAX - i)));
        }
        from.iter().for_each(|i| far[*i] = 0);
        let mut at = 0;
        while let Some(own) = from.get(at).copied() {
            at += 1;
            for to in &beside[own] {
                if far[*to] == usize::MAX {
                    far[*to] = far[own] + 1;
                    from.push(*to);
                }
            }
        }
        let mut needed = vec![false; n];
        for goal in self.wants.iter().flatten().flat_map(|w| &w.any) {
            if let Goal::Device(to) = goal {
                needed[*to] = true;
            }
        }
        let carries: HashSet<usize> = self.hosts.iter().flatten().copied().collect();
        (0..n)
            .map(|i| match &self.nodes[i].kind {
                Kind::Mains => (0, 0),
                Kind::Ups { .. } | Kind::Strip => (1, 0),
                Kind::Line => (2, 0),
                Kind::Gear { .. } if self.passes_on(i) => (3, far[i]),
                // Storage and the like, before the machines that use it.
                Kind::Gear { .. } => (4, usize::from(!needed[i])),
                // What others run on, such as a virtual machine, before what only does its work.
                Kind::Service(_) => (5, usize::from(!carries.contains(&i))),
                Kind::Person(_) => (6, 0),
            })
            .collect()
    }

    fn is_service(&self, node: usize) -> bool {
        matches!(self.nodes[node].kind, Kind::Service(_))
    }

    /// What has to be there before this one: its power, what it runs on, and all that it needs,
    /// whether or not anybody has drawn how that is reached.
    pub fn before(&self, node: usize) -> Vec<usize> {
        let mut out: Vec<usize> = self.feeds[node].iter().map(|i| self.leads[*i].from).collect();
        out.extend(self.twin.get(&node));
        out.extend(&self.hosts[node]);
        for goal in self.wants[node].iter().filter(|w| !w.optional).flat_map(|w| &w.any) {
            match goal {
                Goal::Device(n) | Goal::Service(n) => out.push(*n),
                Goal::Outside => out.extend(&self.lines),
            }
        }
        out
    }

    /// Services that need each other, all round, so that none of them can be the first.
    pub fn circles(&self) -> Vec<Vec<usize>> {
        self.circles_among(|_| true)
    }

    /// The same among some of them only, such as those that have stopped: what goes on is there
    /// already, and nobody waits for it.
    pub fn circles_among(&self, is_one: impl Fn(usize) -> bool) -> Vec<Vec<usize>> {
        let n = self.nodes.len();
        let is_one = |i: usize| self.is_service(i) && is_one(i);
        let before = |i: usize| -> Vec<usize> {
            if is_one(i) { self.before(i).into_iter().filter(|to| is_one(*to)).collect() } else { Vec::new() }
        };
        let before: Vec<Vec<usize>> = (0..n).map(before).collect();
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

    /// The watts that hang on a node.
    pub fn load(&self, node: usize, upset: &Upset) -> Load {
        self.loads(upset, &self.solve(upset)).get(node).copied().unwrap_or_default()
    }

    /// How long a UPS lasts with a load. `None` where nothing is on it.
    pub fn minutes_of(&self, ups: usize, load: Load) -> Option<Lasts> {
        let Some(Node { kind: Kind::Ups { watt_hours }, .. }) = self.nodes.get(ups) else { return None };
        if load.is_none() {
            return None;
        }
        let known = watt_hours.filter(|_| load.watts > 0.).map(|held| held / load.watts * 60.);
        Some(match known {
            Some(minutes) if !load.open => Lasts::For(minutes),
            Some(minutes) => Lasts::AtMost(minutes),
            None => Lasts::Unknown { battery: watt_hours.is_none() },
        })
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
        net.find_doubtful();
        net.lean();
        net.settle();
        net.find_open();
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
            device.status = (dice.roll(8) == 0).then_some(Lifecycle::Planned);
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
            let through_id = (dice.roll(4) == 0).then(|| all[16 + dice.roll(20)].id.clone()).flatten();
            let made = Made { runs_on: some(dice, 2), needs: needs(dice), through_id, ..service };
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

    #[test]
    fn looking_only_where_something_changed_misses_nothing() {
        let mut dice = Dice(0x2545_f491_4f6c_dd1d);
        for round in 0..400 {
            let net = Net::new(&jumble(&mut dice));
            for turn in 0..12 {
                let mut upset = Upset::default();
                for _ in 0..=dice.roll(3) {
                    upset.broken.insert(dice.roll(net.nodes.len()));
                    if turn % 2 == 0 {
                        upset.pulled.insert(dice.roll(net.leads.len()));
                        upset.empty.insert(dice.roll(net.nodes.len()));
                    }
                }
                upset.world = World::new(dice.roll(2) == 0, false, dice.roll(2) == 0);
                assert_eq!(net.solve_in(&upset), net.step_by_step(&upset), "round {round}");
            }
            let outcome = crate::what_if::what_if(&net, &Upset { broken: [0].into(), ..Upset::default() });
            assert_eq!(outcome.fates.len(), net.nodes.len());
        }
    }
}
