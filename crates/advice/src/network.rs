//! What would keep the network together: a second link to another device of the kind that
//! something hangs on, or a second device beside one that much hangs on.
//!
//! Only a few sensible changes are tried for each thing whose failure costs something, and
//! never all pairs. A desk, a printer or a camera has one cable, and that is how it is.

use std::collections::{BTreeSet, HashSet, VecDeque};

use nexmap_engine::{
    fit::{self, Answer, Connector, cable::FOOT, connector, fits_directly, gbps},
    graph::{Edge, Graph},
    health::{exits, is_at_provider, is_outside},
    iface::is_management,
    topology::display_name,
};
use nexmap_model::{Device, DeviceType, Document, Id, PortRef};
use nexmap_plan::resilience::{TwinPlan, single_points};
use nexmap_rack::{
    Fleet,
    cabling::{Lengths, is_service},
};

use crate::{
    Change, Cost, Tried, Trouble, natural,
    sums::{Out, Sums, is_theirs},
    words,
};

/// Failures that are looked at, the worst first.
const MOST_TROUBLES: usize = 120;
/// Changes that are tried on the whole network.
const MOST_TRIED: usize = 1200;
/// Parts that one device cuts off, and what is tried for each.
const MOST_PARTS: usize = 16;
const MOST_ENDS: usize = 3;
/// Less than a server's worth is not worth a cable.
const LEAST: usize = 4;
/// What takes a second cable or a second device has to keep at least this many others.
pub(crate) const LEAST_KEPT: usize = 3;
/// Up to this many devices, a network with one router is a home.
pub(crate) const SMALL: usize = 15;
/// What is told after every so many tries.
const ROUND: usize = 200;
/// How far a twisted pair carries.
const COPPER_M: f64 = 100.;

type Tell<'t> = &'t mut dyn FnMut(Vec<Tried>, &dyn Fn() -> bool) -> Option<()>;

/// Network gear, and what is made to be joined twice.
pub(crate) fn takes_two(kind: &DeviceType) -> bool {
    use DeviceType::*;
    matches!(
        kind,
        Router
            | Switch
            | Firewall
            | WirelessController
            | LoadBalancer
            | SdwanEdge
            | IntrusionDetection
            | WebFirewall
            | Server
            | Storage
            | Nas
            | PhoneSystem
            | VideoRecorder
    )
}

/// What is bought in pairs.
pub(crate) fn comes_in_pairs(kind: &DeviceType) -> bool {
    use DeviceType::*;
    matches!(kind, Router | Switch | Firewall | WirelessController | LoadBalancer | SdwanEdge | WebFirewall)
}

/// What keeps two sides apart on purpose.
fn is_wall(kind: &DeviceType) -> bool {
    matches!(kind, DeviceType::Firewall | DeviceType::WebFirewall)
}

/// One router and what a household has: nothing here is worth a second of anything.
pub(crate) fn is_home(sums: &Sums) -> bool {
    let kinds: Vec<&DeviceType> = sums.joined().map(|i| &sums.devices[i].device_type).collect();
    is_household(&kinds) && sums.document.racks.is_empty()
}

/// The same of a design, for whoever would offer a second one of something: at home it rarely
/// pays.
pub fn at_home(document: &Document) -> bool {
    let ends: HashSet<&Id> = document
        .links
        .iter()
        .filter(|l| l.source_id != l.target_id)
        .flat_map(|l| [&l.source_id, &l.target_id])
        .collect();
    let joined = document.devices.iter().filter(|d| ends.contains(&d.id));
    let kinds: Vec<&DeviceType> = joined.map(|d| &d.device_type).collect();
    is_household(&kinds) && document.racks.is_empty()
}

/// Which devices are worth a second one. Every button that adds one asks this, and it agrees
/// with what the list says.
pub struct Twins<'a> {
    graph: Graph<'a>,
    exits: HashSet<usize>,
}

impl<'a> Twins<'a> {
    pub fn new(document: &'a Document) -> Self {
        let graph = Graph::new(document);
        let edges: Vec<Vec<Edge>> = (0..graph.devices().len()).map(|i| graph.edges(i).to_vec()).collect();
        let exits = exits(graph.devices(), &edges).into_iter().collect();
        Self { graph, exits }
    }

