//! What still runs and has nobody left to talk to, or no way to the internet, who notices that, and
//! into what the network falls. The Plan, the Sheet, Rooms and the paper all get it from here, so
//! they all say the same.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use nexmap_engine::{
    graph::{Edge, Graph},
    health::{OVER_A_VPN, exits, is_at_provider, on_a_line, undrawn_lines, ways_beside},
    topology::is_tunnel,
};
use nexmap_model::{Device, DeviceType, Document};

use super::{
    Doubt, Kind, Net, State, Status, Upset, World,
    solve::{Calm, Groups, Moment},
};

/// A network that has fallen into parts, at one moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Fallen {
    /// The network it was, as all drawn links have it.
    pub net: u32,
    /// The nodes of each part, sorted.
    pub parts: Vec<Vec<usize>>,
    /// More than one of them still has internet, so they may reach each other over that.
    pub is_online: bool,
}

/// What an answer takes for granted: the ways out that it counts on and of which nobody has drawn the
/// line, and whether it counts on a VPN of which one end has no way out by itself any more.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Granted {
    pub ways: BTreeSet<usize>,
    pub over_a_vpn: bool,
}

impl Granted {
    pub(crate) fn extend(&mut self, more: Self) {
        self.ways.extend(more.ways);
        self.over_a_vpn |= more.over_a_vpn;
    }

    /// A sentence for each.
    pub fn words(&self, net: &Net) -> Vec<String> {
        let names: Vec<&str> = self.ways.iter().map(|n| net.nodes[*n].name.trim()).collect();
        let vpn = self.over_a_vpn.then(|| OVER_A_VPN.to_owned());
        undrawn_lines(&names).into_iter().chain(vpn).collect()
    }
}

/// The network at one moment, beside how it was before.
pub(crate) struct Reach<'a> {
    net: &'a Net,
    state: &'a State,
    calm: &'a Calm,
    /// The groups of before with every link that is drawn.
    whole: &'a Groups,
    now: &'a Groups,
    /// Nothing is any different from before.
    is_calm: bool,
    /// Something may have come apart.
    is_split: bool,
    /// The VPNs that count.
    is_there: Vec<usize>,
}

impl Net {
    /// The nodes that others could be cut off without: more than one hangs on it, or one that has
    /// nothing else.
    pub fn joins(&self) -> HashSet<usize> {
        let mut beside: Vec<HashSet<usize>> = vec![HashSet::new(); self.nodes.len()];
        for lead in self.leads.iter().filter(|l| !l.power) {
            beside[lead.from].insert(lead.to);
            beside[lead.to].insert(lead.from);
        }
        let hangs = |n: &usize| match beside[*n].len() {
            0 => false,
            1 => beside[*n].iter().all(|o| beside[*o].len() == 1),
            _ => true,
        };
        (0..self.nodes.len()).filter(hangs).collect()
    }

    /// Finds the ways out of the network, as Health has them.
    pub(super) fn find_exits(&mut self, document: &Document) {
        let own = |d: &&Device| self.of(&d.id).is_some_and(|n| self.status[n] == Status::InUse);
        let devices: Vec<&Device> = document.devices.iter().filter(own).collect();
        let nodes: Vec<usize> = devices.iter().filter_map(|d| self.of(&d.id)).collect();
        let places: HashMap<usize, usize> = nodes.iter().enumerate().map(|(i, n)| (*n, i)).collect();
        let mut edges: Vec<Vec<Edge>> = vec![Vec::new(); devices.len()];
        for (link, lead) in self.leads.iter().enumerate().filter(|(_, l)| !l.power) {
            if let (Some(a), Some(b)) = (places.get(&lead.from), places.get(&lead.to)) {
                edges[*a].push(Edge { to: *b, link, tunnel: false });
                edges[*b].push(Edge { to: *a, link, tunnel: false });
            }
        }
        self.exits = exits(&devices, &edges).into_iter().map(|i| nodes[i]).collect();
    }

