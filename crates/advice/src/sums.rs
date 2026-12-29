//! What every single failure costs today, and what it would cost with a change.
//!
//! Two sums are kept apart. The quick one goes through the network once and knows what each
//! device and link cuts off: it is the search behind single points of failure. It is what
//! puts hundreds of changes in order. The slow one, [`Sums::prove`], makes a change on a copy
//! and asks the stress test and the test of a feed. Only what it says is ever told.

use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap, HashSet},
    rc::Rc,
};

use nexmap_engine::{
    LengthUnit,
    fit::Answer,
    graph::Edge,
    health::{Loss, Losses, exits, is_outside, losses},
    rules::{Violation, evaluate, newly_broken},
    topology::display_name,
};
use nexmap_model::{Device, DeviceType, Document, Id, Link, PortRef};
use nexmap_plan::{
    blast::{StressTest, Target},
    sites::{Level, split},
};
use nexmap_rack::{
    Feed, Fleet,
    cabling::used_ports,
    joining::link_ports,
    power::{DarkReason, FeedFailure, RackPower, leads},
};

use crate::{Change, Line, Tried, Trouble, network::LEAST_KEPT, words};

/// What a device counts for when it is lost, for the order of the list and nothing else.
/// The guide has this table too.
pub const WEIGHTS: [(usize, &str); 4] = [
    (4, "Servers, storage, phone systems and recorders"),
    (2, "Network gear, such as switches, firewalls and Wi-Fi"),
    (1, "Everything else, such as computers, printers and cameras"),
    (0, "Panels, power strips and other gear that no traffic ends at"),
];

/// How much a device of this type counts for: see [`WEIGHTS`].
pub fn weight(kind: &DeviceType) -> usize {
    use DeviceType::*;
    match kind {
        Server | Storage | Nas | Vm | Kubernetes | ManagedDb | ObjectStorage | PhoneSystem
        | VideoRecorder | MailServer | Repository | Identity | Dns => 4,
        Router | Switch | Firewall | AccessPoint | WirelessController | LoadBalancer | SdwanEdge
        | CellularRouter | VpnGateway | NatGateway | IntrusionDetection | WebFirewall | AccessControl
        | Proxy | Modem | Ont | Olt | Dslam | BaseStation | MicrowaveLink | SatelliteTerminal => 2,
        Rack | PatchPanel | Ups | MediaConverter | PoeInjector | NetworkTap | KvmSwitch | OpticalMux => 0,
        _ => 1,
    }
}

/// What a way out of the network is called.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Out {
    Internet,
    /// A carrier's cloud, or the edge of what is drawn.
    Edge,
    /// Nothing is drawn, so what counts is staying with the rest.
    Nowhere,
}

/// What is lost when a feed fails: gear without power, and what is cut off by that.
#[derive(Clone, Debug, Default)]
pub(crate) struct FeedLoss {
    pub dark: BTreeSet<Id>,
    pub cut: BTreeSet<Id>,
}

impl FeedLoss {
    pub fn all(&self) -> HashSet<Id> {
        self.dark.iter().chain(&self.cut).cloned().collect()
    }
}

/// What a change to the power is good for, in the order of what counts: see [`Sums::gain`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Gain {
    /// How much less is lost, by weight, over both feeds.
    pub worth: usize,
    /// What stays on, by weight and by number.
    pub stays_on: (usize, usize),
    /// The feed whose failure costs that much less.
    pub feed: Feed,
}

/// The power of one rack.
pub(crate) struct Powered {
    pub rack: Id,
    pub power: RackPower,
    /// What is dark when feed A fails, and when feed B does.
    pub dark: [HashSet<Id>; 2],
}

pub(crate) struct Sums<'a> {
    pub document: &'a Document,
    pub devices: Vec<&'a Device>,
    index: HashMap<&'a str, usize>,
    weights: Vec<usize>,
    pub links: Vec<&'a Link>,
    /// Who is joined to whom, with the links of a port channel as one.
    pub edges: Vec<Vec<Edge>>,
    pub stress: StressTest,
    pub base: Losses,
    /// By link, for looking up.
    by_link: Vec<Loss>,
    total: usize,
    pub out: Out,
    pub racks: Vec<Powered>,
    pub feeds: [FeedLoss; 2],
    /// Gear that has no power even with both feeds there.
    pub unpowered: HashSet<Id>,
    /// Ports with a link or a cable in.
    pub used: HashSet<PortRef>,
    /// Which site each device is at, where that is known.
    pub sites: HashMap<Id, usize>,
    broken: Vec<Violation>,
    proven: RefCell<HashMap<String, Option<Line>>>,
    known: RefCell<HashMap<Trouble, Rc<HashSet<Id>>>>,
}

