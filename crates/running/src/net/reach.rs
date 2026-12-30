//! What still runs and has nobody left to talk to, or no way to the internet, and who notices that.
//! The Plan, the Sheet, Rooms and the paper all get it from here, so they all say the same.

use std::collections::{HashMap, HashSet};

use nexmap_engine::health::is_outside;

use super::{Doubt, Kind, Net, State, Status, Upset, World, solve::Groups};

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

    /// Devices that run and are newly cut off, and people who notice only by that, in the world of
    /// the question. With a line to the internet in reach before, a device is cut off when it has
    /// none now, nor a cloud behind one. With none, it is when it had others to talk to and has nobody
    /// now. What is out on the internet itself is as well off as before.
    pub fn cut_off(&self, state: &State, upset: &Upset) -> HashSet<usize> {
        let calm = self.calm_of(upset.world);
        if upset.pulled.is_empty() && state.up == calm.up {
            return HashSet::new();
        }
        let now = self.groups(state, upset);
        let is_ours = |n: &usize| state.up[*n] && self.is_ours(*n);
        let is_cut = |n: &usize| match calm.groups.is_out(*n) {
            true => !now.is_out(*n),
            false => calm.groups.size(*n) > 1 && now.size(*n) < 2,
        };
        let mut out: HashSet<usize> = (0..self.nodes.len()).filter(is_ours).filter(is_cut).collect();
        // Whoever says nothing of what they need notices when no device of theirs is left that
        // still has the network. One that is only planned, or out of use, is none.
        let quiet = self.people.iter().map(|p| p.node).filter(|p| state.up[*p] && self.is_quiet(*p));
        let quiet: Vec<usize> =
            quiet.filter(|p| self.hosts[*p].iter().all(|d| !state.up[*d] || out.contains(d))).collect();
        out.extend(quiet);
        out
    }

    /// Whether something is a device in use that is counted as one of the design: no power, no line,
    /// and nothing that is somebody else's.
    fn is_ours(&self, node: usize) -> bool {
        let own = &self.nodes[node];
        self.status[node] == Status::InUse
            && matches!(own.kind, Kind::Gear { .. })
            && !own.sort.as_ref().is_some_and(is_outside)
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
        lead.map_or(Doubt::Cable(node), |l| Doubt::Drawn(l.from, l.to))
    }

    /// What is joined to the greater part of what is left: at least half of the devices that were
    /// joined with it and still run, and at least one other.
    pub fn main_part(&self, state: &State, upset: &Upset) -> HashSet<usize> {
        let calm = self.calm_of(upset.world);
        let now = self.groups(state, upset);
        let left: Vec<usize> = (0..self.nodes.len()).filter(|n| state.up[*n] && self.is_ours(*n)).collect();
        let count = |groups: &Groups| {
            let mut out: HashMap<u32, usize> = HashMap::new();
            left.iter().for_each(|n| *out.entry(groups.of(*n)).or_default() += 1);
            out
        };
        let (whole, part) = (count(&calm.groups), count(&now));
        let is_main = |n: &usize| {
            let own = part[&now.of(*n)];
            own > 1 && own * 2 >= whole[&calm.groups.of(*n)]
        };
        left.iter().copied().filter(is_main).collect()
    }

    /// Whether nothing here has a way to the internet any more, where something had one.
    pub fn is_shut(&self, state: &State, upset: &Upset) -> bool {
        let calm = self.calm_of(upset.world);
        let now = self.groups(state, upset);
        let gear = || (0..self.nodes.len()).filter(|n| self.is_ours(*n));
        gear().any(|n| calm.up[n] && calm.groups.is_out(n)) && !gear().any(|n| state.up[n] && now.is_out(n))
    }
}