    /// Finds the ways to the internet beside the line that is drawn, and the VPNs. Whether a line comes
    /// through a box is a matter of what is drawn, also of a link that is not cabled in the racks, and
    /// whether that is there yet or not.
    pub(super) fn find_own_ways(&mut self, document: &Document) {
        let vpns: HashSet<&nexmap_model::Id> =
            document.links.iter().filter(|l| is_tunnel(l)).map(|l| &l.id).collect();
        let is_vpn = |l: &super::Lead| !l.power && l.id.as_ref().is_some_and(|id| vpns.contains(id));
        self.tunnels = (0..self.leads.len()).filter(|i| is_vpn(&self.leads[*i])).collect();
        let graph = Graph::new(document);
        let devices = graph.devices();
        let places: HashMap<usize, usize> =
            devices.iter().enumerate().filter_map(|(i, d)| Some((self.of(&d.id)?, i))).collect();
        let lines: Vec<usize> = self.lines.iter().filter_map(|l| places.get(l)).copied().collect();
        let mut edges: Vec<Vec<Edge>> = vec![Vec::new(); devices.len()];
        for (link, lead) in self.leads.iter().enumerate().filter(|(_, l)| !l.power) {
            if let (Some(a), Some(b)) = (places.get(&lead.from), places.get(&lead.to)) {
                edges[*a].push(Edge { to: *b, link, tunnel: false });
                edges[*b].push(Edge { to: *a, link, tunnel: false });
            }
        }
        let ways = ways_beside(devices, &edges, lines.clone());
        if ways.is_empty() {
            return;
        }
        // The diagram may lead a line through something that is no node here, such as a panel.
        let drawn: Vec<Vec<Edge>> = (0..devices.len()).map(|i| graph.edges(i).to_vec()).collect();
        let on_line = on_a_line(devices, &drawn, &lines);
        let ways = ways.into_iter().filter(|i| !on_line[*i]);
        self.own_ways = ways.filter_map(|i| self.of(&devices[i].id)).collect();
    }

    /// What every number about this design takes for granted, before anything happens.
    pub fn granted(&self) -> Granted {
        let calm = self.calm_of(World::default());
        let leads_out = |n: usize| {
            calm.groups.is_out(n) || self.exits.iter().any(|e| calm.groups.of(*e) == calm.groups.of(n))
        };
        let is_used = |l: &usize| {
            let lead = &self.leads[*l];
            calm.up[lead.from] && calm.up[lead.to] && leads_out(lead.from)
        };
        Granted {
            ways: self.own_ways.iter().copied().filter(|n| calm.up[*n]).collect(),
            over_a_vpn: self.tunnels.iter().any(is_used),
        }
    }

    /// Whether something is a way out of a network that has no line to the internet.
    pub fn is_way_out(&self, node: usize) -> bool {
        self.exits.contains(&node) && !self.calm_of(World::default()).groups.is_out(node)
    }

    /// What the way out of the network of a node is, where it has one: the first of a line, a cloud,
    /// a router, a firewall and a load balancer.
    pub(crate) fn way_out_of(&self, node: usize) -> Option<&DeviceType> {
        use DeviceType::*;
        let groups = &self.calm_of(World::default()).groups;
        let own = self.exits.iter().filter(|e| groups.of(**e) == groups.of(node));
        let rank = |kind: &&DeviceType| [Isp, Cloud, Router, Firewall].iter().position(|k| k == *kind);
        own.filter_map(|e| self.nodes[*e].sort.as_ref()).min_by_key(|k| rank(k).unwrap_or(usize::MAX))
    }