/// What is dark in a rack when each feed fails. What has no power even now is not lost by it.
pub(crate) fn dark(power: &RackPower) -> [HashSet<Id>; 2] {
    Feed::BOTH.map(|feed| {
        let failure = FeedFailure::new(feed, [power]);
        failure.dark.into_iter().filter(|(_, why)| *why != DarkReason::Unpowered).map(|(id, _)| id).collect()
    })
}

/// What has no power in a rack even now, with both feeds there.
pub(crate) fn unpowered(power: &RackPower) -> HashSet<Id> {
    let dark = FeedFailure::new(Feed::A, [power]).dark.into_iter();
    dark.filter(|(_, why)| *why == DarkReason::Unpowered).map(|(id, _)| id).collect()
}

/// The power of every rack in a design.
fn powered(document: &Document) -> Vec<Powered> {
    let (fleet, leads) = (Fleet::new(document), leads(document));
    let of = |rack: &&nexmap_model::Rack| {
        let power = RackPower::with_leads(rack, fleet.gear_in(rack.id.as_str()), &leads);
        Powered { rack: rack.id.clone(), dark: dark(&power), power }
    };
    fleet.racks().iter().map(of).collect()
}

/// Everything that is dark in the racks when each feed fails, also what has no power today.
pub(crate) fn dark_in(document: &Document) -> [HashSet<Id>; 2] {
    let mut all: [HashSet<Id>; 2] = Default::default();
    for rack in powered(document) {
        let none = unpowered(&rack.power);
        for (all, own) in all.iter_mut().zip(rack.dark) {
            all.extend(own.into_iter().chain(none.iter().cloned()));
        }
    }
    all
}

/// What goes dark when a feed fails, and what a stress test of just that cuts off. What hangs on
/// gear that has no power today is cut off already, and stays so: it is no loss to come when that
/// gear gets power that can fail.
fn feed_losses<'p>(
    stress: &StressTest,
    none: &HashSet<Id>,
    dark: impl Fn(usize) -> Vec<&'p HashSet<Id>>,
) -> [FeedLoss; 2] {
    [0, 1].map(|feed| {
        let dark: BTreeSet<Id> = dark(feed).into_iter().flatten().cloned().collect();
        let off: BTreeSet<&Id> = dark.iter().chain(none).collect();
        let cut = match off.is_empty() {
            true => BTreeSet::new(),
            false => stress.fail(off, &Target::AnyExit).isolated.into_iter().collect(),
        };
        FeedLoss { dark, cut }
    })
}

impl<'a> Sums<'a> {
    pub fn new(document: &'a Document) -> Self {
        let devices: Vec<&Device> = document.devices.iter().collect();
        let links: Vec<&Link> = document.links.iter().collect();
        let index: HashMap<&str, usize> =
            devices.iter().enumerate().map(|(i, d)| (d.id.as_str(), i)).collect();
        let weights: Vec<usize> = devices.iter().map(|d| weight(&d.device_type)).collect();
        let edges = joined(&links, &index);
        let base = losses(&devices, edges.clone(), &weights);
        let mut by_link = vec![Loss::default(); links.len()];
        base.links.iter().for_each(|(link, loss)| by_link[*link] = *loss);
        let stress = StressTest::new(document);
        let racks = powered(document);
        let none: HashSet<Id> = racks.iter().flat_map(|r| unpowered(&r.power)).collect();
        let feeds = feed_losses(&stress, &none, |feed| racks.iter().map(|r| &r.dark[feed]).collect());
        let ways = exits(&devices, &edges);
        let internet = |i: &usize| {
            use DeviceType::*;
            matches!(devices[*i].device_type, Isp | Modem | Ont | SatelliteTerminal | InternetGateway)
        };
        let out = match ways.iter().any(internet) {
            _ if ways.is_empty() => Out::Nowhere,
            true => Out::Internet,
            false => Out::Edge,
        };
        let mut used = used_ports(document);
        for (a, b) in links.iter().filter_map(|l| link_ports(document, l)) {
            used.extend([a, b]);
        }
        let split = split(document, Level::Site);
        let sites = split.groups.iter().enumerate().filter(|(_, g)| g.has_place());
        let sites = sites.flat_map(|(i, g)| g.devices.iter().map(move |id| (id.clone(), i))).collect();
        Self {
            total: total(&base),
            document,
            devices,
            index,
            weights,
            links,
            edges,
            stress,
            base,
            by_link,
            out,
            unpowered: none,
            racks,
            feeds,
            used,
            sites,
            broken: evaluate(document),
            proven: RefCell::default(),
            known: RefCell::default(),
        }
    }