    /// Whether a second one beside a device could keep anything: it has to join two parts of the
    /// network that have no other way to each other, by things that take a second cable. Desks
    /// alone hang on it as they did, and what has another way needs none.
    pub fn help(&self, id: &Id) -> bool {
        let kind = |i: usize| &self.graph.devices()[i].device_type;
        let Some(own) = self.graph.position(id.as_str()).filter(|&i| comes_in_pairs(kind(i))) else {
            return false;
        };
        // The parts that have a way out of their own, and those that have none.
        let mut parts = [0, 0];
        let mut seen = vec![false; self.graph.devices().len()];
        seen[own] = true;
        for near in self.graph.edges(own).iter().map(|e| e.to) {
            if seen[near] || !(takes_two(kind(near)) || is_theirs(kind(near))) {
                continue;
            }
            let (mut out, mut ours) = (false, false);
            let mut next = vec![near];
            while let Some(at) = next.pop() {
                if !std::mem::replace(&mut seen[at], true) {
                    out |= self.exits.contains(&at);
                    ours |= !is_at_provider(kind(at));
                    next.extend(self.graph.edges(at).iter().map(|e| e.to).filter(|&to| !seen[to]));
                }
            }
            // What only stands at a provider is not lost, so there is nothing to keep.
            if out || ours {
                parts[usize::from(!out)] += 1;
            }
        }
        let [with, without] = parts;
        // What is a way out by itself is one with a single part beside it too.
        without > 0 && (self.exits.contains(&own) || with > 0 || without > 1)
    }
}

fn is_household(kinds: &[&DeviceType]) -> bool {
    use DeviceType::*;
    let routers = kinds.iter().filter(|k| matches!(k, Router | CellularRouter)).count();
    let works = |k: &&DeviceType| {
        matches!(
            k,
            Firewall
                | Server
                | Storage
                | Vm
                | LoadBalancer
                | WirelessController
                | PhoneSystem
                | SdwanEdge
                | PointOfSale
                | Kubernetes
                | Cloud
        )
    };
    kinds.len() <= SMALL
        && routers <= 1
        && !kinds.iter().any(works)
        && kinds.iter().any(|k| matches!(k, Router | CellularRouter | Modem | Ont))
}

/// How a name is made: "CORE-1" and "CORE-2" are the same.
fn stem(name: &str) -> &str {
    name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end_matches(['-', '_', ' '])
}

/// The ports a new link would take.
enum Ports {
    /// Both ends have a free one, and one cable joins them.
    Free(PortRef, PortRef),
    /// Not every port is written down, so somebody has to look.
    Unsure,
    /// Something is in the way or goes in between, and how much there is to do for it.
    But(String, usize),
}

struct Search<'s, 'a> {
    sums: &'s Sums<'a>,
    fleet: Fleet<'a>,
    /// Links from the nearest way out.
    hops: Vec<usize>,
    /// Which piece each device is in once providers and clouds are taken out: gear on two
    /// sides of a provider stands in two places.
    region: Vec<usize>,
    /// The same with the firewalls taken out as well: which side of them each device is on.
    side: Vec<usize>,
    seen: HashSet<(usize, usize)>,
    tried: usize,
    found: Vec<Tried>,
}

pub(crate) fn find(sums: &Sums, stop: &dyn Fn() -> bool, tell: Tell) -> Option<()> {
    if is_home(sums) {
        return Some(());
    }
    let mut search = Search::new(sums);
    let mut told = 0;
    for (trouble, weak) in search.troubles() {
        if stop() {
            return None;
        }
        if search.tried >= MOST_TRIED {
            break;
        }
        match weak {
            Weak::Device(i) => search.around(i, &trouble, stop)?,
            Weak::Link(a, b) => search.beside(a, b, &trouble),
        }
        if search.tried - told >= ROUND {
            told = search.tried;
            tell(std::mem::take(&mut search.found), stop)?;
        }
    }
    tell(search.found, stop)
}