    pub(crate) fn reach<'a>(&'a self, state: &'a State, now: &'a Moment, upset: &Upset) -> Reach<'a> {
        let calm = self.calm_of(upset.world);
        Reach {
            net: self,
            state,
            calm,
            whole: &self.calm_of(World { worst: false, ..upset.world }).groups,
            now: &now.groups,
            is_split: now.is_split,
            is_calm: upset.pulled.is_empty() && !upset.no_internet && state.up == calm.up,
            is_there: (0..self.leads.len())
                .filter(|l| self.tunnels.contains(l) && self.counts(*l, upset))
                .collect(),
        }
    }

    /// Whether something is a device in use that is counted as one of the design: no power, no line,
    /// and nothing that is somebody else's.
    pub(super) fn is_ours(&self, node: usize) -> bool {
        let own = &self.nodes[node];
        self.status[node] == Status::InUse
            && matches!(own.kind, Kind::Gear { .. })
            && !own.sort.as_ref().is_some_and(is_at_provider)
    }

    /// Whether somebody is at a device and has no need that must be met.
    fn is_quiet(&self, person: usize) -> bool {
        !self.hosts[person].is_empty() && self.wants[person].iter().all(|w| w.optional)
    }

    /// Why nobody can say whether something is cut off: a link beside it that is drawn and not
    /// cabled, or else one in the same network.
    pub(crate) fn doubt_of_cut(&self, node: usize) -> Doubt {
        let groups = &self.calm_of(World::default()).groups;
        let at: &[usize] =
            if let Kind::Person(_) = self.nodes[node].kind { &self.hosts[node] } else { &[node] };
        let mut all: Vec<usize> = self.doubtful.iter().copied().collect();
        all.sort_unstable();
        let near = |l: &usize| {
            let lead = &self.leads[*l];
            let is_beside = at.contains(&lead.from) || at.contains(&lead.to);
            (!is_beside, !at.iter().any(|d| groups.of(*d) == groups.of(lead.from)))
        };
        let lead = all.into_iter().min_by_key(near).map(|l| &self.leads[l]);
        lead.map_or(Doubt::Other(node), |l| Doubt::Drawn(l.from, l.to))
    }
}