    pub fn at(&self, id: &Id) -> Option<usize> {
        self.index.get(id.as_str()).copied()
    }

    pub fn name(&self, id: &Id) -> &'a str {
        self.document.devices.get(id.as_str()).map_or("a device", display_name)
    }

    pub fn weigh<'i>(&self, ids: impl IntoIterator<Item = &'i Id>) -> usize {
        ids.into_iter().filter_map(|id| self.at(id)).map(|i| self.weights[i]).sum()
    }

    /// The devices that have a link. The others are not part of a network yet.
    pub fn joined(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.devices.len()).filter(|&i| !self.edges[i].is_empty())
    }

    /// How much less is lost, over every single failure, with links added between these
    /// devices, and a second one of `twin` that is joined to them if there is one. `None` when
    /// some failure would cost more than it does now.
    pub fn worth(&self, links: &[(usize, usize)], twin: Option<(usize, &[usize])>) -> Option<usize> {
        let (mut devices, mut weights) = (self.devices.clone(), self.weights.clone());
        let mut edges = self.edges.clone();
        let mut next = self.links.len();
        let mut join = |edges: &mut Vec<Vec<Edge>>, a: usize, b: usize| {
            edges[a].push(Edge { to: b, link: next });
            edges[b].push(Edge { to: a, link: next });
            next += 1;
        };
        links.iter().for_each(|&(a, b)| join(&mut edges, a, b));
        if let Some((like, neighbours)) = twin {
            let new = devices.len();
            devices.push(self.devices[like]);
            // It is there for the others, and is no loss of its own.
            weights.push(0);
            edges.push(Vec::new());
            neighbours.iter().for_each(|&to| join(&mut edges, new, to));
        }
        let after = losses(&devices, edges, &weights);
        let new = usize::from(twin.is_some());
        let more = |now: &Loss, then: &Loss| then.weight > now.weight || then.devices > now.devices + new;
        let worse = self.base.devices.iter().zip(&after.devices).any(|(now, then)| more(now, then))
            || after
                .links
                .iter()
                .any(|(link, then)| self.by_link.get(*link).is_some_and(|now| more(now, then)));
        (!worse).then(|| self.total.saturating_sub(total(&after)))
    }

    /// The same for a link that only the device at one end gains by, such as a server with two
    /// network cards. The stress test lets traffic through whatever is drawn. A server does not
    /// pass it on for others, so nothing is counted for them.
    pub fn own_worth(&self, one: usize, to: usize, hops: &[usize]) -> usize {
        let behind = self.weights[one] + self.base.devices[one].weight;
        let mut worth = 0;
        let mut at = one;
        // What parts it from the way out is on every way there, so on the shortest too.
        while let Some(edge) = self.edges[at].iter().filter(|e| hops[e.to] < hops[at]).min_by_key(|e| e.to) {
            let holds = |cut: Rc<HashSet<Id>>| {
                cut.contains(&self.devices[one].id) && !cut.contains(&self.devices[to].id)
            };
            if self.by_link[edge.link].devices > 0 {
                let ids = self.cable(edge.link);
                worth += usize::from(holds(self.lost(&Trouble::Links(ids)))) * behind;
            }
            if edge.to != to && self.base.devices[edge.to].devices > 0 {
                let id = self.devices[edge.to].id.clone();
                worth += usize::from(holds(self.lost(&Trouble::Device(id)))) * behind;
            }
            at = edge.to;
        }
        worth
    }

    /// What a cable between two ports has to be, where a plain one does not do.
    pub fn goes_between(&self, a: &PortRef, b: &PortRef) -> Option<String> {
        match nexmap_engine::fit::answer_ports(self.document, a, b) {
            Answer::Between(between) => between.ways.into_iter().next().map(|way| way.title),
            _ => None,
        }
    }

    /// A link, with the others of its port channel.
    pub fn cable(&self, link: usize) -> Vec<Id> {
        let own = self.links[link];
        let name = channel(own);
        let same = |l: &&&Link| {
            l.id == own.id
                || name.is_some()
                    && channel(l) == name
                    && l.touches(&own.source_id)
                    && l.touches(&own.target_id)
        };
        self.links.iter().filter(same).map(|l| l.id.clone()).collect()
    }

    /// What the two feeds cost when one rack is like this.
    pub fn feeds_with(&self, rack: usize, power: &RackPower) -> [FeedLoss; 2] {
        let dark = dark(power);
        let others = self.racks.iter().enumerate().filter(|(i, _)| *i != rack);
        let mut none: HashSet<Id> = others.flat_map(|(_, r)| unpowered(&r.power)).collect();
        none.extend(unpowered(power));
        feed_losses(&self.stress, &none, |feed| {
            let racks = self.racks.iter().enumerate();
            racks.map(|(i, r)| if i == rack { &dark[feed] } else { &r.dark[feed] }).collect()
        })
    }

    /// What is cut off today, because something it hangs on has no power.
    pub fn cut_today(&self) -> HashSet<Id> {
        if self.unpowered.is_empty() {
            return HashSet::new();
        }
        self.stress.fail(&self.unpowered, &Target::AnyExit).isolated
    }

    /// What is better with the feeds like this. Gear that stays on counts by itself: it may
    /// still have no way out, because what it hangs on went dark. `None` when nothing is, or
    /// something goes dark or is lost that is not today.
    pub fn gain(&self, then: &[FeedLoss; 2]) -> Option<Gain> {
        self.change(then).filter(|gain| gain.stays_on.1 > 0)
    }

    /// What changes with the feeds like this, also when it is nothing. `None` when something goes
    /// dark or is lost that is not today.
    pub fn change(&self, then: &[FeedLoss; 2]) -> Option<Gain> {
        if !self.feeds_hold(then) {
            return None;
        }
        let of = |feed: Feed| {
            let (now, then) = (&self.feeds[feed as usize], &then[feed as usize]);
            let worth = self.weigh(&now.all()).saturating_sub(self.weigh(&then.all()));
            let on = now.dark.difference(&then.dark);
            (worth, (self.weigh(on.clone()), on.count()))
        };
        let [a, b] = Feed::BOTH.map(of);
        Some(Gain {
            worth: a.0 + b.0,
            stays_on: (a.1.0 + b.1.0, a.1.1 + b.1.1),
            feed: if b > a { Feed::B } else { Feed::A },
        })
    }

    /// Whether nothing goes dark, and nothing is lost, that is not today when that feed fails.
    /// Gear without any power today is no worse off when it has some and that can fail.
    fn feeds_hold(&self, then: &[FeedLoss; 2]) -> bool {
        let there = |id: &&Id| self.at(id).is_some() && !self.unpowered.contains(*id);
        self.feeds.iter().zip(then).all(|(now, then)| {
            then.dark.iter().filter(there).all(|id| now.dark.contains(id))
                && then.cut.iter().filter(there).all(|id| now.dark.contains(id) || now.cut.contains(id))
        })
    }

    /// The devices that are lost when something fails, by the tests of the app. Asked again and
    /// again for the few things that much hangs on, so the answers are kept.
    pub fn lost(&self, trouble: &Trouble) -> Rc<HashSet<Id>> {
        let mut known = self.known.borrow_mut();
        if let Some(lost) = known.get(trouble) {
            return lost.clone();
        }
        let lost = Rc::new(lost(&self.stress, &self.feeds, trouble));
        known.insert(trouble.clone(), lost.clone());
        lost
    }

    /// Makes a change on a copy, and says what comes of it. `None` when it does not do what it
    /// is for, costs something elsewhere, or breaks a rule that is kept.
    pub fn prove(&self, tried: &Tried) -> Option<Line> {
        let key = format!("{:?} {}", tried.change, tried.small);
        if let Some(known) = self.proven.borrow().get(&key) {
            return known.clone();
        }
        let line = self.try_out(tried);
        self.proven.borrow_mut().insert(key, line.clone());
        line
    }

    fn try_out(&self, tried: &Tried) -> Option<Line> {
        let mut document = self.document.clone();
        tried.change.apply(&mut document, LengthUnit::default());
        if !newly_broken(&self.broken, &evaluate(&document)).is_empty() {
            return None;
        }
        let stress = StressTest::new(&document);
        let feeds = match self.feeds.iter().all(|f| f.dark.is_empty()) && tried.wakes.is_empty() {
            true => Default::default(),
            false => {
                let racks = powered(&document);
                // It has power, and also when the feed fails that the line is about.
                let has = |r: &Powered, id: &Id| {
                    r.power.cords_of(id).next().is_some()
                        && !unpowered(&r.power).contains(id)
                        && !matches!(&tried.trouble, Trouble::Feed(f) if r.dark[*f as usize].contains(id))
                };
                if !tried.wakes.iter().all(|id| racks.iter().any(|r| has(r, id))) {
                    return None;
                }
                // Gear that lost its power altogether does not go dark any more, and is no better.
                if racks.iter().any(|r| !unpowered(&r.power).is_subset(&self.unpowered)) {
                    return None;
                }
                let none = racks.iter().flat_map(|r| unpowered(&r.power)).collect();
                feed_losses(&stress, &none, |feed| racks.iter().map(|r| &r.dark[feed]).collect())
            }
        };
        let old = |ids: HashSet<Id>| -> HashSet<Id> {
            ids.into_iter().filter(|id| self.document.devices.contains(id.as_str())).collect()
        };
        let (before, after) = (self.lost(&tried.trouble), lost(&stress, &feeds, &tried.trouble));
        let count = after.len();
        let after = old(after);
        // Gear that stays on counts, also while what it hangs on is dark and it has no way out.
        let stays_on: Vec<Id> = match &tried.trouble {
            Trouble::Feed(feed) => {
                let (now, then) = (&self.feeds[*feed as usize].dark, &feeds[*feed as usize].dark);
                self.document
                    .devices
                    .ids()
                    .filter(|id| now.contains(*id) && !then.contains(*id))
                    .cloned()
                    .collect()
            }
            _ => Vec::new(),
        };
        let is_power = matches!(tried.trouble, Trouble::Feed(_));
        let wakes = !tried.wakes.is_empty();
        let helps = if wakes {
            true
        } else if is_power {
            !stays_on.is_empty()
        } else {
            after.len() < before.len()
        };
        // Nobody buys a second device for the one server that would gain by it.
        let kept = before.len().saturating_sub(after.len());
        let least = if tried.small { 1 } else { LEAST_KEPT };
        let pays = !matches!(tried.change, Change::Twin(_)) || kept >= least && kept * 2 >= before.len();
        let is_worse =
            after.iter().any(|id| !before.contains(id) && !(is_power && self.unpowered.contains(id)));
        if !pays || !helps || is_worse || !self.feeds_hold(&feeds) {
            return None;
        }
        // Where no way out is drawn, the larger piece goes on, and one device more can change
        // which one that is. The quick sum cannot tell two pieces of one size apart.
        if self.out == Out::Nowhere && self.is_worse_somewhere(&stress) {
            return None;
        }
        // In the order of the document, so that it is always the same.
        let saved: Vec<Id> = self
            .document
            .devices
            .ids()
            .filter(|id| match wakes {
                true => tried.wakes.contains(id),
                false => before.contains(*id) && !after.contains(*id) || stays_on.contains(id),
            })
            .filter(|id| tried.only.as_ref().is_none_or(|only| only.contains(*id)))
            .cloned()
            .collect();
        if saved.is_empty() {
            return None;
        }
        let mut line = Line {
            change: tried.change.clone(),
            title: String::new(),
            today: String::new(),
            says: String::new(),
            note: tried.note.clone(),
            cost: tried.cost,
            trouble: tried.trouble.clone(),
            before: before.len(),
            after: count,
            wakes: if wakes { saved.clone() } else { Vec::new() },
            still: stays_on.iter().filter(|id| after.contains(*id)).cloned().collect(),
            dark: stays_on,
            saved,
            worth: tried.worth,
        };
        words::tell(self, &mut line);
        Some(line)
    }
}