/// Second devices for the little that hangs on one, for a design in which nothing keeps more.
pub(crate) fn small(sums: &Sums) -> Vec<Tried> {
    if is_home(sums) {
        return Vec::new();
    }
    let mut search = Search::new(sums);
    for weak in weak_points(sums).into_iter().take(MOST_PARTS) {
        search.twin(weak, &Trouble::Device(sums.devices[weak].id.clone()), true);
    }
    search.found
}

/// The devices that others hang on, the worst first, as Health has them. What belongs to the
/// provider is not among them.
pub(crate) fn weak_points(sums: &Sums) -> Vec<usize> {
    let ours = single_points(sums.document).into_iter().filter_map(|weak| sums.at(&weak.device));
    ours.filter(|&i| !is_theirs(&sums.devices[i].device_type)).collect()
}

/// Whether nothing is to be changed about a device.
pub(crate) fn is_locked(sums: &Sums, i: usize) -> bool {
    sums.document.layers.get(sums.devices[i].layer_id.as_str()).is_some_and(|l| l.locked)
}

#[derive(Clone, Copy)]
enum Weak {
    Device(usize),
    Link(usize, usize),
}

impl<'s, 'a> Search<'s, 'a> {
    fn new(sums: &'s Sums<'a>) -> Self {
        let count = sums.devices.len();
        let mut hops = vec![usize::MAX; count];
        let mut queue: VecDeque<usize> = sums.stress.exits().filter_map(|id| sums.at(id)).collect();
        queue.iter().for_each(|&i| hops[i] = 0);
        while let Some(at) = queue.pop_front() {
            for edge in &sums.edges[at] {
                if hops[edge.to] == usize::MAX {
                    hops[edge.to] = hops[at] + 1;
                    queue.push_back(edge.to);
                }
            }
        }
        let pieces = |ends: &dyn Fn(&DeviceType) -> bool| {
            let mut piece = vec![usize::MAX; count];
            for start in 0..count {
                let mut stack = vec![start];
                while let Some(at) = stack.pop() {
                    if piece[at] == usize::MAX && !ends(&sums.devices[at].device_type) {
                        piece[at] = start;
                        stack.extend(sums.edges[at].iter().map(|e| e.to));
                    }
                }
            }
            piece
        };
        let region = pieces(&is_outside);
        let side = pieces(&|kind| is_outside(kind) || is_wall(kind));
        let fleet = Fleet::new(sums.document);
        Self { sums, fleet, hops, region, side, seen: HashSet::new(), tried: 0, found: Vec::new() }
    }