impl Reach<'_> {
    /// The devices of the design that run now.
    fn left(&self) -> impl Iterator<Item = usize> + '_ {
        self.net.ours.iter().copied().filter(|n| self.state.up[*n])
    }

    /// Devices that run and are newly cut off, and people who notice only by that, in the world of
    /// the question. With a line to the internet in reach before, a device is cut off when it has
    /// none now, nor a cloud behind one. With none, it is when it had others to talk to and has nobody
    /// now. What is out on the internet itself is as well off as before.
    pub fn cut_off(&self) -> HashSet<usize> {
        if self.is_calm {
            return HashSet::new();
        }
        let (net, state, before) = (self.net, self.state, &self.calm.groups);
        let is_cut = |n: &usize| match before.is_out(*n) {
            true => !self.now.is_out(*n),
            false => before.size(*n) > 1 && self.now.size(*n) < 2,
        };
        let mut out: HashSet<usize> = self.left().filter(is_cut).collect();
        // Whoever says nothing of what they need notices when no device of theirs is left that
        // still has the network. One that is only planned, or out of use, is none.
        let quiet = net.people.iter().map(|p| p.node).filter(|p| state.up[*p] && net.is_quiet(*p));
        let quiet: Vec<usize> =
            quiet.filter(|p| net.hosts[*p].iter().all(|d| !state.up[*d] || out.contains(d))).collect();
        out.extend(quiet);
        out
    }

    /// What the answer takes for granted now: a way out that others get by with since the line that
    /// is drawn is gone, and a VPN of which one end had a way out by itself and has none now.
    pub fn granted(&self) -> Granted {
        if self.is_calm {
            return Granted::default();
        }
        let (net, up, before) = (self.net, &self.state.up, &self.calm.groups);
        let is_needed = |way: &usize| {
            let own = self.now.by_itself(*way);
            let hangs = |n: usize| {
                n != *way && self.now.by_itself(n) == own && before.has_line(n) && !self.now.has_line(n)
            };
            up[*way] && self.now.is_out(*way) && self.left().any(hangs)
        };
        let is_lost = |n: usize| before.is_out_by_itself(n) && !self.now.is_out_by_itself(n);
        let leans = |l: &usize| {
            let lead = &net.leads[*l];
            up[lead.from] && up[lead.to] && (is_lost(lead.from) || is_lost(lead.to))
        };
        Granted {
            ways: net.own_ways.iter().copied().filter(is_needed).collect(),
            over_a_vpn: self.is_there.iter().any(leans),
        }
    }

    /// What is joined to the greater part of what is left: at least half of the devices that were
    /// joined with it and still run, and at least one other.
    pub fn main_part(&self) -> HashSet<usize> {
        // A group has the number of a node, or that and the number of nodes.
        let count = |groups: &Groups| {
            let mut out = vec![0usize; self.net.nodes.len() * 2];
            self.left().for_each(|n| out[groups.of(n) as usize] += 1);
            out
        };
        let (whole, part) = (count(&self.calm.groups), count(self.now));
        let is_main = |n: &usize| {
            let own = part[self.now.of(*n) as usize];
            own > 1 && own * 2 >= whole[self.calm.groups.of(*n) as usize]
        };
        self.left().filter(is_main).collect()
    }

    /// Whether nothing here has a way to the internet any more, where something had one.
    pub fn is_shut(&self) -> bool {
        let mut gear = self.net.ours.iter().copied();
        gear.any(|n| self.calm.up[n] && self.calm.groups.is_out(n))
            && !self.left().any(|n| self.now.is_out(n))
    }

    /// Every network that is in parts now. A part is two or more devices that still run and are
    /// joined. What was apart before is nothing new.
    pub fn fallen(&self) -> Vec<Fallen> {
        if self.is_calm || !self.is_split {
            return Vec::new();
        }
        let mut nets: BTreeMap<u32, BTreeMap<u32, Vec<usize>>> = BTreeMap::new();
        for n in self.left().filter(|n| self.calm.up[*n]) {
            nets.entry(self.calm.groups.of(n)).or_default().entry(self.now.of(n)).or_default().push(n);
        }
        let split = |own: BTreeMap<u32, Vec<usize>>| {
            let parts: Vec<Vec<usize>> = own.into_values().filter(|part| part.len() > 1).collect();
            let first = parts.get(1).and_then(|_| parts[0].first()).copied()?;
            let is_online = parts.iter().filter(|part| self.now.is_out(part[0])).count() > 1;
            Some(Fallen { net: self.whole.of(first), parts, is_online })
        };
        nets.into_values().filter_map(split).collect()
    }

    /// Devices that Health counts as lost with it where no line to the internet is in reach, and
    /// whether that is for want of the way out. Where the network has a way out, such as a router,
    /// they are those that no longer reach one. Where it has none, they are those outside the
    /// largest piece that is left, or all of them when that is less than half of what still runs.
    pub fn strays(&self) -> (HashSet<usize>, bool) {
        let mut out = HashSet::new();
        let has_exit = !self.net.exits.is_empty();
        // One that others are not joined over takes nobody with it, unless it is a way out.
        let is_shut = self.net.exits.iter().any(|e| self.state.up[*e] != self.calm.up[*e]);
        if self.is_calm || has_exit && !self.is_split && !is_shut {
            return (out, has_exit);
        }
        let before = &self.calm.groups;
        let goes_out = |groups: &Groups, up: &[bool]| -> HashSet<u32> {
            self.net.exits.iter().filter(|e| up[**e]).map(|e| groups.of(*e)).collect()
        };
        let (had, has) = (goes_out(before, &self.calm.up), goes_out(self.now, &self.state.up));
        let mut nets: BTreeMap<u32, BTreeMap<u32, Vec<usize>>> = BTreeMap::new();
        for n in self.left().filter(|n| self.calm.up[*n] && !before.is_out(*n)) {
            nets.entry(before.of(n)).or_default().entry(self.now.of(n)).or_default().push(n);
        }
        for (net, pieces) in nets {
            // One device alone is no network, and one that nothing has happened to is as it was.
            let size = before.size[net as usize];
            let is_same = pieces.len() == 1 && pieces.values().all(|p| self.now.size(p[0]) == size);
            if size < 2 || is_same && !is_shut {
                continue;
            }
            if has_exit {
                let lost = pieces.iter().filter(|(now, _)| had.contains(&net) && !has.contains(*now));
                lost.for_each(|(_, piece)| out.extend(piece));
                continue;
            }
            let all: usize = pieces.values().map(Vec::len).sum();
            let most = pieces.values().map(Vec::len).max().unwrap_or(0);
            let is_network = most > 1 || size == 2;
            let stays = pieces.iter().find(|(_, p)| p.len() == most && is_network && most * 2 >= all);
            let stays = stays.map(|(now, _)| *now);
            pieces.iter().filter(|(now, _)| Some(**now) != stays).for_each(|(_, p)| out.extend(p));
        }
        (out, has_exit)
    }
}