fn lost(stress: &StressTest, feeds: &[FeedLoss; 2], trouble: &Trouble) -> HashSet<Id> {
    match trouble {
        Trouble::Device(id) => stress.fail([id], &Target::AnyExit).isolated,
        Trouble::Links(ids) => stress.cut(&ids.iter().cloned().collect(), &Target::AnyExit).isolated,
        Trouble::Feed(feed) => feeds[*feed as usize].all(),
    }
}

impl Sums<'_> {
    /// Goes through every single failure that costs something with the stress test of a changed
    /// design. A link to one device by itself costs that device, whatever else changes. Only in a
    /// piece of a few devices is that not sure: with one more in it, another side may go on.
    fn is_worse_somewhere(&self, then: &StressTest) -> bool {
        let devices = self.devices.iter().filter(|d| !self.edges_of(d).is_empty());
        let devices = devices.map(|d| Trouble::Device(d.id.clone()));
        let few = self.in_few();
        let links = self.base.links.iter().filter(|(link, loss)| {
            loss.devices > 1 || self.at(&self.links[*link].source_id).is_some_and(|i| few[i])
        });
        let links = links.map(|(link, _)| Trouble::Links(self.cable(*link)));
        let none = Default::default();
        devices.chain(links).any(|trouble| {
            let now = self.lost(&trouble);
            let mut then = lost(then, &none, &trouble);
            then.retain(|id| self.at(id).is_some());
            then.len() > now.len() || self.weigh(&then) > self.weigh(&*now)
        })
    }

    /// Which devices are in a piece of the network that has only a few.
    fn in_few(&self) -> Vec<bool> {
        const FEW: usize = 8;
        let mut few = vec![false; self.edges.len()];
        let mut seen = vec![false; self.edges.len()];
        for start in 0..self.edges.len() {
            if std::mem::replace(&mut seen[start], true) {
                continue;
            }
            let (mut piece, mut next) = (vec![start], 0);
            while let Some(&at) = piece.get(next) {
                next += 1;
                for edge in &self.edges[at] {
                    if !std::mem::replace(&mut seen[edge.to], true) {
                        piece.push(edge.to);
                    }
                }
            }
            if piece.len() <= FEW {
                piece.into_iter().for_each(|i| few[i] = true);
            }
        }
        few
    }

    /// What a device is joined to, for one that more than one link goes to.
    fn edges_of(&self, device: &Device) -> &[Edge] {
        let edges = self.at(&device.id).map_or(&[][..], |i| &self.edges[i]);
        if edges.len() > 1 { edges } else { &[] }
    }
}