    fn id(&self, i: usize) -> &'a Id {
        &self.sums.devices[i].id
    }

    fn name(&self, i: usize) -> &'a str {
        display_name(self.sums.devices[i])
    }

    fn kind(&self, i: usize) -> &'a DeviceType {
        &self.sums.devices[i].device_type
    }

    /// Everything whose failure costs something, the worst first. What belongs to the provider
    /// is not among them.
    fn troubles(&self) -> Vec<(Trouble, Weak)> {
        let sums = self.sums;
        let mut all: Vec<(usize, bool, &str, &str, Trouble, Weak)> = Vec::new();
        for (i, loss) in sums.base.devices.iter().enumerate() {
            if loss.weight >= LEAST && !is_theirs(self.kind(i)) {
                let trouble = Trouble::Device(self.id(i).clone());
                all.push((loss.weight, false, self.name(i), self.id(i).as_str(), trouble, Weak::Device(i)));
            }
        }
        for (link, loss) in &sums.base.links {
            let own = sums.links[*link];
            let (Some(a), Some(b)) = (sums.at(&own.source_id), sums.at(&own.target_id)) else { continue };
            if loss.weight < LEAST || !(takes_two(self.kind(a)) || takes_two(self.kind(b))) {
                continue;
            }
            let ids = sums.cable(*link);
            all.push((
                loss.weight,
                true,
                self.name(a),
                own.id.as_str(),
                Trouble::Links(ids),
                Weak::Link(a, b),
            ));
        }
        // A device is easier to picture failing than a link, so it goes first among equals.
        all.sort_by(|a, b| (b.0, a.1, natural(a.2), a.3).cmp(&(a.0, b.1, natural(b.2), b.3)));
        all.truncate(MOST_TROUBLES);
        all.into_iter().map(|(.., trouble, weak)| (trouble, weak)).collect()
    }

    /// What a device cuts off when it fails: a second one of it, and a second link for each
    /// part that hangs on it.
    fn around(&mut self, weak: usize, trouble: &Trouble, stop: &dyn Fn() -> bool) -> Option<()> {
        let sums = self.sums;
        let mut cut = vec![false; sums.devices.len()];
        sums.lost(trouble).iter().filter_map(|id| sums.at(id)).for_each(|i| cut[i] = true);
        self.twin(weak, trouble, false);
        let mut parts: Vec<Vec<usize>> = Vec::new();
        let mut seen = vec![false; cut.len()];
        for edge in &sums.edges[weak] {
            let (mut part, mut stack) = (Vec::new(), vec![edge.to]);
            while let Some(at) = stack.pop() {
                if at != weak && cut[at] && !std::mem::replace(&mut seen[at], true) {
                    part.push(at);
                    stack.extend(sums.edges[at].iter().map(|e| e.to));
                }
            }
            parts.push(part);
        }
        let heavy = |part: &[usize]| sums.weigh(part.iter().map(|i| &sums.devices[*i].id));
        let mut parts: Vec<(usize, Vec<usize>)> =
            parts.into_iter().map(|part| (heavy(&part), part)).filter(|(w, _)| *w >= LEAST).collect();
        parts.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.first().cmp(&b.1.first())));
        for (_, part) in parts.into_iter().take(MOST_PARTS) {
            if stop() {
                return None;
            }
            if !comes_in_pairs(self.kind(weak)) {
                break;
            }
            let beside: HashSet<usize> = sums.edges[weak].iter().map(|e| e.to).collect();
            let mut from: Vec<usize> =
                part.iter().copied().filter(|i| beside.contains(i) && takes_two(self.kind(*i))).collect();
            from.sort_by_key(|&i| {
                (std::cmp::Reverse(sums.edges[i].len()), natural(self.name(i)), self.id(i))
            });
            for &one in from.iter().take(2) {
                let to = self.ends(one, weak, |i| !cut[i]);
                to.into_iter().for_each(|to| self.link(one, to, weak, trouble));
            }
        }
        Some(())
    }

    /// What a link cuts off when it fails: another way for the device at its far end.
    fn beside(&mut self, a: usize, b: usize, trouble: &Trouble) {
        let Trouble::Links(ids) = trouble else { return };
        let sums = self.sums;
        let lost = sums.lost(trouble);
        let mut cut = vec![false; sums.devices.len()];
        lost.iter().filter_map(|id| sums.at(id)).for_each(|i| cut[i] = true);
        let (one, on) = if cut[a] { (a, b) } else { (b, a) };
        if !cut[one] || !takes_two(self.kind(one)) || !comes_in_pairs(self.kind(on)) {
            return;
        }
        let mut to = self.ends(one, on, |i| !cut[i]);
        // Another one like it that hangs on the same device: each is then the other's way.
        let mut kin: Vec<usize> = sums.edges[on]
            .iter()
            .map(|e| e.to)
            .filter(|&i| {
                i != one && !cut[i] && self.kind(i) == self.kind(one) && comes_in_pairs(self.kind(i))
            })
            .filter(|&i| self.are_near(one, i))
            .collect();
        kin.sort_by_key(|&i| (self.far(one, i), sums.edges[i].len(), natural(self.name(i)), self.id(i)));
        to.extend(kin.into_iter().take(2));
        // Failing all that, a second cable the same way. It helps against nothing else.
        if ids.len() == 1 && comes_in_pairs(self.kind(one)) && lost.len() >= LEAST_KEPT {
            to.push(on);
        }
        to.into_iter().for_each(|to| self.link(one, to, on, trouble));
    }

    /// Whether a cable between the two is a sensible thought.
    fn are_near(&self, a: usize, b: usize) -> bool {
        let site = |i: usize| self.sums.sites.get(self.id(i));
        let apart = site(a).zip(site(b)).is_some_and(|(a, b)| a != b);
        self.region[a] == self.region[b] && self.region[a] != usize::MAX && !apart && !self.goes_round(a, b)
    }

    /// Whether a cable between the two would be a way round a firewall. A firewall gets one only
    /// to a side it is on already, and never from another firewall.
    fn goes_round(&self, a: usize, b: usize) -> bool {
        let on = |wall: usize, i: usize| {
            self.sums.edges[wall]
                .iter()
                .any(|e| self.side[e.to] == self.side[i] && self.side[i] != usize::MAX)
        };
        match (is_wall(self.kind(a)), is_wall(self.kind(b))) {
            (false, false) => self.side[a] != self.side[b],
            (true, false) => !on(a, b),
            (false, true) => !on(b, a),
            (true, true) => true,
        }
    }

    /// Other devices of the kind that `one` hangs on, the likeliest first.
    fn ends(&self, one: usize, on: usize, holds: impl Fn(usize) -> bool) -> Vec<usize> {
        let sums = self.sums;
        let beside = |i: usize, of: usize| sums.edges[of].iter().any(|e| e.to == i);
        let role = |i: usize| sums.devices[i].role.as_deref().map(str::trim).filter(|r| !r.is_empty());
        let mut all: Vec<_> = sums
            .joined()
            .filter(|&i| i != one && i != on && self.kind(i) == self.kind(on) && takes_two(self.kind(i)))
            .filter(|&i| holds(i) && !beside(i, one) && self.are_near(one, i))
            .map(|i| {
                let unlike = role(i) != role(on);
                let named = stem(self.name(i)) != stem(self.name(on));
                let lower = self.hops[i] > self.hops[on];
                // What hangs on other gear of the same kind is not of the same standing.
                let standing = (unlike, named && lower, lower, named, !beside(i, on));
                (standing, self.far(one, i), sums.edges[i].len(), natural(self.name(i)), i)
            })
            .collect();
        all.sort_unstable();
        // One further out than what fails is no better than a neighbour.
        all.into_iter().filter(|(standing, ..)| !standing.1).map(|(.., i)| i).take(MOST_ENDS).collect()
    }

    /// How far apart two devices are drawn, which is the best there is to go by for how near
    /// they stand. Gear that is not drawn is near nothing.
    fn far(&self, a: usize, b: usize) -> i64 {
        let [a, b] = [a, b].map(|i| self.sums.devices[i]);
        match a.is_parked() || b.is_parked() {
            true => i64::MAX,
            false => (a.x - b.x).hypot(a.y - b.y).min(1e9) as i64,
        }
    }

    /// Whether there is another one like it already that goes on when it fails.
    fn has_peer(&self, weak: usize, trouble: &Trouble) -> bool {
        let (name, own) = (stem(self.name(weak)), self.sums.devices[weak]);
        let role = |d: &'a Device| d.role.as_deref().map(str::trim).filter(|r| !r.is_empty());
        let numbered = name.len() < self.name(weak).len();
        let like = |i: usize| {
            let other = self.sums.devices[i];
            i != weak
                && other.device_type == own.device_type
                && self.hops[i] == self.hops[weak]
                && (role(own).is_some() && role(own) == role(other) || numbered && stem(self.name(i)) == name)
                && self.region[i] == self.region[weak]
        };
        let peers: Vec<usize> = self.sums.joined().filter(|&i| like(i)).collect();
        !peers.is_empty() && {
            let lost = self.sums.lost(trouble);
            peers.iter().any(|&i| !lost.contains(self.id(i)) && self.is_same_site(i, weak))
        }
    }

    fn is_same_site(&self, a: usize, b: usize) -> bool {
        let site = |i: usize| self.sums.sites.get(self.id(i));
        site(a).zip(site(b)).is_none_or(|(a, b)| a == b)
    }

    /// Tries a link from one device to another, which is there for when `on` or the link to it
    /// fails.
    fn link(&mut self, one: usize, to: usize, on: usize, trouble: &Trouble) {
        let sums = self.sums;
        if self.tried >= MOST_TRIED || !self.seen.insert((one.min(to), one.max(to))) {
            return;
        }
        let Some(like) = sums.edges[one].iter().find(|e| e.to == on).map(|e| sums.links[e.link]) else {
            return;
        };
        let locked = sums.document.layers.get(like.layer_id.as_str()).is_some_and(|l| l.locked);
        let through_air = like.link_type.as_deref().is_some_and(|t| {
            let t = t.to_lowercase();
            ["wi-fi", "wifi", "wireless", "radio", "lte", "5g"].iter().any(|w| t.contains(w))
        });
        if locked || through_air {
            return;
        }
        let (cost, ports, note, steps) = match self.ports(one, to) {
            Ports::Free(a, b) => {
                let note = sums.goes_between(&a, &b).map(|way| format!("It takes this: {}.", lower(&way)));
                (Cost::OnlyCable, Some((a, b)), note, 1)
            }
            Ports::Unsure => (Cost::Cable, None, None, 1),
            Ports::But(note, more) => (Cost::Cable, None, Some(note), 1 + more),
        };
        self.tried += 1;
        let passes_on = comes_in_pairs(self.kind(one));
        let all = sums.worth(&[(one, to)], None);
        let worth = all.map(|all| if passes_on { all } else { all.min(sums.own_worth(one, to, &self.hops)) });
        let Some(worth) = worth.filter(|worth| *worth >= LEAST) else { return };
        let behind = || {
            let mut own = HashSet::clone(&sums.lost(&Trouble::Device(self.id(one).clone())));
            own.insert(self.id(one).clone());
            own
        };
        let (from, end) = (self.id(one).clone(), self.id(to).clone());
        self.found.push(Tried {
            change: Change::Link { from, to: end, like: like.id.clone(), ports },
            cost,
            trouble: trouble.clone(),
            worth,
            stays_on: (0, 0),
            wakes: Vec::new(),
            only: (!passes_on).then(behind),
            note,
            small: false,
            steps,
            kin: if passes_on { format!("link {}", self.id(on)) } else { "own link".into() },
            name: self.name(one).to_owned(),
        });
    }

    /// Tries a second one of a device, joined to those of its neighbours that take a second
    /// link. The desks on a switch have one cable each, and stay with it. A `small` one is for
    /// whatever little hangs on the device.
    fn twin(&mut self, weak: usize, trouble: &Trouble, small: bool) {
        let sums = self.sums;
        let kind = self.kind(weak);
        // Where there are two already, what is missing is a link to the other one.
        if !small && self.has_peer(weak, trouble) {
            return;
        }
        if !comes_in_pairs(kind) || is_locked(sums, weak) || self.tried >= MOST_TRIED {
            return;
        }
        let beside: BTreeSet<usize> = sums.edges[weak].iter().map(|e| e.to).collect();
        let beside: Vec<usize> =
            beside.into_iter().filter(|&i| takes_two(self.kind(i)) || is_theirs(self.kind(i))).collect();
        // What is a way out by itself is one with a single neighbour too.
        let is_exit = self.hops[weak] == 0 && sums.out != Out::Nowhere;
        if beside.len() < if is_exit { 1 } else { 2 } {
            return;
        }
        self.tried += 1;
        let least = if small { 1 } else { LEAST };
        let worth = |to: &[usize]| sums.worth(&[], Some((weak, to))).filter(|worth| *worth >= least);
        let Some(worth_all) = worth(&beside) else { return };
        // Those without a free port are left as they are, unless it helps less without them.
        let (full, free): (Vec<usize>, Vec<usize>) = beside.iter().partition(|&&i| self.is_full(i));
        let (beside, full) = match !full.is_empty() && worth(&free) == Some(worth_all) {
            true => (free, Vec::new()),
            false => (beside, full),
        };
        let neighbours: Vec<Id> = beside.iter().map(|&i| self.id(i).clone()).collect();
        self.found.push(Tried {
            steps: 1 + neighbours.len() + full.len(),
            change: Change::Twin(TwinPlan { device: self.id(weak).clone(), neighbours }),
            cost: Cost::Device,
            trouble: trouble.clone(),
            worth: worth_all,
            stays_on: (0, 0),
            wakes: Vec::new(),
            only: None,
            note: self.about_full(&full, weak),
            small,
            kin: format!("twin {}", self.id(weak)),
            name: self.name(weak).to_owned(),
        });
    }

    /// What to do about neighbours without a free port. One that has two cables to the first
    /// device can give one of them to the second.
    fn about_full(&self, full: &[usize], weak: usize) -> Option<String> {
        let two = |i: &usize| {
            let ends = [self.id(*i), self.id(weak)];
            self.sums.links.iter().filter(|l| ends.iter().all(|end| l.touches(end))).count() > 1
        };
        let (twice, once): (Vec<usize>, Vec<usize>) = full.iter().partition(|i| two(i));
        let name = |all: &[usize]| words::names(&all.iter().map(|&i| self.name(i)).collect::<Vec<_>>());
        let has = |all: &[usize]| if all.len() == 1 { "has" } else { "have" };
        let mut says = Vec::new();
        if !twice.is_empty() {
            says.push(format!(
                "{} {} no free port, but two cables to {}{}: one of them can go to the second device instead.",
                name(&twice),
                has(&twice),
                self.name(weak),
                if twice.len() == 1 { "" } else { " each" }
            ));
        }
        if !once.is_empty() {
            let ports = if once.len() == 1 { "one has" } else { "one on each has" };
            says.push(format!(
                "{} {} no free port, so {ports} to be freed or added first.",
                name(&once),
                has(&once)
            ));
        }
        (!says.is_empty()).then(|| says.join(" "))
    }

    /// Whether every port of a device is written down: gear in a rack, or with parts, has them
    /// all. A device that is only drawn often lists the ports that are in use.
    fn lists_all(device: &Device) -> bool {
        (device.rack_id.is_some() || !device.parts.is_empty())
            && device.interfaces.iter().any(|p| is_for_traffic(device, p))
    }

    /// The free ports of a device that traffic goes through, one of each kind.
    fn free(&self, i: usize) -> Vec<(&'a nexmap_model::Interface, Connector, Option<f64>)> {
        let device = self.sums.devices[i];
        let mut out: Vec<(&nexmap_model::Interface, Connector, Option<f64>)> = Vec::new();
        for port in device.interfaces.iter().filter(|p| is_for_traffic(device, p)) {
            let kind = (connector(device, port), gbps(device, port));
            let at = PortRef { device_id: device.id.clone(), iface_id: port.id.clone() };
            if !out.iter().any(|(_, c, g)| (*c, *g) == kind) && !self.sums.used.contains(&at) {
                out.push((port, kind.0, kind.1));
            }
        }
        out
    }

    fn is_full(&self, i: usize) -> bool {
        Self::lists_all(self.sums.devices[i]) && self.free(i).is_empty()
    }

    fn ports(&self, a: usize, b: usize) -> Ports {
        let full: Vec<usize> = [a, b].into_iter().filter(|&i| self.is_full(i)).collect();
        if let Some(&one) = full.first() {
            let who = if full.len() == 2 {
                format!("Neither {} nor {} has a free port, so one on each has", self.name(a), self.name(b))
            } else {
                format!("{} has no free port, so one has", self.name(one))
            };
            return Ports::But(format!("{who} to be freed or added first."), 2);
        }
        let lengths = Lengths::new(&self.fleet, Default::default());
        let far = lengths.between_gear(self.id(a), self.id(b)).map(|feet| feet * FOOT);
        let (ours, theirs) = (self.free(a), self.free(b));
        let mut best: Option<((bool, f64), PortRef, PortRef)> = None;
        for (p, c, g) in &ours {
            for (q, d, h) in &theirs {
                let copper = [c, d].iter().all(|k| matches!(k, Connector::Rj45 | Connector::Network { .. }));
                if !fits_directly(*c, *d) || copper && far.is_some_and(|m| m > COPPER_M) {
                    continue;
                }
                // The fastest that both ends do, and of those a pair that is alike.
                let speed = g.unwrap_or(1.).min(h.unwrap_or(1.));
                let rank = (g == h, speed);
                let better = |(alike, fast): (bool, f64)| speed > fast || speed == fast && rank.0 && !alike;
                if best.as_ref().is_none_or(|(was, ..)| better(*was)) {
                    let at = |i: usize, port: &Id| PortRef {
                        device_id: self.id(i).clone(),
                        iface_id: port.clone(),
                    };
                    best = Some((rank, at(a, &p.id), at(b, &q.id)));
                }
            }
        }
        if let Some((_, a, b)) = best {
            return Ports::Free(a, b);
        }
        let (one, two) = (self.name(a), self.name(b));
        if ours.is_empty() || theirs.is_empty() {
            // A drawing often lists the ports that are in use and no others.
            let listed = |i: usize| {
                let device = self.sums.devices[i];
                device.interfaces.iter().any(|p| is_for_traffic(device, p))
            };
            let taken: Vec<&str> = [(a, &ours), (b, &theirs)]
                .into_iter()
                .filter(|(i, free)| free.is_empty() && listed(*i))
                .map(|(i, _)| self.name(i))
                .collect();
            return match taken.as_slice() {
                [] => Ports::Unsure,
                who => Ports::But(
                    format!(
                        "Every port that is written down for {} is taken, so look for a free one first.",
                        who.join(" and ")
                    ),
                    0,
                ),
            };
        }
        let metres = far.filter(|m| *m > COPPER_M);
        let pairs = ours.iter().flat_map(|p| theirs.iter().map(move |q| (p, q)));
        let mut between: Vec<(String, &str, &str)> = Vec::new();
        for ((p, ..), (q, ..)) in pairs {
            let (ends_a, ends_b) = ((self.sums.devices[a], *p), (self.sums.devices[b], *q));
            if let Answer::Between(found) = fit::answer(ends_a, ends_b)
                && let Some(way) = found.for_length(far).ways.into_iter().next()
            {
                between.push((way.title, &p.name, &q.name));
            }
        }
        match (between.into_iter().next(), metres) {
            (Some((way, p, q)), _) => Ports::But(
                format!("Between {p} on {one} and {q} on {two} goes something more: {}.", lower(&way)),
                1,
            ),
            (None, Some(m)) => Ports::But(
                format!("They are about {m:.0} m apart, and a copper cable reaches {COPPER_M:.0} m."),
                2,
            ),
            (None, None) => Ports::But(format!("No free port of {one} goes with a free port of {two}."), 2),
        }
    }
}