/// Everything that is lost by one failure at a time, added up.
fn total(losses: &Losses) -> usize {
    losses.devices.iter().chain(losses.links.iter().map(|(_, loss)| loss)).map(|loss| loss.weight).sum()
}

/// Who is joined to whom. The links of a port channel are one edge, that of the first of them:
/// a channel is one thing, however many cables it has.
fn joined(links: &[&Link], index: &HashMap<&str, usize>) -> Vec<Vec<Edge>> {
    let mut edges = vec![Vec::new(); index.len()];
    let mut channels = HashSet::new();
    for (i, link) in links.iter().enumerate() {
        let (Some(&a), Some(&b)) = (index.get(link.source_id.as_str()), index.get(link.target_id.as_str()))
        else {
            continue;
        };
        if a == b || channel(link).is_some_and(|name| !channels.insert((a.min(b), a.max(b), name))) {
            continue;
        }
        edges[a].push(Edge { to: b, link: i });
        edges[b].push(Edge { to: a, link: i });
    }
    edges
}

/// The port channel a link belongs to, as links that share it say it.
pub(crate) fn channel(link: &Link) -> Option<String> {
    link.lacp.as_deref().map(str::trim).filter(|name| !name.is_empty()).map(str::to_lowercase)
}

/// Whether a second one is somebody else's to give, and no drawing makes it so: the provider,
/// and what hands off from it.
pub(crate) fn is_theirs(kind: &DeviceType) -> bool {
    use DeviceType::*;
    is_outside(kind)
        || matches!(kind, Modem | Ont | SatelliteTerminal | InternetGateway | RouteTable | SecurityGroup)
}