/// "copper module, 1G", for the middle of a sentence. "QSFP" and the like stay as they are.
fn lower(title: &str) -> String {
    let mut letters = title.chars();
    match (letters.next(), letters.clone().next()) {
        (Some(first), Some(second)) if second.is_lowercase() => {
            format!("{}{}", first.to_lowercase(), letters.as_str())
        }
        _ => title.to_owned(),
    }
}

/// Whether a port is for the traffic of a device, and not for power or for running it.
fn is_for_traffic(device: &Device, port: &nexmap_model::Interface) -> bool {
    let kind = connector(device, port);
    !is_service(device, port)
        && !is_management(&port.name)
        && matches!(
            kind,
            Connector::Rj45
                | Connector::Network { .. }
                | Connector::Cage(_)
                | Connector::WideCage(_)
                | Connector::Fibre(_)
        )
}

/// The providers and carriers, and their boxes, whose failure cuts others off, the worst first.
pub(crate) fn only_providers<'a>(sums: &Sums<'a>) -> Vec<&'a Device> {
    if sums.out == Out::Nowhere {
        return Vec::new();
    }
    let all = sums.base.devices.iter().enumerate();
    let mut all: Vec<(usize, &Device)> = all
        .filter(|(i, loss)| loss.devices > 0 && is_theirs(&sums.devices[*i].device_type))
        .map(|(i, loss)| (loss.weight, sums.devices[i]))
        .collect();
    all.sort_by_key(|(weight, _)| std::cmp::Reverse(*weight));
    all.into_iter().map(|(_, device)| device).collect()
}
